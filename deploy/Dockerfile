# Stage 1: Build Svelte 5 PWA frontend
FROM node:22-slim AS web-builder
RUN corepack enable && corepack prepare pnpm@latest --activate
WORKDIR /app/web
COPY web/package.json web/pnpm-workspace.yaml ./
RUN pnpm install
COPY web/ ./
RUN pnpm run build

# Stage 2: Compile salo-server with embedded web/dist
FROM rust:1-bookworm AS rust-builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates/ ./crates/
COPY --from=web-builder /app/web/dist ./web/dist
RUN cargo build --release -p salo-server

# Stage 3: Minimal runtime image
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates sqlite3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /data salo

COPY deploy/docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh

COPY --from=rust-builder /app/target/release/salo-server /usr/local/bin/salo-server

# No USER line: the entrypoint starts as root only to pick the account that owns /data
# (salo for a new volume), then drops to it before the server runs.
WORKDIR /data
VOLUME ["/data"]

ENV SALO_HOST=0.0.0.0 \
    SALO_PORT=8080 \
    SALO_DB_PATH=/data/salo.db \
    SALO_EXTERNAL_LOOKUPS=true

EXPOSE 8080
ENTRYPOINT ["sh", "/usr/local/bin/docker-entrypoint.sh"]
CMD ["/usr/local/bin/salo-server"]
