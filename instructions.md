# Mission: RustChat V1

Deliver a functional, tested, and documented real-time chat system:

1. A Rust WebSocket server with SQLite persistence, admin API, SSE, and an embedded web application.
2. A modern browser chat application and administration dashboard.
3. Complete technical documentation, VS Code tasks, GitHub Actions CI, and automated tests.

The project is educational. Keep Rust idiomatic and readable; explain important ownership, async, channel, trait, error-handling, and serde concepts in the wiki.

---

## 0. Working rules

- Work in the ordered phases in section 8. At each phase end, run `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`, then make a Conventional Commit.
- For frontend phases, also run `npm run lint`, `npm run typecheck`, `npm run test`, and `npm run build`; phase 6 additionally runs Playwright E2E.
- Use current stable dependencies compatible with the repository's Rust MSRV. Verify versions with Cargo/npm package managers instead of guessing. Rust edition is 2024 and `rust-toolchain.toml` includes rustfmt and clippy.
- No `unwrap()`/`expect()` in production Rust except documented proven-impossible cases. Use `#![forbid(unsafe_code)]` in every Rust crate.
- Document architecture choices in numbered ADRs under `docs/wiki/ADR/`.
- Do not leave blocking TODOs or half-finished features. Record out-of-scope ideas in `docs/wiki/Roadmap.md`.
- Keep Linux, macOS, and Windows support unless a dependency or platform limitation is documented.

---

## 1. Technology stack

| Area | Choice |
|---|---|
| Rust runtime and HTTP | Tokio, Axum WebSockets, Tower |
| Shared protocol | serde, serde_json, tagged enums in `rustchat-common` |
| Persistence | SQLite, SQLx, embedded migrations, asynchronous bounded writer |
| CLI/config/errors | clap with environment support, thiserror in libraries, anyhow in binaries |
| Logs | tracing and tracing-subscriber |
| IDs/time | UUIDv7 and `time` crate UTC/RFC 3339, justified in an ADR |
| Frontend | Vite, React, TypeScript strict, Tailwind CSS, lucide-react, Zustand, TanStack Query, React Router |
| Frontend tests | Vitest, Testing Library, Playwright |
| Frontend assets | Vendor fonts/assets locally; no CDN |
| Embedding | Build `web/dist` and embed it in the server binary with `include_dir` or `rust-embed` |
| Quality | rustfmt, clippy, cargo-deny, cargo-audit (or deny alone), typos, ESLint, Prettier, `tsc --noEmit` |
| Coverage | cargo-llvm-cov; target >=80% for common/server and >=60% for web logic |
| Container | Three-stage Dockerfile: Node frontend build, Rust server build, minimal non-root runtime |

---

## 2. Architecture

```text
rustchat/
├── Cargo.toml
├── rust-toolchain.toml
├── deny.toml
├── Dockerfile
├── web/                         # Vite React TypeScript SPA
│   ├── src/
│   ├── tests/
│   └── dist/                    # generated and embedded by rustchat-server
├── crates/
│   ├── common/                  # protocol types, errors, validation (no I/O)
│   └── server/                  # binary + library, SQLite, API, SPA assets
│       ├── migrations/
│       └── src/
├── docs/wiki/                   # GitHub Wiki-compatible pages and ADRs
├── .vscode/                     # tasks, launch, settings, extensions
└── .github/workflows/           # CI, release, optional wiki publish
```

There is no terminal-client crate. The former TUI is removed from the workspace; a native client may be considered later in the roadmap.

The server is split into a testable library and a thin binary. It listens on one configurable port:

- `GET /ws`: chat WebSocket.
- `/api/admin/*`: bearer-protected admin JSON and SSE.
- `/`, `/admin`, and other SPA routes: embedded React application with fallback to `index.html`.
- `GET /healthz`: health check.

`AppState` is an `Arc`-shared handle. Registry locks are short-lived and never held across `.await`. Each socket has a bounded outbound `mpsc`; admin events use bounded `broadcast`; SQLite writes use a dedicated bounded writer task. Slow clients are closed instead of growing memory without bound. Ctrl+C/SIGTERM causes a graceful WebSocket farewell and database flush.

---

## 3. Chat protocol (`common` crate)

Use UTF-8 JSON text messages with `#[serde(tag = "type", rename_all = "snake_case")]`. `Hello` exchanges `PROTOCOL_VERSION`.

**Client to server:** `Hello { protocol, nickname }`, `Join { room }`, `Leave { room }`, `Say { room, text }`, `Nick { nickname }`, `ListRooms`, `ListUsers { room }`, `Ping`, and `Typing { room, is_typing }`.

**Server to client:** `Welcome`, `Message`, `System`, `UserJoined`, `UserLeft`, `NickChanged`, `Rooms`, `Users`, `Error`, `Kicked`, `Announcement`, `Pong`, and `Typing { room, nickname, is_typing }`.

Validation rules, centralized in `common` and tested with proptest:

- Nickname: 2–24 ASCII characters from `[A-Za-z0-9_-]`; uniqueness is case-insensitive.
- Room: 1–32 lowercase ASCII letters, digits, `_`, or `-`; default room is `general`.
- Message: trimmed, 1–2000 characters, no control characters.
- Maximum WebSocket message/frame: 8 KiB.
- Default per-connection rate limit: five protocol messages per three-second window.
- Typing notifications have a separate configurable/minimum emission interval; do not broadcast typing to the sender.

---

## 4. Server features

### Chat

- Unique nicknames, on-demand rooms, per-room broadcast.
- Last 50 room messages returned on join from SQLite.
- `Join`, `Leave`, `Say`, `Nick`, list commands, application and WebSocket heartbeat.
- Rate-limited `Typing` events, cleared when `is_typing` becomes false.

### SQLite

- Tables: `messages`, `connection_log` (connect/disconnect, peer IP, duration), `rooms`.
- SQLx pool and migrations embedded at build time.
- Message writes use a dedicated asynchronous bounded task; failures are explicit in tracing logs.
- Configurable message retention; graceful shutdown flushes pending writes.

### Admin API and SSE

- `ADMIN_TOKEN` is required at startup and must be at least 16 characters.
- `Authorization: Bearer ...`, constant-time token comparison.
- `GET /api/admin/stats`, `/users`, `/rooms`, `/connections?limit=`.
- `POST /api/admin/users/{id}/kick`, `POST /api/admin/announce`.
- `GET /api/admin/events`: authenticated SSE; browser uses `fetch` to set the Authorization header.
- Errors use `{ "error": { "code": "...", "message": "..." } }`.
- CSP, `X-Content-Type-Options`, `Referrer-Policy`, and other security headers.

---

## 5. Web application (`/web`)

### Stack and routes

- Vite + React + TypeScript strict.
- Tailwind CSS, lucide-react, Zustand for chat state, TanStack Query for admin API/cache, React Router (`/` chat, `/admin` dashboard).
- `npm run build` writes `web/dist`; Rust embeds that directory in the server binary.
- Development uses Vite HMR and proxies API/WebSocket requests to the Rust server.
- Locally vendor fonts, especially Inter; never load scripts/styles/fonts from a CDN.
- Preserve a strict production CSP.

### Chat experience and design

Priority: polished, professional, modern, uncluttered; inspiration may include Discord/Slack/Linear without copying their branding.

- Dark/light theme with manual toggle plus system preference; consistent accent palette, typography, rounded surfaces, soft shadows, subtle transitions, `prefers-reduced-motion`.
- Centered nickname onboarding card with live validation, clear errors, and deterministic initials/color avatar.
- Three-zone chat: room/unread sidebar and profile/status; central room header/message timeline; hideable online-user panel.
- Message grouping by author, day separators, hover timestamps, intelligent auto-scroll and “new messages” control.
- Admin announcements visibly distinguished; system messages quiet.
- Auto-resizing composer: Enter sends, Shift+Enter newline, emoji picker, length hint, `/nick`, `/join`, `/leave` autocomplete, clickable links, and lightweight markdown (bold/italic/code) without raw HTML.
- Typing indicator with frequency-limited protocol events.
- Loading skeletons, empty states, reconnecting banner, errors, kick screen, and rate-limit toast.
- Mobile-first: drawer for rooms, sheet for users, sticky composer that accounts for virtual keyboard.
- Keyboard navigation, visible focus, ARIA roles/live regions, WCAG AA contrast; Ctrl+K switches rooms, Escape closes panels.

### Admin dashboard

Rewrite the existing vanilla JS dashboard inside the same SPA, retaining stats/trend chart, filterable users, confirmed kick, rooms, connections, live event log, and announcement form. Match the chat design and responsive/accessibility quality.

---

## 6. Documentation

Write in English in `docs/wiki/` using GitHub Wiki-compatible flat pages plus `Home.md`, `_Sidebar.md`, `_Footer.md`, and `ADR/`. Use Mermaid diagrams and link every page from the repository README. Include a manual wiki-publish procedure and an optional GitHub Actions publish workflow.

Minimum pages: `Home.md`, `Architecture.md`, `Protocol.md`, `Admin-API.md`, `Dashboard.md`, `Client-Web.md`, `Database.md`, `Configuration.md`, `Security.md`, `Tests.md`, `Development.md`, `Deployment.md`, `Rust-Concepts.md`, `Roadmap.md`, and numbered ADRs for transport, channels/registry, SSE auth, SQLite/SQLx, date library, and admin authentication.

Every public Rust item must have rustdoc; keep `#![warn(missing_docs)]` on `common`. `cargo doc --no-deps --workspace` must pass.

---

## 7. Tests

### Rust

- Unit/property validation and serialization tests in `common`.
- Server unit/integration tests: handshake, duplicate nickname, room broadcast/isolation, history, nick changes, rate and typing limits, oversized frames, heartbeat/timeout, disconnect, slow clients, shutdown, persistence/restart.
- Admin tests via `tower::ServiceExt::oneshot`: auth failures, stats, kick, announcement, SSE and API errors.

### Web

- Unit: safe markdown/link parser including XSS payloads; message grouping; Zustand state; WebSocket client reconnect/backoff with a fake server.
- Component tests with Testing Library: nickname entry, send message, room list/unread badges, kick confirmation dialog.
- Playwright E2E against the real Rust server on a random port and temporary SQLite database: two browsers exchange messages, room isolation, typing, admin kick/announce, restart/reconnect, and `<script>` XSS payload.
- Capture primary desktop/mobile screens as CI artifacts and reference them in `Client-Web.md`.
- Stable tests use signals/timeouts rather than arbitrary sleeps. Do not require Node to build Rust; Node is required for web tasks and CI.

---

## 8. Delivery phases

1. **Foundations**: workspace/toolchain/lints, `common` protocol and validation, basic CI and VS Code.
2. **Chat server**: WebSocket, state, rooms, channels, rate/heartbeat/graceful shutdown, integration tests.
3. **Persistence**: SQLx, migrations, history, connection log, retention, tests.
4. **Admin API and stats**: authentication, endpoints, SSE, security headers, tests.
5. **Web chat**: Vite/React/Tailwind foundations, design system, WebSocket client, nickname and chat views. At phase end, provide the exact PowerShell command to open the chat in a browser.
6. **Web finishing**: typing, mobile, accessibility, `/admin`, Vitest/Testing Library and Playwright E2E.
7. **Documentation**: all wiki pages, diagrams, README, rustdocs.
8. **Finishing**: three-stage Dockerfile, coverage, security audit, cleanup, and end-to-end verification.

At each phase end: fmt, clippy with `-D warnings`, tests, then commit. Do not wait for intermediate user validation.

---

## 9. Tooling and CI

### VS Code and scripts

Provide `web: install`, `web: dev`, `web: build`, `web: test`, `web: e2e`, `web: lint`, and composed `dev full` (Rust server + Vite). Keep Rust build/test/lint/doc, deny, typos, snapshots, database, coverage, and Docker tasks. Add `scripts/dev.sh`, `scripts/dev.ps1`, and a `justfile` for server/client-web development.

### GitHub Actions

- Rust build/tests on Linux, macOS, and Windows; fmt/clippy on Linux.
- Web lint, typecheck, unit/component tests, build, and Playwright.
- Cargo deny/audit, rustdoc, coverage artifact, Docker build without push.
- Release workflow builds supported platform binaries on tags.
- Dependabot for Cargo and GitHub Actions.

---

## 10. Acceptance criteria

- [ ] `cargo build --workspace --release`, fmt, clippy, `cargo test --workspace`, `cargo doc`, `cargo deny check`, web lint/typecheck/unit tests, and Playwright pass.
- [ ] Coverage meets section 7 thresholds.
- [ ] `npm run build` produces `web/dist`, and Axum embeds it with SPA fallback.
- [ ] Manual scenario: launch server, open two browser clients with distinct nicknames, exchange messages in multiple rooms, see typing and live admin stats, kick one user, announce, restart server and recover history.
- [ ] Dashboard rejects invalid admin tokens; `<script>` in nickname/message is rendered as text and never executed.
- [ ] Wiki pages/sidebar/Mermaid/links render; screenshots exist as workflow artifacts.
- [ ] Docker image is minimal and runs as non-root with persistent SQLite storage.
- [ ] A documented dev command starts the Rust server and Vite frontend.

---

## 11. Final deliverable

Summarize the final tree, essential run/test commands, architecture decisions with ADR links, known limitations, validation results, commits, and recommended next steps.
