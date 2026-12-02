#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Types partages et validation du protocole RustChat.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

/// Version du protocole echangee lors de la connexion.
pub const PROTOCOL_VERSION: u16 = 1;
/// Taille maximale d'une trame WebSocket, en octets.
pub const MAX_FRAME_SIZE: usize = 8 * 1024;

/// Erreurs possibles lors de la validation des donnees utilisateur.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    /// Le pseudo ne respecte pas les contraintes de longueur ou de caracteres.
    #[error("invalid nickname")]
    InvalidNickname,
    /// Le nom du salon ne respecte pas les contraintes de longueur ou de caracteres.
    #[error("invalid room")]
    InvalidRoom,
    /// Le message est vide, trop long ou contient un caractere de controle.
    #[error("invalid message")]
    InvalidMessage,
}

/// Valide un pseudo RustChat.
pub fn validate_nickname(value: &str) -> Result<(), ValidationError> {
    validate_ascii_identifier(
        value,
        2,
        24,
        ValidationError::InvalidNickname,
        |character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'),
    )
}

/// Valide un nom de salon RustChat.
pub fn validate_room(value: &str) -> Result<(), ValidationError> {
    validate_ascii_identifier(value, 1, 32, ValidationError::InvalidRoom, |character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || matches!(character, '_' | '-')
    })
}

/// Valide et normalise un message utilisateur.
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

/// Message envoye par un client au serveur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Demande l'ouverture d'une session.
    Hello {
        /// Version du protocole attendue par le client.
        protocol: u16,
        /// Pseudo demande par le client.
        nickname: String,
    },
    /// Rejoint un salon.
    Join {
        /// Nom du salon a rejoindre.
        room: String,
    },
    /// Quitte un salon.
    Leave {
        /// Nom du salon a quitter.
        room: String,
    },
    /// Publie un message dans un salon.
    Say {
        /// Nom du salon cible.
        room: String,
        /// Contenu du message.
        text: String,
    },
    /// Change de pseudo.
    Nick {
        /// Nouveau pseudo demande.
        nickname: String,
    },
    /// Demande la liste des salons.
    ListRooms,
    /// Demande la liste des utilisateurs d'un salon.
    ListUsers {
        /// Nom du salon interroge.
        room: String,
    },
    /// Verifie que la connexion est vivante.
    Ping,
}

/// Message envoye par le serveur a un client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Confirme l'ouverture d'une session.
    Welcome {
        /// Identifiant stable de l'utilisateur.
        user_id: Uuid,
        /// Version de protocole acceptee.
        protocol: u16,
        /// Message d'accueil du serveur.
        motd: String,
    },
    /// Message de conversation.
    Message {
        /// Identifiant unique du message.
        id: Uuid,
        /// Salon du message.
        room: String,
        /// Auteur du message.
        from: String,
        /// Contenu du message.
        text: String,
        /// Horodatage ISO 8601 du message.
        ts: String,
    },
    /// Message systeme, eventuellement associe a un salon.
    System {
        /// Salon concerne, s'il y en a un.
        room: Option<String>,
        /// Contenu du message systeme.
        text: String,
        /// Horodatage ISO 8601.
        ts: String,
    },
    /// Signale l'arrivee d'un utilisateur.
    UserJoined {
        /// Salon rejoint.
        room: String,
        /// Pseudo de l'utilisateur arrive.
        nickname: String,
    },
    /// Signale le depart d'un utilisateur.
    UserLeft {
        /// Salon quitte.
        room: String,
        /// Pseudo de l'utilisateur parti.
        nickname: String,
    },
    /// Confirme un changement de pseudo.
    NickChanged {
        /// Ancien pseudo.
        old: String,
        /// Nouveau pseudo.
        new: String,
    },
    /// Retourne les salons connus.
    Rooms {
        /// Noms des salons connus.
        rooms: Vec<String>,
    },
    /// Retourne les utilisateurs d'un salon.
    Users {
        /// Salon interroge.
        room: String,
        /// Pseudos presents dans le salon.
        users: Vec<String>,
    },
    /// Retourne une erreur protocolaire.
    Error {
        /// Code machine de l'erreur.
        code: String,
        /// Description lisible de l'erreur.
        message: String,
    },
    /// Signale l'expulsion du client.
    Kicked {
        /// Motif de l'expulsion.
        reason: String,
    },
    /// Diffuse une annonce administrative.
    Announcement {
        /// Contenu de l'annonce.
        text: String,
        /// Horodatage ISO 8601.
        ts: String,
    },
    /// Reponse au ping applicatif.
    Pong,
}

/// Encode un message client au format JSON.
pub fn encode_client_message(message: &ClientMessage) -> Result<String, serde_json::Error> {
    serde_json::to_string(message)
}

/// Decode un message client depuis du JSON.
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
