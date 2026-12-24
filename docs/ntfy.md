# ntfy reminder delivery — setup (hosted ntfy.sh)

> **Status (2026-12-24): optional channel, currently disabled in production.**
> Production uses `DELIVERY_CHANNEL=webpush` after iPhone PWA verification.
> This setup applies only if ntfy is re-enabled with `ntfy` or `both`; the
> implementation and configuration remain intact pending a removal decision.

How it works (spec 4.5): brain's in-app scheduler publishes each due reminder
exactly once to a ntfy topic; the ntfy iOS/Android app shows a notification;
tapping it opens the note in the web UI, where the Done button lives. Editing
a reminder's due date re-arms it. Delivery is disabled while `NTFY_TOPIC` is
empty — nothing is published until you complete this setup.

## 1. Create the topic (2 minutes)

```bash
openssl rand -hex 16    # → 32 hex chars ≈ 128 bits, unguessable
```

**Free ntfy.sh tier: there are no reserved topics — the topic name IS the
only secret.** Anyone who learns the name can read and publish to it. Treat
it like a password: don't reuse it, don't put it in screenshots or commit it.
(Paid plans — Supporter ~$5/mo — add reserved topics + access tokens; see
step 2. Self-hosting later gives full access control for free — see below.)

## 2. Configure the app

Add to `ansible/secrets.yml` (ansible-vault encrypted):

```yaml
ntfy_topic: "<the random topic name from step 1>"
# ntfy_token: "tk_..."    # only with a paid ntfy.sh plan (access token)
```

Re-run the playbook — it writes `/opt/brain/.env` and restarts the stack.
(Or manual deploy per the README.) `NTFY_URL` defaults to `https://ntfy.sh`;
override via `ntfy_url` only to point at a different server.

## 3. Subscribe on the phone

Install the ntfy app (iOS App Store / Android Play), keep the default server
`https://ntfy.sh`, and subscribe to the topic name from step 1. On iOS,
hosted ntfy.sh delivers instantly via APNs.

## 4. Test

Web UI → create a reminder due in ~1 minute → the notification arrives within
one scanner interval (`NTFY_POLL_SECS`, default 30 s) → tapping it opens the
note in the web UI.

## Privacy notes (hosted ntfy.sh)

- Reminder title + content, the tap-through URL (your brain domain + note id)
  and timestamps transit ntfy.sh's servers and are cached there (~12 h); the
  push payload also transits Google FCM / Apple APNs.
- The topic name itself is visible to ntfy.sh (it is part of the request URL).
- With a paid plan, the access token is additionally stored on ntfy.sh.

## Later option: self-hosted ntfy on the VPS

When you want reminder content to stay on your own server: ntfy runs as one
more compose service behind Caddy on a subdomain, with full access control
(users, tokens, per-topic grants) — and optionally a wake-up relay via
ntfy.sh (`upstream-base-url`) for instant iOS delivery, where only a message
ID + topic hash transit ntfy.sh and the content is fetched from your server.
This is a deployment change only (`NTFY_URL` + compose/Caddy config) — **no
brain code changes needed**. Ask for it when you want it.

## Ops

- Hosted = no new VPS services, nothing extra to back up.
- Disable anytime: use `DELIVERY_CHANNEL=webpush` (the current production
  setting), or empty `ntfy_topic` in the vault, then redeploy.
