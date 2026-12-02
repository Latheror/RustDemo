build:
    cargo build --workspace

test:
    cargo test --workspace

lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings

doc:
    cargo doc --no-deps --workspace

check-all: lint test doc
