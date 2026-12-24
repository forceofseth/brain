# brain

Personal, self-hosted **second brain** — capture notes and reminders in seconds
from iPhone, Mac, or any browser; a local AI model later proposes categories
that you confirm. Not Obsidian: own storage, Markdown export, no lock-in.

Full specification: [docs/second-brain-spec.md](docs/second-brain-spec.md) ·
Architecture overview: [docs/architecture-overview.md](docs/architecture-overview.md)

## Stack

- **Backend**: Rust — Axum, SQLx (SQLite, FTS5 search), token auth, single static binary
- **Frontend**: SolidJS + TypeScript + Vite **PWA** (installable, offline shell,
  mobile-first; served by the backend itself)
- **AI**: Ollama on the same VPS, localhost-only (slice 5)
- **Infra**: Docker + Caddy (automatic HTTPS) + Ansible provisioning
- **Backups**: hourly cron → age-encrypted (public key) → Exoscale SOS, 7-day rotation
- **CI**: GitHub Actions — fmt, clippy, tests, e2e, docker build on every push

## Repo layout

```
src/            Rust backend (lib + binary)
web/            SolidJS PWA (Vite); built into the Docker image
tests/          Integration tests (12 tests, all passing)
scripts/        dev.sh, test.sh, e2e.sh, backup.sh, restore.sh
mise.toml       task runner: dev / test / web / web-build / restore
ansible/        provision.yml — hardening + deploy + backup cron (idempotent)
.github/        CI workflow
docs/           spec, architecture overview, design, restore runbook
Dockerfile, docker-compose.yml, compose.local.yml, Caddyfile
```

## Local development

```bash
mise run dev        # full stack (PWA + API) on http://localhost:8080
                    # first run creates a local .env with a random token
mise run test       # fmt + clippy + 12 tests (in the Rust container)
mise run web        # Vite dev server on :5173 with API proxy (hot reload)
mise run web-build  # typecheck + build the frontend into web/dist
mise run restore    # backup restore drill (needs Bitwarden session)
```

Open http://localhost:8080 and enter the token from `.env` (the PWA stores it
in localStorage). On a phone in the same network, use the Mac's IP instead of
localhost; "Add to Home Screen" installs the PWA.

### Try the API

```bash
TOKEN=...  # from .env

# capture a note (title optional; old shortcut payloads without title work)
curl -X POST http://127.0.0.1:8080/notes \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"title":"hello","content":"hello brain","source":"cli","categories":["test"]}'

# capture a reminder (due required)
curl -X POST http://127.0.0.1:8080/notes \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"content":"call Sarah","type":"reminder","due":"2026-01-16T15:00:00Z"}'

# list inbox only / filter by categories (ANY semantics)
curl "http://127.0.0.1:8080/notes?status=inbox" -H "Authorization: Bearer $TOKEN"
curl "http://127.0.0.1:8080/notes?categories=Work,Family" -H "Authorization: Bearer $TOKEN"

# full-text search (FTS5 over title + content, prefix matching)
curl "http://127.0.0.1:8080/search?q=verzasca" -H "Authorization: Bearer $TOKEN"

# end-to-end test against a running instance
BASE_URL=http://127.0.0.1:8080 BRAIN_TOKEN=$TOKEN bash scripts/e2e.sh
```

API details: [docs/design.md](docs/design.md)

## Data model

- `notes(id, title, content, source, status, note_type, due, created_at, updated_at)`
  — status: `inbox` → `overview` (→ `done` for reminders)
- `categories(id, name UNIQUE)` + `note_categories(note_id, category_id)`
  — one note can have multiple global categories
- `notes_fts` — FTS5 index over title + content, kept in sync by triggers

Pre-live the DB is disposable; explicit migrations arrive at go-live.

## Deploy to your netcup VPS

1. Order the VPS (Ubuntu 24.04), deposit your SSH public key at ordering.
2. `cp ansible/inventory.ini.example ansible/inventory.ini` — fill in the server IP.
3. Create `ansible/secrets.yml` with `ansible-vault` containing:
   `ssh_public_key`, `brain_token`, `age_recipient` (public key),
   `sos_access_key`, `sos_secret_key`, `sos_endpoint`, `sos_bucket`.
4. Run: `ansible-playbook -i ansible/inventory.ini ansible/provision.yml --ask-vault-pass`

The playbook hardens the server (key-only SSH, UFW, fail2ban, auto-updates,
swap), installs Docker, deploys the app + Caddy, and sets up the hourly
encrypted backup cron. Idempotent — re-run for updates and rebuilds.

Manual deploy: `ssh brain-server 'cd /opt/brain && sudo git pull && sudo docker compose down && sudo docker compose up -d --build'`

Backup & restore: [docs/restore.md](docs/restore.md) ·
Secrets management: [docs/secrets-management.md](docs/secrets-management.md) ·
Web push + daily nudge: [docs/webpush.md](docs/webpush.md)

## Status

Slices 1–5 + notifications: capture API + **PWA** (inbox, overview with
search & category filters, note/reminder detail with categories and date
sheets, create flow, installable with offline shell), AI categorization
(slice 5, Ollama) with propose-and-confirm, AI note rewrite, and reminder
delivery via **Web Push** (in-app scheduler, exactly-once firing, deep links
into the app) plus the **daily inbox nudge** (spec 4.6, configurable evening
time). **Web Push is the sole delivery channel**, verified on an iPhone Home
Screen PWA: notification taps open the reminder directly in the app.
Post-cleanup delivery, tap behavior, and secret cleanup are confirmed.
Notification controls are disabled in macOS browser tabs (installed Mac and
mobile PWAs are unchanged); existing browser subscriptions are not removed.
Next: go-live migrations. See the spec for the full phase plan.
