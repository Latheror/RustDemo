# Tests

The workspace favors focused unit and integration tests. Network tests bind to a random local port; database tests use in-memory or temporary SQLite files. Playwright starts the real Rust server on a random port with a temporary database. Time-bounded reads prevent a stalled test from hanging indefinitely.

## Commands

```powershell
Set-Location web
npm ci
npm run build
Set-Location ..
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --no-deps --workspace
Set-Location web
npm run format:check
npm run lint
npm run typecheck
npm run test
npx playwright install chromium
npm run test:e2e
Set-Location ..
```

The repository also has a `test` VS Code task. `cargo-nextest` can be used as an alternative runner, but `cargo test` is the required baseline.

## Coverage

Install `cargo-llvm-cov`, then measure the workspace:

```powershell
cargo llvm-cov --workspace --all-targets --html
```

The project goal is at least 80% for `common` and server logic, and 60% for frontend state/protocol logic. The latest local `cargo llvm-cov --workspace --all-targets --summary-only` run reports 99.1% common, 90.9% database, 73.1% server library, 0% server binary `main`, and 73.8% overall lines. The server threshold is not yet met; add CLI/startup and uncovered handler tests before claiming V1 coverage completion.

## Test layers

- **Unit/property**: shared validation/serde round trips, Typing protocol and rate limiting, markdown/link safety, message grouping, Zustand updates, and WebSocket reconnect/backoff with a fake socket.
- **Components**: nickname validation, chat message send, room/unread list, and admin kick-confirmation dialog using Testing Library.
- **Server integration**: real WebSocket handshake, duplicate nickname, room isolation, history, rate limit, and graceful shutdown.
- **Database**: migrations, history limit, close/reopen persistence, and retention.
- **Admin API**: unauthorized/invalid tokens, stats, user/room/connection views, kick, announcement, SSE, and response headers.
- **Browser E2E**: two browser clients exchange messages, verify room isolation and Typing, exercise admin kick/announce, restart the server, and submit an XSS payload. Screenshots are saved under `docs/wiki/assets/` and uploaded as CI artifacts.
- **Frontend**: Vitest tests cover pure logic/components; the Rust integration test verifies embedded SPA assets, fallback routes, and security headers.

Avoid wall-clock sleeps in Rust tests; use channel signals and global timeouts. E2E setup waits for the server health endpoint before using the browser.
