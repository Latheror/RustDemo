# RustChat

RustChat est un chat temps reel compose d'un serveur, d'un client terminal et d'un dashboard d'administration. Le projet est construit par phases ; la phase 1 fournit le workspace, le protocole partage et sa validation.

## Demarrage

Prerequis : Rust stable recent avec `rustfmt` et `clippy`.

```powershell
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo doc --no-deps --workspace
```

## Structure

- `crates/common` : protocole JSON versionne et validation sans I/O.
- `crates/server` : futur serveur HTTP/WebSocket.
- `crates/client-tui` : futur client terminal.
- `docs/wiki` : documentation technique du projet.

## Phases

La feuille de route complete est decrite dans [les instructions du projet](instructions.md). Les decisions d'architecture seront documentees dans `docs/wiki/ADR/` au fil des phases.
