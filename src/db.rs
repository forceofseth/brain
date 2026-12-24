use sqlx::sqlite::SqliteConnectOptions;
use sqlx::SqlitePool;

use crate::models::{AiJob, Note, Proposal, PushSubscription};

/// Open (creating if needed) the SQLite database and initialize the schema.
pub async fn connect_and_init(path: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(options).await?;
    init(&pool).await?;
    Ok(pool)
}

/// Initialize the schema: enable WAL mode and create tables if needed.
/// Pre-live the DB is disposable; schema changes get explicit migrations
/// when going live.
pub async fn init(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("PRAGMA journal_mode = WAL;")
        .execute(pool)
        .await?;

    // --- Schema ----------------------------------------------------------------
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL DEFAULT '',
            content TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'web',
            status TEXT NOT NULL DEFAULT 'inbox',
            note_type TEXT NOT NULL DEFAULT 'note',
            due TEXT,
            archived_at TEXT,
            ai_rewritten_content TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
    // CREATE TABLE IF NOT EXISTS does not alter existing tables — add new
    // columns in place for databases created by older versions.
    add_column_if_missing(pool, "notes", "ai_rewritten_content", "TEXT").await?;
    add_column_if_missing(pool, "notes", "notified_at", "TEXT").await?;
    add_column_if_missing(pool, "notes", "push_notified_at", "TEXT").await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS categories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS note_categories (
            note_id TEXT NOT NULL,
            category_id INTEGER NOT NULL,
            PRIMARY KEY (note_id, category_id)
        )"#,
    )
    .execute(pool)
    .await?;

    // --- Full-text search (FTS5, external content) ------------------------------
    sqlx::query(
        r#"CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts
           USING fts5(title, content, content='notes', content_rowid='rowid')"#,
    )
    .execute(pool)
    .await?;
    // Keep the FTS index in sync via triggers (no migration framework pre-live).
    for trigger in [
        r#"CREATE TRIGGER IF NOT EXISTS notes_fts_ai AFTER INSERT ON notes BEGIN
             INSERT INTO notes_fts(rowid, title, content)
             VALUES (new.rowid, new.title, new.content);
           END"#,
        r#"CREATE TRIGGER IF NOT EXISTS notes_fts_ad AFTER DELETE ON notes BEGIN
             INSERT INTO notes_fts(notes_fts, rowid, title, content)
             VALUES ('delete', old.rowid, old.title, old.content);
           END"#,
        r#"CREATE TRIGGER IF NOT EXISTS notes_fts_au AFTER UPDATE ON notes BEGIN
             INSERT INTO notes_fts(notes_fts, rowid, title, content)
             VALUES ('delete', old.rowid, old.title, old.content);
             INSERT INTO notes_fts(rowid, title, content)
             VALUES (new.rowid, new.title, new.content);
           END"#,
    ] {
        sqlx::query(trigger).execute(pool).await?;
    }

    // --- AI: job queue + category proposals (slice 5) --------------------------
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS ai_jobs (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            note_id TEXT NOT NULL,
            type TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            attempts INTEGER NOT NULL DEFAULT 0,
            error TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query("CREATE INDEX IF NOT EXISTS ai_jobs_status ON ai_jobs (status, id)")
        .execute(pool)
        .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS category_proposals (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            note_id TEXT NOT NULL,
            category_name TEXT NOT NULL,
            status TEXT NOT NULL DEFAULT 'pending',
            created_at TEXT NOT NULL,
            resolved_at TEXT
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS category_proposals_note ON category_proposals (note_id, status)",
    )
    .execute(pool)
    .await?;

    // --- Delivery: web push subscriptions + scheduler state -------------------
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS push_subscriptions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            endpoint TEXT NOT NULL UNIQUE,
            p256dh TEXT NOT NULL,
            auth TEXT NOT NULL,
            created_at TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS app_kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Add a column to an existing table unless it is already there (in-place
/// migration for databases created by older schema versions).
async fn add_column_if_missing(
    pool: &SqlitePool,
    table: &str,
    column: &str,
    decl: &str,
) -> Result<(), sqlx::Error> {
    let exists: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info(?) WHERE name = ?")
            .bind(table)
            .bind(column)
            .fetch_one(pool)
            .await?;
    if exists == 0 {
        sqlx::query(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Replace a note's categories with the given list (creates missing categories).
pub async fn set_categories(
    pool: &SqlitePool,
    note_id: &str,
    categories: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM note_categories WHERE note_id = ?")
        .bind(note_id)
        .execute(pool)
        .await?;
    for category in categories {
        let name = category.trim();
        if name.is_empty() {
            continue;
        }
        sqlx::query("INSERT INTO categories (name) VALUES (?) ON CONFLICT(name) DO NOTHING")
            .bind(name)
            .execute(pool)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO note_categories (note_id, category_id)
             SELECT ?, id FROM categories WHERE name = ?",
        )
        .bind(note_id)
        .bind(name)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// All category names of a note, sorted alphabetically.
pub async fn categories_for(pool: &SqlitePool, note_id: &str) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT c.name FROM categories c
         JOIN note_categories nc ON nc.category_id = c.id
         WHERE nc.note_id = ?
         ORDER BY c.name",
    )
    .bind(note_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// All categories with note counts (active notes only — archived excluded).
pub async fn list_categories(pool: &SqlitePool) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT c.name, COUNT(n.id) FROM categories c
         LEFT JOIN note_categories nc ON nc.category_id = c.id
         LEFT JOIN notes n ON n.id = nc.note_id AND n.archived_at IS NULL
         GROUP BY c.id
         ORDER BY c.name",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// Fetch a single note by id.
pub async fn find_note(pool: &SqlitePool, id: &str) -> Result<Option<Note>, sqlx::Error> {
    sqlx::query_as::<_, Note>("SELECT * FROM notes WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Full-text search over title + content (FTS5, prefix matching, any term).
/// Returns notes ordered by relevance (bm25), best first.
/// `archived` selects the archive (true) or active notes (false/default).
pub async fn search_notes(
    pool: &SqlitePool,
    q: &str,
    archived: bool,
) -> Result<Vec<Note>, sqlx::Error> {
    // Build a safe FTS5 query: each whitespace-separated term becomes a
    // quoted prefix term ("term"*), combined with OR. Quotes are escaped.
    let terms: Vec<String> = q
        .split_whitespace()
        .map(|t| format!("\"{}\"*", t.replace('"', "\"\"")))
        .collect();
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let match_query = terms.join(" OR ");
    let archive_filter = if archived {
        "n.archived_at IS NOT NULL"
    } else {
        "n.archived_at IS NULL"
    };
    sqlx::query_as::<_, Note>(&format!(
        "SELECT n.* FROM notes n
             JOIN notes_fts ON notes_fts.rowid = n.rowid
             WHERE notes_fts MATCH ? AND {archive_filter}
             ORDER BY bm25(notes_fts)
             LIMIT 50"
    ))
    .bind(match_query)
    .fetch_all(pool)
    .await
}

// --- AI job queue + proposals (slice 5) ---------------------------------------

/// Enqueue a categorize job for a note, unless one is already pending/running.
pub async fn enqueue_categorize(
    pool: &SqlitePool,
    note_id: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ai_jobs (note_id, type, status, created_at, updated_at)
         SELECT ?, 'categorize', 'pending', ?, ?
         WHERE NOT EXISTS (
             SELECT 1 FROM ai_jobs
             WHERE note_id = ? AND type = 'categorize' AND status IN ('pending', 'running')
         )",
    )
    .bind(note_id)
    .bind(now)
    .bind(now)
    .bind(note_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Claim the oldest pending job: mark it running and return it.
/// Single worker by design, so SELECT-then-UPDATE is race-free.
pub async fn claim_next_job(pool: &SqlitePool, now: &str) -> Result<Option<AiJob>, sqlx::Error> {
    let job = sqlx::query_as::<_, AiJob>(
        "SELECT * FROM ai_jobs WHERE status = 'pending' ORDER BY id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    match job {
        Some(j) => {
            sqlx::query(
                "UPDATE ai_jobs SET status = 'running', attempts = attempts + 1, updated_at = ? WHERE id = ?",
            )
            .bind(now)
            .bind(j.id)
            .execute(pool)
            .await?;
            Ok(Some(AiJob {
                status: "running".into(),
                attempts: j.attempts + 1,
                updated_at: now.to_string(),
                ..j
            }))
        }
        None => Ok(None),
    }
}

/// Mark a job done, failed (terminal), or back to pending for retry.
pub async fn finish_job(
    pool: &SqlitePool,
    id: i64,
    status: &str,
    error: Option<&str>,
    now: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE ai_jobs SET status = ?, error = ?, updated_at = ? WHERE id = ?")
        .bind(status)
        .bind(error)
        .bind(now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Insert pending category proposals (skips names already proposed pending).
/// Guarded atomically: proposals only land while the note is still an active
/// inbox note — if it was moved out of the inbox while the model was
/// generating, the suggestions are dropped instead of landing on an
/// overview/archived note.
pub async fn insert_proposals(
    pool: &SqlitePool,
    note_id: &str,
    names: &[String],
    now: &str,
) -> Result<(), sqlx::Error> {
    for name in names {
        sqlx::query(
            "INSERT INTO category_proposals (note_id, category_name, status, created_at)
             SELECT ?, ?, 'pending', ?
             WHERE NOT EXISTS (
                 SELECT 1 FROM category_proposals
                 WHERE note_id = ? AND category_name = ? AND status = 'pending'
             )
             AND EXISTS (
                 SELECT 1 FROM notes
                 WHERE id = ? AND status = 'inbox'
                   AND archived_at IS NULL AND note_type = 'note'
             )",
        )
        .bind(note_id)
        .bind(name)
        .bind(now)
        .bind(note_id)
        .bind(name)
        .bind(note_id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// All proposals of a note, pending first, newest first within each group.
pub async fn list_proposals(
    pool: &SqlitePool,
    note_id: &str,
) -> Result<Vec<Proposal>, sqlx::Error> {
    sqlx::query_as::<_, Proposal>(
        "SELECT * FROM category_proposals WHERE note_id = ?
         ORDER BY (status = 'pending') DESC, created_at DESC",
    )
    .bind(note_id)
    .fetch_all(pool)
    .await
}

/// Count of pending proposals for a note (powers has_pending_proposals).
pub async fn pending_proposals_count(pool: &SqlitePool, note_id: &str) -> Result<i64, sqlx::Error> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM category_proposals WHERE note_id = ? AND status = 'pending'",
    )
    .bind(note_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

/// Delete all pending proposals of a note (re-edit / moved out of inbox / archived).
pub async fn delete_pending_proposals(pool: &SqlitePool, note_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM category_proposals WHERE note_id = ? AND status = 'pending'")
        .bind(note_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Load one proposal by id.
pub async fn get_proposal(pool: &SqlitePool, id: i64) -> Result<Option<Proposal>, sqlx::Error> {
    sqlx::query_as::<_, Proposal>("SELECT * FROM category_proposals WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Resolve a pending proposal (accept/reject). Returns the updated row,
/// or None if the proposal doesn't exist or was already resolved.
pub async fn resolve_proposal(
    pool: &SqlitePool,
    id: i64,
    status: &str,
    now: &str,
) -> Result<Option<Proposal>, sqlx::Error> {
    let updated = sqlx::query_as::<_, Proposal>(
        "UPDATE category_proposals SET status = ?, resolved_at = ?
         WHERE id = ? AND status = 'pending'
         RETURNING *",
    )
    .bind(status)
    .bind(now)
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(updated)
}

/// Count of pending/running AI jobs for a note (powers the "AI thinking" spinner).
pub async fn pending_job_count(pool: &SqlitePool, note_id: &str) -> Result<i64, sqlx::Error> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM ai_jobs WHERE note_id = ? AND status IN ('pending', 'running')",
    )
    .bind(note_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

// --- Reminder delivery (ntfy, spec 4.5) ---------------------------------------

/// Which delivery channels are enabled — a reminder is due for a channel
/// when that channel hasn't fired for it yet (per-channel exactly-once).
#[derive(Debug, Clone, Copy, Default)]
pub struct DueChannels {
    pub ntfy: bool,
    pub webpush: bool,
}

/// Active reminders whose due time has passed and that still have at least
/// one enabled channel left to fire on. Due times are compared as parsed
/// RFC3339 datetimes, not strings: clients send both `Z` and `+00:00`
/// variants, which do not compare lexicographically. Reminders with an
/// unparseable `due` are skipped with a warning — a reminder must never
/// fail silently.
pub async fn due_reminders(
    pool: &SqlitePool,
    now: chrono::DateTime<chrono::Utc>,
    channels: DueChannels,
) -> Result<Vec<Note>, sqlx::Error> {
    let mut pending = Vec::new();
    if channels.ntfy {
        pending.push("notified_at IS NULL");
    }
    if channels.webpush {
        pending.push("push_notified_at IS NULL");
    }
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT * FROM notes
         WHERE note_type = 'reminder'
           AND status != 'done'
           AND archived_at IS NULL
           AND due IS NOT NULL
           AND ({})",
        pending.join(" OR ")
    );
    let candidates = sqlx::query_as::<_, Note>(&sql).fetch_all(pool).await?;
    let mut due = Vec::new();
    for note in candidates {
        match note
            .due
            .as_deref()
            .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
        {
            Some(d) if d <= now => due.push(note),
            Some(_) => {} // not due yet
            None => {
                tracing::warn!(
                    "reminder {} has unparseable due {:?} — skipping",
                    note.id,
                    note.due
                )
            }
        }
    }
    Ok(due)
}

/// Mark a reminder as notified (fired). Called only after a successful publish.
pub async fn mark_notified(pool: &SqlitePool, id: &str, now: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE notes SET notified_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Mark a reminder as delivered via web push (per-channel exactly-once).
pub async fn mark_push_notified(pool: &SqlitePool, id: &str, now: &str) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE notes SET push_notified_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// --- Web push subscriptions ---------------------------------------------------

/// Register or update a browser's push subscription (endpoint is unique).
pub async fn upsert_push_subscription(
    pool: &SqlitePool,
    endpoint: &str,
    p256dh: &str,
    auth: &str,
    now: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO push_subscriptions (endpoint, p256dh, auth, created_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(endpoint) DO UPDATE SET p256dh = excluded.p256dh, auth = excluded.auth",
    )
    .bind(endpoint)
    .bind(p256dh)
    .bind(auth)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_push_subscriptions(
    pool: &SqlitePool,
) -> Result<Vec<PushSubscription>, sqlx::Error> {
    sqlx::query_as::<_, PushSubscription>("SELECT * FROM push_subscriptions ORDER BY id")
        .fetch_all(pool)
        .await
}

pub async fn delete_push_subscription(
    pool: &SqlitePool,
    endpoint: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = ?")
        .bind(endpoint)
        .execute(pool)
        .await?;
    Ok(())
}

// --- Scheduler key-value state (daily nudge) ----------------------------------

pub async fn get_kv(pool: &SqlitePool, key: &str) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query_as::<_, (String,)>("SELECT value FROM app_kv WHERE key = ?")
        .bind(key)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| r.0))
}

pub async fn set_kv(pool: &SqlitePool, key: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO app_kv (key, value) VALUES (?, ?)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

/// Live inbox count for the daily nudge (active inbox notes; reminders
/// bypass the inbox by design).
pub async fn inbox_count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    let (count,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM notes
         WHERE status = 'inbox' AND archived_at IS NULL AND note_type = 'note'",
    )
    .fetch_one(pool)
    .await?;
    Ok(count)
}
