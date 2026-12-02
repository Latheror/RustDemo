#![forbid(unsafe_code)]

//! Asynchronous WebSocket chat server.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    convert::Infallible,
    future::Future,
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant as StdInstant},
};

use axum::{
    Router,
    extract::{
        ConnectInfo, Json, Path, Query, Request, State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code},
    },
    http::{HeaderValue, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};
use futures_util::{Stream, StreamExt, stream};
use include_dir::{Dir, include_dir};
pub mod database;
use ::time::{OffsetDateTime, format_description::well_known::Rfc3339};
use database::{ConnectionRecord, Database};
use rustchat_common::{
    ClientMessage, MAX_FRAME_SIZE, PROTOCOL_VERSION, ServerMessage, validate_message,
    validate_nickname, validate_room,
};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{RwLock, broadcast, mpsc, watch},
    time::{self, MissedTickBehavior},
};
use tracing::{debug, error, warn};
use uuid::Uuid;

const OUTBOUND_CAPACITY: usize = 64;
static WEB_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../web/dist");

fn timestamp_now() -> String {
    // The current UTC timestamp is within RFC 3339's representable range.
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .expect("current UTC timestamp is representable as RFC 3339")
}

/// Per-connection message rate limit.
#[derive(Debug, Clone)]
pub struct RateLimit {
    /// Number of client messages accepted in a single window.
    pub max_messages: usize,
    /// Duration of the rolling rate-limit window.
    pub window: Duration,
}

impl Default for RateLimit {
    fn default() -> Self {
        Self {
            max_messages: 5,
            window: Duration::from_secs(3),
        }
    }
}

/// Runtime settings for the chat server.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Maximum time allowed for a client to send its `Hello`.
    pub hello_timeout: Duration,
    /// Maximum time without any incoming WebSocket frame.
    pub heartbeat_timeout: Duration,
    /// How often the server sends a WebSocket ping.
    pub heartbeat_interval: Duration,
    /// Minimum time between typing notifications from one connection.
    pub typing_interval: Duration,
    /// Per-client application-message rate limit.
    pub rate_limit: RateLimit,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(10),
            heartbeat_timeout: Duration::from_secs(60),
            heartbeat_interval: Duration::from_secs(20),
            typing_interval: Duration::from_secs(1),
            rate_limit: RateLimit::default(),
        }
    }
}

/// Cloneable handle to the shared server state.
#[derive(Clone)]
pub struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    registry: RwLock<Registry>,
    config: ServerConfig,
    database: Option<Database>,
    admin_token: Option<Arc<str>>,
    events: broadcast::Sender<ServerEvent>,
    started_at: StdInstant,
    message_times: tokio::sync::Mutex<VecDeque<StdInstant>>,
    messages_since_start: AtomicU64,
    bytes_exchanged: AtomicU64,
    connection_peak: AtomicUsize,
}

#[derive(Default)]
struct Registry {
    clients: HashMap<Uuid, ClientRecord>,
    rooms: HashMap<String, HashSet<Uuid>>,
}

struct ClientRecord {
    nickname: String,
    rooms: HashSet<String>,
    outbound: mpsc::Sender<Outbound>,
    close: watch::Sender<Option<CloseRequest>>,
    ip: Option<String>,
    connected_at: String,
    message_count: u64,
}

enum Outbound {
    Message(ServerMessage),
}

#[derive(Clone)]
struct CloseRequest {
    reason: String,
    final_message: Option<ServerMessage>,
}

#[derive(Clone)]
struct ClientIdentity {
    id: Uuid,
    nickname: String,
    rooms: HashSet<String>,
    last_typing_at: Option<StdInstant>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

/// An event published to authenticated administration clients.
#[derive(Debug, Clone, Serialize)]
pub struct ServerEvent {
    /// Event type used as the SSE event name.
    pub kind: String,
    /// Event-specific JSON payload.
    pub data: serde_json::Value,
    /// Event creation time in RFC 3339 format.
    pub ts: String,
}

#[derive(Debug, Serialize)]
struct AdminStats {
    uptime_seconds: u64,
    connected_users: usize,
    active_rooms: usize,
    total_messages: u64,
    messages_per_minute: u64,
    connection_peak: usize,
    bytes_exchanged: u64,
    version: &'static str,
}

#[derive(Debug, Serialize)]
struct AdminUser {
    id: Uuid,
    nickname: String,
    ip: Option<String>,
    connected_at: String,
    rooms: Vec<String>,
    message_count: u64,
}

#[derive(Debug, Serialize)]
struct AdminRoom {
    name: String,
    user_count: usize,
    message_count: u64,
}

#[derive(Debug, Deserialize)]
struct AnnouncementRequest {
    text: String,
}

#[derive(Debug, Deserialize)]
struct ConnectionQuery {
    limit: Option<u32>,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    code: &'static str,
    message: &'static str,
}

#[derive(Debug, Serialize)]
struct ErrorEnvelope {
    error: ErrorBody,
}

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorEnvelope {
                error: ErrorBody {
                    code: self.code,
                    message: self.message,
                },
            }),
        )
            .into_response()
    }
}

impl ApiError {
    fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "unauthorized",
            message: "A valid admin bearer token is required",
        }
    }

    fn unavailable() -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "admin_unavailable",
            message: "The requested admin service is not available",
        }
    }

    fn internal() -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal_error",
            message: "The request could not be completed",
        }
    }
}

impl AppState {
    /// Creates an empty chat server state with its default room.
    pub fn new(config: ServerConfig) -> Self {
        Self::build(config, None, None)
    }

    /// Creates a server state backed by the supplied SQLite database.
    pub fn with_database(config: ServerConfig, database: Database) -> Self {
        Self::build(config, Some(database), None)
    }

    /// Creates a server with a validated admin bearer token but no database.
    pub fn with_admin_token(
        config: ServerConfig,
        admin_token: String,
    ) -> Result<Self, &'static str> {
        if admin_token.chars().count() < 16 {
            return Err("ADMIN_TOKEN must contain at least 16 characters");
        }
        Ok(Self::build(config, None, Some(Arc::from(admin_token))))
    }

    /// Creates a server with a database and a validated admin bearer token.
    pub fn with_database_and_admin(
        config: ServerConfig,
        database: Database,
        admin_token: String,
    ) -> Result<Self, &'static str> {
        if admin_token.chars().count() < 16 {
            return Err("ADMIN_TOKEN must contain at least 16 characters");
        }
        Ok(Self::build(
            config,
            Some(database),
            Some(Arc::from(admin_token)),
        ))
    }

    fn build(
        config: ServerConfig,
        database: Option<Database>,
        admin_token: Option<Arc<str>>,
    ) -> Self {
        let mut registry = Registry::default();
        registry
            .rooms
            .insert(String::from("general"), HashSet::new());
        let (events, _) = broadcast::channel(256);
        Self {
            inner: Arc::new(Inner {
                registry: RwLock::new(registry),
                config,
                database,
                admin_token,
                events,
                started_at: StdInstant::now(),
                message_times: tokio::sync::Mutex::new(VecDeque::new()),
                messages_since_start: AtomicU64::new(0),
                bytes_exchanged: AtomicU64::new(0),
                connection_peak: AtomicUsize::new(0),
            }),
        }
    }

    /// Builds the HTTP router for chat, health checks, and authenticated admin APIs.
    pub fn router(&self) -> Router {
        let admin_routes = Router::new()
            .route("/api/admin/stats", get(admin_stats))
            .route("/api/admin/users", get(admin_users))
            .route("/api/admin/rooms", get(admin_rooms))
            .route("/api/admin/connections", get(admin_connections))
            .route("/api/admin/users/{id}/kick", post(admin_kick))
            .route("/api/admin/announce", post(admin_announce))
            .route("/api/admin/events", get(admin_events))
            .route_layer(middleware::from_fn_with_state(self.clone(), require_admin));

        Router::new()
            .route("/healthz", get(health))
            .route("/ws", get(websocket))
            .route("/", get(dashboard_index))
            .route("/assets/{*path}", get(dashboard_asset))
            .merge(admin_routes)
            .layer(middleware::from_fn(security_headers))
            .fallback(spa_fallback)
            .with_state(self.clone())
    }

    async fn register(
        &self,
        nickname: String,
        outbound: mpsc::Sender<Outbound>,
        close: watch::Sender<Option<CloseRequest>>,
        ip: String,
    ) -> Result<ClientIdentity, &'static str> {
        let mut registry = self.inner.registry.write().await;
        if registry
            .clients
            .values()
            .any(|client| client.nickname.eq_ignore_ascii_case(&nickname))
        {
            return Err("nickname_in_use");
        }
        let id = Uuid::now_v7();
        let room = String::from("general");
        let mut rooms = HashSet::new();
        rooms.insert(room.clone());
        registry.rooms.entry(room.clone()).or_default().insert(id);
        registry.clients.insert(
            id,
            ClientRecord {
                nickname: nickname.clone(),
                rooms: rooms.clone(),
                outbound,
                close,
                ip: Some(ip),
                connected_at: timestamp_now(),
                message_count: 0,
            },
        );
        self.inner
            .connection_peak
            .fetch_max(registry.clients.len(), Ordering::Relaxed);
        Ok(ClientIdentity {
            id,
            nickname,
            rooms,
            last_typing_at: None,
        })
    }

    async fn remove(&self, id: Uuid) {
        let notifications = {
            let mut registry = self.inner.registry.write().await;
            let Some(client) = registry.clients.remove(&id) else {
                return;
            };
            client
                .rooms
                .into_iter()
                .filter_map(|room| {
                    let members = registry.rooms.get_mut(&room)?;
                    members.remove(&id);
                    Some((
                        room,
                        client.nickname.clone(),
                        members.iter().copied().collect::<Vec<_>>(),
                    ))
                })
                .collect::<Vec<_>>()
        };
        for (room, nickname, recipients) in notifications {
            self.send_to(
                &recipients,
                ServerMessage::UserLeft {
                    room: room.clone(),
                    nickname: nickname.clone(),
                },
            )
            .await;
            self.publish_event(
                "user_left",
                serde_json::json!({ "user_id": id, "room": room, "nickname": nickname }),
            );
        }
    }

    async fn send_to(&self, recipients: &[Uuid], message: ServerMessage) {
        let registry = self.inner.registry.read().await;
        for id in recipients {
            if let Some(client) = registry.clients.get(id) {
                if let Err(error) = client.outbound.try_send(Outbound::Message(message.clone())) {
                    match error {
                        mpsc::error::TrySendError::Full(_) => {
                            client.close.send_replace(Some(CloseRequest {
                                reason: String::from("slow client"),
                                final_message: None,
                            }));
                        }
                        mpsc::error::TrySendError::Closed(_) => {
                            debug!(%id, "outbound channel already closed");
                        }
                    }
                }
            }
        }
    }

    async fn broadcast_room(&self, room: &str, message: ServerMessage) {
        let recipients = {
            let registry = self.inner.registry.read().await;
            registry
                .rooms
                .get(room)
                .map(|members| members.iter().copied().collect::<Vec<_>>())
                .unwrap_or_default()
        };
        self.send_to(&recipients, message).await;
    }

    async fn broadcast_room_except(&self, room: &str, excluded: Uuid, message: ServerMessage) {
        let recipients = {
            let registry = self.inner.registry.read().await;
            registry
                .rooms
                .get(room)
                .map(|members| {
                    members
                        .iter()
                        .copied()
                        .filter(|id| *id != excluded)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        self.send_to(&recipients, message).await;
    }

    async fn send_error(&self, id: Uuid, code: &str, message: &str) {
        self.send_to(
            &[id],
            ServerMessage::Error {
                code: code.to_owned(),
                message: message.to_owned(),
            },
        )
        .await;
    }

    async fn shutdown(&self) {
        let registry = self.inner.registry.read().await;
        for client in registry.clients.values() {
            client.close.send_replace(Some(CloseRequest {
                reason: String::from("server shutting down"),
                final_message: Some(ServerMessage::System {
                    room: None,
                    text: String::from("Server is shutting down."),
                    ts: timestamp_now(),
                }),
            }));
        }
    }

    async fn send_history(&self, id: Uuid, room: &str) {
        let Some(database) = &self.inner.database else {
            return;
        };
        match database.history(room).await {
            Ok(messages) => {
                for message in messages {
                    self.send_to(&[id], message).await;
                }
            }
            Err(error) => {
                warn!(%error, %room, "could not load room history");
                self.send_error(
                    id,
                    "history_unavailable",
                    "Room history could not be loaded",
                )
                .await;
            }
        }
    }

    fn publish_event(&self, kind: &str, data: serde_json::Value) {
        let event = ServerEvent {
            kind: kind.to_owned(),
            data,
            ts: timestamp_now(),
        };
        let _ = self.inner.events.send(event);
    }

    async fn stats(&self) -> Result<AdminStats, ApiError> {
        let (connected_users, active_rooms) = {
            let registry = self.inner.registry.read().await;
            (
                registry.clients.len(),
                registry
                    .rooms
                    .values()
                    .filter(|users| !users.is_empty())
                    .count(),
            )
        };
        let now = StdInstant::now();
        let mut message_times = self.inner.message_times.lock().await;
        while message_times
            .front()
            .is_some_and(|sent| now.duration_since(*sent) >= Duration::from_secs(60))
        {
            message_times.pop_front();
        }
        let messages_per_minute = count_u64(message_times.len());
        drop(message_times);
        let total_messages = match &self.inner.database {
            Some(database) => database.total_messages().await.map_err(|error| {
                error!(%error, "could not query total message count");
                ApiError::internal()
            })?,
            None => self.inner.messages_since_start.load(Ordering::Relaxed),
        };
        Ok(AdminStats {
            uptime_seconds: self.inner.started_at.elapsed().as_secs(),
            connected_users,
            active_rooms,
            total_messages,
            messages_per_minute,
            connection_peak: self.inner.connection_peak.load(Ordering::Relaxed),
            bytes_exchanged: self.inner.bytes_exchanged.load(Ordering::Relaxed),
            version: env!("CARGO_PKG_VERSION"),
        })
    }

    async fn kick_user(&self, user_id: Uuid, reason: &str) -> bool {
        let client = {
            let registry = self.inner.registry.read().await;
            registry
                .clients
                .get(&user_id)
                .map(|client| (client.nickname.clone(), client.close.clone()))
        };
        let Some((nickname, close)) = client else {
            return false;
        };
        close.send_replace(Some(CloseRequest {
            reason: String::from("kicked by administrator"),
            final_message: Some(ServerMessage::Kicked {
                reason: reason.to_owned(),
            }),
        }));
        self.publish_event(
            "user_kicked",
            serde_json::json!({ "user_id": user_id, "nickname": nickname, "reason": reason }),
        );
        true
    }

    async fn announce(&self, text: String) {
        let clients = {
            let registry = self.inner.registry.read().await;
            registry.clients.keys().copied().collect::<Vec<_>>()
        };
        let message = ServerMessage::Announcement {
            text: text.clone(),
            ts: timestamp_now(),
        };
        self.send_to(&clients, message).await;
        self.publish_event("announcement", serde_json::json!({ "text": text }));
    }
}

fn count_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

async fn require_admin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let authorized = state
        .inner
        .admin_token
        .as_deref()
        .zip(request.headers().get(header::AUTHORIZATION))
        .and_then(|(expected, supplied)| supplied.to_str().ok().map(|value| (expected, value)))
        .and_then(|(expected, supplied)| {
            supplied
                .strip_prefix("Bearer ")
                .map(|value| (expected, value))
        })
        .is_some_and(|(expected, supplied)| {
            bool::from(expected.as_bytes().ct_eq(supplied.as_bytes()))
        });
    if !authorized {
        return ApiError::unauthorized().into_response();
    }
    next.run(request).await
}

async fn security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
                 connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

async fn admin_stats(State(state): State<AppState>) -> Result<Json<AdminStats>, ApiError> {
    state.stats().await.map(Json)
}

async fn admin_users(State(state): State<AppState>) -> Json<Vec<AdminUser>> {
    let registry = state.inner.registry.read().await;
    let mut users = registry
        .clients
        .iter()
        .map(|(id, client)| {
            let mut rooms = client.rooms.iter().cloned().collect::<Vec<_>>();
            rooms.sort();
            AdminUser {
                id: *id,
                nickname: client.nickname.clone(),
                ip: client.ip.clone(),
                connected_at: client.connected_at.clone(),
                rooms,
                message_count: client.message_count,
            }
        })
        .collect::<Vec<_>>();
    users.sort_by_key(|user| user.nickname.to_lowercase());
    Json(users)
}

async fn admin_rooms(State(state): State<AppState>) -> Result<Json<Vec<AdminRoom>>, ApiError> {
    let message_counts = match &state.inner.database {
        Some(database) => database.room_message_counts().await.map_err(|error| {
            error!(%error, "could not query room message counts");
            ApiError::internal()
        })?,
        None => return Err(ApiError::unavailable()),
    };
    let registry = state.inner.registry.read().await;
    let mut rooms = message_counts
        .into_iter()
        .map(|(name, message_count)| {
            let room = AdminRoom {
                name: name.clone(),
                user_count: 0,
                message_count,
            };
            (name, room)
        })
        .collect::<HashMap<_, _>>();
    for (name, members) in &registry.rooms {
        rooms
            .entry(name.clone())
            .or_insert_with(|| AdminRoom {
                name: name.clone(),
                user_count: 0,
                message_count: 0,
            })
            .user_count = members.len();
    }
    let mut rooms = rooms
        .into_iter()
        .map(|(name, mut room)| {
            room.name = name;
            room
        })
        .collect::<Vec<_>>();
    rooms.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(Json(rooms))
}

async fn admin_connections(
    State(state): State<AppState>,
    query: Result<Query<ConnectionQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Vec<ConnectionRecord>>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_query",
        message: "The connection-history query is invalid",
    })?;
    let limit = query.limit.unwrap_or(100);
    if !(1..=1_000).contains(&limit) {
        return Err(ApiError {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_limit",
            message: "The limit must be between 1 and 1000",
        });
    }
    let database = state
        .inner
        .database
        .as_ref()
        .ok_or_else(ApiError::unavailable)?;
    database
        .connection_history(limit)
        .await
        .map(Json)
        .map_err(|error| {
            error!(%error, "could not query connection history");
            ApiError::internal()
        })
}

async fn admin_kick(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ActionResponse>, ApiError> {
    let user_id = Uuid::parse_str(&id).map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_user_id",
        message: "The user id is invalid",
    })?;
    if !state
        .kick_user(user_id, "Removed by an administrator")
        .await
    {
        return Err(ApiError {
            status: StatusCode::NOT_FOUND,
            code: "user_not_found",
            message: "The requested user is not connected",
        });
    }
    Ok(Json(ActionResponse { status: "kicked" }))
}

async fn admin_announce(
    State(state): State<AppState>,
    payload: Result<Json<AnnouncementRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ActionResponse>, ApiError> {
    let Json(payload) = payload.map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_json",
        message: "A valid announcement JSON body is required",
    })?;
    let text = validate_message(&payload.text).map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_announcement",
        message: "Announcement text must contain 1 to 2000 printable characters",
    })?;
    state.announce(text).await;
    Ok(Json(ActionResponse {
        status: "announced",
    }))
}

async fn admin_events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let receiver = state.inner.events.subscribe();
    let events = stream::unfold(receiver, |mut receiver| async move {
        let event = match receiver.recv().await {
            Ok(event) => match serde_json::to_string(&event) {
                Ok(data) => Event::default().event(event.kind).data(data),
                Err(error) => {
                    error!(%error, "could not serialize admin event");
                    Event::default()
                        .event("error")
                        .data("An event could not be serialized")
                }
            },
            Err(broadcast::error::RecvError::Lagged(skipped)) => {
                Event::default().event("overflow").data(skipped.to_string())
            }
            Err(broadcast::error::RecvError::Closed) => return None,
        };
        Some((Ok(event), receiver))
    });
    Sse::new(events).keep_alive(KeepAlive::default())
}

#[derive(Debug, Serialize)]
struct ActionResponse {
    status: &'static str,
}

/// Serves HTTP and WebSocket routes until the supplied shutdown future resolves.
pub async fn serve<F>(
    listener: TcpListener,
    state: AppState,
    shutdown_signal: F,
) -> std::io::Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let shutdown_state = state.clone();
    let serving = axum::serve(
        listener,
        state
            .router()
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown_signal.await;
        shutdown_state.shutdown().await;
    });
    let result = serving.await;
    if let Some(database) = &state.inner.database {
        database.flush().await.map_err(std::io::Error::other)?;
    }
    result
}

async fn health() -> impl IntoResponse {
    axum::Json(HealthResponse { status: "ok" })
}

async fn dashboard_index() -> Response {
    embedded_asset("index.html")
}

async fn dashboard_asset(Path(path): Path<String>) -> Response {
    embedded_asset(&format!("assets/{path}"))
}

async fn spa_fallback(uri: Uri) -> Response {
    if uri.path().starts_with("/api/") || uri.path().starts_with("/assets/") {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    }
    embedded_asset("index.html")
}

fn embedded_asset(path: &str) -> Response {
    let Some(file) = WEB_DIST.get_file(path) else {
        return (StatusCode::NOT_FOUND, "Web application asset not found").into_response();
    };
    let content_type = match file
        .path()
        .extension()
        .and_then(|extension| extension.to_str())
    {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    };
    let mut response = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type)],
        file.contents().to_vec(),
    )
        .into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(if path == "index.html" {
            "no-store"
        } else {
            "public, max-age=3600"
        }),
    );
    response
}

async fn websocket(
    State(state): State<AppState>,
    upgrade: WebSocketUpgrade,
    connect_info: ConnectInfo<SocketAddr>,
) -> impl IntoResponse {
    let remote_addr = connect_info.0;
    upgrade
        .max_message_size(MAX_FRAME_SIZE)
        .max_frame_size(MAX_FRAME_SIZE)
        .on_upgrade(move |socket| handle_socket(socket, state, remote_addr))
}

async fn handle_socket(mut socket: WebSocket, state: AppState, remote_addr: SocketAddr) {
    let hello_result = time::timeout(state.inner.config.hello_timeout, socket.next()).await;
    let hello = match hello_result {
        Ok(Some(Ok(Message::Text(text)))) => {
            match serde_json::from_str::<ClientMessage>(text.as_str()) {
                Ok(ClientMessage::Hello { protocol, nickname }) => {
                    if protocol != PROTOCOL_VERSION {
                        send_handshake_error(
                            &mut socket,
                            "protocol_mismatch",
                            "Unsupported protocol version",
                        )
                        .await;
                        return;
                    }
                    if let Err(error) = validate_nickname(&nickname) {
                        send_handshake_error(&mut socket, "invalid_nickname", &error.to_string())
                            .await;
                        return;
                    }
                    nickname
                }
                Ok(_) => {
                    send_handshake_error(
                        &mut socket,
                        "hello_required",
                        "The first message must be Hello",
                    )
                    .await;
                    return;
                }
                Err(error) => {
                    warn!(%error, "invalid JSON during WebSocket handshake");
                    send_handshake_error(
                        &mut socket,
                        "invalid_json",
                        "Expected a valid Hello message",
                    )
                    .await;
                    return;
                }
            }
        }
        Ok(Some(Ok(_))) => {
            send_handshake_error(
                &mut socket,
                "hello_required",
                "The first message must be Hello",
            )
            .await;
            return;
        }
        Ok(Some(Err(error))) => {
            debug!(%error, "WebSocket handshake failed");
            return;
        }
        Ok(None) => return,
        Err(_) => {
            send_handshake_error(&mut socket, "hello_timeout", "Hello message timed out").await;
            return;
        }
    };

    let (outbound_tx, outbound_rx) = mpsc::channel(OUTBOUND_CAPACITY);
    let (close_tx, close_rx) = watch::channel(None);
    let remote_ip = remote_addr.ip().to_string();
    let identity = match state
        .register(
            hello,
            outbound_tx.clone(),
            close_tx.clone(),
            remote_ip.clone(),
        )
        .await
    {
        Ok(identity) => identity,
        Err(code) => {
            send_handshake_error(&mut socket, code, "Nickname is already in use").await;
            return;
        }
    };

    let connected_at = timestamp_now();
    let connection_started = StdInstant::now();
    if let Some(database) = &state.inner.database {
        database.record_connected(
            identity.id,
            &identity.nickname,
            Some(remote_ip),
            &connected_at,
        );
    }
    state.publish_event(
        "user_joined",
        serde_json::json!({ "user_id": identity.id, "nickname": identity.nickname }),
    );

    if outbound_tx
        .send(Outbound::Message(ServerMessage::Welcome {
            user_id: identity.id,
            protocol: PROTOCOL_VERSION,
            motd: String::from("Welcome to RustChat."),
        }))
        .await
        .is_err()
    {
        state.remove(identity.id).await;
        return;
    }
    state.send_history(identity.id, "general").await;
    state
        .broadcast_room(
            "general",
            ServerMessage::UserJoined {
                room: String::from("general"),
                nickname: identity.nickname.clone(),
            },
        )
        .await;

    let client_id = identity.id;
    run_client(socket, state.clone(), identity, outbound_rx, close_rx).await;
    if let Some(database) = &state.inner.database {
        database.record_disconnected(client_id, &timestamp_now(), connection_started.elapsed());
    }
    state.remove(client_id).await;
}

async fn send_handshake_error(socket: &mut WebSocket, code: &str, message: &str) {
    let response = ServerMessage::Error {
        code: code.to_owned(),
        message: message.to_owned(),
    };
    match serde_json::to_string(&response) {
        Ok(json) => {
            if let Err(error) = socket.send(Message::Text(json.into())).await {
                debug!(%error, "could not send WebSocket handshake error");
            }
        }
        Err(error) => warn!(%error, "could not serialize WebSocket handshake error"),
    }
    if let Err(error) = socket.send(Message::Close(None)).await {
        debug!(%error, "could not close rejected WebSocket handshake");
    }
}

async fn run_client(
    mut socket: WebSocket,
    state: AppState,
    mut identity: ClientIdentity,
    mut outbound: mpsc::Receiver<Outbound>,
    mut close: watch::Receiver<Option<CloseRequest>>,
) {
    let mut last_seen = StdInstant::now();
    let mut heartbeat = time::interval_at(
        time::Instant::now() + state.inner.config.heartbeat_interval,
        state.inner.config.heartbeat_interval,
    );
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut sent_messages = VecDeque::new();

    loop {
        tokio::select! {
            changed = close.changed() => {
                if changed.is_ok() {
                    let request = close.borrow_and_update().clone();
                    if let Some(request) = request {
                        if let Some(message) = request.final_message {
                            match serde_json::to_string(&message) {
                                Ok(json) => {
                                    if let Err(error) = socket.send(Message::Text(json.into())).await {
                                        debug!(%error, "could not send final WebSocket message");
                                    }
                                }
                                Err(error) => warn!(%error, "could not serialize final WebSocket message"),
                            }
                        }
                        let code = if request.reason == "slow client" || request.reason == "kicked by administrator" {
                            close_code::POLICY
                        } else {
                            close_code::NORMAL
                        };
                        let frame = CloseFrame {
                            code,
                            reason: request.reason.into(),
                        };
                        if let Err(error) = socket.send(Message::Close(Some(frame))).await {
                            debug!(%error, "could not send WebSocket close frame");
                        }
                    }
                }
                break;
            }
            message = outbound.recv() => {
                match message {
                    Some(Outbound::Message(message)) => {
                        match serde_json::to_string(&message) {
                            Ok(json) => {
                                state.inner.bytes_exchanged.fetch_add(count_u64(json.len()), Ordering::Relaxed);
                                if let Err(error) = socket.send(Message::Text(json.into())).await {
                                    debug!(%error, "WebSocket write failed");
                                    break;
                                }
                            }
                            Err(error) => {
                                warn!(%error, "could not serialize server message");
                                break;
                            }
                        }
                    }
                    None => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        last_seen = StdInstant::now();
                        state.inner.bytes_exchanged.fetch_add(count_u64(text.len()), Ordering::Relaxed);
                        if !allow_message(&mut sent_messages, &state.inner.config.rate_limit, StdInstant::now()) {
                            state.send_error(identity.id, "rate_limited", "Too many messages; please slow down").await;
                        } else {
                            match serde_json::from_str::<ClientMessage>(text.as_str()) {
                                Ok(ClientMessage::Hello { .. }) => {
                                    state.send_error(identity.id, "already_authenticated", "Hello may only be sent once").await;
                                }
                                Ok(message) => {
                                    handle_client_message(&state, &mut identity, message).await;
                                }
                                Err(error) => {
                                    warn!(%error, user_id = %identity.id, "invalid client message");
                                    state.send_error(identity.id, "invalid_json", "Expected a valid protocol message").await;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        last_seen = StdInstant::now();
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Pong(_))) => last_seen = StdInstant::now(),
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Binary(_))) => {
                        state.send_error(identity.id, "text_required", "Protocol messages must be text JSON").await;
                    }
                    Some(Err(error)) => {
                        debug!(%error, user_id = %identity.id, "WebSocket read failed");
                        break;
                    }
                }
            }
            _ = heartbeat.tick() => {
                if last_seen.elapsed() >= state.inner.config.heartbeat_timeout {
                    let frame = CloseFrame {
                        code: close_code::AWAY,
                        reason: "heartbeat timeout".into(),
                    };
                    let _ = socket.send(Message::Close(Some(frame))).await;
                    break;
                }
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

fn allow_message(
    sent_messages: &mut VecDeque<StdInstant>,
    rate_limit: &RateLimit,
    now: StdInstant,
) -> bool {
    while sent_messages
        .front()
        .is_some_and(|sent| now.duration_since(*sent) >= rate_limit.window)
    {
        sent_messages.pop_front();
    }
    if sent_messages.len() >= rate_limit.max_messages {
        return false;
    }
    sent_messages.push_back(now);
    true
}

async fn handle_client_message(
    state: &AppState,
    identity: &mut ClientIdentity,
    message: ClientMessage,
) {
    match message {
        ClientMessage::Hello { .. } => {}
        ClientMessage::Join { room } => {
            if let Err(error) = validate_room(&room) {
                state
                    .send_error(identity.id, "invalid_room", &error.to_string())
                    .await;
                return;
            }
            let joined = {
                let mut registry = state.inner.registry.write().await;
                if !identity.rooms.insert(room.clone()) {
                    false
                } else {
                    registry
                        .rooms
                        .entry(room.clone())
                        .or_default()
                        .insert(identity.id);
                    if let Some(client) = registry.clients.get_mut(&identity.id) {
                        client.rooms.insert(room.clone());
                    }
                    true
                }
            };
            if joined {
                if let Some(database) = &state.inner.database {
                    database.record_room(&room);
                }
                state.send_history(identity.id, &room).await;
                state
                    .broadcast_room(
                        &room,
                        ServerMessage::UserJoined {
                            room: room.clone(),
                            nickname: identity.nickname.clone(),
                        },
                    )
                    .await;
                state.publish_event(
                    "user_joined",
                    serde_json::json!({ "room": room, "nickname": identity.nickname }),
                );
            }
        }
        ClientMessage::Leave { room } => {
            if !identity.rooms.contains(&room) {
                state
                    .send_error(identity.id, "not_in_room", "You are not in that room")
                    .await;
                return;
            }
            if identity.rooms.len() == 1 {
                state
                    .send_error(
                        identity.id,
                        "must_remain_in_room",
                        "You must remain in at least one room",
                    )
                    .await;
                return;
            }
            let recipients = {
                let mut registry = state.inner.registry.write().await;
                identity.rooms.remove(&room);
                if let Some(client) = registry.clients.get_mut(&identity.id) {
                    client.rooms.remove(&room);
                }
                registry
                    .rooms
                    .get_mut(&room)
                    .map(|members| {
                        members.remove(&identity.id);
                        members.iter().copied().collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            };
            state
                .send_to(
                    &recipients,
                    ServerMessage::UserLeft {
                        room: room.clone(),
                        nickname: identity.nickname.clone(),
                    },
                )
                .await;
            state.publish_event(
                "user_left",
                serde_json::json!({ "room": room, "nickname": identity.nickname }),
            );
        }
        ClientMessage::Say { room, text } => {
            if !identity.rooms.contains(&room) {
                state
                    .send_error(
                        identity.id,
                        "not_in_room",
                        "Join the room before sending messages",
                    )
                    .await;
                return;
            }
            let text = match validate_message(&text) {
                Ok(text) => text,
                Err(error) => {
                    state
                        .send_error(identity.id, "invalid_message", &error.to_string())
                        .await;
                    return;
                }
            };
            let id = Uuid::now_v7();
            let ts = timestamp_now();
            if let Some(database) = &state.inner.database {
                database.record_message(id, &room, &identity.nickname, &text, &ts);
            }
            state
                .inner
                .messages_since_start
                .fetch_add(1, Ordering::Relaxed);
            state
                .inner
                .message_times
                .lock()
                .await
                .push_back(StdInstant::now());
            {
                let mut registry = state.inner.registry.write().await;
                if let Some(client) = registry.clients.get_mut(&identity.id) {
                    client.message_count = client.message_count.saturating_add(1);
                }
            }
            state
                .broadcast_room(
                    &room,
                    ServerMessage::Message {
                        id,
                        room: room.clone(),
                        from: identity.nickname.clone(),
                        text: text.clone(),
                        ts,
                    },
                )
                .await;
            state.publish_event(
                "message",
                serde_json::json!({
                    "id": id,
                    "room": room,
                    "from": identity.nickname,
                    "text": text,
                    "message_count": state.inner.messages_since_start.load(Ordering::Relaxed)
                }),
            );
        }
        ClientMessage::Nick { nickname } => {
            if let Err(error) = validate_nickname(&nickname) {
                state
                    .send_error(identity.id, "invalid_nickname", &error.to_string())
                    .await;
                return;
            }
            let previous = identity.nickname.clone();
            let rooms = {
                let mut registry = state.inner.registry.write().await;
                let nickname_in_use = registry.clients.iter().any(|(id, client)| {
                    *id != identity.id && client.nickname.eq_ignore_ascii_case(&nickname)
                });
                if nickname_in_use {
                    None
                } else {
                    let Some(client) = registry.clients.get_mut(&identity.id) else {
                        return;
                    };
                    client.nickname.clone_from(&nickname);
                    Some(client.rooms.iter().cloned().collect::<Vec<_>>())
                }
            };
            let Some(rooms) = rooms else {
                state
                    .send_error(identity.id, "nickname_in_use", "Nickname is already in use")
                    .await;
                return;
            };
            identity.nickname.clone_from(&nickname);
            for room in rooms {
                state
                    .broadcast_room(
                        &room,
                        ServerMessage::NickChanged {
                            old: previous.clone(),
                            new: nickname.clone(),
                        },
                    )
                    .await;
            }
            state.publish_event(
                "nickname_changed",
                serde_json::json!({ "old": previous, "new": nickname }),
            );
        }
        ClientMessage::ListRooms => {
            let mut rooms = state
                .inner
                .registry
                .read()
                .await
                .rooms
                .keys()
                .cloned()
                .collect::<Vec<_>>();
            rooms.sort();
            state
                .send_to(&[identity.id], ServerMessage::Rooms { rooms })
                .await;
        }
        ClientMessage::ListUsers { room } => {
            let users = {
                let registry = state.inner.registry.read().await;
                registry
                    .rooms
                    .get(&room)
                    .map(|members| {
                        let mut users = members
                            .iter()
                            .filter_map(|id| {
                                registry
                                    .clients
                                    .get(id)
                                    .map(|client| client.nickname.clone())
                            })
                            .collect::<Vec<_>>();
                        users.sort_by_key(|nickname| nickname.to_lowercase());
                        users
                    })
                    .unwrap_or_default()
            };
            state
                .send_to(&[identity.id], ServerMessage::Users { room, users })
                .await;
        }
        ClientMessage::Ping => state.send_to(&[identity.id], ServerMessage::Pong).await,
        ClientMessage::Typing { room, is_typing } => {
            if !identity.rooms.contains(&room) {
                state
                    .send_error(identity.id, "not_in_room", "Join the room before typing")
                    .await;
                return;
            }
            let now = StdInstant::now();
            if identity
                .last_typing_at
                .is_some_and(|last| now.duration_since(last) < state.inner.config.typing_interval)
            {
                state
                    .send_error(
                        identity.id,
                        "rate_limited",
                        "Typing updates are rate limited",
                    )
                    .await;
                return;
            }
            identity.last_typing_at = Some(now);
            state
                .broadcast_room_except(
                    &room,
                    identity.id,
                    ServerMessage::Typing {
                        room: room.clone(),
                        nickname: identity.nickname.clone(),
                        is_typing,
                    },
                )
                .await;
        }
    }
}
