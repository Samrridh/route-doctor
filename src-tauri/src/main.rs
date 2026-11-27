#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod collect;
#[cfg(windows)]
mod inspect;
#[cfg(windows)]
mod network;

#[cfg(windows)]
mod app {
    use crate::{collect, inspect};
    use rusqlite::{params, Connection};
    use serde::Serialize;
    use serde_json::Value;
    use tauri::Manager;

    async fn worker<T: Send + 'static>(
        operation: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        tauri::async_runtime::spawn_blocking(operation)
            .await
            .map_err(|_| "The background task did not finish.".to_string())?
    }

    #[tauri::command]
    async fn snapshot() -> Result<collect::Snapshot, String> {
        worker(|| Ok(collect::snapshot())).await
    }

    #[tauri::command]
    async fn inspect_target(target: String, tcp: bool) -> Result<inspect::Inspection, String> {
        worker(move || inspect::inspect(&target, tcp)).await
    }

    fn database(app: &tauri::AppHandle) -> Result<Connection, String> {
        let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let db = Connection::open(folder.join("incidents.sqlite")).map_err(|e| e.to_string())?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS reports (
            id INTEGER PRIMARY KEY, saved_at INTEGER NOT NULL, body TEXT NOT NULL
        );",
        )
        .map_err(|e| e.to_string())?;
        Ok(db)
    }

    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Saved {
        id: i64,
        saved_at: u64,
    }

    #[tauri::command]
    async fn save_report(app: tauri::AppHandle, report: Value) -> Result<i64, String> {
        worker(move || {
            let body = serde_json::to_string(&report).map_err(|e| e.to_string())?;
            if body.len() > 2 * 1024 * 1024
                || report.get("version").and_then(Value::as_u64) != Some(1)
            {
                return Err("Unsupported report format or size.".into());
            }
            let db = database(&app)?;
            db.execute(
                "INSERT INTO reports(saved_at, body) VALUES (?1, ?2)",
                params![collect::now(), body],
            )
            .map_err(|e| e.to_string())?;
            Ok(db.last_insert_rowid())
        })
        .await
    }

    #[tauri::command]
    async fn list_reports(app: tauri::AppHandle) -> Result<Vec<Saved>, String> {
        worker(move || {
            let db = database(&app)?;
            let mut statement = db
                .prepare("SELECT id, saved_at FROM reports ORDER BY id DESC")
                .map_err(|e| e.to_string())?;
            let rows = statement
                .query_map([], |row| {
                    Ok(Saved {
                        id: row.get(0)?,
                        saved_at: row.get(1)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
        })
        .await
    }

    #[tauri::command]
    async fn read_report(app: tauri::AppHandle, id: i64) -> Result<Value, String> {
        worker(move || {
            let db = database(&app)?;
            let body: String = db
                .query_row("SELECT body FROM reports WHERE id = ?1", [id], |row| {
                    row.get(0)
                })
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&body).map_err(|e| e.to_string())
        })
        .await
    }

    #[tauri::command]
    async fn delete_report(app: tauri::AppHandle, id: i64) -> Result<(), String> {
        worker(move || {
            database(&app)?
                .execute("DELETE FROM reports WHERE id = ?1", [id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
        .await
    }

    pub fn run() {
        tauri::Builder::default()
            .invoke_handler(tauri::generate_handler![
                snapshot,
                inspect_target,
                save_report,
                list_reports,
                read_report,
                delete_report
            ])
            .run(tauri::generate_context!())
            .expect("could not start RouteDoctor");
    }
}

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Live RouteDoctor collection requires Windows. Use the browser report viewer on this platform.");
}
