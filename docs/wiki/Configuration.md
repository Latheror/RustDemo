# Configuration

The server reads command-line options and matching environment variables through Clap. CLI values take precedence over environment values. `ADMIN_TOKEN` is required; the server exits before listening if it is absent or shorter than 16 characters.

| Option | Environment variable | Default | Description |
|---|---|---|---|
| `--bind` | `RUSTCHAT_BIND_ADDR` | `127.0.0.1:3000` | HTTP and WebSocket listen address. |
| `--rate-limit` | `RUSTCHAT_RATE_LIMIT` | `5` | Allowed client protocol messages per window; must be positive. |
| `--rate-window-secs` | `RUSTCHAT_RATE_WINDOW_SECS` | `3` | Rolling per-connection rate window; must be positive. |
| `--heartbeat-interval-secs` | `RUSTCHAT_HEARTBEAT_INTERVAL_SECS` | `20` | Server WebSocket ping interval; must be positive. |
| `--heartbeat-timeout-secs` | `RUSTCHAT_HEARTBEAT_TIMEOUT_SECS` | `60` | Disconnect timeout; must exceed the ping interval. |
| `--database-url` | `DATABASE_URL` | `sqlite://rustchat.db` | SQLx SQLite URL. |
| `--retention-days` | `RUSTCHAT_RETENTION_DAYS` | `30` | Startup message-retention period. |
| — | `ADMIN_TOKEN` | Required | Admin bearer token, at least 16 characters. |
| — | `RUST_LOG` | Subscriber default | `tracing-subscriber` filter, e.g. `rustchat_server=info`. |

The TUI accepts `--server` (default `ws://127.0.0.1:3000/ws`), `--nick` (default `Guest`), and `--room` (default `general`). V1 TUI connections use `ws://`; use a supported TLS-capable reverse proxy or a later client version for `wss://`.

Copy `.env.example` to a private environment file and export its values in the shell or your process manager. The Rust executable does not automatically load `.env`.

## PowerShell example

```powershell
$env:ADMIN_TOKEN = 'replace-this-with-a-unique-secret-value'
$env:DATABASE_URL = 'sqlite://rustchat.db'
$env:RUSTCHAT_BIND_ADDR = '127.0.0.1:3000'
cargo run -p rustchat-server
```
