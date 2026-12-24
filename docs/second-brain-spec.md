# Second Brain — Project Specification

*Version 0.8.0 — Web Push is the sole reminder + daily-nudge delivery channel; legacy channel code/config/docs removed and scanner interval renamed DELIVERY_POLL_SECS; post-cleanup iPhone delivery + tap and secret cleanup confirmed; passkey login via Pocket ID (pocket-id.org) parked as phase-2 item (section 6 item 9); dependency-update workflow + Dependabot alerts parked as phase-2 item (section 6 item 10); VPS patch & vulnerability management parked as phase-2 item (section 6 item 11). Previous: v0.7.1 — Production delivery switched to Web Push only after iPhone PWA verification. Previous: v0.7.0 — Web Push delivery + daily inbox nudge implemented; notification tap URL fixed to /overview/{id} (API route collision). Previous: v0.6.0 — personal/work space concept REMOVED entirely (schema, API, UI; one global note collection). Previous: v0.5.0 — schema unified to multi-category model (categories replace category+tags; links deferred; AI proposes existing categories only). Previous: v0.4.4 — backup provider switched to Exoscale SOS (Geneva zone), rotation now script-side (v0.4.4). Previous: v0.4.3 — Handy direct-to-app capture researched and parked (v0.4.3, section 6 item 8): Handy webhook paste target POSTs transcriptions straight to the app; open checks: auth header support + second hotkey. VPS: netcup 8 GB (v0.4.2, 7B constraint, upgrade path). Backups: hourly age-encrypted → SOS, 7-day rotation (v0.4.1). Setup via Ansible. AI text cleanup in phase 2. Categorization timing OPEN. A2 date extraction phase 2. Private/work space concept REMOVED (v0.6.0). Tech stack: Rust + SolidJS/TS/Vite. Weekly review DEFERRED. Daily nudge (4.6). Reminders direct at capture (4.5). App address: brain.lukaskiefer.dev (Porkbun). See `research/` notes.*

## 1. Vision

A personal AI "second brain" for notes, usable from a work laptop, a private computer, and a mobile phone. Notes are captured in seconds (text or voice), land in an inbox, and are later categorized by a small AI model into the existing note graph. Later phases add semantic linking/search (embeddings + RAG), reminders pushed to the phone, and possibly a fine-tuned small model.

Explicitly **not** Obsidian — own tooling, own storage, no lock-in.

## 2. Decisions (fixed in v0.2.4)

| Topic | Decision |
|---|---|
| MVP scope (week 1) | Capture (text + voice) on all devices → inbox → manual AI categorization |
| Architecture | **Self-hosted VPS runs everything**: backend + database + small AI models. Laptops and phone are pure clients. No laptop backend, no Cloudflare. |
| Note storage | **Database on the VPS** (SQLite to start, Postgres if it outgrows) + markdown export command for portability |
| Note editing | **Web UI editing + deleting of captured notes** (content, categories) via `PATCH /notes/{id}` and `DELETE /notes/{id}` (delete confirmed) — included in week 1; pairs with voice capture for fixing dictation errors |
| To-do lists | **Confirmed (v0.3.8)**: notes with markdown checkboxes (`- [ ]`), rendered as interactive checkboxes in the SolidJS UI (week 1, slice 3 — toggling PATCHes content); structured `type: todo` lists with per-item due dates → reminders (phase 2, section 4.7) |
| Auth | **Single-user bearer token** (no accounts, v0.3.8): web UI "login" = one-time token entry → localStorage → `Authorization: Bearer` on every request; same token in Shortcut/CLI; Axum middleware validates (401 on invalid); rotation procedure in rebuild runbook (section 10) |
| Data protection | HTTPS in transit (Caddy; `.dev` enforces HTTPS) · DB plaintext on VPS, permissions 600, non-root container — **honest limitation**: root compromise can read it; mitigated by section 10 hardening + monitoring · offsite backups **age-encrypted (public key; private key offline)** to **Exoscale SOS**, hourly, 7-day rotation (v0.4.1) · client-side E2E encryption possible phase 3 but conflicts with server-side AI (section 4.8) |
| Private/work separation | **REMOVED (v0.6.0, user decision 2026-12-22)** — the `space` concept is gone from schema, API and UI; one global note collection; categories are the only organization concept |
| Categorization AI | Small model on the VPS (**7B quantized Q4_K_M** on the 8 GB netcup VPS — 8B/14B only after RAM upgrade — via Ollama), manual trigger — run whenever you like (e.g. daily evening filing, see 4.6), **AI proposes / human confirms** |
| Linking related notes | Embeddings on the VPS (tiny model, e.g. nomic-embed-text) — phase 2; no LLM needed for linking |
| Voice transcription (STT) | **On-device, per device** — audio never uploaded. Mac: **Handy** (free, open-source, offline; hotkey push-to-talk, pastes text into the active field) — already in daily use, validated. iPhone: Shortcuts "Dictate Text" — **confirmed by user testing**; optional upgrade: Whisper Notes app (drop-in). Only transcribed **text** is sent to the VPS. |
| Reminders | **Captured directly at capture time** (Shortcut "Remind" mode / CLI `--remind`), stored immediately with `due` — **independent of categorization** (section 4.5). Delivery implemented: in-app scheduler → Web Push → Home Screen PWA. AI date extraction only *suggests* due dates |
| Phase 2 priorities | **Confirmed by user**: share-sheet capture, email-to-inbox, OCR capture, ask-your-brain (RAG chat), related-notes sidebar; **date extraction moved to phase 2 (v0.4.0)**; **full markdown rendering in note view marked as feature-for-later (user decision 2026-12-23)** — editor stays plain-text markdown source, view mode renders via marked + sanitizer; until then only `- [ ]`/`- [x]` checkbox lines are interpreted |
| Tech stack | **Backend: Rust** (user preference, v0.3.6 — validated): **Axum** + **SQLx** (SQLite) + **reqwest / ollama-rs** (Ollama HTTP API) + **fastembed / sqlite-vec** (embeddings, phase 2) + tokio cron; single static binary. **Frontend: SolidJS + TypeScript + Vite SPA** (user preference, v0.3.7) — built to static files in a Docker multi-stage build, served by Axum (`ServeDir`), same-origin JSON API; Askama dropped (no SSR needed for an auth-gated personal app; SolidStart in maintenance mode as of Solid 2.0). Auth token in localStorage → `Authorization` header (XSS trade-off accepted for personal app; httpOnly cookie optional later). Caveat: phase-3 fine-tuning tooling is Python-centric — separate side script, never in the backend |
| Expected cost | **~€8.63/month: netcup VPS Lite 2 G12.5s — 4 shared vCores, 8 GB RAM, 160 GB SSD (chosen v0.4.2; 3-month min. contract; upgrade path exists)**. Constraint: 7B quantized LLM + 2–4 GB swap. Domain: own (€0). STT: €0. Backups (Exoscale SOS): ~€0/month |
| Domain | **`brain.lukaskiefer.dev`** (registrar: **Porkbun** — includes free WHOIS privacy; spelling confirmed by user). Subdomain A-record → VPS IP; `DOMAIN` in `.env`; Caddy auto-HTTPS. `.dev` TLD is HSTS-preloaded (browsers require HTTPS) — aligns with the Caddy setup; port 80 stays open for Let's Encrypt validation. Stable across VPS rebuilds: only the DNS record changes, Shortcut/CLI configs keep working. Free fallback if ever needed: `https://<ip>.sslip.io` |

## 3. Architecture

```
iPhone              MacBook / PC                Browser (any device)
Shortcut:           Handy dictation:            Web UI / PWA:
text or Dictate     hold hotkey, speak,         capture, browse,
Text (on-device)    release → text pastes       search, categorize
       │            into active field                  │
       │            (web form / any app)               │
       └────── POST text only ──────────────────────────┘
                              │  HTTPS + token
                              ▼
              ┌───────────────────────────────────────┐
              │  VPS — netcup 8 GB (self-hosted)       │
              │  Axum backend (Rust)                           │
              │   ├── REST API: capture, list, search, │
              │   │   categorize (manual trigger)      │
              │   ├── Web UI (browse / search / inbox) │
              │   ├── SQLite (notes, categories)      │
              │   ├── Ollama: categorization LLM 7–14B │
              │   ├── embedding model (phase 2)        │
              │   └── scheduler: reminders → Web Push  │
              │  Caddy/HTTPS + auth + hourly age-backups │
              └───────────────────────────────────────┘
                              │
                 markdown export ──> laptops (offline copy)
```

Key properties:

- **Independent of all devices** — the VPS is always on; capture works from anywhere, even with every laptop off.
- **Audio never leaves the device** — STT runs locally (Handy on Mac, Dictate Text on iPhone); only text hits the VPS.
- **AI runs on your own hardware** — no per-call API costs, notes never processed by third parties.
- **Portability** — `brain export` dumps the database to Markdown files; git/offline copies possible on laptops.
- **No new STT software to build or integrate** — both devices already have working local dictation.

## 4. Components

### 4.1 VPS backend (Rust — Axum)

- `POST /notes` — capture (text; fields: content, source, optional categories). Auth: token header.
- `GET /notes`, `GET /notes/{id}` — list/view (inbox filter via `status`).
- `PATCH /notes/{id}` — edit a captured note (content, categories, status). Auth: token header.
- `DELETE /notes/{id}` — delete a note. Auth: token header.
- `GET /search?q=` — text search (SQLite FTS5 to start; embeddings later).
- `POST /categorize` — manual trigger: run the LLM over new inbox notes, return proposals.
- `POST /categorize/{id}/apply` — apply a (possibly edited) proposal: set categories, status → categorized.
- Web UI: **SolidJS SPA** (TypeScript, Vite) served as static files by Axum — inbox list, note view, search, capture form, **edit form + delete button for existing notes**, categorize button with propose-and-confirm dialog. Talks to the same-origin JSON API. Installable as PWA later (phase 2).
- `brain export` CLI — dump all notes to Markdown files with YAML frontmatter (portability / anti-lock-in).

### 4.2 Database (SQLite → Postgres if needed)

Tables (sketch):

- `notes(id, content, source, status, note_type, due, created_at, updated_at)` — `status`: inbox / categorized (space removed v0.6.0)
- `categories(id, name)`, `note_categories(note_id, category_id)` — multiple categories per note (v0.5.0)
- `links(...)` — DEFERRED (v0.5.0 decision): embedding-based related notes revisited in phase 2; not in schema

### 4.3 Capture clients (all send text only)

1. **iOS Shortcut** (primary mobile, **confirmed**): home-screen/lock-screen icon → text input *or* "Dictate Text" action → `POST /notes`. Validated by user testing. Optional upgrade path without rebuilding: Whisper Notes / WhisperKit app (100% on-device, Shortcuts support) routed through the same Shortcut.
2. **Mac — Handy** (already in daily use, **no new tool needed**): hold the Handy hotkey, speak, release → transcribed text pastes into the active field. Capture flows: (a) dictate directly into the web UI capture form in the browser → click save; (b) Handy copies to clipboard → optional tiny CLI `brain capture --clipboard` posts it. No STT integration work required.
3. **CLI** on any computer: `brain capture "text"` → `POST /notes`.
4. **Web form** in the VPS web UI — fallback for any browser (also the Mac voice target, see above).
5. **Space selection** — REMOVED (v0.6.0); captures no longer set a space.

### 4.4 AI on the VPS

- **Categorization**: Ollama serving a quantized **7B** model (candidates: Qwen 2.5 7B, Mistral 7B — Q4_K_M; benchmark on real notes during week 1; 8B/14B only after RAM upgrade, v0.4.2). Flow: load inbox note + existing categories (AI proposes from existing only, v0.5.0) → prompt for JSON proposal → show in UI → human confirms/edits → apply. No auto-filing in MVP.
- **Embeddings (phase 2)**: small embedding model (nomic-embed-text / bge-small) for related-note linking and semantic search — the foundation of the later RAG phase. Research showed linking needs no LLM at all.
- **No STT on the VPS** (decided): keeps RAM free for the LLM and audio off the server.

### 4.5 Reminders (capture + delivery implemented)

- **Reminders are first-class at capture time — independent of categorization.** `POST /notes` accepts `type: reminder` + `due` immediately; the reminder is stored right away and fires on time even if the note is never categorized.
- **Entry path 1 (primary, direct)**: Shortcut "Remind" mode (or CLI `brain capture --remind "<datetime>"`) → pick date/time in iOS → dictate/type the text → backend stores the reminder immediately. No AI involved, no waiting for any session.
- **Entry path 2 (AI-assisted suggestion, convenience only)**: a plain note containing a date ("meeting Friday 15:00") → during a categorization session the model *suggests* a due date → one tap converts it to a reminder. Never the only way to set a reminder.
- Reminder = note with `type: reminder` + `due` field + `status` (`pending` → `done`).
- **Delivery (implemented, in-app scheduler)**: the app's background scheduler scans active due reminders whose `push_notified_at` is NULL → sends an end-to-end-encrypted **Web Push** notification → marks the flag. Exactly-once firing; failures retry on the next round; due edits clear the flag and re-arm the reminder. Scanner interval: `DELIVERY_POLL_SECS` (default 30 s). (Originally specced as VPS cron; implemented in-app like the AI worker — no host cron needed.) **Web Push** (docs/webpush.md) is the sole delivery channel: VAPID keys auto-generated on first run, payloads encrypted per RFC 8291, subscriptions via Settings → Enable notifications; on iOS the Home Screen app is required and taps open the PWA standalone. On macOS, notification controls are disabled in browser tabs but remain available in the installed PWA; this UI gate does not remove existing browser subscriptions.
- **Ticking off from a notification**: the tap URL opens `https://brain.lukaskiefer.dev/overview/{id}` directly in the installed PWA (NOT `/notes/{id}` — that path collides with the token-protected API route `GET /notes/{id}`, so a fresh browser load would hit the API and 401 instead of serving the SPA) → **Done** button in the web UI → `POST /notes/{id}/done`. No notification-action token is required.
- `POST /notes/{id}/done` — sets `status` → `done`; cron skips done reminders.
- Known iOS caveat: Web Push requires a Home Screen install; Safari tabs cannot receive notifications (platform constraint, docs/webpush.md). For time-critical alerts see the phase-3 native app (APNs).

### 4.6 Working rhythm — daily filing (weekly review deferred)

- **Daily filing (categorization session)** — optional, ~5 min in the evening: run the manual categorize trigger on the day's inbox notes, confirm proposals. Keeps the inbox near zero. Purely about *where notes live*. This is the working rhythm for now.
- **Daily categorization nudge** (user request, v0.3.5; **implemented**): the in-app scheduler sends one nudge per day after `NUDGE_TIME` (default 20:00) in `NUDGE_TZ` (default Europe/Zurich, DST-aware) — only when the inbox is non-empty — containing the **live inbox count** ("3 notes waiting in your inbox") plus a tap-through deep link that opens the **inbox** in the app (`{APP_BASE_URL}/inbox`) — where the **Categorize** button sits. Once per local date (state in `app_kv`); delivered via Web Push. *Zero-build interim:* a recurring entry in Apple Reminders achieves the same nudge without any backend.
- **Weekly review — DEFERRED by user (v0.3.4), parked for later.** Concept kept for reference: a ~20–30 min weekly maintenance habit (empty inbox, tick off/reschedule reminders, scan projects, capture loose ends, pick weekly focus), later supported by a Review screen + recurring reminder. Not in scope until the user revisits it.

**Reminders never wait for any session** — they are set at capture time (section 4.5).

### 4.7 To-do lists (confirmed v0.3.8)

- A to-do list is a note whose content uses markdown checkboxes (`- [ ] task`, `- [x] done`).
- **Week 1 (slice 3)**: the SolidJS UI renders these as **interactive checkboxes** — toggling one PATCHes the note content. No separate table needed.
- **Phase 2**: structured `type: todo` notes; individual items can carry `due` dates → become reminders via the direct capture path (4.5); AI categorization files todo notes like any other note.
- Quick capture: Shortcut "Todo" mode, or dictate "todo: buy oat milk, call Sarah" → note with checkbox lines.

### 4.8 Auth & data protection (v0.3.8)

- **AuthN**: single-user bearer token (no user accounts). "Login" in the web UI = enter the token once → stored in localStorage → sent as `Authorization: Bearer <token>` on every API request; Axum middleware rejects missing/invalid tokens (401). The same token lives in the iOS Shortcut and CLI configs. Rotation procedure: rebuild runbook (section 10). Passkey login via **Pocket ID** (pocket-id.org — self-hosted passkey-only OIDC provider) as a replacement for the localStorage token: parked as phase-2 item (section 6 item 9, v0.8.0).
- **In transit**: HTTPS everywhere via Caddy (Let's Encrypt); the `.dev` TLD enforces HTTPS in browsers.
- **At rest (honest)**: the SQLite file on the VPS is plaintext, permissions 600, owned by the non-root app user. Server-side encryption at rest has limited value — the app must decrypt at runtime, so the key lives on the same server; anyone with root (including a full compromise) can read the data. What actually protects the data: section 10 hardening (small attack surface, auto-patching, monitoring) + section 9 offsite immutable backups.
- **Offsite backups**: age-encrypted (**public-key** — private key offline) before leaving the VPS, stored on Exoscale SOS with 7-day rotation (v0.4.1).
- **Client-side E2E encryption** (notes encrypted in the SolidJS frontend, key never leaves the device) is a phase-3 option — but it conflicts with server-side AI (categorization, search, RAG need plaintext on the server). Decision deferred; default is server-side plaintext + strong access control.

## 5. MVP scope — week 1

**In:**
- netcup VPS Lite 2 (8 GB) provisioned and hardened **via Ansible playbook** (section 10), Docker, Caddy with HTTPS, token auth, automatic security updates, 2–4 GB swap
- Rust (Axum) backend + SQLite schema + capture API
- iOS Shortcut: text capture + Dictate Text voice capture
- Mac capture via Handy → web form (no new STT integration; optional clipboard CLI)
- SolidJS web UI (SPA): list / view / search / capture / inbox / **edit + delete notes**
- To-do lists: markdown checkboxes rendered as interactive checkboxes in the web UI (4.7)
- Categorization: manual command, small model via Ollama, propose-and-confirm flow
- `brain export` markdown dump (on-demand portability) + **hourly age-encrypted full backups to Exoscale SOS, 7-day rotation** + restore drills (see section 9)
- CI pipeline (GitHub Actions): lint + unit tests + end-to-end tests on every push (see section 9)

**Out (later phases):** embeddings linking, semantic search/RAG, native iOS voice app, auto-categorization, fine-tuning.

## 6. Later phases (parking lot)

**Phase 2 — prioritized by user (v0.3.2):**

1. **Date extraction** (moved to phase 2 by user, v0.4.0) — during categorization the model extracts dates/times from notes → suggests a `due` date → one-tap convert to reminder (entry path 2 in 4.5).
2. **Share-sheet capture** — iOS share sheet → Shortcut → `POST /notes` (source: `share-sheet`); stores URL and/or selected text. Nearly free given the existing Shortcut.
3. **Ask your brain (RAG chat) — flagship** — embeddings (nomic-embed-text) + vector store (sqlite-vec) + Ollama LLM; `POST /ask` retrieves top-k chunks → answer with note citations; chat UI in the web app.
4. **Related-notes sidebar** — `GET /notes/{id}/related` (embeddings, top-k cosine similarity) shown while viewing a note; results persisted in the `links` table. (DEFERRED v0.5.0)
5. **Email-to-inbox** — dedicated email account **polled via IMAP by VPS cron** (no inbound mail ports on the VPS — security); new mail → inbox note (source: `email`).
6. **OCR capture** — **on-device first** (iOS/macOS Live Text → text → existing capture flows, consistent with the on-device media philosophy); optional VPS-side tesseract endpoint later (uploads images — off by default).
7. **AI text cleanup/reformatting during categorization** (user interest, v0.4.1) — the categorization prompt also returns a cleaned-up version of the note text (dictation fixes, punctuation, structure); the confirm dialog shows a before/after diff; small models can over-edit, so the human confirms. Rides on the same model call.
8. **Handy direct-to-app capture on Mac** (user idea, researched v0.4.3) — Handy's **webhook paste target** (Settings → Advanced → Paste Method → Webhook) POSTs each transcription straight to `POST /notes` — dictate → inbox without opening the app. Auth headers (Authorization) are supported per PR #2066 — verify in your Handy version (feature is recent; update if missing). Remaining open check: second hotkey binding (fallbacks: Handy CLI + Raycast/Hammerspoon hotkey, or webhook as default paste method). Bonus: Handy post-processing hooks / custom LLM prompts could point at the VPS Ollama for local cleanup before sending.
9. **Passkey login via Pocket ID instead of the localStorage bearer token** (user request, v0.8.0; tool clarified by user: **Pocket ID**, https://pocket-id.org) — replace the web-UI login flow (section 4.8: token entry → localStorage `brain-token` in `web/src/api.ts` → `Authorization: Bearer` validated by the middleware in `src/auth.rs`) with passkey authentication via **Pocket ID**: a self-hosted, **passkey-only OIDC/OAuth 2.0 provider** (OpenID Certified; Go, single Docker container, embedded SQLite, default port 1411, HTTPS required — github.com/pocket-id/pocket-id). Deploy it next to the app on the VPS; the user enrolls a passkey once (Touch ID / Face ID / Windows Hello / YubiKey / iCloud Keychain) and logs in via the browser's biometric/PIN prompt — no reusable secret in localStorage, phishing-resistant (origin-bound credentials). **Integration options to evaluate**: (a) **OIDC authorization-code flow (+PKCE) in the Axum backend** → httpOnly session cookie (4.8 already floats "httpOnly cookie optional later"); (b) **Caddy `forward_auth`** in front of the app (Pocket ID explicitly supports forward-auth reverse proxies; Caddy already terminates HTTPS). **Open design points**: non-browser clients (iOS Shortcut, CLI, Handy webhook) still need the bearer token → keep token auth as a fallback alongside Pocket ID; **Pocket ID's own SQLite** (users, passkey registrations, OIDC client secrets) must join the section 9 backup rotation, and its container joins the item 11 patch cadence; single-user enrollment + recovery flow (what if the passkey is lost). Fallback if Pocket ID doesn't fit: in-house WebAuthn via **`webauthn-rs`** (Rust backend) + **`@simplewebauthn/browser`** (frontend).
10. **Dependency-update workflow & Dependabot alerts** (user request, v0.8.0) — research how to keep project dependencies current and set up automated update alerts/PRs. Repo is GitHub-hosted, so **Dependabot** fits: a `.github/dependabot.yml` (`version: 2`) enables scheduled version-update PRs per ecosystem present — **cargo** (Rust backend, `Cargo.toml`/`Cargo.lock` at root), **npm** (SolidJS frontend, directory `/web`), **github-actions** (CI workflows, `.github/workflows/`), **docker** (base images, `Dockerfile`/`docker-compose.yml`); **Dependabot alerts** (vulnerable-dependency notifications via the dependency graph — free on all plans, including private repos) are enabled separately in repo **Settings → Advanced Security → Dependabot alerts**, with optional automatic security-update PRs. Alternatives/complements to evaluate: **Renovate** (more granular config), manual `cargo outdated` / `npm outdated`, and `cargo audit` / `npm audit` as an extra CI step (section 9.3). Open points: update cadence (weekly?); review vs auto-merge policy for update PRs (deploy is already gated on green CI, section 9.3); grouping unrelated bumps into one PR; whether VPS/Ansible-level updates stay manual (section 10 already covers unattended security upgrades).
11. **VPS patch & vulnerability management** (user request, v0.8.0) — research how to keep the VPS updated so newly disclosed vulnerabilities don't get in. **Already in place (section 10 P0)**: unattended-upgrades (OS security patches auto-apply), UFW default-deny, fail2ban, key-only SSH, non-root containers, Ollama localhost-only. **Gaps to investigate**: (a) **container/base-image patching** — the app image only rebuilds on deploy; base images (`Dockerfile`) and compose images (Caddy, Ollama) need a rebuild/pull cadence — options: scheduled CI rebuilds, Watchtower-style auto-pull (weigh the risk), or a manual monthly routine; (b) **CVE monitoring for the non-OS stack** — Ollama, Caddy, Docker Engine (app dependencies are covered by Dependabot alerts, item 10) — advisory subscriptions or a scanner; (c) **vulnerability scanning** — Trivy/Grype on images in CI (section 9.3) + periodic host audit (Lynis already optional in P1); (d) **reboot handling** — kernel patches via unattended-upgrades can require a reboot; pick a reboot window and rely on `/health` alerting (P1) to notice if the app doesn't come back; (e) **failure recovery** — a bad patch is recovered via section 9 backups + the rebuild runbook (section 10). Open points: cadence (weekly vs monthly), auto vs manual approval for image updates, alerting channel for patch failures.

**Phase 2 (also parked):** semantic search. **Done since:** reminder capture + Web Push delivery with deep links (4.5) · PWA install · **daily categorization nudge** (4.6: in-app scheduler, live inbox count + tap-through to inbox, configurable evening time).

**Phase 3:** fine-tune a small model on the categorized corpus · auto-categorization above a confidence threshold · native iOS voice app (WhisperKit) · APNs for time-critical alerts · **weekly review workflow** (Review screen + recurring reminder — deferred by user in v0.3.4, revisit later).

## 7. Open questions (resolve during implementation)

1. Work-laptop policy: confirm employer allows reaching the VPS via plain HTTPS (likely fine — no VPN or special software needed).
2. SQLite vs Postgres — start SQLite, migrate only if needed.
3. Categorization model choice — **constrained to 7B quantized on the 8 GB VPS (v0.4.2)**: benchmark Qwen 2.5 7B vs Mistral 7B (Q4_K_M) on real notes; 8B/14B only after RAM upgrade.
4. ~~Backup strategy~~ — **resolved in section 9** (Litestream + daily export-to-git + restore drills).
5. ~~Backup targets~~ — **resolved (v0.4.1): Exoscale SOS**, hourly age-encrypted full backups, 7-day rotation; git-export automation dropped.
6. ~~Private/work separation~~ — **removed entirely (v0.6.0)**: no space field, one global collection
7. **Categorization timing** (raised by user, v0.4.1 — discuss with colleague): manual batch trigger (current spec) vs **background auto-propose on every new note** with later human confirmation (hybrid: capture stays instant, proposals waiting in inbox). Decide before slice 5.

## 8. Risks

- **Database lock-in** (accepted decision) → mitigated by `brain export` from day one + regular offsite backups.
- **VPS ops burden** (updates, security, monitoring) → Docker, unattended security updates, keep the attack surface minimal (token auth, HTTPS only).
- **Single point of failure** → hourly age-encrypted offsite backups to Exoscale SOS with 7-day rotation + on-demand Markdown exports + tested restore drills (section 9). Accepted trade-off: up to 1 h of data loss on total VPS loss.
- **Bad deploy breaks the app** → CI gate (only green commits deployed) + previous docker image kept tagged for instant rollback.
- **Small-model categorization quality** → propose-and-confirm flow, prompt iteration, constrained label set; cloud API fallback remains possible later.
- **VPS compromise / break-in** → hardening checklist (section 10) + immutable offsite backups + rebuild-from-scratch runbook; data survives via section 9 layers.
- **Scope creep** — section 6 is explicitly out of week 1.

## 9. Reliability — backups, restore drills, tests & CI

Principle: nothing can be guaranteed unbreakable; the goal is that regressions are caught **before** deploy, bad deploys are **instantly reversible**, and data survives **even total VPS loss**.

### 9.1 Backup strategy (user design, v0.4.1)

1. **Hourly full backup via cron** — every hour: take a consistent SQLite snapshot (`VACUUM INTO` / backup API — never copy a live DB file) → **age-encrypt to a public key** (the VPS holds only the *public* key; the private key stays offline in your password manager, so even a root compromise cannot decrypt backups) → upload to **Exoscale SOS** (S3-compatible) via rclone/aws CLI with an SOS-scoped IAM API key.
2. **Rotation**: the backup script deletes backups older than **7 days** after each upload (`rclone delete --min-age 7d`) — no bucket lifecycle rule needed. Accepted trade-off vs Litestream: RPO up to 1 hour instead of seconds; a full backup each hour is trivial at personal DB sizes.
3. **Markdown export** (`brain export`) remains as an **on-demand portability feature** (anti-lock-in); the automated daily git-repo push is dropped (user decision v0.4.1).
4. **Restore drills** — after setup and quarterly: download from SOS, decrypt with the offline private key, restore to a fresh environment, verify notes are intact. *A backup that has never been restored is a hypothesis, not a backup.*

### 9.2 Tests

- **Unit tests (cargo test, temporary SQLite DB)** — run in CI on every push:
  - capture → list → view → edit (`PATCH`) → delete roundtrip
  - auth: 401 without/with wrong token
  - export → reimport roundtrip produces identical notes
  - categorization proposal parsing with a **mocked** Ollama response (no real LLM in CI)
- **End-to-end test (`scripts/e2e.sh`)** — runs in CI against an **ephemeral docker-compose stack** (never touches production): `compose up` → wait for `/health` → capture a note via HTTP → verify it lists → edit it → export → verify Markdown contains it → tear down.

### 9.3 CI pipeline (GitHub Actions, on every push)

`cargo fmt` + `clippy` → `cargo test` (unit) → `docker build` → ephemeral stack + `e2e.sh` → green = safe to deploy.

**Deploy rule:** only commits with green CI are deployed to the VPS; the previous image stays tagged so rollback is one `docker compose` command.

Dependency-update automation (Dependabot alerts + version-update PRs): parked as phase-2 item (section 6 item 10, v0.8.0).

## 10. VPS hardening & security

Threat model: someone breaks into the VPS to **read or delete notes**, or **abuses the server** (mining, spam, botnet). Perfect security is impossible; the goals are (a) a tiny, patched attack surface that is hard to break into, and (b) that even a successful break-in **cannot destroy your data** (offsite, immutable backups — section 9) and recovery is a routine rebuild. Ongoing patch & vulnerability management beyond unattended-upgrades (container images, CVE monitoring, scanning, reboots): parked as phase-2 item (section 6 item 11, v0.8.0).

### P0 — done on setup day (via **Ansible playbook**, v0.4.1 — idempotent, version-controlled; control node = your Mac over key-only SSH; also used for app updates and the rebuild runbook)

- **Provisioning via Ansible** (`ansible/provision.yml`): base hardening, Docker, Caddy, app deploy, backup cron, fail2ban, UFW, unattended-upgrades — replaces the shell setup script
- **Swap 2–4 GB** (OOM safety for Ollama on 8 GB, v0.4.2) + modest Ollama context length (2048–4096 tokens — KV cache is a big RAM consumer)

- **SSH**: non-root sudo user; key-only auth (`PasswordAuthentication no`, `PermitRootLogin no`) + NOPASSWD sudo drop-in for brain (`/etc/sudoers.d/brain` — the SSH key is the auth factor)
- **Firewall, default-deny inbound** — Hetzner Cloud Firewall *and* UFW: only port 22 (SSH) and 80/443 (Caddy) open. Everything else closed.
- **Ollama bound to localhost only** (`127.0.0.1:11434`) — **critical**: the Ollama API has no built-in authentication; an exposed port 11434 is a known real-world attack target. The backend reaches it locally; the internet never does.
- **App token auth** on all endpoints (already in design) + rate limiting on failed auth attempts
- **Unattended security upgrades** enabled (OS patches apply automatically)
- **Containers run as non-root**; `.env` permissions 600, never committed to git; token rotatable
- **HTTPS via Caddy** (automatic Let's Encrypt) + security headers (HSTS, X-Content-Type-Options, frame-ancestors)

### P1 — shortly after setup

- **fail2ban** for SSH and app auth failures (auto-ban brute-force sources)
- **SSH allowlist**: restrict port 22 to your home/work IPs, or move SSH behind Tailscale (strongest option; app stays public on 443)
- **Monitoring**: `/health` uptime check with alerting; **Hetzner billing/budget alerts** (detects resource-abuse compromise)
- **Immutable backups**: S3 Object Lock / versioning on the Litestream target so even a fully compromised VPS cannot delete the offsite copies
- Optional: Lynis security audit; log review habit

### If compromised anyway — rebuild runbook (`docs/rebuild.md`)

1. Destroy the VPS, provision a fresh one (immutable infrastructure mindset — never "clean up" a compromised host)
2. Update the A record for `brain.lukaskiefer.dev` at Porkbun to the new IP (Shortcut/CLI configs keep working unchanged)
3. Run the Ansible playbook (P0 hardening included)
4. Restore data from section 9 backups (download from SOS, decrypt with the offline age private key)
5. Rotate the app token everywhere (Shortcut, CLI configs)
