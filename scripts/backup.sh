#!/usr/bin/env bash
# Hourly full backup: consistent SQLite snapshot -> age encrypt -> Backblaze B2.
# Runs from cron on the server (see ansible/provision.yml).
#
# Required on the server:
#   /etc/brain/age-recipient.txt   -> age PUBLIC key (private key stays offline!)
#   /root/.config/rclone/rclone.conf -> [b2] remote with bucket-scoped app key
# Rotation: Backblaze B2 bucket lifecycle rule deletes objects older than 7 days.
# Restore: see docs/restore.md
set -euo pipefail

DATABASE_PATH="${DATABASE_PATH:-/data/brain.db}"
RECIPIENT_FILE="${AGE_RECIPIENT_FILE:-/etc/brain/age-recipient.txt}"
B2_BUCKET="${B2_BUCKET:-brain-backups}"
STAMP=$(date -u +%Y%m%dT%H%M%SZ)
FILE="brain-$STAMP.db"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

RECIPIENT=$(cat "$RECIPIENT_FILE")

echo "[backup] snapshotting $DATABASE_PATH"
# VACUUM INTO produces a consistent copy even while the app is running.
sqlite3 "$DATABASE_PATH" "VACUUM INTO '$TMP/$FILE';"

echo "[backup] encrypting with age (recipient: ${RECIPIENT:0:12}...)"
age -r "$RECIPIENT" -o "$TMP/$FILE.age" "$TMP/$FILE"

echo "[backup] uploading to b2:$B2_BUCKET"
rclone copy "$TMP/$FILE.age" "b2:$B2_BUCKET/"

echo "[backup] done: $FILE.age"
