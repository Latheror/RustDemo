# RustChat

RustChat is an educational real-time chat system in Rust: an Axum WebSocket server, SQLite persistence, a terminal client, and a web administration dashboard.

## Quick start (PowerShell)

In the server terminal:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In two separate client terminals:

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Alice --room general
```

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Bob --room general
```

Open `http://127.0.0.1:3000/admin` and enter the admin token to view stats, rooms, users, connections, live events, and moderation controls. The development token above must never be used on a public deployment.

In VS Code, run **Start server**, then run **Start client** twice; the task prompts for a nickname and opens each client in a new terminal.

## Essential commands

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --no-deps --workspace
node --test crates/server/tests/frontend/format.test.mjs
```

The server defaults to `127.0.0.1:3000`; `GET /healthz` is an unauthenticated health check. See [.env.example](.env.example) for settings and the wiki for the complete reference.

## Workspace

- `crates/common`: versioned JSON protocol and validation.
- `crates/server`: WebSocket and admin APIs, embedded dashboard, SQLite migrations/writer.
- `crates/client-tui`: reconnecting Ratatui client.
- `docs/wiki`: GitHub Wiki-compatible technical documentation.

## Wiki pages

- [Home](docs/wiki/Home.md)
- [Architecture](docs/wiki/Architecture.md)
- [Protocol](docs/wiki/Protocol.md)
- [Admin API](docs/wiki/Admin-API.md)
- [Dashboard](docs/wiki/Dashboard.md)
- [TUI client](docs/wiki/Client-TUI.md)
- [Database](docs/wiki/Database.md)
- [Configuration](docs/wiki/Configuration.md)
- [Security](docs/wiki/Security.md)
- [Tests](docs/wiki/Tests.md)
- [Development](docs/wiki/Development.md)
- [Deployment](docs/wiki/Deployment.md)
- [Rust concepts](docs/wiki/Rust-Concepts.md)
- [Roadmap](docs/wiki/Roadmap.md)
- [ADR 0001: WebSocket vs TCP](docs/wiki/ADR/0001-WebSocket-vs-TCP.md)
- [ADR 0002: Channels and registry](docs/wiki/ADR/0002-Channels-and-Registry.md)
- [ADR 0003: SSE authentication](docs/wiki/ADR/0003-SSE-Authentication.md)
- [ADR 0004: SQLite and SQLx](docs/wiki/ADR/0004-SQLite-and-SQLx.md)
- [ADR 0005: UTC and Chrono](docs/wiki/ADR/0005-UTC-and-Chrono.md)
- [ADR 0006: Admin authentication](docs/wiki/ADR/0006-Admin-Authentication.md)

Use the [wiki publish instructions](docs/wiki/Home.md#publish-the-wiki) or dispatch `.github/workflows/publish-wiki.yml` after configuring the `WIKI_TOKEN` secret.
