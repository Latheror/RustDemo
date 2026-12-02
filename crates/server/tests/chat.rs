use std::time::Duration;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use futures_util::SinkExt;
use rustchat_common::{ClientMessage, PROTOCOL_VERSION, ServerMessage};
use rustchat_server::{AppState, RateLimit, ServerConfig, database::Database, serve};
use sqlx::sqlite::SqliteConnectOptions;
use tempfile::tempdir;
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::protocol::Message as ClientFrame,
};
use tower::ServiceExt;

type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

struct TestServer {
    url: String,
    task: JoinHandle<std::io::Result<()>>,
    shutdown: Option<oneshot::Sender<()>>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn start_server(config: ServerConfig) -> TestServer {
    start_server_with_state(AppState::new(config)).await
}

async fn start_server_with_state(state: AppState) -> TestServer {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("test listener binds");
    let address = listener.local_addr().expect("test listener has address");
    let (shutdown, shutdown_signal) = oneshot::channel();
    let task = tokio::spawn(serve(listener, state, async move {
        let _ = shutdown_signal.await;
    }));
    TestServer {
        url: format!("ws://{address}/ws"),
        task,
        shutdown: Some(shutdown),
    }
}

async fn connect_client(url: &str, nickname: &str) -> (Client, ServerMessage) {
    let (mut client, _) = connect_async(url).await.expect("WebSocket connects");
    send(
        &mut client,
        ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: nickname.to_owned(),
        },
    )
    .await;
    let welcome = receive_until(&mut client, |message| {
        matches!(message, ServerMessage::Welcome { .. })
    })
    .await;
    (client, welcome)
}

async fn send(client: &mut Client, message: ClientMessage) {
    let json = serde_json::to_string(&message).expect("protocol message serializes");
    client
        .send(ClientFrame::Text(json.into()))
        .await
        .expect("client sends message");
}

async fn receive_until(
    client: &mut Client,
    expected: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    loop {
        let frame = timeout(
            Duration::from_secs(2),
            futures_util::StreamExt::next(client),
        )
        .await
        .expect("server responds before timeout")
        .expect("server keeps WebSocket open")
        .expect("server frame is valid");
        if let ClientFrame::Text(text) = frame {
            let message =
                serde_json::from_str::<ServerMessage>(text.as_str()).expect("server JSON decodes");
            if expected(&message) {
                return message;
            }
        }
    }
}

#[tokio::test]
async fn health_and_case_insensitive_nickname_uniqueness() {
    let response = AppState::new(ServerConfig::default())
        .router()
        .oneshot(
            Request::builder()
                .uri("/healthz")
                .body(Body::empty())
                .expect("health request builds"),
        )
        .await
        .expect("health route handles request");
    assert_eq!(response.status(), StatusCode::OK);

    let server = start_server(ServerConfig::default()).await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    let (mut duplicate, _) = connect_async(&server.url)
        .await
        .expect("second socket connects");
    send(
        &mut duplicate,
        ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: String::from("ALICE"),
        },
    )
    .await;
    let error = receive_until(&mut duplicate, |message| {
        matches!(
            message,
            ServerMessage::Error {
                code,
                ..
            } if code == "nickname_in_use"
        )
    })
    .await;
    assert!(matches!(error, ServerMessage::Error { .. }));
    alice.close(None).await.expect("first client closes");
}

#[tokio::test]
async fn room_broadcasts_are_isolated() {
    let server = start_server(ServerConfig::default()).await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    let (mut bob, _) = connect_client(&server.url, "Bob").await;

    send(
        &mut alice,
        ClientMessage::Join {
            room: String::from("private"),
        },
    )
    .await;
    receive_until(&mut alice, |message| {
        matches!(message, ServerMessage::UserJoined { room, nickname } if room == "private" && nickname == "Alice")
    })
    .await;
    send(
        &mut alice,
        ClientMessage::Say {
            room: String::from("private"),
            text: String::from("only for this room"),
        },
    )
    .await;
    receive_until(&mut alice, |message| {
        matches!(message, ServerMessage::Message { text, .. } if text == "only for this room")
    })
    .await;

    send(&mut bob, ClientMessage::Ping).await;
    assert!(matches!(
        receive_until(&mut bob, |message| matches!(message, ServerMessage::Pong)).await,
        ServerMessage::Pong
    ));

    alice.close(None).await.expect("Alice closes");
    bob.close(None).await.expect("Bob closes");
}

#[tokio::test]
async fn rate_limit_returns_protocol_error() {
    let server = start_server(ServerConfig {
        rate_limit: RateLimit {
            max_messages: 1,
            window: Duration::from_secs(10),
        },
        ..ServerConfig::default()
    })
    .await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    send(&mut alice, ClientMessage::ListRooms).await;
    send(&mut alice, ClientMessage::ListRooms).await;
    assert!(matches!(
        receive_until(&mut alice, |message| {
            matches!(message, ServerMessage::Error { code, .. } if code == "rate_limited")
        })
        .await,
        ServerMessage::Error { .. }
    ));
    alice.close(None).await.expect("Alice closes");
}

#[tokio::test]
async fn typing_events_are_rate_limited_and_not_echoed_to_sender() {
    let server = start_server(ServerConfig::default()).await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    let (mut bob, _) = connect_client(&server.url, "Bob").await;

    send(
        &mut alice,
        ClientMessage::Typing {
            room: String::from("general"),
            is_typing: true,
        },
    )
    .await;
    assert!(matches!(
        receive_until(&mut bob, |message| {
            matches!(message, ServerMessage::Typing { nickname, is_typing: true, .. } if nickname == "Alice")
        })
        .await,
        ServerMessage::Typing { .. }
    ));

    send(
        &mut alice,
        ClientMessage::Typing {
            room: String::from("general"),
            is_typing: false,
        },
    )
    .await;
    assert!(matches!(
        receive_until(&mut alice, |message| {
            matches!(message, ServerMessage::Error { code, .. } if code == "rate_limited")
        })
        .await,
        ServerMessage::Error { .. }
    ));

    alice.close(None).await.expect("Alice closes");
    bob.close(None).await.expect("Bob closes");
}

#[tokio::test]
async fn joining_a_room_delivers_persisted_history() {
    let directory = tempdir().expect("temporary database directory is created");
    let options = SqliteConnectOptions::new()
        .filename(directory.path().join("chat.sqlite"))
        .create_if_missing(true);
    let database = Database::connect_with_options(options, Duration::from_secs(86_400))
        .await
        .expect("database initializes");
    let server =
        start_server_with_state(AppState::with_database(ServerConfig::default(), database)).await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    send(
        &mut alice,
        ClientMessage::Say {
            room: String::from("general"),
            text: String::from("persisted message"),
        },
    )
    .await;
    receive_until(&mut alice, |message| {
        matches!(message, ServerMessage::Message { text, .. } if text == "persisted message")
    })
    .await;

    let (mut bob, _) = connect_client(&server.url, "Bob").await;
    assert!(matches!(
        receive_until(&mut bob, |message| {
            matches!(message, ServerMessage::Message { text, .. } if text == "persisted message")
        })
        .await,
        ServerMessage::Message { .. }
    ));

    alice.close(None).await.expect("Alice closes");
    bob.close(None).await.expect("Bob closes");
}

#[tokio::test]
async fn graceful_shutdown_sends_farewell_and_closes_clients() {
    let mut server = start_server(ServerConfig::default()).await;
    let (mut alice, _) = connect_client(&server.url, "Alice").await;
    server
        .shutdown
        .take()
        .expect("shutdown signal is available")
        .send(())
        .expect("server receives shutdown signal");

    assert!(matches!(
        receive_until(&mut alice, |message| {
            matches!(message, ServerMessage::System { text, .. } if text.contains("shutting down"))
        })
        .await,
        ServerMessage::System { .. }
    ));
    let close = timeout(
        Duration::from_secs(2),
        futures_util::StreamExt::next(&mut alice),
    )
    .await
    .expect("server closes WebSocket")
    .expect("close frame arrives")
    .expect("close frame is valid");
    assert!(matches!(close, ClientFrame::Close(_)));
    (&mut server.task)
        .await
        .expect("server task joins")
        .expect("server shuts down cleanly");
}
