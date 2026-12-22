#!/usr/bin/env bash
# Show the content of the LOCAL dev database.
#
# The local DB lives in the docker volume "brain_brain-data" (inside Colima),
# so this mounts that volume read-only into a throwaway python container and
# dumps every table. Nothing is modified.
#
# Usage:
#   bash scripts/show-db.sh            # all tables
#   bash scripts/show-db.sh notes      # one table only
set -euo pipefail

VOLUME=$(docker volume ls --format '{{.Name}}' | grep 'brain-data' | head -1 || true)
if [[ -z "$VOLUME" ]]; then
  echo "no local brain-data volume found — start the dev stack first: mise run dev" >&2
  exit 1
fi

docker run --rm -i -v "$VOLUME":/data:ro python:3.12-slim python3 - "${1:-}" <<'PY'
import os
import sqlite3
import sys

only = sys.argv[1] if len(sys.argv) > 1 else ""
path = "/data/brain.db"

if not os.path.exists(path):
    print("no brain.db yet — the app creates it on first start")
    sys.exit(0)

con = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
con.row_factory = sqlite3.Row

tables = [
    r[0]
    for r in con.execute(
        "SELECT name FROM sqlite_master "
        "WHERE type='table' AND name NOT LIKE 'sqlite_%' "
        "AND name NOT LIKE 'notes_fts_%' ORDER BY name"
    )
]

for t in tables:
    if only and t != only:
        continue
    rows = con.execute(f"SELECT * FROM {t}").fetchall()
    print(f"\n== {t} ({len(rows)} rows) ==")
    if not rows:
        continue
    cols = list(rows[0].keys())
    print(" | ".join(cols))
    print("-" * 80)
    for r in rows:
        print(" | ".join(str(r[c])[:60] for c in cols))
PY
