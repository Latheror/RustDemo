# Tests

The workspace favors focused unit and integration tests. Network tests bind to a random local port; database tests use in-memory or temporary SQLite files. Time-bounded reads prevent a stalled test from hanging indefinitely.

## Commands

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --no-deps --workspace
node --check crates/server/assets/app.js
node --test crates/server/tests/frontend/format.test.mjs
```

The repository also has a `test` VS Code task. `cargo-nextest` can be used as an alternative runner, but `cargo test` is the required baseline.

## Coverage

Install `cargo-llvm-cov`, then measure the workspace:

```powershell
cargo llvm-cov --workspace --all-targets --html
```

The project goal is at least 80% for `common` and `server`, and 60% for TUI state/update logic (terminal I/O excluded). Phase 8 records measured coverage and adds the command to CI.

## Test layers

- **Unit/property**: shared validation and serde round trips; TUI `update()` commands and editing behavior.
- **Snapshots**: Ratatui `TestBackend` initial, conversation/user-list, and reconnecting states; snapshots live in `crates/client-tui/src/snapshots/`.
- **Server integration**: real WebSocket handshake, duplicate nickname, room isolation, history, rate limit, and graceful shutdown.
- **Database**: migrations, history limit, close/reopen persistence, and retention.
- **Admin API**: unauthorized/invalid tokens, stats, user/room/connection views, kick, announcement, SSE, and response headers.
- **Client network**: two client network loops send a message through a live server.
- **Frontend**: Node tests cover pure formatting, while the Rust integration test verifies embedded dashboard assets and security headers.

Review intentional snapshot changes with `cargo insta review`. Avoid wall-clock sleeps in tests; use channel signals, global timeouts, and test-controlled state.
