//! PDF-Export der Leistungs-Detailansicht (/assessments/[id]) als „Leistungsübersicht“
//! via Typst — konsequent analog zum bestehenden Score-Export (score_export.rs): gleiche
//! Library (typst-pdf, eingebettete Inter-Fonts, lokale Kompilierung via compile_to_pdf) und
//! gleiche Datei-Ablage (write_pdf_file: `.pdf`-Endung ergänzen, Zielverzeichnis anlegen).
//!
//! **Template:** eigene Datei `src-tauri/templates/leistungsuebersicht.typ` (per include_str!
//! eingebunden). Rust generiert eine Daten-Präambel (alle `#let`-Werte, live aus der DB) und
//! stellt sie dem Template voran — das Template selbst enthält keine hartkodierten Werte.
//! - `export_exam_pdf(target_path, exam_id, name_mode, student_order, color_grades, stichtag)`
//!   stellt ALLE Export-Daten in einem Durchgang als `ExamExportData` zusammen. Datenbasis
//!   sind dieselben read-only Impls wie die Detailansicht (`exam_point_overview_impl`) —
//!   keine neuen Queries, keine duplizierte Notenlogik: Summe/Prozent/Note kommen aus der
//!   Übersicht bzw. über `percent_from_points`; bei 'direct'/'average' stammen die Noten aus
//!   `grades` (dasselbe LEFT-JOIN-Muster wie `list_exam_overview`).
//! - **Sortierung:** Primär die vom Frontend übergebene `student_order` (sortierte Schüler-IDs,
//!   exakt die Reihenfolge der Detailansicht/Klassenübersicht inkl. de-Collation); nur bei
//!   inplausibler Liste greift der Rust-Fallback (`de_collation_key`, siehe unten). Die Liste
//!   umfasst ALLE Schüler der Klasse (auch ohne Punkte) — n = Klassenliste.
//! - **Schema-Ableitung (keine Hartkodierung):** Alle darstellbaren Notenwerte der Achse
//!   (Notenspiegel, Notenschlüssel), die Farben je Notenwert (gespiegelt zu `color_level` /
//!   SCORE_COLOR_LEVELS — dieselbe Ableitung für KMK-Punkte- und 1–6-Noten-Skalen) und die
//!   Schwellen des Notenschlüssels (effektive Tabelle wie `scheme_value_for_sum_thresholds`,
//!   inkl. pro-Leistungs-Overrides) werden aus dem Grading-Schema der Klasse berechnet. Die
//!   Note je Schüler kommt unverändert aus der Übersicht (Schema-Raster, identische
//!   Rundungslogik wie die App — kein typst-round).
//! - **Schuljahr** im Kopf wird aus dem Datum der Leistung abgeleitet (August–Juli, App-Term-
//!   Logik), nicht aus einem globalen „aktuell“. Der Footer trägt „Exportiert am“ mit dem echten
//!   Export-Zeitpunkt (Europe/Berlin, deutsches Format) und einen dynamischen Seitenzähler.
//! - **Layout:** A4; Punkte-Raster als Tabelle mit `table.header` (wiederholt sich über
//!   Seitenumbrüche); Notenspiegel und Notenschlüssel in unbrechbaren Blöcken. Bonuspunkte
//!   (x > max) werden mit Sternchen markiert, nicht trunkiert.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::score_export::{compile_to_pdf, write_pdf_file};
use super::score_format::{
    color_level, hex_rgb_expr, to_fixed, typst_string_escape, LEVEL_FG, fmt_date_de, fmt_num_de,
    fmt_scheme_value, fmt_weighting,
};
use super::{
    ExamPointOverviewTask, GradingScheme, class_scheme, exam_effective_thresholds,
    exam_point_overview_impl, lock_conn, to_err, valid_date,
};
use crate::grading::{
    InputMode, SchemeKind, average_grade, effective_max_points, is_passed, percent_from_points,
};
use crate::state::AppState;

/// Das Template der Leistungsübersicht (eigene .typ-Datei, differenzierbar vom Score-Export).
const LEISTUNGSUEBERSICHT_TYP: &str = include_str!("../../templates/leistungsuebersicht.typ");

// ---------- Command ----------

/// Ergebnis von `export_exam_pdf`: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamPdfExportResult {
    pub path: String,
}

/// Exportiert die Leistungs-Detailansicht (exam_id) als PDF an `target_path` (in-process
/// via Typst, siehe Modul-Doku). `name_mode`: "lastFirst" („Nachname, Vorname“) oder
/// "firstLast" („Vorname Nachname“) — dasselbe Format wie in der UI. `student_order`:
/// die in der UI angezeigte Reihenfolge der Schüler-IDs (sortStudents, de-Collation) —
/// wird 1:1 übernommen; bei inplausibler Liste Rust-Fallback (siehe Modul-Doku).
/// `stichtag`: ISO JJJJ-MM-TT — wird zur API-Stabilität weiter validiert, erscheint aber nicht
/// mehr im PDF; der Footer trägt stattdessen den echten Export-Zeitpunkt („Exportiert am“).
#[tauri::command]
pub fn export_exam_pdf(
    state: State<'_, AppState>,
    target_path: String,
    exam_id: i64,
    name_mode: String,
    student_order: Option<Vec<i64>>,
    color_grades: bool,
    stichtag: String,
) -> Result<ExamPdfExportResult, String> {
    let conn = lock_conn(&state)?;
    export_exam_pdf_impl(
        &conn,
        &target_path,
        exam_id,
        &name_mode,
        student_order.as_deref(),
        color_grades,
        &stichtag,
    )
}

pub(crate) fn export_exam_pdf_impl(
    conn: &Connection,
    target_path: &str,
    exam_id: i64,
    name_mode: &str,
    student_order: Option<&[i64]>,
    color_grades: bool,
    stichtag: &str,
) -> Result<ExamPdfExportResult, String> {
    if target_path.trim().is_empty() {
        return Err("Zielpfad darf nicht leer sein.".to_string());
    }
    // Stichtag bleibt API-stabil (ipc.ts unverändert) und wird weiter validiert; im PDF
    // steht stattdessen der echte Export-Zeitpunkt in der Fußzeile.
    let _stichtag = valid_date(stichtag, "Stichtag")?;
    let data = exam_export_data_impl(conn, exam_id, name_mode, student_order)?;
    let exportiert_am = export_timestamp_berlin();
    let typst_source = build_exam_typst(&data, color_grades, &exportiert_am);
    let pdf = compile_to_pdf(&typst_source)?;
    let path = write_pdf_file(target_path, &pdf)?;
    Ok(ExamPdfExportResult { path })
}

// ---------- Datenmodell (ExamExportData: alles für den Export in einem Durchgang) ----------

/// Eine Schülerzeile des Exports: Punkte je Aufgabe, Summe, Prozentwert und Note.
pub(crate) struct ExamExportRow {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub points: Vec<Option<f64>>,
    pub sum: Option<f64>,
    pub percent: Option<f64>,
    pub grade: Option<f64>,
}

/// Eine Zeile des Notenschlüssels (beste Note zuerst): Anzeige-Label, Punktintervall und
/// Prozent-Schwelle — direkt aus den effektiven Schema-Schwellen abgeleitet.
pub(crate) struct SchwellenZeile {
    /// Index in `notenwerte`/`notenfarben` (Farbe der Note, gespiegelt zu color_level).
    pub farb_idx: usize,
    pub label: String,
    pub intervall: String,
    pub ab: String,
}

/// Alle Daten für den PDF-Export einer Leistung — zusammengebaut aus den bestehenden
/// read-only Impls der Detailansicht (`exam_point_overview_impl`).
pub(crate) struct ExamExportData {
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    pub class_name: String,
    pub subject_name: String,
    pub scheme: GradingScheme,
    pub tasks: Vec<ExamPointOverviewTask>,
    pub tasks_max_sum: f64,
    /// Schülerzeilen in Export-Reihenfolge (alle Schüler der Klasse, auch ohne Punkte).
    pub rows: Vec<ExamExportRow>,
    /// Mitgeschriebene Schüler (Note vorhanden) vs. Gesamtzahl (Klassenliste).
    pub mitgeschrieben: i64,
    pub total: i64,
    pub name_mode: &'static str,
    // --- aus dem Schema / den Daten abgeleitete Anzeigefelder (live, keine Konstanten) ---
    /// Schuljahr aus dem Leistungsdatum (August–Juli), z. B. „2026/27“.
    pub schuljahr: String,
    /// Alle darstellbaren Schema-Werte, beste Note zuerst (Notenspiegel-Achse/Notenschlüssel).
    pub notenwerte: Vec<f64>,
    /// Anzahl der Mitgeschriebenen je Eintrag von `notenwerte`.
    pub spiegel: Vec<i64>,
    /// Notenschlüssel-Zeilen (beste Note zuerst).
    pub schwellen: Vec<SchwellenZeile>,
    /// Lösungsquote je Aufgabe in % (kaufmännisch gerundet), None wenn nicht berechenbar.
    pub loesung: Vec<Option<i64>>,
    // KPIs (vorformatiert, „–“ wenn nicht berechenbar)
    pub kpi_avg: String,
    pub kpi_median: String,
    pub kpi_std: String,
    pub kpi_pass: String,
    pub kpi_mit: String,
    // Ø-Zeile des Punkte-Rasters (vorformatiert)
    pub oe_aufgaben: Vec<String>,
    pub oe_sum: String,
    pub oe_pct: String,
    pub oe_note: String,
}

/// Stellt alle Export-Daten in einem Durchgang zusammen. Nutzt `exam_point_overview_impl`
/// (Aufgaben, Schüler, Punkte, Summe, berechnete Note, Schema) — dieselbe Impl wie die
/// Detailansicht. KPIs, Notenspiegel, Lösungsquote, Ø-Zeile und Notenschlüssel werden hier
/// live aus diesen Daten und dem Grading-Schema abgeleitet.
fn exam_export_data_impl(
    conn: &Connection,
    exam_id: i64,
    name_mode: &str,
    student_order: Option<&[i64]>,
) -> Result<ExamExportData, String> {
    let name_mode: &'static str = match name_mode {
        "lastFirst" => "lastFirst",
        "firstLast" => "firstLast",
        other => {
            return Err(format!(
                "Unbekannter Namensmodus „{other}“ (erwartet: „lastFirst“ oder „firstLast“)."
            ));
        }
    };
    // Basis: dieselbe read-only Impl wie die Detailansicht — Aufgaben, Schüler mit Punkten,
    // Summe, berechnete Note, Schema, max_points, input_mode, Schwellen-Overrides.
    let ov = exam_point_overview_impl(conn, exam_id)?;
    let (class_id, date, kind, title, weighting) = conn
        .query_row(
            "SELECT class_id, date, kind, title, weighting FROM exams WHERE id = ?1",
            params![exam_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, f64>(4)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."))?;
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
    // Effektive Schwellentabelle (pro-Leistungs-Overrides bei 'points' + 'grade'-Schema),
    // dieselbe Funktion wie in exam_point_overview_impl.
    let loaded = class_scheme(conn, class_id)?;
    let thresholds = exam_effective_thresholds(&loaded, ov.input_mode, ov.grade1_from, ov.grade6_upto);

    let tasks_max_sum = ov
        .tasks
        .iter()
        .map(|t| t.max_points)
        .sum::<f64>();
    // Nenner für den Prozentwert — gleiche Regel wie scheme_value_for_sum_thresholds:
    // immer die Summe der Aufgaben-Maxima (effective_max_points); exams.max_points
    // wird nicht mehr als Nenner gelesen.
    let denominator = effective_max_points(tasks_max_sum);
    // Bei 'direct' stehen die Noten in grades (dasselbe Muster wie list_exam_overview);
    // bei 'average' kollabieren die Einzelnoten je Schüler live zum Durchschnitt;
    // bei 'points' liefert die Übersicht die berechnete Note direkt.
    let direct_grades: HashMap<i64, f64> = if ov.input_mode == InputMode::Direct {
        let mut stmt = conn
            .prepare("SELECT student_id, value FROM grades WHERE exam_id = ?1 AND value IS NOT NULL")
            .map_err(to_err)?;
        stmt.query_map(params![exam_id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)))
            .map_err(to_err)?
            .collect::<Result<HashMap<_, _>, _>>()
            .map_err(to_err)?
    } else {
        HashMap::new()
    };
    let avg_grades: HashMap<i64, f64> = if ov.input_mode == InputMode::Average {
        let mut stmt = conn
            .prepare("SELECT student_id, value FROM grades WHERE exam_id = ?1 AND value IS NOT NULL")
            .map_err(to_err)?;
        let rows = stmt
            .query_map(params![exam_id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
            })
            .map_err(to_err)?;
        let mut by_student: HashMap<i64, Vec<f64>> = HashMap::new();
        for row in rows {
            let (student_id, value) = row.map_err(to_err)?;
            by_student.entry(student_id).or_default().push(value);
        }
        by_student
            .into_iter()
            .filter_map(|(student_id, values)| {
                average_grade(&values).map(|avg| (student_id, avg))
            })
            .collect()
    } else {
        HashMap::new()
    };

    let mut rows: Vec<ExamExportRow> = ov
        .rows
        .iter()
        .map(|r| {
            let percent = r
                .sum
                .and_then(|sum| denominator.and_then(|d| percent_from_points(sum, d)));
            let grade = if ov.input_mode == InputMode::Direct {
                direct_grades.get(&r.student_id).copied()
            } else if ov.input_mode == InputMode::Average {
                avg_grades.get(&r.student_id).copied()
            } else {
                r.grade
            };
            ExamExportRow {
                student_id: r.student_id,
                first_name: r.first_name.clone(),
                last_name: r.last_name.clone(),
                points: r.points.clone(),
                sum: r.sum,
                percent,
                grade,
            }
        })
        .collect();

    // Sortierung: Primär die vom Frontend übergebene Reihenfolge (exakt die UI-Reihenfolge
    // inkl. localeCompare("de")-Semantik) — nur bei inplausibler Liste Rust-Fallback.
    let row_ids: HashSet<i64> = rows.iter().map(|r| r.student_id).collect();
    let order_ids: HashSet<i64> = student_order.iter().flat_map(|o| o.iter().copied()).collect();
    if let Some(order) = student_order
        && order.len() == rows.len()
        && order_ids == row_ids
    {
        let pos: HashMap<i64, usize> = order
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, i))
            .collect();
        rows.sort_by_key(|r| pos[&r.student_id]);
    } else {
        sort_rows_de(&mut rows, name_mode);
    }

    let mitgeschrieben = rows.iter().filter(|r| r.grade.is_some()).count() as i64;
    let total = rows.len() as i64;

    // --- Ableitungen aus Schema + Daten (alles live) ---
    let scheme = &ov.scheme;
    let schuljahr = schuljahr_of_date(&date);
    let notenwerte = schema_values_best_first(scheme);
    let grades: Vec<f64> = rows.iter().filter_map(|r| r.grade).collect();
    let spiegel: Vec<i64> = notenwerte
        .iter()
        .map(|v| rows.iter().filter(|r| r.grade.is_some_and(|g| (g - v).abs() < 1e-9)).count() as i64)
        .collect();
    let schwellen = schwellen_zeilen(scheme, &thresholds, &notenwerte, denominator);
    // Lösungsquote je Aufgabe: Summe Punkte / (Mitgeschriebene × max) × 100, kaufmännisch gerundet.
    let loesung: Vec<Option<i64>> = ov
        .tasks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            if mitgeschrieben > 0 && t.max_points.is_finite() && t.max_points > 0.0 {
                let sum: f64 = rows
                    .iter()
                    .filter_map(|r| r.points.get(i).copied().flatten())
                    .sum();
                let raw = sum / (mitgeschrieben as f64 * t.max_points) * 100.0;
                if raw.is_finite() && raw >= 0.0 {
                    Some((raw + 0.5).floor() as i64)
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect();
    // KPIs über den Noten der Mitgeschriebenen.
    let kpi_avg = mean(&grades).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let kpi_median = median(&grades).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let kpi_std = pop_stddev(&grades).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let kpi_pass = match scheme.passing_value {
        Some(pv) if !grades.is_empty() => {
            let passed = grades
                .iter()
                .filter(|g| is_passed(scheme.kind, Some(pv), **g) == Some(true))
                .count();
            format!(
                "{} %",
                to_fixed(passed as f64 / grades.len() as f64 * 100.0, 0).replace('.', ",")
            )
        }
        _ => "–".to_string(), // Schema ohne erfasster Bestehensgrenze -> KPI-Karte leer
    };
    let kpi_mit = format!("{mitgeschrieben} / {total}");
    // Ø-Zeile: je Aufgabe Mittel der eingetragenen Punktwerte, Summen-Ø, Prozent-Ø, Noten-Ø.
    let oe_aufgaben: Vec<String> = ov
        .tasks
        .iter()
        .enumerate()
        .map(|(i, _task)| {
            let values: Vec<f64> = rows
                .iter()
                .filter_map(|r| r.points.get(i).copied().flatten())
                .collect();
            mean(&values).map(fmt_avg_de).unwrap_or_else(|| "–".to_string())
        })
        .collect();
    let summen: Vec<f64> = rows.iter().filter_map(|r| r.sum).collect();
    let pcts: Vec<f64> = rows.iter().filter_map(|r| r.percent).collect();
    let oe_sum = mean(&summen).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let oe_pct = mean(&pcts).map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let oe_note = kpi_avg.clone();

    Ok(ExamExportData {
        date,
        kind,
        title,
        weighting,
        class_name,
        subject_name,
        scheme: ov.scheme,
        tasks: ov.tasks,
        tasks_max_sum,
        rows,
        mitgeschrieben,
        total,
        name_mode,
        schuljahr,
        notenwerte,
        spiegel,
        schwellen,
        loesung,
        kpi_avg,
        kpi_median,
        kpi_std,
        kpi_pass,
        kpi_mit,
        oe_aufgaben,
        oe_sum,
        oe_pct,
        oe_note,
    })
}

// ---------- Ableitungs-Helfer ----------

/// Schuljahr aus einem ISO-Datum (JJJJ-MM-TT) nach App-Term-Logik (August–Juli):
/// Monat >= August -> „JJJJ/JJJJ+1“, sonst „JJJJ-1/JJJJ“ (z. B. 17.12.2026 -> „2026/27“).
pub(crate) fn schuljahr_of_date(date: &str) -> String {
    let year: i64 = date
        .get(0..4)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let month: i64 = date
        .get(5..7)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1);
    if month >= 8 {
        format!("{year}/{:02}", (year + 1) % 100)
    } else {
        format!("{}/{:02}", year - 1, year % 100)
    }
}

/// Alle darstellbaren Schema-Werte (min_value bis max_value im Schritt `step`), beste Note
/// zuerst — gespiegelt zu distributionAxis im Frontend: 'grade' aufsteigend (beste = kleinste
/// Note zuerst), 'points' absteigend (beste = meiste Punkte zuerst).
pub(crate) fn schema_values_best_first(scheme: &GradingScheme) -> Vec<f64> {
    let steps = if scheme.step > 0.0 {
        ((scheme.max_value - scheme.min_value) / scheme.step).round() as i64
    } else {
        0
    };
    let mut values: Vec<f64> = (0..=steps.max(0))
        .map(|i| scheme.min_value + i as f64 * scheme.step)
        .collect();
    if scheme.kind == SchemeKind::Points {
        values.reverse();
    }
    values
}

/// Arithmetisches Mittel; None bei leerer Menge.
fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let sum: f64 = values.iter().sum();
    let m = sum / values.len() as f64;
    m.is_finite().then_some(m)
}

/// Median; None bei leerer Menge.
fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    let m = if n.is_multiple_of(2) {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    } else {
        v[n / 2]
    };
    m.is_finite().then_some(m)
}

/// Bevölkerungs-Standardabweichung (σ = sqrt(Σ(x-μ)²/n)); None bei leerer Menge.
fn pop_stddev(values: &[f64]) -> Option<f64> {
    let m = mean(values)?;
    let var = values.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / values.len() as f64;
    let s = var.sqrt();
    s.is_finite().then_some(s)
}

/// Echter Export-Zeitpunkt in der Zeitzone Europe/Berlin, deutsches Format
/// („TT.MM.JJJJ, HH:MM Uhr“) — jiff bringt die IANA-Tz gebündelt mit (kein System-tz nötig).
pub(crate) fn export_timestamp_berlin() -> String {
    let now = jiff::ZonedDateTime::now();
    let berlin = match jiff::tz::TimeZone::get("Europe/Berlin") {
        Ok(tz) => now.with_time_zone(tz),
        Err(_) => now,
    };
    berlin.strftime("%d.%m.%Y, %H:%M Uhr").to_string()
}

/// Notenschlüssel-Zeilen aus den effektiven Schema-Schwellen (wie in der App über
/// `scheme_value_for_sum_thresholds`), beste Note zuerst. Punktintervall je Note direkt aus
/// den Schwellen: lo = min_percent/100 × erreichbare Punkte; beste Zeile „ab lo“ (Bonus
/// möglich), Übrige „lo–hi“ mit hi = lo der nächstbesseren Note. Anzeige mit bis zu 4
/// Nachkommastellen, deutsches Komma (wie formatNum der Detailansicht).
fn schwellen_zeilen(
    scheme: &GradingScheme,
    thresholds: &[(f64, f64)],
    notenwerte: &[f64],
    denominator: Option<f64>,
) -> Vec<SchwellenZeile> {
    let mut sorted = thresholds.to_vec();
    sorted.sort_by(|a, b| {
        if scheme.kind == SchemeKind::Grade {
            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });
    sorted
        .iter()
        .enumerate()
        .map(|(i, (value, minp))| {
            let label = fmt_scheme_value(scheme.kind, Some(*value));
            let farb_idx = notenwerte
                .iter()
                .position(|v| (v - value).abs() < 1e-9)
                .unwrap_or(0);
            let intervall = match denominator {
                Some(d) if d.is_finite() && d > 0.0 => {
                    let lo = minp / 100.0 * d;
                    if i == 0 {
                        format!("ab {}", fmt_num_de(lo, 4))
                    } else {
                        let hi = sorted[i - 1].1 / 100.0 * d;
                        format!("{}–{}", fmt_num_de(lo, 4), fmt_num_de(hi, 4))
                    }
                }
                _ => "–".to_string(),
            };
            let ab = format!("ab {} %", fmt_num_de(*minp, 4));
            SchwellenZeile {
                farb_idx,
                label,
                intervall,
                ab,
            }
        })
        .collect()
}

// ---------- Sortierung (Fallback, wenn das Frontend keine ID-Liste übergibt) ----------

/// Approximation von `localeCompare("de", { sensitivity: "base" })` für den Sortierschlüssel:
/// case-insensitive, ä/ö/ü wie a/o/u, ß wie ss (deutsche Collation — „Özdemir“ sortiert wie
/// „Oezdemir“, also vor „Ziegler“; SQLite NOCASE würde „Ö“ nach „Z“ einsortieren).
fn de_collation_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'Ä' | 'ä' => out.push('a'),
            'Ö' | 'ö' => out.push('o'),
            'Ü' | 'ü' => out.push('u'),
            'ß' => out.push_str("ss"),
            other => out.extend(other.to_lowercase()),
        }
    }
    out
}

/// Sortiert die Zeilen im gewählten Namensmodus mit deutscher Collation (Fallback-Pfad —
/// primär wird die UI-Reihenfolge via `student_order` übernommen, siehe Modul-Doku).
fn sort_rows_de(rows: &mut [ExamExportRow], name_mode: &str) {
    let key = |r: &ExamExportRow| {
        let (primary, secondary) = if name_mode == "firstLast" {
            (&r.first_name, &r.last_name)
        } else {
            (&r.last_name, &r.first_name)
        };
        (de_collation_key(primary), de_collation_key(secondary))
    };
    rows.sort_by_key(|r| key(r));
}

/// Schülername im gewählten Namensmodus — gespiegelt zu `formatStudentName` (student-name.ts).
pub(crate) fn format_student_name(first: &str, last: &str, name_mode: &str) -> String {
    if name_mode == "firstLast" {
        format!("{first} {last}")
    } else {
        format!("{last}, {first}")
    }
}

/// Durchschnitt mit zwei Nachkommastellen, deutsches Komma (wie formatAvg der Detailansicht).
pub(crate) fn fmt_avg_de(n: f64) -> String {
    to_fixed(n, 2).replace('.', ",")
}

// ---------- Typst-Quellgenerierung ----------

/// f64 als Typst-Zahl (Rust-Display nutzt nie Exponentschreibweise).
pub(crate) fn typst_num(v: f64) -> String {
    format!("{v}")
}

/// Option<f64> als Typst-Wert: Zahl oder `none`.
fn typst_opt_num(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => typst_num(x),
        _ => "none".to_string(),
    }
}

/// Baut die komplette Typst-Quelle: generierte Daten-Präambel + Template-Datei.
fn build_exam_typst(data: &ExamExportData, color_grades: bool, exportiert_am: &str) -> String {
    format!(
        "{}\n{}",
        exam_data_prelude(data, color_grades, exportiert_am),
        LEISTUNGSUEBERSICHT_TYP
    )
}

/// Generiert die `#let`-Daten-Präambel für das Template (alle Werte live aus `ExamExportData`).
fn exam_data_prelude(data: &ExamExportData, color_grades: bool, exportiert_am: &str) -> String {
    let scheme = &data.scheme;
    // Titel: Thema allein bzw. „Fach-Art · Klasse“ als Fallback (wie der Kopf der Ansicht).
    let titel = match &data.title {
        Some(t) if !t.trim().is_empty() => format!("{} · Klasse {}", t, data.class_name),
        _ => format!(
            "{}-{} · Klasse {}",
            data.subject_name, data.kind, data.class_name
        ),
    };
    let untertitel = format!(
        "{} · Schuljahr {} · Fach {} · Gewichtung {}",
        fmt_date_de(&data.date),
        data.schuljahr,
        data.subject_name,
        fmt_weighting(data.weighting),
    );
    let mit_punkten = !data.tasks.is_empty();
    // Farben je Schema-Wert aus dem aktiven Schema — gleiche Ableitung wie die App-Farbskala
    // (color_level, gespiegelt zu SCORE_COLOR_LEVELS); ohne Farb-Toggle alles neutral.
    let notenfarben: Vec<String> = data
        .notenwerte
        .iter()
        .map(|v| {
            if color_grades
                && let Some(level) = color_level(
                    scheme.kind,
                    scheme.min_value,
                    scheme.max_value,
                    Some(*v),
                )
            {
                hex_rgb_expr(LEVEL_FG[level])
            } else {
                "rgb(23, 23, 23)".to_string()
            }
        })
        .collect();
    let schueler: Vec<String> = data
        .rows
        .iter()
        .map(|r| {
            let name = format_student_name(&r.first_name, &r.last_name, data.name_mode);
            let points = r
                .points
                .iter()
                .map(|p| typst_opt_num(*p))
                .collect::<Vec<_>>()
                .join(", ");
            let note_idx = match r.grade {
                Some(g) => data
                    .notenwerte
                    .iter()
                    .position(|v| (v - g).abs() < 1e-9)
                    .map(|i| i.to_string())
                    .unwrap_or_else(|| "none".to_string()),
                None => "none".to_string(),
            };
            let note_label = fmt_scheme_value(scheme.kind, r.grade);
            format!(
                "  (\"{}\", ({}), {}, {}, {}, \"{}\"),",
                typst_string_escape(&name),
                points,
                typst_opt_num(r.sum),
                typst_opt_num(r.percent),
                note_idx,
                typst_string_escape(&note_label),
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
    let schwellen_t: Vec<String> = data
        .schwellen
        .iter()
        .map(|z| {
            format!(
                "  ({}, \"{}\", \"{}\", \"{}\"),",
                z.farb_idx,
                typst_string_escape(&z.label),
                typst_string_escape(&z.intervall),
                typst_string_escape(&z.ab),
            )
        })
        .collect();
    let loesung_t = data
        .loesung
        .iter()
        .map(|q| q.map(|v| v.to_string()).unwrap_or_else(|| "none".to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    let oe_aufgaben_t = data
        .oe_aufgaben
        .iter()
        .map(|s| format!("\"{}\"", typst_string_escape(s)))
        .collect::<Vec<_>>()
        .join(", ");
    let q = |s: &str| format!("\"{}\"", typst_string_escape(s));
    let maxp_t = data
        .tasks
        .iter()
        .map(|t| typst_num(t.max_points))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "#let titel = {}\n\
         #let untertitel = {}\n\
         #let exportiert_am = {}\n\
         #let schema_name = {}\n\
         #let mit_farbe = {}\n\
         #let mit_punkten = {}\n\
         #let maxp = ({})\n\
         #let total = {}\n\
         #let n = {}\n\
         #let n_mit = {}\n\
         #let schueler = (\n{}\n)\n\
         #let notenwerte = ({})\n\
         #let notenlabels = ({})\n\
         #let notenfarben = ({})\n\
         #let spiegel = ({})\n\
         #let schwellen = (\n{}\n)\n\
         #let loesung = ({})\n\
         #let kpi_avg = {}\n\
         #let kpi_median = {}\n\
         #let kpi_std = {}\n\
         #let kpi_pass = {}\n\
         #let kpi_mit = {}\n\
         #let oe_aufgaben = ({})\n\
         #let oe_sum = {}\n\
         #let oe_pct = {}\n\
         #let oe_note = {}\n",
        q(&titel),
        q(&untertitel),
        q(exportiert_am),
        q(&scheme.name),
        color_grades,
        mit_punkten,
        maxp_t,
        typst_num(data.tasks_max_sum),
        data.total,
        data.mitgeschrieben,
        schueler.join("\n"),
        notenwerte_t,
        notenlabels_t,
        notenfarben.join(", "),
        data
            .spiegel
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        schwellen_t.join("\n"),
        loesung_t,
        q(&data.kpi_avg),
        q(&data.kpi_median),
        q(&data.kpi_std),
        q(&data.kpi_pass),
        q(&data.kpi_mit),
        oe_aufgaben_t,
        q(&data.oe_sum),
        q(&data.oe_pct),
        q(&data.oe_note),
    )
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::score_export::compile_doc;
    use crate::commands::tests::seeded_points_conn;

    /// Exportiert die Seed-Leistung (Klausur, 2 Aufgaben, 3 Schüler) in ein temporäres
    /// Verzeichnis und liefert (Pfad, PDF-Bytes, Typst-Quelle).
    fn export_seeded(
        conn: &Connection,
        name_mode: &str,
        student_order: Option<&[i64]>,
    ) -> (String, Vec<u8>, String) {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "classmate-exam-pdf-test-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("leistung-test"); // ohne .pdf — wird ergänzt
        let res = export_exam_pdf_impl(
            conn,
            target.to_str().unwrap(),
            1,
            name_mode,
            student_order,
            true,
            "2026-11-29",
        )
        .unwrap();
        let pdf = std::fs::read(&res.path).unwrap();
        let data = exam_export_data_impl(conn, 1, name_mode, student_order).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        (res.path, pdf, src)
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

    /// Die Testleistung fürs Qualitäts-Gate: 6 Schüler, 4 Aufgaben à 10 P (total 40),
    /// Nicht-15-Punkte-Schema (Default „Noten (1-6)“), ein Bonus (> max), ein Schüler ohne
    /// Punkte, Bestehensgrenze 4,0 gesetzt. Liefert (Daten, Typst-Quelle, PDF-Dokument).
    fn testleistung() -> (Connection, ExamExportData, String, typst_layout::PagedDocument) {
        let conn = seeded_points_conn();
        // 4 Aufgaben à 10 P (bestehende Aufgaben/Punkte der Seed-Leistung ersetzen).
        conn.execute("DELETE FROM task_points WHERE task_id IN (SELECT id FROM exam_tasks WHERE exam_id = 1)", []).unwrap();
        conn.execute("DELETE FROM exam_tasks WHERE exam_id = 1", []).unwrap();
        for i in 1..=4 {
            conn.execute(
                "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (?1, 1, ?2, ?3, 10.0)",
                params![i, i, format!("Aufgabe {i}")],
            )
            .unwrap();
        }
        // 3 weitere Schüler (6 gesamt); Schüler 6 bleibt ohne Punkte.
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (4, 1, 'Karl', 'Fehl'), (5, 1, 'Eve', 'Null'), (6, 1, 'Ohne', 'Punkte')",
            [],
        )
        .unwrap();
        // Punkte: Ada 10/10/10/12 (Bonus auf Aufg. 4), Alan 10/10/5/5, Grace 8/8/8/8,
        // Karl 5/5/5/5, Eve 2/2/2/2 — alle vollständig außer Schüler 6.
        let punkta = [
            (1, [10.0, 10.0, 10.0, 12.0]),
            (2, [10.0, 10.0, 5.0, 5.0]),
            (3, [8.0, 8.0, 8.0, 8.0]),
            (4, [5.0, 5.0, 5.0, 5.0]),
            (5, [2.0, 2.0, 2.0, 2.0]),
        ];
        for (st, pts) in punkta {
            for (t, p) in pts.iter().enumerate() {
                conn.execute(
                    "INSERT INTO task_points (task_id, student_id, points) VALUES (?1, ?2, ?3)",
                    params![t as i64 + 1, st, p],
                )
                .unwrap();
            }
        }
        // Bestehensgrenze 4,0 im Schema der Klasse (sonst KPI „–“).
        conn.execute("UPDATE grading_schemes SET passing_value = 4.0 WHERE id = 1", [])
            .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        (conn, data, src, doc)
    }

    #[test]
    fn leistungsuebersicht_testleistung_mit_bonus_fehlt_und_bestehensgrenze() {
        let (_conn, data, src, doc) = testleistung();
        // Kopf: Titel „Fach-Art · Klasse“, Untertitel mit Datum, Schuljahr (Jan 2024 ->
        // 2023/24), Fach, Gewichtung — KEIN Lehrkraft-Feld, KEIN Kommentar-Abschnitt.
        assert!(src.contains("#let titel = \"Mathe-Klausur · Klasse 10a\""), "Titel fehlt: {src}");
        assert!(src.contains("10.01.2024 · Schuljahr 2023/24 · Fach Mathe · Gewichtung 1"), "Untertitel: {src}");
        assert!(!src.contains("Lehrkraft"), "Lehrkraft-Feld noch da");
        assert!(!src.contains("Kommentare zur Klausur"), "Kommentar-Abschnitt noch da");
        // Footer: echter Export-Zeitpunkt + dynamischer Seitenzähler.
        assert!(src.contains("#let exportiert_am = \"29.11.2026, 10:15 Uhr\""), "Timestamp-Wert fehlt");
        assert!(src.contains("Exportiert am #exportiert_am"), "Footer-Timestamp fehlt");
        assert!(src.contains("Seite #counter(page).display(\"1 / 1\", both: true)"), "Seitenzähler fehlt");
        // maxp/total live aus den Aufgaben: 4 × 10, total 40.
        assert!(src.contains("#let maxp = (10, 10, 10, 10)"), "maxp fehlt");
        assert!(src.contains("#let total = 40"), "total fehlt");
        // n = Klassenliste (6, auch ohne Punkte), n_mit = 5.
        assert!(src.contains("#let n = 6"));
        assert!(src.contains("#let n_mit = 5"));
        assert!(src.contains("#let kpi_mit = \"5 / 6\""), "Mitgeschrieben-KPI: {src}");
        // KPIs über den Noten der Mitgeschriebenen (1,0 / 2,25 / 2,0 / 3,5 / 5,0):
        // Ø 2,75, Median 2,25, σ 1,38; Bestehensquote 4/5 = 80 % (Grenze 4,0 aus dem Schema).
        assert_eq!(data.kpi_avg, "2,75");
        assert_eq!(data.kpi_median, "2,25");
        assert_eq!(data.kpi_std, "1,38");
        assert_eq!(data.kpi_pass, "80 %");
        assert!(src.contains("#let kpi_pass = \"80 %\""));
        // Notenwerte-Achse aus dem Schema (1–6 in 0,25-Schritten, beste zuerst), 21 Stufen.
        assert_eq!(data.notenwerte.len(), 21);
        assert_eq!(data.notenwerte[0], 1.0);
        assert_eq!(data.notenwerte[20], 6.0);
        assert!(src.contains("#let notenwerte = (1, 1.25, 1.5"));
        // Notenspiegel: Zähler je Schema-Wert (1,0 -> 1; 2,0 -> 1; 2,25 -> 1; 3,5 -> 1; 5,0 -> 1).
        let idx = |v: f64| data.notenwerte.iter().position(|x| (x - v).abs() < 1e-9).unwrap();
        assert_eq!(data.spiegel[idx(1.0)], 1);
        assert_eq!(data.spiegel[idx(2.0)], 1);
        assert_eq!(data.spiegel[idx(2.25)], 1);
        assert_eq!(data.spiegel[idx(3.5)], 1);
        assert_eq!(data.spiegel[idx(5.0)], 1);
        assert_eq!(data.spiegel.iter().sum::<i64>(), 5);
        // Notenschlüssel direkt aus den Schema-Schwellen: Note 1 ab 97,5 % = ab 39 P (total 40).
        let erste = &data.schwellen[0];
        assert_eq!(erste.label, "1,0");
        assert_eq!(erste.ab, "ab 97,5 %");
        assert_eq!(erste.intervall, "ab 39");
        // Zweite Zeile (1,25 ab 92,5 % = 37 P): Intervall bis lo der 1,0 (39).
        assert_eq!(data.schwellen[1].label, "1,25");
        assert_eq!(data.schwellen[1].intervall, "37–39");
        assert!(src.contains("\"ab 97,5 %\""));
        // Farben aus dem Schema (color_level): Note 1,0 -> Stufe 0 -> LEVEL_FG[0] #15803d.
        assert!(src.contains("rgb(21, 128, 61)"), "g0-Farbe fehlt: {src}");
        assert!(src.contains("rgb(185, 28, 28)"), "g5-Farbe fehlt (Note 6): {src}");
        // Bonus: 12 > max 10 -> Sternchen-Markierung im Raster, kein Truncation.
        assert!(src.contains("#de(calc.round(x, digits: 4))#super[\\*]"), "Bonus-Sternchen fehlt");
        assert!(src.contains("\\* enthält Bonuspunkte"), "Bonus-Hinweis fehlt");
        // Schüler ohne Punkte: in der Liste (lastFirst: „Punkte, Ohne“), Zellen „none“.
        assert!(src.contains("\"Punkte, Ohne\", (none, none, none, none), none, none, none"), "fehlender Schüler nicht in der Liste: {src}");
        // Lösungsquote je Aufgabe: 35/50=70, 35/50=70, 30/50=60, 32/50=64 (kaufm. gerundet).
        assert_eq!(data.loesung, vec![Some(70), Some(70), Some(60), Some(64)]);
        // Ø-Zeile: je Aufgabe Mittel der Punktwerte (7 / 7 / 6 / 6,4), Summen-Ø 26,4.
        assert_eq!(data.oe_aufgaben, vec!["7,00", "7,00", "6,00", "6,40"]);
        assert_eq!(data.oe_sum, "26,40");
        assert_eq!(data.oe_note, "2,75");
        // Kompiliert fehlerfrei zu einem PDF-Dokument.
        assert!(!doc.pages().is_empty());
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000);
        // Render-Ebene: Die Noten-Spalte muss die Noten-Labels liefern — ein nicht
        // aufgelöster Funktionsaufruf (z. B. „text(notenfarben.at(…))“ als Klartext)
        // darf nirgends im gerenderten Text landen.
        let mut rendered = String::new();
        for page in doc.pages() {
            frame_text(&page.frame, &mut rendered);
        }
        assert!(rendered.contains("1,0"), "Note 1,0 fehlt im Render: {rendered}");
        assert!(rendered.contains("5,0"), "Note 5,0 fehlt im Render: {rendered}");
        assert!(!rendered.contains("notenfarben"), "Funktionsaufruf als Klartext im Render: {rendered}");
        assert!(!rendered.contains("note_idx"), "unaufgelöster Ausdruck im Render: {rendered}");
        // Quell-Ebene: Content-Blöcke mit Funktionsaufruf brauchen „#“ (Markup-Modus).
        assert!(src.contains("[#text(notenfarben.at(note_idx), weight: \"bold\")[#note_label]]"), "Noten-Zelle ohne # : {src}");
        assert!(src.contains("[#text(weight: \"bold\")[#oe_note]]"), "Ø-Noten-Zelle ohne #: {src}");
        assert!(!src.contains("[text("), "Content-Block mit nacktem Funktionsaufruf: {src}");

        // Manuelle Gegenprüfung: bei CLASSMATE_DUMP_EXPORT werden Quelle + PDF abgelegt.
        if let Ok(dir) = std::env::var("CLASSMATE_DUMP_EXPORT") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(format!("{dir}/leistungsuebersicht.typ"), &src).unwrap();
            std::fs::write(format!("{dir}/leistungsuebersicht.pdf"), &pdf).unwrap();
        }
    }

    #[test]
    fn export_points_exam_content_and_structure() {
        let conn = seeded_points_conn();
        // Vierter Schüler ohne jegliche Punkte -> in der Liste, aber ohne Note.
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (4, 1, 'Karl', 'Fehl')",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let (path, pdf, src) = export_seeded(&conn, "lastFirst", None);
        // Kopf + Footer.
        assert!(src.contains("#let titel = \"Mathe-Klausur · Klasse 10a\""));
        assert!(src.contains("Schuljahr 2023/24")); // 10.01.2024 -> August–Juli-Logik
        assert!(src.contains("#let exportiert_am = \"29.11.2026, 10:15 Uhr\""));
        assert!(src.contains("Exportiert am #exportiert_am"));
        assert!(!src.contains("Lehrkraft") && !src.contains("Kommentare"));
        // KPIs: Ø (1,0 + 4,25)/2 = 2,63; ohne Bestehensgrenze im Schema -> „–“; mit 2 / 4.
        assert!(src.contains("#let kpi_avg = \"2,63\""), "Ø-KPI fehlt: {src}");
        assert!(src.contains("#let kpi_pass = \"–\""), "Bestehensquote ohne Grenze muss „–“ sein");
        assert!(src.contains("#let kpi_mit = \"2 / 4\""), "Mitgeschrieben fehlt");
        // Punkte-Raster mit wiederholtem Header (Seitenumbruch) und Ø-Zeile.
        assert!(src.contains("table.header("), "wiederholter Tabellenkopf fehlt");
        assert!(src.contains("#let maxp = (25, 15)"), "maxp fehlt: {src}");
        assert!(src.contains("#let oe_sum ="), "Ø-Zeile fehlt");
        // Notenspiegel-Achse + Notenschlüssel aus dem Schema, nicht fix 15..0.
        assert!(src.contains("#let notenwerte = (1, 1.25"), "Schema-Achse fehlt: {src}");
        assert!(src.contains("ab 97,5 %"), "Schema-Schwelle fehlt: {src}");
        // Lösungsquote je Aufgabe: Summe Punkte / (Mitgeschriebene × max) × 100, kaufm. gerundet:
        // Aufg. 1: (25+10+20)/(2×25) = 110 %, Aufg. 2: (15+5)/(2×15) = 66,67 % -> 67 %.
        assert!(src.contains("#let loesung = (110, 67)"), "Lösungsquoten: {src}");
        // Datei: .pdf ergänzt, Magic Bytes.
        assert!(path.ends_with("leistung-test.pdf"), "Pfad: {path}");
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000);
    }

    #[test]
    fn export_direct_exam_without_tasks() {
        let conn = seeded_points_conn();
        // Leistung 2 als Direktnoten-Leistung (keine Aufgaben) + direkt erfasste Noten.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode, max_points)
             VALUES (2, 1, '2024-02-01', 'Mündlich', 1.0, 'direct', NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 2, 2.0, '2024-02-01'), (1, 2, 2, 4.5, '2024-02-01')",
            [],
        )
        .unwrap();
        let dir = std::env::temp_dir().join(format!("classmate-exam-pdf-direct-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("direkt");
        let res = export_exam_pdf_impl(&conn, target.to_str().unwrap(), 2, "lastFirst", None, true, "2026-11-29").unwrap();
        let pdf = std::fs::read(&res.path).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        let data = exam_export_data_impl(&conn, 2, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        // Ohne Aufgaben: kein Punkte-Raster mit Aufgabenspalten, keine Lösungsquote, Tabelle nur Name|Note.
        assert!(src.contains("#let mit_punkten = false"), "mit_punkten muss false sein: {src}");
        assert!(src.contains("#let maxp = ()"), "maxp muss leer sein");
        assert!(!src.contains("Lösungsquote je Aufgabe\""), "Lösungsquote bei Direktnoten noch da");
        assert!(src.contains("#let kpi_mit = \"2 / 3\""), "Mitgeschrieben fehlt");
        assert!(src.contains("#let kpi_avg = \"3,25\""), "Direkt-Ø fehlt");
        // Noten direkt: 2,0 und 4,5; Grace ohne Note.
        assert!(src.contains("\"2,0\"") && src.contains("\"4,5\""));
        let (_doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kmk_points_schema_derives_axis_colors_and_key_from_schema() {
        let conn = seeded_points_conn();
        // Klasse auf das Punkte-Schema (KMK 15-0) umstellen — NICHT die 1-6-Skala.
        conn.execute("UPDATE classes SET grading_scheme_id = 2 WHERE id = 1", [])
            .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        // Achse: alle Schema-Werte 15..0, beste (15) zuerst.
        assert_eq!(data.notenwerte.len(), 16);
        assert_eq!(data.notenwerte[0], 15.0);
        assert_eq!(data.notenwerte[15], 0.0);
        assert!(src.contains("#let notenwerte = (15, 14, 13"), "KMK-Achse fehlt: {src}");
        // Notenschlüssel direkt aus den Schema-Schwellen: 15 ab 95 % = ab 38 P (total 40).
        assert_eq!(data.schwellen[0].label, "15");
        assert_eq!(data.schwellen[0].ab, "ab 95 %");
        assert_eq!(data.schwellen[0].intervall, "ab 38");
        // Farben über dieselbe Ableitung wie die App: 15 -> g0 (#15803d), 0 -> g5 (#b91c1c).
        assert!(src.contains("rgb(21, 128, 61)"), "g0 fehlt: {src}");
        assert!(src.contains("rgb(185, 28, 28)"), "g5 fehlt: {src}");
        // Ada 40/40 = 100 % -> 15 Punkte, note_idx 0 (erste Farbe).
        let ada = data.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(ada.grade, Some(15.0));
        assert_eq!(data.spiegel[0], 1);
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc.pages().is_empty());
    }

    #[test]
    fn color_toggle_renders_neutral_colors() {
        let conn = seeded_points_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, false, "29.11.2026, 10:15 Uhr");
        assert!(src.contains("#let mit_farbe = false"));
        assert!(!src.contains("rgb(21, 128, 61)"), "Farbe trotz Toggle noch da: {src}");
        let (_doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
    }

    #[test]
    fn schuljahr_august_to_july_and_berlin_timestamp_format() {
        assert_eq!(schuljahr_of_date("2026-12-17"), "2026/27");
        assert_eq!(schuljahr_of_date("2024-01-10"), "2023/24");
        assert_eq!(schuljahr_of_date("2024-08-01"), "2024/25");
        assert_eq!(schuljahr_of_date("2024-07-31"), "2023/24");
        let ts = export_timestamp_berlin();
        // Format „TT.MM.JJJJ, HH:MM Uhr“ (z. B. „17.12.2026, 17:33 Uhr“).
        let re_ok = ts.len() == 21
            && ts.chars().nth(2) == Some('.')
            && ts.chars().nth(5) == Some('.')
            && ts.chars().nth(10) == Some(',')
            && ts.chars().nth(14) == Some(':')
            && ts.ends_with(" Uhr")
            && ts[..2].chars().all(|c| c.is_ascii_digit())
            && ts[3..5].chars().all(|c| c.is_ascii_digit())
            && ts[6..10].chars().all(|c| c.is_ascii_digit())
            && ts[12..14].chars().all(|c| c.is_ascii_digit())
            && ts[15..17].chars().all(|c| c.is_ascii_digit());
        assert!(re_ok, "Timestamp-Format falsch: {ts:?}");
    }

    #[test]
    fn export_uses_frontend_student_order_and_fallback_sorts_umlauts_de() {
        let conn = seeded_points_conn();
        // Özdemir vs. Ziegler: DB-Reihenfolge (NOCASE) wäre Ziegler < Özdemir (Ö > Z im ASCII),
        // deutsche Collation sortiert Özdemir ~ Oezdemir vor Ziegler.
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (4, 1, 'Ömer', 'Özdemir'), (5, 1, 'Zoe', 'Ziegler')",
            [],
        )
        .unwrap();
        // Primär: übergebene ID-Reihenfolge wird 1:1 übernommen (hier bewusst "falsch" rum).
        let data = exam_export_data_impl(&conn, 1, "lastFirst", Some(&[5, 4, 3, 2, 1])).unwrap();
        let names: Vec<&str> = data.rows.iter().map(|r| r.last_name.as_str()).collect();
        assert_eq!(names, ["Ziegler", "Özdemir", "Hopper", "Turing", "Lovelace"]);
        // Fallback ohne student_order: deutsche Collation — Özdemir vor Ziegler.
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let names: Vec<&str> = data.rows.iter().map(|r| r.last_name.as_str()).collect();
        assert_eq!(names, ["Hopper", "Lovelace", "Özdemir", "Turing", "Ziegler"]);
        // Inplausible Liste (falsche Menge) -> Fallback greift ebenfalls.
        let data = exam_export_data_impl(&conn, 1, "lastFirst", Some(&[1, 2, 3])).unwrap();
        let names: Vec<&str> = data.rows.iter().map(|r| r.last_name.as_str()).collect();
        assert_eq!(names, ["Hopper", "Lovelace", "Özdemir", "Turing", "Ziegler"]);
        // Namensmodus firstLast: Sortierschlüssel Vorname zuerst + Anzeige „Vorname Nachname“.
        let data = exam_export_data_impl(&conn, 1, "firstLast", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        assert!(src.contains("Ada Lovelace"), "firstLast-Anzeige fehlt");
        assert!(!src.contains("Lovelace, Ada"), "lastFirst-Anzeige noch da");
    }

    #[test]
    fn many_students_and_tasks_break_across_pages_with_repeated_header() {
        let conn = seeded_points_conn();
        // 10 Aufgaben und 60 Schüler -> Tabelle muss sauber über Seiten umbrechen.
        for i in 3..=12 {
            conn.execute(
                "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (?1, 1, ?2, ?3, 10.0)",
                params![i, i, format!("Aufgabe {i}")],
            )
            .unwrap();
        }
        for i in 4..64 {
            conn.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (?1, 1, ?2, ?3)",
                params![i, format!("Vor{i:02}"), format!("Nach{i:02}")],
            )
            .unwrap();
            // Alle Aufgaben für jeden Schüler voll erfassen (vollständige Zeilen).
            for t in 1..=12 {
                conn.execute(
                    "INSERT INTO task_points (task_id, student_id, points) VALUES (?1, ?2, 5.0)",
                    params![t, i],
                )
                .unwrap();
            }
        }
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(doc.pages().len() > 1, "erwartet mehrseitig, got {}", doc.pages().len());
        // Tabellenkopf ist im table.header und wiederholt sich je Seite; Notenspiegel und
        // Notenschlüssel sitzen in unbrechbaren Blöcken.
        assert!(src.contains("table.header("));
        assert!(src.contains("#block(breakable: false)"));
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn export_rejects_unknown_exam_empty_path_bad_date_and_bad_mode() {
        let conn = seeded_points_conn();
        assert!(
            export_exam_pdf_impl(&conn, "/tmp/x.pdf", 999, "lastFirst", None, true, "2026-11-29")
                .unwrap_err()
                .contains("999")
        );
        assert!(
            export_exam_pdf_impl(&conn, "  ", 1, "lastFirst", None, true, "2026-11-29").is_err()
        );
        assert!(
            export_exam_pdf_impl(&conn, "/tmp/x.pdf", 1, "lastFirst", None, true, "29.11.2026")
                .is_err()
        );
        assert!(
            export_exam_pdf_impl(&conn, "/tmp/x.pdf", 1, "irgendwas", None, true, "2026-11-29")
                .is_err()
        );
    }

    #[test]
    fn generated_source_compiles_for_nasty_text() {
        let conn = seeded_points_conn();
        conn.execute(
            "UPDATE exams SET title = '*fett* $x$ #h [b] <l> `r` ~ - / // = \"q\" \\ äöü' WHERE id = 1",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE classes SET name = '10# [a] <b>' WHERE id = 1",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026, 10:15 Uhr");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}

