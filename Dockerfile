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
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/brain /usr/local/bin/brain
ENV DATABASE_PATH=/data/brain.db
EXPOSE 8080
CMD ["brain"]
