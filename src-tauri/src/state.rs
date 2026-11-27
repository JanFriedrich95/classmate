use std::path::PathBuf;
use std::sync::Mutex;

use rusqlite::Connection;

pub struct AppState {
    pub db: Mutex<Connection>,
    /// Absoluter Pfad der SQLite-Datei (z. B. für die Nerd-Statistics auf /config).
    pub db_path: PathBuf,
}
