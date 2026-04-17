use anyhow::{Context, Result};
use rusqlite::{params, Connection};

#[derive(Clone)]
pub struct NoteEntry {
    pub id: i64,
    pub title: String,
    pub note: String,
    pub tags: Vec<String>,
    #[allow(dead_code)]
    pub updated_at: String,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct TodoEntry {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub tags: Vec<String>,
    pub notify_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn db_path() -> Result<std::path::PathBuf> {
    let home = dirs::home_dir().context("Could not determine home directory")?;
    let dir = home.join(".scrap");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("scrap.db"))
}

pub fn get_db() -> Result<Connection> {
    let path = db_path()?;
    let conn = Connection::open(&path)?;
    conn.execute_batch(
        "DROP TRIGGER IF EXISTS update_last_modified;
        CREATE TABLE IF NOT EXISTS notes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            note TEXT NOT NULL,
            tags JSON,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TRIGGER IF NOT EXISTS update_notes_updated_at
            AFTER UPDATE ON notes
            WHEN old.updated_at <> CURRENT_TIMESTAMP
        BEGIN
            UPDATE notes SET updated_at = CURRENT_TIMESTAMP WHERE id = OLD.id;
        END;
        CREATE TABLE IF NOT EXISTS todos (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL UNIQUE,
            status TEXT NOT NULL DEFAULT 'open',
            priority TEXT NOT NULL DEFAULT 'med',
            tags JSON,
            notify_at TEXT,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        CREATE TRIGGER IF NOT EXISTS update_todos_updated_at
            AFTER UPDATE ON todos
            WHEN old.updated_at <> CURRENT_TIMESTAMP
        BEGIN
            UPDATE todos SET updated_at = CURRENT_TIMESTAMP WHERE id = OLD.id;
        END;",
    )?;
    // Migration: add summary columns if they don't exist
    let _ = conn.execute_batch("ALTER TABLE notes ADD COLUMN summary TEXT;");
    let _ = conn.execute_batch("ALTER TABLE notes ADD COLUMN summary_stale INTEGER NOT NULL DEFAULT 0;");
    Ok(conn)
}

pub fn insert_note(conn: &Connection, name: &str, contents: &str, tags: &[String]) -> Result<()> {
    let tags_json = serde_json::to_string(tags)?;
    conn.execute(
        "INSERT INTO notes (title, note, tags) VALUES (?1, ?2, ?3)",
        params![name, contents, tags_json],
    )?;
    Ok(())
}

pub fn get_note(conn: &Connection, name: &str) -> Result<Option<(i64, String, String)>> {
    let mut stmt = conn.prepare("SELECT id, note, tags FROM notes WHERE title = ?1")?;
    let mut rows = stmt.query(params![name])?;
    match rows.next()? {
        Some(row) => Ok(Some((row.get(0)?, row.get(1)?, row.get(2)?))),
        None => Ok(None),
    }
}

pub fn get_tags_and_id(conn: &Connection, name: &str) -> Result<Option<(i64, Vec<String>)>> {
    let mut stmt = conn.prepare("SELECT id, tags FROM notes WHERE title = ?1")?;
    let mut rows = stmt.query(params![name])?;
    match rows.next()? {
        Some(row) => {
            let id: i64 = row.get(0)?;
            let tags_str: String = row.get(1)?;
            let tags: Vec<String> = serde_json::from_str(&tags_str)?;
            Ok(Some((id, tags)))
        }
        None => Ok(None),
    }
}

pub fn update_note(conn: &Connection, id: i64, contents: &str) -> Result<()> {
    conn.execute(
        "UPDATE notes SET note = ?1 WHERE id = ?2",
        params![contents, id],
    )?;
    Ok(())
}

pub fn update_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<()> {
    let tags_json = serde_json::to_string(tags)?;
    conn.execute(
        "UPDATE notes SET tags = ?1 WHERE id = ?2",
        params![tags_json, id],
    )?;
    Ok(())
}

pub fn delete_note(conn: &Connection, name: &str) -> Result<bool> {
    let count = conn.execute("DELETE FROM notes WHERE title = ?1", params![name])?;
    Ok(count > 0)
}

pub fn get_summary(conn: &Connection, id: i64) -> Result<Option<(String, bool)>> {
    let mut stmt = conn.prepare("SELECT summary, summary_stale FROM notes WHERE id = ?1")?;
    let mut rows = stmt.query(params![id])?;
    match rows.next()? {
        Some(row) => {
            let summary: Option<String> = row.get(0)?;
            match summary {
                Some(s) if !s.is_empty() => {
                    let stale: i64 = row.get(1)?;
                    Ok(Some((s, stale != 0)))
                }
                _ => Ok(None),
            }
        }
        None => Ok(None),
    }
}

pub fn set_summary(conn: &Connection, id: i64, summary: &str) -> Result<()> {
    conn.execute(
        "UPDATE notes SET summary = ?1, summary_stale = 0 WHERE id = ?2",
        params![summary, id],
    )?;
    Ok(())
}

pub fn mark_summary_stale(conn: &Connection, id: i64) -> Result<()> {
    conn.execute(
        "UPDATE notes SET summary_stale = 1 WHERE id = ?1",
        params![id],
    )?;
    Ok(())
}

pub fn list_notes(conn: &Connection) -> Result<Vec<NoteEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, note, tags, updated_at FROM notes ORDER BY updated_at DESC"
    )?;
    let rows = stmt.query_map([], |row| {
        let tags_str: String = row.get(3)?;
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        Ok(NoteEntry {
            id: row.get(0)?,
            title: row.get(1)?,
            note: row.get(2)?,
            tags,
            updated_at: row.get(4)?,
        })
    })?;
    let mut notes = Vec::new();
    for row in rows {
        notes.push(row?);
    }
    Ok(notes)
}

pub fn insert_todo(conn: &Connection, title: &str, priority: &str, tags: &[String], notify_at: Option<&str>) -> Result<()> {
    let tags_json = serde_json::to_string(tags)?;
    conn.execute(
        "INSERT INTO todos (title, priority, tags, notify_at) VALUES (?1, ?2, ?3, ?4)",
        params![title, priority, tags_json, notify_at],
    )?;
    Ok(())
}

pub fn get_todo(conn: &Connection, title: &str) -> Result<Option<TodoEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, status, priority, tags, notify_at, created_at, updated_at FROM todos WHERE title = ?1"
    )?;
    let mut rows = stmt.query(params![title])?;
    match rows.next()? {
        Some(row) => {
            let tags_str: String = row.get(4)?;
            let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
            let notify_at: Option<String> = row.get(5)?;
            Ok(Some(TodoEntry {
                id: row.get(0)?,
                title: row.get(1)?,
                status: row.get(2)?,
                priority: row.get(3)?,
                tags,
                notify_at,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            }))
        }
        None => Ok(None),
    }
}

pub fn list_todos(conn: &Connection, include_done: bool) -> Result<Vec<TodoEntry>> {
    let query = if include_done {
        "SELECT id, title, status, priority, tags, notify_at, created_at, updated_at FROM todos ORDER BY CASE priority WHEN 'high' THEN 1 WHEN 'med' THEN 2 WHEN 'low' THEN 3 END, created_at"
    } else {
        "SELECT id, title, status, priority, tags, notify_at, created_at, updated_at FROM todos WHERE status = 'open' ORDER BY CASE priority WHEN 'high' THEN 1 WHEN 'med' THEN 2 WHEN 'low' THEN 3 END, created_at"
    };
    let mut stmt = conn.prepare(query)?;
    let rows = stmt.query_map([], |row| {
        let tags_str: String = row.get(4)?;
        let tags: Vec<String> = serde_json::from_str(&tags_str).unwrap_or_default();
        let notify_at: Option<String> = row.get(5)?;
        Ok(TodoEntry {
            id: row.get(0)?,
            title: row.get(1)?,
            status: row.get(2)?,
            priority: row.get(3)?,
            tags,
            notify_at,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
        })
    })?;
    let mut todos = Vec::new();
    for row in rows {
        todos.push(row?);
    }
    Ok(todos)
}

pub fn update_todo_status(conn: &Connection, id: i64, status: &str) -> Result<()> {
    conn.execute("UPDATE todos SET status = ?1 WHERE id = ?2", params![status, id])?;
    Ok(())
}

pub fn update_todo_title(conn: &Connection, id: i64, title: &str) -> Result<()> {
    conn.execute("UPDATE todos SET title = ?1 WHERE id = ?2", params![title, id])?;
    Ok(())
}

pub fn update_todo_priority(conn: &Connection, id: i64, priority: &str) -> Result<()> {
    conn.execute("UPDATE todos SET priority = ?1 WHERE id = ?2", params![priority, id])?;
    Ok(())
}

pub fn update_todo_tags(conn: &Connection, id: i64, tags: &[String]) -> Result<()> {
    let tags_json = serde_json::to_string(tags)?;
    conn.execute("UPDATE todos SET tags = ?1 WHERE id = ?2", params![tags_json, id])?;
    Ok(())
}

pub fn update_todo_notify(conn: &Connection, id: i64, notify_at: Option<&str>) -> Result<()> {
    conn.execute("UPDATE todos SET notify_at = ?1 WHERE id = ?2", params![notify_at, id])?;
    Ok(())
}

pub fn delete_todo(conn: &Connection, title: &str) -> Result<bool> {
    let count = conn.execute("DELETE FROM todos WHERE title = ?1", params![title])?;
    Ok(count > 0)
}
