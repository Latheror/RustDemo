# Development

## Prerequisites and build

- Rust 1.85+ with the stable toolchain, `rustfmt`, and `clippy`.
- Node.js 20.19+ and npm are required for frontend work and to build the embedded SPA.
- SQLite is embedded through SQLx; no database server is required.

```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --no-deps --workspace
```

Before any Rust command that compiles `rustchat-server`, build the embedded frontend:

```powershell
Set-Location web
npm ci
npm run build
Set-Location ..
```

## Local workflow

The `.vscode/tasks.json` file includes `web: install`, `web: dev`, `web: build`, `web: test`, `web: e2e`, `web: lint`, **Start server**, and composed **dev full**. The server task builds `web/dist` before launching Rust; **dev full** then starts Vite with `--open`. The `justfile` and `scripts/dev.ps1` / `scripts/dev.sh` provide command-line counterparts.

Manual PowerShell:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
Set-Location web
npm ci
npm run build
Set-Location ..
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In another terminal, launch the browser UI:

```powershell
Set-Location web
npm run dev -- --open
```

Use the VS Code **test**, **lint**, and **doc** tasks or their Cargo commands. The server's `--help` output lists all options and environment bindings.

## Code and commits

- Keep protocol types and pure validation in `crates/common`.
- Keep server behavior testable in the library; keep `main.rs` focused on argument parsing, startup, and shutdown.
- Do not hold registry locks across `.await`; prefer bounded channels for work delivery.
- Avoid `unwrap()`/`expect()` in production code and forbid `unsafe`.
- Use Conventional Commit prefixes (`feat:`, `fix:`, `test:`, `docs:`, `chore:`).

## Adding a protocol message

1. Add the tagged enum variant and field documentation to `crates/common/src/lib.rs`.
2. Update validation/serialization tests and protocol examples in [[Protocol]].
3. Handle the variant in the server's client-message match or the browser store/client.
4. Add Rust/web tests for behavior and error cases; update [[Protocol]], [[Admin-API]], and [[Client-Web]] if the public contract changes.
5. Run formatting, Clippy, workspace tests, and docs; commit the coherent change.
