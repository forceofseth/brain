#!/usr/bin/env bash
# Hourly full backup: consistent SQLite snapshot -> age encrypt -> Exoscale SOS.
# Runs from cron on the server (see ansible/provision.yml).
#
# Required on the server:
#   /etc/brain/age-recipient.txt    -> age PUBLIC key (private key stays offline!)
#   /root/.config/rclone/rclone.conf -> [sos] remote: S3 backend, Exoscale
#                                      endpoint, IAM API key with SOS scope
# Rotation: this script deletes backups older than 7 days after each upload
#   (rclone delete --min-age 7d) — no bucket lifecycle rule required.
# Restore: see docs/restore.md
set -euo pipefail

DATABASE_PATH="${DATABASE_PATH:-/data/brain.db}"
RECIPIENT_FILE="${AGE_RECIPIENT_FILE:-/etc/brain/age-recipient.txt}"
: "${SOS_BUCKET:?SOS_BUCKET must be set, e.g. SOS_BUCKET=brain-backup}"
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

echo "[backup] uploading to sos:$SOS_BUCKET"
rclone copy "$TMP/$FILE.age" "sos:$SOS_BUCKET/"

echo "[backup] rotating: deleting backups older than 7 days"
rclone delete "sos:$SOS_BUCKET" --min-age 7d

echo "[backup] done: $FILE.age"
