//! SQLite persistence and its asynchronous write queue.

use std::{str::FromStr, time::Duration};

use chrono::{DateTime, Utc};
use rustchat_common::ServerMessage;
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions, sqlite::SqlitePoolOptions};
use tokio::sync::{mpsc, oneshot};
use tracing::error;
use uuid::Uuid;

const WRITE_QUEUE_CAPACITY: usize = 1_024;
const ROOM_HISTORY_LIMIT: i64 = 50;

/// Database pool and asynchronous writer for chat history and connection records.
#[derive(Clone)]
pub struct Database {
    pool: SqlitePool,
    writer: mpsc::Sender<WriteCommand>,
}

enum WriteCommand {
    Room {
        name: String,
        created_at: String,
    },
    Message {
        id: String,
        room: String,
        nickname: String,
        content: String,
        created_at: String,
    },
    Connected {
        user_id: String,
        nickname: String,
        ip: Option<String>,
        connected_at: String,
    },
    Disconnected {
        user_id: String,
        disconnected_at: String,
        duration_seconds: i64,
    },
    Purge {
        older_than: String,
    },
    Flush(oneshot::Sender<()>),
}

impl Database {
    /// Opens a SQLite database, applies migrations, and starts its write actor.
    pub async fn connect(database_url: &str, retention: Duration) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::from_str(database_url)?.create_if_missing(true);
        Self::connect_with_options(options, retention).await
    }

    /// Opens SQLite using explicit options; useful when embedding or testing the server.
    pub async fn connect_with_options(
        options: SqliteConnectOptions,
        retention: Duration,
    ) -> Result<Self, sqlx::Error> {
        let max_connections = if options.get_filename().to_string_lossy() == ":memory:" {
            1
        } else {
            5
        };
        let pool = SqlitePoolOptions::new()
            .max_connections(max_connections)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        sqlx::query("INSERT OR IGNORE INTO rooms (name, created_at) VALUES (?, ?)")
            .bind("general")
            .bind(Utc::now().to_rfc3339())
            .execute(&pool)
            .await?;

        let (writer, receiver) = mpsc::channel(WRITE_QUEUE_CAPACITY);
        tokio::spawn(run_writer(pool.clone(), receiver));
        let database = Self { pool, writer };
        let retention_seconds = i64::try_from(retention.as_secs()).unwrap_or(i64::MAX);
        let older_than = Utc::now() - chrono::Duration::seconds(retention_seconds);
        database.enqueue(WriteCommand::Purge {
            older_than: older_than.to_rfc3339(),
        });
        Ok(database)
    }

    /// Queues a newly created room for persistence without blocking chat handling.
    pub fn record_room(&self, name: &str) {
        self.enqueue(WriteCommand::Room {
            name: name.to_owned(),
            created_at: Utc::now().to_rfc3339(),
        });
    }

    /// Queues a chat message for persistence without awaiting database I/O.
    pub fn record_message(
        &self,
        id: Uuid,
        room: &str,
        nickname: &str,
        content: &str,
        created_at: &str,
    ) {
        self.enqueue(WriteCommand::Message {
            id: id.to_string(),
            room: room.to_owned(),
            nickname: nickname.to_owned(),
            content: content.to_owned(),
            created_at: created_at.to_owned(),
        });
    }

    /// Queues a connection record for persistence.
    pub fn record_connected(
        &self,
        user_id: Uuid,
        nickname: &str,
        ip: Option<String>,
        connected_at: DateTime<Utc>,
    ) {
        self.enqueue(WriteCommand::Connected {
            user_id: user_id.to_string(),
            nickname: nickname.to_owned(),
            ip,
            connected_at: connected_at.to_rfc3339(),
        });
    }

    /// Queues a disconnection update for persistence.
    pub fn record_disconnected(
        &self,
        user_id: Uuid,
        disconnected_at: DateTime<Utc>,
        duration: Duration,
    ) {
        let duration_seconds = i64::try_from(duration.as_secs()).unwrap_or(i64::MAX);
        self.enqueue(WriteCommand::Disconnected {
            user_id: user_id.to_string(),
            disconnected_at: disconnected_at.to_rfc3339(),
            duration_seconds,
        });
    }

    /// Returns up to 50 most recent messages in chronological order.
    pub async fn history(&self, room: &str) -> Result<Vec<ServerMessage>, sqlx::Error> {
        self.flush().await?;
        let mut rows = sqlx::query_as::<_, (String, String, String, String, String)>(
            "SELECT id, room, nickname, content, created_at FROM messages \
             WHERE room = ? ORDER BY created_at DESC, id DESC LIMIT ?",
        )
        .bind(room)
        .bind(ROOM_HISTORY_LIMIT)
        .fetch_all(&self.pool)
        .await?;
        rows.reverse();
        rows.into_iter()
            .map(|(id, room, from, text, ts)| {
                let id =
                    Uuid::parse_str(&id).map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
                Ok(ServerMessage::Message {
                    id,
                    room,
                    from,
                    text,
                    ts,
                })
            })
            .collect()
    }

    /// Waits until all previously queued writes have been attempted.
    pub async fn flush(&self) -> Result<(), sqlx::Error> {
        let (sender, receiver) = oneshot::channel();
        self.writer
            .send(WriteCommand::Flush(sender))
            .await
            .map_err(|_| sqlx::Error::PoolClosed)?;
        receiver.await.map_err(|_| sqlx::Error::PoolClosed)
    }

    fn enqueue(&self, command: WriteCommand) {
        if let Err(error) = self.writer.try_send(command) {
            match error {
                mpsc::error::TrySendError::Full(_) => {
                    error!("SQLite write queue is full; persistence command was rejected");
                }
                mpsc::error::TrySendError::Closed(_) => {
                    error!("SQLite writer has stopped; persistence command was rejected");
                }
            }
        }
    }
}

async fn run_writer(pool: SqlitePool, mut receiver: mpsc::Receiver<WriteCommand>) {
    while let Some(command) = receiver.recv().await {
        let result = match command {
            WriteCommand::Room { name, created_at } => {
                sqlx::query("INSERT OR IGNORE INTO rooms (name, created_at) VALUES (?, ?)")
                    .bind(name)
                    .bind(created_at)
                    .execute(&pool)
                    .await
                    .map(|_| ())
            }
            WriteCommand::Message {
                id,
                room,
                nickname,
                content,
                created_at,
            } => sqlx::query(
                "INSERT INTO messages (id, room, nickname, content, created_at) \
                     VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(room)
            .bind(nickname)
            .bind(content)
            .bind(created_at)
            .execute(&pool)
            .await
            .map(|_| ()),
            WriteCommand::Connected {
                user_id,
                nickname,
                ip,
                connected_at,
            } => sqlx::query(
                "INSERT INTO connection_log (user_id, nickname, ip, connected_at) \
                     VALUES (?, ?, ?, ?)",
            )
            .bind(user_id)
            .bind(nickname)
            .bind(ip)
            .bind(connected_at)
            .execute(&pool)
            .await
            .map(|_| ()),
            WriteCommand::Disconnected {
                user_id,
                disconnected_at,
                duration_seconds,
            } => sqlx::query(
                "UPDATE connection_log SET disconnected_at = ?, duration_seconds = ? \
                     WHERE user_id = ? AND disconnected_at IS NULL",
            )
            .bind(disconnected_at)
            .bind(duration_seconds)
            .bind(user_id)
            .execute(&pool)
            .await
            .map(|_| ()),
            WriteCommand::Purge { older_than } => {
                sqlx::query("DELETE FROM messages WHERE created_at < ?")
                    .bind(older_than)
                    .execute(&pool)
                    .await
                    .map(|_| ())
            }
            WriteCommand::Flush(sender) => {
                let _ = sender.send(());
                continue;
            }
        };
        if let Err(error) = result {
            error!(%error, "SQLite writer failed to persist a command");
        }
    }
}
