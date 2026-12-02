# RustChat

RustChat is a real-time chat system composed of a server, a terminal client, and an administration dashboard. The project is built in phases; phase 1 provides the workspace, shared protocol, and validation.

## Getting started

Prerequisites: a recent stable Rust toolchain with `rustfmt` and `clippy`.

## Run the chat server

Start the server in PowerShell:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In another PowerShell window, verify its health endpoint:

```powershell
Invoke-RestMethod http://127.0.0.1:3000/healthz
```

The WebSocket chat endpoint is `ws://127.0.0.1:3000/ws`. Run the server integration tests with:

```powershell
cargo test -p rustchat-server --test chat
```

```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --no-deps --workspace
```

## Structure

- `crates/common`: versioned JSON protocol and validation without I/O.
- `crates/server`: future HTTP/WebSocket server.
- `crates/client-tui`: future terminal client.
- `docs/wiki`: project technical documentation.

## Phases

The complete roadmap is described in the [project instructions](instructions.md). Architecture decisions will be documented in `docs/wiki/ADR/` as the phases progress.
