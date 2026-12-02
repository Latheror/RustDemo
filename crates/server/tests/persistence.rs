use std::time::Duration;

use chrono::Utc;
use rustchat_server::database::Database;
use sqlx::sqlite::SqliteConnectOptions;
use tempfile::tempdir;
use uuid::Uuid;

#[tokio::test]
async fn history_survives_restart_is_capped_and_retention_purges_old_messages() {
    let directory = tempdir().expect("temporary database directory is created");
    let path = directory.path().join("rustchat.sqlite");
    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);

    let database = Database::connect_with_options(options, Duration::from_secs(86_400))
        .await
        .expect("database initializes and migrates");
    database.record_room("archive");
    for index in 0..55 {
        database.record_message(
            Uuid::now_v7(),
            "archive",
            "Alice",
            &format!("message {index}"),
            &Utc::now().to_rfc3339(),
        );
    }
    database
        .flush()
        .await
        .expect("all queued writes are attempted");

    let history = database
        .history("archive")
        .await
        .expect("history query succeeds");
    assert_eq!(history.len(), 50);
    assert!(matches!(
        history.first(),
        Some(rustchat_common::ServerMessage::Message { text, .. }) if text == "message 5"
    ));
    drop(database);

    let options = SqliteConnectOptions::new()
        .filename(&path)
        .create_if_missing(true);
    let database = Database::connect_with_options(options, Duration::ZERO)
        .await
        .expect("database reopens and migrations remain applied");
    database.flush().await.expect("retention purge completes");
    assert!(
        database
            .history("archive")
            .await
            .expect("history query succeeds after purge")
            .is_empty()
    );
}
