#![forbid(unsafe_code)]

//! Asynchronous WebSocket chat server.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant as StdInstant},
};

use axum::{
    Router,
    extract::{
        ConnectInfo, State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code},
    },
    response::IntoResponse,
    routing::get,
};
use chrono::Utc;
use futures_util::StreamExt;
pub mod database;
use database::Database;
use rustchat_common::{
    ClientMessage, MAX_FRAME_SIZE, PROTOCOL_VERSION, ServerMessage, validate_message,
    validate_nickname, validate_room,
};
use serde::Serialize;
use tokio::{
    net::TcpListener,
    sync::{RwLock, mpsc, watch},
    time::{self, MissedTickBehavior},
};
use tracing::{debug, warn};
use uuid::Uuid;

const OUTBOUND_CAPACITY: usize = 64;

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
    /// Per-client application-message rate limit.
    pub rate_limit: RateLimit,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            hello_timeout: Duration::from_secs(10),
            heartbeat_timeout: Duration::from_secs(60),
            heartbeat_interval: Duration::from_secs(20),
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
    close: watch::Sender<Option<String>>,
}

enum Outbound {
    Message(ServerMessage),
}

#[derive(Clone)]
struct ClientIdentity {
    id: Uuid,
    nickname: String,
    rooms: HashSet<String>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
}

impl AppState {
    /// Creates an empty chat server state with its default room.
    pub fn new(config: ServerConfig) -> Self {
        Self::build(config, None)
    }

    /// Creates a server state backed by the supplied SQLite database.
    pub fn with_database(config: ServerConfig, database: Database) -> Self {
        Self::build(config, Some(database))
    }

    fn build(config: ServerConfig, database: Option<Database>) -> Self {
        let mut registry = Registry::default();
        registry
            .rooms
            .insert(String::from("general"), HashSet::new());
        Self {
            inner: Arc::new(Inner {
                registry: RwLock::new(registry),
                config,
                database,
            }),
        }
    }

    /// Builds the HTTP router for health checks and WebSocket chat.
    pub fn router(&self) -> Router {
        Router::new()
            .route("/healthz", get(health))
            .route("/ws", get(websocket))
            .with_state(self.clone())
    }

    async fn register(
        &self,
        nickname: String,
        outbound: mpsc::Sender<Outbound>,
        close: watch::Sender<Option<String>>,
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
            },
        );
        Ok(ClientIdentity {
            id,
            nickname,
            rooms,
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
            self.send_to(&recipients, ServerMessage::UserLeft { room, nickname })
                .await;
        }
    }

    async fn send_to(&self, recipients: &[Uuid], message: ServerMessage) {
        let registry = self.inner.registry.read().await;
        for id in recipients {
            if let Some(client) = registry.clients.get(id) {
                if let Err(error) = client.outbound.try_send(Outbound::Message(message.clone())) {
                    match error {
                        mpsc::error::TrySendError::Full(_) => {
                            client.close.send_replace(Some(String::from("slow client")));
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
            client
                .close
                .send_replace(Some(String::from("server shutting down")));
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
    let identity = match state
        .register(hello, outbound_tx.clone(), close_tx.clone())
        .await
    {
        Ok(identity) => identity,
        Err(code) => {
            send_handshake_error(&mut socket, code, "Nickname is already in use").await;
            return;
        }
    };

    let connected_at = Utc::now();
    let connection_started = StdInstant::now();
    if let Some(database) = &state.inner.database {
        database.record_connected(
            identity.id,
            &identity.nickname,
            Some(remote_addr.ip().to_string()),
            connected_at,
        );
    }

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
        database.record_disconnected(client_id, Utc::now(), connection_started.elapsed());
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
    mut close: watch::Receiver<Option<String>>,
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
                    let reason = close.borrow_and_update().clone();
                    if let Some(reason) = reason {
                        let code = if reason == "slow client" { close_code::POLICY } else { close_code::NORMAL };
                        let frame = CloseFrame {
                            code,
                            reason: reason.into(),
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
                        room,
                        nickname: identity.nickname.clone(),
                    },
                )
                .await;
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
            let ts = Utc::now().to_rfc3339();
            if let Some(database) = &state.inner.database {
                database.record_message(id, &room, &identity.nickname, &text, &ts);
            }
            state
                .broadcast_room(
                    &room,
                    ServerMessage::Message {
                        id,
                        room: room.clone(),
                        from: identity.nickname.clone(),
                        text,
                        ts,
                    },
                )
                .await;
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
    }
}
