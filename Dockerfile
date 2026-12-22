# syntax=docker/dockerfile:1
# Slice 1+3: Rust API + SolidJS PWA in a single image.
# The frontend is built in a node stage; the final image serves both the
# API and the static PWA (STATIC_DIR).

FROM node:22-bookworm-slim AS web-builder
# npm 10 (bundled with node:22) intermittently crashes with
# "Exit handler never called!" on CI BuildKit — upgrade it first.
RUN npm install -g npm@latest
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ .
RUN npm run build

FROM rust:1-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 brain \
    && useradd -u 10001 -g 10001 -M -s /usr/sbin/nologin brain \
    && mkdir -p /data \
    && chown 10001:10001 /data
COPY --from=builder /app/target/release/brain /usr/local/bin/brain
COPY --from=web-builder /web/dist /app/web/dist
# Run as non-root (spec section 10). UID/GID 10001 is fixed so the host can
# chown the data volume deterministically (see ansible/provision.yml note).
USER brain
ENV DATABASE_PATH=/data/brain.db
ENV STATIC_DIR=/app/web/dist
EXPOSE 8080
CMD ["brain"]
