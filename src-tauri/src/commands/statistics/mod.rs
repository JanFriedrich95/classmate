//! Kennzahlen für die Leistungs-Detailansicht (read-only):
//! `exam_statistics` (Klassenstatistik einer Leistung) und `task_statistics`
//! (Statistik je Aufgabe). Die Commands hier sind dünn: Sie lesen die DB-Zellen
//! und rufen die reinen Funktionen in `math` auf — die gesamte Mathematik liegt
//! ohne DB-/State-Zugriff in `math.rs` (mit Unit-Tests).

pub mod math;

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::grading::InputMode;
use crate::state::AppState;

use super::{
    class_scheme, exam_effective_thresholds, exam_exists, lock_conn, to_err,
};
use math::{ExamStatisticsInput, TaskStatisticsInput, compute_exam_statistics, compute_task_statistics};

/// Erfassungsfortschritt einer Leistung: `recorded` = Schüler der Klasse mit stehender
/// Note (grades.value NOT NULL) für diese Arbeit, `total` = Schülerzahl der Klasse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressInfo {
    pub recorded: usize,
    pub total: usize,
}

/// Kennzahlen einer Leistung für die Detailansicht. Notenbasis sind die gerundeten
/// Noten (0,25-Schritte) aus grades.value; Schüler ohne Note (NULL) fließen in keine
/// Kennzahl ein außer `progress.recorded`. Alle `Option`-Felder serialisieren als
/// explizites `null` (wie die bestehenden ipc-Typen).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamStatistics {
    /// Arithmetisches Mittel der gerundeten Noten; null ohne erfasste Note.
    pub grade_average: Option<f64>,
    /// Median der gerundeten Noten (bei gerader Anzahl Mittel der beiden mittleren);
    /// null ohne erfasste Note.
    pub grade_median: Option<f64>,
    /// Anteil der Schüler, die an der Bestehensgrenze des aktiven Schemas bestehen
    /// (0..=1); null ohne erfasste Note.
    pub pass_rate: Option<f64>,
    /// Standardabweichung der gerundeten Noten als Stichprobenschätzer (n-1);
    /// null bei weniger als 2 Noten.
    pub grade_std_dev: Option<f64>,
    /// Note bei exakt 50 % der Maximalpunktzahl (lineare Notenformel, gerundet auf
    /// 0,25); null bei Arbeiten ohne Aufgaben.
    pub grade_at_half_points: Option<f64>,
    /// Summe der Maximumpunkte aller Aufgaben; null bei Arbeiten ohne Aufgaben.
    pub max_points: Option<f64>,
    /// Erfassungsfortschritt (recorded/total) — immer gesetzt.
    pub progress: ProgressInfo,
    /// Summe aller erreichten Punkte / (Aufgaben-Maxima x Schüler mit Punkten) als
    /// Verhältnis 0..1; null bei Arbeiten ohne Aufgaben oder ohne erfasste Punkte.
    pub overall_solution_rate: Option<f64>,
}

/// Kennzahlen einer Aufgabe einer Leistung. Reihenfolge des Vec entspricht der
/// Aufgabenliste (ORDER BY nr, id) — das Frontend liest sie per Index aus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatistics {
    /// Summe der erreichten Punkte / (Maximumpunkte der Aufgabe x Schüler mit
    /// erfasstem Punktwert für diese Aufgabe), 0..1; null wenn kein Schüler einen
    /// Punktwert für diese Aufgabe hat.
    pub solution_rate: Option<f64>,
    /// Korrigierte punktbiseriale Korrelation (Punkte dieser Aufgabe vs.
    /// Gesamtpunktzahl ohne diese Aufgabe); null bei undefinierten Fällen
    /// (Varianz 0, < 2 gültige Paare).
    pub discrimination: Option<f64>,
    /// Maximumpunkte der Aufgabe / Summe aller Aufgaben-Maxima, 0..1.
    pub weight: Option<f64>,
}

/// Lädt die für die Statistik nötigen Kopfdaten der Leistung: Klasse, Erfassungsmodus
/// und pro-Leistungs-Overrides.
fn exam_stats_header(
    conn: &Connection,
    exam_id: i64,
) -> Result<(i64, InputMode, Option<f64>, Option<f64>), String> {
    let (class_id, input_mode_raw, grade1_from, grade6_upto) = conn
        .query_row(
            "SELECT class_id, input_mode, grade1_from, grade6_upto FROM exams WHERE id = ?1",
            params![exam_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                    row.get::<_, Option<f64>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."))?;
    let input_mode = InputMode::parse(&input_mode_raw)
        .ok_or_else(|| format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank."))?;
    Ok((class_id, input_mode, grade1_from, grade6_upto))
}

/// Punktwerte der Arbeit als Lookup (task_id, student_id) -> points.
fn load_points_map(
    conn: &Connection,
    exam_id: i64,
) -> Result<HashMap<(i64, i64), f64>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT p.task_id, p.student_id, p.points
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             WHERE t.exam_id = ?1",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![exam_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(to_err)?;
    let mut map = HashMap::new();
    for row in rows {
        let (task_id, student_id, points) = row.map_err(to_err)?;
        map.insert((task_id, student_id), points);
    }
    Ok(map)
}

pub(crate) fn exam_statistics_impl(
    conn: &Connection,
    exam_id: i64,
) -> Result<ExamStatistics, String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let (class_id, input_mode, grade1_from, grade6_upto) = exam_stats_header(conn, exam_id)?;
    let scheme = class_scheme(conn, class_id)?;
    let effective_thresholds = exam_effective_thresholds(&scheme, input_mode, grade1_from, grade6_upto);
    let tasks_max_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(max_points), 0.0) FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let has_tasks: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM exam_tasks WHERE exam_id = ?1)",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let total_students: usize = conn
        .query_row(
            "SELECT COUNT(*) FROM students WHERE class_id = ?1",
            params![class_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(to_err)? as usize;
    // Noten der Arbeit (value NOT NULL); nicht erfasste Schüler fließen nirgends ein.
    let mut stmt = conn
        .prepare("SELECT value FROM grades WHERE exam_id = ?1 AND value IS NOT NULL")
        .map_err(to_err)?;
    let raw_grades: Vec<f64> = stmt
        .query_map(params![exam_id], |row| row.get::<_, f64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    let recorded = raw_grades.len();
    // Punktwerte: Summe der erreichten Punkte und Schüler mit mindestens einem Wert.
    let points_map = load_points_map(conn, exam_id)?;
    let earned_points_sum: f64 = points_map.values().sum();
    let students_with_any_points: usize = points_map
        .keys()
        .map(|(_, student_id)| *student_id)
        .collect::<HashSet<i64>>()
        .len();
    let input = ExamStatisticsInput {
        raw_grades,
        kind: scheme.kind,
        rounding_mode: scheme.rounding_mode,
        min_value: scheme.min_value,
        max_value: scheme.max_value,
        step: scheme.step,
        scheme_thresholds: scheme.thresholds.clone(),
        effective_thresholds,
        input_mode,
        tasks_max_sum,
        has_tasks,
        total_students,
        recorded,
        earned_points_sum,
        students_with_any_points,
    };
    Ok(compute_exam_statistics(&input))
}

/// Kennzahlen aller Aufgaben einer Leistung (Reihenfolge wie die Aufgabenliste).
pub(crate) fn task_statistics_impl(
    conn: &Connection,
    exam_id: i64,
) -> Result<Vec<TaskStatistics>, String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, max_points FROM exam_tasks WHERE exam_id = ?1 ORDER BY nr, id",
        )
        .map_err(to_err)?;
    let tasks: Vec<(i64, f64)> = stmt
        .query_map(params![exam_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    if tasks.is_empty() {
        return Ok(Vec::new());
    }
    let tasks_max_sum: f64 = tasks.iter().map(|(_, max)| max).sum();
    let points_map = load_points_map(conn, exam_id)?;
    // Gesamtpunktzahl je Schüler über ALLE Aufgaben der Arbeit (für die part-whole-
    // Korrektur: Rest = Gesamtpunktzahl ohne die betrachtete Aufgabe).
    let mut totals: HashMap<i64, f64> = HashMap::new();
    for ((_, student_id), points) in &points_map {
        *totals.entry(*student_id).or_insert(0.0) += points;
    }
    Ok(tasks
        .iter()
        .map(|(task_id, task_max_points)| {
            // Nur Schüler mit erfasstem Punktwert für DIESE Aufgabe.
            let pairs: Vec<(f64, f64)> = points_map
                .iter()
                .filter(|((tid, _), _)| tid == task_id)
                .map(|((_, student_id), points)| {
                    let rest = totals.get(student_id).copied().unwrap_or(0.0) - points;
                    (*points, rest)
                })
                .collect();
            compute_task_statistics(&TaskStatisticsInput {
                task_max_points: *task_max_points,
                tasks_max_sum,
                pairs,
            })
        })
        .collect())
}

/// Kennzahlen einer Leistung für die Detailansicht (Noten-Statistik, Erfassungsfortschritt,
/// Punkt-Kennzahlen). Read-only.
#[tauri::command]
pub fn exam_statistics(
    state: State<'_, AppState>,
    exam_id: i64,
) -> Result<ExamStatistics, String> {
    let conn = lock_conn(&state)?;
    exam_statistics_impl(&conn, exam_id)
}

/// Kennzahlen je Aufgabe einer Leistung (Lösungsquote, Trennschärfe, Gewicht),
/// in der Reihenfolge der Aufgabenliste. Read-only.
#[tauri::command]
pub fn task_statistics(
    state: State<'_, AppState>,
    exam_id: i64,
) -> Result<Vec<TaskStatistics>, String> {
    let conn = lock_conn(&state)?;
    task_statistics_impl(&conn, exam_id)
}
