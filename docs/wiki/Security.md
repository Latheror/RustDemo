# Security

## Threat model

V1 protects administrative actions and dashboard data from unauthenticated HTTP clients. It validates protocol input, bounds frames and queues, rate-limits application messages, and uses safe DOM text insertion in the dashboard. It does not provide user accounts, room privacy, transport encryption, or multi-tenant isolation.

## Admin authentication

- `ADMIN_TOKEN` is required at startup and must be at least 16 characters.
- Admin routes require `Authorization: Bearer ...`; comparison uses `subtle::ConstantTimeEq`.
- The dashboard holds the token in tab-scoped `sessionStorage` and sends it only in request headers.
- Never expose the development token, store production secrets in source control, or put tokens in URLs.
- The server uses plain HTTP/WebSocket. Deploy behind TLS termination and restrict access to the admin route at the proxy/network layer.

## Input and availability controls

- Shared validation applies the documented nickname, room, and message rules.
- WebSocket messages/frames are limited to 8 KiB.
- The default rate limit is five client messages per three seconds.
- Outbound and database write queues are bounded. Slow clients are closed; full database queues are logged.
- SQLite queries use bound parameters; migrations are versioned.
- Do not expose a SQLite database file to untrusted users.
- `cargo-deny` ignores `RUSTSEC-2026-0459` for SQLx 0.8's bundled SQLite: that advisory requires an attacker to place a crafted database/WAL pair where the server opens it. RustChat only opens its permission-protected application database; revisit this exception when SQLx supports patched SQLite.
- Timestamps use the maintained `time` crate; the unmaintained Chrono dependency was removed.

## Browser hardening

The server adds a restrictive CSP, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, and `X-Frame-Options: DENY`. The dashboard uses `textContent` and DOM construction rather than inserting user content as HTML. No CDN scripts or styles are loaded.

## Known limitations and deployment guidance

- There is no native TLS; use Caddy/nginx or another trusted reverse proxy.
- There are no persistent identities or authorization roles beyond a single admin token.
- Nicknames and room membership are process-local.
- The connection log records the peer IP provided by Axum; deploy behind a trusted proxy and do not trust arbitrary forwarded headers.
- Rate limiting and statistics are in-memory and per process.
- Use a unique random token, restrictive file permissions, firewall rules, and regular dependency/security checks.
