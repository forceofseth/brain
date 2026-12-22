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

/// Initialize the schema. Idempotent: migrates the legacy slice-1 shape
/// (single `category` column + tags/note_tags tables) to the unified
/// multi-category model (v0.5.0), then creates tables if they don't exist.
/// Safe on fresh DBs, legacy DBs, and restored old backups.
pub async fn init(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query("PRAGMA journal_mode = WAL;")
        .execute(pool)
        .await?;

    // --- Legacy migration (slice 1 -> v0.5.0) -------------------------------
    // Legacy DBs have a `tags` table; rename the label machinery to
    // categories/note_categories and drop the single `category` column.
    // Legacy single-category values are dropped (none exist in practice:
    // every captured note had category NULL).
    let legacy_tags: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='tags'")
            .fetch_one(pool)
            .await?;
    if legacy_tags > 0 {
        sqlx::query("ALTER TABLE tags RENAME TO categories")
            .execute(pool)
            .await?;
        sqlx::query("ALTER TABLE note_tags RENAME TO note_categories")
            .execute(pool)
            .await?;
        sqlx::query("ALTER TABLE note_categories RENAME COLUMN tag_id TO category_id")
            .execute(pool)
            .await?;
    }
    let legacy_column: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('notes') WHERE name='category'")
            .fetch_one(pool)
            .await?;
    if legacy_column > 0 {
        sqlx::query("ALTER TABLE notes DROP COLUMN category")
            .execute(pool)
            .await?;
    }

    // --- Current schema ------------------------------------------------------
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS notes (
            id TEXT PRIMARY KEY,
            content TEXT NOT NULL,
            source TEXT NOT NULL DEFAULT 'web',
            space TEXT NOT NULL DEFAULT 'personal',
            status TEXT NOT NULL DEFAULT 'inbox',
            note_type TEXT NOT NULL DEFAULT 'note',
            due TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        )"#,
    )
    .execute(pool)
    .await?;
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

/// All categories with note counts, optionally restricted to one space.
pub async fn list_categories(
    pool: &SqlitePool,
    space: Option<&str>,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (String, i64)>(
        "SELECT c.name, COUNT(n.id) FROM categories c
         LEFT JOIN note_categories nc ON nc.category_id = c.id
         LEFT JOIN notes n ON n.id = nc.note_id AND (? IS NULL OR n.space = ?)
         GROUP BY c.id
         ORDER BY c.name",
    )
    .bind(space)
    .bind(space)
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
