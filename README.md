# RustChat

RustChat is an educational real-time chat system built with Rust, Axum, SQLite, and a React/TypeScript web application. The same browser SPA provides public chat at `/` and the protected admin dashboard at `/admin`.

## Start the application (PowerShell)

The VS Code **dev full** task builds the frontend, starts the Rust server, starts Vite, and opens the chat in your browser. If a server task is already running, start **web: dev** to open the browser frontend without starting a second server.

To run it manually, use one PowerShell window for the server:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
Set-Location D:\Projets\Rust\RustDemo\web
npm run build
Set-Location ..
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In another PowerShell window, open the Vite chat:

```powershell
Set-Location D:\Projets\Rust\RustDemo\web
npm run dev -- --open
```

Vite opens `http://127.0.0.1:5173/`; use a second browser context or private window for another nickname. The Rust server also serves the built SPA at `http://127.0.0.1:3000/`.

## Essential checks

```powershell
Set-Location web
npm ci
npm run format:check
npm run lint
npm run typecheck
npm run test
npm run build
npx playwright install chromium
npm run test:e2e
Set-Location ..
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --no-deps --workspace
```

`cargo build` and `cargo test` embed `web/dist`; run `npm run build` first. `.vscode` **Start server** and **dev full** tasks do that automatically.

## Workspace

- `crates/common`: versioned JSON protocol and validation, including typing events.
- `crates/server`: WebSocket/chat server, SQLite persistence, admin API/SSE, embedded React SPA.
- `web`: Vite, React, strict TypeScript, Tailwind, chat, and admin dashboard.
- `docs/wiki`: GitHub Wiki-compatible technical documentation.

## Wiki pages

- [Home](docs/wiki/Home.md)
- [Architecture](docs/wiki/Architecture.md)
- [Protocol](docs/wiki/Protocol.md)
- [Admin API](docs/wiki/Admin-API.md)
- [Dashboard](docs/wiki/Dashboard.md)
- [Web client](docs/wiki/Client-Web.md)
- [Database](docs/wiki/Database.md)
- [Configuration](docs/wiki/Configuration.md)
- [Security](docs/wiki/Security.md)
- [Tests](docs/wiki/Tests.md)
- [Development](docs/wiki/Development.md)
- [Deployment](docs/wiki/Deployment.md)
- [Rust concepts](docs/wiki/Rust-Concepts.md)
- [Roadmap](docs/wiki/Roadmap.md)
- [ADRs](docs/wiki/ADR/0001-WebSocket-vs-TCP.md), [0002](docs/wiki/ADR/0002-Channels-and-Registry.md), [0003](docs/wiki/ADR/0003-SSE-Authentication.md), [0004](docs/wiki/ADR/0004-SQLite-and-SQLx.md), [0005](docs/wiki/ADR/0005-UTC-and-Time.md), [0006](docs/wiki/ADR/0006-Admin-Authentication.md)

The [wiki Home page](docs/wiki/Home.md) explains manual publishing. `.github/workflows/publish-wiki.yml` can publish on demand when `WIKI_TOKEN` is configured.

See [HANDOFF.md](HANDOFF.md) for the latest verification results and remaining follow-up work.

## Packaging status

The three-stage Dockerfile and Linux/macOS/Windows CI workflows are in place. The local Docker CLI was available during development, but the Docker Desktop Linux engine was not running, so the image build still needs to be verified on a host with a running daemon.
