# ADR 0003: Fetch-based SSE for authenticated admin events

- Status: accepted
- Date: 2026-12-02

## Context

The dashboard needs live admin events, and every `/api/admin/*` endpoint requires a bearer token. Native browser `EventSource` cannot set an `Authorization` header.

## Decision

Read `GET /api/admin/events` with `fetch`, attach the bearer token header, parse the SSE stream, and reconnect with capped exponential backoff. Do not put credentials in the event URL.

## Consequences

- The token remains out of URLs and access logs.
- The browser client owns stream parsing and reconnection.
- A bounded server broadcast channel emits an `overflow` event if a reader falls behind.
