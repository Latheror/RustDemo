# Database

RustChat uses SQLite through SQLx. Startup opens `DATABASE_URL`, enables file creation, applies embedded migrations, ensures the `general` room exists, and starts a bounded single-writer task. The message path enqueues writes without awaiting disk I/O; read paths flush queued writes first when a consistent history/statistics snapshot is needed.

## Schema

```mermaid
erDiagram
    ROOMS ||--o{ MESSAGES : contains
    ROOMS {
        text name PK
        text created_at
    }
    MESSAGES {
        text id PK
        text room FK
        text nickname
        text content
        text created_at
    }
    CONNECTION_LOG {
        integer id PK
        text user_id
        text nickname
        text ip
        text connected_at
        text disconnected_at
        integer duration_seconds
    }
```

`connection_log` is an append-per-connection history; disconnection fills the end time and duration. It is intentionally not linked to persistent accounts because V1 has no account model.

## History and retention

Joining a room returns the most recent 50 messages in chronological order. Messages are persisted asynchronously, have UUIDv7 IDs, and use UTC RFC 3339 timestamps. `RUSTCHAT_RETENTION_DAYS` (default 30) queues a startup purge of older messages. Rooms and connection logs are not purged by this setting.

The writer queue is bounded at 1024 commands. A full or stopped queue is reported through `tracing::error!`; chat delivery does not wait on a disk write. Shutdown flushes pending commands. The database pool uses up to five connections for file databases and one connection for in-memory tests.

## Migrations and development

SQL migrations are under `crates/server/migrations/` and are embedded with `sqlx::migrate!`. The default database is `sqlite://rustchat.db`; development files are ignored by Git. To use a disposable in-memory database:

```powershell
$env:DATABASE_URL = 'sqlite::memory:'
```

Persistence and retention are tested with a temporary file database, including close/reopen behavior and the 50-message history cap.
