#!/usr/bin/env bash
# Local dev stack: backend only for now. The SolidJS frontend dev server
# (slice 3) will join this workflow as a separate mise task.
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

docker compose -f docker-compose.yml -f compose.local.yml up --build app
