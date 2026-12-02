use std::time::Duration;

use axum::{
    body::{Body, to_bytes},
    http::{Method, Request, StatusCode},
};
use futures_util::{SinkExt, StreamExt};
use rustchat_common::{ClientMessage, PROTOCOL_VERSION, ServerMessage};
use rustchat_server::{AppState, ServerConfig, database::Database, serve};
use sqlx::sqlite::SqliteConnectOptions;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle, time::timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};
use tower::ServiceExt;
use uuid::Uuid;

const ADMIN_TOKEN: &str = "rustchat-test-admin-token";

type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct RunningServer {
    address: String,
    shutdown: oneshot::Sender<()>,
    task: JoinHandle<std::io::Result<()>>,
}

async fn make_state() -> AppState {
    let database = Database::connect_with_options(
        SqliteConnectOptions::new().in_memory(true),
        Duration::from_secs(86_400),
    )
    .await
    .expect("database initializes");
    AppState::with_database_and_admin(ServerConfig::default(), database, ADMIN_TOKEN.to_owned())
        .expect("test token is long enough")
}

async fn start_server(state: AppState) -> RunningServer {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test listener binds");
    let address = listener.local_addr().expect("test listener has an address");
    let (shutdown, shutdown_signal) = oneshot::channel();
    let task = tokio::spawn(serve(listener, state, async move {
        let _ = shutdown_signal.await;
    }));
    RunningServer {
        address: format!("http://{address}"),
        shutdown,
        task,
    }
}

fn request(method: Method, uri: &str, token: Option<&str>, body: &str) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    builder
        .body(Body::from(body.to_owned()))
        .expect("request builds")
}

async fn connect_client(url: &str, nickname: &str) -> (Client, Uuid) {
    let (mut client, _) = connect_async(url).await.expect("WebSocket connects");
    let hello = ClientMessage::Hello {
        protocol: PROTOCOL_VERSION,
        nickname: nickname.to_owned(),
    };
    client
        .send(Message::Text(
            serde_json::to_string(&hello)
                .expect("Hello serializes")
                .into(),
        ))
        .await
        .expect("Hello sends");
    let welcome = receive_until(&mut client, |message| {
        matches!(message, ServerMessage::Welcome { .. })
    })
    .await;
    let ServerMessage::Welcome { user_id, .. } = welcome else {
        unreachable!()
    };
    (client, user_id)
}

async fn send(client: &mut Client, message: ClientMessage) {
    client
        .send(Message::Text(
            serde_json::to_string(&message)
                .expect("client message serializes")
                .into(),
        ))
        .await
        .expect("client message sends");
}

async fn receive_until(
    client: &mut Client,
    expected: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    loop {
        let frame = timeout(Duration::from_secs(2), client.next())
            .await
            .expect("server responds before timeout")
            .expect("server keeps WebSocket open")
            .expect("WebSocket frame is valid");
        if let Message::Text(text) = frame {
            let message =
                serde_json::from_str::<ServerMessage>(text.as_str()).expect("server JSON decodes");
            if expected(&message) {
                return message;
            }
        }
    }
}

#[tokio::test]
async fn admin_auth_stats_kick_and_announcement_work_end_to_end() {
    let state = make_state().await;
    let app = state.router();
    let response = app
        .clone()
        .oneshot(request(Method::GET, "/api/admin/stats", None, ""))
        .await
        .expect("unauthenticated request is handled");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().contains_key("content-security-policy"));
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("error body is readable");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).expect("error response is JSON")["error"]
            ["code"],
        "unauthorized"
    );

    let dashboard_response = app
        .clone()
        .oneshot(request(Method::GET, "/admin", None, ""))
        .await
        .expect("public dashboard login is served");
    assert_eq!(dashboard_response.status(), StatusCode::OK);
    assert_eq!(
        dashboard_response.headers()["content-type"],
        "text/html; charset=utf-8"
    );
    assert_eq!(dashboard_response.headers()["cache-control"], "no-store");
    let dashboard = to_bytes(dashboard_response.into_body(), usize::MAX)
        .await
        .expect("dashboard HTML is readable");
    let dashboard_html = String::from_utf8_lossy(&dashboard);
    assert!(dashboard_html.contains("RustChat"));
    assert!(dashboard_html.contains("id=\"root\""));

    let deep_link = app
        .clone()
        .oneshot(request(Method::GET, "/rooms/project-design", None, ""))
        .await
        .expect("SPA deep link is served");
    assert_eq!(deep_link.status(), StatusCode::OK);
    let deep_link_html = to_bytes(deep_link.into_body(), usize::MAX)
        .await
        .expect("deep link HTML is readable");
    assert!(String::from_utf8_lossy(&deep_link_html).contains("id=\"root\""));

    let missing_asset = app
        .clone()
        .oneshot(request(Method::GET, "/assets/missing-file.js", None, ""))
        .await
        .expect("missing asset request is handled");
    assert_eq!(missing_asset.status(), StatusCode::NOT_FOUND);

    let bad_token_response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/stats",
            Some("wrong-admin-token-value"),
            "",
        ))
        .await
        .expect("invalid token request is handled");
    assert_eq!(bad_token_response.status(), StatusCode::UNAUTHORIZED);

    let server = start_server(state.clone()).await;
    let ws_url = format!("{}/ws", server.address.replace("http://", "ws://"));
    let (mut alice, alice_id) = connect_client(&ws_url, "Alice").await;
    let (mut bob, _) = connect_client(&ws_url, "Bob").await;
    send(
        &mut alice,
        ClientMessage::Say {
            room: String::from("general"),
            text: String::from("count this message"),
        },
    )
    .await;
    receive_until(&mut alice, |message| {
        matches!(message, ServerMessage::Message { text, .. } if text == "count this message")
    })
    .await;

    let stats_response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/stats",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("authenticated stats request is handled");
    assert_eq!(stats_response.status(), StatusCode::OK);
    let body = to_bytes(stats_response.into_body(), usize::MAX)
        .await
        .expect("stats body is readable");
    let stats: serde_json::Value = serde_json::from_slice(&body).expect("stats response is JSON");
    assert_eq!(stats["connected_users"], 2);
    assert_eq!(stats["connection_peak"], 2);
    assert_eq!(stats["total_messages"], 1);
    assert_eq!(stats["messages_per_minute"], 1);
    assert!(stats["bytes_exchanged"].as_u64().unwrap_or_default() > 0);

    let users_response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/users",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("users request is handled");
    let users = to_bytes(users_response.into_body(), usize::MAX)
        .await
        .expect("users body is readable");
    let users: serde_json::Value = serde_json::from_slice(&users).expect("users response is JSON");
    let alice_user = users
        .as_array()
        .and_then(|users| users.iter().find(|user| user["nickname"] == "Alice"))
        .expect("Alice is in the users response");
    assert_eq!(alice_user["message_count"], 1);
    assert!(alice_user["ip"].is_string());

    let rooms_response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/rooms",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("rooms request is handled");
    let rooms = to_bytes(rooms_response.into_body(), usize::MAX)
        .await
        .expect("rooms body is readable");
    let rooms: serde_json::Value = serde_json::from_slice(&rooms).expect("rooms response is JSON");
    assert_eq!(rooms[0]["name"], "general");
    assert_eq!(rooms[0]["user_count"], 2);
    assert_eq!(rooms[0]["message_count"], 1);

    let connections_response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/connections?limit=10",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("connections request is handled");
    let connections = to_bytes(connections_response.into_body(), usize::MAX)
        .await
        .expect("connection history is readable");
    let connections: serde_json::Value =
        serde_json::from_slice(&connections).expect("connection history is JSON");
    assert_eq!(connections.as_array().map(Vec::len), Some(2));
    assert!(connections[0]["ip"].is_string());

    let announce_response = app
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/admin/announce",
            Some(ADMIN_TOKEN),
            r#"{"text":"Server announcement"}"#,
        ))
        .await
        .expect("announcement request is handled");
    assert_eq!(announce_response.status(), StatusCode::OK);
    for client in [&mut alice, &mut bob] {
        assert!(matches!(
            receive_until(client, |message| {
                matches!(message, ServerMessage::Announcement { text, .. } if text == "Server announcement")
            })
            .await,
            ServerMessage::Announcement { .. }
        ));
    }

    let kick_response = app
        .oneshot(request(
            Method::POST,
            &format!("/api/admin/users/{alice_id}/kick"),
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("kick request is handled");
    assert_eq!(kick_response.status(), StatusCode::OK);
    assert!(matches!(
        receive_until(&mut alice, |message| matches!(
            message,
            ServerMessage::Kicked { .. }
        ))
        .await,
        ServerMessage::Kicked { .. }
    ));

    alice.close(None).await.expect("Alice closes");
    bob.close(None).await.expect("Bob closes");
    let _ = server.shutdown.send(());
    server
        .task
        .await
        .expect("server task joins")
        .expect("server shuts down cleanly");
}

#[tokio::test]
async fn admin_sse_stream_emits_events_and_connection_limit_is_validated() {
    let state = make_state().await;
    let app = state.router();
    let response = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/events",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("SSE request is handled");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers()["content-type"]
            .to_str()
            .expect("content type is text")
            .starts_with("text/event-stream")
    );
    let mut events = response.into_body().into_data_stream();
    let announcement = app
        .clone()
        .oneshot(request(
            Method::POST,
            "/api/admin/announce",
            Some(ADMIN_TOKEN),
            r#"{"text":"live event"}"#,
        ))
        .await
        .expect("announcement request is handled");
    assert_eq!(announcement.status(), StatusCode::OK);
    let chunk = timeout(Duration::from_secs(2), events.next())
        .await
        .expect("SSE event arrives")
        .expect("SSE stream remains open")
        .expect("SSE chunk is valid");
    let event = String::from_utf8_lossy(&chunk);
    assert!(event.contains("event: announcement"));
    assert!(event.contains("live event"));

    let invalid_limit = app
        .clone()
        .oneshot(request(
            Method::GET,
            "/api/admin/connections?limit=0",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("invalid limit request is handled");
    assert_eq!(invalid_limit.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(invalid_limit.into_body(), usize::MAX)
        .await
        .expect("error body is readable");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).expect("error response is JSON")["error"]
            ["code"],
        "invalid_limit"
    );
    let invalid_query = app
        .oneshot(request(
            Method::GET,
            "/api/admin/connections?limit=not-a-number",
            Some(ADMIN_TOKEN),
            "",
        ))
        .await
        .expect("malformed query request is handled");
    assert_eq!(invalid_query.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn admin_token_must_be_at_least_sixteen_characters() {
    assert!(
        AppState::with_admin_token(ServerConfig::default(), String::from("too-short")).is_err()
    );
}
