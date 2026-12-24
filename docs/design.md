# Slice 1 design

Part of the [full specification](second-brain-spec.md). This document describes
what slice 1 implements.

## API

All `/notes` routes require `Authorization: Bearer <BRAIN_TOKEN>`.
`/health` is public.

| Method | Path | Purpose |
|---|---|---|
| GET | `/health` | Liveness probe, returns `ok` |
| POST | `/notes` | Capture a note/reminder/todo into the inbox |
| GET | `/notes?status=&space=` | List notes, newest first, optional filters |
| GET | `/notes/{id}` | Single note including tags |
| PATCH | `/notes/{id}` | Edit note (absent fields keep their values) |
| DELETE | `/notes/{id}` | Delete note and its tag links |

### Capture payload (POST /notes)

```json
{
  "content": "Ask Sarah about API rate limits",
  "source": "shortcut",
  "space": "personal",
  "type": "note",
  "due": null,
  "tags": ["apollo"]
}
```

- `space`: `personal` | `work` (default `personal`) — private/work separation (spec v0.3.9)
- `type`: `note` | `reminder` | `todo` (default `note`); reminders **require** `due`
- `due`: ISO-8601 datetime, stored immediately — reminders never wait for categorization
- `status` starts as `inbox`; categorization (slice 5) moves it to `categorized`

### Errors

- `401` missing/invalid token (constant-time comparison)
- `400` validation failures (empty content, invalid space/status/type, reminder without due)
- `404` unknown note id

## Database (SQLite, WAL mode)

```sql
notes(id TEXT PK, content, source, space, status, note_type, due, category, created_at, updated_at)
tags(id INTEGER PK, name UNIQUE)
note_tags(note_id, tag_id, PRIMARY KEY(note_id, tag_id))
```

Timestamps are RFC-3339 strings (UTC). IDs are UUIDv4.

## Auth

Single-user bearer token (no accounts). The token lives in `.env` on the server
and in the iOS Shortcut / CLI configs / browser localStorage. Rotation procedure:
see the rebuild runbook in the spec (section 10).

## Out of slice 1 (later slices)

- SolidJS frontend (slice 3) — the API is fully usable via curl/Shortcut already
- AI categorization via Ollama (slice 5)
- Reminder delivery via Web Push (implemented)
- Search/FTS5 (slice 3)
