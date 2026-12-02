# ADR 0001: WebSocket instead of raw TCP

- Status: accepted
- Date: 2026-12-02

## Context

RustChat needs an interactive chat transport for both a terminal client and an administration page. The API also needs HTTP endpoints on one configurable port.

## Decision

Use WebSocket over HTTP through Axum (`GET /ws`) with JSON text messages. Keep the health, admin JSON, and dashboard routes on the same Axum listener.

## Consequences

- Existing HTTP infrastructure can route, secure, and reverse-proxy the chat endpoint.
- Browsers and Tokio clients can share the same protocol.
- WebSocket upgrades, frame limits, pings, and close codes are explicit.
- Native TCP framing and custom reconnection logic at the transport layer are avoided.
- TLS is terminated by a reverse proxy in V1.
