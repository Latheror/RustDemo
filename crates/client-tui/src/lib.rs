#![forbid(unsafe_code)]

//! Testable state, updates, and rendering for the RustChat terminal client.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Position},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
};
use rustchat_common::{ClientMessage, ServerMessage, validate_nickname, validate_room};

const MAX_DISPLAYED_MESSAGES: usize = 1_000;

/// One line shown in the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    /// Room associated with the line.
    pub room: String,
    /// Display name shown before the message.
    pub author: String,
    /// User-visible line content.
    pub text: String,
    /// Timestamp supplied by the server, or empty for a local status line.
    pub timestamp: String,
}

/// Current connection state shown in the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// Opening a new WebSocket or retrying after a failure.
    Connecting,
    /// WebSocket is active and protocol messages can be sent.
    Connected,
    /// WebSocket was lost and the client will retry.
    Reconnecting(String),
}

/// Mutable UI state, independent of terminal I/O.
#[derive(Debug)]
pub struct AppState {
    /// Current nickname.
    pub nickname: String,
    /// Room currently displayed and targeted by unqualified messages.
    pub active_room: String,
    /// Rooms available for Tab switching.
    pub rooms: Vec<String>,
    /// Nicknames currently listed in the active room.
    pub users: Vec<String>,
    /// Conversation and system lines in arrival order.
    pub messages: VecDeque<ChatLine>,
    /// Input characters; cursor is measured in Unicode scalar values.
    pub input: Vec<char>,
    /// Input cursor position.
    pub cursor: usize,
    /// Number of visible message lines to scroll from the top.
    pub scroll: usize,
    /// Current network status.
    pub status: ConnectionStatus,
    /// Whether the main loop should exit.
    pub should_quit: bool,
    last_ping: Option<Instant>,
    latency: Option<Duration>,
}

/// Events interpreted by the pure state update function.
#[derive(Debug)]
pub enum Action {
    /// A keyboard event from crossterm.
    Key(KeyEvent),
    /// A protocol message received from the server.
    Server(ServerMessage),
    /// A successful WebSocket connection was opened.
    Connected,
    /// A WebSocket connection was closed.
    Disconnected(String),
    /// Periodic UI/network tick.
    Tick,
}

impl AppState {
    /// Creates an initial client state for the requested nickname and room.
    pub fn new(nickname: impl Into<String>, room: impl Into<String>) -> Self {
        let room = room.into();
        Self {
            nickname: nickname.into(),
            active_room: room.clone(),
            rooms: vec![room],
            users: Vec::new(),
            messages: VecDeque::new(),
            input: Vec::new(),
            cursor: 0,
            scroll: 0,
            status: ConnectionStatus::Connecting,
            should_quit: false,
            last_ping: None,
            latency: None,
        }
    }

    fn add_line(&mut self, room: &str, author: &str, text: String, timestamp: String) {
        self.messages.push_back(ChatLine {
            room: room.to_owned(),
            author: author.to_owned(),
            text,
            timestamp,
        });
        while self.messages.len() > MAX_DISPLAYED_MESSAGES {
            self.messages.pop_front();
        }
    }

    fn add_local_line(&mut self, text: impl Into<String>) {
        self.add_line(
            &self.active_room.clone(),
            "system",
            text.into(),
            String::new(),
        );
    }

    fn submit_input(&mut self) -> Vec<ClientMessage> {
        let text = self.input.iter().collect::<String>();
        self.input.clear();
        self.cursor = 0;
        if text.trim().is_empty() {
            return Vec::new();
        }
        if let Some(command) = text.strip_prefix('/') {
            return self.command(command);
        }
        vec![ClientMessage::Say {
            room: self.active_room.clone(),
            text,
        }]
    }

    fn command(&mut self, input: &str) -> Vec<ClientMessage> {
        let mut words = input.split_whitespace();
        let Some(command) = words.next() else {
            return Vec::new();
        };
        match command.to_ascii_lowercase().as_str() {
            "nick" => {
                let Some(nickname) = words.next() else {
                    self.add_local_line("Usage: /nick <nickname>");
                    return Vec::new();
                };
                if validate_nickname(nickname).is_err() {
                    self.add_local_line("Invalid nickname.");
                    return Vec::new();
                }
                vec![ClientMessage::Nick {
                    nickname: nickname.to_owned(),
                }]
            }
            "join" => {
                let Some(room) = words.next() else {
                    self.add_local_line("Usage: /join <room>");
                    return Vec::new();
                };
                if validate_room(room).is_err() {
                    self.add_local_line("Invalid room name.");
                    return Vec::new();
                }
                self.active_room = room.to_owned();
                if !self.rooms.iter().any(|known| known == room) {
                    self.rooms.push(room.to_owned());
                    self.rooms.sort();
                }
                self.users.clear();
                vec![ClientMessage::Join {
                    room: room.to_owned(),
                }]
            }
            "leave" => {
                let room = words.next().unwrap_or(&self.active_room).to_owned();
                if room == self.active_room && self.rooms.len() == 1 {
                    self.add_local_line("You must remain in at least one room.");
                    return Vec::new();
                }
                let was_active = room == self.active_room;
                self.rooms.retain(|known| known != &room);
                if was_active {
                    self.active_room = self
                        .rooms
                        .first()
                        .cloned()
                        .unwrap_or_else(|| String::from("general"));
                }
                self.users.clear();
                vec![ClientMessage::Leave { room }]
            }
            "rooms" => vec![ClientMessage::ListRooms],
            "users" => vec![ClientMessage::ListUsers {
                room: words.next().unwrap_or(&self.active_room).to_owned(),
            }],
            "quit" => {
                self.should_quit = true;
                Vec::new()
            }
            "help" => {
                self.add_local_line(
                    "/nick <name>  /join <room>  /leave [room]  /rooms  /users [room]  /quit",
                );
                Vec::new()
            }
            _ => {
                self.add_local_line("Unknown command. Use /help to see available commands.");
                Vec::new()
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> Vec<ClientMessage> {
        if key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c' | 'C'))
        {
            self.should_quit = true;
            return Vec::new();
        }
        match key.code {
            KeyCode::Enter => return self.submit_input(),
            KeyCode::Tab => {
                if self.rooms.is_empty() {
                    return Vec::new();
                }
                let current = self
                    .rooms
                    .iter()
                    .position(|room| room == &self.active_room)
                    .unwrap_or(0);
                let next = (current + 1) % self.rooms.len();
                let room = self.rooms[next].clone();
                self.active_room.clone_from(&room);
                self.users.clear();
                return vec![
                    ClientMessage::Join { room: room.clone() },
                    ClientMessage::ListUsers { room },
                ];
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.input.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.input.len(),
            KeyCode::Backspace if self.cursor > 0 => {
                self.input.remove(self.cursor - 1);
                self.cursor -= 1;
            }
            KeyCode::Delete if self.cursor < self.input.len() => {
                self.input.remove(self.cursor);
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_add(5),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(5),
            KeyCode::Char(character)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                    && !character.is_control() =>
            {
                self.input.insert(self.cursor, character);
                self.cursor += 1;
            }
            _ => {}
        }
        Vec::new()
    }
}

/// Applies an action and returns protocol messages to send to the network task.
pub fn update(state: &mut AppState, action: Action) -> Vec<ClientMessage> {
    match action {
        Action::Key(key) => {
            let commands = state.handle_key(key);
            if matches!(state.status, ConnectionStatus::Connected) || commands.is_empty() {
                commands
            } else {
                state.add_local_line("Not connected; command was not sent.");
                Vec::new()
            }
        }
        Action::Connected => {
            state.status = ConnectionStatus::Connecting;
            state.add_local_line("WebSocket connected; waiting for Welcome.");
            Vec::new()
        }
        Action::Disconnected(reason) => {
            state.status = ConnectionStatus::Reconnecting(reason.clone());
            state.add_local_line(format!("Disconnected: {reason}"));
            Vec::new()
        }
        Action::Tick => {
            if matches!(state.status, ConnectionStatus::Connected)
                && state
                    .last_ping
                    .is_none_or(|sent| sent.elapsed() >= Duration::from_secs(10))
            {
                state.last_ping = Some(Instant::now());
                vec![ClientMessage::Ping]
            } else {
                Vec::new()
            }
        }
        Action::Server(message) => {
            let mut commands = Vec::new();
            match message {
                ServerMessage::Welcome { motd, .. } => {
                    state.status = ConnectionStatus::Connected;
                    state.add_local_line(motd);
                    if state.active_room != "general" {
                        commands.push(ClientMessage::Join {
                            room: state.active_room.clone(),
                        });
                    }
                    commands.push(ClientMessage::ListRooms);
                    commands.push(ClientMessage::ListUsers {
                        room: state.active_room.clone(),
                    });
                }
                ServerMessage::Message {
                    room,
                    from,
                    text,
                    ts,
                    ..
                } => state.add_line(&room, &from, text, ts),
                ServerMessage::System { room, text, ts } => {
                    if room.as_ref().is_none_or(|room| room == &state.active_room) {
                        let target_room = room.unwrap_or_else(|| state.active_room.clone());
                        state.add_line(&target_room, "system", text, ts);
                    }
                }
                ServerMessage::UserJoined { room, nickname } => {
                    if room == state.active_room && !state.users.contains(&nickname) {
                        state.users.push(nickname.clone());
                        state.users.sort_by_key(|user| user.to_lowercase());
                    }
                    state.add_line(
                        &room,
                        "system",
                        format!("{nickname} joined."),
                        String::new(),
                    );
                }
                ServerMessage::UserLeft { room, nickname } => {
                    if room == state.active_room {
                        state.users.retain(|user| user != &nickname);
                    }
                    state.add_line(&room, "system", format!("{nickname} left."), String::new());
                }
                ServerMessage::NickChanged { old, new } => {
                    for user in &mut state.users {
                        if user == &old {
                            user.clone_from(&new);
                        }
                    }
                    if state.nickname == old {
                        state.nickname.clone_from(&new);
                    }
                    state.add_local_line(format!("{old} is now known as {new}."));
                }
                ServerMessage::Rooms { rooms } => {
                    state.rooms = rooms;
                    if !state.rooms.contains(&state.active_room) {
                        state.rooms.push(state.active_room.clone());
                    }
                    state.rooms.sort();
                    state.rooms.dedup();
                }
                ServerMessage::Users { room, users } => {
                    if room == state.active_room {
                        state.users = users;
                        state.users.sort_by_key(|user| user.to_lowercase());
                    }
                }
                ServerMessage::Error { code, message } => {
                    state.add_local_line(format!("Error ({code}): {message}"));
                }
                ServerMessage::Kicked { reason } => {
                    state.add_local_line(format!("You were kicked: {reason}"));
                    state.status = ConnectionStatus::Reconnecting(String::from("kicked"));
                    state.should_quit = true;
                }
                ServerMessage::Announcement { text, ts } => {
                    state.add_line("", "announcement", text, ts);
                }
                ServerMessage::Pong => {
                    if let Some(sent) = state.last_ping.take() {
                        state.latency = Some(sent.elapsed());
                    }
                }
            }
            commands
        }
    }
}

/// Draws the client state using ratatui, without performing terminal I/O.
pub fn view(frame: &mut Frame<'_>, state: &AppState) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(6),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(frame.area());
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(26)])
        .split(vertical[0]);
    let side = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(45), Constraint::Percentage(55)])
        .split(columns[1]);

    let lines = state
        .messages
        .iter()
        .filter(|message| message.room.is_empty() || message.room == state.active_room)
        .map(|message| {
            let time = if message.timestamp.is_empty() {
                String::new()
            } else {
                let time = message
                    .timestamp
                    .chars()
                    .rev()
                    .take(8)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>();
                format!("{time} ")
            };
            Line::from(vec![
                Span::styled(time, Style::default().fg(Color::DarkGray)),
                Span::styled(
                    format!("{}: ", message.author),
                    Style::default()
                        .fg(nickname_color(&message.author))
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(message.text.clone()),
            ])
        })
        .collect::<Vec<_>>();
    let conversation = if lines.is_empty() {
        Paragraph::new("No messages yet.")
    } else {
        Paragraph::new(lines)
    };
    let visible_lines = usize::from(columns[0].height.saturating_sub(2));
    let max_scroll = state.messages.len().saturating_sub(visible_lines);
    let scroll_from_top = max_scroll.saturating_sub(state.scroll);
    frame.render_widget(
        conversation
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(format!(" #{} ", state.active_room)),
            )
            .wrap(Wrap { trim: false })
            .scroll((count_u16(scroll_from_top), 0)),
        columns[0],
    );

    let rooms = state
        .rooms
        .iter()
        .map(|room| {
            let prefix = if room == &state.active_room {
                "› "
            } else {
                "  "
            };
            ListItem::new(format!("{prefix}{room}"))
        })
        .collect::<Vec<_>>();
    frame.render_widget(
        List::new(rooms).block(Block::default().borders(Borders::ALL).title(" Rooms ")),
        side[0],
    );
    let users = state
        .users
        .iter()
        .map(|user| ListItem::new(user.as_str()))
        .collect::<Vec<_>>();
    frame.render_widget(
        List::new(users).block(Block::default().borders(Borders::ALL).title(" Users ")),
        side[1],
    );

    let input_width = usize::from(vertical[1].width.saturating_sub(2)).max(1);
    let visible_start = state.cursor.saturating_sub(input_width.saturating_sub(1));
    let visible_end = visible_start
        .saturating_add(input_width)
        .min(state.input.len());
    let input = state.input[visible_start..visible_end]
        .iter()
        .collect::<String>();
    frame.render_widget(
        Paragraph::new(input).block(Block::default().borders(Borders::ALL).title(" Message ")),
        vertical[1],
    );
    let cursor_x = vertical[1]
        .x
        .saturating_add(1)
        .saturating_add(count_u16(state.cursor.saturating_sub(visible_start)))
        .min(vertical[1].right().saturating_sub(2));
    frame.set_cursor_position(Position::new(cursor_x, vertical[1].y.saturating_add(1)));

    let status = match &state.status {
        ConnectionStatus::Connecting => String::from("Connecting"),
        ConnectionStatus::Connected => match state.latency {
            Some(latency) => format!("Connected · {} ms", latency.as_millis()),
            None => String::from("Connected"),
        },
        ConnectionStatus::Reconnecting(reason) => format!("Reconnecting: {reason}"),
    };
    frame.render_widget(
        Paragraph::new(format!(
            "{status}  |  Enter send · Tab switch room · PgUp/PgDn scroll · /help · Ctrl+C quit"
        ))
        .style(Style::default().fg(Color::Gray)),
        vertical[2],
    );
}

fn nickname_color(nickname: &str) -> Color {
    let hash = nickname.bytes().fold(0_u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    match hash % 6 {
        0 => Color::Cyan,
        1 => Color::Green,
        2 => Color::Magenta,
        3 => Color::Yellow,
        4 => Color::LightBlue,
        _ => Color::LightGreen,
    }
}

fn count_u16(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

#[cfg(test)]
fn terminal_snapshot(buffer: &ratatui::buffer::Buffer) -> String {
    let area = buffer.area;
    (area.y..area.bottom())
        .map(|y| {
            let mut line = String::new();
            for x in area.x..area.right() {
                line.push_str(buffer[(x, y)].symbol());
            }
            line.trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> Action {
        Action::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn enter_text(state: &mut AppState, value: &str) {
        for character in value.chars() {
            update(state, key(KeyCode::Char(character)));
        }
    }

    fn connected_state() -> AppState {
        let mut state = AppState::new("Alice", "general");
        state.status = ConnectionStatus::Connected;
        state
    }

    #[test]
    fn enter_sends_message_to_active_room_and_clears_input() {
        let mut state = connected_state();
        enter_text(&mut state, "hello");
        let messages = update(&mut state, key(KeyCode::Enter));
        assert_eq!(
            messages,
            vec![ClientMessage::Say {
                room: String::from("general"),
                text: String::from("hello"),
            }]
        );
        assert!(state.input.is_empty());
        assert_eq!(state.cursor, 0);
    }

    #[test]
    fn slash_commands_translate_to_protocol_messages() {
        let mut state = connected_state();
        enter_text(&mut state, "/join rust");
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![ClientMessage::Join {
                room: String::from("rust"),
            }]
        );
        assert_eq!(state.active_room, "rust");

        enter_text(&mut state, "/nick Alice2");
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![ClientMessage::Nick {
                nickname: String::from("Alice2"),
            }]
        );
        enter_text(&mut state, "/rooms");
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![ClientMessage::ListRooms]
        );
        enter_text(&mut state, "/users");
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![ClientMessage::ListUsers {
                room: String::from("rust"),
            }]
        );
    }

    #[test]
    fn leave_help_and_quit_commands_update_the_local_state() {
        let mut state = connected_state();
        enter_text(&mut state, "/join rust");
        update(&mut state, key(KeyCode::Enter));
        enter_text(&mut state, "/leave rust");
        assert_eq!(
            update(&mut state, key(KeyCode::Enter)),
            vec![ClientMessage::Leave {
                room: String::from("rust"),
            }]
        );
        assert_eq!(state.active_room, "general");
        assert!(!state.rooms.iter().any(|room| room == "rust"));

        enter_text(&mut state, "/help");
        update(&mut state, key(KeyCode::Enter));
        assert!(
            state
                .messages
                .back()
                .is_some_and(|line| line.text.contains("/nick"))
        );
        enter_text(&mut state, "/quit");
        update(&mut state, key(KeyCode::Enter));
        assert!(state.should_quit);
    }

    #[test]
    fn input_cursor_supports_arrows_home_end_and_delete() {
        let mut state = AppState::new("Alice", "general");
        enter_text(&mut state, "ac");
        update(&mut state, key(KeyCode::Left));
        update(&mut state, key(KeyCode::Char('b')));
        assert_eq!(state.input.iter().collect::<String>(), "abc");
        update(&mut state, key(KeyCode::Home));
        update(&mut state, key(KeyCode::Delete));
        assert_eq!(state.input.iter().collect::<String>(), "bc");
        update(&mut state, key(KeyCode::End));
        update(&mut state, key(KeyCode::Backspace));
        assert_eq!(state.input.iter().collect::<String>(), "b");
    }

    #[test]
    fn tab_switches_rooms_and_paging_updates_scroll() {
        let mut state = connected_state();
        state.rooms.push(String::from("rust"));
        let commands = update(&mut state, key(KeyCode::Tab));
        assert_eq!(state.active_room, "rust");
        assert_eq!(commands.len(), 2);
        update(&mut state, key(KeyCode::PageUp));
        assert_eq!(state.scroll, 5);
        update(&mut state, key(KeyCode::PageDown));
        assert_eq!(state.scroll, 0);
    }

    #[test]
    fn ticks_send_heartbeat_and_ctrl_c_quits() {
        let mut state = connected_state();
        assert_eq!(update(&mut state, Action::Tick), vec![ClientMessage::Ping]);
        assert!(update(&mut state, Action::Tick).is_empty());
        update(&mut state, Action::Server(ServerMessage::Pong));
        assert!(state.latency.is_some());
        update(
            &mut state,
            Action::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
        );
        assert!(state.should_quit);
    }

    #[test]
    fn test_backend_renders_initial_conversation() {
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = ratatui::Terminal::new(backend).expect("test terminal creates");
        let state = AppState::new("Alice", "general");
        terminal
            .draw(|frame| view(frame, &state))
            .expect("initial state renders");
        insta::assert_snapshot!(terminal_snapshot(terminal.backend().buffer()));
    }

    #[test]
    fn test_backend_renders_conversation_users_and_reconnecting_state() {
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = ratatui::Terminal::new(backend).expect("test terminal creates");
        let mut state = AppState::new("Alice", "general");
        state.rooms.push(String::from("rust"));
        state.users = vec![String::from("Alice"), String::from("Bob")];
        state.messages.push_back(ChatLine {
            room: String::from("general"),
            author: String::from("Bob"),
            text: String::from("Hello Alice"),
            timestamp: String::from("2026-01-01T10:20:30Z"),
        });
        state.status = ConnectionStatus::Reconnecting(String::from("network unavailable"));
        terminal
            .draw(|frame| view(frame, &state))
            .expect("conversation state renders");
        insta::assert_snapshot!(terminal_snapshot(terminal.backend().buffer()));
    }
}
