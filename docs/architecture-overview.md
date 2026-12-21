# Second Brain — Architecture Overview

*Prepared for technical discussion. Status: specification v0.4.2, pre-implementation. Living spec: `second-brain-spec.md`.*

## 1. What it is

A personal, self-hosted "second brain" note app for one user. Notes and reminders are captured in seconds from iPhone, Mac, or any browser — text or voice — and land in an inbox. A local AI model later *proposes* categories for inbox notes; the human confirms. Later phases add semantic search, a RAG chat over notes, and more capture channels.

Explicitly not Obsidian: own tooling, own storage, Markdown export for portability. Private and work notes live in one database, separated by a `space` field (`personal` / `work`).

## 2. Architecture at a glance

```
iPhone                    Mac                    Any browser
┌──────────────────┐     ┌─────────────────┐     ┌──────────────────┐
│ iOS Shortcut:    │     │ Handy (on-device│     │ SolidJS SPA      │
│ text / Dictate   │     │ STT, pastes into│     │ (TypeScript,     │
│ Text / Remind    │     │ active field)   │     │ Vite build)      │
│ mode / space     │     │ + CLI capture   │     │                  │
└────────┬─────────┘     └────────┬────────┘     └────────┬─────────┘
         │  HTTPS POST, text only (audio never leaves device)
         └────────────────────────┼────────────────────────┘
                                  ▼
              ┌─────────────────────────────────────────────┐
              │ VPS — netcup 8 GB / 4 shared vCores      │
              │ Docker, Ubuntu 24.04                        │
              │                                             │
              │  Caddy ── HTTPS (Let's Encrypt),            │
              │         brain.lukaskiefer.dev (.dev = HSTS)  │
              │                                             │
              │  Rust/Axum backend                          │
              │   ├── REST API + token-auth middleware      │
              │   ├── serves SPA static files (ServeDir)    │
              │   ├── SQLx → SQLite (notes, tags, links,    │
              │   │   FTS5 full-text search)                │
              │   └── reqwest/ollama-rs → Ollama (HTTP)     │
              │                                             │
              │  Ollama (localhost ONLY — API has no auth)  │
              │   ├── LLM 7–14B quantized: categorization   │
              │   └── embeddings (phase 2)                  │
              │                                             │
              │  cron: reminders→ntfy (ph 2), daily nudge,  │
              │        backups, email poll (ph 2)           │
              │  cron hourly ── age-encrypted full backup  │
              │        → Backblaze B2, 7-day rotation       │
              └─────────────────────────────────────────────┘
                                  │
                    on-demand Markdown export ──> portability (manual)
```

Design principles: all devices are pure clients (no local backends); the VPS is always on; audio is transcribed on-device so only text crosses the wire; all AI runs on the user's own hardware via Ollama's HTTP API (backend language stays interchangeable); notes are exportable to Markdown at any time.

## 3. Key flows

- **Capture**: Shortcut / Handy / web form / CLI → `POST /notes {content, source, space, type?, due?}` → SQLite, `status: inbox`. Reminders are stored *immediately* with their due date — independent of any later session.
- **Categorization** (manual trigger, e.g. daily evening): UI button → backend loads inbox note + existing category list → Ollama `/api/generate` → JSON proposal (category, tags, optional suggested due date) → **human confirms/edits** → note filed. AI proposes, human disposes; no auto-filing.
- **Reminder delivery** (phase 2): cron scans due `pending` reminders → publishes to ntfy.sh → iOS notification → tap opens the note in the web UI → Done button (or a scoped "Done" HTTP action button on Android).

## 4. Tech stack & rationale

| Layer | Choice | Why |
|---|---|---|
| Backend | Rust — Axum, SQLx, reqwest/ollama-rs, tokio cron | Single static binary, low RAM, compile-time SQL checks, first-class testing; user preference. AI access is pure HTTP, so no Python ecosystem needed |
| Frontend | SolidJS + TypeScript + Vite (SPA) | Fine-grained reactivity; static build served by Axum; Docker multi-stage build (node build stage → final image = binary + `dist/`) |
| Database | SQLite (+ FTS5; sqlite-vec in phase 2) | Simple, portable, perfect for single-user scale; Litestream replication |
| AI runtime | Ollama on the same VPS, **localhost-only** | Local models, zero per-call cost, notes never processed by third parties |
| Speech-to-text | On-device: Handy (macOS), iOS Dictate Text | Privacy, speed, €0 server cost; upgrade path: Whisper Notes app (drop-in) |
| TLS/proxy | Caddy, automatic Let's Encrypt | Zero-config HTTPS; `.dev` TLD is HSTS-preloaded |
| Push (ph 2) | ntfy.sh | Simple pub/sub to iOS; supports action buttons |
| Backups | Hourly cron: consistent SQLite snapshot → **age public-key encryption** (private key offline) → **Backblaze B2**, 7-day lifecycle rotation + Object Lock; on-demand Markdown export for portability | Private key never on server; RPO ≤ 1 h (accepted trade-off) |

## 5. Security model

- **AuthN**: single-user bearer token, no accounts. Web UI "login" = one-time token entry (localStorage) → `Authorization: Bearer` on every request; same token in Shortcut/CLI; Axum middleware returns 401 otherwise. Rotation procedure documented.
- **In transit**: HTTPS everywhere; `.dev` enforces HTTPS in browsers.
- **Hardening (setup-day, via Ansible playbook — idempotent, also used for deploys and rebuilds)**: key-only SSH, no root login; default-deny firewall (Hetzner Cloud Firewall + UFW) leaving only 22/80/443; **Ollama bound to 127.0.0.1** (its API has no authentication — critical); fail2ban; unattended security upgrades; non-root containers; `.env` never committed.
- **At rest (honest limitation)**: SQLite file is plaintext on the VPS (permissions 600). Server-side encryption at rest has limited value — the app must decrypt at runtime, so the key lives on the same host; root compromise can read the data. Mitigations: hardening + monitoring + **immutable, encrypted offsite backups**. Client-side E2E encryption is a phase-3 option but conflicts with server-side AI.
- **If compromised**: rebuild runbook — destroy VPS → provision fresh → update DNS A record → run Ansible playbook → restore from B2 backups (decrypt with offline private key) → rotate token. ~1 hour, no data loss.

## 6. Reliability

- **Backups**: hourly cron full backup — consistent SQLite snapshot (`VACUUM INTO`) → age-encrypted (public key only on server; private key offline in password manager) → Backblaze B2 with 7-day lifecycle rotation and Object Lock; on-demand Markdown export for portability; quarterly restore drills. Accepted trade-off: RPO up to 1 hour vs Litestream's seconds.
- **CI on every push** (GitHub Actions): `cargo fmt`/`clippy`/`test` + frontend build + end-to-end test against an ephemeral docker-compose stack (never touches production). Only green commits deploy; previous image stays tagged for one-command rollback.

## 7. Scope

- **MVP (week 1)**: capture via Shortcut (text/voice/remind/space), Handy→web form, CLI, web form · inbox · list/view/edit/delete · to-do checkboxes · tags/categories · space filter · full-text search · AI categorization (propose-and-confirm) · Markdown export · foundation (VPS, hardening, auth, backups, tests, CI)
- **Phase 2**: reminder delivery (ntfy) + tick-off · daily categorization nudge · date extraction · share-sheet capture · email-to-inbox (IMAP poll) · OCR (on-device) · ask-your-brain RAG chat · related-notes sidebar · semantic search · PWA · structured todos · **AI text cleanup/reformatting during categorization** (before/after diff on confirm)
- **Phase 3 / deferred**: auto-categorization above threshold · fine-tuned model · native iOS voice app · APNs · client-side E2E encryption · weekly review (deferred by user)

## 8. Costs

~€8.63/month VPS (netcup VPS Lite 2 G12.5s, 8 GB RAM / 4 shared vCores, 3-month min. contract, upgrade path) + ~€0–5/month backup storage (B2). Constraint: 7B quantized LLM + 2–4 GB swap; 8B/14B after RAM upgrade. Domain already owned. STT €0 (on-device). AI €0 (local models). No per-call API costs anywhere.

## 9. Open points (good discussion starters)

1. Work-laptop policy: does the employer allow reaching a private VPS via plain HTTPS from the work device?
2. Is separation model A (one DB + `space` field) sufficient, or should work get a fully isolated second instance on the same VPS?
3. ~~Backup target~~ — resolved: **Backblaze B2** (hourly, age public-key encrypted, 7-day rotation).
4. Categorization model choice — constrained to **7B quantized (Q4_K_M)** on the 8 GB VPS (Qwen 2.5 7B vs Mistral 7B, benchmark on real notes); 8B/14B only after RAM upgrade.
5. Hosted ntfy.sh vs self-hosted ntfy (token privacy for the "Done" action button).
6. E2E encryption vs server-side AI — the fundamental trade-off to revisit in phase 3.
7. **Categorization timing** (raised by user): manual batch trigger vs **background auto-propose on every new note** — hybrid keeps capture instant while proposals wait in the inbox for human confirmation.
