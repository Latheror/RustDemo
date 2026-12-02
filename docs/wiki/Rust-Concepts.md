# Rust concepts in RustChat

The examples below point to the implementation rather than standalone demonstrations.

| Concept | Where it appears | Why it is used |
|---|---|---|
| Ownership and borrowing | [`handle_client_message`](../../crates/server/src/lib.rs#L1181) | Protocol payloads are validated, then moved into message/event values; clones are explicit when one value has multiple consumers. |
| `Arc` shared ownership | [`AppState` and `Inner`](../../crates/server/src/lib.rs#L97) | Axum clones a cheap state handle while all connections share the same registry, channels, and metrics. |
| `RwLock` and lock scope | [`register` / `send_to`](../../crates/server/src/lib.rs#L348) | The registry protects brief synchronous mutations/snapshots; guards are released before any `.await`. |
| Bounded `mpsc` | [`ClientRecord`](../../crates/server/src/lib.rs#L120) and [`run_client`](../../crates/server/src/lib.rs#L1040) | Each connection has a bounded outbound mailbox and a full queue causes a clean close instead of unbounded buffering. |
| `broadcast` | [`ServerEvent`](../../crates/server/src/lib.rs#L154) and SSE handler | Admin subscribers receive live events without coupling the chat path to each dashboard client. |
| Async task and SQLx | [`run_writer`](../../crates/server/src/database.rs#L284) | A single Tokio task owns ordered asynchronous database writes. |
| `tokio::select!` | [`run_client`](../../crates/server/src/lib.rs#L1040) | Socket reads, bounded outbound messages, close signals, and heartbeat ticks progress without holding a lock across `.await`. |
| Traits and generics | [`serve<F>`](../../crates/server/src/lib.rs#L813) | A generic `Future` supplies shutdown behavior without coupling the library to a signal source. |
| `thiserror` and typed validation errors | [`ValidationError`](../../crates/common/src/lib.rs#L17) | Callers can distinguish invalid nickname, room, and message input without parsing strings. |
| Serde tagged enums | [`ClientMessage` and `ServerMessage`](../../crates/common/src/lib.rs#L78) | The JSON `type` discriminator makes protocol variants explicit and forward-readable. |

These are educational examples, not abstractions for their own sake. See [[Architecture]] for the complete data and concurrency flow.
