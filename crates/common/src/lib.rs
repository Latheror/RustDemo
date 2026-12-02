#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Shared types and validation for the RustChat protocol.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Protocol version exchanged during connection.
pub const PROTOCOL_VERSION: u16 = 2;
/// Maximum WebSocket frame size in bytes.
pub const MAX_FRAME_SIZE: usize = 8 * 1024;

/// Errors that can occur while validating user data.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// The nickname does not meet the length or character constraints.
    #[error("invalid nickname")]
    InvalidNickname,
    /// The room name does not meet the length or character constraints.
    #[error("invalid room")]
    InvalidRoom,
    /// The message is empty, too long, or contains a control character.
    #[error("invalid message")]
    InvalidMessage,
}

/// Validates a RustChat nickname.
pub fn validate_nickname(value: &str) -> Result<(), ValidationError> {
    validate_ascii_identifier(
        value,
        2,
        24,
        ValidationError::InvalidNickname,
        |character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'),
    )
}

/// Validates a RustChat room name.
pub fn validate_room(value: &str) -> Result<(), ValidationError> {
    validate_ascii_identifier(value, 1, 32, ValidationError::InvalidRoom, |character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '_' | '-')
    })
}

/// Validates and normalizes a user message.
pub fn validate_message(value: &str) -> Result<String, ValidationError> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > 2_000
        || trimmed.chars().any(char::is_control)
    {
        return Err(ValidationError::InvalidMessage);
    }
    Ok(trimmed.to_owned())
}

fn validate_ascii_identifier(
    value: &str,
    minimum: usize,
    maximum: usize,
    error: ValidationError,
    predicate: impl Fn(char) -> bool,
) -> Result<(), ValidationError> {
    let length = value.chars().count();
    if !(minimum..=maximum).contains(&length) || !value.chars().all(predicate) {
        return Err(error);
    }
    Ok(())
}

/// Message sent by a client to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Requests the opening of a session.
    Hello {
        /// Protocol version expected by the client.
        protocol: u16,
        /// Nickname requested by the client.
        nickname: String,
    },
    /// Joins a room.
    Join {
        /// Name of the room to join.
        room: String,
    },
    /// Leaves a room.
    Leave {
        /// Name of the room to leave.
        room: String,
    },
    /// Publishes a message in a room.
    Say {
        /// Target room name.
        room: String,
        /// Message content.
        text: String,
    },
    /// Changes the nickname.
    Nick {
        /// Requested new nickname.
        nickname: String,
    },
    /// Requests the list of rooms.
    ListRooms,
    /// Requests the list of users in a room.
    ListUsers {
        /// Name of the room to query.
        room: String,
    },
    /// Checks that the connection is alive.
    Ping,
    /// Broadcasts whether this client is typing in a room.
    Typing {
        /// Room where the user is composing a message.
        room: String,
        /// Whether the typing activity has started or stopped.
        is_typing: bool,
    },
}

/// Message sent by the server to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Confirms that a session was opened.
    Welcome {
        /// Stable user identifier.
        user_id: Uuid,
        /// Accepted protocol version.
        protocol: u16,
        /// Server welcome message.
        motd: String,
    },
    /// Conversation message.
    Message {
        /// Unique message identifier.
        id: Uuid,
        /// Message room.
        room: String,
        /// Message author.
        from: String,
        /// Message content.
        text: String,
        /// Message timestamp in ISO 8601 format.
        ts: String,
    },
    /// System message, optionally associated with a room.
    System {
        /// Affected room, if any.
        room: Option<String>,
        /// System message content.
        text: String,
        /// Timestamp in ISO 8601 format.
        ts: String,
    },
    /// Signals that a user joined.
    UserJoined {
        /// Joined room.
        room: String,
        /// Nickname of the user who joined.
        nickname: String,
    },
    /// Signals that a user left.
    UserLeft {
        /// Left room.
        room: String,
        /// Nickname of the user who left.
        nickname: String,
    },
    /// Confirms a nickname change.
    NickChanged {
        /// Previous nickname.
        old: String,
        /// New nickname.
        new: String,
    },
    /// Returns the known rooms.
    Rooms {
        /// Names of the known rooms.
        rooms: Vec<String>,
    },
    /// Returns the users in a room.
    Users {
        /// Queried room.
        room: String,
        /// Nicknames present in the room.
        users: Vec<String>,
    },
    /// Returns a protocol error.
    Error {
        /// Machine-readable error code.
        code: String,
        /// Human-readable error description.
        message: String,
    },
    /// Signals that the client was kicked.
    Kicked {
        /// Reason for the kick.
        reason: String,
    },
    /// Broadcasts an administrative announcement.
    Announcement {
        /// Announcement content.
        text: String,
        /// Timestamp in ISO 8601 format.
        ts: String,
    },
    /// Response to the application-level ping.
    Pong,
    /// Signals that a user started or stopped typing in a room.
    Typing {
        /// Room where the user is composing a message.
        room: String,
        /// Nickname of the user typing.
        nickname: String,
        /// Whether the typing activity has started or stopped.
        is_typing: bool,
    },
}

/// Encodes a client message as JSON.
pub fn encode_client_message(message: &ClientMessage) -> Result<String, serde_json::Error> {
    serde_json::to_string(message)
}

/// Decodes a client message from JSON.
pub fn decode_client_message(value: &str) -> Result<ClientMessage, serde_json::Error> {
    serde_json::from_str(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn message_is_trimmed() {
        assert_eq!(validate_message("  hello  "), Ok(String::from("hello")));
    }

    #[test]
    fn identifiers_reject_invalid_characters() {
        assert_eq!(
            validate_nickname("a b"),
            Err(ValidationError::InvalidNickname)
        );
        assert_eq!(validate_room("General"), Err(ValidationError::InvalidRoom));
    }

    #[test]
    fn protocol_round_trip() {
        let message = ClientMessage::Say {
            room: String::from("general"),
            text: String::from("hello"),
        };
        let encoded = encode_client_message(&message).expect("message is serializable");
        assert_eq!(decode_client_message(&encoded).ok(), Some(message));
    }

    #[test]
    fn typing_messages_round_trip() {
        let client = ClientMessage::Typing {
            room: String::from("general"),
            is_typing: true,
        };
        let json = encode_client_message(&client).expect("typing message serializes");
        assert_eq!(decode_client_message(&json).ok(), Some(client));

        let server = ServerMessage::Typing {
            room: String::from("general"),
            nickname: String::from("Alice"),
            is_typing: false,
        };
        let json = serde_json::to_string(&server).expect("server typing message serializes");
        let decoded = serde_json::from_str::<ServerMessage>(&json)
            .expect("server typing message deserializes");
        assert_eq!(decoded, server);
    }

    proptest! {
        #[test]
        fn nickname_validation_never_panics(value in any::<String>()) {
            let _ = validate_nickname(&value);
        }

        #[test]
        fn message_validation_never_panics(value in any::<String>()) {
            let _ = validate_message(&value);
        }

        #[test]
        fn client_messages_round_trip(room in "[a-z0-9_-]{1,32}", text in ".{1,30}") {
            let message = ClientMessage::Say { room, text };
            let json = serde_json::to_string(&message).expect("message is serializable");
            let decoded: ClientMessage = serde_json::from_str(&json).expect("message is valid JSON");
            prop_assert_eq!(decoded, message);
        }
    }
}
