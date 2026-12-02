# ADR 0006: Single bearer token for V1 administration

- Status: accepted
- Date: 2026-12-02

## Context

V1 needs to protect dashboard data and moderation actions without introducing user accounts before the chat protocol is stable.

## Decision

Require one environment-provided `ADMIN_TOKEN` of at least 16 characters, send it as `Authorization: Bearer ...`, and compare token bytes with `subtle::ConstantTimeEq`. The dashboard keeps the token in tab-scoped `sessionStorage`.

## Consequences

- Missing or short configuration prevents server startup.
- Admin routes remain protected; the dashboard login shell itself is public.
- The token is a shared secret with no roles or per-user revocation.
- Deployments must use TLS, protect the process environment, rotate the token deliberately, and avoid exposing it through URLs/logs.
