#!/usr/bin/env bash
# Restore drill: download the newest backup from Exoscale SOS, decrypt it
# with the age private key from Bitwarden, and verify the database.
# All secrets are fetched from the vault at runtime — nothing is stored.
#
# Session: uses $BW_SESSION if set, else $HOME/.bw-session.
# Usage: scripts/restore.sh   (or: mise run restore)
set -euo pipefail

if [ -z "${BW_SESSION:-}" ] && [ -f "$HOME/.bw-session" ]; then
  BW_SESSION=$(cat "$HOME/.bw-session")
  export BW_SESSION
fi
if [ -z "${BW_SESSION:-}" ]; then
  echo "error: no Bitwarden session. Run: export BW_SESSION=\$(bw unlock --raw)" >&2
  exit 1
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
chmod 700 "$WORK"

echo "[restore] fetching SOS credentials + age key from Bitwarden..."
bw get notes "brain-sos-credentials" > "$WORK/creds"
bw get notes "brain-age-private-key" > "$WORK/agekey"
chmod 600 "$WORK/creds" "$WORK/agekey"

AK=$(grep '^access_key=' "$WORK/creds" | cut -d= -f2-)
SK=$(grep '^secret_key=' "$WORK/creds" | cut -d= -f2-)
EP=$(grep '^endpoint=' "$WORK/creds" | cut -d= -f2-)
BKT=$(grep '^bucket=' "$WORK/creds" | cut -d= -f2-)
REGION=$(echo "$EP" | sed -E 's#https://sos-([^.]+)\.exo\.io#\1#')

cat > "$WORK/rclone.conf" <<EOF
[sos]
type = s3
provider = Other
access_key_id = $AK
secret_access_key = $SK
endpoint = $EP
region = $REGION
force_path_style = true
EOF
chmod 600 "$WORK/rclone.conf"

echo "[restore] downloading backups from sos:$BKT ..."
rclone --config "$WORK/rclone.conf" copy "sos:$BKT" "$WORK/" --include "*.age"
NEWEST=$(ls -t "$WORK"/*.age | head -1)
echo "[restore] newest backup: $(basename "$NEWEST")"

echo "[restore] decrypting with the age key from the vault..."
# NOTE: age writes warnings to stderr — keep them out of the output file!
age -d -i "$WORK/agekey" "$NEWEST" > "$WORK/brain.db" 2>"$WORK/age.log" \
  || { echo "[restore] decryption FAILED:"; cat "$WORK/age.log"; exit 1; }

echo "[restore] verifying database..."
sqlite3 "$WORK/brain.db" "SELECT '[restore] OK: ' || COUNT(*) || ' notes in restored backup' FROM notes;"
echo -n "[restore] notes table columns: "
sqlite3 "$WORK/brain.db" "SELECT group_concat(name, ', ') FROM pragma_table_info('notes');"
echo "[restore] drill passed (temp files cleaned up on exit)."
