#!/usr/bin/env bash
# Run the CI checks locally inside the Rust container.
# The Mac's Rust linker is broken, so all Rust builds happen in Docker.
# Mirrors .github/workflows/ci.yml: fmt --check, clippy, tests.
set -euo pipefail
cd "$(dirname "$0")/.."

docker run --rm \
  -v "$PWD":/app -w /app \
  -e CARGO_TARGET_DIR=/target \
  -v brain-target:/target \
  -v brain-registry:/usr/local/cargo/registry \
  rust:1-bookworm bash -c "
    rustup component add rustfmt clippy
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
  "
