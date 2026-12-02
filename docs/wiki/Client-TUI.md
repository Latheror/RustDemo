# TUI client

Build and run:

```powershell
cargo run -p rustchat-client-tui -- --server ws://127.0.0.1:3000/ws --nick Alice --room general
```

Options are `--server`, `--nick`, and `--room`. Nicknames and room names are validated before entering raw terminal mode.

## Shortcuts and commands

| Key/command | Action |
|---|---|
| Enter | Send the input text to the active room. |
| Tab | Switch to the next known room. |
| PgUp / PgDn | Scroll the conversation. |
| Left / Right, Home / End | Move the input cursor. |
| Backspace / Delete | Edit around the cursor. |
| Ctrl+C or `/quit` | Exit and restore the terminal. |
| `/nick <name>` | Request a nickname change. |
| `/join <room>` / `/leave [room]` | Join or leave a room. |
| `/rooms` / `/users [room]` | Request lists. |
| `/help` | Show local command help. |

Messages show timestamps and deterministic nickname colors. The side panel lists rooms and users; the status line shows connection state and measured round-trip latency.

## Design and recovery

`AppState`, `Action`, `update`, and `view` are in `crates/client-tui/src/lib.rs`. `update` produces protocol messages without terminal I/O, and `view` renders through ratatui. The executable's single `tokio::select!` loop combines crossterm events, WebSocket events, and heartbeat ticks. A network task handles protocol I/O and reconnects with capped exponential backoff; the active room is restored after a new `Welcome`.

Raw mode and the alternate screen are restored on normal exit, returned errors, and panics. The panic hook reports cleanup errors instead of suppressing them.

## Tests

`cargo test -p rustchat-client-tui` runs state/update tests, Ratatui `TestBackend` snapshots, and an integration test in which two network clients exchange a message through a live server.
