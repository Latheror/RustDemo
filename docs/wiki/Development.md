# Development

## Prerequisites and build

- Rust 1.85+ with the stable toolchain, `rustfmt`, and `clippy`.
- Node.js is optional and is needed only for the small dashboard formatter test.
- SQLite is embedded through SQLx; no database server is required.

```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --no-deps --workspace
```

## Local workflow

The `.vscode/tasks.json` file includes **Start server** and **Start client**. The server task sets a development-only token and SQLite URL. Run **Start client** more than once; each run prompts for a nickname and opens a new terminal. The `justfile` and `scripts/dev.ps1` / `scripts/dev.sh` are the command-line counterparts; phase 8 keeps these entry points aligned.

Manual PowerShell:

```powershell
$env:ADMIN_TOKEN = 'local-rustchat-development-token'
$env:DATABASE_URL = 'sqlite://rustchat-dev.db'
cargo run -p rustchat-server -- --bind 127.0.0.1:3000
```

In another terminal:

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Alice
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
3. Handle the variant in the server's client-message match or the TUI's server-message update.
4. Add tests for both behavior and error cases; update [[Admin-API]] or [[Client-TUI]] if the public contract changes.
5. Run formatting, Clippy, workspace tests, and docs; commit the coherent change.
