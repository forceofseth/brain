# Backup & restore runbook

Backup design: hourly cron on the server takes a consistent SQLite snapshot
(`VACUUM INTO`), encrypts it with **age** to a **public key** (the private key
lives only in your Bitwarden vault — never on the server), and uploads to
**Exoscale SOS** (S3-compatible object storage, Geneva zone, bucket
`brain-backup`). After each upload the script deletes backups older than
**7 days** (`rclone delete --min-age 7d`) — rotation is script-side.

## What lives where

| Item | Location |
|---|---|
| Encrypted backups | Exoscale SOS bucket `brain-backup` (Geneva zone; 7-day rotation by script) |
| age **public** key | `/etc/brain/age-recipient.txt` on the server |
| age **private** key | **Bitwarden vault** item `brain-age-private-key` — never on the server, never in a file |
| SOS credentials | server: `/root/.config/rclone/rclone.conf` (0600 root) · Mac: Bitwarden item `brain-sos-credentials` |
| App token | server: `/opt/brain/.env` · Mac: Bitwarden item `brain-app-token` |
| Backup script | `/usr/local/sbin/brain-backup.sh` (cron: hourly, minute 7) |
| Backup log | `/var/log/brain-backup.log` on the server |

## Restore drill (quarterly) — one command

```bash
cd ~/Documents/dev/brain
mise run restore        # or: bash scripts/restore.sh
```

The script fetches the SOS credentials and age key **from Bitwarden at
runtime** (nothing stored), downloads the newest backup, decrypts it, and
verifies the database (note count + schema). Temp files are cleaned up on
exit. Requires a vault session: `export BW_SESSION=$(cat ~/.bw-session)` or
fresh `bw unlock --raw`.

A backup that has never been restored is a hypothesis, not a backup — run
this drill quarterly and note the date.

## Full restore (e.g. after a rebuild)

```bash
# 1. Run the drill first to get a decrypted, verified DB — or do it manually:
export BW_SESSION=$(cat ~/.bw-session)
bw get notes "brain-sos-credentials" > /tmp/creds && chmod 600 /tmp/creds
# build a temp rclone.conf from /tmp/creds (see scripts/restore.sh), then:
rclone --config /tmp/rclone.conf copy sos:brain-backup ./restore --include "*.age"
bw get notes "brain-age-private-key" > /tmp/agekey && chmod 600 /tmp/agekey
age -d -i /tmp/agekey ./restore/brain-<timestamp>.db.age > brain.db
rm -f /tmp/creds /tmp/agekey /tmp/rclone.conf

# 2. On the fresh server, stop the app, replace the database, restart:
cd /opt/brain
docker compose down
cp brain.db /var/lib/docker/volumes/brain_brain-data/_data/brain.db
docker compose up -d

# 3. Verify (token from the vault):
TOKEN=$(bw get notes "brain-app-token")
curl -H "Authorization: Bearer $TOKEN" https://brain.lukaskiefer.dev/notes
```

> ⚠️ Backups taken **before 2026-12-22** contain older schema shapes
> (tags/note_tags, space column). Restoring those into the current code
> requires a migration — that work is planned for go-live. Backups from
> 2026-12-22 onward match the current schema.

## Rebuild after compromise (spec section 10)

1. Destroy the VPS, provision a fresh one (never "clean up" a compromised host).
2. Update the Porkbun A record for `brain.lukaskiefer.dev` to the new IP.
3. Run the Ansible playbook (`ansible/provision.yml`) — secrets are pulled
   from Bitwarden at deploy time.
4. Restore the database as above.
5. Rotate the app token everywhere (Shortcut, CLI, browser) — update the
   Bitwarden item `brain-app-token` and re-provision.
