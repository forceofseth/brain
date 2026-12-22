# brain

Personal, self-hosted **second brain** — capture notes and reminders in seconds
from iPhone, Mac, or any browser; a local AI model later proposes categories
that you confirm. Not Obsidian: own storage, Markdown export, no lock-in.

Full specification: [docs/second-brain-spec.md](docs/second-brain-spec.md) ·
Architecture overview: [docs/architecture-overview.md](docs/architecture-overview.md)

## Stack

- **Backend**: Rust — Axum, SQLx (SQLite), token auth, single static binary
- **Frontend**: SolidJS + TypeScript + Vite SPA (slice 3 — not yet included)
- **AI**: Ollama on the same VPS, localhost-only (slice 5)
- **Infra**: Docker + Caddy (automatic HTTPS) + Ansible provisioning
- **Backups**: hourly cron → age-encrypted (public key) → Exoscale SOS, 7-day rotation
- **CI**: GitHub Actions — fmt, clippy, tests, e2e, docker build on every push

## Repo layout

```
src/            Rust backend (lib + binary)
tests/          Integration tests (9 tests, all passing)
scripts/        e2e.sh (end-to-end test), backup.sh (hourly encrypted backup)
ansible/        provision.yml — hardening + deploy + backup cron (idempotent)
.github/        CI workflow
docs/           spec, architecture overview, design, restore runbook
Dockerfile, docker-compose.yml, Caddyfile
```

## Local development

```bash
cp .env.example .env        # set BRAIN_TOKEN=anything for local dev
cargo run                   # serves on http://127.0.0.1:8080
cargo test                  # 9 integration tests
```

### Try the API

```bash
TOKEN=...  # from .env

# capture a note
curl -X POST http://127.0.0.1:8080/notes \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"content":"hello brain","source":"cli","space":"personal","categories":["test"]}'

# capture a reminder (due required)
curl -X POST http://127.0.0.1:8080/notes \
  -H "Authorization: Bearer $TOKEN" -H "Content-Type: application/json" \
  -d '{"content":"call Sarah","type":"reminder","due":"2026-01-16T15:00:00Z"}'

# list inbox, work space only
curl "http://127.0.0.1:8080/notes?status=inbox&space=work" -H "Authorization: Bearer $TOKEN"

# end-to-end test against a running instance
BASE_URL=http://127.0.0.1:8080 BRAIN_TOKEN=$TOKEN bash scripts/e2e.sh
```

API details: [docs/design.md](docs/design.md)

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

Backup & restore: [docs/restore.md](docs/restore.md)

## Status

Slice 1 of the phased plan: capture API + foundation (auth, tests, CI, Docker,
Ansible, backups). Next slices: web UI (SolidJS), search, AI categorization.
See the spec for the full phase plan.
