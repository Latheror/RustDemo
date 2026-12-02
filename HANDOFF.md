# Handoff — 2026-12-02

## Delivered

- Removed the `client-tui` crate and the vanilla dashboard assets.
- Added the React/TypeScript Vite SPA with chat at `/`, admin at `/admin`, Zustand, TanStack Query, Tailwind, local Inter fonts, responsive layouts, and a strict production CSP.
- Added protocol v2 `Typing` events, per-connection throttling, and client-side reconnect/backoff.
- Embedded `web/dist` in Axum and added SPA fallback, strict admin token checks, admin REST/SSE, and the existing SQLite persistence.
- Added Vitest/Testing Library coverage, a real-server Playwright scenario, desktop/mobile/admin screenshots, VS Code `dev full`/web tasks, scripts, Dockerfile, CI/release/dependabot workflows, and revised instructions/wiki.

## Verification completed

- Rust: `cargo fmt --all -- --check`, warning-free Clippy, workspace tests, and `cargo doc --no-deps --workspace` pass.
- Web: Prettier, ESLint, strict TypeScript, 13 Vitest tests, Vite production build, and the Playwright scenario pass.
- `cargo deny check` and `typos` pass. The deny configuration documents one SQLite advisory exception for permission-protected app-owned DB files.
- Playwright E2E covers two browser clients, room isolation, typing, admin announcement/kick, XSS-as-text, persistence after restart, and screenshots.
- `GET http://127.0.0.1:3000/healthz` and the embedded SPA were verified in a browser.

## Remaining work

1. **Coverage target not met yet.** The latest `cargo llvm-cov --workspace --all-targets --summary-only` result: common 99.1%, database module 90.9%, server library 73.1%, server binary `main` 0%, workspace lines 73.8%. Add tests/refactor startup and uncovered server branches, then enforce the 80% common/server and 60% web-logic thresholds in CI.
2. **Docker build not verified locally.** `docker build -t rustchat:local .` could not connect because the Docker Desktop Linux engine was not running. Re-run it when the daemon is available.
3. **GitHub Actions were not run remotely.** Verify the OS matrix, Playwright browser install, release asset upload, and wiki publish secret on GitHub.
4. **Resume the VS Code workflow carefully.** A server task is already running on `127.0.0.1:3000`. To avoid a port collision, either stop that existing task before running **dev full**, or run **web: dev** to open the Vite frontend against the already-running server.

## Run the browser client

With the server running, use the VS Code **web: dev** task. From PowerShell, the equivalent is:

```powershell
Set-Location D:\Projets\Rust\RustDemo\web
npm run dev -- --open
```

For a fresh full stack, stop any existing server task first, then run **dev full**; it builds `web/dist`, starts the Rust server, and opens Vite in the browser.
