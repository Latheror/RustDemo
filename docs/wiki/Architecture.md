# Architecture

## Components

```mermaid
flowchart TB
    Common[rustchat-common<br/>JSON types and validation]
    Server[rustchat-server library<br/>Axum routes and AppState]
    Binary[Server binary<br/>clap configuration and signals]
    Store[(SQLite)]
    Writer[Bounded DB writer task]
    TUI[rustchat-client-tui<br/>update and view]
    Browser[Embedded admin dashboard]
    Common --> Server
    Common --> TUI
    Binary --> Server
    Server --> Writer --> Store
    TUI <-->|WebSocket JSON| Server
    Browser -->|Bearer REST and SSE| Server
```

The server is split into a library (`crates/server/src/lib.rs`) and a small executable (`src/main.rs`). Tests can build the router or start `serve` on a random local port. The SQLite implementation is isolated in `src/database.rs`; migrations are under `crates/server/migrations/`.

## Connection sequence

```mermaid
sequenceDiagram
    participant C as TUI
    participant S as Axum /ws
    participant R as Registry
    participant DB as SQLite
    C->>S: WebSocket upgrade
    C->>S: Hello(protocol, nickname)
    S->>S: validate protocol and nickname
    S->>R: reserve case-insensitive nickname
    S-->>C: Welcome(user_id, protocol, motd)
    S->>DB: queue connection record
    S-->>C: room history and UserJoined
```

## Message sequence

```mermaid
sequenceDiagram
    participant A as Sender
    participant S as Server
    participant Q as Room membership
    participant DB as SQLite writer
    participant B as Other room members
    A->>S: Say(room, text)
    S->>S: rate limit and validate content
    S->>DB: enqueue message without awaiting disk I/O
    S->>Q: snapshot recipient IDs
    S-->>B: Message(id, room, from, text, ts)
```

## Concurrency model

`AppState` is an `Arc`-backed cloneable handle. A Tokio `RwLock` protects short registry mutations and snapshots; no lock is held across an `.await`. Each socket has a bounded `mpsc` outbound queue. If a recipient queue is full, a watch signal asks that connection to close rather than allowing unbounded memory growth. Admin events use a bounded Tokio broadcast channel. SQLite writes are sent to a dedicated task through a bounded queue.

The TUI uses an Elm-like cycle: keyboard/network/tick events become `Action`s; `update` changes `AppState` and returns protocol commands; `view` renders the state. The async executable owns the `tokio::select!` event loop and all terminal/network I/O.

## Shutdown

Ctrl+C resolves Axum's graceful-shutdown future. Connected sockets receive a final system message and a close frame. Axum waits for upgraded connections to finish, after which the server flushes the SQLite write queue.

## Decisions

See [[ADR/0001-WebSocket-vs-TCP]], [[ADR/0002-Channels-and-Registry]], [[ADR/0003-SSE-Authentication]], and [[ADR/0004-SQLite-and-SQLx]].
