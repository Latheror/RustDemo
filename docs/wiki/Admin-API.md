# Admin API

All `/api/admin/*` routes require `Authorization: Bearer <ADMIN_TOKEN>`. The server refuses to start without `ADMIN_TOKEN` or when it contains fewer than 16 characters. Authentication compares token bytes using `subtle::ConstantTimeEq`.

Errors use one shape:

```json
{"error":{"code":"unauthorized","message":"A valid admin bearer token is required"}}
```

## Endpoints

| Method and path | Description |
|---|---|
| `GET /api/admin/stats` | `200`; uptime, connected users, active rooms, retained total messages, messages per minute, connection peak, application bytes, and package version. |
| `GET /api/admin/users` | `200` JSON array; connected users with ID, nickname, IP, connection time, rooms, and per-session message count. |
| `GET /api/admin/rooms` | `200` JSON array; persisted rooms with connected-user and retained-message counts. |
| `GET /api/admin/connections?limit=100` | `200` JSON array of newest connection log entries. `limit` must be 1–1000 and defaults to 100. |
| `POST /api/admin/users/{id}/kick` | Empty request body; `200 {"status":"kicked"}` or `404` if no matching user is connected. |
| `POST /api/admin/announce` | JSON body `{"text":"..."}`; `200 {"status":"announced"}`. Text uses chat message validation. |
| `GET /api/admin/events` | `200 text/event-stream`; authenticated Server-Sent Events stream. |

### Response examples

```json
{
  "uptime_seconds": 720,
  "connected_users": 2,
  "active_rooms": 1,
  "total_messages": 14,
  "messages_per_minute": 3,
  "connection_peak": 4,
  "bytes_exchanged": 10240,
  "version": "0.1.0"
}
```

An item from `GET /api/admin/users`:

```json
{
  "id": "0195f1a0-7b00-7000-8000-000000000001",
  "nickname": "Alice",
  "ip": "127.0.0.1",
  "connected_at": "2026-01-01T10:00:00Z",
  "rooms": ["general"],
  "message_count": 4
}
```

Connection entries include `user_id`, `nickname`, nullable `ip`, `connected_at`, nullable `disconnected_at`, and nullable `duration_seconds`. Room entries include `name`, `user_count`, and `message_count`.

## Examples

```sh
export ADMIN_TOKEN='replace-with-a-random-token-at-least-16-chars'
curl -H "Authorization: Bearer $ADMIN_TOKEN" http://127.0.0.1:3000/api/admin/stats
curl -H "Authorization: Bearer $ADMIN_TOKEN" 'http://127.0.0.1:3000/api/admin/connections?limit=20'
curl -X POST -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"text":"Maintenance starts in five minutes."}' \
  http://127.0.0.1:3000/api/admin/announce
curl -X POST -H "Authorization: Bearer $ADMIN_TOKEN" \
  http://127.0.0.1:3000/api/admin/users/0195f1a0-7b00-7000-8000-000000000001/kick
```

The dashboard's bearer token is held in `sessionStorage` only. Do not put an admin token in a URL, source file, shell history, or public issue.

## SSE

`EventSource` cannot set an `Authorization` header, so the dashboard opens `/api/admin/events` with `fetch`, reads the response stream, and reconnects with exponential backoff. Each SSE event has a type such as `user_joined`, `user_left`, `message`, `nickname_changed`, `user_kicked`, or `announcement`. The `data:` field is JSON:

```text
event: announcement
data: {"kind":"announcement","data":{"text":"Maintenance"},"ts":"2026-01-01T10:00:00Z"}
```

If a slow subscriber falls behind the bounded event channel, it receives an `overflow` event with the skipped count.
