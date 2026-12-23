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
  -d '{"content":"e2e note","source":"e2e","categories":["e2e"]}')
id=$(echo "$resp" | grep -o '"id":"[^"]*"' | head -1 | cut -d'"' -f4)
[ -n "$id" ] || { echo "FAIL: no id in response: $resp"; exit 1; }
echo "created note $id"

echo "== list contains the note =="
curl -sf "$BASE_URL/notes" -H "$AUTH" | grep -q "$id" || { echo "FAIL: note missing in list"; exit 1; }

echo "== edit the note =="
curl -sf -X PATCH "$BASE_URL/notes/$id" -H "$AUTH" -H "$JSON" \
  -d '{"status":"overview","categories":["E2E"]}' | grep -q '"status":"overview"' \
  || { echo "FAIL: patch did not apply"; exit 1; }

echo "== categories endpoint lists the category =="
curl -sf "$BASE_URL/categories" -H "$AUTH" | grep -q '"name":"E2E"' \
  || { echo "FAIL: category missing from /categories"; exit 1; }

echo "== full-text search finds the note =="
curl -sf "$BASE_URL/search?q=e2e" -H "$AUTH" | grep -q "$id" \
  || { echo "FAIL: note missing from search results"; exit 1; }

echo "== archive the note (hidden from default list) =="
curl -sf -X POST "$BASE_URL/notes/$id/archive" -H "$AUTH" -o /dev/null
curl -sf "$BASE_URL/notes" -H "$AUTH" | grep -q "$id" \
  && { echo "FAIL: archived note still in default list"; exit 1; }
curl -sf "$BASE_URL/notes?archived=true" -H "$AUTH" | grep -q "$id" \
  || { echo "FAIL: archived note missing from archive list"; exit 1; }

echo "== unarchive restores it =="
curl -sf -X POST "$BASE_URL/notes/$id/unarchive" -H "$AUTH" -o /dev/null
curl -sf "$BASE_URL/notes" -H "$AUTH" | grep -q "$id" \
  || { echo "FAIL: unarchived note missing from list"; exit 1; }

echo "== permanent delete requires archived state =="
code=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "$BASE_URL/notes/$id" -H "$AUTH")
[ "$code" = "409" ] || { echo "FAIL: expected 409 deleting active note, got $code"; exit 1; }

echo "== archive + permanent delete =="
curl -sf -X POST "$BASE_URL/notes/$id/archive" -H "$AUTH" -o /dev/null
curl -sf -X DELETE "$BASE_URL/notes/$id" -H "$AUTH" -o /dev/null

code=$(curl -s -o /dev/null -w "%{http_code}" "$BASE_URL/notes/$id" -H "$AUTH")
[ "$code" = "404" ] || { echo "FAIL: expected 404 after delete, got $code"; exit 1; }

echo "E2E OK"
