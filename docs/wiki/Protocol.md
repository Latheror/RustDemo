# Protocol

All chat messages are UTF-8 JSON text frames. Enums use `type` as a discriminator and snake_case variant names. The current protocol version is `2`; the first client frame must be `Hello`.

## Handshake

```json
{"type":"hello","protocol":2,"nickname":"Alice"}
```

The server rejects unsupported protocol versions, invalid nicknames, and case-insensitive nickname collisions. A successful response is:

```json
{"type":"welcome","user_id":"0195f1a0-7b00-7000-8000-000000000001","protocol":1,"motd":"Welcome to RustChat."}
```

The server then sends persisted room history (oldest first, at most 50 messages), followed by room/user events.

## Client to server

| Type | JSON fields | Meaning |
|---|---|---|
| `hello` | `protocol: u16`, `nickname: string` | Open the session; first frame only. |
| `join` | `room: string` | Join or create a room. |
| `leave` | `room: string` | Leave a room; a user must retain one room. |
| `say` | `room: string`, `text: string` | Send a message to a joined room. |
| `nick` | `nickname: string` | Change to a globally unique nickname. |
| `list_rooms` | none | Request known rooms. |
| `list_users` | `room: string` | Request room members. |
| `ping` | none | Application-level heartbeat; response is `pong`. |
| `typing` | `room: string`, `is_typing: boolean` | Notify room members that the sender started/stopped composing. The sender is not echoed. |

Examples:

```json
{"type":"join","room":"rust"}
{"type":"say","room":"rust","text":"Hello, RustChat!"}
{"type":"list_users","room":"rust"}
{"type":"ping"}
{"type":"typing","room":"rust","is_typing":true}
```

## Server to client

| Type | Fields |
|---|---|
| `welcome` | `user_id`, `protocol`, `motd` |
| `message` | `id`, `room`, `from`, `text`, `ts` |
| `system` | nullable `room`, `text`, `ts` |
| `user_joined`, `user_left` | `room`, `nickname` |
| `nick_changed` | `old`, `new` |
| `rooms` | `rooms: string[]` |
| `users` | `room`, `users: string[]` |
| `error` | `code`, `message` |
| `kicked` | `reason` |
| `announcement` | `text`, `ts` |
| `pong` | none |
| `typing` | `room`, `nickname`, `is_typing` |

Timestamps are RFC 3339 UTC strings. Message IDs and session IDs are UUIDv7.

## Validation and limits

- Nickname: 2–24 ASCII characters from `[A-Za-z0-9_-]`; uniqueness ignores ASCII case.
- Room: 1–32 ASCII lowercase letters, digits, `_`, or `-`.
- Message: trimmed, 1–2000 Unicode scalar values, and no control characters.
- WebSocket message/frame maximum: 8 KiB.
- Default per-connection application rate: five client messages per rolling three-second window; configuration is available on the server CLI/environment.
- Typing updates are separately limited by `RUSTCHAT_TYPING_INTERVAL_MS` (default 1000 ms per connection).

Invalid input returns an `error` message. Rate-limit errors use `rate_limited`. Additional server errors include `protocol_mismatch`, `invalid_nickname`, `nickname_in_use`, `invalid_room`, `not_in_room`, `invalid_message`, `text_required`, and `history_unavailable`.

## Versioning

`PROTOCOL_VERSION` is defined in `crates/common/src/lib.rs`. It was incremented for the Typing message. Increment it only for incompatible message-shape or semantic changes. During a future transition, support explicit version negotiation rather than silently accepting incompatible clients.
