# Mission: develop RustChat V1

You are a senior Rust engineer. Design and deliver a **functional, tested, and documented V1** of a real-time chat system composed of:

1. a **server** (chat, admin API, and web dashboard),
2. a **terminal client (TUI)** for users,
3. an **administration web dashboard** (connected users, live statistics, and admin actions),
4. **complete technical documentation** (a GitHub-readable wiki),
5. **VS Code tasks**, **GitHub Actions CI**, and a **complete test suite**.

The project is also **educational**: the code must be idiomatic, readable, and commented where an important Rust concept appears (ownership, `Arc`, channels, async, error handling, and traits).

---

## 0. Working rules

- Work **in phases** (section 8). At the end of each phase, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo nextest run --workspace` (or `cargo test`) must pass, followed by a **Conventional Commits** commit (`feat:`, `test:`, `docs:`, `chore:`, ...).
- **Versions**: use the latest stable version of each dependency. Do not guess version numbers: use `cargo add <crate>` (or `cargo search`) to obtain current versions, and check official documentation when an API may have changed (axum, ratatui, and sqlx evolve quickly). Toolchain: **recent stable Rust, edition 2024**, pinned in `rust-toolchain.toml` (with `rustfmt` and `clippy`).
- No `unwrap()`/`expect()` in production code except for proven impossible cases (documented). No `unsafe` (`#![forbid(unsafe_code)]` in every crate).
- If an architecture decision is not covered here, choose the simplest reliable option and **document it in an ADR** (`docs/wiki/ADR/`).
- Do not leave blocking `TODO`s or half-finished features. If something is out of V1 scope, record it in `docs/wiki/Roadmap.md`.
- Everything must work on Linux, macOS, and Windows (unless otherwise stated).

---

## 1. Required technology stack

| Requirement | Choice | Rationale |
|---|---|---|
| Runtime async | **tokio** | Standard de fait |
| HTTP + WebSocket server | **axum** (native `axum::extract::ws` WebSocket) + **tower / tower-http** | Modern, maintained by the Tokio team, testable with `tower::ServiceExt` |
| WebSocket client (TUI) | **tokio-tungstenite** | Mature, Tokio-compatible |
| Serialization | **serde** + **serde_json** | Readable JSON protocol shared between crates |
| Database | **SQLite** through **sqlx** (migrations via `sqlx::migrate!`, runtime or checked queries) | No infrastructure, async, reliable |
| TUI | **ratatui** + **crossterm** | Ecosystem standard |
| CLI / config | **clap** (derive, feature `env`) | Standard |
| Errors | **thiserror** (libraries) + **anyhow** (binaries) | Established convention |
| Logs / metrics | **tracing** + **tracing-subscriber** (JSON in production, readable in development) | Standard |
| Identifiers | **uuid** (v7) | Sortable by date |
| Dates | **time** or **chrono** (choose one and justify it in an ADR) | |
| Web dashboard | **Plain HTML + CSS + JS (ES modules)**, **no build step**, served by axum through **rust-embed** (or `include_dir`), live updates through **SSE** (`axum::response::sse`). No CDN: vendorize every frontend library. | Lightweight, no Node required |
| Tests | **cargo-nextest**, **insta** (snapshots), **proptest** (properties), **tokio::test**, **tower::ServiceExt::oneshot**, **ratatui `TestBackend`**, **cargo-llvm-cov** (coverage) | |
| Quality / security | **rustfmt**, **clippy**, **cargo-deny**, **cargo-audit** (or deny alone), **typos** | |
| Container | **Multi-stage Dockerfile** (build + minimal non-root final image) | |

---

## 2. Architecture

Workspace Cargo :

```
rustchat/
├── Cargo.toml                 # [workspace], shared lints, centralized dependency versions
├── rust-toolchain.toml
├── deny.toml
├── Dockerfile
├── README.md
├── crates/
│   ├── common/                # protocol types, errors, validation (no I/O)
│   ├── server/                # binary + library: state, chat, admin API, dashboard, DB
│   │   ├── migrations/
│   │   └── assets/            # static web dashboard (embedded in the binary)
│   └── client-tui/            # binary: terminal client
├── docs/wiki/                 # documentation (see section 6)
├── .vscode/                   # tasks, launch, settings, extensions
└── .github/workflows/         # CI
```

Principles:

- `server` is split into a **library** (`lib.rs`, testable) and a thin **binary** (`main.rs`).
- One server process, exposing **one configurable port**:
  - `GET /ws` : WebSocket du chat,
  - `/admin` + `/api/admin/*`: dashboard and API (protected, see section 4),
  - `GET /healthz`: health check.
- **Shared state**: an `AppState` cloned through `Arc`, containing the connection registry, rooms, counters, and an internal-events `broadcast::Sender<ServerEvent>`. Prefer **message passing (channels)** over broad locking: one bounded `mpsc` channel per client for outbound messages, and a `broadcast` channel for events. Never hold a lock across `.await`.
- **Backpressure**: channels are bounded; a slow client (full channel) is cleanly disconnected with an explicit code.
- **Graceful shutdown**: `tokio::signal` (Ctrl+C / SIGTERM) -> `axum::serve(...).with_graceful_shutdown`, close WebSockets with a farewell message, and flush the database.

---

## 3. Chat protocol (`common` crate)

Use JSON messages over WebSocket with tagged `serde` enums (`#[serde(tag = "type", rename_all = "snake_case")]`). Define them in `common` with a **protocol version** (`PROTOCOL_VERSION`) exchanged during the handshake.

**Client -> Server**: `Hello { protocol, nickname }`, `Join { room }`, `Leave { room }`, `Say { room, text }`, `Nick { nickname }`, `ListRooms`, `ListUsers { room }`, `Ping`.

**Server -> Client**: `Welcome { user_id, protocol, motd }`, `Message { id, room, from, text, ts }`, `System { room?, text, ts }`, `UserJoined/UserLeft { room, nickname }`, `NickChanged { old, new }`, `Rooms { rooms }`, `Users { room, users }`, `Error { code, message }`, `Kicked { reason }`, `Announcement { text, ts }`, `Pong`.

Validation rules (centralized in `common`, tested with proptest):

- nickname: 2 to 24 characters, `[A-Za-z0-9_-]`, unique (case-insensitive);
- room name: 1 to 32 characters, `[a-z0-9_-]`, default room `general`;
- message: 1 to 2000 characters, trimmed, no control characters;
- maximum WebSocket frame size: 8 KiB;
- per-connection **rate limiting** (for example 5 messages / 3 s, configurable) with a `rate_limited` error.

---

## 4. V1 server features

**Chat**
- Connection with a unique nickname, multiple rooms created on demand, and per-room broadcasting.
- History: the last 50 messages in a room are returned on `Join` (persisted in SQLite).
- Client commands (`/nick`, `/join`, `/leave`, `/rooms`, `/users`, `/quit`, `/help`) translated into protocol messages.
- Heartbeat: ping/pong and disconnection of inactive clients (configurable timeout).

**Persistence (SQLite + migrations)**
- Tables: `messages`, `connection_log` (connect/disconnect, IP, duration), and `rooms`.
- sqlx pool, with **asynchronous** message writes through a dedicated task (does not block the hot path).
- Configurable retention (purge old messages).

**Admin API (JSON) - token protected**
- Authentication: `Authorization: Bearer <ADMIN_TOKEN>` header (environment variable; refuse to start the dashboard if missing or shorter than 16 characters). Use **constant-time** comparison. The dashboard requests the token on open and stores it in `sessionStorage`.
- `GET /api/admin/stats`: uptime, connected users, active rooms, total messages / messages per minute (sliding window), connection peak, bytes exchanged, and version.
- `GET /api/admin/users`: nickname, id, IP, connection date, rooms, and message count.
- `GET /api/admin/rooms`: name, user count, and message count.
- `GET /api/admin/connections?limit=`: connection history.
- `POST /api/admin/users/{id}/kick`: kicks a user (with a `Kicked` message).
- `POST /api/admin/announce`: announcement broadcast to everyone.
- `GET /api/admin/events`: **SSE** stream of real-time events (join, leave, message count, kick, ...). Pass the token in a header (use `fetch` and read the stream in JS, not `EventSource`, which cannot set headers) or use a short single-use ticket; document the choice in an ADR.
- API errors use the consistent format `{ "error": { "code": "...", "message": "..." } }`.

**Configuration** (clap plus environment variables, with defaults): address/port, `ADMIN_TOKEN`, `DATABASE_URL`, log levels, limits (rate limit, size, timeout), and retention. Provide a `.env.example`.

---

## 5. Clients

### 5.1 TUI client (`client-tui`, ratatui + crossterm)
- Arguments: `--server ws://host:port/ws`, `--nick`, `--room`.
- Layout: message area (scrolling, stable per-nickname colors, timestamps), room user list, room list/tabs, input field with cursor and basic editing (arrows, Home/End, delete), status bar (connected / reconnecting, latency).
- **Architecture**: one event loop (`tokio::select!`) combining keyboard input, network messages, and ticks; application state separated from rendering (Elm pattern: `AppState`, `Action`, `update()`, `view()`) so `update()` can be tested without a terminal.
- Automatic reconnection with exponential backoff.
- Correct terminal restoration on exit, **including panics** (panic hook).
- Shortcuts: `Enter` send, `Tab` switch room, `PgUp/PgDn` scroll, `Ctrl+C`/`/quit` quit.

### 5.2 Dashboard web (`crates/server/assets/`)
- Single responsive page, light/dark theme (`prefers-color-scheme`), accessible (contrast, keyboard navigation, `aria-live` for updates).
- Login screen (token input), then views: **Overview** (stat cards and messages/minute chart drawn in SVG or canvas, without a heavy dependency), **Users** (sortable/filterable table, Kick button with confirmation), **Rooms**, **Connection history**, **Live event log**, and **Announcement** form.
- Real-time updates through SSE, with automatic reconnection and a status indicator.
- No hard-coded secrets, systematic escaping of user content (no `innerHTML` with unsanitized data), and **security headers** (strict CSP, `X-Content-Type-Options`, `Referrer-Policy`).

---

## 6. Documentation (GitHub wiki)

Write everything in **English**, in `docs/wiki/`, using the **GitHub Wiki** compatible format (flat `.md` files plus `Home.md`, `_Sidebar.md`, and `_Footer.md`), with **Mermaid diagrams** (rendered natively by GitHub). Add a link to every page in the README and a "Publish the wiki" section explaining how to push `docs/wiki/` to `<repo>.wiki.git` (and provide an optional GitHub Actions workflow that does this automatically).

Pages minimales :

1. `Home.md`: overview, screenshots/diagrams, five-minute start.
2. `Architecture.md`: overview, component and sequence diagrams (connection, message sending, kick), data flow, concurrency model.
3. `Protocol.md`: complete protocol specification (all messages, JSON examples, error codes, validation rules, versioning).
4. `Admin-API.md`: every endpoint (method, path, auth, body, responses, `curl` examples), SSE format.
5. `Dashboard.md`: usage guide and frontend code structure.
6. `Client-TUI.md`: usage, shortcuts, Elm-like architecture, and tests.
7. `Database.md`: schema (Mermaid ER diagram), migrations, retention.
8. `Configuration.md`: all options and environment variables.
9. `Security.md`: threat model, admin authentication, rate limiting, validation, hardening, known limitations.
10. `Tests.md`: strategy (pyramid), how to run each test type, coverage, snapshots.
11. `Development.md`: prerequisites, build, VS Code tasks, coding and commit conventions, debugging, step-by-step protocol message addition.
12. `Deployment.md`: binary, Docker, reverse proxy (TLS through Caddy/nginx with an example), systemd.
13. `Rust-Concepts.md`: **educational page** connecting each Rust concept (ownership, `Arc`, `mpsc`/`broadcast`, `select!`, traits, `thiserror`, serde enums) to the exact code location where it is used, with links to files.
14. `Roadmap.md`: V2 ideas (accounts + Argon2, private messages, native TLS, Prometheus metrics, web client, E2E).
15. `ADR/`: numbered architecture decisions (`0001-...md`): WebSocket vs raw TCP, channels vs locks, SSE, SQLite/sqlx, date library choice, admin auth.

Every public Rust item must have **rustdoc** (`#![warn(missing_docs)]` on `common`), and `cargo doc --no-deps --workspace` must pass without warnings.

---

## 7. Tests (complete)

Target **coverage >= 80%** for `common` and `server`, and >= 60% for `client-tui` logic (excluding terminal I/O). Report through `cargo llvm-cov`.

- **Unit**: validation (nickname, room, message), rate limiter (with controlled time through `tokio::time::pause`), user registry, stats calculation (sliding window), TUI `update()`, and `/...` command parsing.
- **Properties (proptest)**: serialization/deserialization round trip for every protocol message; validation never accepts input outside the rules; no panic on arbitrary input.
- **Server integration**: start the server on a **random port (`:0`)** with an **in-memory or temporary SQLite DB**, connect real `tokio-tungstenite` clients, and verify: handshake, duplicate nickname rejection, room broadcasting, room isolation, history on join, nickname changes, rate limiting, oversized messages, heartbeat/timeout, clean disconnect, slow-client disconnect, graceful shutdown, and persistence after restart.
- **Admin API**: through `tower::ServiceExt::oneshot`: 401 without a token / with a bad token, stats consistent with actual state, effective kick (client receives `Kicked` and disconnects), announcement received by everyone, and SSE stream emitting expected events.
- **Snapshots (insta)**: TUI rendering with `TestBackend` (empty screen, conversation, user list, reconnecting state); API JSON responses.
- **Concurrency**: a light load test (for example 200 simulated clients sending messages) verifying no loss/duplicates or deadlocks, with a global timeout. Stable tests, **without arbitrary `sleep`** (use signals, `timeout`, and `pause`).
- **Frontend**: minimal JS tests for escaping/formatting (through `node --test` if Node is available, otherwise an integration test checking headers and served content). Do not make Node mandatory to build the project.
- **Quality**: `cargo deny check`, `cargo doc`, `typos`.

---

## 8. Delivery phases

1. **Foundations**: workspace, toolchain, lints, `common` (protocol, validation, tests), basic CI, `.vscode`.
2. **Chat server**: WebSocket, state, rooms, channels, rate limit, heartbeat, graceful shutdown, and integration tests.
3. **Persistence**: sqlx, migrations, history, connection log, retention, and tests.
4. **Admin API and stats**: auth, endpoints, SSE, HTTP security, and tests.
5. **Web dashboard**: all views, real-time updates, and accessibility.
6. **TUI client**: Elm-like architecture, rendering, reconnection, and snapshot tests.
7. **Documentation**: all wiki pages, diagrams, README, and rustdoc.
8. **Finishing**: Dockerfile, coverage, security audit, cleanup, and end-to-end verification (section 10).

---

## 9. Outillage

### 9.1 `.vscode/`

- `extensions.json`: rust-analyzer, CodeLLDB, Even Better TOML, crates (or equivalent), Error Lens, Markdown Preview Mermaid Support, Test Explorer / nextest if available.
- `settings.json`: rust-analyzer with `check.command = "clippy"`, format on save, `files.exclude` for `target/`.
- `launch.json` (CodeLLDB): launch the server (with development environment variables), launch the TUI client, and debug a test.
- `tasks.json` (all with `problemMatcher: "$rustc"` where relevant, grouped by `group`):
  - `build` (default), `build release`
  - `run server` (development, development `ADMIN_TOKEN`), `run client`, `run 2 clients` (compound task)
  - `test` (nextest), `test: watch` (cargo-watch si dispo), `coverage` (llvm-cov HTML), `snapshots: review` (cargo insta review)
  - `lint` (fmt --check + clippy `-D warnings`), `fmt`, `deny`, `doc` (cargo doc --open), `typos`
  - `db: migrate`, `db: reset` (delete the development database)
  - `check all`: runs fmt, clippy, tests, docs, and deny (CI equivalent)
  - `docker: build`, `docker: run`
- Also provide `scripts/dev.sh` and `scripts/dev.ps1` to launch the server and clients without VS Code, plus a `justfile` mirroring the main tasks.

### 9.2 CI GitHub Actions
- Linux / macOS / Windows matrix for build and tests; clippy and fmt on Linux; `Swatinem/rust-cache`; `cargo deny`; coverage published as an artifact; `cargo doc`; Docker build without push.
- Release workflow (on tag) that builds platform binaries and attaches them to the release.
- Dependabot for Cargo and GitHub Actions.

---

## 10. Acceptance criteria (verify and record in `docs/wiki/Home.md`)

- [ ] `cargo build --workspace --release` succeeds; `cargo clippy ... -D warnings`, `cargo fmt --check`, `cargo doc`, and `cargo deny check` pass without errors.
- [ ] All tests pass **stably** (run three times in a row); coverage meets section 7.
- [ ] Manual scenario validated: launch the server -> open 3 TUI clients with different nicknames in 2 rooms -> exchange messages -> watch live dashboard stats change -> kick a user from the dashboard -> send an announcement -> restart the server and recover history.
- [ ] The dashboard rejects access without a valid token; no user content is injected without escaping (XSS test with a nickname/message containing `<script>`).
- [ ] The wiki renders correctly on GitHub (valid relative links, rendered Mermaid diagrams, functional sidebar); no dead links.
- [ ] The project starts with one documented command (`just dev` or the VS Code "run server" task) and through `docker run`.

---

## 11. Livrable final

At the end, produce a short summary containing: the final tree, essential commands, notable architecture decisions (with references to ADRs), known limitations, and recommended next steps.

**Start with phase 1.** Before writing code, show a detailed phase 1 plan and flag any blocking ambiguity; otherwise proceed without waiting for approval.