# ADR 0002: Bounded channels with a short-lived registry lock

- Status: accepted
- Date: 2026-12-02

## Context

The server must fan out chat messages to concurrent clients, bound memory when a client is slow, and expose consistent snapshots for admin reads.

## Decision

Keep room membership and client metadata in a Tokio `RwLock`-protected registry. Never hold a guard across `.await`. Deliver outbound messages through a bounded `mpsc` channel per connection, publish admin events through bounded `broadcast`, and use a watch signal for a final close message.

## Consequences

- Registry writes and snapshots are simple and short.
- Chat fan-out never waits for a slow client's socket.
- A full outbound queue triggers a clean disconnect.
- The database has its own bounded actor queue so disk writes are off the chat hot path.
- The registry is process-local; multi-instance deployment requires a shared membership/event broker.
