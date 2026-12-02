#![forbid(unsafe_code)]

use std::{
    io::{self, Stdout},
    panic,
    time::Duration,
};

use anyhow::{Context, ensure};
use clap::Parser;
use crossterm::{
    event::{Event, EventStream, KeyEventKind},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use futures_util::{SinkExt, StreamExt};
use ratatui::{Terminal, backend::CrosstermBackend};
use rustchat_client_tui::{Action, AppState, update, view};
use rustchat_common::{
    ClientMessage, PROTOCOL_VERSION, ServerMessage, validate_nickname, validate_room,
};
use tokio::{
    net::TcpStream,
    sync::mpsc,
    time::{self, MissedTickBehavior},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async, tungstenite::protocol::Message,
};
type ClientSocket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, Parser)]
#[command(version, about = "RustChat terminal client")]
struct Args {
    /// WebSocket chat endpoint.
    #[arg(long, default_value = "ws://127.0.0.1:3000/ws")]
    server: String,
    /// Nickname to use in chat.
    #[arg(long, default_value = "Guest")]
    nick: String,
    /// Initial room.
    #[arg(long, default_value = "general")]
    room: String,
}

#[derive(Debug)]
enum NetworkEvent {
    Connected,
    Disconnected(String),
    Server(ServerMessage),
}

struct TerminalSession {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    active: bool,
}

impl TerminalSession {
    fn enter() -> anyhow::Result<Self> {
        enable_raw_mode().context("enable terminal raw mode")?;
        let mut stdout = io::stdout();
        if let Err(error) = execute!(stdout, EnterAlternateScreen) {
            let restore_error = disable_raw_mode().err();
            if let Some(restore_error) = restore_error {
                eprintln!("terminal raw-mode cleanup failed: {restore_error}");
            }
            return Err(error).context("enter alternate screen");
        }
        let backend = CrosstermBackend::new(stdout);
        match Terminal::new(backend) {
            Ok(terminal) => Ok(Self {
                terminal,
                active: true,
            }),
            Err(error) => {
                if let Err(restore_error) = disable_raw_mode() {
                    eprintln!("terminal raw-mode cleanup failed: {restore_error}");
                }
                if let Err(restore_error) = execute!(io::stdout(), LeaveAlternateScreen) {
                    eprintln!("terminal screen cleanup failed: {restore_error}");
                }
                Err(error).context("create terminal renderer")
            }
        }
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        let raw_mode = disable_raw_mode();
        let screen = execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture
        );
        let cursor = self.terminal.show_cursor();
        self.active = false;
        raw_mode?;
        screen?;
        cursor
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        if self.active {
            if let Err(error) = disable_raw_mode() {
                eprintln!("terminal raw-mode cleanup failed: {error}");
            }
            if let Err(error) = execute!(
                self.terminal.backend_mut(),
                LeaveAlternateScreen,
                crossterm::event::DisableMouseCapture
            ) {
                eprintln!("terminal screen cleanup failed: {error}");
            }
            self.active = false;
        }
    }
}

fn install_panic_hook() {
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(move |panic_info| {
        if let Err(error) = disable_raw_mode() {
            eprintln!("terminal raw-mode cleanup after panic failed: {error}");
        }
        if let Err(error) = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            crossterm::event::DisableMouseCapture,
            crossterm::cursor::Show
        ) {
            eprintln!("terminal screen cleanup after panic failed: {error}");
        }
        previous_hook(panic_info);
    }));
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    ensure!(
        args.server.starts_with("ws://"),
        "server must be a ws:// URL"
    );
    validate_nickname(&args.nick).context("invalid --nick")?;
    validate_room(&args.room).context("invalid --room")?;
    install_panic_hook();

    let mut terminal = TerminalSession::enter()?;
    let (network_events_tx, mut network_events_rx) = mpsc::channel(256);
    let (commands_tx, commands_rx) = mpsc::channel(64);
    let network_task = tokio::spawn(network_loop(
        args.server,
        args.nick.clone(),
        commands_rx,
        network_events_tx,
    ));
    let mut state = AppState::new(args.nick, args.room);
    let run_result = run_event_loop(
        &mut terminal,
        &mut state,
        &mut network_events_rx,
        commands_tx,
    )
    .await;
    let restore_result = terminal.restore();
    run_result?;
    restore_result.context("restore terminal")?;
    network_task.await.context("join network worker")?;
    Ok(())
}

async fn run_event_loop(
    terminal: &mut TerminalSession,
    state: &mut AppState,
    network_events: &mut mpsc::Receiver<NetworkEvent>,
    commands: mpsc::Sender<ClientMessage>,
) -> anyhow::Result<()> {
    let mut keyboard = EventStream::new();
    let mut tick = time::interval(Duration::from_millis(250));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let action = tokio::select! {
            event = keyboard.next() => {
                match event {
                    Some(Ok(Event::Key(key))) if key.kind != KeyEventKind::Release => Some(Action::Key(key)),
                    Some(Ok(Event::Resize(_, _))) => None,
                    Some(Ok(_)) => None,
                    Some(Err(error)) => return Err(error).context("read terminal event"),
                    None => return Err(anyhow::anyhow!("terminal event stream ended")),
                }
            }
            event = network_events.recv() => {
                match event {
                    Some(NetworkEvent::Connected) => Some(Action::Connected),
                    Some(NetworkEvent::Disconnected(reason)) => Some(Action::Disconnected(reason)),
                    Some(NetworkEvent::Server(message)) => Some(Action::Server(message)),
                    None => Some(Action::Disconnected(String::from("network worker stopped"))),
                }
            }
            _ = tick.tick() => Some(Action::Tick),
        };
        if let Some(action) = action {
            for command in update(state, action) {
                if commands.send(command).await.is_err() {
                    update(
                        state,
                        Action::Disconnected(String::from("network worker stopped")),
                    );
                    break;
                }
            }
        }
        if network_events.is_closed() {
            state.should_quit = true;
        }
        terminal
            .terminal
            .draw(|frame| view(frame, state))
            .context("render terminal frame")?;
        if state.should_quit {
            break;
        }
    }
    Ok(())
}

async fn network_loop(
    server: String,
    nickname: String,
    mut commands: mpsc::Receiver<ClientMessage>,
    events: mpsc::Sender<NetworkEvent>,
) {
    let mut backoff = Duration::from_secs(1);
    let mut pending_commands = Vec::new();
    loop {
        let connection = connect_async(&server);
        let connected = tokio::select! {
            result = connection => result,
            command = commands.recv() => {
                match command {
                    Some(command) => pending_commands.push(command),
                    None => return,
                }
                continue;
            }
        };
        let (mut socket, _) = match connected {
            Ok(connection) => connection,
            Err(error) => {
                if events
                    .send(NetworkEvent::Disconnected(error.to_string()))
                    .await
                    .is_err()
                {
                    return;
                }
                if !wait_before_reconnect(backoff, &mut commands, &mut pending_commands).await {
                    return;
                }
                backoff = (backoff * 2).min(Duration::from_secs(30));
                continue;
            }
        };

        let connection_started = time::Instant::now();
        if events.send(NetworkEvent::Connected).await.is_err() {
            return;
        }
        let hello = ClientMessage::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: nickname.clone(),
        };
        if let Err(reason) = send_protocol(&mut socket, &hello).await {
            if events
                .send(NetworkEvent::Disconnected(reason))
                .await
                .is_err()
            {
                return;
            }
            continue;
        }

        let mut welcomed = false;
        let disconnect_reason = 'connection: loop {
            tokio::select! {
                command = commands.recv() => {
                    match command {
                        Some(command) if welcomed => {
                            if let Err(reason) = send_protocol(&mut socket, &command).await {
                                break 'connection reason;
                            }
                        }
                        Some(command) => pending_commands.push(command),
                        None => return,
                    }
                }
                frame = socket.next() => {
                    match frame {
                        Some(Ok(Message::Text(text))) => {
                            let message = match serde_json::from_str::<ServerMessage>(text.as_str()) {
                                Ok(message) => message,
                                Err(error) => break 'connection format!("invalid server protocol message: {error}"),
                            };
                            let received_welcome = matches!(message, ServerMessage::Welcome { .. });
                            let kicked = matches!(message, ServerMessage::Kicked { .. });
                            if events.send(NetworkEvent::Server(message)).await.is_err() {
                                return;
                            }
                            if received_welcome && !welcomed {
                                welcomed = true;
                                for command in std::mem::take(&mut pending_commands) {
                                    if let Err(reason) = send_protocol(&mut socket, &command).await {
                                        break 'connection reason;
                                    }
                                }
                            }
                            if kicked {
                                return;
                            }
                        }
                        Some(Ok(Message::Ping(payload))) => {
                            if let Err(error) = socket.send(Message::Pong(payload)).await {
                                break 'connection error.to_string();
                            }
                        }
                        Some(Ok(Message::Pong(_))) => {}
                        Some(Ok(Message::Close(frame))) => {
                            let reason = frame
                                .map(|frame| frame.reason.to_string())
                                .filter(|reason| !reason.is_empty())
                                .unwrap_or_else(|| String::from("server closed the connection"));
                            break 'connection reason;
                        }
                        Some(Ok(_)) => {}
                        Some(Err(error)) => break 'connection error.to_string(),
                        None => break 'connection String::from("server closed the connection"),
                    }
                }
            }
        };
        if events
            .send(NetworkEvent::Disconnected(disconnect_reason))
            .await
            .is_err()
        {
            return;
        }
        if connection_started.elapsed() >= Duration::from_secs(30) {
            backoff = Duration::from_secs(1);
        }
        if !wait_before_reconnect(backoff, &mut commands, &mut pending_commands).await {
            return;
        }
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

async fn send_protocol(socket: &mut ClientSocket, message: &ClientMessage) -> Result<(), String> {
    let json = serde_json::to_string(message).map_err(|error| error.to_string())?;
    socket
        .send(Message::Text(json.into()))
        .await
        .map_err(|error| error.to_string())
}

async fn wait_before_reconnect(
    backoff: Duration,
    commands: &mut mpsc::Receiver<ClientMessage>,
    pending: &mut Vec<ClientMessage>,
) -> bool {
    tokio::select! {
        _ = time::sleep(backoff) => true,
        command = commands.recv() => {
            match command {
                Some(command) => {
                    pending.push(command);
                    true
                }
                None => false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Action, AppState, NetworkEvent, network_loop, update};
    use rustchat_common::{ClientMessage, ServerMessage};
    use rustchat_server::{AppState as ServerAppState, ServerConfig, serve};
    use tokio::{
        net::TcpListener,
        sync::{mpsc, oneshot},
        time::timeout,
    };

    async fn receive_until(
        events: &mut mpsc::Receiver<NetworkEvent>,
        expected: impl Fn(&ServerMessage) -> bool,
    ) -> ServerMessage {
        timeout(Duration::from_secs(3), async {
            loop {
                match events
                    .recv()
                    .await
                    .expect("network event channel remains open")
                {
                    NetworkEvent::Server(message) if expected(&message) => return message,
                    NetworkEvent::Disconnected(reason) => {
                        panic!("network client disconnected: {reason}");
                    }
                    NetworkEvent::Connected | NetworkEvent::Server(_) => {}
                }
            }
        })
        .await
        .expect("expected network message arrives before timeout")
    }

    async fn acknowledge_welcome(
        events: &mut mpsc::Receiver<NetworkEvent>,
        state: &mut AppState,
        commands: &mpsc::Sender<ClientMessage>,
    ) {
        let welcome = receive_until(events, |message| {
            matches!(message, ServerMessage::Welcome { .. })
        })
        .await;
        for command in update(state, Action::Server(welcome)) {
            commands
                .send(command)
                .await
                .expect("network task accepts initial room commands");
        }
    }

    #[tokio::test]
    async fn two_clients_exchange_a_chat_message_over_the_network_loop() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("test server listener binds");
        let address = listener
            .local_addr()
            .expect("test server listener has an address");
        let (shutdown, shutdown_signal) = oneshot::channel();
        let server = tokio::spawn(serve(
            listener,
            ServerAppState::new(ServerConfig::default()),
            async move {
                let _ = shutdown_signal.await;
            },
        ));
        let url = format!("ws://{address}/ws");

        let (alice_commands, alice_command_rx) = mpsc::channel(16);
        let (alice_event_tx, mut alice_events) = mpsc::channel(64);
        let alice_task = tokio::spawn(network_loop(
            url.clone(),
            String::from("Alice"),
            alice_command_rx,
            alice_event_tx,
        ));
        let (bob_commands, bob_command_rx) = mpsc::channel(16);
        let (bob_event_tx, mut bob_events) = mpsc::channel(64);
        let bob_task = tokio::spawn(network_loop(
            url,
            String::from("Bob"),
            bob_command_rx,
            bob_event_tx,
        ));

        let mut alice_state = AppState::new("Alice", "general");
        let mut bob_state = AppState::new("Bob", "general");
        acknowledge_welcome(&mut alice_events, &mut alice_state, &alice_commands).await;
        acknowledge_welcome(&mut bob_events, &mut bob_state, &bob_commands).await;
        alice_commands
            .send(ClientMessage::Say {
                room: String::from("general"),
                text: String::from("hello from Alice"),
            })
            .await
            .expect("Alice message reaches her network task");
        assert!(matches!(
            receive_until(&mut bob_events, |message| {
                matches!(message, ServerMessage::Message { text, .. } if text == "hello from Alice")
            })
            .await,
            ServerMessage::Message { .. }
        ));

        drop(alice_commands);
        drop(bob_commands);
        alice_task.await.expect("Alice network task exits");
        bob_task.await.expect("Bob network task exits");
        shutdown.send(()).expect("test server receives shutdown");
        server
            .await
            .expect("test server task joins")
            .expect("test server shuts down");
    }
}
