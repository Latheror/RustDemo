FROM node:22-bookworm-slim AS web-build

WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1.93-bookworm AS rust-build

WORKDIR /app
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/ ./crates/
COPY --from=web-build /app/web/dist/ ./web/dist/
RUN cargo build --release -p rustchat-server

FROM debian:bookworm-slim AS runtime

RUN apt-get update \
    && apt-get install --yes --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home --home-dir /data rustchat \
    && mkdir -p /data \
    && chown rustchat:rustchat /data

COPY --from=rust-build /app/target/release/rustchat-server /usr/local/bin/rustchat-server
ENV RUSTCHAT_BIND_ADDR=0.0.0.0:3000 \
    DATABASE_URL=sqlite:///data/rustchat.db
WORKDIR /data
VOLUME ["/data"]
EXPOSE 3000
USER 10001:10001
ENTRYPOINT ["/usr/local/bin/rustchat-server"]
