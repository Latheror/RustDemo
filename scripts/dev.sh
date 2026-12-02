#!/usr/bin/env sh
set -eu

mode="${1:-server}"
if [ "$#" -gt 0 ]; then
    shift
fi

export ADMIN_TOKEN="${ADMIN_TOKEN:-local-rustchat-development-token}"
export DATABASE_URL="${DATABASE_URL:-sqlite://rustchat-dev.db}"
export RUST_LOG="${RUST_LOG:-rustchat_server=info}"

case "$mode" in
    web)
        exec npm --prefix web run dev -- --open
        ;;
    server)
        npm --prefix web run build
        exec cargo run -p rustchat-server -- --bind 127.0.0.1:3000 "$@"
        ;;
    full)
        npm --prefix web run build
        cargo build -p rustchat-server
        server_pid=""
        cleanup() {
            if [ -n "$server_pid" ]; then
                kill -TERM "$server_pid" 2>/dev/null || true
                wait "$server_pid" 2>/dev/null || true
            fi
        }
        trap cleanup EXIT INT TERM
        ./target/debug/rustchat-server --bind 127.0.0.1:3000 &
        server_pid=$!
        npm --prefix web run dev -- --open
        ;;
    *)
        echo "Usage: scripts/dev.sh [server|web|full]" >&2
        exit 2
        ;;
esac
