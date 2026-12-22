#!/usr/bin/env bash
# Local dev stack: PWA + API in one container (http://localhost:8080).
# For frontend hot-reload, additionally run `mise run web` (Vite on :5173
# with API proxy to :8080).
set -euo pipefail
cd "$(dirname "$0")/.."

# First run: create a gitignored local .env with a random token.
if [[ ! -f .env ]]; then
  token=$(openssl rand -hex 32)
  sed -e "s/^BRAIN_TOKEN=.*/BRAIN_TOKEN=$token/" \
      -e "s/^DOMAIN=.*/DOMAIN=localhost/" \
      .env.example > .env
  chmod 600 .env
  echo "created local .env with a random BRAIN_TOKEN (gitignored, chmod 600)"
fi

echo "app listening on http://localhost:8080"
echo "token for curl: $(grep '^BRAIN_TOKEN=' .env | cut -d= -f2)"
echo "stop with Ctrl-C; local data persists in the brain-data docker volume"

# The local compose override mounts ./web/dist into the container; build it
# first if missing (first run on a fresh clone).
if [[ ! -f web/dist/index.html ]]; then
  echo "building frontend (first run)…"
  npm --prefix web install
  npm --prefix web run build
fi

docker compose -f docker-compose.yml -f compose.local.yml up --build app
