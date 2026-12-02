# ADR 0004: SQLite through SQLx

- Status: accepted
- Date: 2026-12-02

## Context

V1 needs durable message history and connection logs without requiring a separately managed database service.

## Decision

Use SQLite through SQLx, embedded migrations, a small connection pool, and one bounded asynchronous write actor.

## Consequences

- Local development and single-host deployment need only a persistent database file.
- SQL uses bound parameters and migrations are versioned.
- The message hot path only enqueues writes.
- A single SQLite file is not a multi-host shared store; high availability and multiple server instances are out of V1 scope.
