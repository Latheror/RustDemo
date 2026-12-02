# RustChat

RustChat is an educational real-time chat system built with Rust, Tokio, Axum, SQLite, and Ratatui. It includes a WebSocket server, a terminal client, and a token-protected web administration dashboard.

## Five-minute start

Prerequisites: Rust 1.85 or newer, `rustfmt`, and `clippy`.

In PowerShell window 1:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In PowerShell windows 2 and 3:

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Alice --room general
```

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Bob --room general
```

Type a message and press Enter. Open `http://127.0.0.1:3000/admin` for the dashboard and enter the same admin token. The included VS Code **Start server** and **Start client** tasks provide the same workflow; run **Start client** twice and choose a different nickname each time.

> The token above is for local development only. Generate a unique token for every deployed server.

## Components

```mermaid
flowchart LR
    A[Client TUI] <-->|JSON over WebSocket| S[Axum server]
    D[Admin dashboard] -->|Bearer-authenticated REST| S
    D -->|fetch and SSE| S
    S -->|bounded channels| A
    S -->|SQLite writer actor| DB[(SQLite)]
```

The shared protocol and validation rules live in `rustchat-common`; the server library owns the testable state and HTTP/WebSocket routes; the client separates update logic from terminal rendering.

## Documentation

- [[Architecture]]
- [[Protocol]]
- [[Admin-API]]
- [[Dashboard]]
- [[Client-TUI]]
- [[Database]]
- [[Configuration]]
- [[Security]]
- [[Tests]]
- [[Development]]
- [[Deployment]]
- [[Rust-Concepts]]
- [[Roadmap]]
- Architecture decisions: [[ADR/0001-WebSocket-vs-TCP]], [[ADR/0002-Channels-and-Registry]], [[ADR/0003-SSE-Authentication]], [[ADR/0004-SQLite-and-SQLx]], [[ADR/0005-UTC-and-Chrono]], [[ADR/0006-Admin-Authentication]]

## Verification status

The workspace formatting, warning-free Clippy checks, Rust tests, and dashboard formatter tests are run at each delivery phase. The TUI integration test verifies that two clients exchange a message through a live server. Docker, cross-platform CI, coverage thresholds, and deployment scenarios are tracked in the finalization phase; this page will be updated when those checks have been executed.

## Publish the wiki

The source pages are in `docs/wiki/`. To publish them manually, create or enable the repository wiki, then push the directory contents to the wiki repository:

```powershell
git clone https://github.com/Latheror/RustDemo.wiki.git rustchat-wiki
Copy-Item -Path .\docs\wiki\* -Destination .\rustchat-wiki -Recurse -Force
Set-Location .\rustchat-wiki
git add .
git commit -m "docs: publish RustChat wiki"
git push origin master
```

The optional `Publish wiki` workflow can publish on demand. Configure its `WIKI_TOKEN` repository secret with permission to push to the wiki.
