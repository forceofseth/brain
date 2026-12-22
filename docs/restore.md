# Backup & restore runbook

Backup design (spec v0.4.1; provider switched to Exoscale SOS in v0.4.4): hourly
cron on the server takes a consistent SQLite snapshot (`VACUUM INTO`), encrypts
it with **age** to a **public key** (the private key stays offline in your
password manager), and uploads to **Exoscale SOS** (S3-compatible object
storage, Geneva zone). After each upload the script deletes backups older than
**7 days** (`rclone delete --min-age 7d`) — rotation is script-side, no bucket
lifecycle rule required.

## What lives where

| Item | Location |
|---|---|
| Encrypted backups | Exoscale SOS bucket `brain-backups` (Geneva zone; 7-day rotation by script) |
| age **public** key | `/etc/brain/age-recipient.txt` on the server |
| age **private** key | Offline, in your password manager — never on the server |
| SOS credentials | `/root/.config/rclone/rclone.conf` on the server (IAM API key, SOS scope) |
| Backup script | `/usr/local/sbin/brain-backup.sh` (cron: hourly, minute 7) |
| Backup log | `/var/log/brain-backup.log` |

## Restore (e.g. after a rebuild)

```bash
# 1. On any machine with rclone + age configured:
rclone copy sos:brain-backups/ ./restore/ --include "*.age"

# 2. Pick the newest backup and decrypt with your OFFLINE private key:
age -d -i ~/offline/age-private-key.txt ./restore/brain-<timestamp>.db.age > brain.db

# 3. On the fresh server, stop the app, replace the database, restart:
cd /opt/brain
docker compose down
cp brain.db /var/lib/docker/volumes/brain_brain-data/_data/brain.db  # or your data path
docker compose up -d

# 4. Verify:
curl -H "Authorization: Bearer $BRAIN_TOKEN" https://brain.lukaskiefer.dev/notes
```

## Restore drill (quarterly)

A backup that has never been restored is a hypothesis, not a backup.
Once a quarter:

1. Download the newest backup from SOS to your Mac.
2. Decrypt it with the offline private key.
3. Open the SQLite file (`sqlite3 brain.db "SELECT COUNT(*) FROM notes;"`) and
   spot-check a few notes.
4. Note the date in your password manager / calendar.

## Rebuild after compromise (spec section 10)

1. Destroy the VPS, provision a fresh one (never "clean up" a compromised host).
2. Update the Porkbun A record for `brain.lukaskiefer.dev` to the new IP.
3. Run the Ansible playbook (`ansible/provision.yml`).
4. Restore the database as above.
5. Rotate the app token everywhere (Shortcut, CLI, browser).
