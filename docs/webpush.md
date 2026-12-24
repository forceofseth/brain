
Brain delivers reminders and the daily inbox nudge through **Web Push**. The
browser subscribes directly to Brain's server, payloads are end-to-end
encrypted (RFC 8291), and VAPID keys are auto-generated on first run. Web Push
is the sole delivery channel; no third-party notification account or topic is
required.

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
- **Delivery**: the scheduler scans due reminders whose `push_notified_at`
  flag is NULL, sends the encrypted payload, then marks the flag. Failures
  stay unmarked and retry on the next round; editing a reminder's due date
  clears the flag and re-arms it. The scanner interval is
  `DELIVERY_POLL_SECS` (default 30 seconds).
- **Deep links**: reminder notifications carry `{APP_BASE_URL}/overview/{id}`;
  the daily nudge carries `{APP_BASE_URL}/inbox`. The service worker opens
  these on tap — inside the PWA scope, so installed PWAs open the app.

## Setup on the phone

1. Deploy the app.
2. **iPhone**: add Brain to the Home Screen first (Safari → Share → Add to
   Home Screen) — iOS only exposes Web Push to Home Screen web apps, not
   Safari tabs. Open Brain from the Home Screen.
   **Android/desktop**: open the PWA (installed or browser tab; on macOS, use
   the installed PWA — see below).
3. Settings → **Enable notifications** → allow the system permission prompt.
   The subscription registers with the server automatically.
4. Test: create a reminder due in ~1 minute → the notification arrives within
   one scanner interval → tap opens the reminder directly in the app.

## macOS browser tabs

Settings disables notification controls in macOS browser tabs. Installed macOS
PWAs and mobile PWAs are unchanged. This is only a Settings UI gate: it does
not remove or modify an existing browser push subscription.

## Daily nudge (spec 4.6)

Every day after `NUDGE_TIME` (default `20:00`) in `NUDGE_TZ` (default
`Europe/Zurich`, DST-aware), Brain sends one nudge per day — but only when
the inbox is non-empty — with the live count ("3 notes waiting in your
inbox") and a tap link to the inbox. Configurable via vault vars
`nudge_time` / `nudge_tz`; the sent-date is stored in the `app_kv` table.

## Production verification (2026-12-24)

Web Push is the only active delivery path. An iPhone Home Screen PWA
subscription received a live test reminder, and tapping it opened that
reminder directly in the standalone app. After the channel cleanup, the
production scheduler started with `webpush=true, nudge=true` and zero
warnings; authenticated database access succeeded with the existing schema,
and a fresh test set `push_notified_at` while the old marker stayed NULL.
Post-cleanup phone receipt, tap behavior, and secret cleanup are confirmed.

## iOS limitations (researched 2026-12)

- Home Screen install required; Safari tabs get no web push (also true on
  iOS 26).
- No action buttons in notifications on iOS (Android Chrome supports them).
- Declarative Web Push (Safari 18.4+) lets the browser render notifications
  without service-worker JS — more reliable; classic SW push still works.
- Reports of silently invalidated push tokens exist. If notifications stop,
  re-subscribe in Settings; native APNs remains the phase-3 option for
  time-critical alerts.
