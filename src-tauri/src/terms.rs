//! Halbjahre (Modell B — abgeleitet statt gespeichert).
//!
//! Design: Eine Klasse repräsentiert ein Schuljahr (Jahrgangswechsel via `duplicate_class`).
//! Halbjahre werden NICHT als Feld an exams/grades gespeichert, sondern aus dem Datum über
//! eine konfigurierbare Halbjahresgrenze abgeleitet — innerhalb des SCHULJAHRES, das von
//! August bis Juli läuft (nicht Kalenderjahr!): `Datum <= Grenze -> HJ1`, sonst `HJ2`.
//! Default-Grenze „01-31“ (31. Januar) heißt damit: HJ1 = 01.08.–31.01., HJ2 = 01.02.–31.07.
//! (Ein November-Datum liegt also im HJ1.) Die Grenze ist „MM-TT“ ohne Jahr (Kalenderdatum)
//! und damit dauerhaft gültig. Es gibt keine Migration auf Datenbestände, kein neues Feld,
//! keine Zuordnungs-UI.
//!
//! Die beiden Einstellungen liegen als Keys in der bestehenden `app_settings`-Tabelle
//! (Migration 0005, Key-Value — keine neue Tabelle, keine Schema-Migration):
//! - `term_boundary` (TEXT, „MM-TT“, Default „01-31“)
//! - `term_feature_enabled` (TEXT, „0“/„1“, Default „0“ — die Funktion startet deaktiviert)
//!
//! Im deaktivierten Zustand verhält sich die App exakt wie ohne dieses Modul: Der optionale
//! `term`-Parameter der Abfrage-Commands wird dann ignoriert (kein Fehler), siehe
//! `resolve_term_filter`.
//!
//! Ableitung: ALLE Halbjahres-Zuordnungen laufen ausschließlich über `term_of_date` —
//! keine Inline-Datum-Vergleiche in den Abfragen (commands/mod.rs, commands/score_export.rs).

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::commands::lock_conn;
use crate::state::AppState;

/// Schlüssel der Halbjahresgrenze („MM-TT“) in der `app_settings`-Tabelle.
pub const TERM_BOUNDARY_KEY: &str = "term_boundary";
/// Schlüssel des Feature-Flags („0“/„1“) in der `app_settings`-Tabelle.
pub const TERM_FEATURE_ENABLED_KEY: &str = "term_feature_enabled";

/// Default-Grenze: „01-31“ (31. Januar) — wird verwendet, solange nichts gespeichert ist
/// bzw. der gespeicherte Wert ungültig ist (deterministisch, siehe `load_term_settings`).
pub const DEFAULT_TERM_BOUNDARY: &str = "01-31";

/// Ein Halbjahr, abgeleitet aus einem Datum relativ zur konfigurierbaren Grenze.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Term {
    Hj1,
    Hj2,
}

impl Term {
    /// Parst den Command-Parameter: „hj1“ / „hj2“; alles andere -> `None` (kein Filter).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "hj1" => Some(Self::Hj1),
            "hj2" => Some(Self::Hj2),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hj1 => "hj1",
            Self::Hj2 => "hj2",
        }
    }

    /// Deutsche Anzeige für PDF-Kopf und UI: „Halbjahr 1“ / „Halbjahr 2“.
    pub fn label_de(self) -> &'static str {
        match self {
            Self::Hj1 => "Halbjahr 1",
            Self::Hj2 => "Halbjahr 2",
        }
    }
}

/// DTO der Halbjahres-Einstellungen (get_term_settings / set_term_settings).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermSettings {
    pub enabled: bool,
    pub boundary: String,
}

/// Ist `boundary` ein gültiges Datum ohne Jahr im Format „MM-TT“ (Tag existiert im Monat)?
/// Da die Grenze kein Jahr hat und dauerhaft gilt, ist der 29. Februar zulässig (Schaltjahr);
/// „02-30“, „13-01“, „1-1“ usw. sind ungültig.
pub fn is_valid_boundary(boundary: &str) -> bool {
    let b = boundary.as_bytes();
    if boundary.len() != 5 || b[2] != b'-' {
        return false;
    }
    let digits = |s: &str| s.len() == 2 && s.bytes().all(|c| c.is_ascii_digit());
    let (mm, dd) = (&boundary[0..2], &boundary[3..5]);
    if !digits(mm) || !digits(dd) {
        return false;
    }
    let (Ok(month), Ok(day)) = (mm.parse::<u32>(), dd.parse::<u32>()) else {
        return false;
    };
    if !(1..=12).contains(&month) {
        return false;
    }
    // Februar ohne Jahr: 29 Tage (die Grenze gilt in Schaltjahren mit).
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => 29,
    };
    (1..=days_in_month).contains(&day)
}

/// Wandelt ein Kalender-„MM-TT“ in einen innerhalb des Schuljahres (August–Juli)
/// lexikografisch vergleichbaren Schlüssel „KK-TT“ um: August → 01, …, Dezember → 05,
/// Januar → 06, …, Juli → 12. Dadurch sortiert „08-01“ (Schuljahresanfang) vor „01-31“
/// (Mitte des Schuljahres) und „02-01“ (nach der Default-Grenze) danach.
/// Liefert `None` bei ungültigem Format (keine zwei Ziffern, kein Bindestrich, Monat > 12).
fn school_year_key(mm_tt: &str) -> Option<String> {
    if mm_tt.len() != 5 || mm_tt.as_bytes()[2] != b'-' {
        return None;
    }
    let digits = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    let (mm, dd) = (&mm_tt[0..2], &mm_tt[3..5]);
    if !digits(mm) || !digits(dd) {
        return None;
    }
    let (Ok(month), Ok(_day)) = (mm.parse::<u32>(), dd.parse::<u32>()) else {
        return None;
    };
    if !(1..=12).contains(&month) {
        return None;
    }
    let key_month = if month >= 8 { month - 7 } else { month + 5 };
    Some(format!("{key_month:02}-{dd}"))
}

/// Ordnet ein ISO-Datum („JJJJ-MM-TT“) einem Halbjahr zu — string-basiert vergleichbar
/// innerhalb des Schuljahres (August bis Juli, siehe `school_year_key`): Das „MM-TT“ des
/// Datums und der Grenze werden in Schuljahres-Schlüssel umgerechnet und lexikografisch
/// verglichen; `Datum <= Grenze -> Hj1`, sonst `Hj2` (gleiches MM-TT zählt also zu HJ1).
/// Beispiel Default-Grenze „01-31“: HJ1 = 01.08.–31.01. (inkl. November/Dezember),
/// HJ2 = 01.02.–31.07.
///
/// Ungültige Eingaben werden deterministisch behandelt:
/// - Ungültige Grenze (kein valides „MM-TT“, z. B. „02-30“ oder „kaputt“): Es wird die
///   Default-Grenze „01-31“ verwendet (so verhält sich die Funktion wie frisch installiert).
/// - Ungültiges Datum (nicht das Format „JJJJ-MM-TT“ mit Bindestrichen an Position 4 und 7
///   bzw. kein parsebares „MM-TT“): Es zählt als HJ2 (wie ein Datum nach der Grenze).
///   In der Praxis sind alle gespeicherten Daten über `valid_date` ISO-validiert,
///   der Fall dient nur der Deterministik.
pub fn term_of_date(date: &str, boundary: &str) -> Term {
    let boundary = if is_valid_boundary(boundary) {
        boundary
    } else {
        DEFAULT_TERM_BOUNDARY
    };
    let bytes = date.as_bytes();
    if date.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        // Ungültiges Datum -> deterministisch HJ2 (nach der Grenze).
        return Term::Hj2;
    }
    match (school_year_key(&date[5..10]), school_year_key(boundary)) {
        (Some(d), Some(b)) => {
            if d <= b { Term::Hj1 } else { Term::Hj2 }
        }
        // Ungültiges Datum (kein parsebares MM-TT) -> deterministisch HJ2.
        _ => Term::Hj2,
    }
}

/// Liest einen String-Key aus `app_settings`; `Ok(None)` wenn nicht gesetzt.
fn read_setting(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM app_settings WHERE key = ?1",
        params![key],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Schreibt einen Key in `app_settings` (UPSERT).
fn write_setting(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Lädt die Halbjahres-Einstellungen aus `app_settings` inkl. Defaults:
/// `term_boundary` fehlt/ungültig -> Default „01-31“; `term_feature_enabled` fehlt -> „0“
/// (deaktiviert). Ein ungültiger gespeicherter Wert wird deterministisch durch den Default
/// ersetzt (nie ein Fehler — Lesen der Settings darf nie fehlschlagen).
pub fn load_term_settings(conn: &Connection) -> Result<TermSettings, String> {
    let raw_boundary = read_setting(conn, TERM_BOUNDARY_KEY)?;
    let boundary = match raw_boundary {
        Some(b) if is_valid_boundary(b.trim()) => b.trim().to_string(),
        _ => DEFAULT_TERM_BOUNDARY.to_string(),
    };
    let enabled = read_setting(conn, TERM_FEATURE_ENABLED_KEY)?.as_deref() == Some("1");
    Ok(TermSettings { enabled, boundary })
}

/// Validiert und speichert die Halbjahres-Einstellungen (UPSERT beider Keys in
/// `app_settings`) und liefert die gelesenen Settings zurück (Roundtrip).
/// Ungültige Grenze -> deutscher Klartext-Fehler, es wird nichts gespeichert.
pub fn save_term_settings(
    conn: &Connection,
    enabled: bool,
    boundary: &str,
) -> Result<TermSettings, String> {
    let boundary = boundary.trim();
    if !is_valid_boundary(boundary) {
        return Err(format!(
            "Die Halbjahresgrenze „{boundary}“ ist kein gültiges Datum ohne Jahr im Format MM-TT \
             (z. B. „01-31“); der Tag muss im Monat existieren."
        ));
    }
    write_setting(conn, TERM_BOUNDARY_KEY, boundary)?;
    write_setting(
        conn,
        TERM_FEATURE_ENABLED_KEY,
        if enabled { "1" } else { "0" },
    )?;
    load_term_settings(conn)
}

/// Löst den optionalen `term`-Parameter („hj1“/„hj2“) der Abfrage-Commands gegen die
/// gespeicherten Settings auf. Liefert `Some((Term, Grenze))` nur wenn die Funktion aktiv
/// ist UND der Parameter gültig ist; sonst `None` = ungefiltert. Bei deaktivierter Funktion
/// wird der Parameter ignoriert (kein Fehler), ebenso bei ungültigen Werten wie „hj3“.
pub fn resolve_term_filter(
    conn: &Connection,
    term: Option<&str>,
) -> Result<Option<(Term, String)>, String> {
    let settings = load_term_settings(conn)?;
    if !settings.enabled {
        return Ok(None);
    }
    Ok(term
        .and_then(Term::parse)
        .map(|t| (t, settings.boundary)))
}

/// Liefert das Anzeige-Label für den PDF-Kopf: „Halbjahr 1“/„Halbjahr 2“ bei aktivem Filter,
/// „Ganzjährig“ ohne Filter — jeweils nur wenn die Funktion aktiv ist; bei deaktivierter
/// Funktion `None` (die App verhält sich exakt wie ohne Halbjahres-Funktion).
pub fn term_label_for(settings: &TermSettings, filter: Option<Term>) -> Option<&'static str> {
    if !settings.enabled {
        return None;
    }
    Some(match filter {
        Some(t) => t.label_de(),
        None => "Ganzjährig",
    })
}

/// Liest die Halbjahres-Einstellungen (read-only).
#[tauri::command]
pub fn get_term_settings(state: State<'_, AppState>) -> Result<TermSettings, String> {
    let conn = lock_conn(&state)?;
    load_term_settings(&conn)
}

/// Speichert die Halbjahres-Einstellungen (enabled + Grenze „MM-TT“, validiert) und liefert
/// die gespeicherten Werte zurück.
#[tauri::command]
pub fn set_term_settings(
    state: State<'_, AppState>,
    enabled: bool,
    boundary: String,
) -> Result<TermSettings, String> {
    let conn = lock_conn(&state)?;
    save_term_settings(&conn, enabled, &boundary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migrated_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations().to_latest(&mut conn).unwrap();
        conn
    }

    #[test]
    fn term_of_date_boundary_01_31_school_year_august_to_july() {
        let b = "01-31";
        // Schuljahr läuft August–Juli: HJ1 = 01.08.–31.01., HJ2 = 01.02.–31.07.
        // August–Dezember gehören zum HJ1 (November/Dezember NICHT HJ2!):
        assert_eq!(term_of_date("2024-08-01", b), Term::Hj1);
        assert_eq!(term_of_date("2024-11-15", b), Term::Hj1);
        assert_eq!(term_of_date("2024-12-31", b), Term::Hj1);
        // Januar bis zur Grenze -> HJ1; grenzgenau (gleiches MM-TT) zählt zu HJ1.
        assert_eq!(term_of_date("2024-01-01", b), Term::Hj1);
        assert_eq!(term_of_date("2024-01-15", b), Term::Hj1);
        assert_eq!(term_of_date("2024-01-31", b), Term::Hj1);
        assert_eq!(term_of_date("2025-01-31", b), Term::Hj1);
        // Februar–Juli -> HJ2.
        assert_eq!(term_of_date("2024-02-01", b), Term::Hj2);
        assert_eq!(term_of_date("2024-06-30", b), Term::Hj2);
        assert_eq!(term_of_date("2024-07-31", b), Term::Hj2);
    }

    #[test]
    fn term_of_date_boundary_in_august_wraps_school_year() {
        // Grenze „31-08“: HJ1 = nur August; Januar–Juli liegen danach (HJ2).
        let b = "08-31";
        assert_eq!(term_of_date("2024-08-01", b), Term::Hj1);
        assert_eq!(term_of_date("2024-08-31", b), Term::Hj1); // grenzgenau -> HJ1
        assert_eq!(term_of_date("2024-09-01", b), Term::Hj2);
        assert_eq!(term_of_date("2024-12-24", b), Term::Hj2);
        assert_eq!(term_of_date("2025-01-10", b), Term::Hj2);
        assert_eq!(term_of_date("2025-07-31", b), Term::Hj2);
    }

    #[test]
    fn term_of_date_leap_year_february() {
        // Grenze 29. Februar (ohne Jahr dauerhaft gültig): Schaltjahr-Februar.
        let b = "02-29";
        assert_eq!(term_of_date("2024-02-29", b), Term::Hj1); // Schaltjahr, grenzgenau -> HJ1
        assert_eq!(term_of_date("2024-02-28", b), Term::Hj1);
        assert_eq!(term_of_date("2024-03-01", b), Term::Hj2);
        // Auch im Nicht-Schaltjahr greift dieselbe Grenze (MM-TT-Vergleich ohne Jahr).
        assert_eq!(term_of_date("2023-02-28", b), Term::Hj1);
        assert_eq!(term_of_date("2023-03-01", b), Term::Hj2);
    }

    #[test]
    fn term_of_date_invalid_inputs_are_deterministic() {
        // Ungültige Grenze -> Default „01-31“ (Schuljahr: HJ1 = Aug–Jan).
        assert_eq!(term_of_date("2024-01-31", "02-30"), Term::Hj1);
        assert_eq!(term_of_date("2024-02-01", "02-30"), Term::Hj2);
        assert_eq!(term_of_date("2024-11-20", "kaputt"), Term::Hj1); // November -> HJ1
        assert_eq!(term_of_date("2024-06-15", "kaputt"), Term::Hj2);
        assert_eq!(term_of_date("2024-01-15", ""), Term::Hj1);
        // Ungültiges Datum (kein ISO-Format) -> deterministisch HJ2.
        assert_eq!(term_of_date("kaputt", "01-31"), Term::Hj2);
        assert_eq!(term_of_date("2024-1-5", "01-31"), Term::Hj2);
        assert_eq!(term_of_date("", "01-31"), Term::Hj2);
        assert_eq!(term_of_date("2024-01-31T10:00", "01-31"), Term::Hj2);
        assert_eq!(term_of_date("2024-ab-cd", "01-31"), Term::Hj2); // kein parsebares MM-TT
    }

    #[test]
    fn boundary_validation() {
        assert!(is_valid_boundary("01-31"));
        assert!(is_valid_boundary("02-29")); // ohne Jahr: 29. Februar zulässig
        assert!(is_valid_boundary("12-31"));
        assert!(is_valid_boundary("02-28"));
        assert!(!is_valid_boundary("02-30"));
        assert!(!is_valid_boundary("02-00"));
        assert!(!is_valid_boundary("13-01"));
        assert!(!is_valid_boundary("00-10"));
        assert!(!is_valid_boundary("1-31"));
        assert!(!is_valid_boundary("01-1"));
        assert!(!is_valid_boundary("01/31"));
        assert!(!is_valid_boundary("0131"));
        assert!(!is_valid_boundary(""));
        assert!(!is_valid_boundary("ab-cd"));
    }

    #[test]
    fn settings_default_on_fresh_db() {
        let conn = migrated_conn();
        let s = load_term_settings(&conn).unwrap();
        assert!(!s.enabled);
        assert_eq!(s.boundary, "01-31");
    }

    #[test]
    fn save_and_roundtrip_term_settings() {
        let conn = migrated_conn();
        // Gültige Grenze inkl. 29. Februar speichern.
        let s = save_term_settings(&conn, true, "02-29").unwrap();
        assert!(s.enabled);
        assert_eq!(s.boundary, "02-29");
        // Persistenz in app_settings (beide Keys physisch vorhanden).
        let (b, e): (String, String) = conn
            .query_row(
                "SELECT (SELECT value FROM app_settings WHERE key = 'term_boundary'),
                        (SELECT value FROM app_settings WHERE key = 'term_feature_enabled')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(b, "02-29");
        assert_eq!(e, "1");
        // Roundtrip: get liest dieselben Werte.
        let s2 = load_term_settings(&conn).unwrap();
        assert_eq!(s2, s);
        // Deaktivieren persistiert „0“.
        let s3 = save_term_settings(&conn, false, "01-31").unwrap();
        assert!(!s3.enabled);
        assert_eq!(s3.boundary, "01-31");
        assert_eq!(
            read_setting(&conn, TERM_FEATURE_ENABLED_KEY).unwrap().as_deref(),
            Some("0")
        );
    }

    #[test]
    fn set_term_settings_rejects_invalid_boundary() {
        let conn = migrated_conn();
        for bad in ["02-30", "13-01", "1-31", "", "kaputt", "02-31"] {
            let err = save_term_settings(&conn, true, bad).unwrap_err();
            assert!(
                err.contains("kein gültiges Datum ohne Jahr"),
                "Fehlermeldung für {bad:?}: {err}"
            );
        }
        // Nichts gespeichert: Defaults bleiben.
        let s = load_term_settings(&conn).unwrap();
        assert!(!s.enabled);
        assert_eq!(s.boundary, "01-31");
    }

    #[test]
    fn stored_invalid_boundary_falls_back_to_default() {
        let conn = migrated_conn();
        write_setting(&conn, TERM_BOUNDARY_KEY, "02-30").unwrap();
        let s = load_term_settings(&conn).unwrap();
        assert_eq!(s.boundary, DEFAULT_TERM_BOUNDARY);
    }

    #[test]
    fn resolve_term_filter_respects_enabled_flag_and_valid_values() {
        let conn = migrated_conn();
        // Deaktiviert: Parameter wird ignoriert (No-Op, kein Fehler).
        assert_eq!(resolve_term_filter(&conn, Some("hj1")).unwrap(), None);
        assert_eq!(resolve_term_filter(&conn, None).unwrap(), None);
        save_term_settings(&conn, true, "03-15").unwrap();
        // Aktiv: gültiger Parameter -> Some((Term, Grenze)).
        assert_eq!(
            resolve_term_filter(&conn, Some("hj1")).unwrap(),
            Some((Term::Hj1, "03-15".to_string()))
        );
        assert_eq!(
            resolve_term_filter(&conn, Some("hj2")).unwrap(),
            Some((Term::Hj2, "03-15".to_string()))
        );
        // Aktiv, aber None oder ungültig -> ungefiltert.
        assert_eq!(resolve_term_filter(&conn, None).unwrap(), None);
        assert_eq!(resolve_term_filter(&conn, Some("hj3")).unwrap(), None);
        assert_eq!(resolve_term_filter(&conn, Some("")).unwrap(), None);
    }

    #[test]
    fn term_label_for_pdf_header() {
        let conn = migrated_conn();
        let disabled = load_term_settings(&conn).unwrap();
        // Deaktiviert: kein Label (App verhält sich wie ohne Halbjahres-Funktion).
        assert_eq!(term_label_for(&disabled, Some(Term::Hj1)), None);
        assert_eq!(term_label_for(&disabled, None), None);
        save_term_settings(&conn, true, "01-31").unwrap();
        let enabled = load_term_settings(&conn).unwrap();
        assert_eq!(term_label_for(&enabled, Some(Term::Hj1)), Some("Halbjahr 1"));
        assert_eq!(term_label_for(&enabled, Some(Term::Hj2)), Some("Halbjahr 2"));
        assert_eq!(term_label_for(&enabled, None), Some("Ganzjährig"));
    }
}
