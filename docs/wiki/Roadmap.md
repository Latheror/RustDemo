# Roadmap

## V1 delivered scope

- Versioned JSON WebSocket protocol and centralized validation.
- Rooms, nickname changes, rate limiting, heartbeat, and graceful shutdown.
- SQLite persistence, connection history, message history, and retention.
- Bearer-protected admin API, statistics, actions, and SSE.
- Embedded, responsive React chat and administration SPA.
- WebSocket typing presence, mobile layouts, and accessible keyboard flows.
- CI, container packaging, security checks, and coverage reporting are finalized in phase 8.

## Future client ideas

- Native terminal client (the former V1 TUI was removed when the browser became the primary client).
- Accounts, password hashing with Argon2, and authenticated user sessions.
- Private messages, message edits, reactions, and moderation audit records.
- Native TLS for deployments without a reverse proxy.
- Prometheus metrics and structured audit exports.
- End-to-end encryption and a threat model for key management.
- Multi-instance deployment using a shared broker rather than one in-process registry.

## Known V1 limits

- Nicknames are unique only while connected; there are no persistent accounts.
- Rooms are public, and the registry is process-local.
- The server accepts plain `ws://` connections; use TLS termination at a reverse proxy on untrusted networks.
- Message writes are asynchronous and can be rejected if the bounded persistence queue is exhausted; such failures are logged.
