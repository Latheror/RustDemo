# ADR 0005: UTC timestamps with the time crate

- Status: accepted
- Date: 2026-12-02

## Context

Protocol and database records need sortable, interoperable timestamps, and admin output must not depend on the host's local timezone.

## Decision

Use `time::OffsetDateTime::now_utc()` and serialize timestamps with the RFC 3339 formatter. UUIDv7 supplies sortable message/session identifiers independently of wall-clock display.

## Consequences

- Clients receive a timezone-explicit timestamp.
- Database timestamps are portable text and do not require a separate time-service dependency.
- The server host clock should be synchronized for accurate ordering and connection durations.
- `time` is maintained and avoids relying on the unmaintained Chrono release line.
