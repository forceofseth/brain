#!/usr/bin/env bash
# Show the LIVE database content via the running app's API (curl).
#
# Unlike show-db.sh (which reads the raw SQLite file inside the docker
# volume), this talks to the running app — so it shows exactly what the
# API sees right now: active notes, archived notes, and categories.
#
# Usage:
#   bash scripts/show-live.sh                  # local stack (http://localhost:8080)
#   bash scripts/show-live.sh https://brain.lukaskiefer.dev   # live server
#
# Token: read from .env (BRAIN_TOKEN) for local; pass as $BRAIN_TOKEN env
# var to override (e.g. for the server).
set -euo pipefail
cd "$(dirname "$0")/.."

BASE="${1:-http://localhost:8080}"
if [[ -z "${BRAIN_TOKEN:-}" ]]; then
  BRAIN_TOKEN=$(grep '^BRAIN_TOKEN=' .env | cut -d= -f2)
fi
AUTH="Authorization: Bearer $BRAIN_TOKEN"

pretty() { python3 -m json.tool; }

echo "=== ACTIVE NOTES (GET /notes) ==="
curl -s -H "$AUTH" "$BASE/notes" | pretty

echo
echo "=== ARCHIVED NOTES (GET /notes?archived=true) ==="
curl -s -H "$AUTH" "$BASE/notes?archived=true" | pretty

echo
echo "=== CATEGORIES (GET /categories) ==="
curl -s -H "$AUTH" "$BASE/categories" | pretty
