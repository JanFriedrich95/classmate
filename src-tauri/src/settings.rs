//! Generische Key-Value-Commands für die bestehende `app_settings`-Tabelle (Migration 0005).
//!
//! Bewusst NICHT spezialisiert pro Einstellung: `get_settings` liest eine Liste von Keys
//! (fehlende Keys -> `None`), `set_setting` schreibt einen einzelnen Key (UPSERT). Damit
//! liegen z. B. die konfigurierbaren Viertelschritt-Zeichen (Migration 0016: Keys
//! `quarter_char_25` / `quarter_char_50` / `quarter_char_75`) ohne weitere Commands in
//! derselben Tabelle. Die fachliche Validierung der Zeichen (genau 1 Zeichen, keine
//! Ziffer, kein Komma, paarweise verschieden) liegt im Frontend (src/lib/quarter-chars.ts).

use rusqlite::{Connection, OptionalExtension, params};
use tauri::State;

use crate::commands::{lock_conn, to_err};
use crate::state::AppState;

/// Liest mehrere Keys aus `app_settings`; jeder Eintrag ist (key, value) mit value = None,
/// wenn der Key nicht existiert. Ergebnis-Reihenfolge = Reihenfolge der Anfrage-Keys.
#[tauri::command]
pub fn get_settings(
    state: State<'_, AppState>,
    keys: Vec<String>,
) -> Result<Vec<(String, Option<String>)>, String> {
    let conn = lock_conn(&state)?;
    read_settings(&conn, &keys)
}

/// Schreibt einen einzelnen Key in `app_settings` (UPSERT) — generisch, ohne
/// key-spezifische Validierung.
#[tauri::command]
pub fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    let conn = lock_conn(&state)?;
    write_setting(&conn, &key, &value)
}

fn read_settings(conn: &Connection, keys: &[String]) -> Result<Vec<(String, Option<String>)>, String> {
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let value: Option<String> = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(to_err)?;
        out.push((key.clone(), value));
    }
    Ok(out)
}

fn write_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(to_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::migrations::{MIGRATIONS, migrations};
    use rusqlite_migration::Migrations;

    fn migrated_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrations().to_latest(&mut conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn
    }

    #[test]
    fn set_then_get_roundtrip_and_missing_key_is_none() {
        let conn = migrated_conn();
        write_setting(&conn, "my_key", "my value").unwrap();
        let keys = vec!["my_key".to_string(), "absent_key".to_string()];
        let result = read_settings(&conn, &keys).unwrap();
        assert_eq!(
            result,
            vec![
                ("my_key".to_string(), Some("my value".to_string())),
                ("absent_key".to_string(), None),
            ]
        );
        // UPSERT: derselbe Key wird überschrieben, nicht dupliziert.
        write_setting(&conn, "my_key", "neu").unwrap();
        let result = read_settings(&conn, &["my_key".to_string()]).unwrap();
        assert_eq!(result, vec![("my_key".to_string(), Some("neu".to_string()))]);
    }

    #[test]
    fn migration_0016_defaults_are_readable_via_generic_commands() {
        let conn = migrated_conn();
        let keys = vec![
            "quarter_char_25".to_string(),
            "quarter_char_50".to_string(),
            "quarter_char_75".to_string(),
        ];
        let result = read_settings(&conn, &keys).unwrap();
        assert_eq!(
            result,
            vec![
                ("quarter_char_25".to_string(), Some("#".to_string())),
                ("quarter_char_50".to_string(), Some(".".to_string())),
                ("quarter_char_75".to_string(), Some("^".to_string())),
            ]
        );
    }

    #[test]
    fn migration_0022_seeds_pass_fallback_percent_default_50() {
        // Frische DB: nach allen Migrationen ist der Key geseeded und über die
        // generischen Commands lesbar (Wert '50').
        let conn = migrated_conn();
        let result = read_settings(&conn, &["pass_fallback_percent".to_string()]).unwrap();
        assert_eq!(
            result,
            vec![("pass_fallback_percent".to_string(), Some("50".to_string()))]
        );
    }

    #[test]
    fn migration_0022_on_conflict_keeps_existing_user_value() {
        // Bestand auf Stand 0021, bei dem der Nutzer den Wert geändert hat: das
        // ON CONFLICT DO NOTHING des Seeds darf den Nutzereintrag nicht überschreiben.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..21]).to_latest(&mut conn).unwrap();
        write_setting(&conn, "pass_fallback_percent", "60").unwrap();

        migrations().to_latest(&mut conn).unwrap();

        let result = read_settings(&conn, &["pass_fallback_percent".to_string()]).unwrap();
        assert_eq!(
            result,
            vec![("pass_fallback_percent".to_string(), Some("60".to_string()))]
        );
    }

    #[test]
    fn migration_0022_down_removes_the_key() {
        // Bestand auf Stand 0022, dann Down-Migration von 0022 (zurück auf Stand 0021).
        // Slice bewusst auf 0022 begrenzt: 0023 (Table-Rebuild) hat wie die übrigen
        // Rebuild-Migrationen (0010/0017/0019) kein Down.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..22])
            .to_latest(&mut conn)
            .unwrap();
        Migrations::from_slice(&MIGRATIONS[..22])
            .to_version(&mut conn, 21)
            .unwrap();
        let result = read_settings(&conn, &["pass_fallback_percent".to_string()]).unwrap();
        assert_eq!(result, vec![("pass_fallback_percent".to_string(), None)]);
    }
}
