# RustChat

RustChat is an educational real-time chat system with a Rust WebSocket server and a modern React/TypeScript browser application. Chat lives at `/`; the admin dashboard is `/admin`.

## Five-minute start

Prerequisites: Rust 1.85+, Node.js 20.19+ (or newer), npm, `rustfmt`, and `clippy`.

In PowerShell window 1:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
Set-Location D:\Projets\Rust\RustDemo\web
npm ci
npm run build
Set-Location ..
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In PowerShell window 2:

```powershell
Set-Location D:\Projets\Rust\RustDemo\web
npm run dev -- --open
```

Vite opens the chat at `http://127.0.0.1:5173/`. To test two participants, open a second browser context (or a private window) and choose another nickname. In VS Code, run **dev full** to start the server and Vite together; it opens the browser automatically. If the server is already running, **web: dev** opens the frontend without attempting a second server.

Enter the same admin token at `http://127.0.0.1:3000/admin` or `http://127.0.0.1:5173/admin`. The token above is for local development only.

## Architecture

```mermaid
flowchart LR
    Browser[React SPA<br/>chat and /admin] <-->|JSON WebSocket| Server[Axum server]
    Browser -->|Bearer REST and SSE| Server
    Server -->|bounded writer actor| DB[(SQLite)]
    Server -->|embedded web/dist| Browser
    Common[rustchat-common protocol] --- Server
    Common --- Browser
```

The Rust workspace contains `common` and `server`; the former terminal client has been removed. The browser uses Zustand for chat state and TanStack Query for admin data.

## Documentation

[[Architecture]] · [[Protocol]] · [[Admin-API]] · [[Dashboard]] · [[Client-Web]] · [[Database]] · [[Configuration]] · [[Security]] · [[Tests]] · [[Development]] · [[Deployment]] · [[Rust-Concepts]] · [[Roadmap]]

Architecture decisions: [[ADR/0001-WebSocket-vs-TCP]], [[ADR/0002-Channels-and-Registry]], [[ADR/0003-SSE-Authentication]], [[ADR/0004-SQLite-and-SQLx]], [[ADR/0005-UTC-and-Time]], [[ADR/0006-Admin-Authentication]].

## Publish the wiki

The source pages are in `docs/wiki/`. Create/enable the repository wiki, then copy and push these pages:

```powershell
git clone https://github.com/Latheror/RustDemo.wiki.git rustchat-wiki
Copy-Item -Path .\docs\wiki\* -Destination .\rustchat-wiki -Recurse -Force
Set-Location .\rustchat-wiki
git add .
git commit -m "docs: publish RustChat wiki"
git push origin master
```

The optional **Publish wiki** workflow runs on demand. Configure `WIKI_TOKEN` with permission to push to the repository wiki. E2E screenshots under `docs/wiki/assets/` are also uploaded as CI artifacts.
