//! Backup & Export sowie Danger Zone (Config-Bereich „Daten“).
//!
//! Design-Entscheidungen (Dokumentation):
//!
//! - **Backup-Variante: SQLite Online Backup API** (`rusqlite::backup::Backup`, Feature
//!   `backup`). KEIN blindes Datei-Kopieren der Live-DB — das kann bei Schreibzugriff
//!   zu torn pages führen. Die Backup API kopiert seitenweise über die geöffneten
//!   Connections und liefert eine konsistente Momentaufnahme, auch wenn die Quelle
//!   gerade benutzt wird, und kann ein bestehendes Ziel überschreiben.
//!   `VACUUM INTO` wäre die Alternative (kompakte Kopie), scheitert aber, wenn die
//!   Zieldatei bereits existiert, und kompaktiert nebenbei — für ein reines Backup
//!   unnötig. Daher Backup API.
//! - **Mutex/Deadlock**: Alle Commands locken `AppState.db` genau einmal und halten den
//!   Lock nur so lange wie nötig. Beim Restore/Reset wird die Connection zum sauberen
//!   Schließen per `std::mem::replace` aus dem Mutex getauscht, WEIL der Lock gehalten
//!   wird — es wird nie ein zweites Lock auf denselben Mutex geholt (kein Deadlock).
//! - **Restore (sicher, Review B3)**: Die Quelldatei wird validiert (quick_check +
//!   Pflicht-Tabellen der Baseline), dann wird zwingend ein Sicherheits-Backup der Live-DB
//!   im App-Data-Dir mit Zeitstempel angelegt (Backup API). Der eigentliche Restore läuft
//!   vollständig in einer **temporären Datei im selben Verzeichnis** wie die Live-DB
//!   (gleiche Filesystem-Einheit, daher per `rename` austauschbar): Backup-Datei per
//!   Backup API in die Temp-Datei kopieren, `migrations().to_latest()` auf der Temp-Datei
//!   nachziehen (fehlende Migrationen älterer Backups), `quick_check` auf der Temp-Datei.
//!   Erst danach wird ausgetauscht: Die Live-Connection wird geschlossen (aus dem Mutex
//!   getauscht — als Platzhalter dient eine **dateibasierte READ-ONLY** Connection auf das
//!   Sicherheits-Backup, niemals eine In-Memory-Connection und niemals schreibbar auf das
//!   Sicherheits-Backup), dann ein EINZELNES `rename(temp, live)` — auf Linux atomar
//!   (rename(2)), auf Windows MoveFileExW mit MOVEFILE_REPLACE_EXISTING; fehlschlagend
//!   ist atomar nichts verändert. Sidecar-Dateien (`-journal`/`-wal`/`-shm`) werden vorher
//!   zur Seite gelegt bzw. entfernt und bei Fehlschlag zurückbewegt. Schlägt der Austausch
//!   fehl, wird die Live-Connection neu geöffnet in den Mutex gehängt. Auf jedem Fehlerpfad
//!   bleibt die bisherige Live-DB vollständig erhalten und benutzbar; der Mutex enthält nach
//!   dem Command nie eine leere In-Memory-Connection. Das Frontend lädt danach die App neu.
//! - **Reset (sicher)**: Vor dem Löschen der Live-DB und ihrer Sidecar-Dateien wird zwingend
//!   ein Sicherheits-Backup der aktuellen DB im App-Data-Dir angelegt (Backup API). Die
//!   Live-Connection wird per `mem::replace` geschlossen; als Platzhalter dient eine
//!   READ-ONLY dateibasierte Connection auf das Sicherheits-Backup — auf jedem Fehlerpfad
//!   bleibt der Mutex dateibasiert (nie eine leere In-Memory-Connection) und der Safety-Backup-
//!   Pfad geht nicht verloren. Erst nach erfolgreichem Neuaufbau (Datei gelöscht, frisch
//!   angelegt, migriert) landet eine schreibbare dateibasierte Connection auf die neue DB im
//!   Mutex.
//! - **Danger Zone / Kaskaden**: Löschen läuft transaktional mit EXPLIZITEN Child-DELETEs
//!   (Härtungs-Konvention wie `delete_exam_tx`: funktioniert auch ohne FK-Pragma);
//!   die bestehenden `ON DELETE CASCADE`-FKs (grades.exam_id/student_id/class_id,
//!   task_points/exam_tasks an exams/students) sind der Backstop, `PRAGMA foreign_keys = ON`
//!   garantiert Waisenfreiheit. Seit Migration 0010 hängt das Fach an der Klasse
//!   (classes.subject_id NOT NULL + FK), nicht an Leistung/Note — die Legacy-Spalten
//!   exams.subject_id/grades.subject_id wurden in Migration 0011 entfernt. Der normale
//!   `delete_subject` blockiert, solange eine Klasse das Fach verwendet; die Danger Zone
//!   löst die Kaskade über die Klasse explizit aus (erst exams/grades der Klassen mit dem
//!   Fach, dann das Fach). Schüler-Löschen nimmt Noten über
//!   `grades.student_id ON DELETE CASCADE` (Baseline 0001) kaskadierend mit — geprüft in
//!   den Tests, keine Migration nötig.
//! - **CSV-Export**: eine Datei je Tabelle, UTF-8 mit BOM (damit Excel die Umlaute
//!   erkennt), Trennzeichen `;` (Listen-Trennzeichen von Excel de-DE — Komma würde in
//!   de-DE als Dezimaltrennzeichen missverstanden), REAL-Werte mit Dezimalkomma (de-DE),
//!   CRLF-Zeilenenden und RFC-4180-Quoting (Feld enthält `;`/`"`/Zeilenumbruch → in
//!   Anführungszeichen, interne `"` verdoppelt). Read-only (nur SELECTs).

use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::backup::Backup;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::{lock_conn, to_err};
use crate::state::AppState;

/// Seiten pro Backup-Schritt; die DB ist app-typisch klein, daher faktisch ein Schritt.
const BACKUP_PAGES_PER_STEP: i32 = 512;
const BACKUP_PAUSE: Duration = Duration::from_millis(5);

/// Tabellen, die als CSV exportiert werden (je eine Datei `<tabelle>.csv`).
const CSV_TABLES: &[&str] = &[
    "classes",
    "students",
    "subjects",
    "exams",
    "grades",
    "exam_tasks",
    "task_points",
];

/// Pflicht-Tabellen der Baseline (Migration 0001) — ein Restore-Kandidat muss sie alle
/// enthalten, sonst ist es keine ClassMate-DB. Spätere Migrationen werden nachgezogen.
const REQUIRED_BACKUP_TABLES: &[&str] = &["classes", "students", "subjects", "exams", "grades"];

// ---------- Rückgabetypen (snake_case, gespiegelt in ipc.ts) ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreResult {
    pub source_path: String,
    /// Automatisch angelegtes Sicherheits-Backup der Live-DB vor dem Restore (App-Data-Dir).
    pub safety_backup_path: String,
    /// user_version der Backup-Datei VOR dem Restore (ältere Stände möglich).
    pub backup_user_version: i64,
    /// user_version NACH dem Restore (fehlende Migrationen wurden nachgezogen).
    pub user_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvExportResult {
    pub dir: String,
    /// Absolute Pfade der geschriebenen CSV-Dateien (eine je Tabelle).
    pub files: Vec<String>,
}

/// Vorschau/Zusammenfassung einer geplanten Löschung — wird vor dem Bestätigungsdialog
/// ans UI geliefert („Es werden N Schüler, M Leistungen, K Noten gelöscht“) und nach
/// erfolgreichem Löschen als Ergebnis zurückgegeben.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeletionPreview {
    pub kind: String,
    pub id: i64,
    /// Anzeigename der Einheit (Klassen-/Fach-/Schemaname) — zugleich Bestätigungstext.
    pub label: String,
    pub confirm_text: String,
    pub students: i64,
    pub exams: i64,
    pub grades: i64,
    pub exam_tasks: i64,
    pub task_points: i64,
    /// Betroffene Zeiteinträge (time_entries): bleiben als Journal erhalten, verlieren
    /// beim Löschen aber die Verknüpfung (class_id/subject_id/exam_id werden NULL,
    /// Migration 0023 ON DELETE SET NULL).
    pub time_entries: i64,
    /// Anzahl der Klassen, die die Einheit verwenden (bei grading_scheme: Schema in
    /// Benutzung; bei subject ab Migration 0010: Klassen mit diesem Fach — dort blockiert
    /// die Löschung, weil classes.subject_id NOT NULL + FK ist).
    pub in_use_classes: i64,
    /// true, wenn die Löschung blockiert ist (z. B. Schema in Benutzung).
    pub blocked: bool,
    pub block_reason: Option<String>,
}

/// Einheit, die gezielt gelöscht werden kann (Danger Zone).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeletionKind {
    Class,
    Subject,
    GradingScheme,
}

impl DeletionKind {
    fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "class" => Ok(Self::Class),
            "subject" => Ok(Self::Subject),
            "grading_scheme" => Ok(Self::GradingScheme),
            other => Err(format!(
                "Unbekannte Einheit „{other}“ (erwartet: class, subject, grading_scheme)."
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Subject => "subject",
            Self::GradingScheme => "grading_scheme",
        }
    }
}

// ---------- Zeitstempel (UTC, ohne zusätzliche Abhängigkeit) ----------

/// Aktueller Zeitstempel als `JJJJ-MM-TTHH-MM-SSZ` (UTC) für Dateinamen der
/// Sicherheits-Backups. UTC statt Lokalzeit, damit kein chrono/libc nötig ist.
fn utc_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (h, mi, s) = (tod / 3_600, (tod % 3_600) / 60, tod % 60);
    // Zivil-Datum aus Tagen seit Epoch (Howard Hinnant, public domain).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}-T{h:02}-{mi:02}-{s:02}Z")
}

/// Liefert einen nicht belegten Pfad im `dir` mit Basisname `classmate-safety-<ts>`
/// (bei Kollision innerhalb derselben Sekunde wird hochgezählt).
fn unique_safety_path(dir: &Path) -> PathBuf {
    unique_prefixed_path(dir, "classmate-safety-")
}

/// Liefert einen nicht belegten Pfad im `dir` mit Basisname `<prefix><ts>.sqlite`
/// (bei Kollision innerhalb derselben Sekunde wird hochgezählt).
fn unique_prefixed_path(dir: &Path, prefix: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{prefix}{}.sqlite", utc_timestamp())
        } else {
            format!("{prefix}{}-{n}.sqlite", utc_timestamp())
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Suffixe der SQLite-Sidecar-Dateien (Journal/WAL/Shm) zu einer Datenbankdatei.
const SIDECAR_SUFFIXES: [&str; 3] = ["-journal", "-wal", "-shm"];

/// Pfad der Sidecar-Datei `db_path` + `suffix` (z. B. `classmate.db-wal`).
fn sidecar_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut os = db_path.as_os_str().to_owned();
    os.push(suffix);
    PathBuf::from(os)
}

/// Löscht eine Datei, sofern vorhanden (Sidecar-Dateien dürfen fehlen).
fn remove_file_if_exists(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Löscht die Datenbankdatei und alle Sidecar-Dateien, sofern vorhanden.
fn remove_db_files(path: &Path) {
    let _ = remove_file_if_exists(path);
    for suffix in SIDECAR_SUFFIXES {
        let _ = remove_file_if_exists(&sidecar_path(path, suffix));
    }
}

// ---------- Backup-API-Helfer ----------

/// Konsistente Kopie der geöffneten Quell-DB `src` in die Datei `dest_path`
/// (SQLite Online Backup API — kein blindes Datei-Kopieren).
fn backup_conn_to(src: &Connection, dest_path: &Path) -> Result<(), String> {
    let mut dest = Connection::open(dest_path).map_err(to_err)?;
    let backup = Backup::new(src, &mut dest).map_err(to_err)?;
    backup
        .run_to_completion(BACKUP_PAGES_PER_STEP, BACKUP_PAUSE, None)
        .map_err(to_err)?;
    Ok(())
}

/// Validiert eine Datei als ClassMate-DB: quick_check ok + alle Baseline-Tabellen
/// vorhanden. Liefert das `user_version` der Datei (ältere Stände sind zulässig und
/// werden beim Restore nach migriert).
fn validate_backup_file(path: &Path) -> Result<i64, String> {
    let conn = Connection::open(path)
        .map_err(|e| format!("Datei kann nicht als SQLite geöffnet werden: {e}"))?;
    // quick_check erzwingt tatsächlichen Lesezugriff — bei Nicht-SQLite-Dateien
    // schlägt schon diese Abfrage mit „file is not a database“ fehl.
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|_| {
            "Die Datei ist keine gültige SQLite-Datenbank (Lesezugriff fehlgeschlagen).".to_string()
        })?;
    if check != "ok" {
        return Err(format!(
            "Integritätsprüfung der Datei fehlgeschlagen ({check}) — kein Restore."
        ));
    }
    for table in REQUIRED_BACKUP_TABLES {
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                params![table],
                |row| row.get(0),
            )
            .map_err(to_err)?;
        if n == 0 {
            return Err(format!(
                "Die Datei enthält keine Tabelle „{table}“ — das ist keine ClassMate-Datenbank."
            ));
        }
    }
    conn.pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(to_err)
}

fn scalar_i64<P: rusqlite::Params>(conn: &Connection, sql: &str, args: P) -> Result<i64, String> {
    conn.query_row(sql, args, |row| row.get(0)).map_err(to_err)
}

/// Baut die wiederhergestellte Datenbank vollständig in der Temp-Datei `temp_path` auf:
/// Quelldatei per Backup API kopieren, fehlende Migrationen nachziehen, Integrität per
/// quick_check prüfen. Liefert das `user_version` der fertigen Temp-Datei. Die Temp-Datei
/// und ihre Sidecars werden bei Fehler wieder entfernt — die Live-DB wird dabei nicht
/// angefasst.
fn build_restored_temp(source: &Path, temp_path: &Path) -> Result<i64, String> {
    let result = (|temp_path: &Path| -> Result<i64, String> {
        {
            let src = Connection::open(source).map_err(to_err)?;
            let mut dest = Connection::open(temp_path).map_err(to_err)?;
            let backup = Backup::new(&src, &mut dest).map_err(to_err)?;
            backup
                .run_to_completion(BACKUP_PAGES_PER_STEP, BACKUP_PAUSE, None)
                .map_err(to_err)?;
        }
        // Fehlende Migrationen nachziehen (ältere Backups) — rusqlite aktiviert
        // PRAGMA foreign_keys automatisch; für Migrationen muss es AUS sein
        // (Table-Rebuild in 0010, sonst ON DELETE CASCADE auf students/exams/grades).
        let mut conn = Connection::open(temp_path).map_err(to_err)?;
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(to_err)?;
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .map_err(|e| format!("Migrationen der Backup-Datei fehlgeschlagen: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(to_err)?;
        // Abschließende Validierung der fertigen Temp-Datei.
        let check: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(to_err)?;
        if check != "ok" {
            return Err(format!(
                "Integritätsprüfung der wiederhergestellten Datenbank fehlgeschlagen ({check})."
            ));
        }
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(to_err)
    })(temp_path);
    if result.is_err() {
        // Temp-Datei samt Sidecars aufräumen; die Live-DB bleibt unberührt.
        remove_db_files(temp_path);
    }
    result
}

/// Austausch der Live-Datei per EINEM `rename` — ohne Move-Aside-Zwischenschritt, daher
/// kein Crash-Fenster, in dem der Live-Pfad fehlen könnte: Auf Linux ersetzt `rename(2)`
/// das Ziel atomar in einem Systemaufruf; auf Windows nutzt Rust-std `MoveFileExW` mit
/// `MOVEFILE_REPLACE_EXISTING` (std/src/sys/fs/windows.rs) — ebenfalls ein einzelner
/// Aufruf, der fehlschlägt, sobald ein Handle auf einer der Dateien offen ist (deshalb
/// müssen vor dem Aufruf alle Connections auf `live` und `temp` geschlossen sein).
/// Schlägt der Rename fehl, ist an beiden Hauptdateien atomar nichts passiert — nur die
/// zur Seite gelegten Live-Sidecars müssen zurückbewegt werden.
///
/// Sidecar-Dateien (`-journal`/`-wal`/`-shm`): Die der Temp-Datei werden vor dem Rename
/// entfernt (ihre Connection wurde sauber geschlossen, WAL ist damit checkpointed). Die
/// der Live-Datei werden vor dem Rename zur Seite gelegt (`<live>.restore-old<suffix>`),
/// damit nach dem Austausch keine Stale-Sidecars am Live-Pfad liegen; bei JEDEM Fehlschlag
/// ab dem ersten Sidecar-Eingriff werden sie zurückbewegt, bei Erfolg gelöscht.
fn exchange_files(live: &Path, temp: &Path) -> Result<(), String> {
    // 1) Temp-Sidecars entfernen (deren Connection wurde sauber geschlossen — WAL ist
    //    damit checkpointed; die Dateien gehören nicht zur ausgetauschten Live-DB).
    //    Noch kein Eingriff in die Live-Dateien — hier ist kein Rollback nötig.
    for suffix in SIDECAR_SUFFIXES {
        remove_file_if_exists(&sidecar_path(temp, suffix)).map_err(|e| {
            format!(
                "Temp-Sidecar {} kann nicht entfernt werden: {e}",
                sidecar_path(temp, suffix).display()
            )
        })?;
    }
    // 2) Ab hier wird in Live-Dateien eingegriffen: JEDER Fehler rollt die bereits zur
    //    Seite gelegten Live-Sidecars zurück. Live-Sidecars werden aside gelegt, damit
    //    nach dem Austausch keine Stale-Sidecars am Live-Pfad liegen (die Live-Connection
    //    ist zu diesem Zeitpunkt geschlossen; bei sauberem Close sind sie ohnehin
    //    checkpointed). 3) EIN einzelnes rename der Hauptdatei: temp an die Live-Stelle —
    //    Linux: rename(2) ersetzt atomar; Windows: MoveFileExW mit
    //    MOVEFILE_REPLACE_EXISTING (ein Aufruf). Schlägt es fehl, sind beide
    //    Hauptdateien atomar unverändert.
    let exchange = (|| -> Result<(), String> {
        for suffix in SIDECAR_SUFFIXES {
            let from = sidecar_path(live, suffix);
            if from.exists() {
                std::fs::rename(&from, sidecar_path(live, &format!(".restore-old{suffix}")))
                    .map_err(|e| {
                        format!(
                            "Sidecar-Datei {} kann nicht verschoben werden: {e}",
                            from.display()
                        )
                    })?;
            }
        }
        std::fs::rename(temp, live).map_err(|e| format!("Datenbank-Rename fehlgeschlagen: {e}"))
    })();
    match exchange {
        Ok(()) => {
            // Erfolg: abgelegte Live-Sidecars löschen.
            for suffix in SIDECAR_SUFFIXES {
                let _ =
                    remove_file_if_exists(&sidecar_path(live, &format!(".restore-old{suffix}")));
            }
            Ok(())
        }
        Err(e) => {
            let rollback = (|| -> Result<(), std::io::Error> {
                for suffix in SIDECAR_SUFFIXES {
                    let from = sidecar_path(live, &format!(".restore-old{suffix}"));
                    // Nur tatsächlich verschobene Dateien zurückbewegen (is_file, nicht
                    // exists — ein fremdes Verzeichnis am Ablagepfad darf nicht stören).
                    if from.is_file() {
                        std::fs::rename(&from, sidecar_path(live, suffix))?;
                    }
                }
                Ok(())
            })();
            if let Err(rb) = rollback {
                return Err(format!(
                    "Austausch der Datenbank fehlgeschlagen ({e}); Sidecar-Rollback ebenfalls \
                     fehlgeschlagen ({rb}) — abgelegte Sidecars liegen unter {}.restore-old*, \
                     das Sicherheits-Backup ist vorhanden.",
                    live.display()
                ));
            }
            Err(format!(
                "Austausch der Datenbank fehlgeschlagen ({e}) — die bisherige Datenbank ist unberührt."
            ))
        }
    }
}

// ---------- Commands ----------

/// Sichert die Live-DB per Backup API an `target_path` (vom Nutzer per Datei-Dialog
/// gewählt). Der Lock wird nur während des Backups gehalten.
#[tauri::command]
pub fn create_backup(
    state: State<'_, AppState>,
    target_path: String,
) -> Result<BackupResult, String> {
    let target = PathBuf::from(&target_path);
    let conn = lock_conn(&state)?;
    create_backup_impl(&conn, &state.db_path, &target)
}

fn create_backup_impl(
    conn: &Connection,
    db_path: &Path,
    target: &Path,
) -> Result<BackupResult, String> {
    // Schutz: Ziel darf nicht die Live-DB selbst sein (kanonischer Vergleich, soweit
    // die Datei existiert — ein nicht existierendes Ziel kann nicht die Live-DB sein).
    if let (Ok(t), Ok(d)) = (
        std::fs::canonicalize(target),
        std::fs::canonicalize(db_path),
    ) && t == d
    {
        return Err("Das Ziel darf nicht die aktive Datenbank selbst sein.".to_string());
    }
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Zielverzeichnis kann nicht angelegt werden: {e}"))?;
    }
    backup_conn_to(conn, target)?;
    Ok(BackupResult {
        path: target.to_string_lossy().into_owned(),
    })
}

/// Stellt die DB aus `source_path` wieder her — sicher (Review B3): Die Backup-Datei wird
/// validiert, ein Sicherheits-Backup der Live-DB angelegt, die wiederhergestellte Datenbank
/// vollständig in einer Temp-Datei im selben Verzeichnis aufgebaut, migriert und per
/// quick_check validiert. Erst danach wird per `rename` atomar ausgetauscht (mit Rollback
/// bei Fehler). Auf jedem Fehlerpfad bleibt die bisherige Live-DB erhalten; der Mutex
/// enthält nie eine leere In-Memory-Connection. Das Frontend lädt danach die App neu.
#[tauri::command]
pub fn restore_backup(
    state: State<'_, AppState>,
    source_path: String,
) -> Result<RestoreResult, String> {
    let source = PathBuf::from(&source_path);
    restore_impl(state.inner(), &source)
}

fn restore_impl(state: &AppState, source: &Path) -> Result<RestoreResult, String> {
    if !source.is_file() {
        return Err(format!("Quelldatei nicht gefunden: {}", source.display()));
    }
    // Restore der Live-DB auf sich selbst verbieten.
    let src_canon =
        std::fs::canonicalize(source).map_err(|e| format!("Quelldatei nicht lesbar: {e}"))?;
    let db_canon = std::fs::canonicalize(&state.db_path)
        .map_err(|e| format!("Aktive Datenbank nicht lesbar: {e}"))?;
    if src_canon == db_canon {
        return Err(
            "Die gewählte Datei ist die aktive Datenbank selbst — Restore abgebrochen.".to_string(),
        );
    }
    // Validierung der Quelldatei VOR jeglichem Eingriff in die Live-DB.
    let backup_version = validate_backup_file(source)?;

    let mut guard: MutexGuard<'_, Connection> = lock_conn(state)?;
    let dir = state
        .db_path
        .parent()
        .ok_or("Der DB-Pfad hat kein übergeordnetes Verzeichnis.")?
        .to_path_buf();
    // 1) Zwingend: Sicherheits-Backup der Live-DB ins App-Data-Dir (Backup API).
    let safety = unique_safety_path(&dir);
    backup_conn_to(&guard, &safety)?;
    // 2) Wiederhergestellte Datenbank VOLLSTÄNDIG in einer Temp-Datei im selben
    //    Verzeichnis aufbauen, migrieren und validieren. Fehler hier: Live-DB unberührt,
    //    die Guard hält weiterhin die Live-Connection.
    let temp = unique_prefixed_path(&dir, "classmate-restore-");
    build_restored_temp(source, &temp)?;
    // 3) Finaler Austausch. Alle Datei-Handles müssen dafür geschlossen sein — sonst
    //    schlägt `rename` auf Windows fehl (MoveFileExW mit offenem Handle). Die
    //    Live-Connection wird per mem::replace aus dem Mutex getauscht (Lock bleibt
    //    gehalten, kein zweites Lock → kein Deadlock); als Platzhalter dient eine
    //    READ-ONLY dateibasierte Connection auf das Sicherheits-Backup — niemals eine
    //    In-Memory-Connection, und selbst im unwahrscheinlichen Fall, dass das erneute
    //    Öffnen nach dem Austausch fehlschlägt, kann kein Codepfad über den Guard auf das
    //    Sicherheits-Backup schreiben.
    let placeholder =
        Connection::open_with_flags(&safety, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(to_err)?;
    let live_conn = std::mem::replace(&mut *guard, placeholder);
    drop(live_conn);
    match exchange_files(&state.db_path, &temp) {
        Ok(()) => {
            // 4) Neue Live-Datei öffnen, FK-Pragma setzen, in den Mutex hängen.
            let conn = Connection::open(&state.db_path).map_err(to_err)?;
            conn.execute_batch("PRAGMA foreign_keys = ON;")
                .map_err(to_err)?;
            let user_version: i64 = conn
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(to_err)?;
            *guard = conn;
            Ok(RestoreResult {
                source_path: source.to_string_lossy().into_owned(),
                safety_backup_path: safety.to_string_lossy().into_owned(),
                backup_user_version: backup_version,
                user_version,
            })
        }
        Err(e) => {
            // Der fehlgeschlagene rename hat atomar nichts verändert (Sidecars in
            // exchange_files zurückbewegt): Live-Datei liegt unberührt an ihrem Platz.
            // Temp-Datei aufräumen, Live-Connection neu öffnen und in den Mutex
            // hängen — der alte Zustand bleibt vollständig erhalten und benutzbar.
            remove_db_files(&temp);
            let conn = Connection::open(&state.db_path).map_err(to_err)?;
            conn.execute_batch("PRAGMA foreign_keys = ON;")
                .map_err(to_err)?;
            *guard = conn;
            Err(e)
        }
    }
}

/// Exportiert eine CSV-Datei je Tabelle (UTF-8 mit BOM, `;`-Trennzeichen) in
/// `target_dir`. Read-only.
#[tauri::command]
pub fn export_csv(
    state: State<'_, AppState>,
    target_dir: String,
) -> Result<CsvExportResult, String> {
    let dir = PathBuf::from(&target_dir);
    let conn = lock_conn(&state)?;
    export_csv_impl(&conn, &dir)
}

fn export_csv_impl(conn: &Connection, dir: &Path) -> Result<CsvExportResult, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Zielverzeichnis kann nicht angelegt werden: {e}"))?;
    let mut files = Vec::with_capacity(CSV_TABLES.len());
    for table in CSV_TABLES {
        // Spaltennamen in Schema-Reihenfolge (PRAGMA table_info).
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(to_err)?;
        let columns = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?;
        drop(stmt);

        let mut out = String::new();
        out.push('\u{FEFF}'); // UTF-8 BOM: Excel erkennt sonst die Umlaute nicht.
        out.push_str(
            &columns
                .iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        out.push_str("\r\n");

        let mut rows_stmt = conn
            .prepare(&format!("SELECT * FROM {table}"))
            .map_err(to_err)?;
        let ncols = columns.len();
        let mut rows = rows_stmt.query([]).map_err(to_err)?;
        while let Some(row) = rows.next().map_err(to_err)? {
            let mut line = Vec::with_capacity(ncols);
            for i in 0..ncols {
                line.push(csv_value(row.get_ref(i).map_err(to_err)?));
            }
            out.push_str(&line.join(";"));
            out.push_str("\r\n");
        }
        drop(rows);
        drop(rows_stmt);

        let path = dir.join(format!("{table}.csv"));
        std::fs::write(&path, out.into_bytes()).map_err(|e| {
            format!(
                "Datei {} kann nicht geschrieben werden: {e}",
                path.display()
            )
        })?;
        files.push(path.to_string_lossy().into_owned());
    }
    Ok(CsvExportResult {
        dir: dir.to_string_lossy().into_owned(),
        files,
    })
}

/// RFC-4180-Quoting: Feld enthält `;`/`"`/Zeilenumbruch → in Anführungszeichen, `"` verdoppelt.
fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Formatiert einen SQLite-Wert als CSV-Feld. REAL mit Dezimalkomma (de-DE Excel,
/// konsistent zum `;`-Trennzeichen); INTEGER roh; NULL leer; TEXT/BLOB quoting-gerecht.
fn csv_value(v: ValueRef<'_>) -> String {
    match v {
        ValueRef::Null => String::new(),
        ValueRef::Integer(i) => i.to_string(),
        ValueRef::Real(f) => format!("{f}").replace('.', ","),
        ValueRef::Text(s) => csv_field(&String::from_utf8_lossy(s)),
        ValueRef::Blob(b) => csv_field(&String::from_utf8_lossy(b)),
    }
}

/// Löscht ALLE Daten und spielt alle Migrationen von null ab (frisches Schema).
/// Sicherheit (analog Restore): VOR dem Löschen der Live-DB und der Sidecar-Dateien wird
/// zwingend ein Sicherheits-Backup der aktuellen DB im App-Data-Dir angelegt (Backup API).
/// Die Live-Connection wird per `mem::replace` geschlossen; als Platzhalter dient eine
/// READ-ONLY dateibasierte Connection auf das Sicherheits-Backup — auf keinem Fehlerpfad
/// landet eine leere In-Memory-Connection im Mutex und der Safety-Backup-Pfad bleibt
/// erhalten. Das Frontend lädt danach die App neu.
#[tauri::command]
pub fn reset_database(state: State<'_, AppState>) -> Result<(), String> {
    reset_impl(state.inner())
}

fn reset_impl(state: &AppState) -> Result<(), String> {
    let mut guard = lock_conn(state)?;
    let dir = state
        .db_path
        .parent()
        .ok_or("Der DB-Pfad hat kein übergeordnetes Verzeichnis.")?
        .to_path_buf();
    // 1) Zwingend: Sicherheits-Backup der Live-DB ins App-Data-Dir (Backup API), BEVOR
    //    die Live-DB gelöscht wird. Fehler hier: nichts verändert, der Guard hält
    //    weiterhin die Live-Connection.
    let safety = unique_safety_path(&dir);
    backup_conn_to(&guard, &safety)?;
    // 2) Live-Connection schließen (aus dem Mutex tauschen, Lock bleibt gehalten).
    //    Platzhalter: READ-ONLY dateibasierte Connection auf das Sicherheits-Backup —
    //    niemals eine In-Memory-Connection, damit auf keinem Fehlerpfad Schreibzugriffe
    //    in eine leere In-Memory-DB gehen können.
    let placeholder =
        Connection::open_with_flags(&safety, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(to_err)?;
    let old = std::mem::replace(&mut *guard, placeholder);
    drop(old);
    // 3) DB-Datei und Sidecar-Dateien entfernen, frische DB anlegen und alle Migrationen
    //    von null abspielen. Fehler hier: kein In-Memory-Platzhalter im Mutex lassen,
    //    sondern eine dateibasierte Connection auf die Live-Datei (bzw. die frische Datei)
    //    in den Mutex hängen — das Sicherheits-Backup bleibt unter `safety` erhalten.
    let result = (|| -> Result<Connection, String> {
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let p = sidecar_path(&state.db_path, suffix);
            if p.exists() {
                std::fs::remove_file(&p)
                    .map_err(|e| format!("Löschen von {} fehlgeschlagen: {e}", p.display()))?;
            }
        }
        let mut conn = Connection::open(&state.db_path).map_err(to_err)?;
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(to_err)?;
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .map_err(|e| format!("Migrationen beim Zurücksetzen fehlgeschlagen: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(to_err)?;
        Ok(conn)
    })();
    match result {
        Ok(conn) => {
            *guard = conn;
            Ok(())
        }
        Err(e) => {
            // Fehlerpfad: dateibasierte Connection auf die Live-Datei in den Mutex
            // hängen (bei fehlgeschlagenem Löschen ist das die alte DB, sonst die
            // frische Datei). Schlägt das erneute Öffnen fehl, bleibt der READ-ONLY-
            // Platzhalter auf dem Sicherheits-Backup im Mutex — nie eine leere
            // In-Memory-Connection.
            if let Ok(conn) = Connection::open(&state.db_path) {
                let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
                *guard = conn;
            }
            Err(e)
        }
    }
}

/// Vorschau einer gezielten Löschung (Zahlen aus der DB für den Bestätigungsdialog).
#[tauri::command]
pub fn deletion_preview(
    state: State<'_, AppState>,
    kind: String,
    id: i64,
) -> Result<DeletionPreview, String> {
    let conn = lock_conn(&state)?;
    deletion_preview_impl(&conn, &kind, id)
}

fn deletion_preview_impl(
    conn: &Connection,
    kind: &str,
    id: i64,
) -> Result<DeletionPreview, String> {
    let k = DeletionKind::parse(kind)?;
    let (label, students, exams, grades, tasks, points, in_use, blocked, block_reason) = match k {
        DeletionKind::Class => {
            let label: Option<String> = conn
                .query_row("SELECT name FROM classes WHERE id = ?1", params![id], |r| {
                    r.get(0)
                })
                .optional()
                .map_err(to_err)?;
            let label = label.ok_or_else(|| format!("Keine Klasse mit der ID {id} gefunden."))?;
            let students = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM students WHERE class_id = ?1",
                params![id],
            )?;
            let exams = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM exams WHERE class_id = ?1",
                params![id],
            )?;
            let grades = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM grades WHERE class_id = ?1",
                params![id],
            )?;
            let tasks = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM exam_tasks t JOIN exams e ON e.id = t.exam_id WHERE e.class_id = ?1",
                params![id],
            )?;
            let points = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM task_points p JOIN exam_tasks t ON t.id = p.task_id JOIN exams e ON e.id = t.exam_id WHERE e.class_id = ?1",
                params![id],
            )?;
            (
                label, students, exams, grades, tasks, points, 0, false, None,
            )
        }
        DeletionKind::Subject => {
            let label: Option<String> = conn
                .query_row(
                    "SELECT name FROM subjects WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(to_err)?;
            let label = label.ok_or_else(|| format!("Kein Fach mit der ID {id} gefunden."))?;
            // Migration 0010: solange KLASSEN das Fach verwenden (classes.subject_id
            // NOT NULL + FK), ist Löschen blockiert — eine Klasse ohne Fach ist unzulässig.
            let in_use_classes = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM classes WHERE subject_id = ?1",
                params![id],
            )?;
            let (blocked, block_reason) = if in_use_classes > 0 {
                (
                    true,
                    Some(format!(
                        "Fach wird noch von {in_use_classes} Klasse(n) verwendet — Löschen blockiert."
                    )),
                )
            } else {
                (false, None)
            };
            // Migration 0010/0011: Leistungen und Noten hängen an der Klasse — das Fach
            // wird über classes.subject_id aufgelöst (exams/grades haben keine Fach-Spalte mehr).
            let exams = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM exams e JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1",
                params![id],
            )?;
            let grades = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM grades g JOIN classes c ON c.id = g.class_id WHERE c.subject_id = ?1",
                params![id],
            )?;
            let tasks = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM exam_tasks t JOIN exams e ON e.id = t.exam_id JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1",
                params![id],
            )?;
            let points = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM task_points p JOIN exam_tasks t ON t.id = p.task_id JOIN exams e ON e.id = t.exam_id JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1",
                params![id],
            )?;
            (
                label,
                0,
                exams,
                grades,
                tasks,
                points,
                in_use_classes,
                blocked,
                block_reason,
            )
        }
        DeletionKind::GradingScheme => {
            let label: Option<String> = conn
                .query_row(
                    "SELECT name FROM grading_schemes WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(to_err)?;
            let label =
                label.ok_or_else(|| format!("Kein Notenschema mit der ID {id} gefunden."))?;
            let in_use = scalar_i64(
                conn,
                "SELECT COUNT(*) FROM classes WHERE grading_scheme_id = ?1",
                params![id],
            )?;
            let (blocked, block_reason) = if in_use > 0 {
                (
                    true,
                    Some(format!(
                        "Notenschema wird noch von {in_use} Klasse(n) verwendet — Löschen blockiert."
                    )),
                )
            } else {
                (false, None)
            };
            (label, 0, 0, 0, 0, 0, in_use, blocked, block_reason)
        }
    };
    // Betroffene Zeiteinträge: sie bleiben als Journal erhalten, verlieren beim Löschen
    // aber die Verknüpfung (class_id/subject_id/exam_id -> NULL, Migration 0023).
    let time_entries = match k {
        DeletionKind::Class => scalar_i64(
            conn,
            "SELECT COUNT(*) FROM time_entries
             WHERE class_id = ?1 OR exam_id IN (SELECT id FROM exams WHERE class_id = ?1)",
            params![id],
        )?,
        DeletionKind::Subject => scalar_i64(
            conn,
            "SELECT COUNT(*) FROM time_entries
             WHERE subject_id = ?1
                OR exam_id IN (SELECT e.id FROM exams e JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1)",
            params![id],
        )?,
        DeletionKind::GradingScheme => 0,
    };
    Ok(DeletionPreview {
        kind: k.as_str().to_string(),
        id,
        confirm_text: label.clone(),
        label,
        students,
        exams,
        grades,
        exam_tasks: tasks,
        task_points: points,
        time_entries,
        in_use_classes: in_use,
        blocked,
        block_reason,
    })
}

/// Gezielte Löschung einer Einheit (Danger Zone), transaktional (alles oder nichts).
/// Liefert die tatsächlich betroffenen Zahlen (DeletionPreview) zurück.
#[tauri::command]
pub fn delete_entity(
    state: State<'_, AppState>,
    kind: String,
    id: i64,
) -> Result<DeletionPreview, String> {
    let mut conn = lock_conn(&state)?;
    delete_entity_impl(&mut conn, &kind, id)
}

fn delete_entity_impl(
    conn: &mut Connection,
    kind: &str,
    id: i64,
) -> Result<DeletionPreview, String> {
    let k = DeletionKind::parse(kind)?;
    // Vorschau zuerst: Existenz prüfen, Blockade prüfen, Zahlen ermitteln.
    let preview = deletion_preview_impl(conn, kind, id)?;
    if preview.blocked {
        return Err(preview
            .block_reason
            .unwrap_or_else(|| "Löschung blockiert.".to_string()));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Explizite Child-DELETEs (Härtung — greifen auch ohne PRAGMA foreign_keys);
    // die ON-DELETE-CASCADE-FKs sind der Backstop.
    match k {
        DeletionKind::Class => {
            // Zeiteinträge bleiben als Journal erhalten: Verknüpfungen zu den Leistungen
            // dieser Klasse und zur Klasse selbst werden auf NULL gesetzt (0023 SET NULL).
            tx.execute(
                "UPDATE time_entries SET exam_id = NULL WHERE exam_id IN (SELECT id FROM exams WHERE class_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "UPDATE time_entries SET class_id = NULL WHERE class_id = ?1",
                params![id],
            )
            .map_err(to_err)?;
            // Klasse → Schüler, Leistungen, Noten, Aufgaben, Punkte (alles kaskadiert).
            tx.execute(
                "DELETE FROM task_points WHERE task_id IN (SELECT t.id FROM exam_tasks t JOIN exams e ON e.id = t.exam_id WHERE e.class_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "DELETE FROM exam_tasks WHERE exam_id IN (SELECT id FROM exams WHERE class_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute("DELETE FROM grades WHERE class_id = ?1", params![id])
                .map_err(to_err)?;
            tx.execute("DELETE FROM exams WHERE class_id = ?1", params![id])
                .map_err(to_err)?;
            tx.execute("DELETE FROM students WHERE class_id = ?1", params![id])
                .map_err(to_err)?;
            tx.execute("DELETE FROM classes WHERE id = ?1", params![id])
                .map_err(to_err)?;
        }
        DeletionKind::Subject => {
            // Fach → Leistungen/Noten der Klassen mit diesem Fach → deren Aufgaben/Punkte,
            // dann das Fach selbst. Ab Migration 0010/0011 läuft die Fach-Zuordnung über
            // classes.subject_id (exams/grades haben keine Fach-Spalte mehr); der Normal-Flow
            // blockiert in delete_subject, solange eine Klasse das Fach verwendet — hier wird
            // die Kaskade explizit über die Klasse ausgelöst.
            // Zeiteinträge bleiben als Journal erhalten: Verknüpfungen zu Leistungen der
            // betroffenen Klassen und zum Fach selbst werden auf NULL gesetzt (0023 SET NULL).
            tx.execute(
                "UPDATE time_entries SET exam_id = NULL WHERE exam_id IN (SELECT e.id FROM exams e JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "UPDATE time_entries SET subject_id = NULL WHERE subject_id = ?1",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "DELETE FROM task_points WHERE task_id IN (SELECT t.id FROM exam_tasks t JOIN exams e ON e.id = t.exam_id JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "DELETE FROM exam_tasks WHERE exam_id IN (SELECT e.id FROM exams e JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "DELETE FROM grades WHERE class_id IN (SELECT id FROM classes WHERE subject_id = ?1) OR exam_id IN (SELECT e.id FROM exams e JOIN classes c ON c.id = e.class_id WHERE c.subject_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute(
                "DELETE FROM exams WHERE class_id IN (SELECT id FROM classes WHERE subject_id = ?1)",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute("DELETE FROM subjects WHERE id = ?1", params![id])
                .map_err(to_err)?;
        }
        DeletionKind::GradingScheme => {
            // In-Use nochmal innerhalb der Transaktion prüfen (Race-sicher).
            let in_use: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM classes WHERE grading_scheme_id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .map_err(to_err)?;
            if in_use > 0 {
                return Err(format!(
                    "Notenschema kann nicht gelöscht werden: {in_use} Klasse(n) verwenden es noch."
                ));
            }
            tx.execute(
                "DELETE FROM grading_scheme_thresholds WHERE scheme_id = ?1",
                params![id],
            )
            .map_err(to_err)?;
            tx.execute("DELETE FROM grading_schemes WHERE id = ?1", params![id])
                .map_err(to_err)?;
        }
    }
    tx.commit().map_err(to_err)?;
    Ok(preview)
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;

    /// AppState mit dateibasierter DB in einem tempfile::TempDir; Migrations + FK an.
    fn file_backed_state(dir: &tempfile::TempDir) -> AppState {
        let db_path = dir.path().join("classmate.db");
        let mut conn = Connection::open(&db_path).unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        AppState {
            db: std::sync::Mutex::new(conn),
            db_path,
        }
    }

    /// Befüllt die DB: Klasse 10a (id 1) mit 2 Schülern, Fach Mathe (id 1), Leistung
    /// (id 1) mit Aufgabe (id 1) + Punktwert, KA-Note (id 1) und Einzelnote (id 2);
    /// außerdem Klasse 9b (id 2) und Fach Englisch (id 2) als unberührte Vergleichsdaten.
    fn seed(conn: &Connection) {
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Englisch')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1), (2, '9b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Jürgen', 'Müller')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (1, 1, 1, 'A; Teil 1', 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (id, task_id, student_id, points) VALUES (1, 1, 1, 36.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.5, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type, note)
             VALUES (2, 1, 2, NULL, 3.0, '2024-02-01', 1.0, 'heft', 'Zeile\nmit Umbruch')",
            [],
        )
        .unwrap();
        // Vergleichsdaten in Klasse 2 / Fach 2.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind) VALUES (2, 2, '2024-03-01', 'Test')",
            [],
        )
        .unwrap();
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    fn fk_violations(conn: &Connection) -> i64 {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let rows = stmt.query_map([], |_| Ok(())).unwrap();
        rows.count() as i64
    }

    /// Dateipfad der Haupt-Datenbank einer Connection (leer bei In-Memory-DB).
    fn main_db_file(conn: &Connection) -> String {
        let mut stmt = conn.prepare("PRAGMA database_list").unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .unwrap();
        let mut file = String::new();
        for row in rows {
            let (name, f) = row.unwrap();
            if name == "main" {
                file = f;
            }
        }
        file
    }

    /// Datei- oder Verzeichnisnamen im `dir`, die Restore-Artefakte sind
    /// (`classmate-restore-` Temp-Datei, `.restore-old` seit Seite gelegte Sidecars).
    fn restore_artifacts(dir: &Path) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| {
                        let n = n.to_string_lossy();
                        n.starts_with("classmate-restore-") || n.contains(".restore-old")
                    })
                    .unwrap_or(false)
            })
            .collect()
    }

    /// Prüft nach einem Fehlerpfad: Live-Daten lesbar, Connection dateibasiert auf die
    /// Live-DB (nie In-Memory), subsequent Schreibzugriffe funktionieren.
    fn assert_live_db_intact_and_writable(state: &AppState, classes: i64, grades: i64) {
        let conn = state.db.lock().unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), classes);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), grades);
        assert_eq!(
            main_db_file(&conn),
            state.db_path.to_string_lossy(),
            "Connection darf keine In-Memory-Connection sein"
        );
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (99, 'Schreibtest', 1)",
            [],
        )
        .unwrap();
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM classes WHERE id = 99"),
            1
        );
        assert_eq!(fk_violations(&conn), 0);
    }

    #[test]
    fn backup_roundtrip_restores_exact_content_and_writes_safety_backup() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }

        // Backup an einen Zielpfad erstellen.
        let backup_path = dir.path().join("classmate-backup-2026-11-29.sqlite");
        let res = {
            let conn = state.db.lock().unwrap();
            create_backup_impl(&conn, &state.db_path, &backup_path)
        }
        .unwrap();
        assert_eq!(res.path, backup_path.to_string_lossy());
        assert!(backup_path.is_file());
        // Backup-Datei enthält exakt die Live-Daten.
        let b = Connection::open(&backup_path).unwrap();
        assert_eq!(count(&b, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&b, "SELECT COUNT(*) FROM grades"), 2);
        let name: String = b
            .query_row("SELECT last_name FROM students WHERE id = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(name, "Müller");
        drop(b);

        // Live-DB verändern: zusätzliche Klasse + Note löschen.
        {
            let conn = state.db.lock().unwrap();
            conn.execute(
                "INSERT INTO classes (id, name, subject_id) VALUES (3, '8c', 1)",
                [],
            )
            .unwrap();
            conn.execute("DELETE FROM grades WHERE id = 1", []).unwrap();
        }

        // Restore aus dem Backup.
        let res = restore_impl(&state, &backup_path).unwrap();
        assert_eq!(res.backup_user_version, 24);
        assert_eq!(res.user_version, 24);
        // Sicherheits-Backup wurde im App-Data-Dir (hier: TempDir) angelegt.
        let safety = PathBuf::from(&res.safety_backup_path);
        assert!(safety.is_file());
        assert_eq!(safety.parent().unwrap(), dir.path());
        assert!(
            safety
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("classmate-safety-")
        );
        // Inhalt der Sicherheitskopie = Stand VOR dem Restore (3 Klassen, 1 Note).
        let s = Connection::open(&safety).unwrap();
        assert_eq!(count(&s, "SELECT COUNT(*) FROM classes"), 3);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM grades"), 1);
        drop(s);

        // Live-DB hat wieder den Backup-Stand (2 Klassen, 2 Noten, Note 1 da).
        let conn = state.db.lock().unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades WHERE id = 1"), 1);
        // Neue Connection hat FK-Pragma aktiv.
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        assert_eq!(fk_violations(&conn), 0);
        // Connection ist dateibasiert auf die Live-DB — keine In-Memory-Connection.
        assert_eq!(main_db_file(&conn), state.db_path.to_string_lossy());
        drop(conn);
        // Subsequent Schreibzugriff auf die wiederhergestellte DB funktioniert.
        let conn = state.db.lock().unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (7, '7x', 1)",
            [],
        )
        .unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes WHERE id = 7"), 1);
        assert_eq!(fk_violations(&conn), 0);
        drop(conn);
        // Kein Temp-/Old-Artefakt bleibt nach erfolgreichem Restore liegen.
        assert!(restore_artifacts(dir.path()).is_empty());
    }

    /// create_backup-Command-Wrapper: Ziel == Live-DB wird abgelehnt.
    #[test]
    fn create_backup_rejects_live_db_as_target() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let db_path = state.db_path.clone();
        let conn = state.db.lock().unwrap();
        let err = create_backup_impl(&conn, &db_path, &db_path).unwrap_err();
        assert!(err.contains("aktive Datenbank"), "Meldung: {err}");
    }

    #[test]
    fn restore_rejects_non_sqlite_file_and_leaves_live_db_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }
        let bogus = dir.path().join("not-a-db.sqlite");
        std::fs::write(&bogus, b"das ist keine datenbank").unwrap();

        let err = restore_impl(&state, &bogus).unwrap_err();
        assert!(
            err.contains("keine gültige SQLite") || err.contains("keine ClassMate"),
            "unerwartete Meldung: {err}"
        );
        // Live-DB unversehrt.
        let conn = state.db.lock().unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 2);
    }

    #[test]
    fn restore_rejects_sqlite_file_without_classmate_tables() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let foreign = dir.path().join("other.sqlite");
        let c = Connection::open(&foreign).unwrap();
        c.execute("CREATE TABLE unrelated (id INTEGER PRIMARY KEY)", [])
            .unwrap();
        drop(c);

        let err = restore_impl(&state, &foreign).unwrap_err();
        assert!(err.contains("keine ClassMate-Datenbank"), "Meldung: {err}");
        // Live-DB unversehrt (leer, aber geöffnet und funktionsfähig).
        let conn = state.db.lock().unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 0);
    }

    #[test]
    fn restore_rejects_live_db_as_source() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let db_path = state.db_path.clone();
        let err = restore_impl(&state, &db_path).unwrap_err();
        assert!(err.contains("aktive Datenbank selbst"), "Meldung: {err}");
    }

    /// Ungültige/beschädigte Backup-Datei: Restore wird vor dem Sicherheits-Backup abgelehnt,
    /// die Live-DB bleibt lesbar und schreibbar, die Connection ist dateibasiert (nie
    /// In-Memory) und es bleiben keine Temp-Artefakte liegen.
    #[test]
    fn restore_rejects_corrupt_backup_and_keeps_live_db_intact() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }
        let bogus = dir.path().join("corrupt-backup.sqlite");
        std::fs::write(&bogus, b"das ist keine datenbank").unwrap();

        let err = restore_impl(&state, &bogus).unwrap_err();
        assert!(
            err.contains("keine gültige SQLite") || err.contains("keine ClassMate"),
            "unerwartete Meldung: {err}"
        );
        // Validierung schlägt fehl, BEVOR das Sicherheits-Backup angelegt wird.
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .collect();
        assert!(
            !names.iter().any(|n| n.starts_with("classmate-safety-")),
            "kein Sicherheits-Backup bei abgelehnter Datei: {names:?}"
        );
        assert!(restore_artifacts(dir.path()).is_empty());
        assert_live_db_intact_and_writable(&state, 2, 2);
    }

    /// Fehler NACH dem Sicherheits-Backup, aber VOR dem finalen Austausch (deterministisch:
    /// Backup validiert, aber Migration 0003 scheitert an bereits vorhandener Spalte
    /// exams.max_points): Sicherheits-Backup muss existieren, Live-DB vollständig erhalten,
    /// lesbar und schreibbar, Connection dateibasiert, keine Temp-Artefakte.
    #[test]
    fn restore_failing_migration_after_safety_backup_keeps_live_db_intact() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }

        // "Alte" Backup-Datei auf Stand 0001, aber mit manuell vorgezogener Spalte
        // exams.max_points — Migration 0003 (ALTER TABLE exams ADD COLUMN max_points)
        // schlägt deterministisch mit „duplicate column name" fehl.
        let old_path = dir.path().join("broken-old-backup.sqlite");
        {
            let mut old = Connection::open(&old_path).unwrap();
            rusqlite_migration::Migrations::from_slice(&crate::migrations::MIGRATIONS[..1])
                .to_latest(&mut old)
                .unwrap();
            old.execute_batch("ALTER TABLE exams ADD COLUMN max_points REAL;")
                .unwrap();
        }

        let err = restore_impl(&state, &old_path).unwrap_err();
        assert!(err.contains("Migrationen"), "unerwartete Meldung: {err}");

        // Sicherheits-Backup wurde vor dem Fehler angelegt und liegt im App-Data-Dir.
        let safety: Vec<PathBuf> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("classmate-safety-"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(safety.len(), 1, "genau ein Sicherheits-Backup erwartet");
        let s = Connection::open(&safety[0]).unwrap();
        assert_eq!(count(&s, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM grades"), 2);
        drop(s);

        // Keine Temp-/Old-Artefakte; Live-DB unberührt, lesbar, schreibbar, dateibasiert.
        assert!(restore_artifacts(dir.path()).is_empty());
        assert_live_db_intact_and_writable(&state, 2, 2);
    }

    /// Fehler IM finalen Austausch (deterministisch: Temp-Datei fehlt, der einzige
    /// rename schlägt fehl): atomar ist nichts passiert — Live-Datei und Sidecar liegen
    /// unberührt an ihrem Platz, die abgelegten Sidecars werden zurückbewegt, keine
    /// Artefakte bleiben liegen. Hinweis: Das ist ein Fehler-Return, kein Crash-Test —
    /// das Crash-Verhalten des einzelnen rename(2)/MoveFileExW ist plattformseitig atomar
    /// und auf Windows nur manuell testbar (siehe Freigabebericht).
    #[test]
    fn exchange_files_failure_leaves_live_untouched_and_restores_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("classmate.db");
        {
            let mut c = Connection::open(&live).unwrap();
            crate::migrations::migrations().to_latest(&mut c).unwrap();
            c.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
                .unwrap();
        }
        // Sidecar-Datei simulieren (z. B. -wal eines unsauberen Abschlusses).
        std::fs::write(dir.path().join("classmate.db-wal"), b"sidecar").unwrap();

        let temp = dir.path().join("classmate-restore-missing.sqlite"); // existiert nicht
        let err = exchange_files(&live, &temp).unwrap_err();
        assert!(err.contains("unberührt"), "Meldung: {err}");

        // Live-Datei und Sidecar liegen unberührt an ihrem Platz (Sidecar zurückgerollt).
        assert!(live.is_file());
        assert!(dir.path().join("classmate.db-wal").is_file());
        assert!(restore_artifacts(dir.path()).is_empty());
        let c = Connection::open(&live).unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM subjects"), 1);
    }

    /// Fehler beim Sidecar-Aside NACH bereits verschobenem Sidecar (deterministisch:
    /// Ziel `classmate.db.restore-old-wal` ist ein Verzeichnis, daher schlägt der Rename
    /// von `classmate.db-wal` fehl, nachdem `classmate.db-journal` bereits verschoben
    /// wurde): alle Sidecars werden zurückgerollt, Hauptdateien und Inhalt unberührt.
    #[test]
    fn exchange_files_rolls_back_sidecars_when_a_later_sidecar_move_fails() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("classmate.db");
        {
            let mut c = Connection::open(&live).unwrap();
            crate::migrations::migrations().to_latest(&mut c).unwrap();
            c.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
                .unwrap();
        }
        std::fs::write(dir.path().join("classmate.db-journal"), b"journal").unwrap();
        std::fs::write(dir.path().join("classmate.db-wal"), b"wal").unwrap();
        // Verzeichnis am Ziel des -wal-Aside → rename(file → dir) schlägt fehl.
        std::fs::create_dir(dir.path().join("classmate.db.restore-old-wal")).unwrap();
        // Gültige Temp-Datei, damit der Fehler wirklich im Sidecar-Aside passiert.
        let backup_src = dir.path().join("source.sqlite");
        {
            let mut c = Connection::open(&backup_src).unwrap();
            crate::migrations::migrations().to_latest(&mut c).unwrap();
        }
        let temp = dir.path().join("classmate-restore-x.sqlite");
        build_restored_temp(&backup_src, &temp).unwrap();

        let err = exchange_files(&live, &temp).unwrap_err();
        assert!(err.contains("unberührt"), "Meldung: {err}");

        // Alle Sidecars zurückgerollt, Temp-Datei unberührt, Live-Inhalt erhalten.
        assert!(dir.path().join("classmate.db-journal").is_file());
        assert!(dir.path().join("classmate.db-wal").is_file());
        assert!(temp.is_file());
        assert!(live.is_file());
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".restore-old") && !n.ends_with("-wal"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "Sidecar-Rollback-Leftover: {leftovers:?}"
        );
        let c = Connection::open(&live).unwrap();
        assert_eq!(count(&c, "SELECT COUNT(*) FROM subjects"), 1);
    }

    /// Erfolgreicher Austausch: EIN rename ersetzt die Live-Datei (auf Linux atomar via
    /// rename(2)); danach hat die Live-Stelle den Temp-Inhalt, die Temp-Datei ist weg und
    /// keine Sidecar-Artefakte bleiben liegen.
    #[test]
    fn exchange_files_replaces_live_db_with_temp_content() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("classmate.db");
        {
            let mut c = Connection::open(&live).unwrap();
            crate::migrations::migrations().to_latest(&mut c).unwrap();
            c.execute("INSERT INTO subjects (id, name) VALUES (1, 'Alt')", [])
                .unwrap();
        }
        // Temp-Datei mit anderem Inhalt (vollständig aufgebaut, Connection geschlossen).
        let backup_src = dir.path().join("source.sqlite");
        {
            let mut c = Connection::open(&backup_src).unwrap();
            crate::migrations::migrations().to_latest(&mut c).unwrap();
            c.execute("INSERT INTO subjects (id, name) VALUES (1, 'Neu')", [])
                .unwrap();
        }
        let temp = dir.path().join("classmate-restore-x.sqlite");
        build_restored_temp(&backup_src, &temp).unwrap();

        exchange_files(&live, &temp).unwrap();

        assert!(!temp.exists());
        assert!(restore_artifacts(dir.path()).is_empty());
        let c = Connection::open(&live).unwrap();
        let name: String = c
            .query_row("SELECT name FROM subjects WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Neu");
    }

    /// build_restored_temp räumt bei Fehler die Temp-Datei samt Sidecars wieder auf.
    #[test]
    fn build_restored_temp_failure_cleans_up_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let garbage = dir.path().join("garbage.sqlite");
        std::fs::write(&garbage, b"kaputt").unwrap();
        let temp = dir.path().join("classmate-restore-t.sqlite");
        let err = build_restored_temp(&garbage, &temp).unwrap_err();
        assert!(!err.is_empty());
        assert!(!temp.exists());
        assert!(restore_artifacts(dir.path()).is_empty());
    }

    /// Ältere Backup-DB (nur Baseline, user_version = 1): Restore zieht alle fehlenden
    /// Migrationen automatisch nach, Daten bleiben erhalten.
    #[test]
    fn restore_catches_up_older_backup_via_migrations() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);

        // "Alte" Backup-DB: nur Migration 0001 anwenden, Daten einfügen.
        let old_path = dir.path().join("old-backup.sqlite");
        {
            let mut old = Connection::open(&old_path).unwrap();
            rusqlite_migration::Migrations::from_slice(&crate::migrations::MIGRATIONS[..1])
                .to_latest(&mut old)
                .unwrap();
            old.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            old.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
                .unwrap();
            old.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
                .unwrap();
            old.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
                 VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0)",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
                 VALUES (1, 1, 1, 1, 1, 2.5, '2024-01-10')",
                [],
            )
            .unwrap();
            let v: i64 = old
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(v, 1);
        }

        let res = restore_impl(&state, &old_path).unwrap();
        assert_eq!(res.backup_user_version, 1);
        assert_eq!(res.user_version, 24);

        let conn = state.db.lock().unwrap();
        // Daten erhalten …
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 1);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 1);
        let (name, value): (String, f64) = conn
            .query_row("SELECT c.name, g.value FROM grades g JOIN classes c ON c.id = g.class_id WHERE g.id = 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(name, "10a");
        assert_eq!(value, 2.5);
        // … und das Schema ist auf aktuellem Stand (neue Tabellen existieren, Defaults gesetzt).
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grading_schemes"), 3);
        let scheme_id: i64 = conn
            .query_row(
                "SELECT grading_scheme_id FROM classes WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(scheme_id, 1);
        assert_eq!(fk_violations(&conn), 0);
    }

    /// Backup-DB auf Stand 0010 (user_version = 10, Legacy-Spalten exams/grades.subject_id
    /// noch vorhanden): Restore zieht die Migrationen 0011 bis 0013 nach — user_version = 13,
    /// die Legacy-Spalten sind weg (PRAGMA table_info) und exam_kinds ist geseeded,
    /// Daten bleiben erhalten.
    #[test]
    fn restore_of_0010_backup_migrates_to_latest_and_drops_legacy_subject_columns() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);

        // "Altes" Backup auf Stand 0010: Migrationen bis 0010 anwenden, Daten mit
        // Legacy-subject_id einfügen.
        let old_path = dir.path().join("backup-v10.sqlite");
        {
            let mut old = Connection::open(&old_path).unwrap();
            conn_foreign_keys_off(&mut old);
            rusqlite_migration::Migrations::from_slice(&crate::migrations::MIGRATIONS[..10])
                .to_latest(&mut old)
                .unwrap();
            old.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            old.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
                .unwrap();
            old.execute(
                "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
                 VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0)",
                [],
            )
            .unwrap();
            old.execute(
                "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
                 VALUES (1, 1, 1, 1, 1, 2.5, '2024-01-10')",
                [],
            )
            .unwrap();
            let v: i64 = old
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(v, 10);
        }

        let res = restore_impl(&state, &old_path).unwrap();
        assert_eq!(res.backup_user_version, 10);
        assert_eq!(res.user_version, 24);

        let conn = state.db.lock().unwrap();
        // Migrationen 0011/0012 wurden nachgezogen: Legacy-Spalten weg, exam_kinds geseeded.
        assert!(!column_exists(&conn, "exams", "subject_id"));
        assert!(!column_exists(&conn, "grades", "subject_id"));
        assert!(column_exists(&conn, "classes", "subject_id"));
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 1);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exams"), 1);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(grade_value, 2.5);
        assert_eq!(fk_violations(&conn), 0);
    }

    /// true, wenn die Spalte in PRAGMA table_info des Tables geführt wird.
    fn column_exists(conn: &Connection, table: &str, column: &str) -> bool {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .any(|name| name.unwrap() == column)
    }

    /// Wie lib.rs/backup.rs vor Migrationen: PRAGMA foreign_keys = OFF (Table-Rebuild in
    /// 0010 würde sonst per ON DELETE CASCADE die Child-Zeilen löschen).
    fn conn_foreign_keys_off(conn: &mut Connection) {
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
    }

    #[test]
    fn reset_database_wipes_everything_and_remigrates_from_null() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }
        reset_impl(&state).unwrap();

        let conn = state.db.lock().unwrap();
        // Alle Nutzdaten weg …
        for table in CSV_TABLES {
            assert_eq!(
                count(&conn, &format!("SELECT COUNT(*) FROM {table}")),
                0,
                "Tabelle {table}"
            );
        }
        // … aber frisches Schema inkl. Seed-Schemata und FK-Pragma aktiv.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grading_schemes"), 3);
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, 24);
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        // Schema gültig (quick_check) und Connection dateibasiert auf die Live-DB —
        // keine In-Memory-Connection im Mutex.
        let check: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        assert_eq!(main_db_file(&conn), state.db_path.to_string_lossy());
        assert_ne!(main_db_file(&conn), "");
        // DB ist weiter benutzbar: neues Fach + neue Klasse anlegbar.
        drop(conn);
        let conn = state.db.lock().unwrap();
        conn.execute("INSERT INTO subjects (name) VALUES ('Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (name, subject_id) VALUES ('neu', 1)",
            [],
        )
        .unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 1);
    }

    /// Reset legt VOR dem Löschen zwingend ein Sicherheits-Backup im App-Data-Dir an,
    /// das die ALTEN Daten enthält (2 Klassen, 2 Noten, Schüler „Müller“); danach ist
    /// die Live-DB neu initialisiert, schema-gültig, dateibasiert und schreibbar — der
    /// Mutex enthält keine In-Memory-Connection.
    #[test]
    fn reset_database_creates_safety_backup_with_old_data_and_stays_file_backed() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }

        reset_impl(&state).unwrap();

        // Genau ein Sicherheits-Backup im App-Data-Dir (hier: TempDir), mit den alten Daten.
        let safety: Vec<PathBuf> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().starts_with("classmate-safety-"))
                    .unwrap_or(false)
            })
            .collect();
        assert_eq!(safety.len(), 1, "genau ein Sicherheits-Backup erwartet");
        let s = Connection::open(&safety[0]).unwrap();
        assert_eq!(count(&s, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM grades"), 2);
        assert_eq!(count(&s, "SELECT COUNT(*) FROM students"), 2);
        let name: String = s
            .query_row("SELECT last_name FROM students WHERE id = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(name, "Müller");
        let check: String = s.query_row("PRAGMA quick_check", [], |r| r.get(0)).unwrap();
        assert_eq!(check, "ok");
        drop(s);

        // Live-DB nach dem Reset: neu initialisiert, schema-gültig, dateibasiert, schreibbar.
        let conn = state.db.lock().unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 0);
        let check: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        let v: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, 24);
        assert_eq!(
            main_db_file(&conn),
            state.db_path.to_string_lossy(),
            "Connection darf keine In-Memory-Connection sein"
        );
        assert_ne!(main_db_file(&conn), "");
        // Schreibzugriff auf die neu initialisierte dateibasierte DB funktioniert.
        conn.execute("INSERT INTO subjects (name) VALUES ('Sport')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (name, subject_id) VALUES ('frisch', 1)",
            [],
        )
        .unwrap();
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 1);
        assert_eq!(fk_violations(&conn), 0);
    }

    #[test]
    fn delete_entity_class_cascades_students_exams_grades_and_leaves_no_orphans() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);

        let preview = delete_entity_impl(&mut conn, "class", 1).unwrap();
        assert_eq!(preview.label, "10a");
        assert_eq!(preview.confirm_text, "10a");
        assert_eq!(preview.students, 2);
        assert_eq!(preview.exams, 1);
        assert_eq!(preview.grades, 2);
        assert_eq!(preview.exam_tasks, 1);
        assert_eq!(preview.task_points, 1);
        assert!(!preview.blocked);

        // Klasse 1 samt aller Abhängigkeiten weg, Klasse 2/Fach 2 unberührt.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes WHERE id = 1"), 0);
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM students WHERE class_id = 1"),
            0
        );
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM exams WHERE class_id = 1"),
            0
        );
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM grades WHERE class_id = 1"),
            0
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exam_tasks"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM task_points"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes WHERE id = 2"), 1);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exams WHERE id = 2"), 1);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM subjects"), 2);
        assert_eq!(fk_violations(&conn), 0);
    }

    /// Härtung: Auch OHNE PRAGMA foreign_keys bleiben nach dem Löschen keine Waisen
    /// (explizite Child-DELETEs in der Transaktion).
    #[test]
    fn delete_entity_class_cleans_children_even_without_foreign_keys_pragma() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();

        delete_entity_impl(&mut conn, "class", 1).unwrap();

        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exam_tasks"), 0);
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM task_points p WHERE NOT EXISTS (SELECT 1 FROM exam_tasks t WHERE t.id = p.task_id)"
            ),
            0
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM students"), 0);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exams"), 1); // nur noch Fach-2-Leistung
    }

    #[test]
    fn delete_entity_subject_blocked_while_a_class_uses_it() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);

        // Fach 1 (Mathe) wird von Klasse 1 verwendet -> Löschen blockiert (Migration 0010:
        // classes.subject_id NOT NULL, eine Klasse ohne Fach ist unzulässig).
        let preview = deletion_preview_impl(&conn, "subject", 1).unwrap();
        assert_eq!(preview.label, "Mathe");
        assert_eq!(preview.exams, 1);
        assert_eq!(preview.grades, 2); // KA-Note + Einzelnote
        assert_eq!(preview.exam_tasks, 1);
        assert_eq!(preview.task_points, 1);
        assert!(preview.blocked);
        assert_eq!(preview.in_use_classes, 1);
        assert!(
            preview
                .block_reason
                .as_deref()
                .unwrap()
                .contains("blockiert")
        );
        let err = delete_entity_impl(&mut conn, "subject", 1).unwrap_err();
        assert!(err.contains("Löschen blockiert"), "Meldung: {err}");
        // Nichts gelöscht.
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM subjects WHERE id = 1"),
            1
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exams"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 2);
        assert_eq!(fk_violations(&conn), 0);
    }

    #[test]
    fn delete_entity_subject_deletes_when_no_class_uses_it() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);
        // Fach 3 ohne Klasse anlegen (z. B. übrig geblieben) -> löschbar.
        conn.execute("INSERT INTO subjects (id, name) VALUES (3, 'Sport')", [])
            .unwrap();

        let preview = deletion_preview_impl(&conn, "subject", 3).unwrap();
        assert_eq!(preview.label, "Sport");
        assert!(!preview.blocked);
        assert_eq!(preview.in_use_classes, 0);
        delete_entity_impl(&mut conn, "subject", 3).unwrap();
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM subjects WHERE id = 3"),
            0
        );
        // Übrige Daten unberührt.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM subjects"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM exams"), 2);
        assert_eq!(fk_violations(&conn), 0);
    }

    /// B1: deletion_preview zählt die betroffenen Zeiteinträge (class_id/subject_id direkt
    /// oder exam_id über die Leistungen der Einheit) — sie bleiben beim Löschen als
    /// Journal erhalten und verlieren nur die Verknüpfung.
    #[test]
    fn deletion_preview_counts_affected_time_entries() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let conn = state.db.lock().unwrap();
        seed(&conn);
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id)
             VALUES (2, '2024-01-11', 30, 6, 1)",
            [],
        )
        .unwrap();
        // Fach 2 (Klasse 2) direkt verknüpft + über Leistung 2 der Klasse 2.
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, subject_id)
             VALUES (3, '2024-03-01', 60, 2, 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, exam_id)
             VALUES (4, '2024-03-02', 20, 5, 2)",
            [],
        )
        .unwrap();

        // Klasse 1: Einträge 1 (class_id UND exam_id der Klasse) und 2 -> 2 betroffene.
        let preview = deletion_preview_impl(&conn, "class", 1).unwrap();
        assert_eq!(preview.time_entries, 2);
        // Fach 2: Einträge 3 (subject_id) und 4 (exam_id über Klasse 2) -> 2 betroffene.
        let preview = deletion_preview_impl(&conn, "subject", 2).unwrap();
        assert_eq!(preview.time_entries, 2);
        // Notenschema: keine Zeiteinträge betroffen.
        let preview = deletion_preview_impl(&conn, "grading_scheme", 1).unwrap();
        assert_eq!(preview.time_entries, 0);
    }

    /// B1: delete_entity_impl("class") erhält Zeiteinträge als Journal — class_id/exam_id
    /// werden NULL, kein FK-Fehler, keine FK-Verletzungen.
    #[test]
    fn delete_entity_class_keeps_time_entries_and_nulls_references() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, subject_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1, 1), (2, '2024-01-11', 30, 6, 1, NULL, NULL)",
            [],
        )
        .unwrap();

        let preview = delete_entity_impl(&mut conn, "class", 1).unwrap();
        assert_eq!(preview.time_entries, 2);

        assert_eq!(count(&conn, "SELECT COUNT(*) FROM classes WHERE id = 1"), 0);
        // Zeiteinträge erhalten, Verknüpfungen zur Klasse/Leistung NULL, Fach-Link bleibt.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM time_entries"), 2);
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM time_entries WHERE class_id IS NULL AND exam_id IS NULL"
            ),
            2
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM time_entries WHERE subject_id = 1"
            ),
            1
        );
        assert_eq!(fk_violations(&conn), 0);
    }

    /// B1: delete_entity_impl("subject") erhält Zeiteinträge — subject_id wird NULL.
    #[test]
    fn delete_entity_subject_keeps_time_entries_and_nulls_reference() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);
        conn.execute("INSERT INTO subjects (id, name) VALUES (3, 'Sport')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, subject_id)
             VALUES (1, '2024-01-10', 45, 1, 3)",
            [],
        )
        .unwrap();

        let preview = deletion_preview_impl(&conn, "subject", 3).unwrap();
        assert_eq!(preview.time_entries, 1);
        delete_entity_impl(&mut conn, "subject", 3).unwrap();

        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM subjects WHERE id = 3"),
            0
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM time_entries"), 1);
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM time_entries WHERE subject_id IS NULL"
            ),
            1
        );
        assert_eq!(fk_violations(&conn), 0);
    }

    #[test]
    fn delete_entity_grading_scheme_blocked_while_in_use_and_deletes_when_free() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        seed(&conn);

        // Schema 1 wird von Klasse 1 verwendet → blockiert.
        let preview = deletion_preview_impl(&conn, "grading_scheme", 1).unwrap();
        assert!(preview.blocked);
        // Beide Klassen (10a, 9b) haben das Default-Schema 1.
        assert_eq!(preview.in_use_classes, 2);
        let err = delete_entity_impl(&mut conn, "grading_scheme", 1).unwrap_err();
        assert!(err.contains("Löschen blockiert"), "Meldung: {err}");
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM grading_schemes WHERE id = 1"),
            1
        );

        // Eigenes, unbenutztes Schema anlegen und löschen.
        conn.execute(
            "INSERT INTO grading_schemes (id, name, kind, min_value, max_value, step, rounding_mode)
             VALUES (4, 'Test-Schema', 'grade', 1.0, 6.0, 1.0, 'none')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent) VALUES (4, 1.0, 90.0)",
            [],
        )
        .unwrap();
        let preview = delete_entity_impl(&mut conn, "grading_scheme", 4).unwrap();
        assert_eq!(preview.label, "Test-Schema");
        assert!(!preview.blocked);
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM grading_schemes WHERE id = 4"),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM grading_scheme_thresholds WHERE scheme_id = 4"
            ),
            0
        );
        // Seed-Schemata unberührt.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grading_schemes"), 3);
    }

    #[test]
    fn delete_entity_rejects_unknown_kind_and_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let mut conn = state.db.lock().unwrap();
        let err = delete_entity_impl(&mut conn, "student", 1).unwrap_err();
        assert!(err.contains("Unbekannte Einheit"), "Meldung: {err}");
        let err = delete_entity_impl(&mut conn, "class", 999).unwrap_err();
        assert!(
            err.contains("Keine Klasse mit der ID 999"),
            "Meldung: {err}"
        );
    }

    /// Schüler-Löschen nimmt Noten kaskadierend mit (grades.student_id ON DELETE
    /// CASCADE aus der Baseline — keine Migration nötig); hier als Kaskaden-Prüfung.
    #[test]
    fn deleting_student_cascades_grades_and_task_points() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let conn = state.db.lock().unwrap();
        seed(&conn);
        conn.execute("DELETE FROM students WHERE id = 1", [])
            .unwrap();
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM grades WHERE student_id = 1"),
            0
        );
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM task_points WHERE student_id = 1"
            ),
            0
        );
        // Einzelnote des anderen Schülers bleibt.
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), 1);
        assert_eq!(fk_violations(&conn), 0);
    }

    #[test]
    fn export_csv_writes_bom_semicolon_umlauts_decimal_comma_and_quoting() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let out_dir = dir.path().join("csv-export");
        {
            let conn = state.db.lock().unwrap();
            seed(&conn);
        }
        let res = {
            let conn = state.db.lock().unwrap();
            export_csv_impl(&conn, &out_dir)
        }
        .unwrap();
        assert_eq!(res.files.len(), CSV_TABLES.len());
        for f in &res.files {
            assert!(PathBuf::from(f).is_file());
        }

        let students_csv = std::fs::read(out_dir.join("students.csv")).unwrap();
        // UTF-8 BOM am Anfang.
        assert_eq!(&students_csv[..3], &[0xEF, 0xBB, 0xBF]);
        let text = String::from_utf8(students_csv).unwrap();
        // Header mit Semikolon, CRLF.
        assert!(text.contains("id;class_id;first_name;last_name;comment\r\n"));
        // Umlaute verlustfrei (BOM + UTF-8).
        assert!(text.contains("Jürgen"));
        assert!(text.contains("Müller"));

        let grades_csv = std::fs::read_to_string(out_dir.join("grades.csv")).unwrap();
        // REAL-Wert mit Dezimalkomma (de-DE).
        assert!(grades_csv.contains(";2,5;"), "CSV: {grades_csv}");
        // Semikolon und Zeilenumbruch im Textfeld → quoting.
        assert!(
            grades_csv.contains("\"Zeile\nmit Umbruch\""),
            "CSV: {grades_csv}"
        );
        let tasks_csv = std::fs::read_to_string(out_dir.join("exam_tasks.csv")).unwrap();
        assert!(tasks_csv.contains("\"A; Teil 1\""), "CSV: {tasks_csv}");
    }

    #[test]
    fn export_csv_is_read_only_and_creates_missing_dir() {
        let dir = tempfile::tempdir().unwrap();
        let state = file_backed_state(&dir);
        let out_dir = dir.path().join("nested").join("export");
        let res = {
            let conn = state.db.lock().unwrap();
            seed(&conn);
            let before = count(&conn, "SELECT COUNT(*) FROM grades");
            let res = export_csv_impl(&conn, &out_dir).unwrap();
            assert_eq!(count(&conn, "SELECT COUNT(*) FROM grades"), before);
            res
        };
        assert_eq!(res.dir, out_dir.to_string_lossy());
        assert!(out_dir.join("classes.csv").is_file());
    }

    #[test]
    fn utc_timestamp_is_iso_like_and_unique_paths_avoid_collisions() {
        let ts = utc_timestamp();
        assert!(ts.ends_with('Z'));
        assert_eq!(ts.len(), 21); // JJJJ-MM-TTHH-MM-SSZ
        let dir = tempfile::tempdir().unwrap();
        let p1 = unique_safety_path(dir.path());
        std::fs::write(&p1, b"x").unwrap();
        let p2 = unique_safety_path(dir.path());
        assert_ne!(p1, p2);
        assert!(p2.to_string_lossy().contains("classmate-safety-"));
    }
}
