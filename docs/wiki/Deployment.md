# Deployment

## Build and configuration

Build a release server binary:

```sh
cargo build --release -p rustchat-server
```

Configure `ADMIN_TOKEN`, `DATABASE_URL`, and `RUSTCHAT_BIND_ADDR` through a protected process environment. Keep the SQLite database on persistent writable storage and limit its filesystem permissions. V1 speaks HTTP and WebSocket without native TLS.

## TLS reverse proxy

Caddy automatically handles TLS and WebSocket upgrades:

```caddyfile
chat.example.com {
    reverse_proxy 127.0.0.1:3000
}
```

For nginx, enable WebSocket upgrade headers and disable proxy buffering for SSE:

```nginx
location / {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
}

location /api/admin/events {
    proxy_pass http://127.0.0.1:3000;
    proxy_http_version 1.1;
    proxy_buffering off;
    proxy_cache off;
    proxy_read_timeout 1h;
}
```

Only accept proxy forwarding headers from a trusted proxy. The current server records the transport peer address and does not parse `X-Forwarded-For`.

## systemd example

```ini
[Unit]
Description=RustChat server
After=network.target

[Service]
User=rustchat
Group=rustchat
WorkingDirectory=/var/lib/rustchat
EnvironmentFile=/etc/rustchat/rustchat.env
ExecStart=/opt/rustchat/bin/rustchat-server --bind 127.0.0.1:3000
Restart=on-failure
RestartSec=3
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ReadWritePaths=/var/lib/rustchat

[Install]
WantedBy=multi-user.target
```

Set restrictive permissions on `/etc/rustchat/rustchat.env`; it contains the admin token. Test graceful shutdown and database backup/restore before upgrades.

## Containers

The three-stage Dockerfile builds the frontend with Node, builds the Rust server with the generated `web/dist`, and copies only the server binary and CA certificates into a minimal non-root Debian runtime:

```sh
docker build -t rustchat:local .
docker run --rm -p 3000:3000 \
  -e ADMIN_TOKEN="$ADMIN_TOKEN" \
  -e DATABASE_URL=sqlite:///data/rustchat.db \
  -v rustchat-data:/data \
  rustchat:local
```

The image exposes port 3000 and stores SQLite under `/data`. The volume must persist across container replacement. The image build is defined in CI; validate it on a machine with a running Docker daemon before release.
