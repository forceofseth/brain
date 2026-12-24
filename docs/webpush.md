# Web push delivery + daily nudge (spec 4.5/4.6)

Brain delivers reminders and the daily inbox nudge through configurable
channels (`DELIVERY_CHANNEL`): `ntfy` (see [ntfy.md](ntfy.md)), `webpush`
(deployment default and current production setting), or `both`. Web push
needs no third party: the browser subscribes
directly to Brain's server, payloads are end-to-end encrypted (RFC 8291),
and VAPID keys are auto-generated on first run.

## How it works

- **VAPID keys**: generated on first app start and persisted at
  `VAPID_KEYS_FILE` (`/data/vapid.json` in prod — on the data volume, so it
  survives container recreation; gitignored locally). The private key never
  leaves the server; the public key is served at `GET /push/vapid-public-key`.
  Losing the file invalidates existing subscriptions — users re-subscribe
  in Settings (one tap).
- **Subscriptions**: the PWA subscribes via the Push API and registers the
  subscription at `POST /push/subscriptions` (table `push_subscriptions`).
  Dead subscriptions (push service 404/410) are removed automatically.
- **Delivery**: the scheduler sends each due reminder to every enabled
  channel, tracking per-channel fired flags (`notified_at` / 
  `push_notified_at`) so a failure on one channel retries only that channel.
  Payloads are encrypted to each subscription; push services relay
  ciphertext they cannot read.
- **Deep links**: reminder notifications carry `{APP_BASE_URL}/overview/{id}`;
  the daily nudge carries `{APP_BASE_URL}/inbox`. The service worker opens
  these on tap — inside the PWA scope, so installed PWAs open the app.

## Setup on the phone

1. Deploy (web push is active by default; with no subscriptions it sends
   nothing, so deploying changes nothing by itself).
2. **iPhone**: add Brain to the Home Screen first (Safari → Share → Add to
   Home Screen) — iOS only exposes Web Push to Home Screen web apps, not
   Safari tabs. Open Brain from the Home Screen.
   **Android/desktop**: open the PWA (installed or browser tab).
3. Settings → **Enable notifications** → allow the system permission prompt.
   The subscription registers with the server automatically.
4. Test: create a reminder due in ~1 minute → the notification arrives
   (web push is usually faster than ntfy's 30 s poll) → tap opens the
   reminder in the app.

## Daily nudge (spec 4.6)

Every day after `NUDGE_TIME` (default `20:00`) in `NUDGE_TZ` (default
`Europe/Zurich`, DST-aware), Brain sends one nudge per day — but only when
the inbox is non-empty — with the live count ("3 notes waiting in your
inbox") and a tap link to the inbox. Configurable via vault vars
`nudge_time` / `nudge_tz`; the sent-date is stored in the `app_kv` table.

## Switching channels

`DELIVERY_CHANNEL` (vault var `delivery_channel`): `ntfy`, `webpush`,
`both`; the deployment template defaults to `webpush`.

**Production rollout completed 2026-12-24:** the side-by-side (`both`) phase
was verified on an iPhone Home Screen PWA, including a notification tap that
opened the reminder directly in the app. Production was then switched to
`webpush`; the scheduler logged `ntfy=false, webpush=true`, and the final
test set `push_notified_at` while leaving the ntfy flag unset. ntfy remains
implemented but disabled and can be re-enabled with `delivery_channel:
"ntfy"` or `"both"` in `ansible/secrets.yml` followed by a playbook run.
Removing it is a separate, explicit decision.

Note Safari and the standalone PWA have separate logins — subscribe in the
context you actually use.

## iOS limitations (researched 2026-12)

- Home Screen install required; Safari tabs get no web push (also true on
  iOS 26).
- No action buttons in notifications on iOS (Android Chrome supports them).
- Declarative Web Push (Safari 18.4+) lets the browser render notifications
  without service-worker JS — more reliable; classic SW push still works.
- Reports of silently invalidated push tokens exist; for time-critical
  alerts, keep a second channel (`both`) until trust is established.
