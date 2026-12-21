# syntax=docker/dockerfile:1
# Slice 1: backend only. The SolidJS frontend build stage is added in slice 3.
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
# Run as non-root (spec section 10). UID/GID 10001 is fixed so the host can
# chown the data volume deterministically (see ansible/provision.yml note).
USER brain
ENV DATABASE_PATH=/data/brain.db
EXPOSE 8080
CMD ["brain"]
