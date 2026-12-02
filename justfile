build:
    npm --prefix web run build
    cargo build --workspace --release

test:
    npm --prefix web run build
    cargo test --workspace
    npm --prefix web run test

web-install:
    npm --prefix web ci

web-build:
    npm --prefix web run build

web-test:
    npm --prefix web run test

web-e2e:
    npm --prefix web run test:e2e

web-lint:
    npm --prefix web run lint
    npm --prefix web run typecheck

lint: web-lint
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings

doc: web-build
    cargo doc --no-deps --workspace

deny:
    cargo deny check

coverage: web-build
    cargo llvm-cov --workspace --all-targets --html

db-migrate:
    cargo run -p rustchat-server -- --database-url sqlite://rustchat-dev.db --migrate-only

db-reset:
    cargo run -p rustchat-server -- --database-url sqlite://rustchat-dev.db --reset-development-db

typos:
    typos

dev-server:
    sh scripts/dev.sh server

dev-web:
    sh scripts/dev.sh web

dev-full:
    sh scripts/dev.sh full

docker-build:
    docker build -t rustchat:local .

check-all: lint test web-e2e doc deny typos
