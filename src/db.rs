use sqlx::sqlite::SqliteConnectOptions;
use sqlx::SqlitePool;

use crate::models::Note;

/// Open (creating if needed) the SQLite database and initialize the schema.
pub async fn connect_and_init(path: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(options).await?;
    init(&pool).await?;
    Ok(pool)
}

/// Create tables if they don't exist and enable WAL mode (persisted in the DB file).
pub async fn init(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("PRAGMA journal_mode = WAL;")
        .execute(pool)
        .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            content TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'web',
            space TEXT NOT NULL DEFAULT 'personal',
            status TEXT NOT NULL DEFAULT 'inbox',
            note_type TEXT NOT NULL DEFAULT 'note',
            due TEXT,
            category TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS tags (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE
        )"#,
    )
    .execute(pool)
    .await?;
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS note_tags (
            note_id TEXT NOT NULL,
            tag_id INTEGER NOT NULL,
            PRIMARY KEY (note_id, tag_id)
        )"#,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Replace a note's tags with the given list (creates missing tags).
pub async fn set_tags(
    pool: &SqlitePool,
    note_id: &str,
    tags: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM note_tags WHERE note_id = ?")
        .bind(note_id)
        .execute(pool)
        .await?;
    for tag in tags {
        let name = tag.trim();
        if name.is_empty() {
            continue;
        }
        sqlx::query("INSERT INTO tags (name) VALUES (?) ON CONFLICT(name) DO NOTHING")
            .bind(name)
            .execute(pool)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO note_tags (note_id, tag_id)
             SELECT ?, id FROM tags WHERE name = ?",
        )
        .bind(note_id)
        .bind(name)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// All tag names of a note, sorted alphabetically.
pub async fn tags_for(pool: &SqlitePool, note_id: &str) -> Result<Vec<String>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String,)>(
        "SELECT t.name FROM tags t
         JOIN note_tags nt ON nt.tag_id = t.id
         WHERE nt.note_id = ?
         ORDER BY t.name",
    )
    .bind(note_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Fetch a single note by id.
pub async fn find_note(pool: &SqlitePool, id: &str) -> Result<Option<Note>, sqlx::Error> {
    sqlx::query_as::<_, Note>("SELECT * FROM notes WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await
}
