//! PDF-Export der „Klassenübersicht (Notenübersicht Fach · Klasse)“ via Typst — konsequent
//! analog zum Leistungs-Export (exam_export.rs): gleiche Library (typst-pdf, eingebettete
//! Inter-Fonts, lokale Kompilierung via compile_to_pdf) und gleiche Datei-Ablage
//! (write_pdf_file). Nur Template + Datenaufbereitung; App-Ansichten und die bestehende
//! Export-Auslösung bleiben unberührt.
//!
//! **Template:** eigene Datei `src-tauri/templates/klassenuebersicht.typ` (per include_str!
//! eingebunden). Rust generiert eine Daten-Präambel (alle `#let`-Werte, live aus der DB) und
//! stellt sie dem Template voran — das Template selbst enthält keine hartkodierten Werte.
//! - `export_class_pdf(target_path, class_id, name_mode, color_grades)` stellt ALLE
//!   Export-Daten in einem Durchgang als `ClassExportData` zusammen.
//! - **Matrix:** Spalten = alle Leistungen der Klasse (ORDER BY date, id — dieselbe
//!   Reihenfolge wie `class_overview`); Zeilen = ALLE Schüler der Klasse in DB-Reihenfolge
//!   der Klassenübersicht (`ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE`).
//!   Pro Leistung genau eine Spalte: mit Punktesystem Note + prozentuale Punktzahl
//!   (task_points-Summe / Summe der Aufgaben-Maxima), ohne Punktesystem (direct/average)
//!   nur die Note. Fehlende Noten -> leere Zelle.
//! - **Noten je Zelle:** aus `grades` (bei 'average' kollabieren die Einzelnoten je Schüler
//!   live via `average_grade`, wie in `class_overview_impl_term`). Punkte nur als Prozentanzeige.
//! - **Endnote:** `weighted_average` über (Zellennote, exams.weighting) der vorhandenen Noten
//!   — App-Logik, ungerundet; Anzeige mit zwei Dezimalstellen (Komma), Farbe nach der auf das
//!   Schema-Raster gerundeten Note (`round_to_step`, die App-Rundung — kein typst-round).
//! - **Farben:** Bänder aus dem Grading-Schema der Klasse via `color_level`/`LEVEL_FG`
//!   (gespiegelt zu SCORE_COLOR_LEVELS) — nicht fix 13/10/5. Gilt für Matrix, Endnote und
//!   Verteilungsdiagramm; ohne Farb-Toggle alles neutral.
//! - **KPIs (5 Karten):** Klassendurchschnitt + Median über Schüler mit berechenbarer Endnote
//!   (>= 1 Note), Anzahl Leistungen, volle Klassenlistengröße, Bestehensquote (Anteil der
//!   Schüler mit berechenbarer Endnote, deren gerundete App-Note `is_passed` erfüllt; ohne
//!   erfasste Grenze im Schema: „–“).
//! - **Verteilung:** Achse = alle Schema-Notenwerte (beste zuerst, wie `distributionAxis`);
//!   Zählbasis = gerundete App-Note der Endnote.
//! - **Kopf:** „Stand“ = Exportdatum (Europe/Berlin, TT.MM.JJJJ); Schuljahr aus dem jüngsten
//!   Leistungsdatum (August–Juli, `schuljahr_of_date`); KEIN Lehrkraft-Feld, KEIN
//!   Kommentar-Abschnitt. **Footer:** echter Export-Zeitpunkt (Europe/Berlin) + dynamischer
//!   Seitenzähler; Notenmatrix mit `table.header` (wiederholt sich über Seitenumbrüche).
//! - **Fußnote:** aus der Schema-Art abgeleitet (Noten-Skala vs. Notenpunkte + Schema-Name),
//!   plus neutraler Endnoten-Hinweis.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::exam_export::{
    export_timestamp_berlin, fmt_avg_de, format_student_name, schema_values_best_first,
    schuljahr_of_date, typst_num,
};
use super::score_export::{compile_to_pdf, write_pdf_file};
use super::score_format::{
    LEVEL_FG, color_level, fmt_date_de, fmt_num_de, fmt_percent, fmt_scheme_value, fmt_weighting,
    hex_rgb_expr, to_fixed, typst_string_escape,
};
use super::statistics::math::{mean, median, round_to_step};
use super::{class_scheme, lock_conn, scheme_dto, to_err};
use crate::grading::{
    InputMode, SchemeKind, average_grade, effective_max_points, is_passed, percent_from_points,
    weighted_average,
};
use crate::state::AppState;

/// Das Template der Klassenübersicht (eigene .typ-Datei, differenzierbar vom Leistungs-Export).
const KLASSENUEBERSICHT_TYP: &str = include_str!("../../templates/klassenuebersicht.typ");

// ---------- Command ----------

/// Ergebnis von `export_class_pdf`: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassPdfExportResult {
    pub path: String,
}

/// Exportiert die Notenübersicht der Klasse (class_id) als PDF an `target_path` (in-process
/// via Typst, siehe Modul-Doku). `name_mode`: "lastFirst" („Nachname, Vorname“) oder
/// "firstLast" („Vorname Nachname“) — dasselbe Format wie in der UI.
#[tauri::command]
pub fn export_class_pdf(
    state: State<'_, AppState>,
    target_path: String,
    class_id: i64,
    name_mode: String,
    color_grades: bool,
) -> Result<ClassPdfExportResult, String> {
    let conn = lock_conn(&state)?;
    export_class_pdf_impl(&conn, &target_path, class_id, &name_mode, color_grades)
}

pub(crate) fn export_class_pdf_impl(
    conn: &Connection,
    target_path: &str,
    class_id: i64,
    name_mode: &str,
    color_grades: bool,
) -> Result<ClassPdfExportResult, String> {
    if target_path.trim().is_empty() {
        return Err("Zielpfad darf nicht leer sein.".to_string());
    }
    let data = class_export_data_impl(conn, class_id, name_mode)?;
    // Echter Export-Zeitpunkt Europe/Berlin; „Stand“ im Kopf ist das Exportdatum (TT.MM.JJJJ).
    let exportiert_am = export_timestamp_berlin();
    let stand = exportiert_am[..10].to_string();
    let typst_source = build_class_typst(&data, color_grades, &stand, &exportiert_am);
    let pdf = compile_to_pdf(&typst_source)?;
    let path = write_pdf_file(target_path, &pdf)?;
    Ok(ClassPdfExportResult { path })
}

// ---------- Datenmodell ----------

/// Eine Leistungsspalte der Klassenübersicht.
pub(crate) struct Leistung {
    pub exam_id: i64,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    /// Some(Summe der Aufgaben-Maxima) nur bei Punktesystem (mind. eine Aufgabe mit
    /// positivem Maximum), sonst None — `exams.max_points` wird nicht gelesen.
    pub max: Option<f64>,
}

/// Eine Schülerzeile: Zellen je Leistung `(note, pct)` — `None` = leere Zelle (keine Note);
/// `pct` nur bei Punktesystem (task_points-Summe / max). `end` = gewichteter Schnitt.
pub(crate) struct SchuelerZeile {
    pub first_name: String,
    pub last_name: String,
    pub zellen: Vec<Option<(f64, Option<f64>)>>,
    pub end: Option<f64>,
}

/// Alle Daten für den PDF-Export einer Klasse — in einem Durchgang live aus der DB.
pub(crate) struct ClassExportData {
    pub class_name: String,
    pub subject_name: String,
    pub scheme: super::GradingScheme,
    pub leistungen: Vec<Leistung>,
    pub rows: Vec<SchuelerZeile>,
    pub name_mode: &'static str,
    /// Schuljahr aus dem jüngsten Leistungsdatum (August–Juli), z. B. „2026/27“;
    /// `None` bei einer Klasse ohne Leistungen (Fallback: Exportdatum, siehe Präambel).
    pub schuljahr: Option<String>,
    /// Alle darstellbaren Schema-Werte, beste Note zuerst (Verteilungs-Achse).
    pub notenwerte: Vec<f64>,
    /// Anzahl Schüler je notenwerte (gerundete App-Note der Endnote).
    pub spiegel: Vec<i64>,
    // KPIs (vorformatiert, „–“ wenn nicht berechenbar)
    pub kpi_avg: String,
    pub kpi_median: String,
    pub kpi_leist: String,
    pub kpi_n: String,
    pub kpi_pass: String,
    // Ø-Zeile der Matrix (vorformatiert)
    pub oe_zellen: Vec<String>,
    pub oe_end: String,
}

/// Stellt alle Export-Daten in einem Durchgang zusammen: Leistungen der Klasse (date, id),
/// Schüler in DB-Reihenfolge der Klassenübersicht, Zellen aus `grades` (bei 'average' live
/// kollabiert), Prozentanzeige aus `task_points`, Endnoten via `weighted_average`, KPIs,
/// Verteilung und Ø-Zeile live abgeleitet.
fn class_export_data_impl(
    conn: &Connection,
    class_id: i64,
    name_mode: &str,
) -> Result<ClassExportData, String> {
    let name_mode: &'static str = match name_mode {
        "lastFirst" => "lastFirst",
        "firstLast" => "firstLast",
        other => {
            return Err(format!(
                "Unbekannter Namensmodus „{other}“ (erwartet: „lastFirst“ oder „firstLast“)."
            ));
        }
    };
    let (class_name, subject_name) = conn
        .query_row(
            "SELECT c.name, s.name
             FROM classes c JOIN subjects s ON s.id = c.subject_id
             WHERE c.id = ?1",
            params![class_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klasse mit der ID {class_id} gefunden."))?;
    let loaded = class_scheme(conn, class_id)?;
    let scheme = scheme_dto(&loaded);

    // Leistungen der Klasse — Reihenfolge wie die Klassenübersicht (date, id).
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.date, e.kind, e.title, e.weighting, e.input_mode
             FROM exams e
             WHERE e.class_id = ?1
             ORDER BY e.date, e.id",
        )
        .map_err(to_err)?;
    let raw_leistungen = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, String>(5)?,
            ))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    let mut leistungen: Vec<Leistung> = Vec::with_capacity(raw_leistungen.len());
    for (exam_id, date, kind, title, weighting, input_mode_raw) in raw_leistungen {
        let input_mode = InputMode::parse(&input_mode_raw).ok_or_else(|| {
            format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank.")
        })?;
        // Effektiver Nenner nur über die Aufgaben-Maxima (nie exams.max_points).
        let tasks_max_sum: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(max_points), 0.0) FROM exam_tasks WHERE exam_id = ?1",
                params![exam_id],
                |row| row.get(0),
            )
            .map_err(to_err)?;
        let max = if input_mode == InputMode::Points {
            effective_max_points(tasks_max_sum)
        } else {
            None
        };
        leistungen.push(Leistung {
            exam_id,
            date,
            kind,
            title,
            weighting,
            max,
        });
    }

    // Schüler — DB-Reihenfolge der Klassenübersicht (wie class_overview_impl_term).
    let mut stmt = conn
        .prepare(
            "SELECT id, first_name, last_name
             FROM students
             WHERE class_id = ?1
             ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE",
        )
        .map_err(to_err)?;
    let students = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Noten der Leistungen als Lookup (exam_id, student_id) -> note. Durchschnittsleistungen
    // ('average') kollabieren live pro (exam_id, student_id) via average_grade — dasselbe
    // Muster wie class_overview_impl_term.
    let mut stmt = conn
        .prepare(
            "SELECT g.exam_id, g.student_id, g.value, e.input_mode
             FROM grades g
             JOIN exams e ON g.exam_id = e.id
             WHERE g.class_id = ?1 AND g.exam_id IS NOT NULL",
        )
        .map_err(to_err)?;
    let grade_rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, String>(3)?,
            ))
        })
        .map_err(to_err)?;
    let mut notes: HashMap<(i64, i64), f64> = HashMap::new();
    let mut avg_groups: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for row in grade_rows {
        let (exam_id, student_id, value, input_mode) = row.map_err(to_err)?;
        if input_mode == InputMode::Average.as_str() {
            avg_groups
                .entry((exam_id, student_id))
                .or_default()
                .push(value);
        } else {
            notes.insert((exam_id, student_id), value);
        }
    }
    drop(stmt);
    for ((exam_id, student_id), values) in avg_groups {
        if let Some(avg) = average_grade(&values) {
            notes.insert((exam_id, student_id), avg);
        }
    }

    // task_points-Summen je (exam_id, student_id) — nur für die Prozentanzeige der
    // Punktesystem-Spalten.
    let mut stmt = conn
        .prepare(
            "SELECT t.exam_id, p.student_id, SUM(p.points)
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             WHERE t.exam_id IN (SELECT id FROM exams WHERE class_id = ?1)
             GROUP BY t.exam_id, p.student_id",
        )
        .map_err(to_err)?;
    let point_rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(to_err)?;
    let mut point_sums: HashMap<(i64, i64), f64> = HashMap::new();
    for row in point_rows {
        let (exam_id, student_id, sum) = row.map_err(to_err)?;
        point_sums.insert((exam_id, student_id), sum);
    }
    drop(stmt);

    // Schülerzeilen aufbauen: Zellen je Leistung, Endnote = gewichteter Schnitt über die
    // vorhandenen Noten mit der Gewichtung der jeweiligen Leistung (App-Logik).
    let mut rows: Vec<SchuelerZeile> = Vec::with_capacity(students.len());
    for (student_id, first_name, last_name) in students {
        let mut zellen: Vec<Option<(f64, Option<f64>)>> = Vec::with_capacity(leistungen.len());
        let mut pairs: Vec<(f64, f64)> = Vec::new();
        for l in &leistungen {
            let note = notes.get(&(l.exam_id, student_id)).copied();
            let cell = note.map(|n| {
                let pct = match l.max {
                    Some(d) => point_sums
                        .get(&(l.exam_id, student_id))
                        .copied()
                        .and_then(|sum| percent_from_points(sum, d)),
                    None => None,
                };
                pairs.push((n, l.weighting));
                (n, pct)
            });
            zellen.push(cell);
        }
        let end = weighted_average(&pairs);
        rows.push(SchuelerZeile {
            first_name,
            last_name,
            zellen,
            end,
        });
    }

    // --- Ableitungen aus Schema + Daten (alles live) ---
    // Schuljahr aus dem jüngsten Leistungsdatum (August–Juli); ohne Leistungen None —
    // das Präambel fällt dann auf das Exportdatum zurück.
    let schuljahr = leistungen
        .iter()
        .map(|l| l.date.as_str())
        .max()
        .map(schuljahr_of_date);
    let notenwerte = schema_values_best_first(&scheme);
    let ends: Vec<f64> = rows.iter().filter_map(|r| r.end).collect();
    let spiegel: Vec<i64> = notenwerte
        .iter()
        .map(|v| {
            ends.iter()
                .filter(|e| (round_to_step(scheme.step, **e) - v).abs() < 1e-9)
                .count() as i64
        })
        .collect();
    let kpi_avg = mean(&ends).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let kpi_median = median(&ends).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let kpi_leist = leistungen.len().to_string();
    let kpi_n = rows.len().to_string();
    let kpi_pass = match scheme.passing_value {
        Some(pv) if !ends.is_empty() => {
            let passed = ends
                .iter()
                .filter(|e| {
                    is_passed(scheme.kind, Some(pv), round_to_step(scheme.step, **e)) == Some(true)
                })
                .count();
            format!(
                "{} %",
                to_fixed(passed as f64 / ends.len() as f64 * 100.0, 0).replace('.', ",")
            )
        }
        _ => "–".to_string(), // Schema ohne erfasster Bestehensgrenze -> KPI-Karte „–“
    };
    // Ø-Zeile: je Leistung Mittel über die vorhandenen Noten; Endnoten-Ø = KPI-Durchschnitt.
    let oe_zellen: Vec<String> = (0..leistungen.len())
        .map(|i| {
            let werte: Vec<f64> = rows
                .iter()
                .filter_map(|r| r.zellen.get(i).copied().flatten().map(|(n, _)| n))
                .collect();
            mean(&werte).map(fmt_avg_de).unwrap_or_else(|| "–".to_string())
        })
        .collect();
    let oe_end = kpi_avg.clone();

    Ok(ClassExportData {
        class_name,
        subject_name,
        scheme,
        leistungen,
        rows,
        name_mode,
        schuljahr,
        notenwerte,
        spiegel,
        kpi_avg,
        kpi_median,
        kpi_leist,
        kpi_n,
        kpi_pass,
        oe_zellen,
        oe_end,
    })
}

// ---------- Typst-Quellgenerierung ----------

/// Baut die komplette Typst-Quelle: generierte Daten-Präambel + Template-Datei.
fn build_class_typst(
    data: &ClassExportData,
    color_grades: bool,
    stand: &str,
    exportiert_am: &str,
) -> String {
    format!(
        "{}\n{}",
        class_data_prelude(data, color_grades, stand, exportiert_am),
        KLASSENUEBERSICHT_TYP
    )
}

/// Generiert die `#let`-Daten-Präambel für das Template (alle Werte live aus `ClassExportData`).
fn class_data_prelude(
    data: &ClassExportData,
    color_grades: bool,
    stand: &str,
    exportiert_am: &str,
) -> String {
    let scheme = &data.scheme;
    let titel = format!(
        "Notenübersicht {} · Klasse {}",
        data.subject_name, data.class_name
    );
    // Schuljahr: jüngstes Leistungsdatum; Klasse ohne Leistungen -> Exportdatum (ISO aus
    // dem Berlin-Zeitstempel „TT.MM.JJJJ, HH:MM Uhr“ rekonstruiert).
    let stand_iso = format!(
        "{}-{}-{}",
        &exportiert_am[6..10],
        &exportiert_am[3..5],
        &exportiert_am[0..2]
    );
    let schuljahr = data
        .schuljahr
        .clone()
        .unwrap_or_else(|| schuljahr_of_date(&stand_iso));
    // Fußnote aus der Schema-Art abgeleitet (nicht generisch „Notenpunkte 0–15“).
    let skala = format!(
        "{}–{} (Schritt {})",
        fmt_num_de(scheme.min_value, 4),
        fmt_num_de(scheme.max_value, 4),
        fmt_num_de(scheme.step, 4)
    );
    let fussnote = match scheme.kind {
        SchemeKind::Grade => format!(
            "Noten auf der Skala {skala} · Schema „{}“. Endnote: voraussichtlicher gewichteter Schnitt, ungerundet.",
            scheme.name
        ),
        SchemeKind::Points => format!(
            "Notenpunkte auf der Skala {skala} · Schema „{}“. Endnote: voraussichtlicher gewichteter Schnitt, ungerundet.",
            scheme.name
        ),
    };
    // Farbstufen g0..g5 aus dem Schema (color_level, gespiegelt zu SCORE_COLOR_LEVELS);
    // ohne Farb-Toggle alles neutral (ink).
    let stufenfarben: Vec<String> = if color_grades {
        LEVEL_FG.iter().map(|h| hex_rgb_expr(h)).collect()
    } else {
        vec!["rgb(23, 23, 23)".to_string(); LEVEL_FG.len()]
    };
    let level_of = |v: f64| {
        color_level(scheme.kind, scheme.min_value, scheme.max_value, Some(v)).unwrap_or(0)
    };
    let notenfarben: Vec<String> = data
        .notenwerte
        .iter()
        .map(|v| stufenfarben[level_of(*v)].clone())
        .collect();

    let leistungen_t: Vec<String> = data
        .leistungen
        .iter()
        .map(|l| {
            let had_title = l.title.as_ref().is_some_and(|t| !t.trim().is_empty());
            let titel = if had_title {
                l.title.clone().unwrap()
            } else {
                l.kind.clone()
            };
            let mut kopf = format!(
                "{} · Gew. {}",
                fmt_date_de(&l.date),
                fmt_weighting(l.weighting)
            );
            if let Some(m) = l.max {
                kopf.push_str(&format!(" · max. {} P", fmt_num_de(m, 4)));
            } else if had_title {
                // Ohne Punktesystem: statt „max. X P“ die Art der Leistung.
                kopf.push_str(&format!(" · {}", l.kind));
            }
            let max_t = match l.max {
                Some(m) if m.is_finite() => typst_num(m),
                _ => "none".to_string(),
            };
            format!(
                "  (titel: \"{}\", kopf: \"{}\", hat_punkte: {}, max: {}),",
                typst_string_escape(&titel),
                typst_string_escape(&kopf),
                l.max.is_some(),
                max_t,
            )
        })
        .collect();

    let schueler_t: Vec<String> = data
        .rows
        .iter()
        .map(|r| {
            let name = format_student_name(&r.first_name, &r.last_name, data.name_mode);
            let zellen_t: String = r
                .zellen
                .iter()
                .map(|z| match z {
                    None => "(note: none, pct: none, level: 0)".to_string(),
                    Some((note, pct)) => {
                        let pct_t = match pct {
                            Some(p) => format!("\"{}\"", typst_string_escape(&fmt_percent(Some(*p)))),
                            None => "none".to_string(),
                        };
                        format!(
                            "(note: \"{}\", pct: {}, level: {})",
                            typst_string_escape(&fmt_scheme_value(scheme.kind, Some(*note))),
                            pct_t,
                            level_of(*note),
                        )
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            // Einzelnes Element ohne trailing comma wäre in Typst kein Array, sondern
            // das bloße Element — daher immer „(a, b,)“ bzw. „()“ bei leer.
            let zellen_arr = if r.zellen.is_empty() {
                "()".to_string()
            } else {
                format!("({zellen_t},)")
            };
            let (end_t, end_level) = match r.end {
                None => ("none".to_string(), "0".to_string()),
                Some(e) => (
                    format!("\"{}\"", typst_string_escape(&fmt_avg_de(e))),
                    // Farbe nach der auf das Schema-Raster gerundeten App-Note (round_to_step).
                    level_of(round_to_step(scheme.step, e)).to_string(),
                ),
            };
            format!(
                "  (name: \"{}\", zellen: {}, end: {}, end_level: {}),",
                typst_string_escape(&name),
                zellen_arr,
                end_t,
                end_level,
            )
        })
        .collect();

    let notenwerte_t = data
        .notenwerte
        .iter()
        .map(|v| typst_num(*v))
        .collect::<Vec<_>>()
        .join(", ");
    let notenlabels_t = data
        .notenwerte
        .iter()
        .map(|v| format!("\"{}\"", typst_string_escape(&fmt_scheme_value(scheme.kind, Some(*v)))))
        .collect::<Vec<_>>()
        .join(", ");
    let q = |s: &str| format!("\"{}\"", typst_string_escape(s));
    format!(
        "#let titel = {}\n\
         #let stand = {}\n\
         #let schuljahr = {}\n\
         #let exportiert_am = {}\n\
         #let schema_name = {}\n\
         #let fussnote = {}\n\
         #let leistungen = (\n{}\n)\n\
         #let schueler = (\n{}\n)\n\
         #let notenwerte = ({})\n\
         #let notenlabels = ({})\n\
         #let notenfarben = ({})\n\
         #let stufenfarben = ({})\n\
         #let spiegel = ({})\n\
         #let kpi_avg = {}\n\
         #let kpi_median = {}\n\
         #let kpi_leist = {}\n\
         #let kpi_n = {}\n\
         #let kpi_pass = {}\n\
         #let oe_zellen = {}\n\
         #let oe_end = {}\n",
        q(&titel),
        q(stand),
        q(&schuljahr),
        q(exportiert_am),
        q(&scheme.name),
        q(&fussnote),
        leistungen_t.join("\n"),
        schueler_t.join("\n"),
        notenwerte_t,
        notenlabels_t,
        notenfarben.join(", "),
        stufenfarben.join(", "),
        data
            .spiegel
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        q(&data.kpi_avg),
        q(&data.kpi_median),
        q(&data.kpi_leist),
        q(&data.kpi_n),
        q(&data.kpi_pass),
        if data.oe_zellen.is_empty() {
            "()".to_string()
        } else {
            format!(
                "({},)",
                data
                    .oe_zellen
                    .iter()
                    .map(|s| format!("\"{}\"", typst_string_escape(s)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        },
        q(&data.oe_end),
    )
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::score_export::compile_doc;
    use crate::commands::tests::seeded_points_conn;

    /// Gemischte Klasse: Punkte-Leistung (Seed: Klausur 10.01.2024, 2 Aufgaben à 25/15 P),
    /// Direkt-Leistung mit Titel (05.02.2024, Gew. 2) und Durchschnittsleistung
    /// (10.03.2024, Gew. 1, zwei Einzelnoten für Ada), ein Schüler ohne jegliche Note,
    /// Bestehensgrenze 4,0 im Schema „Noten (1-6)“.
    fn mixed_class_conn() -> Connection {
        let conn = seeded_points_conn();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (4, 1, 'Karl', 'Fehl')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, title, weighting, input_mode)
             VALUES (2, 1, '2024-02-05', 'Mündlich', 'Mündliche Prüfung', 2.0, 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 2, 2.0, '2024-02-05'), (1, 2, 2, 5.0, '2024-02-05')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (3, 1, '2024-03-10', 'Mündlich', 1.0, 'average')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 3, 1.0, '2024-03-01'), (1, 1, 3, 2.0, '2024-03-10')",
            [],
        )
        .unwrap();
        conn.execute("UPDATE grading_schemes SET passing_value = 4.0 WHERE id = 1", [])
            .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        conn
    }

    /// Sammelt allen Text aus den gelayouteten Frames (Render-Ebene, nicht nur Quelle).
    fn frame_text(frame: &typst::layout::Frame, out: &mut String) {
        for (_, item) in frame.items() {
            match item {
                typst::layout::FrameItem::Text(t) => out.push_str(t.text.as_str()),
                typst::layout::FrameItem::Group(g) => frame_text(&g.frame, out),
                _ => {}
            }
        }
    }

    #[test]
    fn klassenuebersicht_gemischte_leistungen_und_unvollstaendige_schueler() {
        let conn = mixed_class_conn();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        // Kopf: Titel „Notenübersicht Mathe · Klasse 10a“, Stand = Exportdatum,
        // Schuljahr aus dem jüngsten Leistungsdatum (10.03.2024 -> 2023/24) —
        // KEIN Lehrkraft-Feld, KEIN Kommentar-Abschnitt.
        assert!(src.contains("#let titel = \"Notenübersicht Mathe · Klasse 10a\""), "Titel: {src}");
        assert!(src.contains("#let stand = \"29.11.2026\""));
        assert!(src.contains("#let schuljahr = \"2023/24\""), "Schuljahr: {src}");
        assert!(src.contains("Stand #stand · Schuljahr #schuljahr"));
        assert!(!src.contains("Lehrkraft"), "Lehrkraft-Feld noch da");
        assert!(!src.contains("Kommentare"), "Kommentar-Abschnitt noch da");
        // Footer: echter Export-Zeitpunkt + dynamischer Seitenzähler.
        assert!(src.contains("#let exportiert_am = \"29.11.2026, 10:15 Uhr\""));
        assert!(src.contains("Exportiert am #exportiert_am"));
        assert!(src.contains("Seite #counter(page).display(\"1 / 1\", both: true)"));
        // Fußnote aus der Schema-Art (grade 1–6, Schritt 0,25), nicht generisch 0–15.
        assert!(src.contains("Noten auf der Skala 1–6 (Schritt 0,25) · Schema „Noten (1-6)“"), "Fußnote: {src}");
        assert!(src.contains("Endnote: voraussichtlicher gewichteter Schnitt, ungerundet."));
        // Leistungen: 3 Spalten; Klausur mit max. 40 P, Direkt-/Durchschnitts-Spalten ohne max.
        assert!(src.contains("(titel: \"Klausur\", kopf: \"10.01.2024 · Gew. 1 · max. 40 P\", hat_punkte: true, max: 40)"), "Klausur-Spalte: {src}");
        assert!(src.contains("(titel: \"Mündliche Prüfung\", kopf: \"05.02.2024 · Gew. 2 · Mündlich\", hat_punkte: false, max: none)"), "Direkt-Spalte: {src}");
        assert!(src.contains("(titel: \"Mündlich\", kopf: \"10.03.2024 · Gew. 1\", hat_punkte: false, max: none)"), "Durchschnitts-Spalte: {src}");
        // Schüler: DB-Reihenfolge der Klassenübersicht (last_name NOCASE) — volle Liste (4).
        assert!(src.contains("#let kpi_n = \"4\""));
        assert!(src.contains("#let kpi_leist = \"3\""));
        let pos = |n: &str| src.find(n).unwrap();
        assert!(pos("Fehl, Karl") < pos("Hopper, Grace") && pos("Hopper, Grace") < pos("Lovelace, Ada") && pos("Lovelace, Ada") < pos("Turing, Alan"), "Reihenfolge falsch: {src}");
        // Zellen: Ada Klausur 1,0 mit 100 %, exam2 2,0 ohne pct, exam3 Ø (1,0+2,0)/2 = 1,5.
        assert!(src.contains("(note: \"1,0\", pct: \"100 %\", level: 0)"), "Ada Klausur-Zelle: {src}");
        assert!(src.contains("(note: \"2,0\", pct: none, level: 1)"), "Ada Direkt-Zelle: {src}");
        assert!(src.contains("(note: \"1,5\", pct: none, level: 0)"), "Ada Durchschnitts-Zelle: {src}");
        // Alan: 4,0 (37,5 %, Schwelle inklusiv), 5,0, keine Durchschnittsnote -> leere Zelle.
        assert!(src.contains("(note: \"4,0\", pct: \"37,5 %\", level: 3)"), "Alan Klausur-Zelle: {src}");
        assert!(src.contains("(note: none, pct: none, level: 0)"), "leere Zelle fehlt: {src}");
        // Endnoten: Ada (1·1 + 2·2 + 1,5·1)/4 = 1,625 -> „1,63“; Alan (4,0 + 5·2)/3 = 4,6667 -> „4,67“;
        // Grace/Karl ohne Note -> end none, Anzeige „–“ ohne Farbe.
        assert!(src.contains("end: \"1,63\", end_level: 0"), "Ada Endnote: {src}"); // 1,75 -> g0
        assert!(src.contains("end: \"4,67\", end_level: 4"), "Alan Endnote: {src}"); // 4,67 -> gerundet 4,75 -> g4
        assert_eq!(src.matches("end: none, end_level: 0").count(), 2, "zwei Schüler ohne Endnote: {src}");
        // KPIs: Ø/Median über Endnoten (1,625, 4,6667) = 3,1458 -> „3,15“; Bestehensquote
        // (gerundete App-Noten 1,75 bestanden, 4,75 nicht, Grenze 4,0) = 50 %.
        assert!(src.contains("#let kpi_avg = \"3,15\""), "Ø: {src}");
        assert!(src.contains("#let kpi_median = \"3,15\""));
        assert!(src.contains("#let kpi_pass = \"50 %\""), "Bestehensquote: {src}");
        // Ø-Zeile: je Leistung Mittel der vorhandenen Noten; Endnoten-Ø = KPI-Ø.
        assert!(src.contains("#let oe_zellen = (\"2,50\", \"3,50\", \"1,50\",)"), "Ø-Zeile: {src}");
        assert!(src.contains("#let oe_end = \"3,15\""));
        // Verteilungs-Achse aus dem Schema (1–6 in 0,25-Schritten, 21 Stufen, beste zuerst).
        assert!(src.contains("#let notenwerte = (1, 1.25, 1.5"), "Achse: {src}");
        assert_eq!(data.notenwerte.len(), 21);
        // Zählbasis gerundete App-Note: 1,75 -> 1 Schüler, 4,75 -> 1 Schüler.
        let idx = |v: f64| data.notenwerte.iter().position(|x| (x - v).abs() < 1e-9).unwrap();
        assert_eq!(data.spiegel[idx(1.75)], 1);
        assert_eq!(data.spiegel[idx(4.75)], 1);
        assert_eq!(data.spiegel.iter().sum::<i64>(), 2);
        // Farben aus dem Schema (color_level): g0 #15803d, g4 #c2410c, g5 #b91c1c (Note 6).
        assert!(src.contains("rgb(21, 128, 61)"), "g0 fehlt: {src}");
        assert!(src.contains("rgb(194, 65, 12)"), "g4 fehlt: {src}");
        assert!(src.contains("rgb(185, 28, 28)"), "g5 fehlt: {src}");
        // Matrix mit wiederholtem Header (Seitenumbruch) und Ø-Zeile.
        assert!(src.contains("table.header("), "wiederholter Tabellenkopf fehlt");
        assert!(src.contains("Ø Klasse"));
        // Kompiliert fehlerfrei; Render enthält Endnoten-Labels und „–“.
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc.pages().is_empty());
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000);
        let mut rendered = String::new();
        for page in doc.pages() {
            frame_text(&page.frame, &mut rendered);
        }
        assert!(rendered.contains("1,63"), "Endnote 1,63 fehlt im Render: {rendered}");
        assert!(rendered.contains("4,67"), "Endnote 4,67 fehlt im Render: {rendered}");
        assert!(rendered.contains("50 %"), "Bestehensquote fehlt im Render: {rendered}");
        assert!(!rendered.contains("stufenfarben"), "Funktionsaufruf als Klartext im Render: {rendered}");

        // Manuelle Gegenprüfung: bei CLASSMATE_DUMP_EXPORT werden Quelle + PDF abgelegt.
        if let Ok(dir) = std::env::var("CLASSMATE_DUMP_EXPORT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/klassenuebersicht.typ"), &src).unwrap();
            std::fs::write(format!("{dir}/klassenuebersicht.pdf"), &pdf).unwrap();
        }
    }

    #[test]
    fn export_schreibt_pdf_datei_und_ergaenzt_ende() {
        let conn = mixed_class_conn();
        let dir = std::env::temp_dir().join(format!("classmate-class-pdf-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("notenuebersicht-10a"); // ohne .pdf — wird ergänzt
        let res = export_class_pdf_impl(&conn, target.to_str().unwrap(), 1, "lastFirst", true).unwrap();
        let pdf = std::fs::read(&res.path).unwrap();
        assert!(res.path.ends_with("notenuebersicht-10a.pdf"), "Pfad: {}", res.path);
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kmk_points_schema_leitet_achse_farben_und_kpis_aus_schema_ab() {
        let conn = seeded_points_conn();
        // Klasse auf das Punkte-Schema (KMK 15-0) umstellen — NICHT die 1-6-Skala.
        conn.execute("UPDATE classes SET grading_scheme_id = 2 WHERE id = 1", [])
            .unwrap();
        conn.execute("UPDATE grading_schemes SET passing_value = 5.0 WHERE id = 2", [])
            .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        // Achse: alle Schema-Werte 15..0, beste (15) zuerst — nicht fix 15..0 hartkodiert,
        // sondern aus min/max/step; hier 16 Stufen.
        assert_eq!(data.notenwerte.len(), 16);
        assert_eq!(data.notenwerte[0], 15.0);
        assert_eq!(data.notenwerte[15], 0.0);
        assert!(src.contains("#let notenwerte = (15, 14, 13"), "KMK-Achse: {src}");
        // Fußnote aus der Schema-Art: Notenpunkte 0–15.
        assert!(src.contains("Notenpunkte auf der Skala 0–15 (Schritt 1) · Schema „Punkte (15–0)“"), "Fußnote: {src}");
        // Endnoten: Ada 40/40 = 100 % -> 15 P, Alan 15/40 = 37,5 % -> 3 P, Grace ohne Note.
        assert!(src.contains("end: \"15,00\", end_level: 0"), "Ada: {src}");
        assert!(src.contains("end: \"3,00\", end_level: 4"), "Alan: {src}"); // 3 P -> Qualität 20 % -> g4
        // KPIs: Ø (15+3)/2 = 9 -> „9,00“; Bestehensquote Grenze 5 P: 15 >= 5 bestanden, 3 < 5 nicht -> 50 %.
        assert!(src.contains("#let kpi_avg = \"9,00\""), "Ø: {src}");
        assert!(src.contains("#let kpi_pass = \"50 %\""), "Pass: {src}");
        assert!(src.contains("#let kpi_n = \"3\""), "volle Klassenliste: {src}");
        // Farben: 15 -> g0, 0 -> g5.
        assert!(src.contains("rgb(21, 128, 61)"), "g0 fehlt: {src}");
        assert!(src.contains("rgb(185, 28, 28)"), "g5 fehlt: {src}");
        // Verteilung: 15 -> 1, 3 -> 1.
        assert_eq!(data.spiegel[0], 1);
        assert_eq!(data.spiegel[12], 1); // 15 - 12 = 3
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc.pages().is_empty());
    }

    #[test]
    fn bestehensquote_ohne_grenze_ist_dash() {
        let conn = seeded_points_conn(); // Schema 1 ohne passing_value
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        assert!(src.contains("#let kpi_pass = \"–\""), "ohne Grenze muss „–“ sein: {src}");
        // Aber Ø/Median über die zwei Endnoten (1,0 und 4,0): 2,5 -> „2,50“.
        assert!(src.contains("#let kpi_avg = \"2,50\""), "Ø: {src}");
        assert!(src.contains("#let kpi_median = \"2,50\""));
        let (_doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
    }

    #[test]
    fn klasse_ohne_leistungen_und_ohne_noten_kompiliert() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations().to_latest(&mut conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Deutsch')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10b', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Leer')",
            [],
        )
        .unwrap();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        // Keine Leistungen: KPI „–“, Leistungen 0, Schüler 1; Schuljahr aus dem Exportdatum
        // (29.11.2026 -> 2026/27).
        assert!(src.contains("#let leistungen = (\n\n)"), "leere Leistungen: {src}");
        assert!(src.contains("#let kpi_leist = \"0\""));
        assert!(src.contains("#let kpi_n = \"1\""));
        assert!(src.contains("#let kpi_avg = \"–\""));
        assert!(src.contains("#let kpi_pass = \"–\""));
        assert!(src.contains("#let oe_zellen = ()"));
        assert!(src.contains("#let schuljahr = \"2026/27\""), "Schuljahr-Fallback: {src}");
        // Kompiliert trotzdem fehlerfrei (Matrix nur Name + Endnote).
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc.pages().is_empty());
    }

    #[test]
    fn color_toggle_renders_neutral_colors() {
        let conn = mixed_class_conn();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, false, "29.11.2026", "29.11.2026, 10:15 Uhr");
        assert!(!src.contains("rgb(21, 128, 61)"), "Farbe trotz Toggle noch da: {src}");
        assert!(src.contains("#let stufenfarben = (rgb(23, 23, 23), rgb(23, 23, 23), rgb(23, 23, 23), rgb(23, 23, 23), rgb(23, 23, 23), rgb(23, 23, 23))"), "neutrale Stufenfarben: {src}");
        let (_doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
    }

    #[test]
    fn namensmodus_firstlast_und_viele_schueler_mit_seitenumbruch() {
        let conn = mixed_class_conn();
        // 60 zusätzliche Schüler -> Matrix bricht über Seiten um, Header wiederholt sich.
        for i in 5..65 {
            conn.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (?1, 1, ?2, ?3)",
                params![i, format!("Vor{i:02}"), format!("Nach{i:02}")],
            )
            .unwrap();
        }
        let data = class_export_data_impl(&conn, 1, "firstLast").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        // firstLast: Anzeige „Vorname Nachname“, Sortierung bleibt DB-Reihenfolge.
        assert!(src.contains("name: \"Ada Lovelace\""), "firstLast fehlt: {src}");
        assert!(!src.contains("Lovelace, Ada"), "lastFirst noch da: {src}");
        assert!(src.contains("#let kpi_n = \"64\""), "volle Klassenliste: {src}");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(doc.pages().len() > 1, "erwartet mehrseitig, got {}", doc.pages().len());
        assert!(src.contains("table.header("));
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn export_rejects_unknown_class_empty_path_and_bad_mode() {
        let conn = mixed_class_conn();
        assert!(
            export_class_pdf_impl(&conn, "/tmp/x.pdf", 999, "lastFirst", true)
                .unwrap_err()
                .contains("999")
        );
        assert!(export_class_pdf_impl(&conn, "  ", 1, "lastFirst", true).is_err());
        assert!(export_class_pdf_impl(&conn, "/tmp/x.pdf", 1, "irgendwas", true).is_err());
    }

    #[test]
    fn generated_source_compiles_for_nasty_text() {
        let conn = mixed_class_conn();
        conn.execute(
            "UPDATE exams SET title = '*fett* $x$ #h [b] <l> `r` ~ - / // = \"q\" \\ äöü' WHERE id = 2",
            [],
        )
        .unwrap();
        conn.execute("UPDATE classes SET name = '10# [a] <b>' WHERE id = 1", [])
            .unwrap();
        let data = class_export_data_impl(&conn, 1, "lastFirst").unwrap();
        let src = build_class_typst(&data, true, "29.11.2026", "29.11.2026, 10:15 Uhr");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}

