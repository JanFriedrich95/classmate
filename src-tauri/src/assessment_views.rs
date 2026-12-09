//! Gespeicherte Views für die Leistungsseite (/assessments).
//!
//! Eine View ist ein benannter Filter- + Sortierzustand der Seite: Klasse, Fach, Art,
//! Suche im Titel (clientseitig gefiltert) plus Archiv-Flag (serverseitig über
//! `list_exams include_archived`) und die Sortier-Kennung. Persistiert wird das JSON-Array
//! aller Views als ein Key in der bestehenden `app_settings`-Tabelle (Migration 0005,
//! Key-Value — keine neue Tabelle, keine Schema-Migration), analog zu `window_state` und
//! den Halbjahres-Settings in terms.rs.
//!
//! Die Sortierung liegt als Kennung („date_desc“) in der View, nicht als Komparator —
//! das Frontend leitet den Komparator aus der Kennung ab (src/lib/assessment-views.ts),
//! sodass jeder gespeicherte Zustand vollständig serialisierbar ist.
//!
//! Alle Schreib-Commands arbeiten transaktional (read-modify-write des einen Keys in
//! einer SQLite-Transaktion). Kaputtes JSON im Key wird defensiv als leere Liste
//! behandelt (Log-Warnung, kein Absturz).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::{
    MAX_EXAM_KIND_LEN, MAX_EXAM_TITLE_LEN, lock_conn, optional_text, required_text, to_err,
};
use crate::state::AppState;

/// Schlüssel der gespeicherten Views in der `app_settings`-Tabelle (JSON-Array von AssessmentView).
pub const ASSESSMENT_VIEWS_KEY: &str = "assessment_views";

/// Maximale Länge eines View-Namens (Namenskonvention wie Klassen-/Fachname: 100 Zeichen).
const MAX_VIEW_NAME_LEN: usize = 100;

/// Sortier-Kennung „neueste zuerst“ (Datum absteigend, dann ID absteigend).
pub const SORT_DATE_DESC: &str = "date_desc";

/// Alle erlaubten Sortier-Kennungen.
pub const ALLOWED_SORTS: [&str; 1] = [SORT_DATE_DESC];

/// Modus eines Facet-Filters: „include“ = nur diese Werte (IN), „exclude“ = ohne diese
/// (NOT IN). Leer + „exclude“ ist ungültig und wird beim Normalisieren zu „include“.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FilterMode {
    Include,
    Exclude,
}

/// Filterzustand der Leistungsseite, wie er in einer View gespeichert wird.
/// Feldnamen spiegeln den clientseitigen Filterzustand der Seite /assessments.
/// Pro Facet (Klasse/Fach/Art) eine Menge von Werten plus Modus; leere Menge = keine
/// Einschränkung. Deserialisierung akzeptiert über `ViewFiltersRaw` auch die Altform
/// (class_id/subject_id/kind als Einzelwert) — gespeicherte alte Views gehen nicht verloren.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "ViewFiltersRaw")]
pub struct ViewFilters {
    pub class_ids: Vec<i64>,
    pub class_mode: FilterMode,
    pub subject_ids: Vec<i64>,
    pub subject_mode: FilterMode,
    pub kind_ids: Vec<String>,
    pub kind_mode: FilterMode,
    pub search: Option<String>,
    pub include_archived: bool,
}

/// Rohform zum Deserialisieren: neue Felder (class_ids/…/kind_ids + *_mode) UND die
/// Altform (class_id/subject_id/kind als Einzelwert). Konvertiert nach `ViewFilters`.
#[derive(Debug, Deserialize)]
struct ViewFiltersRaw {
    class_ids: Option<Vec<i64>>,
    class_mode: Option<FilterMode>,
    class_id: Option<i64>,
    subject_ids: Option<Vec<i64>>,
    subject_mode: Option<FilterMode>,
    subject_id: Option<i64>,
    kind_ids: Option<Vec<String>>,
    kind_mode: Option<FilterMode>,
    kind: Option<String>,
    search: Option<String>,
    include_archived: Option<bool>,
}

impl From<ViewFiltersRaw> for ViewFilters {
    fn from(raw: ViewFiltersRaw) -> Self {
        // Altform: class_id: Some(id) -> class_ids: [id]; None -> []. Modus defaultt auf Include.
        let class_ids = match raw.class_ids {
            Some(ids) => ids,
            None => raw.class_id.map(|id| vec![id]).unwrap_or_default(),
        };
        let subject_ids = match raw.subject_ids {
            Some(ids) => ids,
            None => raw.subject_id.map(|id| vec![id]).unwrap_or_default(),
        };
        let kind_ids = match raw.kind_ids {
            Some(kinds) => kinds,
            None => raw
                .kind
                .filter(|k| !k.trim().is_empty())
                .map(|k| vec![k])
                .unwrap_or_default(),
        };
        ViewFilters {
            class_ids,
            class_mode: raw.class_mode.unwrap_or(FilterMode::Include),
            subject_ids,
            subject_mode: raw.subject_mode.unwrap_or(FilterMode::Include),
            kind_ids,
            kind_mode: raw.kind_mode.unwrap_or(FilterMode::Include),
            search: raw.search,
            include_archived: raw.include_archived.unwrap_or(false),
        }
    }
}

/// Kanonisiert Filter: ID-Mengen deduplizieren + sortieren, Arten trimmen/leere verwerfen,
/// exclude + leere Menge degeneriert zu include, Suche trimmen (Whitespace kollabieren,
/// leer -> None). Zentraler Normalisierungs-Lesepfad (load_views) und Schreibpfad (save_view).
pub fn normalize_filters(mut filters: ViewFilters) -> ViewFilters {
    fn canon_ids(mut ids: Vec<i64>) -> Vec<i64> {
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    fn canon_mode(ids: &[i64], mode: FilterMode) -> FilterMode {
        if mode == FilterMode::Exclude && ids.is_empty() {
            FilterMode::Include
        } else {
            mode
        }
    }
    filters.class_ids = canon_ids(filters.class_ids);
    filters.class_mode = canon_mode(&filters.class_ids, filters.class_mode);
    filters.subject_ids = canon_ids(filters.subject_ids);
    filters.subject_mode = canon_mode(&filters.subject_ids, filters.subject_mode);
    filters.kind_ids = {
        let mut kinds: Vec<String> = filters
            .kind_ids
            .into_iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds
    };
    filters.kind_mode = canon_mode_strings(&filters.kind_ids, filters.kind_mode);
    filters.search = filters.search.and_then(|s| {
        let normalized = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if normalized.is_empty() {
            None
        } else {
            Some(normalized)
        }
    });
    filters
}

fn canon_mode_strings(ids: &[String], mode: FilterMode) -> FilterMode {
    if mode == FilterMode::Exclude && ids.is_empty() {
        FilterMode::Include
    } else {
        mode
    }
}

/// Eine gespeicherte View: benannter Filter- + Sortierzustand der Leistungsseite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssessmentView {
    pub id: String,
    pub name: String,
    pub filters: ViewFilters,
    pub sort: String,
}

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Stabile eindeutige ID ohne zusätzliche Abhängigkeit: Nanos seit UNIX_EPOCH plus
/// pro-Prozess-Zähler, hex kodiert (z. B. „19a2f3c4d5e-0“).
fn new_view_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}-{seq:x}")
}

/// Lädt alle Views aus `app_settings`. Fehlender Key -> leere Liste; kaputtes JSON ->
/// leere Liste mit Log-Warnung (defensiv, kein Absturz). Nur echte DB-Fehler -> Err.
pub fn load_views(conn: &Connection) -> Result<Vec<AssessmentView>, String> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            params![ASSESSMENT_VIEWS_KEY],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let Some(json) = raw else {
        return Ok(Vec::new());
    };
    match serde_json::from_str::<Vec<AssessmentView>>(&json) {
        // Zentraler Lesepfad: Altform-Filter (class_id/… als Einzelwert) werden beim
        // Deserialisieren migriert, danach kanonisch normalisiert.
        Ok(views) => Ok(views
            .into_iter()
            .map(|mut v| {
                v.filters = normalize_filters(v.filters);
                v
            })
            .collect()),
        Err(e) => {
            log::warn!(
                "app_settings[{ASSESSMENT_VIEWS_KEY}] enthält kein gültiges JSON ({e}) — Views werden als leer behandelt."
            );
            Ok(Vec::new())
        }
    }
}

/// Schreibt die gesamte View-Liste als JSON in `app_settings` (UPSERT).
fn save_views(conn: &Connection, views: &[AssessmentView]) -> Result<(), String> {
    let json = serde_json::to_string(views).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![ASSESSMENT_VIEWS_KEY, json],
    )
    .map_err(to_err)?;
    Ok(())
}

/// Validiert die Sortier-Kennung; unbekannt -> Klartext-Fehler.
fn valid_sort(sort: &str) -> Result<String, String> {
    let trimmed = sort.trim();
    if ALLOWED_SORTS.contains(&trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "Unbekannte Sortierung „{trimmed}“ — erlaubt ist: {}.",
            ALLOWED_SORTS.join(", ")
        ))
    }
}

/// Validiert/normalisiert die Filter einer View (jede Art und die Suche wie Titel-/Art-
/// Felder der Leistungen begrenzt; leere Strings -> None/leer; Mengen dedupliziert +
/// sortiert; exclude + leere Menge degeneriert zu include).
fn valid_filters(filters: ViewFilters) -> Result<ViewFilters, String> {
    let mut filters = normalize_filters(filters);
    for kind in &filters.kind_ids {
        // optional_text validiert Länge + trimmt; hier bereits getrimmt/leer-frei.
        optional_text(Some(kind.clone()), MAX_EXAM_KIND_LEN, "Art der Leistung")?;
    }
    filters.search = optional_text(filters.search, MAX_EXAM_TITLE_LEN, "Suchtitel")?;
    Ok(filters)
}

/// Legt eine neue View an (transaktional). Name ist Pflicht und eindeutig (Klartext-Fehler
/// bei Dublette); liefert die gespeicherte View zurück.
pub fn save_view(
    conn: &mut Connection,
    name: &str,
    filters: ViewFilters,
    sort: &str,
) -> Result<AssessmentView, String> {
    let name = required_text(name, MAX_VIEW_NAME_LEN, "View-Name")?;
    let filters = valid_filters(filters)?;
    let sort = valid_sort(sort)?;
    let tx = conn.transaction().map_err(to_err)?;
    let mut views = load_views(&tx)?;
    if views.iter().any(|v| v.name == name) {
        return Err(format!("Eine View mit dem Namen „{name}“ existiert bereits."));
    }
    let view = AssessmentView {
        id: new_view_id(),
        name,
        filters,
        sort,
    };
    views.push(view.clone());
    save_views(&tx, &views)?;
    tx.commit().map_err(to_err)?;
    Ok(view)
}

/// Benennt eine View um (transaktional). Unbekannte ID oder Dublette -> Klartext-Fehler.
pub fn rename_view(
    conn: &mut Connection,
    view_id: &str,
    new_name: &str,
) -> Result<AssessmentView, String> {
    let new_name = required_text(new_name, MAX_VIEW_NAME_LEN, "View-Name")?;
    let tx = conn.transaction().map_err(to_err)?;
    let mut views = load_views(&tx)?;
    let Some(pos) = views.iter().position(|v| v.id == view_id) else {
        return Err(format!("Keine View mit der ID „{view_id}“ gefunden."));
    };
    if views
        .iter()
        .enumerate()
        .any(|(i, v)| i != pos && v.name == new_name)
    {
        return Err(format!("Eine View mit dem Namen „{new_name}“ existiert bereits."));
    }
    views[pos].name = new_name;
    let renamed = views[pos].clone();
    save_views(&tx, &views)?;
    tx.commit().map_err(to_err)?;
    Ok(renamed)
}

/// Löscht eine View (transaktional). Unbekannte ID -> Klartext-Fehler.
pub fn delete_view(conn: &mut Connection, view_id: &str) -> Result<(), String> {
    let tx = conn.transaction().map_err(to_err)?;
    let mut views = load_views(&tx)?;
    let before = views.len();
    views.retain(|v| v.id != view_id);
    if views.len() == before {
        return Err(format!("Keine View mit der ID „{view_id}“ gefunden."));
    }
    save_views(&tx, &views)?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Listet alle gespeicherten Views (read-only).
#[tauri::command]
pub fn list_assessment_views(state: State<'_, AppState>) -> Result<Vec<AssessmentView>, String> {
    let conn = lock_conn(&state)?;
    load_views(&conn)
}

/// Speichert den aktuellen Filter-/Sortierzustand der Leistungsseite als neue View.
#[tauri::command]
pub fn save_assessment_view(
    state: State<'_, AppState>,
    name: String,
    filters: ViewFilters,
    sort: String,
) -> Result<AssessmentView, String> {
    let mut conn = lock_conn(&state)?;
    save_view(&mut conn, &name, filters, &sort)
}

/// Benennt eine gespeicherte View um.
#[tauri::command]
pub fn rename_assessment_view(
    state: State<'_, AppState>,
    view_id: String,
    new_name: String,
) -> Result<AssessmentView, String> {
    let mut conn = lock_conn(&state)?;
    rename_view(&mut conn, &view_id, &new_name)
}

/// Löscht eine gespeicherte View.
#[tauri::command]
pub fn delete_assessment_view(state: State<'_, AppState>, view_id: String) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_view(&mut conn, &view_id)
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::migrations::migrations;

    fn migrated_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_latest(&mut conn).unwrap();
        conn
    }

    fn filters() -> ViewFilters {
        ViewFilters {
            class_ids: vec![1],
            class_mode: FilterMode::Include,
            subject_ids: vec![],
            subject_mode: FilterMode::Include,
            kind_ids: vec!["Klausur".to_string()],
            kind_mode: FilterMode::Include,
            search: Some("  Thema ".to_string()),
            include_archived: false,
        }
    }

    #[test]
    fn save_list_rename_delete_roundtrip() {
        let mut conn = migrated_conn();
        assert_eq!(load_views(&conn).unwrap(), vec![]);

        let v1 = save_view(&mut conn, " KA 10a ", filters(), "date_desc").unwrap();
        // Name wird getrimmt, Suche im Filter ebenfalls (optional_text trimmt).
        assert_eq!(v1.name, "KA 10a");
        assert_eq!(v1.filters.search.as_deref(), Some("Thema"));
        let v2 = save_view(
            &mut conn,
            "Alles inkl. Archiv",
            ViewFilters {
                class_ids: vec![],
                class_mode: FilterMode::Include,
                subject_ids: vec![],
                subject_mode: FilterMode::Include,
                kind_ids: vec![],
                kind_mode: FilterMode::Include,
                search: None,
                include_archived: true,
            },
            "date_desc",
        )
        .unwrap();
        assert_ne!(v1.id, v2.id);

        let views = load_views(&conn).unwrap();
        assert_eq!(views.len(), 2);
        assert_eq!(views[0], v1);
        assert_eq!(views[1], v2);

        // Rename: erfolgreich + Roundtrip; die andere View bleibt unverändert.
        let renamed = rename_view(&mut conn, &v1.id, "Klausuren 10a").unwrap();
        assert_eq!(renamed.name, "Klausuren 10a");
        assert_eq!(renamed.id, v1.id);
        assert_eq!(renamed.filters, v1.filters);
        let views = load_views(&conn).unwrap();
        assert_eq!(views[0].name, "Klausuren 10a");
        assert_eq!(views[1], v2);

        // Delete: erfolgreich; danach nur noch v2 übrig; erneutes Delete -> Fehler.
        delete_view(&mut conn, &v1.id).unwrap();
        assert_eq!(load_views(&conn).unwrap(), vec![v2.clone()]);
        assert!(delete_view(&mut conn, &v1.id).is_err());
    }

    #[test]
    fn duplicate_name_is_rejected_with_clear_text() {
        let mut conn = migrated_conn();
        save_view(&mut conn, "Meine View", filters(), "date_desc").unwrap();
        let err = save_view(&mut conn, "Meine View", filters(), "date_desc").unwrap_err();
        assert!(err.contains("existiert bereits"), "unerwarteter Fehler: {err}");
        // auch nach Trim wird die Dublette erkannt
        let err = save_view(&mut conn, "  Meine View  ", filters(), "date_desc").unwrap_err();
        assert!(err.contains("existiert bereits"), "unerwarteter Fehler: {err}");
        // Rename auf bestehenden Namen -> Dublette
        let v2 = save_view(&mut conn, "Andere View", filters(), "date_desc").unwrap();
        let err = rename_view(&mut conn, &v2.id, "Meine View").unwrap_err();
        assert!(err.contains("existiert bereits"), "unerwarteter Fehler: {err}");
        // Rename auf den eigenen Namen ist erlaubt (keine Dublette mit sich selbst)
        let renamed = rename_view(&mut conn, &v2.id, "Andere View").unwrap();
        assert_eq!(renamed.name, "Andere View");
        // nichts wurde doppelt gespeichert
        assert_eq!(load_views(&conn).unwrap().len(), 2);
    }

    #[test]
    fn unknown_view_id_is_rejected_with_clear_text() {
        let mut conn = migrated_conn();
        save_view(&mut conn, "View", filters(), "date_desc").unwrap();
        let err = rename_view(&mut conn, "unbekannt", "Neu").unwrap_err();
        assert!(err.contains("Keine View mit der ID"), "unerwarteter Fehler: {err}");
        let err = delete_view(&mut conn, "unbekannt").unwrap_err();
        assert!(err.contains("Keine View mit der ID"), "unerwarteter Fehler: {err}");
        // Bestand unverändert
        assert_eq!(load_views(&conn).unwrap().len(), 1);
    }

    #[test]
    fn invalid_name_sort_and_filters_are_rejected() {
        let mut conn = migrated_conn();
        assert!(save_view(&mut conn, "   ", filters(), "date_desc").is_err());
        assert!(save_view(&mut conn, &"x".repeat(101), filters(), "date_desc").is_err());
        assert!(save_view(&mut conn, "ok", filters(), "date_asc").is_err());
        // leere/Whitespace-Felder werden normalisiert statt abgelehnt
        let v = save_view(
            &mut conn,
            "ok",
            ViewFilters {
                class_ids: vec![],
                class_mode: FilterMode::Exclude, // ungültig mit leerer Menge -> include
                subject_ids: vec![],
                subject_mode: FilterMode::Include,
                kind_ids: vec!["   ".to_string()],
                kind_mode: FilterMode::Include,
                search: Some("".to_string()),
                include_archived: false,
            },
            "date_desc",
        )
        .unwrap();
        assert_eq!(v.filters.kind_ids, Vec::<String>::new());
        assert_eq!(v.filters.search, None);
        assert_eq!(v.filters.class_mode, FilterMode::Include);
    }

    #[test]
    fn legacy_single_value_filters_are_migrated_on_load() {
        // Altform wie sie vor dem Multiselect-Modell in app_settings gespeichert wurde.
        let legacy_json = r#"[{"id":"alt-1","name":"Alt","filters":{"class_id":7,"subject_id":null,"kind":"Klausur","search":"  Thema ","include_archived":true},"sort":"date_desc"}]"#;
        let mut conn = migrated_conn();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)",
            params![ASSESSMENT_VIEWS_KEY, legacy_json],
        )
        .unwrap();
        let views = load_views(&conn).unwrap();
        assert_eq!(views.len(), 1);
        let f = &views[0].filters;
        assert_eq!(f.class_ids, vec![7]);
        assert_eq!(f.class_mode, FilterMode::Include);
        assert_eq!(f.subject_ids, Vec::<i64>::new());
        assert_eq!(f.subject_mode, FilterMode::Include);
        assert_eq!(f.kind_ids, vec!["Klausur".to_string()]);
        assert_eq!(f.search.as_deref(), Some("Thema"));
        assert!(f.include_archived);
    }

    #[test]
    fn legacy_null_and_new_form_deserialize_and_roundtrip() {
        // Altform mit null-Werten -> leere Mengen + include.
        let legacy: ViewFilters = serde_json::from_str(
            r#"{"class_id":null,"subject_id":3,"kind":null,"search":null,"include_archived":false}"#,
        )
        .unwrap();
        assert_eq!(legacy.class_ids, Vec::<i64>::new());
        assert_eq!(legacy.class_mode, FilterMode::Include);
        assert_eq!(legacy.subject_ids, vec![3]);
        assert_eq!(legacy.kind_ids, Vec::<String>::new());

        // Neue Form: Arrays + Modi, Serialisierung nutzt snake_case + lowercase-Modus.
        let new_form = ViewFilters {
            class_ids: vec![2, 1, 2],
            class_mode: FilterMode::Exclude,
            subject_ids: vec![],
            subject_mode: FilterMode::Include,
            kind_ids: vec!["Klausur".to_string()],
            kind_mode: FilterMode::Include,
            search: Some("a  b".to_string()),
            include_archived: false,
        };
        let json = serde_json::to_string(&new_form).unwrap();
        assert!(json.contains("\"class_ids\":[2,1,2]"), "JSON: {json}");
        assert!(json.contains("\"class_mode\":\"exclude\""), "JSON: {json}");
        let back: ViewFilters = serde_json::from_str(&json).unwrap();
        assert_eq!(back, new_form);

        // Normalisierung: Dedup + Sortierung, Whitespace-Kollaps, exclude+leer -> include.
        let normalized = normalize_filters(new_form.clone());
        assert_eq!(normalized.class_ids, vec![1, 2]);
        assert_eq!(normalized.class_mode, FilterMode::Exclude);
        assert_eq!(normalized.search.as_deref(), Some("a b"));
        let degenerate = normalize_filters(ViewFilters {
            class_ids: vec![],
            class_mode: FilterMode::Exclude,
            ..new_form
        });
        assert_eq!(degenerate.class_mode, FilterMode::Include);
    }

    #[test]
    fn corrupt_json_in_key_yields_empty_list() {
        let mut conn = migrated_conn();
        conn.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, 'kaputt')",
            params![ASSESSMENT_VIEWS_KEY],
        )
        .unwrap();
        assert_eq!(load_views(&conn).unwrap(), vec![]);
        // danach ist der Key wieder beschreibbar (save_view überschreibt das kaputte JSON)
        let v = save_view(&mut conn, "Neu", filters(), "date_desc").unwrap();
        assert_eq!(load_views(&conn).unwrap(), vec![v]);
    }
}
