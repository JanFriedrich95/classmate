//! PDF-Export der Leistungs-Detailansicht (/assessments/[id]) via Typst — konsequent
//! analog zum bestehenden Score-Export (score_export.rs): gleiche Library (typst-pdf,
//! eingebettete Inter-Fonts, lokale Kompilierung), gleiches Seiten-Setup (A4, Kopfzeile
//! ab Seite 2, Fußzeile mit Exportdatum + Seitenzahlen), gleiche Typst-Helfer (prelude,
//! chip_call, sub_line, …) und gleiche Datei-Ablage (write_pdf_file: `.pdf`-Endung
//! ergänzen, Zielverzeichnis anlegen).
//!
//! **Design:**
//! - `export_exam_pdf(target_path, exam_id, name_mode, student_order, color_grades, stichtag)`
//!   stellt ALLE Export-Daten in einem Durchgang als `ExamExportData` zusammen und rendert
//!   daraus die Typst-Quelle. Die Datenbasis sind dieselben read-only Impls wie die
//!   Detailansicht (`exam_point_overview_impl`, `exam_grade_average_impl`) — keine neuen
//!   Queries, keine duplizierte Notenlogik: Summe/Prozent/Note kommen aus der Übersicht
//!   bzw. werden über die isolierte Notenformel (`grading::percent_from_points`) berechnet;
//!   bei 'direct' stammen die Noten aus `grades` (dasselbe LEFT-JOIN-Muster wie
//!   `list_exam_overview`).
//! - **Sortierung:** Primär wird die vom Frontend übergebene `student_order` (sortierte
//!   Schüler-IDs) übernommen — das ist exakt die Reihenfolge der Detailansicht
//!   (`sortStudents` mit `localeCompare("de")`, inkl. Ä/Ö/Ü/ß-Semantik), damit z. B.
//!   „Özdemir“ im PDF an derselben Position steht wie in der UI. Nur wenn die Liste nicht
//!   exakt die Schülermenge der Klasse ist, greift der Rust-Fallback: Sortierung nach
//!   gewähltem Namensmodus mit einer Approximation der deutschen Collation
//!   (`de_collation_key`: case-insensitive, ä/ö/ü → a/o/u, ß → ss).
//! - **Direktnoten (input_mode 'direct'):** dasselbe Template mit bedingten Abschnitten —
//!   das Raster hat keine Aufgaben-Spalten, sondern direkt die Note; die Schwellenspalte
//!   der Notentabelle entfällt (nur Note | Anzahl), Kennzahlen bleiben (Mitgeschrieben
//!   zählt die direkt erfassten Noten).
//!
//! **Layout (eine Seite für 10–15 Schüler mit 4–8 Aufgaben):**
//! - Kopf: Titelzeile „{Art} vom {Datum}“, darunter Laufzeile Klasse · Fach · Art · Datum ·
//!   Gewichtung; Exportdatum nur in der Seitenfußzeile (Titel · Exportdatum · Seite x / y).
//! - KPI-Zeile (Notendurchschnitt, erreichbare Punkte, Mitgeschrieben x/y).
//! - Notenschlüssel MIT Anzahl als eine Tabelle (Note | ab % | Anzahl) in bis zu drei
//!   nebeneinanderliegenden Spaltenblöcken; Zeilen mit Anzahl 0 dezent, > 0 kräftig;
//!   Notenspalte optional mit Notenfarben (color_grades).
//! - Punkte-Raster mit 5er-Gruppierung (kräftigere Linie nach jedem 5. Schüler), „(fehlt)“
//!   bei Schülern ohne Punkte und summarischer Ø-Fußzeile (je Aufgabe Ø Punkte + Erfasst
//!   x/y, Klassendurchschnitt unter Σ/%/Note) — die separate Aufgaben-Statistik entfällt.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::score_export::{
    archived_badge, chip_call, compile_to_pdf, effective_color_expr, level_arrays_typst,
    sub_line, write_pdf_file, PRELUDE,
};
use super::score_format::{
    fmt_date_de, fmt_num_de, fmt_percent, fmt_scheme_value, fmt_weighting_pct, to_fixed,
    typst_escape, typst_string_escape,
};
use super::{
    ExamPointOverviewTask, GradingScheme, class_scheme, exam_effective_thresholds,
    exam_grade_average_impl, exam_point_overview_impl, lock_conn, to_err, valid_date,
    weight_percent_impl,
};
use crate::grading::{InputMode, SchemeKind, average_grade, percent_from_points};
use crate::state::AppState;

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
/// `stichtag`: ISO JJJJ-MM-TT, wird als „Exportdatum“ ausgegeben.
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
    let stichtag = valid_date(stichtag, "Stichtag")?;
    let stichtag_de = fmt_date_de(&stichtag);
    let data = exam_export_data_impl(conn, exam_id, name_mode, student_order)?;
    let typst_source = build_exam_typst(&data, color_grades, &stichtag_de);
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

/// Statistik einer Aufgabe für die Ø-Fußzeile des Punkte-Rasters: Ø der eingetragenen
/// Punkte und Erfasst-Zähler (wie Aufgaben-Statistik der Detailansicht).
pub(crate) struct ExamTaskStat {
    pub avg: Option<f64>,
    pub count: i64,
}

/// Alle Daten für den PDF-Export einer Leistung — zusammengebaut aus den bestehenden
/// read-only Impls der Detailansicht (exam_point_overview_impl, exam_grade_average_impl).
pub(crate) struct ExamExportData {
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    /// Prozentwirkung der Gewichtung im Klassenkontext (wie Kopf der Detailansicht).
    pub weight_percent: Option<f64>,
    pub max_points: Option<f64>,
    pub input_mode: InputMode,
    pub class_name: String,
    pub class_archived: bool,
    pub class_color: Option<String>,
    pub subject_name: String,
    pub subject_color: String,
    pub scheme: GradingScheme,
    /// Effektive Schwellentabelle (pro-Leistungs-Overrides eingerechnet) für den Notenschlüssel.
    pub thresholds: Vec<(f64, f64)>,
    pub tasks: Vec<ExamPointOverviewTask>,
    pub tasks_max_sum: f64,
    /// Notendurchschnitt der Leistung (Mittel der grades mit dieser exam_id).
    pub grade_average: Option<f64>,
    /// Schülerzeilen in Export-Reihenfolge (siehe Modul-Doku zur Sortierung).
    pub rows: Vec<ExamExportRow>,
    /// Aufgabenstatistik (Ø Punkte, Erfasst-Zähler) — als Ø-Fußzeile im Punkte-Raster.
    pub task_stats: Vec<ExamTaskStat>,
    /// Mitgeschriebene Schüler (Note vorhanden) vs. Gesamtzahl.
    pub mitgeschrieben: i64,
    pub total: i64,
    pub name_mode: &'static str,
}

/// Stellt alle Export-Daten in einem Durchgang zusammen. Nutzt `exam_point_overview_impl`
/// (Aufgaben, Schüler, Punkte, Summe, berechnete Note, Schema) und
/// `exam_grade_average_impl` (Notendurchschnitt) — dieselben Impls wie die Detailansicht.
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
    let (class_name, class_archived, class_color, subject_name, subject_color) = conn
        .query_row(
            "SELECT c.name, c.archived, c.color, s.name, s.color
             FROM classes c JOIN subjects s ON s.id = c.subject_id
             WHERE c.id = ?1",
            params![class_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klasse mit der ID {class_id} gefunden."))?;
    // Effektive Schwellentabelle (pro-Leistungs-Overrides bei 'points' + 'grade'-Schema),
    // dieselbe Funktion wie in exam_point_overview_impl.
    let loaded = class_scheme(conn, class_id)?;
    let thresholds = exam_effective_thresholds(&loaded, ov.input_mode, ov.grade1_from, ov.grade6_upto);
    // Prozentwirkung der Gewichtung wie im Kopf der Detailansicht (ersetzt sich selbst).
    let weight_percent = weight_percent_impl(conn, class_id, weighting, None, Some(weighting))?;
    let grade_average = exam_grade_average_impl(conn, exam_id)?;

    let tasks_max_sum = ov
        .tasks
        .iter()
        .map(|t| t.max_points)
        .sum::<f64>();
    // Nenner für den Prozentwert — gleiche Regel wie scheme_value_for_sum_thresholds:
    // exams.max_points, hilfsweise die Summe der Aufgaben-Maxima.
    let denominator = match ov.max_points {
        Some(mp) if mp.is_finite() && mp > 0.0 => Some(mp),
        _ if tasks_max_sum.is_finite() && tasks_max_sum > 0.0 => Some(tasks_max_sum),
        _ => None,
    };
    // Bei 'direct' stehen die Noten in grades (dasselbe Muster wie list_exam_overview);
    // bei 'average' kollabieren die Einzelnoten je Schüler live zum gerundeten
    // Durchschnitt; bei 'points' liefert die Übersicht die berechnete Note direkt.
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

    // Aufgabenstatistik für die Ø-Fußzeile: Ø der eingetragenen Punkte je Aufgabe +
    // Erfasst-Zähler (wie Aufgaben-Statistik der Detailansicht).
    let total = rows.len() as i64;
    let task_stats: Vec<ExamTaskStat> = ov
        .tasks
        .iter()
        .enumerate()
        .map(|(i, _task)| {
            let values: Vec<f64> = rows
                .iter()
                .filter_map(|r| r.points.get(i).copied().flatten())
                .collect();
            let avg = if values.is_empty() {
                None
            } else {
                Some(values.iter().sum::<f64>() / values.len() as f64)
            };
            ExamTaskStat {
                avg,
                count: values.len() as i64,
            }
        })
        .collect();

    Ok(ExamExportData {
        date,
        kind,
        title,
        weighting,
        weight_percent,
        max_points: ov.max_points,
        input_mode: ov.input_mode,
        class_name,
        class_archived,
        class_color,
        subject_name,
        subject_color,
        scheme: ov.scheme,
        thresholds,
        tasks: ov.tasks,
        tasks_max_sum,
        grade_average,
        rows,
        task_stats,
        mitgeschrieben,
        total,
        name_mode,
    })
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
fn format_student_name(first: &str, last: &str, name_mode: &str) -> String {
    if name_mode == "firstLast" {
        format!("{first} {last}")
    } else {
        format!("{last}, {first}")
    }
}

/// Durchschnitt mit zwei Nachkommastellen, deutsches Komma (wie formatAvg der Detailansicht).
fn fmt_avg_de(n: f64) -> String {
    to_fixed(n, 2).replace('.', ",")
}

// ---------- Typst-Quellgenerierung ----------

/// Baut die komplette Typst-Quelle für den Export einer Leistung.
fn build_exam_typst(data: &ExamExportData, color_grades: bool, stichtag_de: &str) -> String {
    // Titel-Deduplizierung wie im Kopf der Detailansicht (ExamHeader): Thema allein,
    // sonst Leistungsart + Datum als Fallback.
    let doc_title = data
        .title
        .clone()
        .unwrap_or_else(|| format!("{} vom {}", data.kind, fmt_date_de(&data.date)));
    let color = effective_color_expr(&data.class_color, &data.subject_color);
    let mut s = exam_prelude(&doc_title, data, stichtag_de);

    // 1. Kopf: Titelzeile „{Art} vom {Datum}“ (bzw. Thema), darunter eine Laufzeile mit
    //    Klasse · Fach · Art · Datum · Gewichtung. Kein Exportdatum im Dokumentkörper —
    //    das steht nur in der Seitenfußzeile.
    s.push_str(&format!("= #dot({color}) {}\n", typst_escape(&doc_title)));
    s.push_str(&format!(
        "#text(size: 9pt, fill: c-muted)[Klasse {}{} · {} · {} · {} · Gewichtung {}]\n",
        typst_escape(&data.class_name),
        archived_badge(data.class_archived),
        typst_escape(&data.subject_name),
        typst_escape(&data.kind),
        typst_escape(&fmt_date_de(&data.date)),
        typst_escape(&fmt_weighting_pct(data.weighting, data.weight_percent)),
    ));

    build_kennzahlen(data, &mut s);
    build_grade_overview(data, color_grades, &mut s);
    build_raster(data, color_grades, &mut s);
    s
}

/// Präambel für den Leistungs-Export: dieselbe Basis wie der Score-Export (A4 hochkant,
/// eingebettete Inter-Fonts, Kopfzeile ab Seite 2), aber mit Fußzeile
/// „Titel · Exportdatum · Seite x / y“ auf jeder Seite.
fn exam_prelude(doc_title: &str, data: &ExamExportData, stichtag_de: &str) -> String {
    let header_line = format!(
        "{doc_title} · Klasse {} · {}",
        data.class_name, data.subject_name
    );
    let footer = format!(
        "{} · Exportdatum: {} · Seite #counter(page).display(\"1 / 1\", both: true)",
        typst_escape(doc_title),
        typst_escape(stichtag_de)
    );
    PRELUDE
        .replace("@LEVELS@", &level_arrays_typst())
        .replace(
            "@TITLE@",
            &typst_string_escape(&format!(
                "ClassMate — Leistung · {doc_title} · Klasse {}",
                data.class_name
            )),
        )
        .replace("@HEADER@", &typst_escape(&header_line))
        .replace("@FOOTER@", &footer)
}

/// Kennzahlenzeile (Abschnitt 2): Notendurchschnitt (2 Dezimalstellen, deutsch), Summe der
/// erreichbaren Punkte, mitgeschriebene vs. Gesamtzahl der Schüler — als gleichförmige
/// Blöcke wie in der Detailansicht.
fn build_kennzahlen(data: &ExamExportData, s: &mut String) {
    let avg = data
        .grade_average
        .map(fmt_avg_de)
        .unwrap_or_else(|| "–".to_string());
    let reachable = match data.max_points {
        Some(mp) if mp.is_finite() && mp > 0.0 => format!("{} P", fmt_num_de(mp, 4)),
        _ if data.tasks_max_sum.is_finite() && data.tasks_max_sum > 0.0 => {
            format!("{} P", fmt_num_de(data.tasks_max_sum, 4))
        }
        _ => "–".to_string(),
    };
    s.push_str("#table(\n  columns: (1fr, 1fr, 1fr),\n");
    for (value, label) in [
        (avg, "Notendurchschnitt"),
        (reachable, "Summe erreichbare Punkte"),
        (format!("{} / {}", data.mitgeschrieben, data.total), "Mitgeschrieben"),
    ] {
        s.push_str(&format!(
            "  table.cell[#text(size: 16pt, weight: \"bold\")[{}]{}],\n",
            typst_escape(&value),
            sub_line(label)
        ));
    }
    s.push_str(")\n");
}

/// Notenschlüssel mit Anzahl (Abschnitt 3): ersetzt die bisher getrennten Tabellen
/// „Notenschlüssel“ und „Notenspiegel“. Eine Tabelle mit den Spalten Note | ab % | Anzahl,
/// als bis zu drei nebeneinanderliegende Spaltenblöcke à ceil(n/3) Rasterstufen aufgeteilt
/// (bei 21 Stufen: 3 Blöcke à 7 Zeilen, also ca. 7–8 Zeilen hoch). Zeilen mit Anzahl 0
/// sind dezent (c-muted), Zeilen mit Anzahl > 0 normal bis kräftig — auch ohne Farbe
/// (Schwarzdruck) lesbar. Die schlechteste Stufe behält die Sonderformulierung „bis 0 %“.
/// Bei gesetztem color_grades trägt die Notenspalte (nur bei Anzahl > 0) die konfigurierten
/// Notenfarben; ohne die Option bleibt alles schwarz. Bei Direkt-/Durchschnittsnoten
/// (kein Punkte-Schema) entfällt die Schwellenspalte — dann nur Note | Anzahl.
fn build_grade_overview(data: &ExamExportData, color_grades: bool, s: &mut String) {
    let mut sorted = data.thresholds.clone();
    sorted.sort_by(|a, b| {
        if data.scheme.kind == SchemeKind::Grade {
            a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });
    let n = sorted.len();
    if n == 0 {
        return;
    }
    let blocks = n.min(3);
    let block_size = n.div_ceil(blocks);
    let with_pct = data.input_mode == InputMode::Points;
    let cells_per_block = if with_pct { 3 } else { 2 };
    let count_of = |v: f64| {
        data.rows
            .iter()
            .filter(|r| r.grade.is_some_and(|g| (g - v).abs() < 1e-9))
            .count() as i64
    };
    let reachable = match data.max_points {
        Some(mp) if mp.is_finite() && mp > 0.0 => fmt_num_de(mp, 4),
        _ => fmt_num_de(data.tasks_max_sum, 4),
    };
    s.push_str("== Notenschlüssel\n");
    s.push_str(&format!(
        "#text(size: 8pt, fill: c-muted)[Schema „{}“ · erreichbare Punkte: {} P]\n",
        typst_escape(&data.scheme.name),
        typst_escape(&reachable)
    ));
    let mut cols = String::from("  columns: (");
    for b in 0..blocks {
        if b > 0 {
            cols.push_str(", ");
        }
        cols.push_str(if with_pct { "auto, 1fr, auto" } else { "auto, auto" });
    }
    cols.push_str("),\n");
    s.push_str(&format!("#table(\n{cols}"));
    // Kopfzeile: Spaltenbeschriftung nur im ersten Block, die übrigen Blöcke leer.
    let mut header = Vec::new();
    for b in 0..blocks {
        if b == 0 {
            if with_pct {
                header.push("hcell([Note])".to_string());
                header.push("hcell-r([ab %])".to_string());
                header.push("hcell-r([Anzahl])".to_string());
            } else {
                header.push("hcell([Note])".to_string());
                header.push("hcell-r([Anzahl])".to_string());
            }
        } else {
            for _ in 0..cells_per_block {
                header.push("hcell([])".to_string());
            }
        }
    }
    s.push_str(&format!("  table.header({}),\n", header.join(", ")));
    let last = n - 1;
    for r in 0..block_size {
        let mut cells: Vec<String> = Vec::new();
        for b in 0..blocks {
            let idx = b * block_size + r;
            if idx >= n {
                for _ in 0..cells_per_block {
                    cells.push("table.cell([])".to_string());
                }
                continue;
            }
            let (value, min_percent) = sorted[idx];
            let count = count_of(value);
            let muted = count == 0;
            let label = fmt_scheme_value(data.scheme.kind, Some(value));
            let note_cell = if muted {
                format!("#text(fill: c-muted)[{}]", typst_escape(&label))
            } else if color_grades {
                chip_call(&data.scheme, Some(value), true)
            } else {
                format!("#text(weight: \"bold\")[{}]", typst_escape(&label))
            };
            cells.push(format!("table.cell(align: center)[{note_cell}]"));
            if with_pct {
                let verb = if idx == last { "bis" } else { "ab" };
                let pct = format!("{verb} {} %", fmt_num_de(min_percent, 4));
                let pct_cell = if muted {
                    format!("#text(size: 8pt, fill: c-muted, features: (\"tnum\",))[{}]", typst_escape(&pct))
                } else {
                    format!("#text(size: 8pt, features: (\"tnum\",))[{}]", typst_escape(&pct))
                };
                cells.push(format!("table.cell(align: right)[{pct_cell}]"));
            }
            let count_cell = if muted {
                format!("#text(size: 8pt, fill: c-muted, features: (\"tnum\",))[{count}]")
            } else {
                format!("#text(size: 8pt, weight: \"bold\", features: (\"tnum\",))[{count}]")
            };
            cells.push(format!("table.cell(align: right)[{count_cell}]"));
        }
        s.push_str(&format!("  {},\n", cells.join(", ")));
    }
    s.push_str(")\n");
}

/// Haupttabelle (Abschnitt 4): Punkteraster mit einer Zeile je Schüler. Spalten: Schülername (im
/// gewählten Namensformat, fehlende Schüler mit „(fehlt)“), je Aufgabe die erreichten Punkte
/// (– bei fehlend), Summe, Prozentwert, Note. Zweite Kopfzeile mit den Max-Punkten je Aufgabe;
/// beide Kopfzeilen wiederholen sich über table.header auf jeder Folgeseite. Nach jedem 5.
/// Schüler eine kräftigere horizontale Linie (5er-Gruppierung). Summarische Fußzeile (table.footer,
/// wiederholt sich je Seite): je Aufgabe Ø Punkte und Erfasst-Zähler (x/y), unter Σ/%/Note der
/// Klassendurchschnitt — die separate Aufgaben-Statistik-Tabelle entfällt damit. Bei vielen
/// Aufgaben werden die Aufgabenspalten auto-skaliert (kleinere Schrift), das Raster bricht
/// nie mitten in einer Zeile um (Zellen sind global unbreakable). Bei Direktnoten ohne
/// Aufgaben-Spalten, dafür Note direkt.
fn build_raster(data: &ExamExportData, color_grades: bool, s: &mut String) {
    let scheme = &data.scheme;
    if data.input_mode == InputMode::Direct || data.input_mode == InputMode::Average {
        s.push_str(if data.input_mode == InputMode::Average {
            "== Noten (Durchschnitt mündlicher Einzelnoten)\n"
        } else {
            "== Noten (direkt erfasst)\n"
        });
        s.push_str("#table(\n  columns: (1fr, 14%),\n  table.header(hcell([Schüler]), hcell-c([Note])),\n");
        for (i, row) in data.rows.iter().enumerate() {
            s.push_str(&format!(
                "  {},\n  table.cell(align: center)[{}],\n",
                name_cell(row, data.name_mode),
                chip_call(scheme, row.grade, color_grades)
            ));
            push_five_group_line(s, i, data.rows.len());
        }
        // table.footer muss im Markup die letzte Zeile sein (wird je Seite unten wiederholt).
        s.push_str(&format!("  table.footer({}),\n", raster_footer_cells(data).0));
        s.push_str(")\n");
        return;
    }

    // Auto-Skalierung der Aufgabenspalten: je mehr Aufgaben, desto kleiner die Zellschrift —
    // das Raster passt so auch mit 8+ Aufgaben in die Breite, ohne umzubrechen.
    let cell_size = if data.tasks.len() <= 5 {
        "8pt"
    } else if data.tasks.len() <= 8 {
        "7pt"
    } else {
        "6pt"
    };
    s.push_str("== Punkte-Raster\n");
    // Spalten: Name, je Aufgabe 1fr, Summe/Prozent/Note rechts.
    let mut cols = String::from("  columns: (20%");
    for _ in &data.tasks {
        cols.push_str(", 1fr");
    }
    cols.push_str(", 9%, 9%, 9%),\n");
    s.push_str(&format!("#table(\n{cols}"));
    // Kopfzeile 1: Schüler + je Aufgabe Nr. (und Kurzname) + Σ/%/Note.
    s.push_str("  table.header(hcell([Schüler])");
    for task in &data.tasks {
        let mut head = format!("#text(size: 7pt)[Aufg. {}]", task.nr);
        if let Some(t) = &task.title
            && !t.is_empty()
        {
            head.push_str(&sub_line(t));
        }
        s.push_str(&format!(", hcell-c([{head}])"));
    }
    s.push_str(", hcell-c([Σ]), hcell-c([%]), hcell-c([Note])");
    // Kopfzeile 2: Max-Punkte je Aufgabe (wird mit table.header ebenfalls wiederholt).
    s.push_str(", hcell([])");
    for task in &data.tasks {
        s.push_str(&format!(
            ", hcell-c([#text(size: 7pt)[max {}]])",
            typst_escape(&fmt_num_de(task.max_points, 4))
        ));
    }
    s.push_str(", hcell([]), hcell([]), hcell([])),\n");

    for (i, row) in data.rows.iter().enumerate() {
        let mut cells = vec![name_cell(row, data.name_mode)];
        for p in &row.points {
            cells.push(format!(
                "table.cell(align: center)[{}]",
                match p {
                    Some(v) => format!(
                        "#text(size: {cell_size}, features: (\"tnum\",))[{}]",
                        typst_escape(&fmt_num_de(*v, 4))
                    ),
                    None => "#ndash".to_string(),
                }
            ));
        }
        cells.push(format!(
            "table.cell(align: right)[{}]",
            match row.sum {
                Some(sum) => format!(
                    "#text(size: {cell_size}, features: (\"tnum\",))[{}]",
                    typst_escape(&fmt_num_de(sum, 4))
                ),
                None => "#ndash".to_string(),
            }
        ));
        cells.push(format!(
            "table.cell(align: right)[{}]",
            match row.percent {
                Some(p) => format!(
                    "#text(size: {cell_size}, features: (\"tnum\",))[{}]",
                    typst_escape(&fmt_percent(Some(p)))
                ),
                None => "#ndash".to_string(),
            }
        ));
        cells.push(format!(
            "table.cell(align: center)[{}]",
            chip_call(scheme, row.grade, color_grades)
        ));
        s.push_str(&format!("  {},\n", cells.join(", ")));
        push_five_group_line(s, i, data.rows.len());
    }
    // Summarische Fußzeile: Ø je Aufgabe (Punkte + Erfasst x/y), Klassendurchschnitt unter
    // Σ/%/Note. table.footer muss im Markup die letzte Zeile sein (wird je Seite wiederholt).
    s.push_str(&format!("  table.footer({}),\n", raster_footer_cells(data).1));
    s.push_str(")\n");
}

/// Summarische Fußzeile des Rasters: „Ø“ in der Namensspalte, je Aufgabe „Ø Punkte (x/y)“,
/// unter Σ/%/Note der Klassendurchschnitt. Liefert (Direkt/Average-Variante, Punkte-Variante).
fn raster_footer_cells(data: &ExamExportData) -> (String, String) {
    let avg_label = |v: Option<f64>| v.map(fmt_avg_de).unwrap_or_else(|| "–".to_string());
    let sum_avg = {
        let vals: Vec<f64> = data.rows.iter().filter_map(|r| r.sum).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.iter().sum::<f64>() / vals.len() as f64)
        }
    };
    let pct_avg = {
        let vals: Vec<f64> = data.rows.iter().filter_map(|r| r.percent).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.iter().sum::<f64>() / vals.len() as f64)
        }
    };
    let head = "table.cell(fill: c-headbg)[#text(size: 8pt, fill: c-headfg, weight: \"bold\")[Ø]]";
    // Direkt-/Durchschnittsnoten: nur Ø-Notendurchschnitt unter der Note.
    let direct = format!(
        "{head}, table.cell(fill: c-headbg, align: center)[#text(size: 8pt, fill: c-headfg)[{}]]",
        typst_escape(&avg_label(data.grade_average))
    );
    // Punkte-Raster: Ø je Aufgabe mit Erfasst-Zähler, dann Σ-Ø, %-Ø, Noten-Ø.
    let mut cells = vec![head.to_string()];
    for stat in &data.task_stats {
        cells.push(format!(
            "table.cell(fill: c-headbg, align: center)[#text(size: 7pt, fill: c-headfg)[{} ({}/{})]]",
            typst_escape(&avg_label(stat.avg)),
            stat.count,
            data.total
        ));
    }
    cells.push(format!(
        "table.cell(fill: c-headbg, align: right)[#text(size: 7pt, fill: c-headfg, features: (\"tnum\",))[{}]]",
        typst_escape(&avg_label(sum_avg))
    ));
    cells.push(format!(
        "table.cell(fill: c-headbg, align: right)[#text(size: 7pt, fill: c-headfg, features: (\"tnum\",))[{}]]",
        typst_escape(&fmt_percent(pct_avg))
    ));
    cells.push(format!(
        "table.cell(fill: c-headbg, align: center)[#text(size: 7pt, fill: c-headfg, weight: \"bold\")[{}]]",
        typst_escape(&avg_label(data.grade_average))
    ));
    (direct, cells.join(", "))
}

/// Kräftigere horizontale Linie nach jedem 5. Schüler (5er-Gruppierung) — nicht nach der
/// letzten Zeile (dort trennt ohnehin die Fußzeile bzw. der Tabellenrand).
fn push_five_group_line(s: &mut String, row_index: usize, row_count: usize) {
    if (row_index + 1).is_multiple_of(5) && row_index + 1 < row_count {
        s.push_str("  table.hline(stroke: 0.9pt + c-headfg),\n");
    }
}

/// Schülernamens-Zelle (fett, im gewählten Namensformat); Schüler ohne Punkte (fehlend)
/// zusätzlich dezent mit „(fehlt)“ — die Datenzellen bleiben Striche.
fn name_cell(row: &ExamExportRow, name_mode: &str) -> String {
    let name = format_student_name(&row.first_name, &row.last_name, name_mode);
    if row.sum.is_none() {
        format!(
            "table.cell[#text(weight: \"bold\")[{}] #text(size: 8pt, fill: c-muted)[{}]]",
            typst_escape(&name),
            typst_escape("(fehlt)")
        )
    } else {
        format!("table.cell[#text(weight: \"bold\")[{}]]", typst_escape(&name))
    }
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
        let src = build_exam_typst(&data, true, "29.11.2026");
        (res.path, pdf, src)
    }

    #[test]
    fn export_points_exam_content_and_structure() {
        let conn = seeded_points_conn();
        // Vierter Schüler ohne jegliche Punkte -> „(fehlt)“ im Raster.
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (4, 1, 'Karl', 'Fehl')",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let (path, pdf, src) = export_seeded(&conn, "lastFirst", None);
        // Kopf: Titelzeile (Fallback Art + Datum) + Laufzeile Klasse · Fach · Art · Datum ·
        // Gewichtung — kein Exportdatum im Körper, das steht nur in der Seitenfußzeile.
        assert!(src.contains("= #dot("), "Überschrift fehlt");
        assert!(src.contains("Klausur vom 10.01.2024"), "Titel-Fallback fehlt");
        assert!(src.contains("Klasse 10a"), "Klasse fehlt");
        assert!(src.contains("Mathe"), "Fach fehlt");
        assert!(src.contains("10.01.2024"), "Leistungsdatum fehlt");
        assert!(src.contains("Klausur"), "Leistungsart fehlt");
        assert!(src.contains("Gewichtung 1"), "Gewichtung fehlt");
        assert!(src.contains("Exportdatum: 29.11.2026"), "Exportdatum in Fußzeile fehlt");
        assert!(src.contains("Seite #counter(page).display"), "Seitenzähler in Fußzeile fehlt");
        assert!(!src.contains("Stichtag"), "„Stichtag“ noch im Template");
        // Kennzahlen: Ø 2,63 (1,0 und 4,25), erreichbare Punkte 40 P, mitgeschrieben 2/4.
        assert!(src.contains("2,63"), "Notendurchschnitt fehlt: {src}");
        assert!(src.contains("40 P"), "Summe erreichbare Punkte fehlt");
        assert!(src.contains("2 \\/ 4"), "Mitgeschrieben fehlt");
        // Notenschlüssel MIT Anzahl (ersetzt Schlüssel- und Notenspiegel-Tabelle): eine
        // Tabelle mit Note | ab % | Anzahl in 3 Spaltenblöcken (21 Stufen à 7 Zeilen).
        assert!(src.contains("== Notenschlüssel"));
        assert!(src.contains("Schema „Noten (1\\-6)“"), "Schema-Name fehlt");
        assert!(src.contains("hcell-r([Anzahl])"), "Anzahl-Spalte fehlt");
        assert!(src.contains("ab 97,5 %"), "Schwelle Note 1 fehlt: {src}");
        assert!(src.contains("bis 0 %"), "Schwelle Note 6 fehlt: {src}");
        // 21 Stufen in 3 Blöcken à 7 Zeilen -> 9 Spalten, 7 Datenzeilen (+ Header).
        assert!(src.contains("columns: (auto, 1fr, auto, auto, 1fr, auto, auto, 1fr, auto)"), "3-Block-Layout fehlt: {src}");
        // Anzahl > 0 kräftig, Anzahl 0 dezent (c-muted).
        assert!(src.contains("weight: \"bold\", features: (\"tnum\",))"), "kräftige Anzahl fehlt");
        assert!(src.contains("fill: c-muted, features"), "dezente 0-Zeilen fehlen");
        // Alte separate Tabellen entfallen.
        assert!(!src.contains("== Notenspiegel"), "Notenspiegel noch da");
        assert!(!src.contains("== Aufgaben-Statistik"), "Aufgaben-Statistik noch da");
        assert!(!src.contains("Mitgeschrieben: 2 von"), "Mitgeschrieben-Zeile noch da");
        // Haupttabelle: table.header (wiederholt sich), Max-Punkte-Kopfzeile, Ø-Fußzeile.
        assert!(src.contains("== Punkte-Raster"));
        assert!(src.contains("table.header("));
        assert!(src.contains("table.footer("), "Ø-Fußzeile fehlt");
        assert!(src.contains("[Ø]"), "Ø-Beschriftung fehlt");
        assert!(src.contains("(2/4)"), "Erfasst-Zähler in Ø-Zeile fehlt: {src}");
        assert!(src.contains("Aufg. 1") && src.contains("max 25"));
        assert!(src.contains("Aufg. 2") && src.contains("max 15"));
        // Fehlender Schüler: „(fehlt)“ in der Namensspalte, Datenzellen bleiben Striche.
        assert!(src.contains("(fehlt)"), "(fehlt)-Kennzeichnung fehlt: {src}");
        // Noten-Chips: Ada 1,0 (g0), Alan 4,25 (g3); Grace/Karl ohne Note -> ndash.
        assert!(src.contains("#chip(\"1,0\", 0)"), "g0-Chip fehlt");
        assert!(src.contains("#chip(\"4,25\", 3)"), "g3-Chip fehlt");
        // Datei: .pdf ergänzt, Magic Bytes.
        assert!(path.ends_with("leistung-test.pdf"), "Pfad: {path}");
        assert!(pdf.starts_with(b"%PDF-") && pdf.len() > 1000);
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
        // Primär: übergebene ID-Reihenfolge wird 1:1 übernommen (hier bewusst "falsch“ rum).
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
        let first = data.rows.first().unwrap();
        assert_eq!(first.first_name, "Ada");
        let src = build_exam_typst(&data, true, "29.11.2026");
        assert!(src.contains("Ada Lovelace"), "firstLast-Anzeige fehlt");
        assert!(!src.contains("Lovelace, Ada"), "lastFirst-Anzeige noch da");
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
        let src = build_exam_typst(&data, true, "29.11.2026");
        // the same template with conditional sections: no task columns / no Schwellenspalte /
        // no Aufgabenstatistik, but note directly + Kennzahlen + Notenschlüssel mit Anzahl.
        assert!(!src.contains("Punkte-Raster"), "Raster bei Direktnoten noch da");
        assert!(!src.contains("hcell-r([ab %])"), "Schwellenspalte bei Direktnoten noch da");
        assert!(!src.contains("Aufgaben-Statistik"), "Statistik bei Direktnoten noch da");
        assert!(src.contains("== Noten (direkt erfasst)"));
        assert!(src.contains("#chip(\"2,0\", 1)"), "Direktnote 2,0 fehlt: {src}");
        assert!(src.contains("#chip(\"4,5\", 4)"), "Direktnote 4,5 fehlt: {src}");
        // Notenschlüssel-Tabelle ohne Schwellenspalte (Note | Anzahl in Blöcken).
        assert!(src.contains("== Notenschlüssel"));
        assert!(src.contains("hcell-r([Anzahl])"));
        // Grace ohne Note -> ndash in der Zeile; Ø = 3,25 in KPI + Ø-Fußzeile; mitgeschrieben 2/3.
        assert!(src.contains("#ndash"));
        assert!(src.contains("3,25"), "Direkt-Ø fehlt");
        assert!(src.contains("2 \\/ 3"), "Mitgeschrieben fehlt");
        let _ = std::fs::remove_dir_all(&dir);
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
        let src = build_exam_typst(&data, true, "29.11.2026");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(doc.pages().len() > 1, "erwartet mehrseitig, got {}", doc.pages().len());
        // Kopfzeilen (beide Zeilen) sind im table.header und wiederholen sich je Seite.
        assert!(src.contains("table.header("));
        // 5er-Gruppierung: 3 Seed-Schüler + 60 neue = 63 Zeilen -> kräftigere Linie nach
        // jedem 5. Schüler, nicht nach der letzten (12×).
        let hlines = src.matches("table.hline(stroke: 0.9pt + c-headfg)").count();
        assert_eq!(hlines, 12, "5er-Linien falsch: {hlines}");
        // Ø-Fußzeile und (fehlt) sind im Raster verankert.
        assert!(src.contains("table.footer("));
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    /// Beispiel-Export fürs Qualitäts-Gate: 12 Schüler, 6 Aufgaben (max je 10 P), ein
    /// fehlender Schüler — Ziel: eine Seite, alle Blöcke auf Seite 1.
    #[test]
    fn example_export_12_students_6_tasks_fits_one_page() {
        let conn = seeded_points_conn();
        // 6 Aufgaben à 10 P (Aufgaben 1+2 bleiben, 3..6 ergänzt; max_points = 60).
        for i in 3..=6 {
            conn.execute(
                "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (?1, 1, ?2, ?3, 10.0)",
                params![i, i, format!("T{i}")],
            )
            .unwrap();
        }
        conn.execute("UPDATE exams SET max_points = 60.0 WHERE id = 1", []).unwrap();
        // 12 Schüler gesamt: 3 bestehende + 9 neue; einer davon ohne Punkte (fehlt).
        for i in 4..=12 {
            conn.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (?1, 1, ?2, ?3)",
                params![i, format!("Vor{i:02}"), format!("Nach{i:02}")],
            )
            .unwrap();
        }
        // Punkte für alle außer Schüler 12 (fehlt) und Grace (bestehend, unvollständig).
        for t in 1..=6 {
            for st in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] {
                let pts = if st == 1 { 10.0 } else { 5.0 };
                if t <= 2 && (st == 1 || st == 2) {
                    continue; // bestehende Punkte aus dem Seed behalten
                }
                if t == 1 && st == 3 {
                    continue; // Grace: nur Aufgabe 1
                }
                conn.execute(
                    "INSERT INTO task_points (task_id, student_id, points) VALUES (?1, ?2, ?3)",
                    params![t, st, pts],
                )
                .unwrap();
            }
        }
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let data = exam_export_data_impl(&conn, 1, "lastFirst", None).unwrap();
        let src = build_exam_typst(&data, true, "29.11.2026");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let pages = doc.pages().len();
        println!("BEISPIEL-EXPORT: Seitenzahl = {pages}");
        assert_eq!(pages, 1, "12 Schüler / 6 Aufgaben sollen auf eine Seite passen");
        // 5er-Linien nach dem 5. und 10. Schüler (nicht nach dem 12. = letzter).
        let hlines = src.matches("table.hline(stroke: 0.9pt + c-headfg)").count();
        println!("BEISPIEL-EXPORT: 5er-Linien = {hlines}");
        assert_eq!(hlines, 2);
        // Ø-Fußzeile mit Erfasst-Zählern (11/12 erfasst, Schüler 12 fehlt).
        assert!(src.contains("(11/12)"), "Erfasst-Zähler fehlt: {src}");
        assert!(src.contains("(fehlt)"), "(fehlt) fehlt: {src}");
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
        let src = build_exam_typst(&data, true, "29.11.2026");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
}
