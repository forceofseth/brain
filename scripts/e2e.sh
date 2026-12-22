#!/usr/bin/env bash
# End-to-end test against a running brain instance.
# Usage: BASE_URL=http://127.0.0.1:8080 BRAIN_TOKEN=secret bash scripts/e2e.sh
set -euo pipefail

BASE_URL="${BASE_URL:-http://127.0.0.1:8080}"
TOKEN="${BRAIN_TOKEN:?BRAIN_TOKEN required}"
AUTH="Authorization: Bearer $TOKEN"
JSON="Content-Type: application/json"

echo "== health (no auth) =="
curl -sf "$BASE_URL/health" > /dev/null

echo "== unauthorized create must return 401 =="
code=$(curl -s -o /dev/null -w "%{http_code}" -X POST "$BASE_URL/notes" \
  -H "$JSON" -d '{"content":"x"}')
[ "$code" = "401" ] || { echo "FAIL: expected 401, got $code"; exit 1; }

echo "== capture a note =="
resp=$(curl -sf -X POST "$BASE_URL/notes" -H "$AUTH" -H "$JSON" \
  -d '{"content":"e2e note","source":"e2e","space":"personal","categories":["e2e"]}')
id=$(echo "$resp" | grep -o '"id":"[^"]*"' | head -1 | cut -d'"' -f4)
[ -n "$id" ] || { echo "FAIL: no id in response: $resp"; exit 1; }
echo "created note $id"

echo "== list contains the note =="
curl -sf "$BASE_URL/notes" -H "$AUTH" | grep -q "$id" || { echo "FAIL: note missing in list"; exit 1; }

echo "== space filter =="
curl -sf "$BASE_URL/notes?space=work" -H "$AUTH" | grep -q "$id" && { echo "FAIL: note leaked into work space"; exit 1; } || true

echo "== edit the note =="
curl -sf -X PATCH "$BASE_URL/notes/$id" -H "$AUTH" -H "$JSON" \
  -d '{"status":"categorized","categories":["E2E"]}' | grep -q '"status":"categorized"' \
  || { echo "FAIL: patch did not apply"; exit 1; }

echo "== categories endpoint lists the category =="
curl -sf "$BASE_URL/categories" -H "$AUTH" | grep -q '"name":"E2E"' \
  || { echo "FAIL: category missing from /categories"; exit 1; }

echo "== delete the note =="
curl -sf -X DELETE "$BASE_URL/notes/$id" -H "$AUTH" -o /dev/null

code=$(curl -s -o /dev/null -w "%{http_code}" "$BASE_URL/notes/$id" -H "$AUTH")
[ "$code" = "404" ] || { echo "FAIL: expected 404 after delete, got $code"; exit 1; }

echo "E2E OK"
