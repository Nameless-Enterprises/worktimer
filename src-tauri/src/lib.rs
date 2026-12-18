//! Worktimer backend: the same data operations the old Express server offered,
//! exposed as Tauri commands and stored in a local SQLite file.

use std::sync::Mutex;

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tauri::{Manager, State};

struct Db(Mutex<Connection>);

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn now_iso() -> String {
    // Same format as JavaScript's `new Date().toISOString()`.
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS clients (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE,
            created_at DATETIME DEFAULT (datetime('now'))
        );
        CREATE TABLE IF NOT EXISTS sessions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            client_id INTEGER NOT NULL,
            started_at DATETIME NOT NULL,
            ended_at DATETIME,
            duration_seconds INTEGER,
            FOREIGN KEY (client_id) REFERENCES clients(id)
        );",
    )
}

#[derive(Serialize)]
struct Client {
    id: i64,
    name: String,
    created_at: Option<String>,
}

#[derive(Serialize)]
struct StartedSession {
    id: i64,
    started_at: String,
}

#[derive(Serialize)]
struct ActiveSession {
    id: i64,
    client_id: i64,
    started_at: String,
}

#[derive(Serialize)]
struct StoppedSession {
    id: i64,
    duration_seconds: i64,
    ended_at: String,
}

#[derive(Serialize)]
struct LogRow {
    id: i64,
    client: String,
    started_at: String,
    ended_at: Option<String>,
    duration_seconds: Option<i64>,
}

#[derive(Serialize)]
struct Total {
    client: String,
    total_seconds: i64,
    session_count: i64,
}

#[tauri::command]
fn list_clients(db: State<Db>) -> CmdResult<Vec<Client>> {
    let conn = db.0.lock().map_err(err)?;
    let mut stmt = conn
        .prepare("SELECT id, name, created_at FROM clients ORDER BY name ASC")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Client { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)? })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

#[tauri::command]
fn add_client(db: State<Db>, name: String) -> CmdResult<Client> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Name required".into());
    }
    let conn = db.0.lock().map_err(err)?;
    conn.execute("INSERT INTO clients (name) VALUES (?1)", params![name])
        .map_err(|_| "Client already exists".to_string())?;
    Ok(Client { id: conn.last_insert_rowid(), name, created_at: None })
}

#[tauri::command]
fn delete_client(db: State<Db>, id: i64) -> CmdResult<()> {
    let mut conn = db.0.lock().map_err(err)?;
    let tx = conn.transaction().map_err(err)?;
    tx.execute("DELETE FROM sessions WHERE client_id = ?1", params![id]).map_err(err)?;
    tx.execute("DELETE FROM clients WHERE id = ?1", params![id]).map_err(err)?;
    tx.commit().map_err(err)
}

#[tauri::command]
fn start_session(db: State<Db>, client_id: i64) -> CmdResult<StartedSession> {
    let started_at = now_iso();
    let conn = db.0.lock().map_err(err)?;
    conn.execute(
        "INSERT INTO sessions (client_id, started_at) VALUES (?1, ?2)",
        params![client_id, started_at],
    )
    .map_err(err)?;
    Ok(StartedSession { id: conn.last_insert_rowid(), started_at })
}

/// The newest session that was started but never stopped, if any. Lets the
/// app pick up a running timer after it was quit or the Mac restarted.
#[tauri::command]
fn get_active_session(db: State<Db>) -> CmdResult<Option<ActiveSession>> {
    let conn = db.0.lock().map_err(err)?;
    conn.query_row(
        "SELECT s.id, s.client_id, s.started_at
         FROM sessions s JOIN clients c ON s.client_id = c.id
         WHERE s.ended_at IS NULL
         ORDER BY s.started_at DESC LIMIT 1",
        [],
        |r| Ok(ActiveSession { id: r.get(0)?, client_id: r.get(1)?, started_at: r.get(2)? }),
    )
    .optional()
    .map_err(err)
}

#[tauri::command]
fn stop_session(db: State<Db>, id: i64) -> CmdResult<StoppedSession> {
    let conn = db.0.lock().map_err(err)?;
    let started_at: String = conn
        .query_row("SELECT started_at FROM sessions WHERE id = ?1", params![id], |r| r.get(0))
        .optional()
        .map_err(err)?
        .ok_or("Session not found")?;
    let started = DateTime::parse_from_rfc3339(&started_at).map_err(err)?;
    let ended = Utc::now();
    let duration_seconds =
        ((ended.timestamp_millis() - started.timestamp_millis()) as f64 / 1000.0).round() as i64;
    let ended_at = ended.to_rfc3339_opts(SecondsFormat::Millis, true);
    conn.execute(
        "UPDATE sessions SET ended_at = ?1, duration_seconds = ?2 WHERE id = ?3",
        params![ended_at, duration_seconds, id],
    )
    .map_err(err)?;
    Ok(StoppedSession { id, duration_seconds, ended_at })
}

#[tauri::command]
fn delete_session(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(err)?;
    conn.execute("DELETE FROM sessions WHERE id = ?1", params![id]).map_err(err)?;
    Ok(())
}

#[tauri::command]
fn get_log(db: State<Db>) -> CmdResult<Vec<LogRow>> {
    let conn = db.0.lock().map_err(err)?;
    let mut stmt = conn
        .prepare(
            "SELECT s.id, c.name, s.started_at, s.ended_at, s.duration_seconds
             FROM sessions s JOIN clients c ON s.client_id = c.id
             ORDER BY s.started_at DESC LIMIT 200",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(LogRow {
                id: r.get(0)?,
                client: r.get(1)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                duration_seconds: r.get(4)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

#[tauri::command]
fn get_totals(db: State<Db>) -> CmdResult<Vec<Total>> {
    let conn = db.0.lock().map_err(err)?;
    let mut stmt = conn
        .prepare(
            "SELECT c.name, SUM(s.duration_seconds), COUNT(*)
             FROM sessions s JOIN clients c ON s.client_id = c.id
             WHERE s.duration_seconds IS NOT NULL
             GROUP BY c.id ORDER BY 2 DESC",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Total { client: r.get(0)?, total_seconds: r.get(1)?, session_count: r.get(2)? })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // ~/Library/Application Support/com.namelessenterprises.worktimer on macOS
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let conn = Connection::open(dir.join("worktimer.db"))?;
            init_schema(&conn)?;
            app.manage(Db(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_clients,
            add_client,
            delete_client,
            start_session,
            get_active_session,
            stop_session,
            delete_session,
            get_log,
            get_totals
        ])
        .run(tauri::generate_context!())
        .expect("error while running Worktimer");
}
