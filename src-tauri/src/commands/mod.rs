use std::collections::{HashMap, HashSet};
use std::sync::MutexGuard;

use rusqlite::{Connection, OptionalExtension, Row, ffi, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::grading::{
    InputMode, RoundingMode, SchemeKind, average_grade, best_worst_values,
    effective_grade_thresholds, effective_max_points, effective_thresholds,
    is_valid_scheme_value, percent_from_points, value_from_percent, weight_share, weighted_average,
};
use crate::state::AppState;
use crate::terms::{self, Term, term_of_date};

mod backup;
pub use backup::{
    create_backup, delete_entity, deletion_preview, export_csv, reset_database, restore_backup,
};
mod class_export;
mod exam_export;
mod score_export;
mod score_format;
mod statistics;
pub use class_export::export_class_pdf;
pub use exam_export::export_exam_pdf;
pub use score_export::export_score_pdf;
pub use statistics::{exam_statistics, task_statistics};

const MAX_CLASS_NAME_LEN: usize = 100;
const MAX_SUBJECT_NAME_LEN: usize = 100;
const MAX_PERSON_NAME_LEN: usize = 100;
pub(crate) const MAX_EXAM_KIND_LEN: usize = 50;
/// Maximale Länge des Lucide-Icon-Schlüssels (exam_kinds.icon), z. B. 'circle-question-mark'.
pub(crate) const MAX_EXAM_KIND_ICON_LEN: usize = 50;
pub(crate) const MAX_EXAM_TITLE_LEN: usize = 200;
const MAX_TASK_TITLE_LEN: usize = 200;
const MAX_NOTE_LEN: usize = 500;
const MAX_SCHEME_NAME_LEN: usize = 100;
/// Maximale Länge des allgemeinen Schüler-Kommentars (students.comment, Migration 0009).
const MAX_COMMENT_LEN: usize = 2000;

/// Feste Notentypen für Einzelnoten (CHECK-Constraint in Migration 0004).
pub const GRADE_TYPES: [&str; 3] = ["muendlich", "heft", "sonstige"];

/// Feste Farbpalette (Migration 0010) für Fächer und Klassen-Farboverrides — als
/// CSS-Hexcode #RRGGBB. Die UI bietet nur diese Swatches (kein freier Color-Picker), damit
/// Kontraste kontrollierbar bleiben. Spiegelt `COLOR_PALETTE` in src/lib/class-colors.ts;
/// der Backfill in Migration 0010 hartkodiert dieselben Werte (Test
/// `palette_in_migration_sql_matches_color_palette` in migrations.rs hält sie synchron).
/// Alle 600er-Töne: als Farbpunkt auf hellem UND dunklem Hintergrund klar sichtbar.
pub const COLOR_PALETTE: [&str; 10] = [
    "#e11d48", // rot
    "#ea580c", // orange
    "#d97706", // amber
    "#65a30d", // lime
    "#16a34a", // grün
    "#0d9488", // teal
    "#0284c7", // sky
    "#2563eb", // blau
    "#7c3aed", // violett
    "#db2777", // pink
];

/// Validiert einen CSS-Hex-Farbcode im Format #RRGGBB (Groß-/Kleinschreibung egal) und
/// gibt ihn normalisiert (Kleinbuchstaben) zurück. Leer/None -> None (bei classes.color:
/// zurück auf Fachfarbe).
fn valid_hex_color(color: Option<String>, field_label: &str) -> Result<Option<String>, String> {
    let Some(raw) = color else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    // Leer/Whitespace bedeutet „keine Angabe“ (NULL), kein Fehler.
    if trimmed.is_empty() {
        return Ok(None);
    }
    let valid = trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..]
            .bytes()
            .all(|b| b.is_ascii_hexdigit());
    if !valid {
        return Err(format!(
            "{field_label} muss ein Hex-Farbcode im Format #RRGGBB sein (z. B. #2563eb)."
        ));
    }
    Ok(Some(trimmed.to_lowercase()))
}

/// Pflicht-Farbcode (subjects.color ist NOT NULL): wie valid_hex_color, aber Some erwartet.
fn required_hex_color(color: Option<String>) -> Result<String, String> {
    valid_hex_color(color, "Farbe")?
        .ok_or_else(|| "Farbe darf nicht leer sein (Format #RRGGBB).".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Class {
    pub id: i64,
    pub name: String,
    /// Notenschema der Klasse (Bewertungssystem), siehe grading_schemes.
    pub grading_scheme_id: i64,
    /// Archiv-Flag (Migration 0007): archivierte Klassen erscheinen in keinem
    /// Standard-View (Listen, Dashboard, Dropdowns), sondern nur im Archiv-Bereich.
    pub archived: bool,
    /// Fach der Klasse (Migration 0010: eine Klasse = ein Fach, NOT NULL + FK).
    pub subject_id: i64,
    /// Individuelle Farbübersteuerung der Klasse (CSS-Hexcode) — NULL = Fachfarbe
    /// des zugeordneten Fachs (Default), siehe subjects.color.
    pub color: Option<String>,
}

/// Ein Notenschema (Bewertungssystem) inkl. seiner Schwellenzeilen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradingScheme {
    pub id: i64,
    pub name: String,
    /// 'grade' (Noten, kleiner ist besser) oder 'points' (Notenpunkte, größer ist besser).
    pub kind: SchemeKind,
    pub min_value: f64,
    pub max_value: f64,
    pub step: f64,
    /// 'none' oder 'ceil' (Prozentwert vor der Schwellenabfrage aufrunden).
    pub rounding_mode: RoundingMode,
    /// Optionale Bestehensgrenze auf der Skala (Migration 0020); NULL = keine Grenze.
    pub passing_value: Option<f64>,
    /// Schwellenzeilen (value, min_percent), aufsteigend nach value.
    pub thresholds: Vec<SchemeThreshold>,
}

/// Eine Schwellenzeile eines Notenschemas: Wert `value` ab Prozentanteil `min_percent`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemeThreshold {
    pub scheme_id: i64,
    pub value: f64,
    pub min_percent: f64,
}

/// Eingabe für add_grading_scheme / update_grading_scheme (Command-Argumente camelCase).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewGradingScheme {
    pub name: String,
    pub kind: SchemeKind,
    pub min_value: f64,
    pub max_value: f64,
    pub step: f64,
    pub rounding_mode: RoundingMode,
    /// Optionale Bestehensgrenze auf der Skala (Migration 0020); None = keine Grenze.
    pub passing_value: Option<f64>,
    pub thresholds: Vec<NewSchemeThreshold>,
}

/// Eine Schwellenzeile in der Eingabe (ohne scheme_id — die setzt der Command).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSchemeThreshold {
    pub value: f64,
    pub min_percent: f64,
}

/// Auswirkung eines Schema-Wechsels auf die bestehenden Noten einer Klasse
/// (für die Warnung im Edit-Dialog).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemeChangeImpact {
    /// Noten der Klasse insgesamt.
    pub total_grades: i64,
    /// Noten, die im neuen Schema außerhalb des Wertebereichs/Rasters liegen.
    pub out_of_range: i64,
}

/// Aus der DB geladenes Schema: Skala + Schwellen als (value, min_percent)-Paare.
pub(crate) struct LoadedScheme {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) kind: SchemeKind,
    pub(crate) min_value: f64,
    pub(crate) max_value: f64,
    pub(crate) step: f64,
    pub(crate) rounding_mode: RoundingMode,
    pub(crate) passing_value: Option<f64>,
    pub(crate) thresholds: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Student {
    pub id: i64,
    pub class_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Allgemeiner Schüler-Kommentar (Migration 0009); NULL = keiner.
    pub comment: Option<String>,
}

/// Ein Schüler für die Bulk-Anlage. Serde erwartet camelCase-Felder, damit das
/// Frontend (ipc.ts) die gleiche Konvention wie bei den Command-Argumenten hat.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewStudent {
    pub first_name: String,
    pub last_name: String,
}

/// Eine Aufgabe für die Bulk-Anlage. Serde erwartet camelCase-Felder, damit das
/// Frontend (ipc.ts) die gleiche Konvention wie bei den Command-Argumenten hat.
/// Validierung wie beim Einzel-Anlegen (add_exam_task_tx): Titel wird getrimmt
/// (leer -> None), max_points muss endlich und > 0 sein.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewExamTask {
    pub title: Option<String>,
    pub max_points: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subject {
    pub id: i64,
    pub name: String,
    /// Fachfarbe als CSS-Hexcode #RRGGBB (Migration 0010, NOT NULL + CHECK in der DB).
    pub color: String,
    /// Reihenfolge in der Stammdaten-Liste (aufsteigend; bei Gleichstand name). Neue Fächer
    /// landen hinten (MAX(sort_order) + 1); geändert nur über reorder_subjects.
    pub sort_order: i64,
}

/// Eine konfigurierbare Leistungsart (exam_kinds, Migration 0012) — Eintrag des
/// Dropdowns „Leistungsart“. Die Verknüpfung zu Leistungen bleibt der Name als String
/// (exams.kind ist TEXT, kein FK).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamKind {
    pub id: i64,
    pub name: String,
    /// Reihenfolge im Dropdown (aufsteigend; bei Gleichstand name). Neue Arten landen
    /// hinten (MAX(sort_order) + 1).
    pub sort_order: i64,
    /// Lucide-Icon-Schlüssel aus der kuratierten Frontend-Liste (Migration 0014),
    /// z. B. 'file-text'; NULL = neutrales Standard-Icon. Reine Darstellung, kein FK.
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exam {
    pub id: i64,
    /// Fach der Leistung — gelesen aus `classes.subject_id` (Migration 0010: eine Klasse
    /// = ein Fach; die Legacy-Spalte `exams.subject_id` wurde in Migration 0011 entfernt).
    pub subject_id: i64,
    pub class_id: i64,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    /// Gesamtpunktzahl der Arbeit — nur noch DTO/DB-Feld ohne Lesestelle als Nenner:
    /// Der effektive Nenner ist immer die Summe der Aufgaben-Maxima (effective_max_points).
    pub max_points: Option<f64>,
    /// Erfassungsmodus (Migration 0008): 'points' = berechnete Leistung aus Punkten,
    /// 'direct' = einfache Leistung mit direkter Noteneingabe im Raster.
    pub input_mode: InputMode,
    /// Optionale pro-Leistungs-Schwelle „Beste Note ab X %“ (Prozent) — bei input_mode
    /// 'points' für BEIDE Schema-Kinds relevant; NULL = Schema-Default der Klasse.
    /// Der Feldname ist historisch („1 ab“); bei 'points'-Schemata meint er den Best-Anker.
    pub grade1_from: Option<f64>,
    /// Optionale pro-Leistungs-Schwelle „Schlechteste Note bis Y %“ (Prozent) —
    /// Semantik wie grade1_from (historisch „6 bis“).
    pub grade6_upto: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Grade {
    pub id: i64,
    pub class_id: i64,
    pub student_id: i64,
    pub exam_id: Option<i64>,
    pub value: f64,
    pub date: String,
    pub note: Option<String>,
    /// Gewichtung — nur für Einzelnoten relevant (exam_id NULL); bei
    /// Klassenarbeitsnoten bleibt die Gewichtung der Arbeit (exams.weighting) maßgeblich.
    pub weighting: f64,
    /// Notentyp einer Einzelnote: 'muendlich', 'heft' oder 'sonstige'.
    pub grade_type: String,
}

/// Eine Einzelnote (exam_id IS NULL) inkl. Fachname für die Anzeige im Dialog.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndividualGrade {
    pub id: i64,
    pub subject_name: String,
    pub class_id: i64,
    pub student_id: i64,
    pub value: f64,
    pub weighting: f64,
    pub grade_type: String,
    pub date: String,
    pub note: Option<String>,
}

/// Durchschnitts-Zusammenfassung einer Durchschnittsleistung (input_mode 'average'):
/// `raw` = exaktes arithmetisches Mittel der Einzelnoten (ungerundet, gleich `value` der
/// Zelle — die UI zeigt ihn mit zwei Dezimalstellen an), `n_grades` = Anzahl erfasster
/// Einzelnoten.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AverageGradeSummary {
    pub raw: f64,
    pub n_grades: i64,
}

impl AverageGradeSummary {
    fn from_average(avg: f64, n_grades: i64) -> Self {
        Self { raw: avg, n_grades }
    }
}

/// Eine Zeile der Leistungs-Übersicht: `value` ist `None`, wenn noch keine Note vergeben wurde.
/// Bei input_mode 'average' ist `value` die ungerundete Durchschnittsnote und `average`
/// trägt die Details (Rohwert, Anzahl Einzelnoten); ohne erfasste Einzelnote sind beide `None`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamOverviewEntry {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub value: Option<f64>,
    pub average: Option<AverageGradeSummary>,
}

/// Gewichteter Notenschnitt eines Schülers in einem Fach: `average` ist `None`,
/// wenn der Schüler in diesem Fach noch keine Noten über Leistungen hat.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentAverage {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub average: Option<f64>,
}

/// Eine Spalte der Klassen-Übersicht: eine Leistung der Klasse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassOverviewColumn {
    pub exam_id: i64,
    pub subject_id: i64,
    pub subject_name: String,
    pub kind: String,
    pub date: String,
    /// Erfassungsmodus: 'direct'-Spalten sind im Raster direkt editierbar (set_grade),
    /// 'points'-Spalten zeigen die berechnete Note (read-only, Erfassung über die Detailseite).
    pub input_mode: InputMode,
    /// Gewichtung der Leistung für gewichtete Schnitte.
    pub weighting: f64,
    /// Prozentuale Wirkung der Gewichtung im Fach der Klasse:
    /// `weighting / Gesamtgewicht aller Noten des Fachs in der Klasse`
    /// (Klassenarbeits-Gewichtungen + Einzelnoten-Gewichtungen), als Anteil 0..=1.
    /// `None`, wenn die Leistung über `excluded_exam_ids` deaktiviert ist (Szenario-Modus)
    /// oder kein Gesamtgewicht > 0 vorliegt.
    pub weight_percent: Option<f64>,
    /// Titel der Leistung (für Inline-Bearbeitung der Gewichtung via update_exam).
    pub title: Option<String>,
    /// Gesamtpunktzahl der Arbeit — nur noch DTO-Feld (nicht mehr gepflegt); Nenner ist
    /// immer die Summe der Aufgaben-Maxima (effective_max_points).
    pub max_points: Option<f64>,
    /// Pro-Leistungs-Schwelle „Beste Note ab X %“ (Prozent), bei 'points' für beide
    /// Schema-Kinds relevant (Feldname historisch „1 ab“).
    pub grade1_from: Option<f64>,
    /// Pro-Leistungs-Schwelle „Schlechteste Note bis Y %“ (Prozent), Semantik wie grade1_from.
    pub grade6_upto: Option<f64>,
}

/// Eine Raster-Zelle der Klassen-Übersicht: die erfasste Note einer Leistung
/// (`value`) inkl. Kommentar zu dieser Note (`note`, grades.note — NULL = keiner).
/// Bei Durchschnittsleistungen (input_mode 'average') ist `value` die ungerundete
/// Durchschnittsnote und `average` trägt Rohwert/Anzahl Einzelnoten.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassOverviewCell {
    pub value: f64,
    pub note: Option<String>,
    pub average: Option<AverageGradeSummary>,
}

/// Eine Zeile der Klassen-Übersicht: ein Schüler der Klasse mit je einer Note pro Spalte
/// (`values[i]` gehört zu `columns[i]`); `None` = keine Note vergeben. `individual_grades`
/// sind die Einzelnoten des Schülers (keine Raster-Spalten, fließen aber in den Schnitt ein).
/// `average` ist der gewichtete Schnitt über ALLE Noten des Schülers in der Klasse
/// (Klassenarbeitsnoten mit `exams.weighting`, Einzelnoten mit `grades.weighting`,
/// berechnet im Backend via `weighted_average`); `None`, wenn keine Note vorliegt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassOverviewRow {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Allgemeiner Schüler-Kommentar (students.comment); NULL = keiner.
    pub comment: Option<String>,
    pub values: Vec<Option<ClassOverviewCell>>,
    pub individual_grades: Vec<IndividualGrade>,
    pub average: Option<f64>,
}

/// Notenmatrix einer Klasse: Spalten = Leistungen, Zeilen = Schüler.
/// `class_average` ist der gewichtete Klassenschnitt über alle erfassten Noten der
/// Klasse (Klassenarbeiten UND Einzelnoten); `None`, wenn keine Noten vorliegen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassOverview {
    /// Notenschema der Klasse (Bewertungssystem für Anzeige/Sortierung der Werte).
    pub grading_scheme_id: i64,
    pub columns: Vec<ClassOverviewColumn>,
    pub rows: Vec<ClassOverviewRow>,
    pub class_average: Option<f64>,
}

/// Eine Aufgabe einer Leistung (Punktesystem).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamTask {
    pub id: i64,
    pub exam_id: i64,
    pub nr: i64,
    pub title: Option<String>,
    pub max_points: f64,
}

/// Ein eingetragener Punktwert eines Schülers für eine Aufgabe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPoint {
    pub id: i64,
    pub task_id: i64,
    pub student_id: i64,
    pub points: f64,
}

/// Eine Aufgaben-Spalte der Punkte-Übersicht einer Leistung.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamPointOverviewTask {
    pub id: i64,
    pub nr: i64,
    pub title: Option<String>,
    pub max_points: f64,
}

/// Sperrzustand einer Schülerzeile der Leistungs-Detailansicht (Migration 0013):
/// `Locked` = in exam_row_locks gespeichert (readonly im View-Mode), `Complete` =
/// vollständig erfasst, aber (noch) nicht gesperrt, `Incomplete` = unvollständig erfasst.
/// Vollständig heißt: für jede Aufgabe der Leistung existiert ein task_points-Eintrag;
/// bei Leistungen ohne Aufgaben: eine Note (grades) ist gesetzt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RowState {
    Locked,
    Complete,
    Incomplete,
}

/// Eine Schülerzeile der Punkte-Übersicht: `points[i]` gehört zu `tasks[i]` (NULL = nicht
/// eingetragen). `sum` und `grade` sind NULL, solange nicht für alle Aufgaben Punkte vorliegen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamPointOverviewRow {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub points: Vec<Option<f64>>,
    pub sum: Option<f64>,
    pub grade: Option<f64>,
    /// Sperrzustand der Zeile, datenbasiert bei jedem Laden neu ermittelt (siehe RowState).
    pub row_state: RowState,
}

/// EIN Aufruf für die Punkte-Übersicht einer Leistung: Aufgaben als Spalten,
/// Schüler der Klasse als Zeilen mit Punktwerten, Summe und berechneter Note.
/// Die Note wird über das Notenschema der Klasse umgerechnet (Prozentanteil -> Schema-Wert).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamPointOverview {
    pub exam_id: i64,
    pub tasks: Vec<ExamPointOverviewTask>,
    /// Nur noch DTO-Feld (exams.max_points): wird nicht mehr als Nenner gelesen —
    /// effektiver Nenner ist immer die Summe der Aufgaben-Maxima (effective_max_points).
    pub max_points: Option<f64>,
    /// Erfassungsmodus (Migration 0008): 'points' = Punkte-Raster, 'direct' = Noteneingabe
    /// im Klassenraster (hier dann ohne Bedeutung für Aufgaben/Punkte).
    pub input_mode: InputMode,
    /// Gespeicherte pro-Leistungs-Schwellen (NULL = Schema-Defaults), bei
    /// input_mode 'points' für beide Schema-Kinds relevant (Feldnamen historisch).
    pub grade1_from: Option<f64>,
    pub grade6_upto: Option<f64>,
    /// Notenschema der Klasse dieser Leistung (inkl. Schwellen für Anzeige/Notenspiegel).
    pub scheme: GradingScheme,
    /// „Note bei 50 % der Punkte“: Schema-Wert für die Hälfte der Summe der
    /// Aufgaben-Maxima (effektiver Nenner), über dieselbe Umrechnung wie die
    /// Schüler-Noten gerechnet (effektive Schwellen + Rundungsregel des Schemas).
    /// Nur bei input_mode 'points' mit mindestens einer Aufgabe, sonst None
    /// (Frontend zeigt dann keine Kennzahl bzw. „–“).
    pub grade_at_half_points: Option<f64>,
    pub rows: Vec<ExamPointOverviewRow>,
}

/// Eine Schüler-Zeile der Schwellen-Vorschau (`preview_exam_thresholds`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamThresholdPreviewRow {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Summe der ERFASSTEN Punkte über die Aufgaben der Leistung. None, wenn der Schüler
    /// gar keine Punkte erfasst hat; bei unvollständiger Erfassung nur die Summe der
    /// vorhandenen Werte (Prozent/Projektion bleiben dann None).
    pub points_sum: Option<f64>,
    /// Prozentwert (points_sum / tasks_max_sum * 100); None ohne vollständige Erfassung
    /// (oder ohne jegliche Punkte) — analog zur Notenberechnung im Recompute-Pfad.
    pub percent: Option<f64>,
    /// Aktuell GESPEICHERTE Note aus grades (nicht neu berechnet); None, wenn keine Note
    /// für diesen Schüler und diese Leistung existiert.
    pub current_value: Option<f64>,
    /// Projizierte Note mit den übergebenen Ankern (effektive Schwellentabelle +
    /// Rundungsmodus des Schemas); None ohne vollständige Punkteerfassung.
    pub projected_value: Option<f64>,
}

/// Zähler einer Schema-Stufe im Notenspiegel der Schwellen-Vorschau (alt oder neu).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExamThresholdPreviewCount {
    /// Schema-Wert (Stufe), auf aufsteigend nach Schema-Richtung sortiert (beste zuerst).
    pub value: f64,
    /// Anzahl der Schüler mit diesem Wert (nur Schüler MIT Wert zählen).
    pub count: usize,
}

/// Read-only Vorschau einer Notenschlüssel-Anpassung pro Leistung
/// (`preview_exam_thresholds`): projizierte Noten, Notenspiegel und Schnitt für die
/// übergebenen Anker-Overrides, OHNE etwas zu persistieren. Die Anker-Semantik entspricht
/// dem Persistenzpfad (NULL = Schema-Default; Best/Worst-Anker für beide Schema-Kinds).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamThresholdPreview {
    pub exam_id: i64,
    /// Summe der Maximumpunkte aller Aufgaben (effektiver Nenner der Prozentwerte).
    pub tasks_max_sum: f64,
    /// Effektiver Best-Anker nach Schema-Default-Fallback („Beste Note ab X %“;
    /// historisch Feldname „grade1_from“ / „1 ab“).
    pub effective_grade1_from: f64,
    /// Effektiver Worst-Anker nach Schema-Default-Fallback („Schlechteste Note bis Y %“;
    /// historisch Feldname „grade6_upto“ / „6 bis“).
    pub effective_grade6_upto: f64,
    /// Eine Zeile je Schüler der Klasse (Reihenfolge wie in der Punkte-Übersicht).
    pub rows: Vec<ExamThresholdPreviewRow>,
    /// Notenspiegel der GESPEICHERTEN Noten (alt): Zähler je Schema-Stufe, beste Stufe
    /// zuerst; nur Schüler mit einer gespeicherten Note zählen.
    pub distribution_current: Vec<ExamThresholdPreviewCount>,
    /// Notenspiegel der PROJIZIERTEN Noten (neu) mit den übergebenen Ankern.
    pub distribution_projected: Vec<ExamThresholdPreviewCount>,
    /// Notendurchschnitt der gespeicherten Noten (alt): arithmetisches Mittel der auf das
    /// Schema-Raster gerundeten Noten — dieselbe Semantik wie der KPI „Notendurchschnitt“
    /// in exam_statistics (statistics::math::mean über round_to_step-Werten). None ohne
    /// gespeicherte Noten.
    pub average_current: Option<f64>,
    /// Notendurchschnitt der projizierten Noten (neu), gleiche Semantik; None ohne
    /// projizierte Noten (keine vollständige Punkteerfassung).
    pub average_projected: Option<f64>,
    /// Mitgeschrieben-Zähler: Schüler mit einer Punktesumme (mindestens ein erfasster
    /// Punktewert für diese Leistung).
    pub mitgeschrieben: usize,
}

/// Eine anstehende Leistung (Datum heute oder in der Zukunft) für das Dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardUpcomingExam {
    pub exam_id: i64,
    pub class_id: i64,
    pub class_name: String,
    pub subject_name: String,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    /// Erfassungsmodus der Leistung (Migration 0008): 'points' | 'direct' | 'average'.
    pub input_mode: InputMode,
    /// Gesamtpunktzahl der Leistung — nur noch DTO-Feld (nicht mehr gepflegt); für die
    /// Readiness zählt allein `has_tasks`.
    pub max_points: Option<f64>,
    /// Hat die Leistung mindestens eine Aufgabe (EXISTS auf exam_tasks)?
    pub has_tasks: bool,
}

/// Eine vergangene Leistung mit noch fehlenden Noten inkl. Erfassungs-Zähler.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardIncompleteExam {
    pub exam_id: i64,
    pub class_id: i64,
    pub class_name: String,
    pub subject_name: String,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    /// Schüler der Klasse mit erfasster Note.
    pub entered: i64,
    /// Schüler der Klasse insgesamt.
    pub total: i64,
    /// Ganze Tage zwischen exams.date und dem übergebenen today (today - date,
    /// positiv = liegt in der Vergangenheit); UTC-Tagesrechnung wie dayDiff im Frontend.
    pub days_since: i64,
    /// Fehlende Noten (total - entered).
    pub missing: i64,
}

/// Eine Klasse des Dashboards: Schülerzahl, gewichteter Klassenschnitt und
/// Farbkennzeichnung (Fach der Klasse + individuelle Übersteuerung, Migration 0010).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardClass {
    pub class_id: i64,
    pub name: String,
    /// Notenschema der Klasse (Bewertungssystem für die Anzeige des Schnitts).
    pub grading_scheme_id: i64,
    /// Fach der Klasse (classes.subject_id, Migration 0010).
    pub subject_id: i64,
    /// Individuelle Farbübersteuerung der Klasse (NULL = Fachfarbe des Fachs).
    pub color: Option<String>,
    pub student_count: i64,
    /// Gewichteter Klassenschnitt über alle Noten der Klasse (KA + Einzelnoten);
    /// `None`, wenn keine Noten vorliegen.
    pub class_average: Option<f64>,
}

/// Eine zuletzt erfasste Note (Klassenarbeits- oder Einzelnote) für das Dashboard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardRecentGrade {
    pub grade_id: i64,
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub class_id: i64,
    pub class_name: String,
    pub subject_name: String,
    pub exam_id: Option<i64>,
    /// Art der Leistung bei Klassenarbeitsnoten (exams.kind), sonst der Notentyp
    /// der Einzelnote (grades.grade_type: 'muendlich' | 'heft' | 'sonstige').
    pub kind: String,
    pub value: f64,
    pub date: String,
}

/// Notenbasis einer aktiven Klasse für den Dashboard-Hinweisstreifen: Noten je
/// Leistungsart. Zählen nur Noten des Halbjahres, das aus `today` abgeleitet wird,
/// wenn das Halbjahres-Feature aktiv ist; sonst alle Noten (Datumbezug: grades.date,
/// nicht exams.date).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeBasis {
    pub class_id: i64,
    /// Noten je Leistungsart (nur count > 0), sortiert nach name — die sichtbare
    /// Reihenfolge nach den Stammdaten-Leistungsarten (exam_kinds) macht das Frontend.
    pub kinds: Vec<GradeBasisKind>,
    /// Schülerzahl der Klasse (wie in DashboardClass.student_count).
    pub student_count: i64,
}

/// Eine Leistungsart mit ihrer Notenzahl in der Notenbasis einer Klasse.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradeBasisKind {
    /// Leistungsart der zugehörigen Leistung (exams.kind) bzw. Notentyp der
    /// Einzelnote (grades.grade_type, wenn exam_id NULL).
    pub name: String,
    pub count: i64,
}

/// Summe der erfassten Minuten je Zeiterfassungs-Kategorie für eine Kalenderwoche.
/// Die Farbe fehlt bewusst — die Farbauflösung macht das Frontend über die
/// Kategorie-Verwaltung (time_categories per Name, Namen sind UNIQUE).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardTimeCategoryMinutes {
    /// Name der Kategorie (time_categories.name).
    pub category: String,
    pub minutes: i64,
}

/// Zeiterfassung der aktuellen Kalenderwoche (Montag–Sonntag, aus `today` abgeleitet)
/// im Vergleich zur Vorwoche.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardTimeWeek {
    /// Summen je Kategorie für die aktuelle Woche, nach Minuten absteigend.
    pub current: Vec<DashboardTimeCategoryMinutes>,
    /// Summen je Kategorie für die Vorwoche, nach Minuten absteigend.
    pub previous: Vec<DashboardTimeCategoryMinutes>,
    pub current_total_minutes: i64,
    pub previous_total_minutes: i64,
}

/// EIN read-only Aufruf für das Dashboard: anstehende und unvollständige Leistungen,
/// Klassen mit Schülerzahl und Klassenschnitt, die Notenbasis je Klasse sowie die
/// zuletzt erfassten Noten.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub upcoming_exams: Vec<DashboardUpcomingExam>,
    pub incomplete_exams: Vec<DashboardIncompleteExam>,
    pub classes: Vec<DashboardClass>,
    pub recent_grades: Vec<DashboardRecentGrade>,
    /// Notenbasis je aktiver Klasse (gleiche Reihenfolge wie `classes`).
    pub grade_basis: Vec<GradeBasis>,
    /// Anzeige-Label des Zeitfensters der Notenbasis („Halbjahr 1“/„Halbjahr 2“ aus
    /// `today` abgeleitet) — `None`, wenn das Halbjahres-Feature deaktiviert ist
    /// (Frontend: „gesamten Bestand“). Ableitung ausschließlich über term_of_date.
    pub grade_basis_label: Option<String>,
    /// Zeiterfassung: aktuelle Woche vs. Vorwoche (Kalenderwoche Mo–So aus `today`).
    pub time_week: DashboardTimeWeek,
}

pub(crate) fn to_err(e: rusqlite::Error) -> String {
    e.to_string()
}

/// Kontext, in dem ein Datenbankfehler auftritt, damit Constraint-Verletzungen
/// in verständliche Meldungen übersetzt werden können.
#[derive(Clone, Copy)]
enum DbContext {
    Class,
    Subject,
    Student,
    Exam,
    Grade,
    ExamTask,
    TaskPoint,
    GradingScheme,
    ExamKind,
    ExamRowLock,
    TimeEntry,
    TimeCategory,
}

impl DbContext {
    fn unique_message(self) -> &'static str {
        match self {
            // DbContext::Class hat keinen eigenen UNIQUE-Klartext mehr: seit Migration 0024
            // ist `classes.name` nicht mehr UNIQUE (die Klasse wird über ihre ID
            // identifiziert) — UNIQUE-Verstöße auf classes sind nicht mehr möglich.
            DbContext::Subject => "Ein Fach mit diesem Namen existiert bereits.",
            DbContext::GradingScheme => "Ein Notenschema mit diesem Namen existiert bereits.",
            DbContext::ExamKind => "Eine Leistungsart mit diesem Namen existiert bereits.",
            DbContext::TimeCategory => "Eine Kategorie mit diesem Namen existiert bereits.",
            // DbContext::ExamTask hat keinen eigenen UNIQUE-Klartext mehr: die Nr wird
            // serverseitig vergeben (add_exam_task: MAX(nr)+1 in der Transaktion,
            // reorder_exam_tasks: zweiphasig) und kann über die Commands nicht mehr kollidieren.
            DbContext::TaskPoint => {
                "Für diese Aufgabe und diesen Schüler sind bereits Punkte eingetragen."
            }
            _ => "Ein Datensatz mit diesen Angaben existiert bereits.",
        }
    }

    fn foreign_key_message(self) -> &'static str {
        match self {
            DbContext::Class => {
                "Die Klasse wird noch von Schülern, Klassenarbeiten oder Noten verwendet."
            }
            DbContext::Subject => {
                "Das Fach wird noch von Klassen, Klassenarbeiten oder Noten verwendet."
            }
            DbContext::Student => "Die gewählte Klasse existiert nicht.",
            DbContext::Exam => "Die gewählte Klasse existiert nicht.",
            DbContext::Grade => {
                "Die verknüpfte Klassenarbeit, der Schüler, die Klasse oder das Fach existiert nicht."
            }
            DbContext::ExamTask => "Die gewählte Klassenarbeit existiert nicht.",
            DbContext::TaskPoint => {
                "Die gewählte Aufgabe oder der gewählte Schüler existiert nicht."
            }
            DbContext::GradingScheme => "Das gewählte Notenschema existiert nicht.",
            DbContext::ExamKind => "Die gewählte Leistungsart existiert nicht.",
            DbContext::ExamRowLock => {
                "Die gewählte Leistung oder der gewählte Schüler existiert nicht."
            }
            DbContext::TimeEntry => {
                "Die gewählte Klasse, das Fach, die Klassenarbeit oder die Kategorie existiert nicht."
            }
            DbContext::TimeCategory => "Die gewählte Kategorie existiert nicht.",
        }
    }
}

/// Übersetzt UNIQUE- und Fremdschlüssel-Verletzungen in Klartext;
/// alle anderen DB-Fehler werden unverändert durchgereicht.
fn db_err(ctx: DbContext) -> impl Fn(rusqlite::Error) -> String {
    move |e| {
        if let rusqlite::Error::SqliteFailure(err, _) = &e {
            match err.extended_code {
                ffi::SQLITE_CONSTRAINT_UNIQUE | ffi::SQLITE_CONSTRAINT_PRIMARYKEY => {
                    return ctx.unique_message().to_string();
                }
                ffi::SQLITE_CONSTRAINT_FOREIGNKEY => return ctx.foreign_key_message().to_string(),
                _ => {}
            }
        }
        e.to_string()
    }
}

/// Lock auf die DB-Connection. Nimmt `&AppState` (per Deref auch aus `&State<AppState>`
/// an Call-Sites der Commands aufrufbar) — wiederverwendet von commands::backup.
pub(crate) fn lock_conn<'a>(state: &'a AppState) -> Result<MutexGuard<'a, Connection>, String> {
    state
        .db
        .lock()
        .map_err(|_| "database lock poisoned".to_string())
}

fn row_exists<P: rusqlite::Params>(conn: &Connection, sql: &str, args: P) -> Result<bool, String> {
    conn.query_row(sql, args, |row| row.get(0)).map_err(to_err)
}

fn class_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM classes WHERE id = ?1)",
        params![id],
    )
}

fn student_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM students WHERE id = ?1)",
        params![id],
    )
}

fn subject_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE id = ?1)",
        params![id],
    )
}

fn exam_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM exams WHERE id = ?1)",
        params![id],
    )
}

fn scheme_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM grading_schemes WHERE id = ?1)",
        params![id],
    )
}

/// Lädt ein Notenschema inkl. Schwellenzeilen (value, min_percent) aus der DB.
fn load_scheme(conn: &Connection, scheme_id: i64) -> Result<LoadedScheme, String> {
    let (name, kind, min_value, max_value, step, rounding_mode, passing_value) = conn
        .query_row(
            "SELECT name, kind, min_value, max_value, step, rounding_mode, passing_value
             FROM grading_schemes WHERE id = ?1",
            params![scheme_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<f64>>(6)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Kein Notenschema mit der ID {scheme_id} gefunden."))?;
    let kind = SchemeKind::parse(&kind)
        .ok_or_else(|| format!("Ungültiger Schema-Typ „{kind}“ in der Datenbank."))?;
    let rounding_mode = RoundingMode::parse(&rounding_mode)
        .ok_or_else(|| format!("Ungültiger Rundungsmodus „{rounding_mode}“ in der Datenbank."))?;
    let mut stmt = conn
        .prepare(
            "SELECT value, min_percent FROM grading_scheme_thresholds
             WHERE scheme_id = ?1 ORDER BY value",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![scheme_id], |row| {
            Ok((row.get::<_, f64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(to_err)?;
    let thresholds = rows.collect::<Result<Vec<_>, _>>().map_err(to_err)?;
    drop(stmt);
    Ok(LoadedScheme {
        id: scheme_id,
        name,
        kind,
        min_value,
        max_value,
        step,
        rounding_mode,
        passing_value,
        thresholds,
    })
}

/// Lädt das Notenschema einer Klasse.
pub(crate) fn class_scheme(conn: &Connection, class_id: i64) -> Result<LoadedScheme, String> {
    let scheme_id: i64 = conn
        .query_row(
            "SELECT grading_scheme_id FROM classes WHERE id = ?1",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    load_scheme(conn, scheme_id)
}

/// DTO eines Schemas inkl. Schwellen, aus einem LoadedScheme gebaut.
pub(crate) fn scheme_dto(s: &LoadedScheme) -> GradingScheme {
    GradingScheme {
        id: s.id,
        name: s.name.clone(),
        kind: s.kind,
        min_value: s.min_value,
        max_value: s.max_value,
        step: s.step,
        rounding_mode: s.rounding_mode,
        passing_value: s.passing_value,
        thresholds: s
            .thresholds
            .iter()
            .map(|(value, min_percent)| SchemeThreshold {
                scheme_id: s.id,
                value: *value,
                min_percent: *min_percent,
            })
            .collect(),
    }
}

/// Dezimalzahl mit deutschem Komma (1.0 -> „1“, 0.25 -> „0,25“) für Fehlermeldungen.
fn fmt_de(x: f64) -> String {
    format!("{x}").replace('.', ",")
}

fn subject_name_taken(
    conn: &Connection,
    name: &str,
    exclude_id: Option<i64>,
) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM subjects WHERE name = ?1 AND (?2 IS NULL OR id != ?2))",
        params![name, exclude_id],
    )
}

/// Spaltenliste für SELECTs auf `classes`, passend zu map_class.
const CLASS_COLUMNS: &str = "id, name, grading_scheme_id, archived, subject_id, color";

fn map_class(row: &Row<'_>) -> rusqlite::Result<Class> {
    Ok(Class {
        id: row.get(0)?,
        name: row.get(1)?,
        grading_scheme_id: row.get(2)?,
        archived: row.get(3)?,
        subject_id: row.get(4)?,
        color: row.get(5)?,
    })
}

/// Spaltenliste für SELECTs auf `students`, passend zu map_student.
const STUDENT_COLUMNS: &str = "id, class_id, first_name, last_name, comment";

fn map_student(row: &Row<'_>) -> rusqlite::Result<Student> {
    Ok(Student {
        id: row.get(0)?,
        class_id: row.get(1)?,
        first_name: row.get(2)?,
        last_name: row.get(3)?,
        comment: row.get(4)?,
    })
}

fn map_subject(row: &Row<'_>) -> rusqlite::Result<Subject> {
    Ok(Subject {
        id: row.get(0)?,
        name: row.get(1)?,
        color: row.get(2)?,
        sort_order: row.get(3)?,
    })
}

fn map_exam(row: &Row<'_>) -> rusqlite::Result<Exam> {
    let input_mode_raw: String = row.get(8)?;
    let input_mode = InputMode::parse(&input_mode_raw).ok_or_else(|| {
        rusqlite::Error::InvalidColumnType(8, "input_mode".to_string(), rusqlite::types::Type::Text)
    })?;
    Ok(Exam {
        id: row.get(0)?,
        subject_id: row.get(1)?,
        class_id: row.get(2)?,
        date: row.get(3)?,
        kind: row.get(4)?,
        title: row.get(5)?,
        weighting: row.get(6)?,
        max_points: row.get(7)?,
        input_mode,
        grade1_from: row.get(9)?,
        grade6_upto: row.get(10)?,
    })
}

fn map_grade(row: &Row<'_>) -> rusqlite::Result<Grade> {
    Ok(Grade {
        id: row.get(0)?,
        class_id: row.get(1)?,
        student_id: row.get(2)?,
        exam_id: row.get(3)?,
        value: row.get(4)?,
        date: row.get(5)?,
        note: row.get(6)?,
        weighting: row.get(7)?,
        grade_type: row.get(8)?,
    })
}

fn map_individual_grade(row: &Row<'_>) -> rusqlite::Result<IndividualGrade> {
    Ok(IndividualGrade {
        id: row.get(0)?,
        subject_name: row.get(1)?,
        class_id: row.get(2)?,
        student_id: row.get(3)?,
        value: row.get(4)?,
        weighting: row.get(5)?,
        grade_type: row.get(6)?,
        date: row.get(7)?,
        note: row.get(8)?,
    })
}

/// Spaltenliste für SELECTs auf `grades`, passend zu map_grade. Das Fach läuft nicht mehr
/// über die Legacy-Spalte grades.subject_id (Migration 0011 entfernt), sondern über die
/// Klasse (classes.subject_id, per Join aufgelöst, siehe IndividualGrade).
const GRADE_COLUMNS: &str =
    "id, class_id, student_id, exam_id, value, date, note, weighting, grade_type";

fn map_exam_task(row: &Row<'_>) -> rusqlite::Result<ExamTask> {
    Ok(ExamTask {
        id: row.get(0)?,
        exam_id: row.get(1)?,
        nr: row.get(2)?,
        title: row.get(3)?,
        max_points: row.get(4)?,
    })
}

fn check_text_len(value: &str, max_len: usize, field_label: &str) -> Result<(), String> {
    if value.chars().count() > max_len {
        return Err(format!(
            "{field_label} darf höchstens {max_len} Zeichen lang sein."
        ));
    }
    Ok(())
}

pub(crate) fn required_text(value: &str, max_len: usize, field_label: &str) -> Result<String, String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        return Err(format!("{field_label} darf nicht leer sein."));
    }
    check_text_len(&trimmed, max_len, field_label)?;
    Ok(trimmed)
}

pub(crate) fn optional_text(
    value: Option<String>,
    max_len: usize,
    field_label: &str,
) -> Result<Option<String>, String> {
    let trimmed = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    if let Some(v) = &trimmed {
        check_text_len(v, max_len, field_label)?;
    }
    Ok(trimmed)
}

fn is_valid_iso_date(date: &str) -> bool {
    let mut parts = date.split('-');
    let (Some(y), Some(m), Some(d), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let digits = |s: &str, len: usize| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(y, 4) || !digits(m, 2) || !digits(d, 2) {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (y.parse::<i64>(), m.parse::<u32>(), d.parse::<u32>())
    else {
        return false;
    };
    if !(1..=12).contains(&month) {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        _ => 28,
    };
    (1..=days_in_month).contains(&day)
}

pub(crate) fn valid_date(value: &str, field_label: &str) -> Result<String, String> {
    let date = value.trim().to_string();
    if date.is_empty() {
        return Err(format!("{field_label} darf nicht leer sein."));
    }
    if !is_valid_iso_date(&date) {
        return Err(format!(
            "{field_label} muss ein gültiges Kalenderdatum im Format JJJJ-MM-TT sein."
        ));
    }
    Ok(date)
}

fn valid_weighting(weighting: Option<f64>) -> Result<f64, String> {
    match weighting {
        Some(w) if !w.is_finite() || w <= 0.0 => {
            Err("Gewichtung muss eine positive Zahl sein (größer als 0).".to_string())
        }
        Some(w) => Ok(w),
        None => Ok(1.0),
    }
}

/// Scheme-aware Validierung eines Notenwerts: Der Wert muss auf der Skala des Schemas
/// liegen — endlich, innerhalb [min_value, max_value] und auf dem Schritt-Raster
/// (z. B. Noten 1-6 in 0,25-Schritten oder Notenpunkte 15-0 in 1er-Schritten).
fn valid_grade_value(scheme: &LoadedScheme, value: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err("Notenwert muss eine gültige Zahl sein.".to_string());
    }
    if !is_valid_scheme_value(scheme.min_value, scheme.max_value, scheme.step, value) {
        return Err(format!(
            "Notenwert muss zwischen {} und {} liegen und auf dem Schritt-Raster von {} liegen (Schema „{}“).",
            fmt_de(scheme.min_value),
            fmt_de(scheme.max_value),
            fmt_de(scheme.step),
            scheme.name
        ));
    }
    Ok(value)
}

/// Validiert die Skalen-Parameter, die optionale Bestehensgrenze und die Schwellenzeilen
/// eines Notenschemas (add/update).
/// Regeln: min < max, step > 0 und (max - min) glatt durch step teilbar; Werte endlich,
/// innerhalb der Skala und auf dem Raster; min_percent in 0..=100; Werte eindeutig;
/// mindestens eine Zeile für min_value und max_value; min_percent streng monoton in
/// der Richtung des kind ('points': mit steigendem Wert steigend, 'grade': fallend —
/// keine Überlappung). Ist `passing_value` gesetzt, muss die Grenze auf der Skala liegen.
fn valid_scheme_input(
    name: &str,
    kind: SchemeKind,
    min_value: f64,
    max_value: f64,
    step: f64,
    passing_value: Option<f64>,
    thresholds: &[(f64, f64)],
) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Der Schemaname darf nicht leer sein.".to_string());
    }
    check_text_len(name, MAX_SCHEME_NAME_LEN, "Schemaname")?;
    for v in [min_value, max_value, step] {
        if !v.is_finite() {
            return Err("Skalenwerte (min, max, Schritt) müssen gültige Zahlen sein.".to_string());
        }
    }
    if min_value >= max_value {
        return Err("Der Minimalwert muss kleiner als der Maximalwert sein.".to_string());
    }
    if step <= 0.0 {
        return Err("Die Schrittweite muss größer als 0 sein.".to_string());
    }
    let steps = (max_value - min_value) / step;
    if (steps - steps.round()).abs() > 1e-6 {
        return Err(
            "Der Abstand von Minimal- zu Maximalwert muss glatt durch die Schrittweite teilbar sein."
                .to_string(),
        );
    }
    if let Some(pv) = passing_value
        && (!pv.is_finite() || !is_valid_scheme_value(min_value, max_value, step, pv))
    {
        return Err(format!(
            "Die Bestehensgrenze {} muss zwischen {} und {} liegen und auf dem Schritt-Raster von {} liegen (Schema „{}“).",
            fmt_de(pv),
            fmt_de(min_value),
            fmt_de(max_value),
            fmt_de(step),
            name.trim()
        ));
    }
    if thresholds.is_empty() {
        return Err("Das Schema braucht mindestens eine Schwellenzeile.".to_string());
    }
    let mut sorted: Vec<(f64, f64)> = thresholds.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut prev: Option<(f64, f64)> = None;
    for (value, min_percent) in &sorted {
        if !value.is_finite() || !min_percent.is_finite() {
            return Err("Schwellenwerte müssen gültige Zahlen sein.".to_string());
        }
        if !is_valid_scheme_value(min_value, max_value, step, *value) {
            return Err(format!(
                "Schwellenwert {} liegt nicht auf der Skala ({} bis {}, Schritt {}).",
                fmt_de(*value),
                fmt_de(min_value),
                fmt_de(max_value),
                fmt_de(step)
            ));
        }
        if !(*min_percent >= 0.0 && *min_percent <= 100.0) {
            return Err(format!(
                "Der Prozentwert {} muss zwischen 0 und 100 liegen.",
                fmt_de(*min_percent)
            ));
        }
        if let Some((p_value, p_percent)) = prev {
            if (p_value - value).abs() <= 1e-9 {
                return Err(format!(
                    "Der Schwellenwert {} kommt doppelt vor.",
                    fmt_de(*value)
                ));
            }
            // Strenge Monotonie in der Richtung des kind: 'points' — höherer Wert braucht
            // höhere Schwelle; 'grade' — höherer (schlechterer) Wert niedrigere Schwelle.
            let increasing = match kind {
                SchemeKind::Points => *min_percent > p_percent,
                SchemeKind::Grade => *min_percent < p_percent,
            };
            if !increasing {
                return Err(
                    "Die Prozentwerte der Schwellen müssen streng monoton sein (bei Notenpunkte: mit steigendem Wert steigend, bei Noten: fallend) — Überlappungen sind nicht erlaubt."
                        .to_string(),
                );
            }
        }
        prev = Some((*value, *min_percent));
    }
    // Mindestens eine Zeile für min_value und max_value.
    let has = |target: f64| sorted.iter().any(|(v, _)| (v - target).abs() <= 1e-9);
    if !has(min_value) || !has(max_value) {
        return Err(
            "Es fehlt eine Schwellenzeile für den Minimal- oder Maximalwert der Skala.".to_string(),
        );
    }
    Ok(())
}

/// Notentyp einer Einzelnote: einer der festen Werte aus GRADE_TYPES.
fn valid_grade_type(grade_type: &str) -> Result<&str, String> {
    if GRADE_TYPES.contains(&grade_type) {
        Ok(grade_type)
    } else {
        Err(format!(
            "Ungültiger Notentyp „{grade_type}“. Erlaubt sind: mündlich, heft, sonstige."
        ))
    }
}

/// Maximale Punktzahl einer Aufgabe: endlich und größer als 0.
fn valid_task_max_points(max_points: f64) -> Result<f64, String> {
    if !max_points.is_finite() || max_points <= 0.0 {
        return Err("Maximale Punktzahl muss eine positive Zahl sein (größer als 0).".to_string());
    }
    Ok(max_points)
}

/// Optionale Gesamtpunktzahl einer Leistung: NULL oder endlich und größer als 0.
fn valid_exam_max_points(max_points: Option<f64>) -> Result<Option<f64>, String> {
    match max_points {
        Some(p) => valid_task_max_points(p).map(Some),
        None => Ok(None),
    }
}

/// Erfassungsmodus einer Leistung (Migration 0008, erweitert in 0017): 'direct', 'points'
/// oder 'average', Default 'points'.
fn valid_input_mode(input_mode: Option<String>) -> Result<InputMode, String> {
    match input_mode.as_deref().map(str::trim) {
        None | Some("") | Some("points") => Ok(InputMode::Points),
        Some("direct") => Ok(InputMode::Direct),
        Some("average") => Ok(InputMode::Average),
        Some(other) => Err(format!(
            "Ungültiger Erfassungsmodus „{other}“. Erlaubt sind: „points“ (berechnet aus Punkten), „direct“ (Note direkt) und „average“ (Durchschnitt mündlicher Einzelnoten)."
        )),
    }
}

/// Validiert und normalisiert die pro-Leistungs-Schwellen (Prozent-Overrides) gegen das
/// Schema der Klasse. Regeln: Overrides werden nur gespeichert, wenn die Leistung im
/// Modus 'points' ist (bei 'direct'/'average' sind sie fachlich nicht relevant); gilt für
/// BEIDE Schema-Kinds ('grade' und 'points') — die DB-Spaltennamen grade1_from/grade6_upto
/// sind historisch und meinen die Best/Worst-Anker „Beste Note ab X %“ / „Schlechteste
/// Note bis Y %“ (siehe grading::best_worst_values). Jeder gesetzte Wert muss endlich
/// und in 0..=100 liegen; die effektiven Grenzen müssen geordnet sein („Beste Note ab“ >
/// „Schlechteste Note bis“; bei 'grade'-Schemata „1 ab“ > „6 bis“); ein Wert, der exakt
/// dem Schema-Default entspricht, wird zu NULL normalisiert (NULL = Schema-Default).
fn valid_exam_thresholds(
    scheme: &LoadedScheme,
    input_mode: InputMode,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Result<(Option<f64>, Option<f64>), String> {
    if input_mode != InputMode::Points {
        return Ok((None, None));
    }
    // Feld-Labels je Schema-Kind für die Fehlermeldungen.
    let (label_best, label_worst) = match scheme.kind {
        SchemeKind::Grade => ("1 ab", "6 bis"),
        SchemeKind::Points => ("Beste Note ab", "Schlechteste Note bis"),
    };
    let valid_percent = |v: Option<f64>, label: &str| -> Result<Option<f64>, String> {
        match v {
            Some(p) if !p.is_finite() || !(0.0..=100.0).contains(&p) => Err(format!(
                "Die Schwelle „{label}“ muss zwischen 0 und 100 Prozent liegen."
            )),
            other => Ok(other),
        }
    };
    let g1 = valid_percent(grade1_from, label_best)?;
    let g6 = valid_percent(grade6_upto, label_worst)?;
    // Schema-Defaults in der Best/Worst-Aufrufkonvention (beste Stufe zuerst).
    let (best, worst) = best_worst_values(scheme.kind, scheme.min_value, scheme.max_value);
    let (default1, default6) =
        effective_grade_thresholds(best, worst, &scheme.thresholds, None, None);
    let eff1 = g1.unwrap_or(default1);
    let eff6 = g6.unwrap_or(default6);
    if eff1 <= eff6 {
        return Err(format!(
            "„{label_best}“ ({}) muss größer sein als „{label_worst}“ ({}).",
            fmt_de(eff1),
            fmt_de(eff6)
        ));
    }
    // Gleich dem Schema-Default -> NULL (Default greift ohnehin).
    let norm = |v: Option<f64>, default: f64| {
        if let Some(x) = v
            && (x - default).abs() <= 1e-9
        {
            None
        } else {
            v
        }
    };
    Ok((norm(g1, default1), norm(g6, default6)))
}

/// Effektive Schwellentabelle einer Leistung: Bei input_mode 'points' die um die Overrides
/// reskalierte Tabelle (siehe grading::effective_thresholds) für BEIDE Schema-Kinds —
/// die Argumentreihenfolge folgt grading::best_worst_values (beste Stufe zuerst: bei
/// 'grade' min_value, bei 'points' max_value). Bei 'direct'/'average' unverändert die
/// Schema-Tabelle (dort wird ohnehin nicht aus Punkten gerechnet).
pub(crate) fn exam_effective_thresholds(
    scheme: &LoadedScheme,
    input_mode: InputMode,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Vec<(f64, f64)> {
    if input_mode == InputMode::Points {
        let (best, worst) = best_worst_values(scheme.kind, scheme.min_value, scheme.max_value);
        effective_thresholds(best, worst, &scheme.thresholds, grade1_from, grade6_upto)
    } else {
        scheme.thresholds.clone()
    }
}

/// Punktwert eines Schülers: muss endlich und nicht negativ sein. Werte ÜBER dem
/// `max_points` der Aufgabe sind als Bonuspunkte zulässig und werden unverändert
/// gespeichert (das Frontend zeigt dazu eine Warnung, kein Block); die Note ergibt
/// sich über den Prozentwert — bei > 100 % die Bestnote der Skala (siehe
/// `grading::value_from_percent`). Nur die Untergrenze (negativ) und Nicht-Zahlen
/// bleiben strikt invalide.
fn valid_task_points(points: f64, max_points: f64) -> Result<f64, String> {
    if !points.is_finite() {
        return Err("Punktzahl muss eine gültige Zahl sein.".to_string());
    }
    if points < 0.0 {
        return Err(format!(
            "Punktzahl darf nicht negativ sein (erlaubt: 0 bis {max_points} und darüber für Bonuspunkte)."
        ));
    }
    Ok(points)
}

/// Notenwert einer Leistung aus der Punktsumme über das Notenschema der Klasse, mit
/// expliziter Schwellentabelle — für Leistungen mit pro-Leistungs-Overrides
/// (`exam_effective_thresholds`); ohne Override ist die Tabelle identisch zu
/// `scheme.thresholds`. Prozentanteil = Punktsumme / Nenner * 100, dann Schwellentabelle
/// des Schemas. Nenner ist IMMER die Summe der Aufgaben-Maxima (`effective_max_points`);
/// das Feld `exams.max_points` wird als Nenner nicht mehr gelesen.
/// Liefert `None`, wenn kein Nenner bestimmbar ist (dann bleibt eine ggf. vorhandene
/// manuelle Note unangetastet).
fn scheme_value_for_sum_thresholds(
    scheme: &LoadedScheme,
    thresholds: &[(f64, f64)],
    sum_points: f64,
    tasks_max_sum: f64,
) -> Option<f64> {
    let denominator = effective_max_points(tasks_max_sum)?;
    let percent = percent_from_points(sum_points, denominator)?;
    value_from_percent(
        scheme.kind,
        scheme.rounding_mode,
        scheme.min_value,
        scheme.max_value,
        thresholds,
        percent,
    )
}

/// Berechnet die Note eines Schülers für eine Leistung aus den eingetragenen
/// Aufgabenpunkten und schreibt sie als Upsert in `grades` (bleibt Quelle für den
/// Schüler-Schnitt). Die Umrechnung läuft über das Notenschema der Klasse:
/// Prozentanteil der Punktsumme -> Schema-Wert (siehe `scheme_value_for_sum`); bei
/// input_mode 'points' mit gesetzten pro-Leistungs-Overrides (beide Schema-Kinds) über die
/// effektive (reskalierte) Schwellentabelle (`exam_effective_thresholds`).
/// Fehlen für eine Aufgabe die Punkte, ergibt das keine Note (NULL) und ein ggf.
/// vorhandener Datensatz wird entfernt. Ohne Aufgaben bzw. ohne bestimmbaren Nenner
/// (Summe der Aufgaben-Maxima) bleiben vorhandene Noten unangetastet.
/// Bei input_mode 'direct' (einfache Leistung, Migration 0008) ist der Recompute ein
/// No-Op: Die Note wird direkt erfasst (set_grade) und darf nicht aus Punkten überschrieben
/// oder entfernt werden — ggf. noch vorhandene task_points (nach einem Modus-Wechsel)
/// bleiben in der DB, werden aber nicht mehr verwendet.
/// Läuft innerhalb der übergebenen Connection/Transaction.
fn recompute_exam_grade(conn: &Connection, exam_id: i64, student_id: i64) -> Result<(), String> {
    // Klasse der Leistung; das Fach ergibt sich über classes.subject_id (Migration 0010,
    // die Legacy-Spalten exams.subject_id/grades.subject_id entfallen in Migration 0011).
    // exams.max_points wird nicht mehr gelesen: Nenner ist immer die Aufgaben-Summe.
    let (class_id, date, input_mode_raw, grade1_from, grade6_upto) = conn
        .query_row(
            "SELECT e.class_id, e.date, e.input_mode, e.grade1_from, e.grade6_upto
             FROM exams e
             WHERE e.id = ?1",
            params![exam_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<f64>>(3)?,
                    row.get::<_, Option<f64>>(4)?,
                ))
            },
        )
        .map_err(to_err)?;
    let input_mode = InputMode::parse(&input_mode_raw)
        .ok_or_else(|| format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank."))?;
    // Nur 'points' ist derived state: 'direct'-Noten werden manuell erfasst und 'average'-
    // Einzelnoten über add_grade/delete_grade verwaltet — beide bleiben unangetastet.
    if input_mode != InputMode::Points {
        return Ok(());
    }
    let scheme = class_scheme(conn, class_id)?;
    let thresholds = exam_effective_thresholds(&scheme, input_mode, grade1_from, grade6_upto);
    let task_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // Ohne Aufgaben kann keine Summe gebildet werden — vorhandene Noten unangetastet lassen.
    if task_count == 0 {
        return Ok(());
    }
    let tasks_max_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(max_points), 0.0) FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // Summe nur, wenn für ALLE Aufgaben der Arbeit Punkte eingetragen sind.
    let missing: i64 = conn
        .query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM exam_tasks t
                 WHERE t.exam_id = ?1
                   AND NOT EXISTS (
                       SELECT 1 FROM task_points p
                       WHERE p.task_id = t.id AND p.student_id = ?2
                   )
             )",
            params![exam_id, student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let grade: Option<f64> = if missing == 0 {
        let sum: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(p.points), 0.0)
                 FROM exam_tasks t
                 JOIN task_points p ON p.task_id = t.id
                 WHERE t.exam_id = ?1 AND p.student_id = ?2",
                params![exam_id, student_id],
                |row| row.get(0),
            )
            .map_err(to_err)?;
        scheme_value_for_sum_thresholds(&scheme, &thresholds, sum, tasks_max_sum)
    } else {
        None
    };
    // Es darf höchstens eine grades-Zeile je (exam_id, student_id) geben; beim Recompute
    // werden ggf. vorhandene Duplikate (z. B. nach Modus-Wechsel von 'average') mit bereinigt.
    let existing_grade_ids: Vec<i64> = {
        let mut stmt = conn
            .prepare(
                "SELECT id FROM grades WHERE exam_id = ?1 AND student_id = ?2 ORDER BY id",
            )
            .map_err(to_err)?;
        stmt.query_map(params![exam_id, student_id], |row| row.get(0))
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?
    };
    match (grade, existing_grade_ids.first().copied()) {
        (Some(value), Some(grade_id)) => {
            conn.execute(
                "UPDATE grades SET class_id = ?1, value = ?2, date = ?3 WHERE id = ?4",
                params![class_id, value, date, grade_id],
            )
            .map_err(db_err(DbContext::Grade))?;
            // Duplikate entfernen (älteste Zeile gewinnt).
            conn.execute(
                "DELETE FROM grades WHERE exam_id = ?1 AND student_id = ?2 AND id > ?3",
                params![exam_id, student_id, grade_id],
            )
            .map_err(db_err(DbContext::Grade))?;
        }
        (Some(value), None) => {
            conn.execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date, note)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
                params![class_id, student_id, exam_id, value, date],
            )
            .map_err(db_err(DbContext::Grade))?;
        }
        (None, _) => {
            // Fehlende Punkte ergeben keine Note: berechnete Datensätze entfernen.
            conn.execute(
                "DELETE FROM grades WHERE exam_id = ?1 AND student_id = ?2",
                params![exam_id, student_id],
            )
            .map_err(db_err(DbContext::Grade))?;
        }
    }
    Ok(())
}

/// Berechnet die Noten aller Schüler der Klasse einer Leistung neu
/// (z. B. nach Änderungen an Aufgaben oder Notenschwellen).
pub(crate) fn recompute_all_exam_grades(conn: &Connection, exam_id: i64) -> Result<(), String> {
    let class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let mut stmt = conn
        .prepare("SELECT id FROM students WHERE class_id = ?1")
        .map_err(to_err)?;
    let student_ids = stmt
        .query_map(params![class_id], |row| row.get::<_, i64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    for student_id in student_ids {
        recompute_exam_grade(conn, exam_id, student_id)?;
    }
    Ok(())
}

// ---------- Notenschemata ----------

/// Default-Schema für neue Klassen: das erste 'grade'-Schema (Seed: „Noten (1-6)“).
fn default_scheme_id(conn: &Connection) -> Result<i64, String> {
    conn.query_row(
        "SELECT id FROM grading_schemes WHERE kind = 'grade' ORDER BY id LIMIT 1",
        [],
        |row| row.get(0),
    )
    .optional()
    .map_err(to_err)?
    .ok_or_else(|| "Kein Noten-Schema (kind 'grade') in der Datenbank gefunden.".to_string())
}

#[tauri::command]
pub fn list_grading_schemes(state: State<'_, AppState>) -> Result<Vec<GradingScheme>, String> {
    let conn = lock_conn(&state)?;
    let mut stmt = conn
        .prepare("SELECT id FROM grading_schemes ORDER BY name COLLATE NOCASE, id")
        .map_err(to_err)?;
    let ids = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    ids.iter()
        .map(|id| Ok(scheme_dto(&load_scheme(&conn, *id)?)))
        .collect()
}

#[tauri::command]
pub fn add_grading_scheme(
    state: State<'_, AppState>,
    scheme: NewGradingScheme,
) -> Result<GradingScheme, String> {
    let name = required_text(&scheme.name, MAX_SCHEME_NAME_LEN, "Schemaname")?;
    let thresholds: Vec<(f64, f64)> = scheme
        .thresholds
        .iter()
        .map(|t| (t.value, t.min_percent))
        .collect();
    valid_scheme_input(
        &name,
        scheme.kind,
        scheme.min_value,
        scheme.max_value,
        scheme.step,
        scheme.passing_value,
        &thresholds,
    )?;
    let mut conn = lock_conn(&state)?;
    let taken: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM grading_schemes WHERE name = ?1",
            params![&name],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if taken > 0 {
        return Err(format!(
            "Ein Notenschema namens „{name}“ existiert bereits."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO grading_schemes (name, kind, min_value, max_value, step, rounding_mode, passing_value)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            &name,
            scheme.kind.as_str(),
            scheme.min_value,
            scheme.max_value,
            scheme.step,
            scheme.rounding_mode.as_str(),
            scheme.passing_value,
        ],
    )
    .map_err(db_err(DbContext::GradingScheme))?;
    let scheme_id = tx.last_insert_rowid();
    insert_thresholds(&tx, scheme_id, &thresholds)?;
    let loaded = load_scheme(&tx, scheme_id)?;
    let dto = scheme_dto(&loaded);
    tx.commit().map_err(to_err)?;
    Ok(dto)
}

#[tauri::command]
pub fn update_grading_scheme(
    state: State<'_, AppState>,
    id: i64,
    scheme: NewGradingScheme,
) -> Result<GradingScheme, String> {
    let name = required_text(&scheme.name, MAX_SCHEME_NAME_LEN, "Schemaname")?;
    let thresholds: Vec<(f64, f64)> = scheme
        .thresholds
        .iter()
        .map(|t| (t.value, t.min_percent))
        .collect();
    valid_scheme_input(
        &name,
        scheme.kind,
        scheme.min_value,
        scheme.max_value,
        scheme.step,
        scheme.passing_value,
        &thresholds,
    )?;
    let mut conn = lock_conn(&state)?;
    if !scheme_exists(&conn, id)? {
        return Err(format!("Kein Notenschema mit der ID {id} gefunden."));
    }
    let taken: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM grading_schemes WHERE name = ?1 AND id != ?2",
            params![&name, id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if taken > 0 {
        return Err(format!(
            "Ein Notenschema namens „{name}“ existiert bereits."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE grading_schemes SET name = ?1, kind = ?2, min_value = ?3, max_value = ?4,
                                    step = ?5, rounding_mode = ?6, passing_value = ?7
         WHERE id = ?8",
        params![
            &name,
            scheme.kind.as_str(),
            scheme.min_value,
            scheme.max_value,
            scheme.step,
            scheme.rounding_mode.as_str(),
            scheme.passing_value,
            id,
        ],
    )
    .map_err(db_err(DbContext::GradingScheme))?;
    // Schwellen komplett ersetzen (einfacher und konsistent als Merge).
    tx.execute(
        "DELETE FROM grading_scheme_thresholds WHERE scheme_id = ?1",
        params![id],
    )
    .map_err(to_err)?;
    insert_thresholds(&tx, id, &thresholds)?;
    // Geänderte Schwellen/Skala wirken sich auf berechnete Noten aus: alle Leistungen
    // der Klassen mit diesem Schema neu berechnen.
    recompute_scheme_grades(&tx, id)?;
    let loaded = load_scheme(&tx, id)?;
    let dto = scheme_dto(&loaded);
    tx.commit().map_err(to_err)?;
    Ok(dto)
}

#[tauri::command]
pub fn delete_grading_scheme(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    if !scheme_exists(&conn, id)? {
        return Err(format!("Kein Notenschema mit der ID {id} gefunden."));
    }
    // In-Use-Prüfung: solange Klassen das Schema verwenden, ist Löschen verboten.
    let class_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM classes WHERE grading_scheme_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if class_count > 0 {
        return Err(format!(
            "Notenschema kann nicht gelöscht werden: {class_count} Klasse(n) verwenden es noch."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Schwellen explizit entfernen (unabhängig vom FK-Pragma).
    tx.execute(
        "DELETE FROM grading_scheme_thresholds WHERE scheme_id = ?1",
        params![id],
    )
    .map_err(to_err)?;
    tx.execute("DELETE FROM grading_schemes WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::GradingScheme))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Auswirkung eines Schema-Wechsels auf die bestehenden Noten einer Klasse:
/// wie viele Noten liegen im neuen Schema außerhalb von Wertebereich/Raster?
/// (Basis für die Warnung im Klasse-Edit-Dialog; das Wechseln bleibt erlaubt.)
#[tauri::command]
pub fn class_scheme_impact(
    state: State<'_, AppState>,
    class_id: i64,
    new_scheme_id: i64,
) -> Result<SchemeChangeImpact, String> {
    let conn = lock_conn(&state)?;
    class_scheme_impact_impl(&conn, class_id, new_scheme_id)
}

fn class_scheme_impact_impl(
    conn: &Connection,
    class_id: i64,
    new_scheme_id: i64,
) -> Result<SchemeChangeImpact, String> {
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let scheme = load_scheme(conn, new_scheme_id)?;
    let mut stmt = conn
        .prepare("SELECT value FROM grades WHERE class_id = ?1")
        .map_err(to_err)?;
    let values = stmt
        .query_map(params![class_id], |row| row.get::<_, f64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    let total_grades = values.len() as i64;
    let out_of_range = values
        .iter()
        .filter(|v| !is_valid_scheme_value(scheme.min_value, scheme.max_value, scheme.step, **v))
        .count() as i64;
    Ok(SchemeChangeImpact {
        total_grades,
        out_of_range,
    })
}

/// Schreibt die Schwellenzeilen eines Schemas (innerhalb einer Transaction).
fn insert_thresholds(
    conn: &Connection,
    scheme_id: i64,
    thresholds: &[(f64, f64)],
) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent)
             VALUES (?1, ?2, ?3)",
        )
        .map_err(to_err)?;
    for (value, min_percent) in thresholds {
        stmt.execute(params![scheme_id, value, min_percent])
            .map_err(db_err(DbContext::GradingScheme))?;
    }
    Ok(())
}

/// Berechnet die Noten aller Leistungen aller Klassen mit diesem Schema neu
/// (z. B. nach einer Schema-Änderung in update_grading_scheme).
fn recompute_scheme_grades(conn: &Connection, scheme_id: i64) -> Result<(), String> {
    let mut stmt = conn
        .prepare(
            "SELECT e.id FROM exams e JOIN classes c ON c.id = e.class_id
             WHERE c.grading_scheme_id = ?1 ORDER BY e.id",
        )
        .map_err(to_err)?;
    let exam_ids = stmt
        .query_map(params![scheme_id], |row| row.get::<_, i64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    for exam_id in exam_ids {
        recompute_all_exam_grades(conn, exam_id)?;
    }
    Ok(())
}

/// Berechnet die Noten aller Leistungen einer Klasse neu (z. B. nach einem
/// Schema-Wechsel der Klasse in update_class — AGENTS.md-Konsistenzregel).
fn recompute_class_grades(conn: &Connection, class_id: i64) -> Result<(), String> {
    let mut stmt = conn
        .prepare("SELECT id FROM exams WHERE class_id = ?1 ORDER BY id")
        .map_err(to_err)?;
    let exam_ids = stmt
        .query_map(params![class_id], |row| row.get::<_, i64>(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    for exam_id in exam_ids {
        recompute_all_exam_grades(conn, exam_id)?;
    }
    Ok(())
}

// ---------- Klassen ----------

/// Klassenliste. Standardmäßig nur aktive Klassen (`archived = 0`) — archivierte Klassen
/// erscheinen ausschließlich im Archiv-Bereich, der `include_archived = true` übergibt und
/// die Ergebnisse anhand des `archived`-Flags weiter aufteilt.
#[tauri::command]
pub fn list_classes(
    state: State<'_, AppState>,
    include_archived: Option<bool>,
) -> Result<Vec<Class>, String> {
    let conn = lock_conn(&state)?;
    list_classes_impl(&conn, include_archived.unwrap_or(false))
}

fn list_classes_impl(conn: &Connection, include_archived: bool) -> Result<Vec<Class>, String> {
    let sql = if include_archived {
        "SELECT id, name, grading_scheme_id, archived, subject_id, color FROM classes
         ORDER BY name COLLATE NOCASE"
    } else {
        "SELECT id, name, grading_scheme_id, archived, subject_id, color FROM classes
         WHERE archived = 0 ORDER BY name COLLATE NOCASE"
    };
    let mut stmt = conn.prepare(sql).map_err(to_err)?;
    let rows = stmt.query_map([], map_class).map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Lädt eine einzelne Klasse (inkl. subject_id/color) oder Fehler.
fn load_class(conn: &Connection, id: i64) -> Result<Class, String> {
    conn.query_row(
        &format!("SELECT {CLASS_COLUMNS} FROM classes WHERE id = ?1"),
        params![id],
        map_class,
    )
    .optional()
    .map_err(to_err)?
    .ok_or_else(|| format!("Keine Klasse mit der ID {id} gefunden."))
}

/// Legt eine Klasse an. `subject_id` ist PFLICHT (Migration 0010: eine Klasse = ein Fach)
/// und muss existieren; `color` ist optional (NULL = Fachfarbe des Fachs, sonst
/// Hex-Farbcode #RRGGBB als individuelle Übersteuerung). `grading_scheme_id` ist optional;
/// ohne Angabe wird das Default-Schema verwendet (erstes 'grade'-Schema, Seed: „Noten (1-6)“).
#[tauri::command]
pub fn add_class(
    state: State<'_, AppState>,
    name: String,
    subject_id: i64,
    grading_scheme_id: Option<i64>,
    color: Option<String>,
) -> Result<Class, String> {
    let mut conn = lock_conn(&state)?;
    add_class_impl(&mut conn, &name, subject_id, grading_scheme_id, color)
}

fn add_class_impl(
    conn: &mut Connection,
    name: &str,
    subject_id: i64,
    grading_scheme_id: Option<i64>,
    color: Option<String>,
) -> Result<Class, String> {
    let name = required_text(name, MAX_CLASS_NAME_LEN, "Klassenname")?;
    let color = valid_hex_color(color, "Klassenfarbe")?;
    if !subject_exists(conn, subject_id)? {
        return Err(format!("Kein Fach mit der ID {subject_id} gefunden."));
    }
    let scheme_id = match grading_scheme_id {
        Some(id) => {
            if !scheme_exists(conn, id)? {
                return Err(format!("Kein Notenschema mit der ID {id} gefunden."));
            }
            id
        }
        None => default_scheme_id(conn)?,
    };
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO classes (name, grading_scheme_id, subject_id, color) VALUES (?1, ?2, ?3, ?4)",
        params![name, scheme_id, subject_id, color],
    )
    .map_err(db_err(DbContext::Class))?;
    let id = tx.last_insert_rowid();
    let class = load_class(&tx, id)?;
    tx.commit().map_err(to_err)?;
    Ok(class)
}

/// Ändert Name, Fach und/oder Notenschema einer Klasse. Das Fach (`subject_id`) ist
/// Pflicht und muss existieren — bei einem Fachwechsel bleiben die bestehenden Leistungen
/// und Noten unverändert (das Fach der Noten wird NICHT umgehängt; die Noten zählen ab
/// sofort zum neuen Fach der Klasse, siehe Migration 0010). Die Farbe ändert dieser
/// Command nicht (eigenes `update_class_color`). Ein Schema-Wechsel ist erlaubt, auch
/// wenn bestehende Noten danach außerhalb des neuen Wertebereichs liegen — die Auswirkung
/// kann vorher über `class_scheme_impact` geprüft werden (Warnung im UI). Wechselt
/// `grading_scheme_id` tatsächlich, werden die Noten aller Leistungen der Klasse in
/// derselben Transaktion neu berechnet (AGENTS.md-Konsistenzregel, analog
/// update_grading_scheme); ohne Schema-Wechsel läuft kein Recompute.
#[tauri::command]
pub fn update_class(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    subject_id: i64,
    grading_scheme_id: i64,
) -> Result<Class, String> {
    let mut conn = lock_conn(&state)?;
    update_class_impl(&mut conn, id, &name, subject_id, grading_scheme_id)
}

fn update_class_impl(
    conn: &mut Connection,
    id: i64,
    name: &str,
    subject_id: i64,
    grading_scheme_id: i64,
) -> Result<Class, String> {
    let name = required_text(name, MAX_CLASS_NAME_LEN, "Klassenname")?;
    if !class_exists(conn, id)? {
        return Err(format!("Keine Klasse mit der ID {id} gefunden."));
    }
    if !subject_exists(conn, subject_id)? {
        return Err(format!("Kein Fach mit der ID {subject_id} gefunden."));
    }
    if !scheme_exists(conn, grading_scheme_id)? {
        return Err(format!(
            "Kein Notenschema mit der ID {grading_scheme_id} gefunden."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Schema-Wechsel erkennen: nur bei tatsächlichem Wechsel der grading_scheme_id
    // werden die Noten der Klasse neu berechnet (kein unnötiger Recompute sonst).
    let old_scheme_id: i64 = tx
        .query_row(
            "SELECT grading_scheme_id FROM classes WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    tx.execute(
        "UPDATE classes SET name = ?1, grading_scheme_id = ?2, subject_id = ?3 WHERE id = ?4",
        params![name, grading_scheme_id, subject_id, id],
    )
    .map_err(db_err(DbContext::Class))?;
    if old_scheme_id != grading_scheme_id {
        // AGENTS.md-Konsistenzregel: Schema-Wechsel zieht den Recompute der betroffenen
        // grades-Zeilen in derselben Transaktion nach sich.
        recompute_class_grades(&tx, id)?;
    }
    let class = load_class(&tx, id)?;
    tx.commit().map_err(to_err)?;
    Ok(class)
}

/// Setzt die individuelle Farbübersteuerung einer Klasse (`classes.color`). `color = NULL`
/// setzt zurück auf die Fachfarbe des zugeordneten Fachs (Default). Hex-Validierung wie
/// bei add_class. Liefert die aktualisierte Klasse zurück.
#[tauri::command]
pub fn update_class_color(
    state: State<'_, AppState>,
    class_id: i64,
    color: Option<String>,
) -> Result<Class, String> {
    let mut conn = lock_conn(&state)?;
    update_class_color_impl(&mut conn, class_id, color)
}

fn update_class_color_impl(
    conn: &mut Connection,
    class_id: i64,
    color: Option<String>,
) -> Result<Class, String> {
    let color = valid_hex_color(color, "Klassenfarbe")?;
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE classes SET color = ?1 WHERE id = ?2",
        params![color, class_id],
    )
    .map_err(db_err(DbContext::Class))?;
    let class = load_class(&tx, class_id)?;
    tx.commit().map_err(to_err)?;
    Ok(class)
}

#[tauri::command]
pub fn delete_class(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_class_impl(&mut conn, id)
}

/// Löscht eine Klasse samt Schülern/Leistungen/Noten (ON DELETE CASCADE). Zeiteinträge
/// (time_entries) bleiben als Journal erhalten: die Verknüpfungen class_id sowie exam_id
/// der Leistungen dieser Klasse werden auf NULL gesetzt (ab Migration 0023 per
/// ON DELETE SET NULL, hier zusätzlich explizit — greift auch ohne aktives FK-Pragma).
fn delete_class_impl(conn: &mut Connection, id: i64) -> Result<(), String> {
    if !class_exists(conn, id)? {
        return Err(format!("Keine Klasse mit der ID {id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Zeiteinträge der Klasse bzw. ihrer Leistungen lösen (vor dem Löschen der Leistungen).
    tx.execute(
        "UPDATE time_entries SET exam_id = NULL WHERE exam_id IN (SELECT id FROM exams WHERE class_id = ?1)",
        params![id],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    tx.execute(
        "UPDATE time_entries SET class_id = NULL WHERE class_id = ?1",
        params![id],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    // Schüler, Leistungen und Noten werden über ON DELETE CASCADE entfernt.
    tx.execute("DELETE FROM classes WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::Class))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Schaltet das Archiv-Flag einer Klasse um (archivieren / wiederherstellen).
/// Validierung: die Klasse muss existieren. Eine namensbedingte Sperre beim
/// Wiederherstellen gibt es nicht mehr (Migration 0024: Klassennamen sind nicht
/// eindeutig) — der Name darf auch dann derselbe sein wie den einer anderen Klasse.
#[tauri::command]
pub fn set_class_archived(
    state: State<'_, AppState>,
    class_id: i64,
    archived: bool,
) -> Result<Class, String> {
    let mut conn = lock_conn(&state)?;
    set_class_archived_impl(&mut conn, class_id, archived)
}

fn set_class_archived_impl(
    conn: &mut Connection,
    class_id: i64,
    archived: bool,
) -> Result<Class, String> {
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE classes SET archived = ?1 WHERE id = ?2",
        params![archived, class_id],
    )
    .map_err(db_err(DbContext::Class))?;
    let class = load_class(&tx, class_id)?;
    tx.commit().map_err(to_err)?;
    Ok(class)
}

type DuplicateExamRow = (
    i64,
    String,
    String,
    Option<String>,
    f64,
    Option<f64>,
    String,
    Option<f64>,
    Option<f64>,
);
type DuplicateGradeRow = (
    i64,
    i64,
    Option<i64>,
    f64,
    String,
    Option<String>,
    f64,
    String,
);

/// Dupliziert eine aktive Klasse als EINE transaktionale Operation — alles oder nichts:
/// 1. neue Klasse mit `new_name`, gleichem `grading_scheme_id`, gleichem Fach
///    (`subject_id`, Migration 0010) und gleicher Farbübersteuerung (`color`),
///    `archived = 0` anlegen. Der Name darf unverändert bleiben oder bereits vergeben
///    sein (Migration 0024: Klassennamen sind nicht eindeutig),
/// 2. alle Schüler als NEUE Datensätze kopieren und eine Zuordnung alter zu neuer
///    Schüler-IDs aufbauen. `students.comment` wird nur bei `copy_comments` übernommen,
/// 3. optional sämtliche Leistungen inklusive Aufgaben, Punkten und Noten kopieren.
///    Dabei werden neue IDs für Klassen, Schüler, Leistungen, Aufgaben, Punkte und Noten
///    vergeben und alle Fremdelüssel über Zuordnungstabellen umgehängt. Einzelnoten
///    (`grades.exam_id IS NULL`) bleiben Einzelnoten,
/// 4. optional die Quellklasse nach erfolgreicher Kopie archivieren.
///
/// `copy_grades` steht für die vollständige Leistungskopie (exams, exam_tasks,
/// task_points und grades), nicht nur für einzelne Noten. Berechnete Noten kopierter
/// punktbasierter Leistungen werden durch die vorhandenen Recompute-Funktionen in
/// derselben Transaktion konsistent gemacht; direkte Noten und Einzelnoten bleiben
/// unverändert. `time_entries` und `exam_row_locks` werden nicht kopiert. Schlägt ein
/// Schritt fehl, rollt die Transaktion vollständig zurück.
#[tauri::command]
pub fn duplicate_class(
    state: State<'_, AppState>,
    class_id: i64,
    new_name: String,
    copy_grades: bool,
    copy_comments: bool,
    archive_source: bool,
) -> Result<Class, String> {
    let mut conn = lock_conn(&state)?;
    duplicate_class_impl(
        &mut conn,
        class_id,
        &new_name,
        copy_grades,
        copy_comments,
        archive_source,
    )
}

fn duplicate_class_impl(
    conn: &mut Connection,
    class_id: i64,
    new_name: &str,
    copy_grades: bool,
    copy_comments: bool,
    archive_source: bool,
) -> Result<Class, String> {
    let new_name = required_text(new_name, MAX_CLASS_NAME_LEN, "Klassenname")?;
    let (src_name, src_scheme_id, src_archived, src_subject_id, src_color): (
        String,
        i64,
        bool,
        i64,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT name, grading_scheme_id, archived, subject_id, color FROM classes WHERE id = ?1",
            params![class_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klasse mit der ID {class_id} gefunden."))?;
    if src_archived {
        return Err(format!(
            "Die Klasse „{src_name}“ ist bereits archiviert und kann nicht dupliziert werden."
        ));
    }

    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO classes (name, grading_scheme_id, archived, subject_id, color)
         VALUES (?1, ?2, 0, ?3, ?4)",
        params![&new_name, src_scheme_id, src_subject_id, src_color],
    )
    .map_err(db_err(DbContext::Class))?;
    let new_id = tx.last_insert_rowid();

    // Schüler immer als neue Datensätze kopieren; die Map wird für alle folgenden
    // noten- und punktbezogenen Fremdelüssel benötigt.
    let students: Vec<(i64, String, String, Option<String>)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, first_name, last_name, comment FROM students
                 WHERE class_id = ?1 ORDER BY id",
            )
            .map_err(to_err)?;
        stmt.query_map(params![class_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?
    };
    let mut student_ids = std::collections::HashMap::new();
    for (old_id, first_name, last_name, comment) in students {
        tx.execute(
            "INSERT INTO students (class_id, first_name, last_name, comment)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                new_id,
                first_name,
                last_name,
                if copy_comments { comment } else { None }
            ],
        )
        .map_err(db_err(DbContext::Student))?;
        student_ids.insert(old_id, tx.last_insert_rowid());
    }

    if copy_grades {
        // Leistungen mit neuen IDs und neuer class_id kopieren. Alle fachlichen
        // Felder des lokalen Schemas bleiben erhalten.
        let exams: Vec<DuplicateExamRow> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, date, kind, title, weighting, max_points, input_mode,
                            grade1_from, grade6_upto
                     FROM exams WHERE class_id = ?1 ORDER BY id",
                )
                .map_err(to_err)?;
            stmt.query_map(params![class_id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                ))
            })
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?
        };
        let mut exam_ids = std::collections::HashMap::new();
        let mut copied_exam_ids = Vec::new();
        for (
            old_id,
            date,
            kind,
            title,
            weighting,
            max_points,
            input_mode,
            grade1_from,
            grade6_upto,
        ) in exams
        {
            tx.execute(
                "INSERT INTO exams (class_id, date, kind, title, weighting, max_points,
                                    input_mode, grade1_from, grade6_upto)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    new_id,
                    date,
                    kind,
                    title,
                    weighting,
                    max_points,
                    input_mode,
                    grade1_from,
                    grade6_upto
                ],
            )
            .map_err(db_err(DbContext::Exam))?;
            let new_exam_id = tx.last_insert_rowid();
            exam_ids.insert(old_id, new_exam_id);
            copied_exam_ids.push(new_exam_id);
        }

        // Aufgaben mit neuer exam_id und eigener ID kopieren.
        let tasks: Vec<(i64, i64, i64, Option<String>, f64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT t.id, t.exam_id, t.nr, t.title, t.max_points
                     FROM exam_tasks t
                     JOIN exams e ON e.id = t.exam_id
                     WHERE e.class_id = ?1 ORDER BY t.id",
                )
                .map_err(to_err)?;
            stmt.query_map(params![class_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
            })
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?
        };
        let mut task_ids = std::collections::HashMap::new();
        for (old_id, old_exam_id, nr, title, max_points) in tasks {
            let new_exam_id = exam_ids.get(&old_exam_id).copied().ok_or_else(|| {
                format!("Leistung {old_exam_id} der Quellklasse wurde nicht gefunden.")
            })?;
            tx.execute(
                "INSERT INTO exam_tasks (exam_id, nr, title, max_points)
                 VALUES (?1, ?2, ?3, ?4)",
                params![new_exam_id, nr, title, max_points],
            )
            .map_err(db_err(DbContext::ExamTask))?;
            task_ids.insert(old_id, tx.last_insert_rowid());
        }

        // Aufgabenpunkte mit beiden Zuordnungen (aufgabe und schüler) umhängen.
        let task_points: Vec<(i64, i64, f64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT p.task_id, p.student_id, p.points
                     FROM task_points p
                     JOIN exam_tasks t ON t.id = p.task_id
                     JOIN exams e ON e.id = t.exam_id
                     WHERE e.class_id = ?1 ORDER BY p.id",
                )
                .map_err(to_err)?;
            stmt.query_map(params![class_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?
        };
        for (old_task_id, old_student_id, points) in task_points {
            let new_task_id = task_ids.get(&old_task_id).copied().ok_or_else(|| {
                format!("Aufgabe {old_task_id} der Quellklasse wurde nicht gefunden.")
            })?;
            let new_student_id = student_ids.get(&old_student_id).copied().ok_or_else(|| {
                format!("Schüler {old_student_id} der Quellklasse wurde nicht gefunden.")
            })?;
            tx.execute(
                "INSERT INTO task_points (task_id, student_id, points)
                 VALUES (?1, ?2, ?3)",
                params![new_task_id, new_student_id, points],
            )
            .map_err(db_err(DbContext::TaskPoint))?;
        }

        // Sämtliche Noten des lokalen Schemas kopieren. Prüfungsnoten erhalten die
        // neue exam_id; Einzelnoten mit exam_id = NULL bleiben Einzelnoten.
        let grades: Vec<DuplicateGradeRow> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, student_id, exam_id, value, date, note, weighting, grade_type
                     FROM grades WHERE class_id = ?1 ORDER BY id",
                )
                .map_err(to_err)?;
            stmt.query_map(params![class_id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            })
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?
        };
        for (
            _old_grade_id,
            old_student_id,
            old_exam_id,
            value,
            date,
            note,
            weighting,
            grade_type,
        ) in grades
        {
            let new_student_id = student_ids.get(&old_student_id).copied().ok_or_else(|| {
                format!("Schüler {old_student_id} der Quellklasse wurde nicht gefunden.")
            })?;
            let new_exam_id = match old_exam_id {
                Some(old_exam_id) => Some(
                    exam_ids
                        .get(&old_exam_id)
                        .copied()
                        .ok_or_else(|| {
                            format!("Leistung {old_exam_id} der Quellklasse wurde nicht gefunden.")
                        })?,
                ),
                None => None,
            };
            tx.execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date, note,
                                      weighting, grade_type)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    new_id,
                    new_student_id,
                    new_exam_id,
                    value,
                    date,
                    note,
                    weighting,
                    grade_type
                ],
            )
            .map_err(db_err(DbContext::Grade))?;
        }

        // Nur punktbasierte Leistungen haben einen Recompute-Effekt; direct und
        // average kehren in recompute_exam_grade unverändert zurück.
        for new_exam_id in copied_exam_ids {
            recompute_all_exam_grades(&tx, new_exam_id)?;
        }
    }

    if archive_source {
        tx.execute(
            "UPDATE classes SET archived = 1 WHERE id = ?1",
            params![class_id],
        )
        .map_err(to_err)?;
    }
    let new_class = load_class(&tx, new_id)?;
    tx.commit().map_err(to_err)?;
    Ok(new_class)
}

// ---------- Schüler ----------

// Hinweis zur Namenssortierung: Alle `ORDER BY last_name COLLATE NOCASE` auf students
// liefern nur eine deterministische Basis-Reihenfolge — SQLite-NOCASE faltet nur ASCII,
// sortiert „Ö“ also binär nach „Z“. Die fachliche Sortierung (deutsche Collation, Umlaute
// wie Grundbuchstaben) geschieht im Frontend via src/lib/utils/sortStudents.ts
// (localeCompare "de"); siehe dort.

#[tauri::command]
pub fn list_students(state: State<'_, AppState>, class_id: i64) -> Result<Vec<Student>, String> {
    let conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {STUDENT_COLUMNS}
                 FROM students
                 WHERE class_id = ?1
                 ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE"
        ))
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![class_id], map_student)
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

#[tauri::command]
pub fn add_student(
    state: State<'_, AppState>,
    class_id: i64,
    first_name: String,
    last_name: String,
) -> Result<Student, String> {
    let first_name = required_text(&first_name, MAX_PERSON_NAME_LEN, "Vorname")?;
    let last_name = required_text(&last_name, MAX_PERSON_NAME_LEN, "Nachname")?;
    let mut conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO students (class_id, first_name, last_name) VALUES (?1, ?2, ?3)",
        params![class_id, first_name, last_name],
    )
    .map_err(db_err(DbContext::Student))?;
    let student = Student {
        id: tx.last_insert_rowid(),
        class_id,
        first_name,
        last_name,
        comment: None,
    };
    tx.commit().map_err(to_err)?;
    Ok(student)
}

/// Legt mehrere Schüler in EINER Transaktion an: entweder alle oder keiner.
/// Gedacht für den Listen-Import aus dem Frontend (Bulk-Anlage).
fn add_students_bulk_impl(
    conn: &mut Connection,
    class_id: i64,
    students: Vec<NewStudent>,
) -> Result<Vec<Student>, String> {
    if students.is_empty() {
        return Err("Die Schülerliste darf nicht leer sein.".to_string());
    }
    const MAX_BULK_STUDENTS: usize = 500;
    if students.len() > MAX_BULK_STUDENTS {
        return Err(format!(
            "Die Schülerliste darf höchstens {MAX_BULK_STUDENTS} Einträge enthalten."
        ));
    }
    // Validierung vor der Transaktion, damit ungültige Einträge sofort ablehnen.
    let mut validated = Vec::with_capacity(students.len());
    for student in &students {
        let first_name = required_text(&student.first_name, MAX_PERSON_NAME_LEN, "Vorname")?;
        let last_name = required_text(&student.last_name, MAX_PERSON_NAME_LEN, "Nachname")?;
        validated.push((first_name, last_name));
    }
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    let mut created = Vec::with_capacity(validated.len());
    {
        let mut stmt = tx
            .prepare("INSERT INTO students (class_id, first_name, last_name) VALUES (?1, ?2, ?3)")
            .map_err(to_err)?;
        for (first_name, last_name) in validated {
            stmt.execute(params![class_id, first_name, last_name])
                .map_err(db_err(DbContext::Student))?;
            created.push(Student {
                id: tx.last_insert_rowid(),
                class_id,
                first_name,
                last_name,
                comment: None,
            });
        }
    }
    // Fehler beim Commit -> Transaction wird verworfen, nichts landet in der DB.
    tx.commit().map_err(to_err)?;
    Ok(created)
}

#[tauri::command]
pub fn add_students_bulk(
    state: State<'_, AppState>,
    class_id: i64,
    students: Vec<NewStudent>,
) -> Result<Vec<Student>, String> {
    let mut conn = lock_conn(&state)?;
    add_students_bulk_impl(&mut conn, class_id, students)
}

#[tauri::command]
pub fn update_student(
    state: State<'_, AppState>,
    id: i64,
    class_id: i64,
    first_name: String,
    last_name: String,
) -> Result<Student, String> {
    let first_name = required_text(&first_name, MAX_PERSON_NAME_LEN, "Vorname")?;
    let last_name = required_text(&last_name, MAX_PERSON_NAME_LEN, "Nachname")?;
    let mut conn = lock_conn(&state)?;
    if !student_exists(&conn, id)? {
        return Err(format!("Kein Schüler mit der ID {id} gefunden."));
    }
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    // Der Schüler-Kommentar (students.comment) wird hier NICHT angefasst — dafür gibt es
    // den eigenen Command update_student_comment; das bisherige Kommentar wird nur gelesen,
    // damit der Rückgabe-Datensatz vollständig ist.
    let comment: Option<String> = conn
        .query_row(
            "SELECT comment FROM students WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE students SET class_id = ?1, first_name = ?2, last_name = ?3 WHERE id = ?4",
        params![class_id, first_name, last_name, id],
    )
    .map_err(db_err(DbContext::Student))?;
    tx.commit().map_err(to_err)?;
    Ok(Student {
        id,
        class_id,
        first_name,
        last_name,
        comment,
    })
}

/// Setzt oder löscht den allgemeinen Schüler-Kommentar (students.comment, Migration 0009).
/// `comment = None` bzw. Leerstring löscht den Kommentar (NULL). Validierung: höchstens
/// MAX_COMMENT_LEN Zeichen. Funktioniert auch für Schüler archivierter Klassen.
#[tauri::command]
pub fn update_student_comment(
    state: State<'_, AppState>,
    student_id: i64,
    comment: Option<String>,
) -> Result<Student, String> {
    let mut conn = lock_conn(&state)?;
    update_student_comment_impl(&mut conn, student_id, comment)
}

fn update_student_comment_impl(
    conn: &mut Connection,
    student_id: i64,
    comment: Option<String>,
) -> Result<Student, String> {
    let comment = optional_text(comment, MAX_COMMENT_LEN, "Kommentar")?;
    if !student_exists(conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE students SET comment = ?1 WHERE id = ?2",
        params![comment, student_id],
    )
    .map_err(db_err(DbContext::Student))?;
    let student = tx
        .query_row(
            &format!("SELECT {STUDENT_COLUMNS} FROM students WHERE id = ?1"),
            params![student_id],
            map_student,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(student)
}

#[tauri::command]
pub fn delete_student(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    if !student_exists(&conn, id)? {
        return Err(format!("Kein Schüler mit der ID {id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Alle Noten des Schülers werden über ON DELETE CASCADE entfernt.
    tx.execute("DELETE FROM students WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::Student))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

// ---------- Fächer ----------

#[tauri::command]
pub fn list_subjects(state: State<'_, AppState>) -> Result<Vec<Subject>, String> {
    let conn = lock_conn(&state)?;
    list_subjects_impl(&conn)
}

/// Lädt alle Fächer, sortiert nach sort_order, dann name (sichtbare Reihenfolge der
/// Stammdaten-Liste, Migration 0015; Backfill dort: alphabetisch — Bestand bleibt stabil).
fn list_subjects_impl(conn: &Connection) -> Result<Vec<Subject>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, color, sort_order FROM subjects ORDER BY sort_order, name COLLATE NOCASE")
        .map_err(to_err)?;
    let rows = stmt.query_map([], map_subject).map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Legt ein Fach an. `color` ist Pflicht (subjects.color NOT NULL) und muss ein
/// Hex-Farbcode #RRGGBB sein (UI: feste Palette COLOR_PALETTE); wird klein normalisiert.
#[tauri::command]
pub fn add_subject(
    state: State<'_, AppState>,
    name: String,
    color: Option<String>,
) -> Result<Subject, String> {
    let mut conn = lock_conn(&state)?;
    add_subject_impl(&mut conn, &name, color)
}

fn add_subject_impl(
    conn: &mut Connection,
    name: &str,
    color: Option<String>,
) -> Result<Subject, String> {
    let name = required_text(name, MAX_SUBJECT_NAME_LEN, "Fachname")?;
    let color = required_hex_color(color)?;
    if subject_name_taken(conn, &name, None)? {
        return Err(format!("Ein Fach namens „{name}“ existiert bereits."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Neue Fächer landen hinten in der Liste (MAX + 1, analog zu create_exam_kind).
    let sort_order: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM subjects",
            [],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    tx.execute(
        "INSERT INTO subjects (name, color, sort_order) VALUES (?1, ?2, ?3)",
        params![name, color, sort_order],
    )
    .map_err(db_err(DbContext::Subject))?;
    let subject = tx
        .query_row(
            "SELECT id, name, color, sort_order FROM subjects WHERE id = ?1",
            params![tx.last_insert_rowid()],
            map_subject,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(subject)
}

/// Ändert Name und Farbe eines Fachs (color Pflicht, Hex-Validierung wie bei add_subject).
/// Die neue Fachfarbe wirkt sofort auf alle Klassen ohne eigenen Farboverride
/// (classes.color NULL = Fachfarbe).
#[tauri::command]
pub fn update_subject(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    color: Option<String>,
) -> Result<Subject, String> {
    let mut conn = lock_conn(&state)?;
    update_subject_impl(&mut conn, id, &name, color)
}

fn update_subject_impl(
    conn: &mut Connection,
    id: i64,
    name: &str,
    color: Option<String>,
) -> Result<Subject, String> {
    let name = required_text(name, MAX_SUBJECT_NAME_LEN, "Fachname")?;
    let color = required_hex_color(color)?;
    if !subject_exists(conn, id)? {
        return Err(format!("Kein Fach mit der ID {id} gefunden."));
    }
    if subject_name_taken(conn, &name, Some(id))? {
        return Err(format!("Ein Fach namens „{name}“ existiert bereits."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    // sort_order wird bewusst nicht angefasst — die Reihenfolge ändert nur reorder_subjects.
    tx.execute(
        "UPDATE subjects SET name = ?1, color = ?2 WHERE id = ?3",
        params![name, color, id],
    )
    .map_err(db_err(DbContext::Subject))?;
    let subject = tx
        .query_row(
            "SELECT id, name, color, sort_order FROM subjects WHERE id = ?1",
            params![id],
            map_subject,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(subject)
}

#[tauri::command]
pub fn delete_subject(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_subject_impl(&mut conn, id)
}

fn delete_subject_impl(conn: &mut Connection, id: i64) -> Result<(), String> {
    if !subject_exists(conn, id)? {
        return Err(format!("Kein Fach mit der ID {id} gefunden."));
    }
    // In-Use-Prüfung (Migration 0010, seit 0011 die einzige): solange KLASSEN das Fach
    // verwenden (classes.subject_id NOT NULL + FK), ist Löschen verboten — eine Klasse
    // ohne Fach ist fachlich nicht zulässig. Leistungen/Noten hängen an der Klasse, nicht
    // mehr am Fach (die Legacy-Spalten exams.subject_id/grades.subject_id wurden in
    // Migration 0011 entfernt).
    let class_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM classes WHERE subject_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if class_count > 0 {
        return Err(if class_count == 1 {
            "Fach kann nicht gelöscht werden: 1 Klasse verwendet dieses Fach.".to_string()
        } else {
            format!(
                "Fach kann nicht gelöscht werden: {class_count} Klassen verwenden dieses Fach."
            )
        });
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Zeiteinträge, die das Fach direkt verknüpfen, bleiben als Journal erhalten und
    // verlieren nur die Verknüpfung (ab Migration 0023 per ON DELETE SET NULL, hier
    // zusätzlich explizit — greift auch ohne aktives FK-Pragma).
    tx.execute(
        "UPDATE time_entries SET subject_id = NULL WHERE subject_id = ?1",
        params![id],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    tx.execute("DELETE FROM subjects WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::Subject))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Generischer Sortier-Reorder für Tabellen mit `sort_order`-Spalte (subjects, exam_kinds):
/// `ordered_ids` enthält die IDs in der gewünschten Reihenfolge und muss GENAU alle IDs der
/// Tabelle enthalten — fehlende, fremde oder doppelte IDs werden abgelehnt, ohne dass etwas
/// geschrieben wird. In EINER Transaktion wird sort_order aller Einträge auf den
/// Positionsindex (0..n) gesetzt; idempotent (erneuter Aufruf mit derselben Liste ändert nichts).
/// `table` ist ein interner Konstanten-String (kein User-Input), das Format!-Makro ist daher
/// unkritisch. Reorder ändert keine Eingangsgrößen der Notenberechnung (sort_order ist kein
/// Rechenfaktor) — ein grades-Recompute ist nicht nötig.
fn reorder_sort_order_tx(
    conn: &mut Connection,
    table: &str,
    ordered_ids: &[i64],
) -> Result<(), String> {
    let existing: Vec<i64> = {
        let mut stmt = conn
            .prepare(&format!("SELECT id FROM {table}"))
            .map_err(to_err)?;
        let rows = stmt.query_map([], |row| row.get(0)).map_err(to_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(to_err)?
    };
    let existing_set: HashSet<i64> = existing.iter().copied().collect();
    let given_set: HashSet<i64> = ordered_ids.iter().copied().collect();
    // Exakte Mengengleichheit inkl. Duplikat-/Längenprüfung.
    if ordered_ids.len() != existing.len()
        || given_set.len() != ordered_ids.len()
        || given_set != existing_set
    {
        return Err(format!(
            "Die übergebene Reihenfolge muss genau alle Einträge von „{table}“ enthalten — fehlende, fremde oder doppelte IDs sind nicht erlaubt."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    for (index, id) in ordered_ids.iter().enumerate() {
        tx.execute(
            &format!("UPDATE {table} SET sort_order = ?1 WHERE id = ?2"),
            params![index as i64, id],
        )
        .map_err(to_err)?;
    }
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Sortiert die Fächer neu (Drag-and-Drop/Pfeile in der Stammdaten-Liste): `ordered_ids`
/// in der gewünschten Reihenfolge, sort_order = Positionsindex. Idempotent, eine Transaktion.
#[tauri::command]
pub fn reorder_subjects(state: State<'_, AppState>, ordered_ids: Vec<i64>) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    reorder_sort_order_tx(&mut conn, "subjects", &ordered_ids)
}

// ---------- Klassen-Übersicht (Notenmatrix) ----------

/// Gesamtgewicht aller Noten einer Klasse: Summe der `exams.weighting` aller Leistungen
/// der Klasse plus Summe der `grades.weighting` aller Einzelnoten der Klasse
/// (klassenweit, ohne Schülerbezug). Ab Migration 0010 fach-los auf Klassenebene
/// (eine Klasse = ein Fach; die Fach-Zugehörigkeit läuft über classes.subject_id).
fn class_weight_total(conn: &Connection, class_id: i64) -> Result<f64, String> {
    let exams_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(weighting), 0.0) FROM exams WHERE class_id = ?1",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let grades_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(weighting), 0.0) FROM grades
             WHERE class_id = ?1 AND exam_id IS NULL",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    Ok(exams_sum + grades_sum)
}

/// Halbjahres-Filter als aufgelöster Tupel-Typ: `Some((Halbjahr, Grenze „MM-TT“))`.
/// Ableitung des Halbjahrs eines Datums IMMER über `terms::term_of_date` (zentral).
type TermFilter<'a> = Option<(Term, &'a str)>;

/// Eine Noten-Zeile eines Schülers: (exam_id, value, date, effektives Gewicht).
type StudentGradeRow = (Option<i64>, f64, String, f64);

/// Summe der Gewichtungen aller Einzelnoten einer Klasse, optional gefiltert auf ein
/// Halbjahr (Einzelnoten des anderen Halbjahrs zählen nicht; Ableitung über term_of_date).
fn individual_grades_weight_sum(
    conn: &Connection,
    class_id: i64,
    term: TermFilter<'_>,
) -> Result<f64, String> {
    let mut stmt = conn
        .prepare(
            "SELECT date, weighting FROM grades
             WHERE class_id = ?1 AND exam_id IS NULL",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![class_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(to_err)?;
    let mut sum = 0.0;
    for row in rows {
        let (date, weighting) = row.map_err(to_err)?;
        if let Some((t, boundary)) = term
            && term_of_date(&date, boundary) != t
        {
            continue;
        }
        sum += weighting;
    }
    Ok(sum)
}

/// Gesamtgewicht aller Noten eines Schülers in der Klasse: Summe der effektiven Gewichte
/// (Klassenarbeitsnoten mit `exams.weighting`, Einzelnoten mit `grades.weighting`) —
/// jede Noten-Zeile genau einmal. Ab Migration 0010 fach-los (die Klasse hat genau ein Fach).
fn student_class_weight_total(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
) -> Result<f64, String> {
    student_class_weight_total_term(conn, class_id, student_id, &HashSet::new(), None)
}

/// Alle Noten eines Schülers in der Klasse als `(exam_id, value, date, effektives Gewicht)`,
/// gefiltert: Noten der Leistungen in `excluded` entfallen (Szenario-Modus bzw. beim
/// Halbjahres-Filter die Leistungen des anderen Halbjahrs); bei `term = Some(..)` entfallen
/// zusätzlich die Einzelnoten (`exam_id IS NULL`) des anderen Halbjahrs. Die Halbjahres-
/// Ableitung läuft zentral über `terms::term_of_date`.
fn student_grade_rows_filtered(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
    excluded: &HashSet<i64>,
    term: TermFilter<'_>,
) -> Result<Vec<StudentGradeRow>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT g.exam_id, g.value, g.date, CASE WHEN g.exam_id IS NULL THEN g.weighting ELSE e.weighting END,
                    e.input_mode
             FROM grades g
             LEFT JOIN exams e ON g.exam_id = e.id
             WHERE g.student_id = ?1 AND g.class_id = ?2",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![student_id, class_id], |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })
        .map_err(to_err)?;
    type RawGradeRow = (Option<i64>, f64, String, f64, Option<String>);
    let mut out: Vec<RawGradeRow> = Vec::new();
    for row in rows {
        let (exam_id, value, date, weight, mode) = row.map_err(to_err)?;
        if exam_id.is_some_and(|id| excluded.contains(&id)) {
            continue;
        }
        if exam_id.is_none()
            && let Some((t, boundary)) = term
            && term_of_date(&date, boundary) != t
        {
            continue;
        }
        out.push((exam_id, value, date, weight, mode));
    }
    // Durchschnittsleistungen ('average'): alle Einzelnoten des Schülers in DIESER
    // Leistung werden zu EINER Zeile kollabiert — gerundeter Durchschnitt mit der
    // Gewichtung der Leistung (unabhängig von der Anzahl der Einzelnoten).
    let mut collapsed: Vec<StudentGradeRow> = Vec::new();
    let mut avg_groups: HashMap<i64, (Vec<f64>, String, f64)> = HashMap::new();
    let mut avg_order: Vec<i64> = Vec::new();
    for (exam_id, value, date, weight, mode) in out {
        match exam_id {
            None => collapsed.push((None, value, date, weight)),
            Some(id) if mode.as_deref() == Some(InputMode::Average.as_str()) => {
                let entry = avg_groups
                    .entry(id)
                    .or_insert_with(|| {
                        avg_order.push(id);
                        (Vec::new(), date, weight)
                    });
                entry.0.push(value);
            }
            Some(id) => collapsed.push((Some(id), value, date, weight)),
        }
    }
    for id in avg_order {
        let (values, date, weight) = avg_groups.remove(&id).unwrap();
        if let Some(avg) = average_grade(&values) {
            collapsed.push((Some(id), avg, date, weight));
        }
    }
    Ok(collapsed)
}

/// Wie `student_class_weight_total`, aber gefiltert wie `student_grade_rows_filtered`
/// (Noten der Leistungen in `excluded` und Einzelnoten des anderen Halbjahrs bei `term`
/// ausgenommen — Ableitung des Halbjahrs über `terms::term_of_date`).
fn student_class_weight_total_term(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
    excluded: &HashSet<i64>,
    term: TermFilter<'_>,
) -> Result<f64, String> {
    let rows = student_grade_rows_filtered(conn, class_id, student_id, excluded, term)?;
    Ok(rows.iter().map(|(_, _, _, w)| *w).sum())
}

/// Alle Noten eines Schülers in der Klasse als `(Notenwert, effektives Gewicht)`-Paare.
/// Klassenarbeitsnoten mit `exams.weighting`, Einzelnoten mit `grades.weighting` —
/// jede Noten-Zeile genau einmal gewichtet (keine Doppelgewichtung).
/// Nur in Tests direkt genutzt (Produktiv-Code ruft die `_filtered`-Variante).
#[cfg(test)]
fn student_notes_with_weights(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
) -> Result<Vec<(f64, f64)>, String> {
    student_notes_with_weights_excluding(conn, class_id, student_id, &HashSet::new())
}

/// Wie `student_notes_with_weights`, aber ohne die Noten der Leistungen in `excluded`
/// (Szenario-Modus der Klassen-Übersicht: deaktivierte Leistungen fließen nicht in den
/// Schnitt ein; Einzelnoten `exam_id IS NULL` bleiben unberührt).
/// Nur in Tests direkt genutzt.
#[cfg(test)]
fn student_notes_with_weights_excluding(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
    excluded: &HashSet<i64>,
) -> Result<Vec<(f64, f64)>, String> {
    student_notes_with_weights_filtered(conn, class_id, student_id, excluded, None)
}

/// Wie `student_notes_with_weights_excluding`, aber zusätzlich gefiltert auf ein Halbjahr:
/// bei `term = Some((t, grenze))` entfallen auch die Einzelnoten des anderen Halbjahrs
/// (KA-Noten entfernter Leistungen werden ohnehin über `excluded` ausgeblendet).
/// Die Halbjahres-Ableitung läuft zentral über `terms::term_of_date`.
fn student_notes_with_weights_filtered(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
    excluded: &HashSet<i64>,
    term: TermFilter<'_>,
) -> Result<Vec<(f64, f64)>, String> {
    let rows = student_grade_rows_filtered(conn, class_id, student_id, excluded, term)?;
    Ok(rows.into_iter().map(|(_, value, _, weight)| (value, weight)).collect())
}

/// EIN Aufruf für die Matrix: Spalten = Leistungen der Klasse (id, Fach, Art, Datum,
/// Gewichtung, Prozentwirkung), Zeilen = Schüler der Klasse mit `values[i]` = Note in
/// Spalte `columns[i]` (NULL = keine Note) und `average` = gewichteter Schnitt über alle
/// Noten des Schülers in der Klasse (Backend-Berechnung via `weighted_average`).
/// `class_average` ist der gewichtete Klassenschnitt über alle Noten der Klasse
/// (Klassenarbeiten und Einzelnoten).
/// `excluded_exam_ids` (Szenario-Modus, reine Anzeige): die betroffenen Leistungen werden
/// weiterhin als Spalten mitgeliefert, fließen aber nicht mehr in `rows[].average` und
/// `class_average` ein (Einzelnoten bleiben unberührt); ihre `weight_percent` ist `None`,
/// die übrigen Spalten rechnen gegen das Gesamtgewicht OHNE die ausgeschlossenen
/// Leistungen. IDs, die nicht zu Leistungen dieser Klasse gehören, werden ignoriert.
/// Gespeicherte Daten (grades, exams) werden dadurch nicht verändert.
/// `term` (optional, „hj1“/„hj2“): Halbjahres-Filter — bei aktivierter Funktion
/// (app_settings `term_feature_enabled = 1`) entfallen die Leistungsspalten des anderen
/// Halbjahrs komplett aus `columns` und fließen nicht in `rows[].average`, `class_average`
/// und `weight_percent` ein; Einzelnoten werden nach dem abgeleiteten Halbjahr ihres Datums
/// gefiltert (zentral über `terms::term_of_date`). Bei deaktivierter Funktion oder `None`
/// wird der Parameter ignoriert — Verhalten exakt wie ohne Halbjahres-Funktion.
#[tauri::command]
pub fn class_overview(
    state: State<'_, AppState>,
    class_id: i64,
    excluded_exam_ids: Option<Vec<i64>>,
    term: Option<String>,
) -> Result<ClassOverview, String> {
    let conn = lock_conn(&state)?;
    class_overview_impl_term(&conn, class_id, excluded_exam_ids.as_deref(), term.as_deref())
}

/// Nur in Tests direkt genutzt (der Command ruft die `_term`-Variante).
#[cfg(test)]
fn class_overview_impl_excluded(
    conn: &Connection,
    class_id: i64,
    excluded_exam_ids: Option<&[i64]>,
) -> Result<ClassOverview, String> {
    class_overview_impl_term(conn, class_id, excluded_exam_ids, None)
}

fn class_overview_impl_term(
    conn: &Connection,
    class_id: i64,
    excluded_exam_ids: Option<&[i64]>,
    term: Option<&str>,
) -> Result<ClassOverview, String> {
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let grading_scheme_id: i64 = conn
        .query_row(
            "SELECT grading_scheme_id FROM classes WHERE id = ?1",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // Fach der Klasse (Migration 0010: eine Klasse = ein Fach, gelesen über classes.subject_id).
    let (subject_id, subject_name): (i64, String) = conn
        .query_row(
            "SELECT c.subject_id, s.name FROM classes c JOIN subjects s ON s.id = c.subject_id
             WHERE c.id = ?1",
            params![class_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(to_err)?;
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.kind, e.date, e.weighting, e.input_mode, e.title, e.max_points,
                    e.grade1_from, e.grade6_upto
             FROM exams e
             WHERE e.class_id = ?1
             ORDER BY e.date, e.id",
        )
        .map_err(to_err)?;
    let raw_columns = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<f64>>(6)?,
                row.get::<_, Option<f64>>(7)?,
                row.get::<_, Option<f64>>(8)?,
            ))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Szenario-Modus: nur IDs, die tatsächlich Leistungen DIESER Klasse sind, wirken als
    // Ausschluss — fremde/unbekannte IDs werden deterministisch ignoriert.
    let mut excluded: HashSet<i64> = match excluded_exam_ids {
        Some(ids) => ids
            .iter()
            .copied()
            .filter(|id| raw_columns.iter().any(|c| c.0 == *id))
            .collect(),
        None => HashSet::new(),
    };

    // Halbjahres-Filter (nur wenn die Funktion aktiv ist, sonst None): Leistungen des
    // anderen Halbjahrs entfallen komplett aus den Spalten und werden wie Szenario-
    // Ausschlüsse behandelt (Schnitte + Gesamtgewicht ohne sie). Ableitung zentral über
    // term_of_date — keine Inline-Datum-Vergleiche.
    let term_filter = terms::resolve_term_filter(conn, term)?;
    let term_ref = term_filter
        .as_ref()
        .map(|(t, boundary)| (*t, boundary.as_str()));
    let mut raw_columns = raw_columns;
    if let Some((t, boundary)) = term_ref {
        for col in &raw_columns {
            if term_of_date(&col.2, boundary) != t {
                excluded.insert(col.0);
            }
        }
        raw_columns.retain(|(_, _, date, ..)| term_of_date(date, boundary) == t);
    }

    // Prozentwirkung je Leistung: Gewichtung / Gesamtgewicht der Klasse
    // (alle Leistungen der Klasse + alle Einzelnoten der Klasse, inklusive dieser Spalte).
    // Im Szenario-Modus zählt das Gesamtgewicht OHNE die deaktivierten Leistungen
    // (Einzelnoten-Gewichtungen zählen weiterhin); im Halbjahres-Filter zählen nur die
    // Einzelnoten des aktiven Halbjahrs.
    let total = if excluded.is_empty() && term_ref.is_none() {
        class_weight_total(conn, class_id)?
    } else {
        let exams_sum: f64 = raw_columns
            .iter()
            .filter(|(id, ..)| !excluded.contains(id))
            .map(|(_, _, _, weighting, ..)| *weighting)
            .sum();
        let grades_sum = individual_grades_weight_sum(conn, class_id, term_ref)?;
        exams_sum + grades_sum
    };
    let columns = raw_columns
        .into_iter()
        .map(
            |(exam_id, kind, date, weighting, input_mode_raw, title, max_points, grade1_from, grade6_upto)| {
                let input_mode = InputMode::parse(&input_mode_raw).ok_or_else(|| {
                    format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank.")
                })?;
                Ok(ClassOverviewColumn {
                    exam_id,
                    subject_id,
                    subject_name: subject_name.clone(),
                    kind,
                    date,
                    input_mode,
                    weighting,
                    // Deaktivierte Spalten zeigen keine Prozentwirkung.
                    weight_percent: if excluded.contains(&exam_id) {
                        None
                    } else {
                        weight_share(weighting, total)
                    },
                    title,
                    max_points,
                    grade1_from,
                    grade6_upto,
                })
            },
        )
        .collect::<Result<Vec<_>, String>>()?;

    let mut stmt = conn
        .prepare(
            "SELECT id, first_name, last_name, comment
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
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Noten der Klasse als Lookup (exam_id, student_id) -> Zelle (value + note).
    // Durchschnittsleistungen ('average') haben mehrere grades-Zeilen je Schüler: pro
    // (exam_id, student_id) wird live der gerundete Durchschnitt als Zellwert gebildet
    // (keine Materialisierung in grades) und die Details landen im `average`-Feld.
    let mut stmt = conn
        .prepare(
            "SELECT g.exam_id, g.student_id, g.value, g.note, e.input_mode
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
                row.get::<_, Option<String>>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(to_err)?;
    let mut grades: HashMap<(i64, i64), ClassOverviewCell> = HashMap::new();
    let mut avg_values: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for row in grade_rows {
        let (exam_id, student_id, value, note, input_mode) = row.map_err(to_err)?;
        if input_mode == InputMode::Average.as_str() {
            avg_values.entry((exam_id, student_id)).or_default().push(value);
        } else {
            grades.insert(
                (exam_id, student_id),
                ClassOverviewCell {
                    value,
                    note,
                    average: None,
                },
            );
        }
    }
    drop(stmt);
    for ((exam_id, student_id), values) in avg_values {
        if let Some(avg) = average_grade(&values) {
            let summary = AverageGradeSummary::from_average(avg, values.len() as i64);
            grades.insert(
                (exam_id, student_id),
                ClassOverviewCell {
                    value: summary.raw,
                    note: None,
                    average: Some(summary),
                },
            );
        }
    }

    // Einzelnoten der Klasse als Lookup student_id -> Vec<IndividualGrade>
    // (chronologisch absteigend; Fachname über das Fach der Klasse, Migration 0010).
    // Sie sind keine Raster-Spalten, fließen aber gewichtet in den Schüler-Schnitt ein.
    let mut stmt = conn
        .prepare(
            "SELECT g.id, s.name, g.class_id, g.student_id, g.value,
                    g.weighting, g.grade_type, g.date, g.note
             FROM grades g
             JOIN classes c ON c.id = g.class_id
             JOIN subjects s ON s.id = c.subject_id
             WHERE g.class_id = ?1 AND g.exam_id IS NULL
             ORDER BY g.date DESC, g.id DESC",
        )
        .map_err(to_err)?;
    let individual_rows = stmt
        .query_map(params![class_id], map_individual_grade)
        .map_err(to_err)?;
    let mut individual_grades: HashMap<i64, Vec<IndividualGrade>> = HashMap::new();
    for row in individual_rows {
        let grade = row.map_err(to_err)?;
        // Halbjahres-Filter: Einzelnoten des anderen Halbjahrs entfallen (term_of_date).
        if let Some((t, boundary)) = term_ref
            && term_of_date(&grade.date, boundary) != t
        {
            continue;
        }
        individual_grades
            .entry(grade.student_id)
            .or_default()
            .push(grade);
    }
    drop(stmt);

    let mut rows = Vec::with_capacity(students.len());
    // Alle (value, weight)-Paare der Klasse für den Klassenschnitt.
    let mut all_pairs: Vec<(f64, f64)> = Vec::new();
    for (student_id, first_name, last_name, comment) in students {
        let values: Vec<Option<ClassOverviewCell>> = columns
            .iter()
            .map(|col| grades.get(&(col.exam_id, student_id)).cloned())
            .collect();
        let individual = individual_grades.remove(&student_id).unwrap_or_default();
        // Gewichteter Schnitt des Schülers im Backend: KA-Noten mit exams.weighting,
        // Einzelnoten mit grades.weighting — jede Note genau einmal; im Szenario-Modus
        // ohne die deaktivierten Leistungen, im Halbjahres-Filter zusätzlich ohne die
        // Einzelnoten des anderen Halbjahrs.
        let pairs =
            student_notes_with_weights_filtered(conn, class_id, student_id, &excluded, term_ref)?;
        for (value, weight) in &pairs {
            all_pairs.push((*value, *weight));
        }
        let average = weighted_average(&pairs);
        rows.push(ClassOverviewRow {
            student_id,
            first_name,
            last_name,
            comment,
            values,
            individual_grades: individual,
            average,
        });
    }

    Ok(ClassOverview {
        grading_scheme_id,
        class_average: weighted_average(&all_pairs),
        columns,
        rows,
    })
}

// ---------- Leistungen ----------

/// Leistungsliste. Standardmäßig ohne Leistungen archivierter Klassen (`archived = 0`);
/// `include_archived = true` (Archiv-Bereich / Detailauflösung) lässt sie zu.
#[tauri::command]
pub fn list_exams(
    state: State<'_, AppState>,
    class_id: Option<i64>,
    subject_id: Option<i64>,
    include_archived: Option<bool>,
) -> Result<Vec<Exam>, String> {
    let conn = lock_conn(&state)?;
    list_exams_impl(
        &conn,
        class_id,
        subject_id,
        include_archived.unwrap_or(false),
    )
}

fn list_exams_impl(
    conn: &Connection,
    class_id: Option<i64>,
    subject_id: Option<i64>,
    include_archived: bool,
) -> Result<Vec<Exam>, String> {
    // Migration 0010: Fach-Filter und Exam.subject_id laufen über classes.subject_id
    // (eine Klasse = ein Fach); die Legacy-Spalte exams.subject_id wurde in 0011 entfernt.
    let mut stmt = conn
        .prepare(
            "SELECT e.id, c.subject_id, e.class_id, e.date, e.kind, e.title, e.weighting, e.max_points,
                    e.input_mode, e.grade1_from, e.grade6_upto
             FROM exams e
             JOIN classes c ON c.id = e.class_id
             WHERE (?1 IS NULL OR e.class_id = ?1)
               AND (?2 IS NULL OR c.subject_id = ?2)
               AND (?3 = 1 OR c.archived = 0)
             ORDER BY e.date DESC, e.id DESC",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![class_id, subject_id, include_archived], map_exam)
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Legt eine Leistung an. Das Fach ergibt sich ab Migration 0010 aus der Klasse
/// (`classes.subject_id`, eine Klasse = ein Fach) — es gibt kein subject_id-Argument
/// mehr und keine Fach-Spalte mehr an der Leistung (Migration 0011 entfernt
/// `exams.subject_id`); das Fach der Klasse landet nur im Rückgabe-DTO.
/// `max_points` wird nur noch als DTO/DB-Feld gespeichert, aber nicht mehr als Nenner
/// gelesen — der effektive Nenner ist immer die Summe der Aufgaben-Maxima
/// (effective_max_points); die Umrechnung in den Notenwert läuft über das Notenschema
/// der Klasse (nicht mehr pro Arbeit).
/// `input_mode` (Migration 0008): 'points' (Default, berechnet aus Punkten) oder 'direct'
/// (einfache Leistung — Note wird direkt im Raster erfasst; max_points und die Schwellen
/// werden dann ignoriert und als NULL gespeichert). `grade1_from`/`grade6_upto` sind die
/// optionalen pro-Leistungs-Schwellen („1 ab X %“ / „6 bis Y %“) für 'grade'-Schemata.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn add_exam(
    state: State<'_, AppState>,
    class_id: i64,
    date: String,
    kind: String,
    title: Option<String>,
    weighting: Option<f64>,
    max_points: Option<f64>,
    input_mode: Option<String>,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Result<Exam, String> {
    let date = valid_date(&date, "Datum")?;
    let kind = required_text(&kind, MAX_EXAM_KIND_LEN, "Art der Klassenarbeit")?;
    let title = optional_text(title, MAX_EXAM_TITLE_LEN, "Titel")?;
    let weighting = valid_weighting(weighting)?;
    let input_mode = valid_input_mode(input_mode)?;
    let mut conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    // Fach der Klasse (Migration 0010) — landet nur im Rückgabe-DTO (Exam.subject_id),
    // nicht mehr in der DB (exams.subject_id entfällt in Migration 0011).
    let subject_id: i64 = conn
        .query_row(
            "SELECT subject_id FROM classes WHERE id = ?1",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // Bei 'direct' und 'average' sind Punktefelder und Schwellen fachlich nicht relevant -> NULL.
    let max_points = if input_mode == InputMode::Points {
        valid_exam_max_points(max_points)?
    } else {
        None
    };
    let scheme = class_scheme(&conn, class_id)?;
    let (grade1_from, grade6_upto) =
        valid_exam_thresholds(&scheme, input_mode, grade1_from, grade6_upto)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO exams (class_id, date, kind, title, weighting, max_points,
                            input_mode, grade1_from, grade6_upto)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            class_id,
            date,
            kind,
            title,
            weighting,
            max_points,
            input_mode.as_str(),
            grade1_from,
            grade6_upto
        ],
    )
    .map_err(db_err(DbContext::Exam))?;
    let exam = Exam {
        id: tx.last_insert_rowid(),
        subject_id,
        class_id,
        date,
        kind,
        title,
        weighting,
        max_points,
        input_mode,
        grade1_from,
        grade6_upto,
    };
    tx.commit().map_err(to_err)?;
    Ok(exam)
}

/// Aktualisiert eine Leistung. Das Fach folgt ab Migration 0010 der (ggf. gewechselten)
/// Klasse — `update_exam` nimmt kein subject_id mehr entgegen und schreibt keins mehr
/// (die Legacy-Spalten exams.subject_id/grades.subject_id entfallen in Migration 0011);
/// beim Klassenwechsel werden nur noch class_id/date der mitgezogenen Noten gesetzt.
/// Modus-Wechsel (input_mode) nachträglich sind erlaubt,
/// aber mit Datenfolgen verbunden (Dokumentation, Migration 0008): Wechsel auf 'direct' —
/// max_points und Schwellen werden auf NULL gesetzt, vorhandene exam_tasks/task_points
/// bleiben in der DB erhalten, werden aber nicht mehr verwendet (recompute_exam_grade ist
/// für 'direct' ein No-Op), die bisher berechneten Noten bleiben als direkt erfasste Noten
/// stehen. Wechsel zurück auf 'points' — die Noten werden erneut aus den Punkten berechnet
/// (unvollständige Punkte -> keine Note, siehe recompute_exam_grade).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_exam(
    state: State<'_, AppState>,
    id: i64,
    class_id: i64,
    date: String,
    kind: String,
    title: Option<String>,
    weighting: Option<f64>,
    max_points: Option<f64>,
    input_mode: Option<String>,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Result<Exam, String> {
    let date = valid_date(&date, "Datum")?;
    let kind = required_text(&kind, MAX_EXAM_KIND_LEN, "Art der Klassenarbeit")?;
    let title = optional_text(title, MAX_EXAM_TITLE_LEN, "Titel")?;
    let weighting = valid_weighting(weighting)?;
    let input_mode = valid_input_mode(input_mode)?;
    let mut conn = lock_conn(&state)?;
    if !exam_exists(&conn, id)? {
        return Err(format!("Keine Klassenarbeit mit der ID {id} gefunden."));
    }
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    // Fach der (neuen) Klasse — landet nur im Rückgabe-DTO (Exam.subject_id), nicht mehr
    // in der DB (exams.subject_id entfällt in Migration 0011).
    let subject_id: i64 = conn
        .query_row(
            "SELECT subject_id FROM classes WHERE id = ?1",
            params![class_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // Bei 'direct' und 'average' sind Punktefelder und Schwellen fachlich nicht relevant -> NULL.
    let max_points = if input_mode == InputMode::Points {
        valid_exam_max_points(max_points)?
    } else {
        None
    };
    let scheme = class_scheme(&conn, class_id)?;
    let (grade1_from, grade6_upto) =
        valid_exam_thresholds(&scheme, input_mode, grade1_from, grade6_upto)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE exams SET class_id = ?1, date = ?2, kind = ?3, title = ?4, weighting = ?5,
                        max_points = ?6, input_mode = ?7, grade1_from = ?8, grade6_upto = ?9
         WHERE id = ?10",
        params![
            class_id,
            date,
            kind,
            title,
            weighting,
            max_points,
            input_mode.as_str(),
            grade1_from,
            grade6_upto,
            id
        ],
    )
    .map_err(db_err(DbContext::Exam))?;
    // Bestehende Noten mitziehen, damit class_id/date der Noten zur Leistung passen.
    tx.execute(
        "UPDATE grades SET class_id = ?1, date = ?2 WHERE exam_id = ?3",
        params![class_id, date, id],
    )
    .map_err(db_err(DbContext::Grade))?;
    // Geänderte Klasse (anderes Schema/Fach), Schwellen-Overrides oder Modus: berechnete
    // Noten neu bestimmen (Nenner = Aufgaben-Summe; bei input_mode 'direct' No-Op je Schüler).
    recompute_all_exam_grades(&tx, id)?;
    tx.commit().map_err(to_err)?;
    Ok(Exam {
        id,
        subject_id,
        class_id,
        date,
        kind,
        title,
        weighting,
        max_points,
        input_mode,
        grade1_from,
        grade6_upto,
    })
}

/// Löscht eine Leistung physisch und atomar: in EINER Transaktion werden zuerst die
/// abhängigen Datensätze entfernt (task_points -> exam_tasks -> grades mit exam_id),
/// dann die Leistung selbst. Die expliziten DELETEs stellen sicher, dass auch ohne
/// aktives `PRAGMA foreign_keys` keine Waisen zurückbleiben; die ON-DELETE-CASCADE-FKs
/// (Migration 0003) sind ein zusätzliches Sicherheitsnetz. Schlägt ein Schritt fehl,
/// rollt die Transaktion zurück und es bleibt nichts stehen. Einzelnoten
/// (grades.exam_id IS NULL) werden nicht angetastet.
fn delete_exam_tx(conn: &mut Connection, id: i64) -> Result<(), String> {
    if !exam_exists(conn, id)? {
        return Err(format!("Keine Klassenarbeit mit der ID {id} gefunden."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "DELETE FROM task_points WHERE task_id IN (SELECT id FROM exam_tasks WHERE exam_id = ?1)",
        params![id],
    )
    .map_err(db_err(DbContext::TaskPoint))?;
    tx.execute("DELETE FROM exam_tasks WHERE exam_id = ?1", params![id])
        .map_err(db_err(DbContext::ExamTask))?;
    tx.execute("DELETE FROM grades WHERE exam_id = ?1", params![id])
        .map_err(db_err(DbContext::Grade))?;
    // Zeiteinträge der Leistung bleiben als Journal erhalten und verlieren nur die
    // Verknüpfung (ab Migration 0023 per ON DELETE SET NULL, hier zusätzlich explizit —
    // greift auch ohne aktives FK-Pragma).
    tx.execute(
        "UPDATE time_entries SET exam_id = NULL WHERE exam_id = ?1",
        params![id],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    tx.execute("DELETE FROM exams WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::Exam))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

#[tauri::command]
pub fn delete_exam(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_exam_tx(&mut conn, id)
}

// ---------- Noten ----------

/// Setzt die Note einer Leistung direkt (Upsert in grades) — Erfassungsweg für
/// Leistungen mit input_mode 'direct' (Raster onBlur). Leistungen mit
/// input_mode 'points' werden abgelehnt: Deren grades-Zeilen (exam_id NOT NULL)
/// sind derived state und werden ausschließlich über den Recompute-Pfad
/// (set_task_points, Aufgaben-/Leistungs-Änderungen) geschrieben.
/// `note` ist OPTIONAL und zweistufig: `None` = Kommentar (grades.note) wird NICHT
/// angefasst (der onBlur-Upsert darf einen bestehenden Noten-Kommentar nicht wischen),
/// `Some(text)` = Kommentar setzen (Leerstring nach Trim = löschen/NULL).
/// Validierung: max. MAX_NOTE_LEN Zeichen.
#[tauri::command]
pub fn set_grade(
    state: State<'_, AppState>,
    exam_id: i64,
    student_id: i64,
    value: f64,
    note: Option<String>,
) -> Result<Grade, String> {
    let mut conn = lock_conn(&state)?;
    set_grade_impl(&mut conn, exam_id, student_id, value, note)
}

fn set_grade_impl(
    conn: &mut Connection,
    exam_id: i64,
    student_id: i64,
    value: f64,
    note: Option<String>,
) -> Result<Grade, String> {
    let note = note
        .map(|n| optional_text(Some(n), MAX_NOTE_LEN, "Notiz"))
        .transpose()?;
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    // Konsistenzregel: Bei input_mode 'points' sind grades-Zeilen mit exam_id NOT NULL
    // derived state (Recompute-Pfad), bei 'average' werden sie als Einzelnoten über
    // add_grade/delete_grade verwaltet — direkte Noteneingabe (Upsert) ist nur bei
    // 'direct' erlaubt. Die Prüfung gilt für den Erfassungsmodus der Leistung,
    // unabhängig vom Aufgabenstand.
    let input_mode_raw: String = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) != Some(InputMode::Direct) {
        return Err(
            "Direkte Noteneingabe ist nur bei Erfassungsmodus „Note direkt“ möglich. Für diese Leistung wird die Note anders bestimmt (aus Punkten berechnet bzw. Durchschnitt mündlicher Einzelnoten)."
                .to_string(),
        );
    }
    if !student_exists(conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    // Klasse und Datum der Leistung (das Fach ergibt sich über classes.subject_id,
    // Migration 0010; die Legacy-Spalte grades.subject_id entfällt in Migration 0011).
    let (exam_class_id, exam_date) = conn
        .query_row(
            "SELECT e.class_id, e.date
             FROM exams e
             WHERE e.id = ?1",
            params![exam_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                ))
            },
        )
        .map_err(to_err)?;
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != exam_class_id {
        return Err("Schüler gehört nicht zur Klasse dieser Klassenarbeit.".to_string());
    }
    // Scheme-aware Validierung: erlaubter Wertebereich/Raster aus dem Schema der Klasse.
    let scheme = class_scheme(conn, exam_class_id)?;
    let value = valid_grade_value(&scheme, value)?;
    let tx = conn.transaction().map_err(to_err)?;
    let existing_grade_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM grades WHERE exam_id = ?1 AND student_id = ?2",
            params![exam_id, student_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let grade_id =
        match existing_grade_id {
            Some(grade_id) => {
                match note {
                    // Some: Kommentar setzen/leeren; None: bestehende note-Spalte unverändert lassen.
                    Some(note) => {
                        tx.execute(
                            "UPDATE grades SET value = ?1, date = ?2, note = ?3 WHERE id = ?4",
                            params![value, exam_date, note, grade_id],
                        )
                        .map_err(db_err(DbContext::Grade))?;
                    }
                    None => {
                        tx.execute(
                            "UPDATE grades SET value = ?1, date = ?2 WHERE id = ?3",
                            params![value, exam_date, grade_id],
                        )
                        .map_err(db_err(DbContext::Grade))?;
                    }
                }
                grade_id
            }
            None => {
                tx.execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date, note)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![exam_class_id, student_id, exam_id, value, exam_date, note],
            )
            .map_err(db_err(DbContext::Grade))?;
                tx.last_insert_rowid()
            }
        };
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

/// Setzt oder löscht den Kommentar (grades.note) zu einer BESTEHENDEN Note einer
/// Leistung — Erfassungsweg für den Noten-Kommentar im Raster, unabhängig vom
/// input_mode ('points'-Leistungen werden nicht über set_grade erfasst, ihr Kommentar
/// aber hier). `note = None` bzw. Leerstring löscht den Kommentar (NULL).
/// Wirkt sich NUR auf die note-Spalte aus: Wert und Datum der Note bleiben unverändert,
/// und der Punkte-Recompute (recompute_exam_grade) fasst note ebenfalls nicht an —
/// ein Kommentar bleibt beim Über-Speichern der Note (onBlur-Upsert / Punkte-Änderung)
/// erhalten. Fehler, wenn für (exam_id, student_id) noch keine Note existiert.
#[tauri::command]
pub fn set_grade_note(
    state: State<'_, AppState>,
    exam_id: i64,
    student_id: i64,
    note: Option<String>,
) -> Result<Grade, String> {
    let mut conn = lock_conn(&state)?;
    set_grade_note_impl(&mut conn, exam_id, student_id, note)
}

fn set_grade_note_impl(
    conn: &mut Connection,
    exam_id: i64,
    student_id: i64,
    note: Option<String>,
) -> Result<Grade, String> {
    let note = optional_text(note, MAX_NOTE_LEN, "Notiz")?;
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    if !student_exists(conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let exam_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != exam_class_id {
        return Err("Schüler gehört nicht zur Klasse dieser Klassenarbeit.".to_string());
    }
    let tx = conn.transaction().map_err(to_err)?;
    let grade_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM grades WHERE exam_id = ?1 AND student_id = ?2",
            params![exam_id, student_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let grade_id = match grade_id {
        Some(id) => id,
        None => {
            return Err(
                "Für diese Leistung liegt noch keine Note vor — ein Kommentar kann erst zu einer erfassten Note erfasst werden."
                    .to_string(),
            );
        }
    };
    tx.execute(
        "UPDATE grades SET note = ?1 WHERE id = ?2",
        params![note, grade_id],
    )
    .map_err(db_err(DbContext::Grade))?;
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

#[tauri::command]
pub fn list_exam_overview(
    state: State<'_, AppState>,
    exam_id: i64,
) -> Result<Vec<ExamOverviewEntry>, String> {
    let conn = lock_conn(&state)?;
    list_exam_overview_impl(&conn, exam_id)
}

fn list_exam_overview_impl(
    conn: &Connection,
    exam_id: i64,
) -> Result<Vec<ExamOverviewEntry>, String> {
    let input_mode_raw: Option<String> = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let input_mode = input_mode_raw
        .as_deref()
        .and_then(InputMode::parse)
        .ok_or_else(|| format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."))?;
    // Durchschnittsleistung (input_mode 'average', Migration 0017): pro Schüler AVG über
    // alle Einzelnoten (grades mit exam_id = Container) — live aggregiert, keine
    // Materialisierung. AVG/COUNT sind NULL, wenn keine Einzelnote erfasst ist (der LEFT
    // JOIN liefert dann genau eine Zeile mit NULL-Werten -> SELECT-KOALESzenz = NULL).
    if input_mode == InputMode::Average {
        let mut stmt = conn
            .prepare(
                "SELECT s.id, s.first_name, s.last_name, AVG(g.value), COUNT(g.value)
                 FROM students s
                 LEFT JOIN grades g ON g.student_id = s.id AND g.exam_id = ?1
                 WHERE s.class_id = (SELECT class_id FROM exams WHERE id = ?1)
                 GROUP BY s.id
                 ORDER BY s.last_name COLLATE NOCASE, s.first_name COLLATE NOCASE",
            )
            .map_err(to_err)?;
        let rows = stmt
            .query_map(params![exam_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<f64>>(3)?, // AVG(value): NULL ohne Einzelnote
                    row.get::<_, i64>(4)?,         // COUNT(value): 0 ohne Einzelnote
                ))
            })
            .map_err(to_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (student_id, first_name, last_name, raw, n_grades) = row.map_err(to_err)?;
            // SELECT-KOALESzenz: ohne erfasste Einzelnote (COUNT = 0) bleibt die Zelle NULL.
            let (average, value) = match (raw, n_grades) {
                (Some(raw), n) if n > 0 => {
                    let summary = AverageGradeSummary::from_average(
                        average_grade(&[raw]).ok_or_else(|| {
                            "Nicht-endlicher Durchschnittswert in der Datenbank.".to_string()
                        })?,
                        n,
                    );
                    (Some(summary), Some(summary.raw))
                }
                _ => (None, None),
            };
            out.push(ExamOverviewEntry {
                student_id,
                first_name,
                last_name,
                value,
                average,
            });
        }
        return Ok(out);
    }
    // 'points'/'direct': eine grades-Zeile je Schüler (Upsert-Semantik).
    let mut stmt = conn
        .prepare(
            "SELECT s.id, s.first_name, s.last_name, g.value
             FROM students s
             LEFT JOIN grades g ON g.student_id = s.id AND g.exam_id = ?1
             WHERE s.class_id = (SELECT class_id FROM exams WHERE id = ?1)
             ORDER BY s.last_name COLLATE NOCASE, s.first_name COLLATE NOCASE",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![exam_id], |row| {
            Ok(ExamOverviewEntry {
                student_id: row.get(0)?,
                first_name: row.get(1)?,
                last_name: row.get(2)?,
                value: row.get(3)?,
                average: None,
            })
        })
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

// ---------- Einzelnoten einer Durchschnittsleistung (input_mode 'average') ----------

/// Alle grades-Zeilen einer Leistung (bei 'average' die mündlichen Einzelnoten je
/// Schüler, chronologisch aufsteigend), inkl. class_id/exam_id für die Anzeige.
/// Read-only; nur für die Detailansicht von Durchschnittsleistungen gedacht.
#[tauri::command]
pub fn list_exam_grades(
    state: State<'_, AppState>,
    exam_id: i64,
) -> Result<Vec<Grade>, String> {
    let conn = lock_conn(&state)?;
    if !exam_exists(&conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {GRADE_COLUMNS} FROM grades WHERE exam_id = ?1 ORDER BY date, id"
        ))
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![exam_id], map_grade)
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Erfasst eine mündliche Einzelnote in einer Durchschnittsleistung (input_mode 'average'):
/// ganz normale grades-Zeile mit exam_id = Container-Leistung (kein Upsert — beliebig viele
/// Noten je Schüler; Halbjahr erbt sich über den Container). `date` und `note` sind eigene
/// Angaben der Einzelnote; die Gewichtung liegt am Container (exams.weighting), die
/// grades.weighting der Zeile bleibt Default 1.0. Validierung: Leistung muss existieren und
/// im Modus 'average' sein, Schüler muss zur Klasse der Leistung gehören, Notenwert gemäß
/// dem Notenschema der Klasse (Wertebereich + Schritt-Raster), gültiges ISO-Datum.
#[tauri::command]
pub fn add_grade(
    state: State<'_, AppState>,
    exam_id: i64,
    student_id: i64,
    value: f64,
    date: String,
    note: Option<String>,
) -> Result<Grade, String> {
    let mut conn = lock_conn(&state)?;
    add_grade_impl(&mut conn, exam_id, student_id, value, date, note)
}

fn add_grade_impl(
    conn: &mut Connection,
    exam_id: i64,
    student_id: i64,
    value: f64,
    date: String,
    note: Option<String>,
) -> Result<Grade, String> {
    let date = valid_date(&date, "Datum")?;
    let note = optional_text(note, MAX_NOTE_LEN, "Notiz")?;
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let (exam_class_id, input_mode_raw) = conn
        .query_row(
            "SELECT class_id, input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) != Some(InputMode::Average) {
        return Err(
            "Einzelnoten können nur in einer Durchschnittsleistung (Erfassungsmodus „Durchschnitt“) erfasst werden."
                .to_string(),
        );
    }
    if !student_exists(conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != exam_class_id {
        return Err("Schüler gehört nicht zur Klasse dieser Leistung.".to_string());
    }
    // Scheme-aware Validierung: erlaubter Wertebereich/Raster aus dem Schema der Klasse.
    let scheme = class_scheme(conn, exam_class_id)?;
    let value = valid_grade_value(&scheme, value)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO grades (class_id, student_id, exam_id, value, date, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![exam_class_id, student_id, exam_id, value, date, note],
    )
    .map_err(db_err(DbContext::Grade))?;
    let grade_id = tx.last_insert_rowid();
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

/// Löscht eine einzelne mündliche Einzelnote einer Durchschnittsleistung (grades-Zeile mit
/// exam_id NOT NULL, deren Leistung im Modus 'average' ist). Klassenarbeitsnoten anderer
/// Modi (exam_id NOT NULL bei 'points'/'direct') und freie Einzelnoten (exam_id IS NULL)
/// werden abgelehnt. Beim Löschen der ganzen Leistung greift zusätzlich ON DELETE CASCADE
/// (bzw. das explizite DELETE in delete_exam_tx) — alle Einzelnoten des Containers
/// verschwinden mit.
#[tauri::command]
pub fn delete_grade(state: State<'_, AppState>, grade_id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_grade_impl(&mut conn, grade_id)
}

fn delete_grade_impl(conn: &mut Connection, grade_id: i64) -> Result<(), String> {
    // None = keine Zeile; exam_id NULL = freie Einzelnote; sonst Modus der Leistung prüfen.
    let exam_id: Option<Option<i64>> = conn
        .query_row(
            "SELECT exam_id FROM grades WHERE id = ?1",
            params![grade_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let exam_id = match exam_id {
        None => return Err(format!("Keine Note mit der ID {grade_id} gefunden.")),
        Some(None) => {
            return Err(
                "Das ist eine freie Einzelnote und wird über delete_individual_grade gelöscht."
                    .to_string(),
            );
        }
        Some(Some(id)) => id,
    };
    let input_mode_raw: String = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) != Some(InputMode::Average) {
        return Err(
            "Nur Einzelnoten einer Durchschnittsleistung können so gelöscht werden; Noten anderer Leistungsarten werden über die Leistung verwaltet."
                .to_string(),
        );
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute("DELETE FROM grades WHERE id = ?1", params![grade_id])
        .map_err(db_err(DbContext::Grade))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Löscht die direkt erfasste Note einer Leistung (grades-Zeile mit exam_id = ?1,
/// student_id = ?2) — Löschweg für Leistungen mit input_mode 'direct', den das Raster
/// per onBlur nicht abbilden kann (set_grade mit leerem Feld bedeutet dort „keine
/// Änderung“). Leistungen mit anderem input_mode werden abgelehnt: 'points'-Noten sind
/// derived state (Recompute-Pfad), 'average'-Einzelnoten laufen über delete_grade.
/// Wie delete_grade greift der Löschvorgang nicht in exam_row_locks ein (Sperrzustand
/// ist ein View-Mode-Flag, unabhängig vom Notenbestand) und ruft keinen Recompute auf
/// (recompute_exam_grade ist für 'direct' ein No-Op); Summen/Schnitte werden live aus
/// grades gerechnet und sind nach dem Löschen automatisch aktuell. Fehler, wenn für
/// (exam_id, student_id) keine Note existiert.
#[tauri::command]
pub fn delete_exam_grade(
    state: State<'_, AppState>,
    exam_id: i64,
    student_id: i64,
) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_exam_grade_impl(&mut conn, exam_id, student_id)
}

fn delete_exam_grade_impl(conn: &mut Connection, exam_id: i64, student_id: i64) -> Result<(), String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let input_mode_raw: String = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) != Some(InputMode::Direct) {
        return Err(
            "Direkt erfasste Noten können nur bei Erfassungsmodus „Note direkt“ gelöscht werden. Für diese Leistung wird die Note anders bestimmt (aus Punkten berechnet bzw. Durchschnitt mündlicher Einzelnoten)."
                .to_string(),
        );
    }
    if !student_exists(conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let exam_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != exam_class_id {
        return Err("Schüler gehört nicht zur Klasse dieser Klassenarbeit.".to_string());
    }
    let tx = conn.transaction().map_err(to_err)?;
    let deleted = tx
        .execute(
            "DELETE FROM grades WHERE exam_id = ?1 AND student_id = ?2",
            params![exam_id, student_id],
        )
        .map_err(db_err(DbContext::Grade))?;
    if deleted == 0 {
        return Err(
            "Für diese Leistung liegt noch keine Note vor — es gibt nichts zu löschen.".to_string(),
        );
    }
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Ändert nachträglich den Notenwert einer mündlichen Einzelnote einer
/// Durchschnittsleistung (grades-Zeile mit exam_id NOT NULL, deren Leistung im Modus
/// 'average' ist) — z. B. Inline-Edit eines Noten-Chips in der Detailansicht. Nur `value`
/// wird geändert; Datum und Notiz bleiben unangetastet. Klassenarbeitsnoten anderer Modi
/// und freie Einzelnoten (exam_id IS NULL) werden abgelehnt. Validierung des Werts gegen
/// das Notenschema der Klasse wie bei add_grade.
#[tauri::command]
pub fn update_grade(
    state: State<'_, AppState>,
    grade_id: i64,
    value: f64,
) -> Result<Grade, String> {
    let mut conn = lock_conn(&state)?;
    update_grade_impl(&mut conn, grade_id, value)
}

fn update_grade_impl(conn: &mut Connection, grade_id: i64, value: f64) -> Result<Grade, String> {
    // None = keine Zeile; exam_id NULL = freie Einzelnote; sonst Modus der Leistung prüfen.
    let exam_id: Option<Option<i64>> = conn
        .query_row(
            "SELECT exam_id FROM grades WHERE id = ?1",
            params![grade_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    let exam_id = match exam_id {
        None => return Err(format!("Keine Note mit der ID {grade_id} gefunden.")),
        Some(None) => {
            return Err(
                "Das ist eine freie Einzelnote und wird über update_individual_grade geändert."
                    .to_string(),
            );
        }
        Some(Some(id)) => id,
    };
    let (exam_class_id, input_mode_raw) = conn
        .query_row(
            "SELECT class_id, input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) != Some(InputMode::Average) {
        return Err(
            "Nur Einzelnoten einer Durchschnittsleistung können so geändert werden; Noten anderer Leistungsarten werden über die Leistung verwaltet."
                .to_string(),
        );
    }
    // Scheme-aware Validierung: erlaubter Wertebereich/Raster aus dem Schema der Klasse.
    let scheme = class_scheme(conn, exam_class_id)?;
    let value = valid_grade_value(&scheme, value)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE grades SET value = ?1 WHERE id = ?2",
        params![value, grade_id],
    )
    .map_err(db_err(DbContext::Grade))?;
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

/// Gewichteter Schnitt pro Schüler der Klasse (Endnote; ab Migration 0010 fach-los auf
/// Klassenebene — eine Klasse = ein Fach, siehe classes.subject_id).
/// Klassenarbeitsnoten gehen mit der Gewichtung der Arbeit (exams.weighting) ein,
/// Einzelnoten (exam_id IS NULL) mit ihrer eigenen Gewichtung (grades.weighting) —
/// jede Noten-Zeile wird über den CASE genau einmal gewichtet, eine Doppelgewichtung
/// der Klassenarbeitsnoten ist damit ausgeschlossen. Die Aggregation läuft im Rust
/// via `weighted_average`; der LEFT JOIN ab `students` sorgt dafür, dass Schüler ohne
/// Noten mit `average = NULL` erscheinen (ihre einzige Zeile hat value/w = NULL).
fn query_student_averages(
    conn: &Connection,
    class_id: i64,
) -> Result<Vec<StudentAverage>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT s.id, s.first_name, s.last_name, g.exam_id, g.value,
                    CASE WHEN g.exam_id IS NULL THEN g.weighting ELSE e.weighting END AS w,
                    e.input_mode
             FROM students s
             LEFT JOIN grades g ON g.student_id = s.id AND g.class_id = ?1
             LEFT JOIN exams e ON g.exam_id = e.id
             WHERE s.class_id = ?1
             ORDER BY s.last_name COLLATE NOCASE, s.first_name COLLATE NOCASE, g.id",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<f64>>(4)?,
                row.get::<_, Option<f64>>(5)?,
                row.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(to_err)?;
    // Schüler stehen dank ORDER BY blockweise hintereinander; pro Block die (value, weight)-
    // Paare an weighted_average geben. Zeilen ohne Note (value NULL) tragen nichts bei.
    // Durchschnittsleistungen ('average'): alle Einzelnoten eines Schülers in DIESER
    // Leistung zählen als EINE Note (gerundeter Durchschnitt) mit der Gewichtung der
    // Leistung — unabhängig von der Anzahl der Einzelnoten.
    type Row_ = (Option<i64>, Option<f64>, Option<f64>, Option<String>);
    type ExamGroup = (Vec<f64>, Option<f64>, Option<String>);
    fn pairs_of_block(block: &[Row_]) -> Vec<(f64, f64)> {
        let mut pairs: Vec<(f64, f64)> = Vec::new();
        // Pro Leistung gruppieren (exam_id), um 'average'-Zeilen zusammenzufassen.
        let mut by_exam: HashMap<i64, ExamGroup> = HashMap::new();
        for (exam_id, value, weight, mode) in block {
            match exam_id {
                None => {
                    if let (Some(v), Some(w)) = (value, weight) {
                        pairs.push((*v, *w));
                    }
                }
                Some(id) => {
                    let entry = by_exam.entry(*id).or_insert_with(|| (Vec::new(), *weight, mode.clone()));
                    if let Some(v) = value {
                        entry.0.push(*v);
                    }
                }
            }
        }
        for (values, weight, mode) in by_exam.into_values() {
            if mode.as_deref() == Some(InputMode::Average.as_str())
                && let (Some(avg), Some(w)) = (average_grade(&values), weight)
            {
                pairs.push((avg, w));
            } else if let Some(w) = weight {
                for v in values {
                    pairs.push((v, w));
                }
            }
        }
        pairs
    }
    let mut averages: Vec<StudentAverage> = Vec::new();
    let mut block: Vec<Row_> = Vec::new();
    let mut current: Option<(i64, String, String)> = None;
    for row in rows {
        let (student_id, first_name, last_name, exam_id, value, weight, mode) =
            row.map_err(to_err)?;
        match &current {
            Some((id, _, _)) if *id == student_id => {}
            _ => {
                if let Some((id, first, last)) = current.take() {
                    averages.push(StudentAverage {
                        student_id: id,
                        first_name: first,
                        last_name: last,
                        average: weighted_average(&pairs_of_block(&block)),
                    });
                    block.clear();
                }
                current = Some((student_id, first_name, last_name));
            }
        }
        block.push((exam_id, value, weight, mode));
    }
    if let Some((id, first, last)) = current.take() {
        averages.push(StudentAverage {
            student_id: id,
            first_name: first,
            last_name: last,
            average: weighted_average(&pairs_of_block(&block)),
        });
    }
    Ok(averages)
}

/// Gewichteter Schnitt pro Schüler der Klasse (fach-los ab Migration 0010: das Fach
/// ergibt sich aus der Klasse, classes.subject_id).
#[tauri::command]
pub fn list_student_averages(
    state: State<'_, AppState>,
    class_id: i64,
) -> Result<Vec<StudentAverage>, String> {
    let conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    query_student_averages(&conn, class_id)
}

// ---------- Einzelnoten (Noten ohne Klassenarbeitsbezug) ----------

/// Legt eine Einzelnote an (exam_id = NULL). Das Fach ergibt sich ab Migration 0010 aus
/// der Klasse (classes.subject_id) — es gibt kein subject_id-Argument mehr und keine
/// Fach-Spalte mehr an der Note (Migration 0011 entfernt grades.subject_id). Validierung
/// wie bei den anderen add-Commands: Notenwert gemäß dem Notenschema der Klasse (Wertebereich +
/// Schritt-Raster), Gewichtung positiv, Notentyp aus den festen Werten, gültiges ISO-Datum.
/// Die Gewichtung liegt hier auf der Note selbst (grades.weighting), nicht auf einer Klassenarbeit.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn add_individual_grade(
    state: State<'_, AppState>,
    class_id: i64,
    student_id: i64,
    value: f64,
    weighting: Option<f64>,
    grade_type: String,
    date: String,
    note: Option<String>,
) -> Result<Grade, String> {
    let weighting = valid_weighting(weighting)?;
    let grade_type = valid_grade_type(&grade_type)?.to_string();
    let date = valid_date(&date, "Datum")?;
    let note = optional_text(note, MAX_NOTE_LEN, "Notiz")?;
    let mut conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    if !student_exists(&conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != class_id {
        return Err("Schüler gehört nicht zu dieser Klasse.".to_string());
    }
    // Scheme-aware Validierung: erlaubter Wertebereich/Raster aus dem Schema der Klasse.
    let scheme = class_scheme(&conn, class_id)?;
    let value = valid_grade_value(&scheme, value)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO grades (class_id, student_id, exam_id, value, date, note, weighting, grade_type)
         VALUES (?1, ?2, NULL, ?3, ?4, ?5, ?6, ?7)",
        params![class_id, student_id, value, date, note, weighting, grade_type],
    )
    .map_err(db_err(DbContext::Grade))?;
    let grade_id = tx.last_insert_rowid();
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

/// Alle Einzelnoten eines Schülers (exam_id IS NULL), chronologisch absteigend
/// (neuestes Datum zuerst). Fach-los ab Migration 0010: Der Schüler gehört zu genau
/// einer Klasse, deren Fach (classes.subject_id) per Join aufgelöst wird.
#[tauri::command]
pub fn list_individual_grades(
    state: State<'_, AppState>,
    student_id: i64,
) -> Result<Vec<IndividualGrade>, String> {
    let conn = lock_conn(&state)?;
    if !student_exists(&conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let mut stmt = conn
        .prepare(
            "SELECT g.id, s.name, g.class_id, g.student_id, g.value,
                    g.weighting, g.grade_type, g.date, g.note
             FROM grades g
             JOIN classes c ON c.id = g.class_id
             JOIN subjects s ON s.id = c.subject_id
             WHERE g.exam_id IS NULL AND g.student_id = ?1
             ORDER BY g.date DESC, g.id DESC",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![student_id], map_individual_grade)
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Löscht eine Einzelnote. Klassenarbeitsnoten (exam_id NOT NULL) werden abgelehnt —
/// sie werden über die Leistung verwaltet (set_grade bzw. Löschen der Arbeit).
#[tauri::command]
pub fn delete_individual_grade(state: State<'_, AppState>, grade_id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    // None = keine Zeile; Some(Some(_)) = Klassenarbeitsnote; Some(None) = Einzelnote.
    let exam_id: Option<Option<i64>> = conn
        .query_row(
            "SELECT exam_id FROM grades WHERE id = ?1",
            params![grade_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    match exam_id {
        None => return Err(format!("Keine Note mit der ID {grade_id} gefunden.")),
        Some(Some(_)) => {
            return Err(
                "Das ist eine Klassenarbeitsnote und kann nicht als Einzelnote gelöscht werden."
                    .to_string(),
            );
        }
        Some(None) => {}
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "DELETE FROM grades WHERE id = ?1 AND exam_id IS NULL",
        params![grade_id],
    )
    .map_err(db_err(DbContext::Grade))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Ändert eine Einzelnote nachträglich (Wert, Gewichtung, Typ, Datum, Notiz) —
/// Klassenarbeitsnoten (exam_id NOT NULL) werden abgelehnt. Das Fach folgt ab Migration
/// 0010 der Klasse (classes.subject_id); die Legacy-Spalte grades.subject_id entfällt
/// in Migration 0011. Damit sind Gewichte jederzeit über den bestehenden
/// Edit-Flow anpassbar; Endnote und Anzeigen ergeben sich rein reaktiv aus den Daten.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn update_individual_grade(
    state: State<'_, AppState>,
    grade_id: i64,
    class_id: i64,
    student_id: i64,
    value: f64,
    weighting: Option<f64>,
    grade_type: String,
    date: String,
    note: Option<String>,
) -> Result<Grade, String> {
    let weighting = valid_weighting(weighting)?;
    let grade_type = valid_grade_type(&grade_type)?.to_string();
    let date = valid_date(&date, "Datum")?;
    let note = optional_text(note, MAX_NOTE_LEN, "Notiz")?;
    let mut conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    if !student_exists(&conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    // Scheme-aware Validierung: erlaubter Wertebereich/Raster aus dem Schema der Klasse.
    let scheme = class_scheme(&conn, class_id)?;
    let value = valid_grade_value(&scheme, value)?;
    // Nur Einzelnoten (exam_id IS NULL) sind hier änderbar.
    let exam_id: Option<Option<i64>> = conn
        .query_row(
            "SELECT exam_id FROM grades WHERE id = ?1",
            params![grade_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?;
    match exam_id {
        None => return Err(format!("Keine Note mit der ID {grade_id} gefunden.")),
        Some(Some(_)) => {
            return Err(
                "Das ist eine Klassenarbeitsnote und kann nicht als Einzelnote bearbeitet werden."
                    .to_string(),
            );
        }
        Some(None) => {}
    }
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != class_id {
        return Err("Schüler gehört nicht zu dieser Klasse.".to_string());
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE grades SET class_id = ?1, student_id = ?2, value = ?3,
                            date = ?4, note = ?5, weighting = ?6, grade_type = ?7
         WHERE id = ?8 AND exam_id IS NULL",
        params![
            class_id, student_id, value, date, note, weighting, grade_type, grade_id
        ],
    )
    .map_err(db_err(DbContext::Grade))?;
    let grade = tx
        .query_row(
            &format!("SELECT {GRADE_COLUMNS} FROM grades WHERE id = ?1"),
            params![grade_id],
            map_grade,
        )
        .map_err(to_err)?;
    tx.commit().map_err(to_err)?;
    Ok(grade)
}

// ---------- Gewichtung: aufgelöste Prozentwirkung ----------

/// Prozentuale Wirkung einer Gewichtung als Anteil in 0..=1 (read-only). Ab Migration
/// 0010 fach-los auf Klassenebene (eine Klasse = ein Fach, classes.subject_id).
///
/// Mit `student_id`: relativ zum Gesamtgewicht der Noten dieses Schülers in der Klasse —
/// exakt das Soll-Modell (pro Schüler). Ohne `student_id` (Kontext Leistung
/// anlegen/bearbeiten, Klassenbezug): relativ zum Gesamtgewicht aller Noten der Klasse
/// (Summe der Leistungs-Gewichtungen + Einzelnoten-Gewichtungen).
///
/// `replace_weight`: beim Bearbeiten eines bestehenden Datensatzes die bisherige
/// Gewichtung, die durch `weighting` ersetzt wird (Create-Formulare: None). Damit ist
/// die Anzeige im Edit-Flow exakt: `weighting / (Gesamtgewicht - replace_weight + weighting)`.
/// Liefert `None`, wenn sich kein Gesamtgewicht > 0 ergibt.
pub(crate) fn weight_percent_impl(
    conn: &Connection,
    class_id: i64,
    weighting: f64,
    student_id: Option<i64>,
    replace_weight: Option<f64>,
) -> Result<Option<f64>, String> {
    let w = valid_weighting(Some(weighting))?;
    let existing = match student_id {
        Some(sid) => student_class_weight_total(conn, class_id, sid)?,
        None => class_weight_total(conn, class_id)?,
    };
    let total = existing - replace_weight.unwrap_or(0.0) + w;
    Ok(weight_share(w, total))
}

#[tauri::command]
pub fn weight_percent(
    state: State<'_, AppState>,
    class_id: i64,
    weighting: f64,
    student_id: Option<i64>,
    replace_weight: Option<f64>,
) -> Result<Option<f64>, String> {
    let conn = lock_conn(&state)?;
    if !class_exists(&conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    if let Some(sid) = student_id
        && !student_exists(&conn, sid)?
    {
        return Err(format!("Kein Schüler mit der ID {sid} gefunden."));
    }
    weight_percent_impl(&conn, class_id, weighting, student_id, replace_weight)
}

// ---------- Aufgaben einer Leistung (Punktesystem) ----------

#[tauri::command]
pub fn list_exam_tasks(state: State<'_, AppState>, exam_id: i64) -> Result<Vec<ExamTask>, String> {
    let conn = lock_conn(&state)?;
    if !exam_exists(&conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let mut stmt = conn
        .prepare(
            "SELECT id, exam_id, nr, title, max_points
             FROM exam_tasks
             WHERE exam_id = ?1
             ORDER BY nr, id",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![exam_id], map_exam_task)
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

/// Legt eine Aufgabe an. Die Nummer wird serverseitig vergeben (höchste vorhandene Nr + 1,
/// erste Aufgabe = 1) — in derselben Transaktion wie der INSERT, damit die Vergabe atomar
/// zum Schreiben ist; UNIQUE(exam_id, nr) bleibt als interne Sicherungsnetz bestehen.
fn add_exam_task_tx(
    conn: &mut Connection,
    exam_id: i64,
    title: Option<String>,
    max_points: f64,
) -> Result<ExamTask, String> {
    let title = optional_text(title, MAX_TASK_TITLE_LEN, "Aufgabentitel")?;
    let max_points = valid_task_max_points(max_points)?;
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    // Bei 'direct' (einfache Leistung) gibt es keine Aufgaben — die Note wird im Raster erfasst.
    let input_mode_raw: String = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) == Some(InputMode::Direct) {
        return Err(
            "Für direkte Leistungen (Noteneingabe direkt) werden keine Aufgaben angelegt — die Note wird im Notenraster der Klasse erfasst."
                .to_string(),
        );
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Nächste Nummer = höchste vorhandene Nr dieser Leistung + 1 (leer -> 1). Läuft in der
    // Transaktion, damit die Vergabe nicht von einem parallelen INSERT überholt werden kann.
    let nr: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(nr), 0) + 1 FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    tx.execute(
        "INSERT INTO exam_tasks (exam_id, nr, title, max_points) VALUES (?1, ?2, ?3, ?4)",
        params![exam_id, nr, title, max_points],
    )
    .map_err(db_err(DbContext::ExamTask))?;
    let task = ExamTask {
        id: tx.last_insert_rowid(),
        exam_id,
        nr,
        title,
        max_points,
    };
    // Neue Aufgabe: Für alle Schüler fehlen dadurch Punkte -> berechnete Noten werden NULL.
    recompute_all_exam_grades(&tx, exam_id)?;
    tx.commit().map_err(to_err)?;
    Ok(task)
}

#[tauri::command]
pub fn add_exam_task(
    state: State<'_, AppState>,
    exam_id: i64,
    title: Option<String>,
    max_points: f64,
) -> Result<ExamTask, String> {
    let mut conn = lock_conn(&state)?;
    add_exam_task_tx(&mut conn, exam_id, title, max_points)
}

/// Legt mehrere Aufgaben einer Leistung in EINER Transaktion an: entweder alle oder keine.
/// Gedacht für den Listen-Import aus dem Frontend (Bulk-Anlage). Validierung pro Eintrag
/// VOR dem Schreiben (gleiche Regeln wie add_exam_task_tx); bei einem ungültigen Eintrag
/// wird die gesamte Transaktion abgelehnt, nichts geschrieben. Die Nr wird serverseitig
/// vergeben: fortlaufend ab der aktuell höchsten vorhandenen Nr der Leistung.
fn add_exam_tasks_bulk_impl(
    conn: &mut Connection,
    exam_id: i64,
    tasks: Vec<NewExamTask>,
) -> Result<Vec<ExamTask>, String> {
    if tasks.is_empty() {
        return Err("Die Aufgabenliste darf nicht leer sein.".to_string());
    }
    // Validierung vor der Transaktion, damit ungültige Einträge sofort ablehnen.
    let mut validated = Vec::with_capacity(tasks.len());
    for task in &tasks {
        let title = optional_text(task.title.clone(), MAX_TASK_TITLE_LEN, "Aufgabentitel")?;
        let max_points = valid_task_max_points(task.max_points)?;
        validated.push((title, max_points));
    }
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    // Bei 'direct' (einfache Leistung) gibt es keine Aufgaben (gleiche Regel wie add_exam_task_tx).
    let input_mode_raw: String = conn
        .query_row(
            "SELECT input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if InputMode::parse(&input_mode_raw) == Some(InputMode::Direct) {
        return Err(
            "Für direkte Leistungen (Noteneingabe direkt) werden keine Aufgaben angelegt — die Note wird im Notenraster der Klasse erfasst."
                .to_string(),
        );
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Start-Nr = höchste vorhandene Nr dieser Leistung + 1 (leer -> 1), in derselben
    // Transaktion wie die INSERTs, damit die Vergabe atomar zum Schreiben ist.
    let mut next_nr: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(nr), 0) + 1 FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let mut created = Vec::with_capacity(validated.len());
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO exam_tasks (exam_id, nr, title, max_points) VALUES (?1, ?2, ?3, ?4)",
            )
            .map_err(to_err)?;
        for (title, max_points) in validated {
            let nr = next_nr;
            stmt.execute(params![exam_id, nr, title, max_points])
                .map_err(db_err(DbContext::ExamTask))?;
            created.push(ExamTask {
                id: tx.last_insert_rowid(),
                exam_id,
                nr,
                title,
                max_points,
            });
            next_nr += 1;
        }
    }
    // Neue Aufgaben: Für alle Schüler fehlen dadurch Punkte -> berechnete Noten werden NULL.
    recompute_all_exam_grades(&tx, exam_id)?;
    // Fehler beim Commit -> Transaction wird verworfen, nichts landet in der DB.
    tx.commit().map_err(to_err)?;
    Ok(created)
}

#[tauri::command]
pub fn add_exam_tasks_bulk(
    state: State<'_, AppState>,
    exam_id: i64,
    tasks: Vec<NewExamTask>,
) -> Result<Vec<ExamTask>, String> {
    let mut conn = lock_conn(&state)?;
    add_exam_tasks_bulk_impl(&mut conn, exam_id, tasks)
}

/// Sortiert die Aufgaben einer Leistung neu (Drag-and-Drop): `task_ids` enthält die Task-IDs
/// in der gewünschten Reihenfolge und muss GENAU alle Aufgaben der Leistung enthalten —
/// fehlende, fremde oder doppelte IDs werden abgelehnt, ohne dass etwas geschrieben wird.
/// In einer Transaktion werden alle Aufgaben der Leistung auf 1..n neu nummeriert, exakt in
/// der Reihenfolge der Liste. Titel, max_points und task_points bleiben unberührt.
fn reorder_exam_tasks_tx(
    conn: &mut Connection,
    exam_id: i64,
    task_ids: &[i64],
) -> Result<(), String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let mut stmt = conn
        .prepare("SELECT id FROM exam_tasks WHERE exam_id = ?1")
        .map_err(to_err)?;
    let existing: Vec<i64> = stmt
        .query_map(params![exam_id], |row| row.get(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    let existing_set: HashSet<i64> = existing.iter().copied().collect();
    let given_set: HashSet<i64> = task_ids.iter().copied().collect();
    // Exakte Mengengleichheit inkl. Duplikat-/Längenprüfung: len(task_ids) == len(existing),
    // kein Duplikat in task_ids (given_set.len() == task_ids.len()) und keine fremde/fehlende ID.
    if task_ids.len() != existing.len()
        || given_set.len() != task_ids.len()
        || given_set != existing_set
    {
        return Err(
            "Die übergebene Reihenfolge muss genau alle Aufgaben dieser Leistung enthalten — fehlende, fremde oder doppelte Aufgaben-IDs sind nicht erlaubt."
                .to_string(),
        );
    }
    let tx = conn.transaction().map_err(to_err)?;
    // Phase 1: Nummern vorübergehend negativ auf die eigene ID setzen. SQLite prüft
    // UNIQUE(exam_id, nr) pro Statement (nicht erst beim COMMIT) — ohne diesen Zwischenschritt
    // würde das schrittweise Umnummerieren gegen noch nicht aktualisierte Zeilen verstoßen.
    tx.execute(
        "UPDATE exam_tasks SET nr = -id WHERE exam_id = ?1",
        params![exam_id],
    )
    .map_err(db_err(DbContext::ExamTask))?;
    // Phase 2: 1..n exakt in der übergebenen Reihenfolge vergeben.
    for (index, task_id) in task_ids.iter().enumerate() {
        let nr = (index + 1) as i64;
        tx.execute(
            "UPDATE exam_tasks SET nr = ?2 WHERE id = ?1 AND exam_id = ?3",
            params![task_id, nr, exam_id],
        )
        .map_err(db_err(DbContext::ExamTask))?;
    }
    // Reorder ändert keine Eingangsgrößen der Notenberechnung (Summen sind
    // reihenfolgeunabhängig, nr ist kein Rechenfaktor) — der Recompute ist semantisch ein
    // No-Op, läuft aber mit, damit die Konsistenzregel (jede Änderung an exam_tasks zieht den
    // Recompute der betroffenen grades-Zeilen in derselben Transaktion nach sich) gewahrt bleibt.
    recompute_all_exam_grades(&tx, exam_id)?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

#[tauri::command]
pub fn reorder_exam_tasks(
    state: State<'_, AppState>,
    exam_id: i64,
    task_ids: Vec<i64>,
) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    reorder_exam_tasks_tx(&mut conn, exam_id, &task_ids)
}

/// Aktualisiert Titel/Maximalpunkte einer Aufgabe. Die Nr ist bewusst KEIN Parameter mehr:
/// Sie wird nur über reorder_exam_tasks geändert (einzige Schreibstelle für die Reihenfolge),
/// damit keine Kollisionen mit UNIQUE(exam_id, nr) außerhalb des validierten Reorders entstehen.
fn update_exam_task_tx(
    conn: &mut Connection,
    id: i64,
    title: Option<String>,
    max_points: f64,
) -> Result<ExamTask, String> {
    let title = optional_text(title, MAX_TASK_TITLE_LEN, "Aufgabentitel")?;
    let max_points = valid_task_max_points(max_points)?;
    let (exam_id, nr): (i64, i64) = conn
        .query_row(
            "SELECT exam_id, nr FROM exam_tasks WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Aufgabe mit der ID {id} gefunden."))?;
    // Herabsetzen der Maximalpunktzahl unter bereits eingetragene Punkte verhindern.
    let exceeding: i64 = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM task_points WHERE task_id = ?1 AND points > ?2)",
            params![id, max_points],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if exceeding == 1 {
        return Err(format!(
            "Es sind bereits Punkte über der neuen Maximalpunktzahl von {max_points} eingetragen."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE exam_tasks SET title = ?1, max_points = ?2 WHERE id = ?3",
        params![title, max_points, id],
    )
    .map_err(db_err(DbContext::ExamTask))?;
    // Geänderte Maximalpunktzahl ändert den effektiven Nenner tasks_max_sum (immer die
    // Aufgaben-Summe) -> berechnete Noten in derselben Transaktion neu berechnen.
    recompute_all_exam_grades(&tx, exam_id)?;
    tx.commit().map_err(to_err)?;
    Ok(ExamTask {
        id,
        exam_id,
        nr,
        title,
        max_points,
    })
}

#[tauri::command]
pub fn update_exam_task(
    state: State<'_, AppState>,
    id: i64,
    title: Option<String>,
    max_points: f64,
) -> Result<ExamTask, String> {
    let mut conn = lock_conn(&state)?;
    update_exam_task_tx(&mut conn, id, title, max_points)
}

#[tauri::command]
pub fn delete_exam_task(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    let exam_id: i64 = conn
        .query_row(
            "SELECT exam_id FROM exam_tasks WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Aufgabe mit der ID {id} gefunden."))?;
    let tx = conn.transaction().map_err(to_err)?;
    // task_points werden über ON DELETE CASCADE entfernt.
    tx.execute("DELETE FROM exam_tasks WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::ExamTask))?;
    // Wegfall einer Aufgabe ändert die Vollständigkeit der Punkte -> Noten neu berechnen.
    recompute_all_exam_grades(&tx, exam_id)?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

// ---------- Punkte je Aufgabe ----------

/// Setzt den Punktwert eines Schülers für eine Aufgabe (Upsert) oder entfernt ihn mit
/// `points = NULL`. Validierung: Punkte >= 0 und endlich; Bonuspunkte über dem
/// max_points der Aufgabe sind erlaubt und werden so gespeichert (Warnung im Frontend).
/// Anschließend wird die Note der Leistung neu berechnet und als Upsert in `grades`
/// geschrieben; bei fehlenden Punkten ergibt das keine Note (NULL).
#[tauri::command]
pub fn set_task_points(
    state: State<'_, AppState>,
    task_id: i64,
    student_id: i64,
    points: Option<f64>,
) -> Result<Option<TaskPoint>, String> {
    let mut conn = lock_conn(&state)?;
    let (exam_id, max_points, input_mode_raw) = conn
        .query_row(
            "SELECT t.exam_id, t.max_points, e.input_mode
             FROM exam_tasks t JOIN exams e ON e.id = t.exam_id
             WHERE t.id = ?1",
            params![task_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, f64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Aufgabe mit der ID {task_id} gefunden."))?;
    // Bei 'direct' werden keine Punkte erfasst (ggf. vorhandene Rest-Punkte nach einem
    // Modus-Wechsel bleiben gespeichert, aber ungenutzt und unveränderbar).
    if InputMode::parse(&input_mode_raw) == Some(InputMode::Direct) {
        return Err(
            "Für direkte Leistungen (Noteneingabe direkt) werden keine Punkte erfasst — die Note wird im Notenraster der Klasse eingetragen."
                .to_string(),
        );
    }
    if !student_exists(&conn, student_id)? {
        return Err(format!("Kein Schüler mit der ID {student_id} gefunden."));
    }
    let exam_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM exams WHERE id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let student_class_id: i64 = conn
        .query_row(
            "SELECT class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if student_class_id != exam_class_id {
        return Err("Schüler gehört nicht zur Klasse dieser Klassenarbeit.".to_string());
    }
    let points = match points {
        Some(p) => Some(valid_task_points(p, max_points)?),
        None => None,
    };
    let tx = conn.transaction().map_err(to_err)?;
    let result = match points {
        Some(p) => {
            let existing_id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM task_points WHERE task_id = ?1 AND student_id = ?2",
                    params![task_id, student_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(to_err)?;
            let point_id = match existing_id {
                Some(point_id) => {
                    tx.execute(
                        "UPDATE task_points SET points = ?1 WHERE id = ?2",
                        params![p, point_id],
                    )
                    .map_err(db_err(DbContext::TaskPoint))?;
                    point_id
                }
                None => {
                    tx.execute(
                        "INSERT INTO task_points (task_id, student_id, points) VALUES (?1, ?2, ?3)",
                        params![task_id, student_id, p],
                    )
                    .map_err(db_err(DbContext::TaskPoint))?;
                    tx.last_insert_rowid()
                }
            };
            Some(TaskPoint {
                id: point_id,
                task_id,
                student_id,
                points: p,
            })
        }
        None => {
            tx.execute(
                "DELETE FROM task_points WHERE task_id = ?1 AND student_id = ?2",
                params![task_id, student_id],
            )
            .map_err(db_err(DbContext::TaskPoint))?;
            None
        }
    };
    // Note der Arbeit für diesen Schüler neu berechnen und in grades upsertten
    // (fehlende Punkte -> keine Note -> grades-Eintrag wird entfernt).
    recompute_exam_grade(&tx, exam_id, student_id)?;
    tx.commit().map_err(to_err)?;
    Ok(result)
}

// ---------- Punkte-Übersicht einer Leistung ----------

/// EIN Aufruf für die Punkte-Übersicht: Aufgaben der Arbeit als Spalten, Schüler der
/// Klasse als Zeilen mit Punktwert je Aufgabe, Summe und berechneter Note. Summe und
/// Note sind NULL, solange nicht für alle Aufgaben Punkte eingetragen sind. Die Note
/// wird über das Notenschema der Klasse umgerechnet (Prozentanteil -> Schema-Wert);
/// das Schema liegt der Antwort für Anzeige und Notenspiegel bei.
#[tauri::command]
pub fn exam_point_overview(
    state: State<'_, AppState>,
    exam_id: i64,
) -> Result<ExamPointOverview, String> {
    let conn = lock_conn(&state)?;
    exam_point_overview_impl(&conn, exam_id)
}

pub(crate) fn exam_point_overview_impl(conn: &Connection, exam_id: i64) -> Result<ExamPointOverview, String> {
    let (class_id, max_points, input_mode_raw, grade1_from, grade6_upto) = conn
        .query_row(
            "SELECT class_id, max_points, input_mode, grade1_from, grade6_upto FROM exams WHERE id = ?1",
            params![exam_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<f64>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<f64>>(3)?,
                    row.get::<_, Option<f64>>(4)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."))?;
    let input_mode = InputMode::parse(&input_mode_raw)
        .ok_or_else(|| format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank."))?;
    let scheme = class_scheme(conn, class_id)?;
    // Effektive Schwellentabelle (pro-Leistungs-Overrides bei 'points', beide Schema-Kinds).
    let thresholds = exam_effective_thresholds(&scheme, input_mode, grade1_from, grade6_upto);
    let tasks_max_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(max_points), 0.0) FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    // „Note bei 50 % der Punkte“ (rein lesende Kennzahl): Nur im Punkte-Modus mit
    // mindestens einer Aufgabe (Nenner = Summe der Aufgaben-Maxima, siehe
    // effective_max_points — exams.max_points wird nicht mehr als Nenner gelesen).
    // Die Hälfte der Aufgaben-Summe wird über dieselbe Umrechnung wie die echte
    // Schüler-Note geschickt (scheme_value_for_sum_thresholds ->
    // percent_from_points + value_from_percent mit effektiven Schwellen und der
    // Rundungsregel des Schemas), damit Kachel und Schüler-Noten nie auseinanderlaufen.
    // Sonst None — z. B. Direkt-/Durchschnittsnoten ohne Punktesystem oder ohne
    // Aufgaben (Frontend: keine Anzeige/„–“).
    let grade_at_half_points = if input_mode == InputMode::Points {
        effective_max_points(tasks_max_sum).and_then(|denominator| {
            scheme_value_for_sum_thresholds(&scheme, &thresholds, denominator / 2.0, tasks_max_sum)
        })
    } else {
        None
    };

    let mut stmt = conn
        .prepare(
            "SELECT id, nr, title, max_points
             FROM exam_tasks
             WHERE exam_id = ?1
             ORDER BY nr, id",
        )
        .map_err(to_err)?;
    let tasks = stmt
        .query_map(params![exam_id], |row| {
            Ok(ExamPointOverviewTask {
                id: row.get(0)?,
                nr: row.get(1)?,
                title: row.get(2)?,
                max_points: row.get(3)?,
            })
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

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

    // Punktwerte als Lookup (task_id, student_id) -> points.
    let mut stmt = conn
        .prepare(
            "SELECT p.task_id, p.student_id, p.points
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             WHERE t.exam_id = ?1",
        )
        .map_err(to_err)?;
    let point_rows = stmt
        .query_map(params![exam_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(to_err)?;
    let mut points_map: HashMap<(i64, i64), f64> = HashMap::new();
    for row in point_rows {
        let (task_id, student_id, points) = row.map_err(to_err)?;
        points_map.insert((task_id, student_id), points);
    }
    drop(stmt);

    // Gesperrte Zeilen (Migration 0013): exam_row_locks je Leistung.
    let mut stmt = conn
        .prepare("SELECT student_id FROM exam_row_locks WHERE exam_id = ?1")
        .map_err(to_err)?;
    let locked_ids: HashSet<i64> = stmt
        .query_map(params![exam_id], |row| row.get(0))
        .map_err(to_err)?
        .collect::<Result<HashSet<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Vollständigkeit bei Leistungen OHNE Aufgaben: eine Note (grades) ist gesetzt.
    // (Bei Leistungen mit Aufgaben entscheidet allein das Vorliegen aller task_points.)
    let graded_ids: HashSet<i64> = if tasks.is_empty() {
        let mut stmt = conn
            .prepare("SELECT student_id FROM grades WHERE exam_id = ?1")
            .map_err(to_err)?;
        stmt.query_map(params![exam_id], |row| row.get(0))
            .map_err(to_err)?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(to_err)?
    } else {
        HashSet::new()
    };

    let rows = students
        .into_iter()
        .map(|(student_id, first_name, last_name)| {
            let points: Vec<Option<f64>> = tasks
                .iter()
                .map(|task| points_map.get(&(task.id, student_id)).copied())
                .collect();
            // Summe und Note nur, wenn für alle Aufgaben Punkte vorliegen.
            let complete = if tasks.is_empty() {
                graded_ids.contains(&student_id)
            } else {
                points.iter().all(Option::is_some)
            };
            let sum = if complete && !tasks.is_empty() {
                Some(points.iter().map(|p| p.unwrap_or(0.0)).sum::<f64>())
            } else {
                None
            };
            // Note über das Schema der Klasse (mit effektiven Schwellen): Prozentanteil -> Schema-Wert.
            // Nenner ist immer die Summe der Aufgaben-Maxima (effective_max_points).
            let grade = sum.and_then(|s| {
                scheme_value_for_sum_thresholds(&scheme, &thresholds, s, tasks_max_sum)
            });
            // Sperrzustand datenbasiert: gesperrt (exam_row_locks) > vollständig > unvollständig.
            let row_state = if locked_ids.contains(&student_id) {
                RowState::Locked
            } else if complete {
                RowState::Complete
            } else {
                RowState::Incomplete
            };
            ExamPointOverviewRow {
                student_id,
                first_name,
                last_name,
                points,
                sum,
                grade,
                row_state,
            }
        })
        .collect();

    Ok(ExamPointOverview {
        exam_id,
        tasks,
        max_points,
        input_mode,
        grade1_from,
        grade6_upto,
        scheme: scheme_dto(&scheme),
        grade_at_half_points,
        rows,
    })
}

// ---------- Schwellen-Vorschau pro Leistung (read-only) ----------

/// Read-only Vorschau einer Notenschlüssel-Anpassung pro Leistung: kalkuliert die
/// projizierten Noten, den Notenspiegel und den Notendurchschnitt für die übergebenen
/// Anker-Overrides, OHNE etwas zu persistieren (kein Schreiben in grades). Die Anker-
/// Semantik entspricht exakt dem Persistenzpfad (NULL = Schema-Default; Best/Worst-Anker
/// für beide Schema-Kinds, siehe grading::best_worst_values) — die projizierte Tabelle
/// kommt aus derselben Funktion wie der Recompute-Pfad (`exam_effective_thresholds`),
/// damit Vorschau und später persistierte Noten nie auseinanderlaufen.
///
/// Nur für Leistungen mit input_mode 'points' und mindestens einer Aufgabe mit positivem
/// Maximum (Nenner = Summe der Aufgaben-Maxima). Pro Schüler: Punktesumme aus den
/// erfassten task_points; Prozent und Projektion nur bei FULLSTÄNDIGER Erfassung (Punkte
/// für ALLE Aufgaben) — analog zu `recompute_exam_grade`. `current_value` ist die
/// aktuell GESPEICHERTE Note aus grades (Vergleichswert, keine Neuberechnung).
#[tauri::command]
pub fn preview_exam_thresholds(
    state: State<'_, AppState>,
    exam_id: i64,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Result<ExamThresholdPreview, String> {
    let conn = lock_conn(&state)?;
    preview_exam_thresholds_impl(&conn, exam_id, grade1_from, grade6_upto)
}

pub(crate) fn preview_exam_thresholds_impl(
    conn: &Connection,
    exam_id: i64,
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Result<ExamThresholdPreview, String> {
    // 1. Leistung laden und validieren: existiert, input_mode 'points', Aufgaben mit
    // positivem Maximum (tasks_max_sum > 0).
    let (class_id, input_mode_raw) = conn
        .query_row(
            "SELECT class_id, input_mode FROM exams WHERE id = ?1",
            params![exam_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."))?;
    let input_mode = InputMode::parse(&input_mode_raw)
        .ok_or_else(|| format!("Ungültiger input_mode „{input_mode_raw}“ in der Datenbank."))?;
    if input_mode != InputMode::Points {
        return Err(format!(
            "Die Schwellen-Vorschau ist nur für Leistungen im Modus 'points' möglich (diese Leistung: '{input_mode_raw}')."
        ));
    }
    let tasks_max_sum: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(max_points), 0.0) FROM exam_tasks WHERE exam_id = ?1",
            params![exam_id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if effective_max_points(tasks_max_sum).is_none() {
        return Err(
            "Die Leistung hat keine Aufgaben mit positivem Maximum — eine Schwellen-Vorschau ist nicht möglich."
                .to_string(),
        );
    }
    // 2. Schema der Klasse laden.
    let scheme = class_scheme(conn, class_id)?;
    // 3. Anker-Argumente validieren — exakt dieselben Regeln wie im Persistenzpfad
    // (update_exam/add_exam -> valid_exam_thresholds), inkl. NULL-Normalisierung.
    let (g1, g6) = valid_exam_thresholds(&scheme, InputMode::Points, grade1_from, grade6_upto)?;
    // 4. Effektive Anker (für die Rückgabe) und projizierte Schwellentabelle — dieselbe
    // Funktion wie im Recompute-Pfad, mit Best/Worst-Aufrufkonvention für beide Kinds.
    let (best, worst) = best_worst_values(scheme.kind, scheme.min_value, scheme.max_value);
    let (effective_g1, effective_g6) =
        effective_grade_thresholds(best, worst, &scheme.thresholds, g1, g6);
    let projected_table = exam_effective_thresholds(&scheme, InputMode::Points, g1, g6);

    // Schüler der Klasse (Reihenfolge wie in der Punkte-Übersicht).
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

    // Aufgaben der Leistung (für die Vollständigkeitsprüfung).
    let mut stmt = conn
        .prepare("SELECT id FROM exam_tasks WHERE exam_id = ?1")
        .map_err(to_err)?;
    let task_ids: Vec<i64> = stmt
        .query_map(params![exam_id], |row| row.get(0))
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Punktwerte als Lookup (task_id, student_id) -> points.
    let mut stmt = conn
        .prepare(
            "SELECT p.task_id, p.student_id, p.points
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             WHERE t.exam_id = ?1",
        )
        .map_err(to_err)?;
    let point_rows = stmt
        .query_map(params![exam_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(to_err)?;
    let mut points_map: HashMap<(i64, i64), f64> = HashMap::new();
    for row in point_rows {
        let (task_id, student_id, points) = row.map_err(to_err)?;
        points_map.insert((task_id, student_id), points);
    }
    drop(stmt);

    // Aktuell GESPEICHERTNote je Schüler (Vergleichswert, nicht neu berechnet).
    let mut stmt = conn
        .prepare("SELECT student_id, value FROM grades WHERE exam_id = ?1")
        .map_err(to_err)?;
    let current_map: HashMap<i64, f64> = stmt
        .query_map(params![exam_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(to_err)?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // 5.+6.+7. Zeilen je Schüler, Aggregation (Notenspiegel, Schnitt, Mitgeschrieben).
    let mut rows: Vec<ExamThresholdPreviewRow> = Vec::with_capacity(students.len());
    let mut mitgeschrieben = 0usize;
    let mut current_values: Vec<f64> = Vec::new();
    let mut projected_values: Vec<f64> = Vec::new();
    for (student_id, first_name, last_name) in students {
        // Punkteerfassung: Summe der erfassten Werte; Prozent/Projektion nur bei
        // vollständiger Erfassung (Punkte für ALLE Aufgaben der Leistung).
        let recorded: Vec<f64> = task_ids
            .iter()
            .filter_map(|task_id| points_map.get(&(*task_id, student_id)).copied())
            .collect();
        let complete = recorded.len() == task_ids.len();
        let (points_sum, percent, projected) = if recorded.is_empty() {
            (None, None, None)
        } else {
            let sum: f64 = recorded.iter().sum();
            if complete {
                let pct = percent_from_points(sum, tasks_max_sum);
                let proj = pct.and_then(|p| {
                    value_from_percent(
                        scheme.kind,
                        scheme.rounding_mode,
                        scheme.min_value,
                        scheme.max_value,
                        &projected_table,
                        p,
                    )
                });
                (Some(sum), pct, proj)
            } else {
                (Some(sum), None, None)
            }
        };
        if points_sum.is_some() {
            mitgeschrieben += 1;
        }
        let current_value = current_map.get(&student_id).copied();
        if let Some(v) = current_value {
            current_values.push(v);
        }
        if let Some(v) = projected {
            projected_values.push(v);
        }
        rows.push(ExamThresholdPreviewRow {
            student_id,
            first_name,
            last_name,
            points_sum,
            percent,
            current_value,
            projected_value: projected,
        });
    }

    // Notenspiegel: Zähler je Schema-Stufe (nur Schüler MIT Wert), beste Stufe zuerst.
    let distribution = |values: &[f64]| -> Vec<ExamThresholdPreviewCount> {
        let mut counts: Vec<(f64, usize)> = Vec::new();
        for v in values {
            match counts.iter_mut().find(|(cv, _)| (cv - v).abs() <= 1e-9) {
                Some(entry) => entry.1 += 1,
                None => counts.push((*v, 1)),
            }
        }
        counts.sort_by(|a, b| scheme.kind.compare_best_first(Some(a.0), Some(b.0)));
        counts
            .into_iter()
            .map(|(value, count)| ExamThresholdPreviewCount { value, count })
            .collect()
    };
    // Notendurchschnitt mit EXAKT der Semantik des KPI "Notendurchschnitt" in
    // exam_statistics: auf das Schema-Raster gerundete Noten (round_to_step), dann
    // arithmetisches Mittel (statistics::math::mean).
    let average = |values: &[f64]| -> Option<f64> {
        let rounded: Vec<f64> = values
            .iter()
            .map(|v| statistics::math::round_to_step(scheme.step, *v))
            .collect();
        statistics::math::mean(&rounded)
    };

    Ok(ExamThresholdPreview {
        exam_id,
        tasks_max_sum,
        effective_grade1_from: effective_g1,
        effective_grade6_upto: effective_g6,
        rows,
        distribution_current: distribution(&current_values),
        distribution_projected: distribution(&projected_values),
        average_current: average(&current_values),
        average_projected: average(&projected_values),
        mitgeschrieben,
    })
}

// ---------- Sperre vollständiger Schülerzeilen (Migration 0013) ----------

/// Sperrt Schülerzeilen einer Leistung persistent: idempotenter Upsert (INSERT OR IGNORE)
/// in einer Transaktion. Die Vollständigkeitsprüfung läuft nicht hier, sondern datenbasiert
/// bei jedem Laden der Detailansicht (exam_point_overview -> row_state); hier wird nur der
/// Sperrzustand gespeichert, den das Frontend für vollständige Zeilen meldet.
#[tauri::command]
pub fn lock_exam_rows(
    state: State<'_, AppState>,
    exam_id: i64,
    student_ids: Vec<i64>,
) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    lock_exam_rows_impl(&mut conn, exam_id, &student_ids)
}

fn lock_exam_rows_impl(
    conn: &mut Connection,
    exam_id: i64,
    student_ids: &[i64],
) -> Result<(), String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!(
            "Keine Klassenarbeit mit der ID {exam_id} gefunden."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    for student_id in student_ids {
        tx.execute(
            "INSERT OR IGNORE INTO exam_row_locks (exam_id, student_id) VALUES (?1, ?2)",
            params![exam_id, student_id],
        )
        .map_err(db_err(DbContext::ExamRowLock))?;
    }
    tx.commit().map_err(to_err)?;
    Ok(())
}

/// Gesamtnotendurchschnitt einer Leistung: arithmetisches Mittel aller vergebenen Noten
/// in `grades` mit dieser exam_id (unabhängig vom Erfassungsmodus — bei 'direct' sind das
/// die direkt erfassten Noten). Fehlende Noten (NULL) zählen nicht; bei keiner vergebenen
/// Note ist das Ergebnis None (Frontend zeigt dann einen Platzhalter statt NaN/0).
#[tauri::command]
pub fn exam_grade_average(state: State<'_, AppState>, exam_id: i64) -> Result<Option<f64>, String> {
    let conn = lock_conn(&state)?;
    exam_grade_average_impl(&conn, exam_id)
}

pub(crate) fn exam_grade_average_impl(conn: &Connection, exam_id: i64) -> Result<Option<f64>, String> {
    if !exam_exists(conn, exam_id)? {
        return Err(format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."));
    }
    let avg = conn
        .query_row(
            "SELECT AVG(value) FROM grades WHERE exam_id = ?1 AND value IS NOT NULL",
            params![exam_id],
            |row| row.get::<_, Option<f64>>(0),
        )
        .map_err(to_err)?;
    Ok(avg)
}

// ---------- Score-Seite eines Schülers (read-only) ----------

/// Eine Leistung (Klassenarbeit) auf der Score-Seite eines Schülers: Metadaten plus
/// eingetragene Punkte je Aufgabe, Punktsumme, daraus berechneter Prozentwert und der
/// Schema-Wert der Note (grades.value — dieselbe Quelle wie der gewichtete Schnitt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentScoreExam {
    pub exam_id: i64,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    /// Erfassungsmodus: 'direct' = Note direkt erfasst (keine Punkte), 'points' = berechnet.
    pub input_mode: InputMode,
    /// Gesamtpunktzahl der Arbeit — nur noch DTO-Feld; Nenner für den Prozentwert ist
    /// immer die Summe der Aufgaben-Maxima (tasks), siehe effective_max_points.
    pub max_points: Option<f64>,
    /// Aufgaben der Leistung (Punktesystem); leer bei rein manueller Notenvergabe.
    pub tasks: Vec<ExamPointOverviewTask>,
    /// Punkte des Schülers je Aufgabe (`points[i]` gehört zu `tasks[i]`, NULL = nicht eingetragen).
    pub points: Vec<Option<f64>>,
    /// Punktsumme — nur wenn für ALLE Aufgaben Punkte vorliegen, sonst NULL.
    pub sum_points: Option<f64>,
    /// Prozentwert der Punktsumme (0..=100); NULL ohne vollständige Summe/bestimmbaren Nenner.
    pub percent: Option<f64>,
    /// Schema-Wert der Note (Note bzw. Notenpunkte); NULL, wenn keine Note vorliegt.
    pub value: Option<f64>,
    /// Kommentar zu dieser Note (grades.note); NULL, wenn keiner vorliegt bzw. keine Note.
    pub note: Option<String>,
    /// Prozentuale Wirkung der Gewichtung im Fach des Schülers (Anteil 0..=1), NULL wenn nicht berechenbar.
    pub weight_percent: Option<f64>,
}

/// Eine Einzelnote des Schülers auf der Score-Seite inkl. aufgelöstem Prozentanteil
/// (Gewichtung / Gesamtgewicht der Noten des Schülers im Fach).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentScoreIndividualGrade {
    #[serde(flatten)]
    pub grade: IndividualGrade,
    pub weight_percent: Option<f64>,
}

/// EIN read-only Aufruf für die Score-Seite: Kopf (Schüler, Klasse, Notenschema) plus
/// das eine Fach der Klasse (Migration 0010: eine Klasse = ein Fach) mit Leistungen
/// (Punkte/Prozent/Schema-Wert) und Einzelnoten, jeweils mit Gewichtung und aufgelöstem
/// Prozentanteil, sowie die voraussichtliche Endnote.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudentScoreOverview {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Allgemeiner Schüler-Kommentar (students.comment, Migration 0009); NULL = keiner.
    pub student_comment: Option<String>,
    pub class_id: i64,
    pub class_name: String,
    /// Archiv-Flag der Klasse — die Score-Seite ist auch für archivierte Klassen
    /// aufrufbar (Archiv-Bereich) und kennzeichnet das visuell.
    pub archived: bool,
    /// Notenschema der Klasse (Bewertungssystem für Anzeige/Farbskala der Werte).
    pub scheme: GradingScheme,
    /// Fach der Klasse (classes.subject_id) inkl. Fachfarbe; class_color ist die
    /// individuelle Übersteuerung der Klasse (NULL = Fachfarbe, Default).
    pub subject_id: i64,
    pub subject_name: String,
    pub subject_color: String,
    pub class_color: Option<String>,
    /// Leistungen der Klasse (chronologisch aufsteigend).
    pub exams: Vec<StudentScoreExam>,
    /// Einzelnoten des Schülers (chronologisch absteigend).
    pub individual_grades: Vec<StudentScoreIndividualGrade>,
    /// Gewichteter Mittelwert aller Noten des Schülers in der Klasse (bestehende Backend-Logik
    /// `weighted_average`, KA-Noten mit exams.weighting, Einzelnoten mit grades.weighting);
    /// NULL, wenn der Schüler noch keine Noten hat.
    pub average: Option<f64>,
}

/// EIN read-only Aufruf für die Score-Seite eines Schülers (erweiterte Gesamtansicht zu
/// `/classes/[classId]/students/[studentId]/score`). Validierung wie überall: Klasse und
/// Schüler müssen existieren und der Schüler muss zur Klasse gehören.
/// Ab Migration 0010 fach-los: eine Klasse = ein Fach (classes.subject_id), die Seite
/// liefert genau dieses eine Fach statt einer Fachliste.
/// `term` (optional, „hj1“/„hj2“): Halbjahres-Filter wie in `class_overview` — bei
/// aktivierter Funktion entfallen Leistungen/Einzelnoten des anderen Halbjahrs und fließen
/// nicht in `average` und `weight_percent` ein; bei deaktivierter Funktion wird der
/// Parameter ignoriert.
#[tauri::command]
pub fn student_score_overview(
    state: State<'_, AppState>,
    class_id: i64,
    student_id: i64,
    term: Option<String>,
) -> Result<StudentScoreOverview, String> {
    let conn = lock_conn(&state)?;
    student_score_overview_impl_term(&conn, class_id, student_id, term.as_deref())
}

/// Nur in Tests direkt genutzt (der Command ruft die `_term`-Variante).
#[cfg(test)]
pub(crate) fn student_score_overview_impl(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
) -> Result<StudentScoreOverview, String> {
    student_score_overview_impl_term(conn, class_id, student_id, None)
}

pub(crate) fn student_score_overview_impl_term(
    conn: &Connection,
    class_id: i64,
    student_id: i64,
    term: Option<&str>,
) -> Result<StudentScoreOverview, String> {
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    let (first_name, last_name, student_comment, student_class_id) = conn
        .query_row(
            "SELECT first_name, last_name, comment, class_id FROM students WHERE id = ?1",
            params![student_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .optional()
        .map_err(to_err)?
        .ok_or_else(|| format!("Kein Schüler mit der ID {student_id} gefunden."))?;
    if student_class_id != class_id {
        return Err("Schüler gehört nicht zu dieser Klasse.".to_string());
    }
    // Klasse inkl. Fach (classes.subject_id), Fachfarbe und Farbübersteuerung (Migration 0010).
    let (class_name, class_archived, subject_id, subject_name, subject_color, class_color): (
        String,
        bool,
        i64,
        String,
        String,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT c.name, c.archived, c.subject_id, s.name, s.color, c.color
             FROM classes c JOIN subjects s ON s.id = c.subject_id
             WHERE c.id = ?1",
            params![class_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .map_err(to_err)?;
    let scheme = class_scheme(conn, class_id)?;

    // Leistungen der Klasse (chronologisch aufsteigend) — fach-los, da ein Fach je Klasse;
    // Exam.subject_id wird über classes.subject_id per Join aufgelöst (Migration 0011).
    let mut stmt = conn
        .prepare(
            "SELECT e.id, c.subject_id, e.class_id, e.date, e.kind, e.title, e.weighting, e.max_points,
                    e.input_mode, e.grade1_from, e.grade6_upto
             FROM exams e
             JOIN classes c ON c.id = e.class_id
             WHERE e.class_id = ?1
             ORDER BY e.date, e.id",
        )
        .map_err(to_err)?;
    let exam_rows = stmt
        .query_map(params![class_id], map_exam)
        .map_err(to_err)?;
    let mut exams: Vec<Exam> = exam_rows.collect::<Result<Vec<_>, _>>().map_err(to_err)?;
    drop(stmt);

    // Halbjahres-Filter: Leistungen des anderen Halbjahrs entfallen (term_of_date);
    // ihre IDs landen im Ausschluss-Set, damit ihre Noten nicht in Schnitt/Gewicht zählen.
    let term_filter = terms::resolve_term_filter(conn, term)?;
    let term_ref = term_filter
        .as_ref()
        .map(|(t, boundary)| (*t, boundary.as_str()));
    let mut excluded_exams: HashSet<i64> = HashSet::new();
    if let Some((t, boundary)) = term_ref {
        for e in &exams {
            if term_of_date(&e.date, boundary) != t {
                excluded_exams.insert(e.id);
            }
        }
        exams.retain(|e| term_of_date(&e.date, boundary) == t);
    }

    // Noten des Schülers je Leistung als Lookup exam_id -> (value, note). Bei
    // Durchschnittsleistungen ('average') mehrere Zeilen je Leistung: live zum gerundeten
    // Durchschnitt kollabieren (die Einzelnoten bleiben in grades unangetastet).
    let average_exam_ids: HashSet<i64> = exams
        .iter()
        .filter(|e| e.input_mode == InputMode::Average)
        .map(|e| e.id)
        .collect();
    let mut stmt = conn
        .prepare(
            "SELECT exam_id, value, note FROM grades
             WHERE class_id = ?1 AND student_id = ?2 AND exam_id IS NOT NULL",
        )
        .map_err(to_err)?;
    let grade_rows = stmt
        .query_map(params![class_id, student_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })
        .map_err(to_err)?;
    let mut exam_grades: HashMap<i64, (f64, Option<String>)> = HashMap::new();
    let mut avg_values: HashMap<i64, Vec<f64>> = HashMap::new();
    for row in grade_rows {
        let (exam_id, value, note) = row.map_err(to_err)?;
        if average_exam_ids.contains(&exam_id) {
            avg_values.entry(exam_id).or_default().push(value);
        } else {
            exam_grades.insert(exam_id, (value, note));
        }
    }
    drop(stmt);
    for (exam_id, values) in avg_values {
        if let Some(avg) = average_grade(&values) {
            exam_grades.insert(exam_id, (avg, None));
        }
    }

    // Einzelnoten des Schülers (chronologisch absteigend; Fachname über das Fach der
    // Klasse, Migration 0010).
    let mut stmt = conn
        .prepare(
            "SELECT g.id, s.name, g.class_id, g.student_id, g.value,
                    g.weighting, g.grade_type, g.date, g.note
             FROM grades g
             JOIN classes c ON c.id = g.class_id
             JOIN subjects s ON s.id = c.subject_id
             WHERE g.class_id = ?1 AND g.student_id = ?2 AND g.exam_id IS NULL
             ORDER BY g.date DESC, g.id DESC",
        )
        .map_err(to_err)?;
    let individual_rows = stmt
        .query_map(params![class_id, student_id], map_individual_grade)
        .map_err(to_err)?;
    let mut individual_grades_raw: Vec<IndividualGrade> = individual_rows
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);
    // Halbjahres-Filter: Einzelnoten des anderen Halbjahrs entfallen (term_of_date).
    if let Some((t, boundary)) = term_ref {
        individual_grades_raw.retain(|g| term_of_date(&g.date, boundary) == t);
    }

    // Punktwerte des Schülers als Lookup task_id -> points (alle Aufgaben der Klasse).
    let mut stmt = conn
        .prepare(
            "SELECT p.task_id, p.points
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             JOIN exams e ON e.id = t.exam_id
             WHERE e.class_id = ?1 AND p.student_id = ?2",
        )
        .map_err(to_err)?;
    let point_rows = stmt
        .query_map(params![class_id, student_id], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(to_err)?;
    let mut points_map: HashMap<i64, f64> = HashMap::new();
    for row in point_rows {
        let (task_id, points) = row.map_err(to_err)?;
        points_map.insert(task_id, points);
    }
    drop(stmt);

    // Gesamtgewicht der Noten des Schülers in der Klasse (Basis für die Prozentanteile);
    // im Halbjahres-Filter nur die Noten des aktiven Halbjahrs.
    let total_weight =
        student_class_weight_total_term(conn, class_id, student_id, &excluded_exams, term_ref)?;

    let mut score_exams: Vec<StudentScoreExam> = Vec::with_capacity(exams.len());
    for exam in exams {
        let Exam {
            id: exam_id,
            date,
            kind,
            title,
            weighting,
            max_points,
            input_mode,
            ..
        } = exam;
        let mut stmt = conn
            .prepare(
                "SELECT id, nr, title, max_points FROM exam_tasks
                 WHERE exam_id = ?1 ORDER BY nr, id",
            )
            .map_err(to_err)?;
        let tasks = stmt
            .query_map(params![exam_id], |row| {
                Ok(ExamPointOverviewTask {
                    id: row.get(0)?,
                    nr: row.get(1)?,
                    title: row.get(2)?,
                    max_points: row.get(3)?,
                })
            })
            .map_err(to_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(to_err)?;
        drop(stmt);
        let points: Vec<Option<f64>> = tasks
            .iter()
            .map(|task| points_map.get(&task.id).copied())
            .collect();
        // Summe nur, wenn für ALLE Aufgaben Punkte eingetragen sind (wie recompute_exam_grade).
        let complete = !tasks.is_empty() && points.iter().all(Option::is_some);
        let sum_points = if complete {
            Some(points.iter().map(|p| p.unwrap_or(0.0)).sum::<f64>())
        } else {
            None
        };
        // Prozentwert: Nenner ist immer die Summe der Aufgaben-Maxima
        // (effective_max_points — exams.max_points wird nicht mehr gelesen).
        let tasks_max_sum: f64 = tasks.iter().map(|t| t.max_points).sum();
        let denominator = effective_max_points(tasks_max_sum);
        let percent =
            sum_points.and_then(|sum| denominator.and_then(|d| percent_from_points(sum, d)));
        let (value, note) = exam_grades
            .get(&exam_id)
            .map(|(v, n)| (Some(*v), n.clone()))
            .unwrap_or((None, None));
        score_exams.push(StudentScoreExam {
            exam_id,
            date,
            kind,
            title,
            weighting,
            input_mode,
            max_points,
            tasks,
            points,
            sum_points,
            percent,
            value,
            note,
            weight_percent: weight_share(weighting, total_weight),
        });
    }

    let individual_grades: Vec<StudentScoreIndividualGrade> = individual_grades_raw
        .into_iter()
        .map(|grade| StudentScoreIndividualGrade {
            weight_percent: weight_share(grade.weighting, total_weight),
            grade,
        })
        .collect();

    // Voraussichtliche Endnote: bestehende Berechnung (gewichteter Mittelwert über alle
    // Noten des Schülers in der Klasse), nichts Neues — im Halbjahres-Filter ohne die
    // Noten des anderen Halbjahrs.
    let pairs =
        student_notes_with_weights_filtered(conn, class_id, student_id, &excluded_exams, term_ref)?;
    let average = weighted_average(&pairs);

    Ok(StudentScoreOverview {
        student_id,
        first_name,
        last_name,
        student_comment,
        class_id,
        class_name,
        archived: class_archived,
        scheme: scheme_dto(&scheme),
        subject_id,
        subject_name,
        subject_color,
        class_color,
        exams: score_exams,
        individual_grades,
        average,
    })
}

// ---------- Score-Seite einer Klasse (read-only) ----------

/// Eine Zelle der Klassen-Score-Matrix: Note des Schülers in einer Leistung inkl.
/// Kommentar zu dieser Note (`note`, grades.note — NULL = keiner bzw. keine Note).
/// Bei 'points'-Leistungen zusätzlich Punktsumme und Prozentwert (jeweils NULL, solange
/// nicht für alle Aufgaben Punkte vorliegen).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassScoreCell {
    /// Schema-Wert der Note; NULL, wenn keine Note vergeben wurde.
    pub value: Option<f64>,
    pub note: Option<String>,
    pub sum_points: Option<f64>,
    pub percent: Option<f64>,
}

/// Eine Leistungs-Spalte der Klassen-Score-Matrix (Kopfzeile: Datum, Art, Gewichtung).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassScoreExamColumn {
    pub exam_id: i64,
    pub date: String,
    pub kind: String,
    pub title: Option<String>,
    pub weighting: f64,
    /// Erfassungsmodus: 'direct' = Note direkt erfasst, 'points' = aus Punkten berechnet.
    pub input_mode: InputMode,
    pub max_points: Option<f64>,
    /// Nenner für die Punkte-Anzeige: immer die Summe der Aufgaben-Maxima
    /// (effective_max_points), nie `exams.max_points`.
    pub points_denominator: Option<f64>,
    /// Prozentuale Wirkung der Gewichtung in der Klasse (Anteil 0..=1), NULL wenn
    /// nicht berechenbar — gleiche Berechnung wie die Spalten der Klassen-Übersicht.
    pub weight_percent: Option<f64>,
}

/// Eine Einzelnote in der Detailsektion der Klassen-Score-Seite (inkl. Schülername
/// und aufgelöstem Prozentanteil relativ zum Gesamtgewicht der Noten des Schülers).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassScoreIndividualGrade {
    #[serde(flatten)]
    pub grade: IndividualGrade,
    pub first_name: String,
    pub last_name: String,
    pub weight_percent: Option<f64>,
}

/// Ein Schüler der Klassen-Score-Seite mit voraussichtlicher Endnote.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassScoreStudent {
    pub student_id: i64,
    pub first_name: String,
    pub last_name: String,
    /// Allgemeiner Schüler-Kommentar (students.comment); NULL = keiner.
    pub comment: Option<String>,
    /// Gewichteter Schnitt über ALLE Noten des Schülers in der Klasse (identisch zur
    /// Schüler-Zeile der Klassen-Übersicht `class_overview`; ab Migration 0010 fach-los,
    /// da eine Klasse genau ein Fach hat); NULL ohne Noten.
    pub overall_average: Option<f64>,
}

/// EIN read-only Aufruf für die Score-Seite einer Klasse
/// (`/classes/[classId]/score`): Kopf (Klasse, Fach inkl. Farben, Notenschema, Archiv-Flag),
/// Schüler mit voraussichtlicher Endnote, die Notenmatrix Schüler x Leistung inkl.
/// Einzelnoten. Ab Migration 0010 fach-los (eine Klasse = ein Fach) — es gibt keine
/// Fach-Sektionen mehr. Alle Endnoten kommen aus den bestehenden Backend-Berechnungen
/// (`weighted_average` über dieselben (Wert, Gewicht)-Paare wie `student_score_overview`
/// bzw. `class_overview`) — keine Neuberechnung.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassScoreOverview {
    pub class_id: i64,
    pub class_name: String,
    /// Archiv-Flag der Klasse — die Seite ist auch für archivierte Klassen aufrufbar.
    pub archived: bool,
    /// Notenschema der Klasse (Bewertungssystem für Anzeige/Farbskala der Werte).
    pub scheme: GradingScheme,
    /// Fach der Klasse (classes.subject_id) inkl. Fachfarbe; class_color ist die
    /// individuelle Übersteuerung der Klasse (NULL = Fachfarbe, Default).
    pub subject_id: i64,
    pub subject_name: String,
    pub subject_color: String,
    pub class_color: Option<String>,
    /// Schüler der Klasse, sortiert nach Nachname aufsteigend (fest).
    pub students: Vec<ClassScoreStudent>,
    /// Leistungen der Klasse (chronologisch aufsteigend).
    pub columns: Vec<ClassScoreExamColumn>,
    /// `matrix[i][j]` = Zelle des Schülers `students[i]` in Leistung `columns[j]`;
    /// NULL = keine Note in dieser Zelle.
    pub matrix: Vec<Vec<Option<ClassScoreCell>>>,
    /// Einzelnoten der Klasse (chronologisch absteigend).
    pub individual_grades: Vec<ClassScoreIndividualGrade>,
}

/// EIN read-only Aufruf für die Score-Seite einer Klasse. Validierung wie überall:
/// die Klasse muss existieren (archivierte Klassen sind bewusst zugelassen).
/// `term` (optional, „hj1“/„hj2“): Halbjahres-Filter wie in `class_overview` — bei
/// aktivierter Funktion entfallen Spalten/Einzelnoten des anderen Halbjahrs und fließen
/// nicht in die Endnoten und `weight_percent` ein; bei deaktivierter Funktion wird der
/// Parameter ignoriert.
#[tauri::command]
pub fn class_score_overview(
    state: State<'_, AppState>,
    class_id: i64,
    term: Option<String>,
) -> Result<ClassScoreOverview, String> {
    let conn = lock_conn(&state)?;
    class_score_overview_impl_term(&conn, class_id, term.as_deref())
}

/// Nur in Tests direkt genutzt (der Command ruft die `_term`-Variante).
#[cfg(test)]
pub(crate) fn class_score_overview_impl(
    conn: &Connection,
    class_id: i64,
) -> Result<ClassScoreOverview, String> {
    class_score_overview_impl_term(conn, class_id, None)
}

pub(crate) fn class_score_overview_impl_term(
    conn: &Connection,
    class_id: i64,
    term: Option<&str>,
) -> Result<ClassScoreOverview, String> {
    if !class_exists(conn, class_id)? {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    // Klasse inkl. Fach (classes.subject_id), Fachfarbe und Farbübersteuerung (Migration 0010).
    let (class_name, archived, subject_id, subject_name, subject_color, class_color): (
        String,
        bool,
        i64,
        String,
        String,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT c.name, c.archived, c.subject_id, s.name, s.color, c.color
             FROM classes c JOIN subjects s ON s.id = c.subject_id
             WHERE c.id = ?1",
            params![class_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        )
        .map_err(to_err)?;
    let scheme = class_scheme(conn, class_id)?;

    // Schüler der Klasse, Nachname aufsteigend (feste Sortierung, wie class_overview).
    let mut stmt = conn
        .prepare(
            "SELECT id, first_name, last_name, comment
             FROM students
             WHERE class_id = ?1
             ORDER BY last_name COLLATE NOCASE, first_name COLLATE NOCASE, id",
        )
        .map_err(to_err)?;
    let student_rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Leistungen der Klasse (chronologisch aufsteigend) — fach-los, da ein Fach je Klasse;
    // Exam.subject_id wird über classes.subject_id per Join aufgelöst (Migration 0011).
    let mut stmt = conn
        .prepare(
            "SELECT e.id, c.subject_id, e.class_id, e.date, e.kind, e.title, e.weighting, e.max_points,
                    e.input_mode, e.grade1_from, e.grade6_upto
             FROM exams e
             JOIN classes c ON c.id = e.class_id
             WHERE e.class_id = ?1
             ORDER BY e.date, e.id",
        )
        .map_err(to_err)?;
    let exam_rows = stmt
        .query_map(params![class_id], map_exam)
        .map_err(to_err)?;
    let mut exams: Vec<Exam> = exam_rows.collect::<Result<Vec<_>, _>>().map_err(to_err)?;
    drop(stmt);

    // Halbjahres-Filter: Leistungen des anderen Halbjahrs entfallen aus den Spalten
    // (und damit aus Matrix, Punktesummen und Gesamtgewicht) — term_of_date; ihre IDs
    // landen im Ausschluss-Set, damit ihre Noten nicht in die Endnoten zählen.
    let term_filter = terms::resolve_term_filter(conn, term)?;
    let term_ref = term_filter
        .as_ref()
        .map(|(t, boundary)| (*t, boundary.as_str()));
    let mut excluded_exams: HashSet<i64> = HashSet::new();
    if let Some((t, boundary)) = term_ref {
        for e in &exams {
            if term_of_date(&e.date, boundary) != t {
                excluded_exams.insert(e.id);
            }
        }
        exams.retain(|e| term_of_date(&e.date, boundary) == t);
    }

    // Noten der Klasse als Lookup (exam_id, student_id) -> (value, note). Bei
    // Durchschnittsleistungen ('average') mehrere Zeilen je Zelle: live zum gerundeten
    // Durchschnitt kollabieren (Quelle bleibt grades, keine Materialisierung).
    let average_exam_ids: HashSet<i64> = exams
        .iter()
        .filter(|e| e.input_mode == InputMode::Average)
        .map(|e| e.id)
        .collect();
    let mut stmt = conn
        .prepare(
            "SELECT exam_id, student_id, value, note
             FROM grades
             WHERE class_id = ?1 AND exam_id IS NOT NULL",
        )
        .map_err(to_err)?;
    let grade_rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(to_err)?;
    let mut exam_grades: HashMap<(i64, i64), (f64, Option<String>)> = HashMap::new();
    let mut avg_values: HashMap<(i64, i64), Vec<f64>> = HashMap::new();
    for row in grade_rows {
        let (exam_id, student_id, value, note) = row.map_err(to_err)?;
        if average_exam_ids.contains(&exam_id) {
            avg_values.entry((exam_id, student_id)).or_default().push(value);
        } else {
            exam_grades.insert((exam_id, student_id), (value, note));
        }
    }
    drop(stmt);
    for ((exam_id, student_id), values) in avg_values {
        if let Some(avg) = average_grade(&values) {
            exam_grades.insert((exam_id, student_id), (avg, None));
        }
    }

    // Aufgaben je Leistung (für Punktsumme/Prozent der 'points'-Zellen).
    let mut stmt = conn
        .prepare(
            "SELECT t.id, t.exam_id, t.nr, t.title, t.max_points
             FROM exam_tasks t
             JOIN exams e ON e.id = t.exam_id
             WHERE e.class_id = ?1
             ORDER BY t.exam_id, t.nr, t.id",
        )
        .map_err(to_err)?;
    let task_rows = stmt
        .query_map(params![class_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, f64>(4)?,
            ))
        })
        .map_err(to_err)?;
    let mut tasks_by_exam: HashMap<i64, Vec<ExamPointOverviewTask>> = HashMap::new();
    for row in task_rows {
        let (task_id, exam_id, nr, title, max_points) = row.map_err(to_err)?;
        tasks_by_exam
            .entry(exam_id)
            .or_default()
            .push(ExamPointOverviewTask {
                id: task_id,
                nr,
                title,
                max_points,
            });
    }
    drop(stmt);

    // Punktwerte der Klasse als Lookup (task_id, student_id) -> points.
    let mut stmt = conn
        .prepare(
            "SELECT p.task_id, p.student_id, p.points
             FROM task_points p
             JOIN exam_tasks t ON t.id = p.task_id
             JOIN exams e ON e.id = t.exam_id
             WHERE e.class_id = ?1",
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
    let mut points_map: HashMap<(i64, i64), f64> = HashMap::new();
    for row in point_rows {
        let (task_id, student_id, points) = row.map_err(to_err)?;
        points_map.insert((task_id, student_id), points);
    }
    drop(stmt);

    // Punktsumme/Prozent je (Leistung, Schüler) — gleiche Regel wie student_score_overview:
    // Summe nur, wenn für ALLE Aufgaben Punkte vorliegen; Nenner ist immer die Summe
    // der Aufgaben-Maxima (effective_max_points — exams.max_points wird nicht mehr gelesen).
    let mut points_summary: HashMap<(i64, i64), (Option<f64>, Option<f64>)> = HashMap::new();
    for exam in &exams {
        let tasks = tasks_by_exam.get(&exam.id).cloned().unwrap_or_default();
        let tasks_max_sum: f64 = tasks.iter().map(|t| t.max_points).sum();
        let denominator = effective_max_points(tasks_max_sum);
        for (student_id, _, _, _) in &student_rows {
            let points: Vec<Option<f64>> = tasks
                .iter()
                .map(|t| points_map.get(&(t.id, *student_id)).copied())
                .collect();
            let complete = !tasks.is_empty() && points.iter().all(Option::is_some);
            let sum_points = if complete {
                Some(points.iter().map(|p| p.unwrap_or(0.0)).sum::<f64>())
            } else {
                None
            };
            let percent = sum_points
                .and_then(|sum| denominator.and_then(|d| percent_from_points(sum, d)));
            points_summary.insert((exam.id, *student_id), (sum_points, percent));
        }
    }

    // Einzelnoten der Klasse (chronologisch absteigend) mit Schülername; Fachname über
    // das Fach der Klasse (Migration 0010).
    let mut stmt = conn
        .prepare(
            "SELECT g.id, s.name, g.class_id, g.student_id, g.value,
                    g.weighting, g.grade_type, g.date, g.note,
                    st.first_name, st.last_name
             FROM grades g
             JOIN classes c ON c.id = g.class_id
             JOIN subjects s ON s.id = c.subject_id
             JOIN students st ON st.id = g.student_id
             WHERE g.class_id = ?1 AND g.exam_id IS NULL
             ORDER BY g.date DESC, g.id DESC",
        )
        .map_err(to_err)?;
    let individual_rows = stmt
        .query_map(params![class_id], |row| {
            let grade = map_individual_grade(row)?;
            Ok((grade, row.get::<_, String>(9)?, row.get::<_, String>(10)?))
        })
        .map_err(to_err)?;
    let mut individual_grades: Vec<ClassScoreIndividualGrade> = Vec::new();
    for row in individual_rows {
        let (grade, first_name, last_name) = row.map_err(to_err)?;
        // Halbjahres-Filter: Einzelnoten des anderen Halbjahrs entfallen (term_of_date).
        if let Some((t, boundary)) = term_ref
            && term_of_date(&grade.date, boundary) != t
        {
            continue;
        }
        let total =
            student_class_weight_total_term(conn, class_id, grade.student_id, &excluded_exams, term_ref)?;
        individual_grades.push(ClassScoreIndividualGrade {
            weight_percent: weight_share(grade.weighting, total),
            grade,
            first_name,
            last_name,
        });
    }
    drop(stmt);

    // Spalten + Matrix (fach-los: eine Klasse = ein Fach, Migration 0010).
    // Prozentwirkung der Leistung: Gewichtung / Gesamtgewicht der Klasse (identisch zu
    // den Spalten der Klassen-Übersicht class_overview); im Halbjahres-Filter zählt das
    // Gesamtgewicht nur die Leistungen des aktiven Halbjahrs + dessen Einzelnoten.
    let class_total = match term_ref {
        Some((t, boundary)) => {
            let exams_sum: f64 = exams.iter().map(|e| e.weighting).sum();
            exams_sum + individual_grades_weight_sum(conn, class_id, Some((t, boundary)))?
        }
        None => class_weight_total(conn, class_id)?,
    };
    let mut columns: Vec<ClassScoreExamColumn> = Vec::with_capacity(exams.len());
    for exam in &exams {
        let tasks = tasks_by_exam.get(&exam.id).cloned().unwrap_or_default();
        let tasks_max_sum: f64 = tasks.iter().map(|t| t.max_points).sum();
        // Nenner für die Punkte-Anzeige: immer die Summe der Aufgaben-Maxima.
        let denominator = effective_max_points(tasks_max_sum);
        columns.push(ClassScoreExamColumn {
            exam_id: exam.id,
            date: exam.date.clone(),
            kind: exam.kind.clone(),
            title: exam.title.clone(),
            weighting: exam.weighting,
            input_mode: exam.input_mode,
            max_points: exam.max_points,
            points_denominator: denominator,
            weight_percent: weight_share(exam.weighting, class_total),
        });
    }
    // Matrix: matrix[student_idx][column_idx].
    let mut matrix: Vec<Vec<Option<ClassScoreCell>>> = Vec::with_capacity(student_rows.len());
    for (student_id, _, _, _) in &student_rows {
        let mut row: Vec<Option<ClassScoreCell>> = Vec::with_capacity(columns.len());
        for col in &columns {
            let (value, note) = exam_grades
                .get(&(col.exam_id, *student_id))
                .map(|(v, n)| (Some(*v), n.clone()))
                .unwrap_or((None, None));
            let (sum_points, percent) = points_summary
                .get(&(col.exam_id, *student_id))
                .copied()
                .unwrap_or((None, None));
            row.push(Some(ClassScoreCell {
                value,
                note,
                sum_points,
                percent,
            }));
        }
        matrix.push(row);
    }

    // Schüler mit Endnote: dieselbe Berechnung wie die Zeile der Klassen-Übersicht
    // (class_overview) bzw. die Schüler-Score-Seite — fach-los (eine Klasse = ein Fach).
    let mut students: Vec<ClassScoreStudent> = Vec::with_capacity(student_rows.len());
    for (student_id, first_name, last_name, comment) in student_rows {
        let all_pairs =
            student_notes_with_weights_filtered(conn, class_id, student_id, &excluded_exams, term_ref)?;
        students.push(ClassScoreStudent {
            student_id,
            first_name,
            last_name,
            comment,
            overall_average: weighted_average(&all_pairs),
        });
    }

    Ok(ClassScoreOverview {
        class_id,
        class_name,
        archived,
        scheme: scheme_dto(&scheme),
        subject_id,
        subject_name,
        subject_color,
        class_color,
        students,
        columns,
        matrix,
        individual_grades,
    })
}

// ---------- Dashboard (read-only) ----------

/// Anzahl der zuletzt erfassten Noten im Dashboard-Widget.
const MAX_RECENT_GRADES: i64 = 10;

/// EIN read-only Aufruf für das Dashboard. `today` ist das heutige Datum als ISO-String
/// (JJJJ-MM-TT, lokale Zeit des Frontends) und wird wie alle Datums-Argumente validiert;
/// die Datumsvergleiche laufen lexikografisch auf den ISO-Strings (anstehend = Datum
/// >= today, unvollständig = Datum < today mit fehlenden Noten). Der Klassenschnitt je
/// Klasse nutzt unverändert das Gewichtsmodell: `weighted_average` über alle Noten der
/// Klasse (KA-Noten mit exams.weighting, Einzelnoten mit grades.weighting).
#[tauri::command]
pub fn dashboard_summary(
    state: State<'_, AppState>,
    today: String,
) -> Result<DashboardSummary, String> {
    let conn = lock_conn(&state)?;
    dashboard_summary_impl(&conn, &today)
}

/// Tage seit 1970-01-01 für ein proleptisch-gregorianisches Datum (Howard Hinnant) —
/// identisch zur UTC-Millisekunden-Rechnung des Frontends (Date.UTC / 86_400_000).
fn civil_to_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m + 9) % 12; // [0, 11], März = 0
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Zerlegt einen ISO-String (JJJJ-MM-TT) in (Jahr, Monat, Tag); None bei ungültigem Format.
fn parse_iso_ymd(s: &str) -> Option<(i64, i64, i64)> {
    let mut it = s.split('-');
    let y = it.next()?.parse().ok()?;
    let m = it.next()?.parse().ok()?;
    let d = it.next()?.parse().ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((y, m, d))
}

/// Ganze Tage zwischen zwei ISO-Datumswerten (to - from) ohne Date-Bibliothek —
/// dieselbe UTC-Tagesrechnung wie dayDiff im Frontend: (UTC(to) - UTC(from)) / 86_400_000.
/// Ungültige Eingaben liefern 0 (Datumsfelder werden an anderer Stelle validiert).
fn days_between_iso(from: &str, to: &str) -> i64 {
    match (parse_iso_ymd(from), parse_iso_ymd(to)) {
        (Some((fy, fm, fd)), Some((ty, tm, td))) => {
            civil_to_days(ty, tm, td) - civil_to_days(fy, fm, fd)
        }
        _ => 0,
    }
}

/// Tage seit 1970-01-01 zurück in ein proleptisch-gregorianisches Datum (Howard Hinnant) —
/// exakte Inverse zu civil_to_days.
fn days_to_civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// ISO-Datum des Montags der Kalenderwoche (Montag–Sonntag), in der `today` liegt.
/// Wochentag ohne Date-Bibliothek über die Unix-Epoche: 1970-01-01 war ein Donnerstag,
/// also dow = (days + 4) mod 7 mit 0 = Sonntag … 6 = Samstag.
fn week_monday(today: &str) -> Result<String, String> {
    let (y, m, d) = parse_iso_ymd(today).ok_or_else(|| "Ungültiges Datum.".to_string())?;
    let days = civil_to_days(y, m, d);
    let dow = (days + 4).rem_euclid(7); // 0 = So … 6 = Sa
    let days_since_monday = (dow + 6) % 7; // 0 = Mo … 6 = So
    let (my, mm, md) = days_to_civil(days - days_since_monday);
    Ok(format!("{my:04}-{mm:02}-{md:02}"))
}

/// ISO-Datum `days` Tage nach `from` (auch negativ), reine Tagesarithmetik über civil_to_days.
fn shift_iso_days(from: &str, days: i64) -> Result<String, String> {
    let (y, m, d) = parse_iso_ymd(from).ok_or_else(|| "Ungültiges Datum.".to_string())?;
    let (sy, sm, sd) = days_to_civil(civil_to_days(y, m, d) + days);
    Ok(format!("{sy:04}-{sm:02}-{sd:02}"))
}

/// Summe der duration_minutes je Kategorie (time_categories.name) im inklusiven
/// Datumsfenster [from, to]; nur Kategorien mit > 0 Minuten, absteigend nach Minuten
/// (bei Gleichstand Name aufsteigend für deterministische Reihenfolge).
fn time_category_minutes(
    conn: &Connection,
    from: &str,
    to: &str,
) -> Result<Vec<DashboardTimeCategoryMinutes>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT tc.name, SUM(te.duration_minutes) AS total
             FROM time_entries te
             JOIN time_categories tc ON tc.id = te.category_id
             WHERE te.date >= ?1 AND te.date <= ?2
             GROUP BY tc.name
             HAVING total > 0
             ORDER BY total DESC, tc.name",
        )
        .map_err(to_err)?;
    let rows = stmt
        .query_map(params![from, to], |row| {
            Ok(DashboardTimeCategoryMinutes {
                category: row.get(0)?,
                minutes: row.get(1)?,
            })
        })
        .map_err(to_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(to_err)?);
    }
    Ok(out)
}

/// Zeiterfassung der aktuellen Kalenderwoche (Mo–So ab `today`) und der Vorwoche.
fn time_week_impl(conn: &Connection, today: &str) -> Result<DashboardTimeWeek, String> {
    let monday = week_monday(today)?;
    let prev_monday = shift_iso_days(&monday, -7)?;
    let sunday = shift_iso_days(&monday, 6)?;
    let prev_sunday = shift_iso_days(&monday, -1)?;
    let current = time_category_minutes(conn, &monday, &sunday)?;
    let previous = time_category_minutes(conn, &prev_monday, &prev_sunday)?;
    Ok(DashboardTimeWeek {
        current_total_minutes: current.iter().map(|c| c.minutes).sum(),
        previous_total_minutes: previous.iter().map(|c| c.minutes).sum(),
        current,
        previous,
    })
}

/// Fehlende Noten einer unvollständigen Leistung (total - entered; auch 0 bei total == 0).
fn missing_grades(entered: i64, total: i64) -> i64 {
    total - entered
}

fn dashboard_summary_impl(conn: &Connection, today: &str) -> Result<DashboardSummary, String> {
    let today = valid_date(today, "Datum")?;
    // Klassen mit Schülerzahl, Notenschema, Fach und Farbe — nur aktive (archivierte
    // erscheinen ausschließlich im Archiv-Bereich, nie auf dem Dashboard).
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.name, c.grading_scheme_id, c.subject_id, c.color, COUNT(s.id)
             FROM classes c
             LEFT JOIN students s ON s.class_id = c.id
             WHERE c.archived = 0
             GROUP BY c.id
             ORDER BY c.name COLLATE NOCASE",
        )
        .map_err(to_err)?;
    let class_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(to_err)?;
    let mut class_counts: Vec<(i64, String, i64, i64, Option<String>, i64)> = Vec::new();
    for row in class_rows {
        class_counts.push(row.map_err(to_err)?);
    }
    drop(stmt);

    // Gewichteter Klassenschnitt je Klasse: alle Noten mit effektivem Gewicht einsammeln
    // und pro Klasse aggregieren (jede Noten-Zeile genau einmal gewichtet).
    let mut pairs_by_class: HashMap<i64, Vec<(f64, f64)>> = HashMap::new();
    let mut stmt = conn
        .prepare(
            "SELECT g.class_id, g.value, CASE WHEN g.exam_id IS NULL THEN g.weighting ELSE e.weighting END
             FROM grades g
             LEFT JOIN exams e ON g.exam_id = e.id",
        )
        .map_err(to_err)?;
    let grade_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, f64>(2)?,
            ))
        })
        .map_err(to_err)?;
    for row in grade_rows {
        let (class_id, value, weight) = row.map_err(to_err)?;
        pairs_by_class
            .entry(class_id)
            .or_default()
            .push((value, weight));
    }
    drop(stmt);

    let classes: Vec<DashboardClass> = class_counts
        .into_iter()
        .map(
            |(class_id, name, grading_scheme_id, subject_id, color, student_count)| DashboardClass {
                class_id,
                name,
                grading_scheme_id,
                subject_id,
                color,
                student_count,
                class_average: weighted_average(
                    pairs_by_class.get(&class_id).map_or(&[][..], |v| v),
                ),
            },
        )
        .collect();

    // Anstehende Leistungen (Datum heute oder Zukunft), baldeste zuerst. Fachname über
    // das Fach der Klasse (classes.subject_id, Migration 0010). Zusätzlich input_mode,
    // max_points und has_tasks (EXISTS auf exam_tasks) für die Readiness-Badges im Frontend.
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.class_id, c.name, s.name, e.date, e.kind, e.title,
                    e.input_mode, e.max_points,
                    EXISTS(SELECT 1 FROM exam_tasks t WHERE t.exam_id = e.id)
             FROM exams e
             JOIN classes c ON c.id = e.class_id AND c.archived = 0
             JOIN subjects s ON s.id = c.subject_id
             WHERE e.date >= ?1
             ORDER BY e.date, e.id",
        )
        .map_err(to_err)?;
    let upcoming_exams = stmt
        .query_map(params![today], |row| {
            let input_mode_raw: String = row.get(7)?;
            let input_mode = InputMode::parse(&input_mode_raw).ok_or_else(|| {
                rusqlite::Error::InvalidColumnType(
                    7,
                    "input_mode".to_string(),
                    rusqlite::types::Type::Text,
                )
            })?;
            Ok(DashboardUpcomingExam {
                exam_id: row.get(0)?,
                class_id: row.get(1)?,
                class_name: row.get(2)?,
                subject_name: row.get(3)?,
                date: row.get(4)?,
                kind: row.get(5)?,
                title: row.get(6)?,
                input_mode,
                max_points: row.get(8)?,
                has_tasks: row.get::<_, i64>(9)? != 0,
            })
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Vergangene Leistungen; nur die mit fehlenden Noten landen im Ergebnis
    // (entered < total). Eine Klasse ohne Schüler hat entered == total == 0.
    // Sortierung: primär days_since absteigend (am längsten offen zuerst),
    // sekundär date DESC, id DESC — die Tagesdifferenz wird in Rust gerechnet
    // (days_between_iso, ohne Date-Bibliothek), daher erst nach dem Fetch sortieren.
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.class_id, c.name, s.name, e.date, e.kind, e.title,
                    (SELECT COUNT(*) FROM grades g WHERE g.exam_id = e.id),
                    (SELECT COUNT(*) FROM students st WHERE st.class_id = e.class_id)
             FROM exams e
             JOIN classes c ON c.id = e.class_id AND c.archived = 0
             JOIN subjects s ON s.id = c.subject_id
             WHERE e.date < ?1",
        )
        .map_err(to_err)?;
    let mut incomplete_exams: Vec<DashboardIncompleteExam> = stmt
        .query_map(params![today], |row| {
            let date: String = row.get(4)?;
            let entered: i64 = row.get(7)?;
            let total: i64 = row.get(8)?;
            Ok(DashboardIncompleteExam {
                exam_id: row.get(0)?,
                class_id: row.get(1)?,
                class_name: row.get(2)?,
                subject_name: row.get(3)?,
                days_since: days_between_iso(&date, &today),
                missing: missing_grades(entered, total),
                date,
                kind: row.get(5)?,
                title: row.get(6)?,
                entered,
                total,
            })
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?
        .into_iter()
        .filter(|e| e.entered < e.total)
        .collect();
    drop(stmt);
    incomplete_exams.sort_by(|a, b| {
        b.days_since
            .cmp(&a.days_since)
            .then_with(|| b.date.cmp(&a.date))
            .then_with(|| b.exam_id.cmp(&a.exam_id))
    });

    // Zuletzt erfasste Noten (KA- und Einzelnoten), neueste zuerst, begrenzt auf 10.
    // Fachname über das Fach der Klasse (classes.subject_id, Migration 0010).
    let mut stmt = conn
        .prepare(
            "SELECT g.id, g.student_id, st.first_name, st.last_name, g.class_id, c.name, s.name,
                    g.exam_id, COALESCE(ex.kind, g.grade_type), g.value, g.date
             FROM grades g
             JOIN students st ON st.id = g.student_id
             JOIN classes c ON c.id = g.class_id AND c.archived = 0
             JOIN subjects s ON s.id = c.subject_id
             LEFT JOIN exams ex ON g.exam_id = ex.id
             ORDER BY g.date DESC, g.id DESC
             LIMIT ?1",
        )
        .map_err(to_err)?;
    let recent_grades = stmt
        .query_map(params![MAX_RECENT_GRADES], |row| {
            Ok(DashboardRecentGrade {
                grade_id: row.get(0)?,
                student_id: row.get(1)?,
                first_name: row.get(2)?,
                last_name: row.get(3)?,
                class_id: row.get(4)?,
                class_name: row.get(5)?,
                subject_name: row.get(6)?,
                exam_id: row.get(7)?,
                kind: row.get(8)?,
                value: row.get(9)?,
                date: row.get(10)?,
            })
        })
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    drop(stmt);

    // Notenbasis je aktiver Klasse: Noten je Leistungsart — COALESCE(exams.kind,
    // grades.grade_type), also die Stammdaten-Leistungsart der Leistung bzw. der
    // Notentyp einer Einzelnote ohne Leistung. Halbjahres-Filter: nur wenn das
    // Feature aktiv ist, zählen ausschließlich Noten des Halbjahres, das aus `today`
    // abgeleitet wird — die Ableitung läuft zentral über term_of_date (Datumbezug:
    // grades.date, nicht exams.date), kein Inline-Vergleich.
    let term_settings = terms::load_term_settings(conn)?;
    let term_filter = if term_settings.enabled {
        let today_term = term_of_date(&today, &term_settings.boundary);
        Some((today_term, term_settings.boundary.clone()))
    } else {
        None
    };
    let grade_basis_label = term_filter
        .as_ref()
        .map(|(t, _)| t.label_de().to_string());
    let mut counts_by_class: HashMap<i64, HashMap<String, i64>> = HashMap::new();
    let mut stmt = conn
        .prepare(
            "SELECT g.class_id, COALESCE(ex.kind, g.grade_type), g.date
             FROM grades g
             JOIN classes c ON c.id = g.class_id AND c.archived = 0
             LEFT JOIN exams ex ON ex.id = g.exam_id",
        )
        .map_err(to_err)?;
    let basis_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(to_err)?;
    for row in basis_rows {
        let (class_id, kind, date) = row.map_err(to_err)?;
        if let Some((today_term, boundary)) = &term_filter
            && term_of_date(&date, boundary) != *today_term
        {
            continue;
        }
        *counts_by_class
            .entry(class_id)
            .or_default()
            .entry(kind)
            .or_insert(0) += 1;
    }
    drop(stmt);
    let grade_basis = classes
        .iter()
        .map(|c| {
            let mut kinds: Vec<GradeBasisKind> = counts_by_class
                .get(&c.class_id)
                .map(|by_kind| {
                    by_kind
                        .iter()
                        .map(|(name, count)| GradeBasisKind {
                            name: name.clone(),
                            count: *count,
                        })
                        .collect()
                })
                .unwrap_or_default();
            kinds.sort_by(|a, b| a.name.cmp(&b.name));
            GradeBasis {
                class_id: c.class_id,
                kinds,
                student_count: c.student_count,
            }
        })
        .collect();

    // Zeiterfassung: aktuelle Kalenderwoche (Mo–So aus today) vs. Vorwoche.
    let time_week = time_week_impl(conn, &today)?;

    Ok(DashboardSummary {
        upcoming_exams,
        incomplete_exams,
        classes,
        recent_grades,
        grade_basis,
        grade_basis_label,
        time_week,
    })
}

// ---------- Leistungsarten (exam_kinds, Migration 0012) ----------

fn map_exam_kind(row: &Row<'_>) -> rusqlite::Result<ExamKind> {
    Ok(ExamKind {
        id: row.get(0)?,
        name: row.get(1)?,
        sort_order: row.get(2)?,
        icon: row.get(3)?,
    })
}

fn exam_kind_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM exam_kinds WHERE id = ?1)",
        params![id],
    )
}

fn exam_kind_name_taken(conn: &Connection, name: &str, exclude_id: Option<i64>) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM exam_kinds WHERE name = ?1 AND (?2 IS NULL OR id != ?2))",
        params![name, exclude_id],
    )
}

/// Lädt alle Leistungsarten, sortiert nach sort_order, dann name (Dropdown-Reihenfolge).
fn list_exam_kinds_impl(conn: &Connection) -> Result<Vec<ExamKind>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, sort_order, icon FROM exam_kinds ORDER BY sort_order, name COLLATE NOCASE")
        .map_err(to_err)?;
    let rows = stmt
        .query_map([], map_exam_kind)
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    Ok(rows)
}

/// Legt eine Leistungsart an. `sort_order` wird serverseitig vergeben (MAX + 1), damit
/// neue Arten hinten im Dropdown landen und keine Kollisionen entstehen. `icon` ist
/// optional (Lucide-Schlüssel aus der kuratierten Frontend-Liste; NULL = Standard-Icon).
fn create_exam_kind_impl(
    conn: &mut Connection,
    name: &str,
    icon: Option<String>,
) -> Result<ExamKind, String> {
    let name = required_text(name, MAX_EXAM_KIND_LEN, "Name der Leistungsart")?;
    let icon = optional_text(icon, MAX_EXAM_KIND_ICON_LEN, "Icon")?;
    if exam_kind_name_taken(conn, &name, None)? {
        return Err(format!(
            "Eine Leistungsart namens „{name}“ existiert bereits."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    let sort_order: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM exam_kinds",
            [],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    tx.execute(
        "INSERT INTO exam_kinds (name, sort_order, icon) VALUES (?1, ?2, ?3)",
        params![&name, sort_order, icon],
    )
    .map_err(db_err(DbContext::ExamKind))?;
    let id = tx.last_insert_rowid();
    let kind = ExamKind {
        id,
        name,
        sort_order,
        icon,
    };
    tx.commit().map_err(to_err)?;
    Ok(kind)
}

/// Benennt eine Leistungsart um und/oder setzt ihre Sortierung.
///
/// Designentscheidung (Dokumentation): exams.kind ist als String-Referenz modelliert
/// (kein FK, Migration 0012). Ein Rename zieht bestehende Leistungen daher MIT:
/// `UPDATE exams SET kind = neuer_name WHERE kind = alter_name` läuft in derselben
/// Transaktion wie das Umbenennen der Art — bestehende Daten zeigen danach weiterhin
/// auf die (umbenannte) Art, es entstehen keine dangling kinds. Umgekehrt wird das
/// Löschen einer Art, die von Leistungen referenziert wird, in delete_exam_kind
/// verweigert (kein stillloses Löschen).
fn update_exam_kind_impl(
    conn: &mut Connection,
    id: i64,
    name: &str,
    sort_order: i64,
    icon: Option<String>,
) -> Result<ExamKind, String> {
    let name = required_text(name, MAX_EXAM_KIND_LEN, "Name der Leistungsart")?;
    let icon = optional_text(icon, MAX_EXAM_KIND_ICON_LEN, "Icon")?;
    if sort_order < 0 {
        return Err("Die Sortierung darf nicht negativ sein.".to_string());
    }
    if !exam_kind_exists(conn, id)? {
        return Err(format!("Keine Leistungsart mit der ID {id} gefunden."));
    }
    if exam_kind_name_taken(conn, &name, Some(id))? {
        return Err(format!(
            "Eine Leistungsart namens „{name}“ existiert bereits."
        ));
    }
    let old_name: String = conn
        .query_row(
            "SELECT name FROM exam_kinds WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE exam_kinds SET name = ?1, sort_order = ?2, icon = ?3 WHERE id = ?4",
        params![&name, sort_order, icon, id],
    )
    .map_err(db_err(DbContext::ExamKind))?;
    // Rename-Übernahme: bestehende Leistungen zeigen per String auf die Art.
    if name != old_name {
        tx.execute(
            "UPDATE exams SET kind = ?1 WHERE kind = ?2",
            params![&name, &old_name],
        )
        .map_err(to_err)?;
    }
    tx.commit().map_err(to_err)?;
    Ok(ExamKind {
        id,
        name,
        sort_order,
        icon,
    })
}

/// Löscht eine Leistungsart. In-Use-Schutz: solange Leistungen (exams) mit diesem kind
/// existieren, wird die Löschung verweigert (kein stillloses Löschen, keine dangling
/// Referenzen) — die Anzahl der betroffenen Leistungen steht in der Fehlermeldung.
fn delete_exam_kind_impl(conn: &mut Connection, id: i64) -> Result<(), String> {
    if !exam_kind_exists(conn, id)? {
        return Err(format!("Keine Leistungsart mit der ID {id} gefunden."));
    }
    let name: String = conn
        .query_row(
            "SELECT name FROM exam_kinds WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let exam_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM exams WHERE kind = ?1",
            params![&name],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if exam_count > 0 {
        return Err(format!(
            "Leistungsart „{name}“ kann nicht gelöscht werden: {exam_count} Leistung(en) verwenden sie noch."
        ));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute("DELETE FROM exam_kinds WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::ExamKind))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

#[tauri::command]
pub fn list_exam_kinds(state: State<'_, AppState>) -> Result<Vec<ExamKind>, String> {
    let conn = lock_conn(&state)?;
    list_exam_kinds_impl(&conn)
}

#[tauri::command]
pub fn create_exam_kind(
    state: State<'_, AppState>,
    name: String,
    icon: Option<String>,
) -> Result<ExamKind, String> {
    let mut conn = lock_conn(&state)?;
    create_exam_kind_impl(&mut conn, &name, icon)
}

#[tauri::command]
pub fn update_exam_kind(
    state: State<'_, AppState>,
    id: i64,
    name: String,
    sort_order: i64,
    icon: Option<String>,
) -> Result<ExamKind, String> {
    let mut conn = lock_conn(&state)?;
    update_exam_kind_impl(&mut conn, id, &name, sort_order, icon)
}

#[tauri::command]
pub fn delete_exam_kind(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    delete_exam_kind_impl(&mut conn, id)
}

/// Sortiert die Leistungsarten neu (Drag-and-Drop/Pfeile in der Stammdaten-Liste):
/// `ordered_ids` in der gewünschten Reihenfolge, sort_order = Positionsindex. Idempotent,
/// eine Transaktion. exams.kind ist String-Referenz — ein bloßer Reorder berührt keine
/// Leistungen und zieht keinen grades-Recompute nach sich.
#[tauri::command]
pub fn reorder_exam_kinds(state: State<'_, AppState>, ordered_ids: Vec<i64>) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    reorder_sort_order_tx(&mut conn, "exam_kinds", &ordered_ids)
}

// ---------- Nerd-Statistics (read-only) ----------

/// Datensatz-Anzahl einer Tabelle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableRowCount {
    pub table: String,
    pub count: i64,
}

/// Eine Schema-Migration mit ihrem Anwendungsstand.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationInfo {
    pub version: i64,
    pub name: String,
    /// true, wenn die Migration angewendet ist (version <= PRAGMA user_version).
    pub applied: bool,
}

/// Read-only Diagnose-Informationen zur SQLite-Datenbank (Abschnitt "Nerd-Statistics"
/// auf /config): Dateipfad und -größe, Datensatz-Anzahlen je Tabelle, Migrationsstand.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbStats {
    pub db_path: String,
    pub db_size_bytes: u64,
    pub tables: Vec<TableRowCount>,
    pub user_version: i64,
    pub migrations: Vec<MigrationInfo>,
}

/// Tabellen, deren Datensatz-Anzahl gemeldet wird (feste Liste, kein SQL-String aus dem Frontend).
const STATS_TABLES: &[&str] = &["classes", "students", "subjects", "exams", "grades"];

/// EIN read-only Aufruf für die Nerd-Statistics: keine Schreibzugriffe auf die DB.
#[tauri::command]
pub fn db_stats(state: State<'_, AppState>) -> Result<DbStats, String> {
    let conn = lock_conn(&state)?;
    db_stats_impl(&conn, &state.db_path)
}

fn db_stats_impl(conn: &Connection, db_path: &std::path::Path) -> Result<DbStats, String> {
    let mut tables = Vec::with_capacity(STATS_TABLES.len());
    for table in STATS_TABLES {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .map_err(to_err)?;
        tables.push(TableRowCount {
            table: (*table).to_string(),
            count,
        });
    }
    let user_version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(to_err)?;
    // rusqlite_migration wendet strikt sequenziell an: Versionen 1..=user_version sind applied.
    let migrations = crate::migrations::migration_names()
        .into_iter()
        .map(|(version, name)| MigrationInfo {
            version,
            name: name.to_string(),
            applied: version <= user_version,
        })
        .collect();
    // Dateigröße best-effort: fehlt die Datei (z. B. im Test), wird 0 gemeldet.
    let db_size_bytes = std::fs::metadata(db_path).map(|m| m.len()).unwrap_or(0);
    Ok(DbStats {
        db_path: db_path.to_string_lossy().into_owned(),
        db_size_bytes,
        tables,
        user_version,
        migrations,
    })
}

/// Startet die App neu — nach einem In-App-Update (tauri-plugin-updater) auf Linux/macOS
/// erst der Neustart aktiviert die neue Version. `AppHandle::restart` beendet den Prozess
/// und startet die (ggf. soeben aktualisierte) Binary erneut.
#[tauri::command]
pub fn restart_app(app: tauri::AppHandle) {
    app.restart();
}

// ---------- Zeiterfassung (time_entries, Migration 0018; Kategorien: 0019) ----------

/// Maximale Länge des Namens einer Zeiterfassungs-Kategorie (time_categories, 0019).
const MAX_TIME_CATEGORY_NAME_LEN: usize = 50;

/// Eine konfigurierbare Zeiterfassungs-Kategorie (time_categories, Migration 0019) —
/// Eintrag der Dropdowns/Filter auf /time und der Stammdaten-Liste. Reihenfolge ist die
/// ID-Reihenfolge (ORDER BY id); es gibt bewusst keine sort_order-Spalte.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeCategory {
    pub id: i64,
    pub name: String,
}

/// Maximale Länge der Notiz eines Zeiteintrags.
const MAX_TIME_ENTRY_NOTE_LEN: usize = 2000;

/// Maximale Dauer eines Zeiteintrags in Minuten (ein Tag; CHECK in Migration 0018).
const MAX_DURATION_MINUTES: i64 = 1440;

/// Ein Zeiteintrag (time_entries, Migration 0018/0019). start_time/end_time sind NULL, wenn
/// der Eintrag keine Uhrzeit hat; class_id/subject_id/exam_id sind optionale Referenzen;
/// category_id verweist auf time_categories (NOT NULL, Migration 0019).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: i64,
    pub date: String,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub duration_minutes: i64,
    pub category_id: i64,
    pub class_id: Option<i64>,
    pub subject_id: Option<i64>,
    pub exam_id: Option<i64>,
    pub note: Option<String>,
}

/// Eingabe für create_time_entry / update_time_entry (Serde camelCase, gespiegelt in
/// ipc.ts). `id` ist nur bei update_time_entry relevant (dort Pflicht).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeEntryInput {
    pub id: Option<i64>,
    pub date: String,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub duration_minutes: i64,
    pub category_id: i64,
    pub class_id: Option<i64>,
    pub subject_id: Option<i64>,
    pub exam_id: Option<i64>,
    pub note: Option<String>,
}

/// Filter für list_time_entries — alle Felder optional, kombinatorisch per UND verknüpft.
/// `date_from`/`date_to` sind inklusive Grenzen (ISO JJJJ-MM-TT, lexikographischer
/// Vergleich auf den ISO-Strings); `category_id` filtert über die Kategorie-ID (0019).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeEntryFilter {
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub category_id: Option<i64>,
    pub class_id: Option<i64>,
    pub subject_id: Option<i64>,
    pub exam_id: Option<i64>,
}

/// Spaltenliste für SELECTs auf `time_entries`, passend zu map_time_entry.
const TIME_ENTRY_COLUMNS: &str =
    "id, date, start_time, end_time, duration_minutes, category_id, class_id, subject_id, exam_id, note";

fn map_time_entry(row: &Row<'_>) -> rusqlite::Result<TimeEntry> {
    Ok(TimeEntry {
        id: row.get(0)?,
        date: row.get(1)?,
        start_time: row.get(2)?,
        end_time: row.get(3)?,
        duration_minutes: row.get(4)?,
        category_id: row.get(5)?,
        class_id: row.get(6)?,
        subject_id: row.get(7)?,
        exam_id: row.get(8)?,
        note: row.get(9)?,
    })
}

fn time_entry_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM time_entries WHERE id = ?1)",
        params![id],
    )
}

/// Prüft, ob eine Uhrzeit im Format HH:MM (00:00–23:59) vorliegt.
fn is_valid_hhmm(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    if !bytes[..2].iter().all(|b| b.is_ascii_digit())
        || !bytes[3..].iter().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let hour: u32 = value[..2].parse().unwrap_or(99);
    let minute: u32 = value[3..].parse().unwrap_or(99);
    hour <= 23 && minute <= 59
}

/// Wandelt eine validierte HH:MM-Uhrzeit in Minuten seit Mitternacht um.
fn hhmm_to_minutes(value: &str) -> i64 {
    let hour: i64 = value[..2].parse().unwrap_or(0);
    let minute: i64 = value[3..].parse().unwrap_or(0);
    hour * 60 + minute
}

/// Validierte TimeEntryInput (alle Felder normalisiert/geprüft, noch ohne id-Check).
struct ValidatedTimeEntry {
    date: String,
    start_time: Option<String>,
    end_time: Option<String>,
    duration_minutes: i64,
    category_id: i64,
    class_id: Option<i64>,
    subject_id: Option<i64>,
    exam_id: Option<i64>,
    note: Option<String>,
}

/// Validierung eines Zeiteintrags in der festgelegten Reihenfolge:
/// 1. Datum (JJJJ-MM-TT), 2. Start-/Endzeit (beide oder keins, Format HH:MM),
/// 3. Fensterdauer muss zu duration_minutes passen (Mitternachtüberschreitung +24h erlaubt),
/// 4. duration_minutes in 1..=1440, 5. category_id existiert in time_categories (0019),
/// 6. FK-Existenz (Klartext statt rotem SQLite-FK-Fehler).
fn validate_time_entry_input(
    conn: &Connection,
    input: &TimeEntryInput,
) -> Result<ValidatedTimeEntry, String> {
    // 1. Datum.
    let date = valid_date(&input.date, "Datum")?;
    // 2. Start-/Endzeit: beide oder keins, Format HH:MM.
    let start_time = optional_text(input.start_time.clone(), 5, "Startzeit")?;
    let end_time = optional_text(input.end_time.clone(), 5, "Endzeit")?;
    if start_time.is_some() != end_time.is_some() {
        return Err(
            "Startzeit und Endzeit müssen entweder beide angegeben oder beide leer sein."
                .to_string(),
        );
    }
    if let Some(start) = &start_time
        && !is_valid_hhmm(start)
    {
        return Err("Startzeit muss im Format HH:MM sein (00:00 bis 23:59).".to_string());
    }
    if let Some(end) = &end_time
        && !is_valid_hhmm(end)
    {
        return Err("Endzeit muss im Format HH:MM sein (00:00 bis 23:59).".to_string());
    }
    // 3. Bei beiden Uhrzeiten: Fensterdauer (end < start = Mitternachtüberschreitung, +24h)
    //    muss exakt zu duration_minutes passen.
    if let (Some(start), Some(end)) = (&start_time, &end_time) {
        let mut window = hhmm_to_minutes(end) - hhmm_to_minutes(start);
        if window < 0 {
            window += MAX_DURATION_MINUTES;
        }
        if window != input.duration_minutes {
            return Err(format!(
                "Die Dauer ({} Min.) stimmt nicht mit der Zeitspanne {start}–{end} überein ({window} Min.).",
                input.duration_minutes
            ));
        }
    }
    // 4. Dauer in Minuten.
    if !(1..=MAX_DURATION_MINUTES).contains(&input.duration_minutes) {
        return Err(format!(
            "Dauer muss zwischen 1 und {MAX_DURATION_MINUTES} Minuten liegen."
        ));
    }
    // 5. Kategorie: FK-Existenzprüfung gegen time_categories (Migration 0019).
    if !time_category_exists(conn, input.category_id)? {
        return Err(format!(
            "Kategorie existiert nicht (ID {}).",
            input.category_id
        ));
    }
    let category_id = input.category_id;
    // 6. FK-Existenzprüfungen (Klartext statt rotem SQLite-FK-Fehler).
    if let Some(class_id) = input.class_id
        && !class_exists(conn, class_id)?
    {
        return Err(format!("Keine Klasse mit der ID {class_id} gefunden."));
    }
    if let Some(subject_id) = input.subject_id
        && !subject_exists(conn, subject_id)?
    {
        return Err(format!("Kein Fach mit der ID {subject_id} gefunden."));
    }
    if let Some(exam_id) = input.exam_id
        && !exam_exists(conn, exam_id)?
    {
        return Err(format!("Keine Klassenarbeit mit der ID {exam_id} gefunden."));
    }
    let note = optional_text(input.note.clone(), MAX_TIME_ENTRY_NOTE_LEN, "Notiz")?;
    Ok(ValidatedTimeEntry {
        date,
        start_time,
        end_time,
        duration_minutes: input.duration_minutes,
        category_id,
        class_id: input.class_id,
        subject_id: input.subject_id,
        exam_id: input.exam_id,
        note,
    })
}

/// Baut aus einer validierten Eingabe und einer ID das Rückgabe-DTO.
fn time_entry_dto(id: i64, v: ValidatedTimeEntry) -> TimeEntry {
    TimeEntry {
        id,
        date: v.date,
        start_time: v.start_time,
        end_time: v.end_time,
        duration_minutes: v.duration_minutes,
        category_id: v.category_id,
        class_id: v.class_id,
        subject_id: v.subject_id,
        exam_id: v.exam_id,
        note: v.note,
    }
}

/// Legt einen Zeiteintrag an (Migration 0018). Einträge ohne Uhrzeit (start_time/end_time
/// NULL) sind zulässig — dann ist duration_minutes nicht gegen ein Zeitfenster prüfbar.
#[tauri::command]
pub fn create_time_entry(
    state: State<'_, AppState>,
    input: TimeEntryInput,
) -> Result<TimeEntry, String> {
    let mut conn = lock_conn(&state)?;
    let v = validate_time_entry_input(&conn, &input)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "INSERT INTO time_entries (date, start_time, end_time, duration_minutes, category_id,
                                   class_id, subject_id, exam_id, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            v.date,
            v.start_time,
            v.end_time,
            v.duration_minutes,
            v.category_id,
            v.class_id,
            v.subject_id,
            v.exam_id,
            v.note
        ],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    let id = tx.last_insert_rowid();
    tx.commit().map_err(to_err)?;
    Ok(time_entry_dto(id, v))
}

/// Aktualisiert einen Zeiteintrag. Fehler, wenn `input.id` fehlt oder nicht existiert.
#[tauri::command]
pub fn update_time_entry(
    state: State<'_, AppState>,
    input: TimeEntryInput,
) -> Result<TimeEntry, String> {
    let id = input
        .id
        .ok_or_else(|| "ID des Zeiteintrags fehlt.".to_string())?;
    let mut conn = lock_conn(&state)?;
    if !time_entry_exists(&conn, id)? {
        return Err(format!("Kein Zeiteintrag mit der ID {id} gefunden."));
    }
    let v = validate_time_entry_input(&conn, &input)?;
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE time_entries SET date = ?1, start_time = ?2, end_time = ?3,
                                 duration_minutes = ?4, category_id = ?5, class_id = ?6,
                                 subject_id = ?7, exam_id = ?8, note = ?9
         WHERE id = ?10",
        params![
            v.date,
            v.start_time,
            v.end_time,
            v.duration_minutes,
            v.category_id,
            v.class_id,
            v.subject_id,
            v.exam_id,
            v.note,
            id
        ],
    )
    .map_err(db_err(DbContext::TimeEntry))?;
    tx.commit().map_err(to_err)?;
    Ok(time_entry_dto(id, v))
}

/// Löscht einen Zeiteintrag. Fehler, wenn die ID nicht existiert.
#[tauri::command]
pub fn delete_time_entry(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let conn = lock_conn(&state)?;
    if !time_entry_exists(&conn, id)? {
        return Err(format!("Kein Zeiteintrag mit der ID {id} gefunden."));
    }
    conn.execute("DELETE FROM time_entries WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::TimeEntry))?;
    Ok(())
}

/// Listet Zeiteinträge, optional gefiltert (alle Filter kombinatorisch per UND).
/// `date_from`/`date_to` inklusive (ISO JJJJ-MM-TT, lexikographischer Vergleich);
/// Sortierung: Datum aufsteigend, dann ID aufsteigend.
#[tauri::command]
pub fn list_time_entries(
    state: State<'_, AppState>,
    filter: TimeEntryFilter,
) -> Result<Vec<TimeEntry>, String> {
    let conn = lock_conn(&state)?;
    let date_from = filter
        .date_from
        .as_deref()
        .map(|d| valid_date(d, "Datum von"))
        .transpose()?;
    let date_to = filter
        .date_to
        .as_deref()
        .map(|d| valid_date(d, "Datum bis"))
        .transpose()?;
    if let Some(category_id) = filter.category_id
        && !time_category_exists(&conn, category_id)?
    {
        return Err(format!(
            "Kategorie existiert nicht (ID {category_id})."
        ));
    }
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {TIME_ENTRY_COLUMNS} FROM time_entries
             WHERE (?1 IS NULL OR date >= ?1)
               AND (?2 IS NULL OR date <= ?2)
               AND (?3 IS NULL OR category_id = ?3)
               AND (?4 IS NULL OR class_id = ?4)
               AND (?5 IS NULL OR subject_id = ?5)
               AND (?6 IS NULL OR exam_id = ?6)
             ORDER BY date, id"
        ))
        .map_err(to_err)?;
    let rows = stmt
        .query_map(
            params![
                date_from,
                date_to,
                filter.category_id,
                filter.class_id,
                filter.subject_id,
                filter.exam_id
            ],
            map_time_entry,
        )
        .map_err(to_err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(to_err)
}

// ---------- Zeiterfassungs-Kategorien (time_categories, Migration 0019) ----------

fn map_time_category(row: &Row<'_>) -> rusqlite::Result<TimeCategory> {
    Ok(TimeCategory {
        id: row.get(0)?,
        name: row.get(1)?,
    })
}

fn time_category_exists(conn: &Connection, id: i64) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM time_categories WHERE id = ?1)",
        params![id],
    )
}

fn time_category_name_taken(
    conn: &Connection,
    name: &str,
    exclude_id: Option<i64>,
) -> Result<bool, String> {
    row_exists(
        conn,
        "SELECT EXISTS(SELECT 1 FROM time_categories WHERE name = ?1 AND (?2 IS NULL OR id != ?2))",
        params![name, exclude_id],
    )
}

/// Lädt alle Kategorien in ID-Reihenfolge (das ist die sichtbare Reihenfolge überall:
/// Dropdowns, Filter, Charts; es gibt bewusst keine eigene Sortierspalte).
#[tauri::command]
pub fn list_time_categories(state: State<'_, AppState>) -> Result<Vec<TimeCategory>, String> {
    let conn = lock_conn(&state)?;
    let mut stmt = conn
        .prepare("SELECT id, name FROM time_categories ORDER BY id")
        .map_err(to_err)?;
    let rows = stmt
        .query_map([], map_time_category)
        .map_err(to_err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(to_err)?;
    Ok(rows)
}

/// Legt eine Kategorie an. Name wird getrimmt, darf nicht leer sein; UNIQUE-Verstoß
/// wird als Klartext-Fehler gemeldet.
#[tauri::command]
pub fn create_time_category(
    state: State<'_, AppState>,
    name: String,
) -> Result<TimeCategory, String> {
    let mut conn = lock_conn(&state)?;
    let name = required_text(&name, MAX_TIME_CATEGORY_NAME_LEN, "Kategoriename")?;
    if time_category_name_taken(&conn, &name, None)? {
        return Err(format!("Eine Kategorie namens „{name}“ existiert bereits."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute("INSERT INTO time_categories (name) VALUES (?1)", params![&name])
        .map_err(db_err(DbContext::TimeCategory))?;
    let id = tx.last_insert_rowid();
    tx.commit().map_err(to_err)?;
    Ok(TimeCategory { id, name })
}

/// Benennt eine Kategorie um. In-Use-Kategorien dürfen umbenannt werden (time_entries
/// verweisen per ID, der Name ist reine Anzeige) — nur UNIQUE und Existenz werden geprüft.
#[tauri::command]
pub fn update_time_category(
    state: State<'_, AppState>,
    id: i64,
    name: String,
) -> Result<TimeCategory, String> {
    let mut conn = lock_conn(&state)?;
    let name = required_text(&name, MAX_TIME_CATEGORY_NAME_LEN, "Kategoriename")?;
    if !time_category_exists(&conn, id)? {
        return Err(format!("Keine Kategorie mit der ID {id} gefunden."));
    }
    if time_category_name_taken(&conn, &name, Some(id))? {
        return Err(format!("Eine Kategorie namens „{name}“ existiert bereits."));
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute(
        "UPDATE time_categories SET name = ?1 WHERE id = ?2",
        params![&name, id],
    )
    .map_err(db_err(DbContext::TimeCategory))?;
    tx.commit().map_err(to_err)?;
    Ok(TimeCategory { id, name })
}

/// Löscht eine Kategorie. Verweigert, solange Zeiteinträge sie referenzieren (In-Use-Schutz
/// mit Klartext-Fehler, kein stillschweises Umhängen oder Nullen) und solange sie die
/// letzte verbleibende Kategorie ist (mindestens eine muss immer existieren).
#[tauri::command]
pub fn delete_time_category(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let mut conn = lock_conn(&state)?;
    if !time_category_exists(&conn, id)? {
        return Err(format!("Keine Kategorie mit der ID {id} gefunden."));
    }
    let name: String = conn
        .query_row(
            "SELECT name FROM time_categories WHERE id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    let entry_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM time_entries WHERE category_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .map_err(to_err)?;
    if entry_count > 0 {
        return Err(format!(
            "Kategorie „{name}“ kann nicht gelöscht werden: {entry_count} Zeiteintrag/-einträge verwenden sie noch."
        ));
    }
    let category_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM time_categories", [], |row| {
            row.get(0)
        })
        .map_err(to_err)?;
    if category_count <= 1 {
        return Err(
            "Die letzte Kategorie kann nicht gelöscht werden — mindestens eine Kategorie muss immer existieren."
                .to_string(),
        );
    }
    let tx = conn.transaction().map_err(to_err)?;
    tx.execute("DELETE FROM time_categories WHERE id = ?1", params![id])
        .map_err(db_err(DbContext::TimeCategory))?;
    tx.commit().map_err(to_err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LoadedScheme "Noten (1-6)" wie der Seed (min 1, max 6, step 0,25).
    fn noten_scheme() -> LoadedScheme {
        LoadedScheme {
            id: 1,
            name: "Noten (1-6)".to_string(),
            kind: SchemeKind::Grade,
            min_value: 1.0,
            max_value: 6.0,
            step: 0.25,
            rounding_mode: RoundingMode::None,
            passing_value: None,
            thresholds: (0..=20)
                .map(|i| {
                    let v = 6.0 - i as f64 * 0.25;
                    (v, (i as f64 * 5.0 - 2.5).max(0.0))
                })
                .collect(),
        }
    }

    /// LoadedScheme "Punkte (15–0, Aufrunden)" wie der Seed (0-15, Schritt 1, ceil).
    fn kmk_bw_scheme() -> LoadedScheme {
        LoadedScheme {
            id: 3,
            name: "Punkte (15–0, Aufrunden)".to_string(),
            kind: SchemeKind::Points,
            min_value: 0.0,
            max_value: 15.0,
            step: 1.0,
            rounding_mode: RoundingMode::Ceil,
            passing_value: None,
            thresholds: vec![
                (15.0, 95.0),
                (14.0, 90.0),
                (13.0, 85.0),
                (12.0, 80.0),
                (11.0, 75.0),
                (10.0, 70.0),
                (9.0, 65.0),
                (8.0, 60.0),
                (7.0, 55.0),
                (6.0, 50.0),
                (5.0, 45.0),
                (4.0, 40.0),
                (3.0, 33.0),
                (2.0, 27.0),
                (1.0, 20.0),
                (0.0, 0.0),
            ],
        }
    }

    #[test]
    fn grade_value_accepts_scheme_range_and_step_grid() {
        let s = noten_scheme();
        assert_eq!(valid_grade_value(&s, 1.0).unwrap(), 1.0);
        assert_eq!(valid_grade_value(&s, 6.0).unwrap(), 6.0);
        assert_eq!(valid_grade_value(&s, 4.5).unwrap(), 4.5);
        assert_eq!(valid_grade_value(&s, 2.25).unwrap(), 2.25); // 0,25-Raster
    }

    #[test]
    fn grade_value_rejects_out_of_range_and_off_grid() {
        let s = noten_scheme();
        assert!(valid_grade_value(&s, 0.9).is_err());
        assert!(valid_grade_value(&s, 6.1).is_err());
        assert!(valid_grade_value(&s, 0.0).is_err());
        assert!(valid_grade_value(&s, 4.55).is_err()); // nicht auf dem 0,25-Raster
        assert!(valid_grade_value(&s, f64::NAN).is_err());
        assert!(valid_grade_value(&s, f64::INFINITY).is_err());
        // Punkte-Schema: nur ganze Punkte 0..=15.
        let p = kmk_bw_scheme();
        assert_eq!(valid_grade_value(&p, 15.0).unwrap(), 15.0);
        assert_eq!(valid_grade_value(&p, 0.0).unwrap(), 0.0);
        assert!(valid_grade_value(&p, 7.5).is_err());
        assert!(valid_grade_value(&p, 16.0).is_err());
        assert!(valid_grade_value(&p, -1.0).is_err());
    }

    #[test]
    fn weighting_must_be_finite_and_positive() {
        assert!(valid_weighting(Some(0.0)).is_err());
        assert!(valid_weighting(Some(-2.5)).is_err());
        assert!(valid_weighting(Some(f64::NAN)).is_err());
        assert!(valid_weighting(Some(f64::INFINITY)).is_err());
        assert_eq!(valid_weighting(Some(0.5)).unwrap(), 0.5);
        assert_eq!(valid_weighting(Some(250.0)).unwrap(), 250.0);
        assert_eq!(valid_weighting(None).unwrap(), 1.0);
    }

    #[test]
    fn date_must_be_iso_calendar_date() {
        assert!(valid_date("2024-02-29", "Datum").is_ok());
        assert!(valid_date("1999-12-31", "Datum").is_ok());
        assert!(valid_date("2023-02-29", "Datum").is_err());
        assert!(valid_date("2024-13-01", "Datum").is_err());
        assert!(valid_date("2024-00-10", "Datum").is_err());
        assert!(valid_date("29.02.2024", "Datum").is_err());
        assert!(valid_date("2024-2-9", "Datum").is_err());
        assert!(valid_date("   ", "Datum").is_err());
    }

    #[test]
    fn names_must_not_be_blank() {
        assert!(required_text("", 10, "Name").is_err());
        assert!(required_text("   \t ", 10, "Name").is_err());
        assert_eq!(required_text("  10a ", 10, "Name").unwrap(), "10a");
        assert!(required_text(&"x".repeat(11), 10, "Name").is_err());
    }

    #[test]
    fn unique_violation_is_translated() {
        // Fächer haben weiterhin UNIQUE auf dem Namen (Migration 0024 entfernt das
        // UNIQUE nur von classes.name); classes selbst kann keinen UNIQUE-Verstoß
        // mehr erzeugen.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE subjects (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);",
        )
        .unwrap();
        conn.execute("INSERT INTO subjects (name) VALUES ('Mathe')", [])
            .unwrap();
        let err = conn
            .execute("INSERT INTO subjects (name) VALUES ('Mathe')", [])
            .unwrap_err();
        assert_eq!(
            db_err(DbContext::Subject)(err),
            "Ein Fach mit diesem Namen existiert bereits."
        );
    }

    #[test]
    fn student_averages_are_weighted_and_null_without_grades() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 2.0), (2, 1, '2024-02-10', 'Test', 1.0)",
            [],
        )
        .unwrap();
        // Ada hat Noten in beiden Leistungen, Alan keine.
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10'), (2, 1, 1, 2, 4.0, '2024-02-10')",
            [],
        )
        .unwrap();

        let averages = query_student_averages(&conn, 1).unwrap();
        assert_eq!(averages.len(), 2);
        // Sortierung nach Nachname: Lovelace vor Turing.
        assert_eq!(averages[0].student_id, 1);
        assert_eq!(averages[1].student_id, 2);
        // Gewichteter Schnitt: (2,0 * 2 + 4,0 * 1) / (2 + 1) = 8/3.
        let ada = averages[0].average.unwrap();
        assert!((ada - 8.0 / 3.0).abs() < 1e-9);
        // Schüler ohne Noten erscheinen mit NULL-Schnitt.
        assert!(averages[1].average.is_none());

        // Klasse ohne Leistungen/Noten: alle Schüler mit NULL.
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (2, '11b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (3, 2, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        let empty = query_student_averages(&conn, 2).unwrap();
        assert_eq!(empty.len(), 1);
        assert!(empty.iter().all(|a| a.average.is_none()));
    }

    #[test]
    fn student_averages_include_individual_grades_without_double_weighting() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        // Klassenarbeit mit Gewichtung 2,0, Note 2,0 -> zählt einmal mit 2,0.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 2.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        // Einzelnote mit eigener Gewichtung 0,5, Note 5,0.
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (2, 1, 1, NULL, 5.0, '2024-02-01', 0.5, 'muendlich')",
            [],
        )
        .unwrap();

        let averages = query_student_averages(&conn, 1).unwrap();
        assert_eq!(averages.len(), 1);
        // (2,0 * 2,0 + 5,0 * 0,5) / (2,0 + 0,5) = 6,5 / 2,5 = 2,6 — die Klassenarbeitsnote
        // wird NICHT doppelt gewichtet (sonst käme 2,0 doppelt oder die Gewichtung 1,0 der
        // Spalte statt exams.weighting in die Rechnung ein).
        let ada = averages[0].average.unwrap();
        assert!((ada - 2.6).abs() < 1e-9);

        // Nur Einzelnote (Klasse ohne Klassenarbeiten): Schnitt nur aus der Einzelnote.
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (2, '11b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (2, 2, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (3, 2, 2, NULL, 4.0, '2024-02-02', 2.0, 'heft')",
            [],
        )
        .unwrap();
        let averages = query_student_averages(&conn, 2).unwrap();
        assert_eq!(averages[0].average, Some(4.0));
    }

    #[test]
    fn grade_type_must_be_one_of_the_fixed_values() {
        assert_eq!(valid_grade_type("muendlich").unwrap(), "muendlich");
        assert_eq!(valid_grade_type("heft").unwrap(), "heft");
        assert_eq!(valid_grade_type("sonstige").unwrap(), "sonstige");
        assert!(valid_grade_type("unsere").is_err());
        assert!(valid_grade_type("").is_err());
        assert!(valid_grade_type("Muendlich").is_err());
    }

    #[test]
    fn foreign_key_violation_is_translated() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE classes (id INTEGER PRIMARY KEY);
             CREATE TABLE students (
                 id INTEGER PRIMARY KEY,
                 class_id INTEGER NOT NULL REFERENCES classes(id)
             );",
        )
        .unwrap();
        let err = conn
            .execute("INSERT INTO students (class_id) VALUES (99)", [])
            .unwrap_err();
        assert_eq!(
            db_err(DbContext::Student)(err),
            "Die gewählte Klasse existiert nicht."
        );
    }

    #[test]
    fn scheme_value_for_sum_uses_percent_table_grade_kind() {
        let s = noten_scheme();
        // 40-Punkte-Arbeit (Aufgaben-Summe 40 = effektiver Nenner): Prozent -> Note über die
        // Schema-Schwelltabelle, Grenzen inklusiv („ab Punktzahl“).
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 40.0, 40.0),
            Some(1.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 0.0, 40.0),
            Some(6.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 20.0, 40.0),
            Some(3.5)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 36.0, 40.0),
            Some(1.5)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 39.0, 40.0),
            Some(1.0)
        ); // 97,5 % -> Grenze inklusiv -> 1,0
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 30.0, 40.0),
            Some(2.25)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 15.0, 40.0),
            Some(4.0)
        ); // 37,5 % -> Grenze inklusiv -> 4,0
        // Clamping über 100 % hinaus.
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 50.0, 40.0),
            Some(1.0)
        );
        // Nenner ist immer die Summe der Aufgaben-Maxima (20/25 = 80 % -> 2,0).
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 20.0, 25.0),
            Some(2.0)
        );
        // Keine Aufgaben (Summe 0) -> keine Umrechnung.
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, 20.0, 0.0),
            None
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&s, &s.thresholds, f64::NAN, 40.0),
            None
        );
    }

    #[test]
    fn scheme_value_for_sum_uses_percent_table_points_kind() {
        // Punkte-Schema ohne Aufrunden: 26,6 % -> 1 Punkt; 95 % -> 15 Punkte.
        let mut kmk = kmk_bw_scheme();
        kmk.rounding_mode = RoundingMode::None;
        assert_eq!(
            scheme_value_for_sum_thresholds(&kmk, &kmk.thresholds, 26.6, 100.0),
            Some(1.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&kmk, &kmk.thresholds, 27.0, 100.0),
            Some(2.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&kmk, &kmk.thresholds, 95.0, 100.0),
            Some(15.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&kmk, &kmk.thresholds, 94.9, 100.0),
            Some(14.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&kmk, &kmk.thresholds, 0.0, 100.0),
            Some(0.0)
        );
        // Schema mit Aufrunden (ceil): 26,6 % -> aufgerundet 27 % -> 2 Punkte.
        let bw = kmk_bw_scheme();
        assert_eq!(
            scheme_value_for_sum_thresholds(&bw, &bw.thresholds, 26.6, 100.0),
            Some(2.0)
        );
        assert_eq!(
            scheme_value_for_sum_thresholds(&bw, &bw.thresholds, 26.0, 100.0),
            Some(1.0)
        );
    }

    #[test]
    fn scheme_input_validation_rules() {
        let th = |v: &[(f64, f64)]| v.to_vec();
        // Gültiges Noten-Schema.
        assert!(
            valid_scheme_input(
                "Noten (1-6)",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.0, 97.5), (6.0, 0.0)]),
            )
            .is_ok()
        );
        // Gültiges Punkte-Schema (min_percent steigt mit dem Wert).
        assert!(
            valid_scheme_input(
                "KMK",
                SchemeKind::Points,
                0.0,
                15.0,
                1.0,
                None,
                &th(&[(0.0, 0.0), (15.0, 95.0)]),
            )
            .is_ok()
        );
        // min >= max, step <= 0, nicht teilbarer Bereich.
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                6.0,
                1.0,
                0.25,
                None,
                &th(&[(1.0, 97.5), (6.0, 0.0)])
            )
            .is_err()
        );
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.0,
                None,
                &th(&[(1.0, 97.5), (6.0, 0.0)])
            )
            .is_err()
        );
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.3,
                None,
                &th(&[(1.0, 97.5), (6.0, 0.0)])
            )
            .is_err()
        );
        // Leere Schwellen, fehlende min/max-Zeile.
        assert!(valid_scheme_input("x", SchemeKind::Grade, 1.0, 6.0, 0.25, None, &[]).is_err());
        assert!(
            valid_scheme_input("x", SchemeKind::Grade, 1.0, 6.0, 0.25, None, &th(&[(6.0, 0.0)]))
                .is_err()
        );
        // Wert außerhalb der Skala / nicht auf dem Raster, Prozent außerhalb 0..100.
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(0.5, 100.0), (6.0, 0.0)])
            )
            .is_err()
        );
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.1, 97.5), (6.0, 0.0)])
            )
            .is_err()
        );
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.0, 101.0), (6.0, 0.0)])
            )
            .is_err()
        );
        // Doppelte Werte.
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.0, 97.5), (1.0, 90.0), (6.0, 0.0)])
            )
            .is_err()
        );
        // Überlappende/nicht monotone Prozentwerte (grade: höherer Wert = niedrigere Schwelle).
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.0, 90.0), (6.0, 95.0)])
            )
            .is_err()
        );
        // points: umgekehrte Richtung — fallend ist falsch.
        assert!(
            valid_scheme_input(
                "x",
                SchemeKind::Points,
                0.0,
                15.0,
                1.0,
                None,
                &th(&[(0.0, 50.0), (15.0, 10.0)])
            )
            .is_err()
        );
        // Leerer Name.
        assert!(
            valid_scheme_input(
                "  ",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                None,
                &th(&[(1.0, 97.5), (6.0, 0.0)])
            )
            .is_err()
        );
    }

    #[test]
    fn scheme_input_passing_value_validation() {
        let th = |v: &[(f64, f64)]| v.to_vec();
        let valid_th = th(&[(1.0, 97.5), (6.0, 0.0)]);
        // Bestehensgrenze auf der Skala und auf dem Raster -> ok (grade wie points).
        assert!(
            valid_scheme_input("Noten (1-6)", SchemeKind::Grade, 1.0, 6.0, 0.25, Some(4.0), &valid_th)
                .is_ok()
        );
        assert!(
            valid_scheme_input("KMK", SchemeKind::Points, 0.0, 15.0, 1.0, Some(5.0), &th(&[(0.0, 0.0), (15.0, 95.0)]))
                .is_ok()
        );
        // Außerhalb der Skala / nicht auf dem Raster / nicht endlich -> Fehler mit Schema-Namen.
        for bad in [0.5, 6.5, 4.3, f64::NAN, f64::INFINITY] {
            let err = valid_scheme_input(
                "Noten (1-6)",
                SchemeKind::Grade,
                1.0,
                6.0,
                0.25,
                Some(bad),
                &valid_th,
            )
            .unwrap_err();
            assert!(
                err.contains("Bestehensgrenze") && err.contains("Noten (1-6)"),
                "Fehlermeldung soll Schema-Namen enthalten: {err}"
            );
        }
        // Punkte-Skala: 5,5 liegt nicht auf dem 1er-Raster.
        assert!(
            valid_scheme_input("KMK", SchemeKind::Points, 0.0, 15.0, 1.0, Some(5.5), &th(&[(0.0, 0.0), (15.0, 95.0)]))
                .is_err()
        );
    }

    #[test]
    fn task_points_allow_bonus_but_not_negative() {
        assert_eq!(valid_task_points(0.0, 10.0).unwrap(), 0.0);
        assert_eq!(valid_task_points(10.0, 10.0).unwrap(), 10.0);
        assert_eq!(valid_task_points(7.5, 10.0).unwrap(), 7.5);
        // Bonuspunkte über dem Aufgaben-Maximum sind valide und werden unverändert übernommen.
        assert_eq!(valid_task_points(10.5, 10.0).unwrap(), 10.5);
        assert_eq!(valid_task_points(27.0, 25.0).unwrap(), 27.0);
        // Negative Werte und Nicht-Zahlen bleiben strikt invalide.
        assert!(valid_task_points(-0.5, 10.0).is_err());
        assert!(valid_task_points(-1.0, 10.0).is_err());
        assert!(valid_task_points(f64::NAN, 10.0).is_err());
        assert!(valid_task_points(f64::INFINITY, 10.0).is_err());
        assert!(valid_task_max_points(0.0).is_err());
        assert!(valid_task_max_points(-1.0).is_err());
        assert!(valid_task_max_points(f64::INFINITY).is_err());
        assert_eq!(valid_task_max_points(12.5).unwrap(), 12.5);
    }

    #[test]
    fn bonus_points_yield_best_grade_above_100_percent() {
        // Bonuspunkte: Summe über max_points -> Prozentwert > 100 % -> Bestnote der Skala.
        let conn = seeded_points_conn();
        // Ada: Aufgabe 1 mit 27 statt max 25 (Bonus), Aufgabe 2 voll -> Summe 42/40 = 105 %.
        conn.execute(
            "UPDATE task_points SET points = 27.0 WHERE task_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        // Schema "Noten (1-6)": 105 % -> Note 1,0 (Bestnote), nicht gekappt/negativ gekemmert.
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        // Der gespeicherte Punktwert bleibt so erhalten, wie er erfasst wurde.
        let p: f64 = conn
            .query_row(
                "SELECT points FROM task_points WHERE task_id = 1 AND student_id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(p, 27.0);
        // Punktsumme und Prozentwert in der Übersicht: 42 und 105 % (nicht auf 100 gekappt).
        let overview = exam_point_overview_impl(&conn, 1).unwrap();
        let ada = overview.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(ada.sum, Some(42.0));
        assert_eq!(ada.grade, Some(1.0));
    }

    /// Baut eine In-Memory-DB mit komplettem Schema (alle Migrationen) und einem
    /// Punktesystem: Klasse 1 (Default-Schema "Noten (1-6)"), Fach 1, drei Schüler,
    /// Leistung 1 mit zwei Aufgaben (25 + 15 = 40 Punkte, max_points = 40).
    pub(crate) fn seeded_points_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 1, 'Grace', 'Hopper')",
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
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points)
             VALUES (1, 1, 1, 'A', 25.0), (2, 1, 2, 'B', 15.0)",
            [],
        )
        .unwrap();
        // Ada: vollständig, Summe 40 -> Note 1,0. Alan: vollständig, Summe 15 -> Note 4,0.
        // Grace: unvollständig (nur Aufgabe 1) -> keine Note.
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points)
             VALUES (1, 1, 25.0), (2, 1, 15.0), (1, 2, 10.0), (2, 2, 5.0), (1, 3, 20.0)",
            [],
        )
        .unwrap();
        conn
    }

    /// Wie seeded_points_conn, aber die Leistung ist input_mode 'direct' (einfache
    /// Leistung): keine Aufgaben, keine Punkte — die Note wird direkt erfasst.
    fn seeded_direct_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 1, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (1, 1, '2024-01-10', 'Mündlich', 1.0, 'direct')",
            [],
        )
        .unwrap();
        conn
    }

    fn grade_value(conn: &Connection, exam_id: i64, student_id: i64) -> Option<f64> {
        conn.query_row(
            "SELECT value FROM grades WHERE exam_id = ?1 AND student_id = ?2",
            params![exam_id, student_id],
            |row| row.get(0),
        )
        .optional()
        .unwrap()
    }

    #[test]
    fn recompute_exam_grade_upserts_grade_and_removes_it_on_missing_points() {
        let conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();

        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
        // Fehlende Punkte ergeben keine Note (NULL).
        assert_eq!(grade_value(&conn, 1, 3), None);

        // grades bleibt Quelle für den Schüler-Schnitt: exam_id ist gesetzt.
        let (exam_id, date): (Option<i64>, String) = conn
            .query_row(
                "SELECT exam_id, date FROM grades WHERE student_id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(exam_id, Some(1));
        assert_eq!(date, "2024-01-10");
        let averages = query_student_averages(&conn, 1).unwrap();
        let ada = averages.iter().find(|a| a.student_id == 1).unwrap();
        let alan = averages.iter().find(|a| a.student_id == 2).unwrap();
        let grace = averages.iter().find(|a| a.student_id == 3).unwrap();
        assert_eq!(ada.average, Some(1.0));
        assert_eq!(alan.average, Some(4.0));
        assert_eq!(grace.average, None);

        // Punkt entfernen -> Note wird NULL, grades-Eintrag wird entfernt.
        conn.execute(
            "DELETE FROM task_points WHERE task_id = 2 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), None);

        // Punkt erneut setzen -> Upsert schreibt die Note erneut.
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points) VALUES (2, 1, 15.0)",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
    }

    #[test]
    fn recompute_leaves_grades_alone_without_tasks() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        // Leistung OHNE Aufgaben (und ohne max_points): keine Summe bildbar.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        // Manuell vergebene Note.
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 3.0, '2024-01-10')",
            [],
        )
        .unwrap();

        recompute_all_exam_grades(&conn, 1).unwrap();
        // Ohne Aufgaben wird die manuelle Note nicht überschrieben oder entfernt.
        assert_eq!(grade_value(&conn, 1, 1), Some(3.0));
    }

    fn grade_note(conn: &Connection, exam_id: i64, student_id: i64) -> Option<String> {
        conn.query_row(
            "SELECT note FROM grades WHERE exam_id = ?1 AND student_id = ?2",
            params![exam_id, student_id],
            |row| row.get(0),
        )
        .optional()
        .unwrap()
        .flatten()
    }

    #[test]
    fn set_grade_note_sets_and_clears_note_without_touching_value() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Kommentar zu einer 'points'-Note setzen: Wert bleibt unverändert.
        let g = set_grade_note_impl(&mut conn, 1, 1, Some("  sehr sauber  ".to_string())).unwrap();
        assert_eq!(g.value, 1.0);
        assert_eq!(g.note.as_deref(), Some("sehr sauber"));
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Leerstring/None löscht den Kommentar (NULL), Wert bleibt.
        let g = set_grade_note_impl(&mut conn, 1, 1, Some("   ".to_string())).unwrap();
        assert_eq!(g.note, None);
        let g = set_grade_note_impl(&mut conn, 1, 1, None).unwrap();
        assert_eq!(g.note, None);
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Zu langer Kommentar wird abgelehnt (MAX_NOTE_LEN).
        let too_long = "x".repeat(MAX_NOTE_LEN + 1);
        assert!(set_grade_note_impl(&mut conn, 1, 1, Some(too_long)).is_err());

        // Ohne bestehende Note (Grace hat keine) -> klarer Fehler.
        assert!(set_grade_note_impl(&mut conn, 1, 3, Some("x".to_string())).is_err());
    }

    #[test]
    fn set_grade_upsert_for_direct_exam_preserves_note_when_note_param_is_none() {
        let mut conn = seeded_direct_conn();

        // INSERT mit note -> gesetzt.
        let g = set_grade_impl(&mut conn, 1, 1, 2.0, Some("Kommentar".to_string())).unwrap();
        assert_eq!(g.value, 2.0);
        assert_eq!(g.note.as_deref(), Some("Kommentar"));

        // onBlur-Upsert OHNE note-Parameter (None): Wert ändert sich, Kommentar bleibt erhalten.
        let g = set_grade_impl(&mut conn, 1, 1, 2.5, None).unwrap();
        assert_eq!(g.value, 2.5);
        assert_eq!(g.note.as_deref(), Some("Kommentar"));

        // Mit note-Parameter: Kommentar wird gesetzt bzw. (leer) gelöscht.
        let g = set_grade_impl(&mut conn, 1, 1, 3.0, Some("neu".to_string())).unwrap();
        assert_eq!(g.note.as_deref(), Some("neu"));
        let g = set_grade_impl(&mut conn, 1, 1, 3.5, Some("".to_string())).unwrap();
        assert_eq!(g.note, None);
        assert_eq!(g.value, 3.5);

        // INSERT ohne note -> NULL; mit note -> gesetzt.
        let g = set_grade_impl(&mut conn, 1, 3, 4.0, None).unwrap();
        assert_eq!(g.note, None);
        let g = set_grade_impl(&mut conn, 1, 2, 4.5, Some("steht".to_string())).unwrap();
        assert_eq!(g.note.as_deref(), Some("steht"));
    }

    #[test]
    fn set_grade_rejects_points_exam_with_and_without_tasks() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Punkte-Leistung MIT Aufgaben: set_grade wird abgelehnt, der bestehende
        // Recompute-Wert bleibt unverändert.
        let err = set_grade_impl(&mut conn, 1, 2, 2.0, None).unwrap_err();
        assert_eq!(
            err,
            "Direkte Noteneingabe ist nur bei Erfassungsmodus „Note direkt“ möglich. Für diese Leistung wird die Note anders bestimmt (aus Punkten berechnet bzw. Durchschnitt mündlicher Einzelnoten)."
        );
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));

        // Punkte-Leistung OHNE Aufgaben (exam 2, Default input_mode 'points'):
        // Die Ablehnung gilt für den Modus, nicht für den Aufgabenstand.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (2, 1, '2024-01-11', 'Test', 1.0, 30.0)",
            [],
        )
        .unwrap();
        let err = set_grade_impl(&mut conn, 2, 1, 3.0, Some("manuell".to_string())).unwrap_err();
        assert_eq!(
            err,
            "Direkte Noteneingabe ist nur bei Erfassungsmodus „Note direkt“ möglich. Für diese Leistung wird die Note anders bestimmt (aus Punkten berechnet bzw. Durchschnitt mündlicher Einzelnoten)."
        );
        // Kein grades-Eintrag entstanden.
        assert_eq!(grade_value(&conn, 2, 1), None);
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 2"),
            0
        );
    }

    #[test]
    fn set_grade_note_still_works_on_computed_points_grade() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Kommentar zu einer berechneten 'points'-Note: set_grade_note bleibt erlaubt,
        // der berechnete Wert bleibt unverändert.
        let g = set_grade_note_impl(&mut conn, 1, 1, Some("  sehr sauber  ".to_string())).unwrap();
        assert_eq!(g.value, 1.0);
        assert_eq!(g.note.as_deref(), Some("sehr sauber"));
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        assert_eq!(grade_note(&conn, 1, 1).as_deref(), Some("sehr sauber"));
    }

    #[test]
    fn recompute_exam_grade_preserves_note_on_points_change() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        set_grade_note_impl(&mut conn, 1, 1, Some("Kommentar".to_string())).unwrap();

        // Punkte ändern -> Recompute schreibt value neu, note bleibt erhalten.
        conn.execute(
            "UPDATE task_points SET points = 20.0 WHERE task_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.5)); // 35/40 = 87,5 % -> 1,5 (Grenze inklusiv)
        assert_eq!(grade_note(&conn, 1, 1).as_deref(), Some("Kommentar"));

        // Fehlende Punkte -> grades-Zeile wird entfernt (Kommentar geht mit der Note verloren).
        conn.execute(
            "DELETE FROM task_points WHERE task_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), None);
        assert_eq!(grade_note(&conn, 1, 1), None);
    }

    #[test]
    fn update_student_comment_validates_and_persists() {
        let mut conn = seeded_points_conn();
        // Setzen (mit Trim).
        let s = update_student_comment_impl(&mut conn, 1, Some("  ruft Eltern an  ".to_string()))
            .unwrap();
        assert_eq!(s.comment.as_deref(), Some("ruft Eltern an"));
        // Leeren -> NULL.
        let s = update_student_comment_impl(&mut conn, 1, Some("   ".to_string())).unwrap();
        assert_eq!(s.comment, None);
        let s = update_student_comment_impl(&mut conn, 1, None).unwrap();
        assert_eq!(s.comment, None);
        // Zu lang (> MAX_COMMENT_LEN) -> Fehler.
        let too_long = "x".repeat(MAX_COMMENT_LEN + 1);
        assert!(update_student_comment_impl(&mut conn, 1, Some(too_long)).is_err());
        // Genau MAX_COMMENT_LEN ist ok.
        let max = "x".repeat(MAX_COMMENT_LEN);
        assert!(update_student_comment_impl(&mut conn, 1, Some(max)).is_ok());
        // Unbekannter Schüler -> Fehler.
        assert!(update_student_comment_impl(&mut conn, 999, Some("x".to_string())).is_err());
    }

    #[test]
    fn overview_and_score_deliver_comment_fields() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        set_grade_note_impl(&mut conn, 1, 1, Some("Noten-Kommentar".to_string())).unwrap();
        update_student_comment_impl(&mut conn, 1, Some("Schüler-Kommentar".to_string())).unwrap();

        // Raster: Zelle trägt value + note, Zeile trägt den Schüler-Kommentar.
        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        let row = overview.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(row.comment.as_deref(), Some("Schüler-Kommentar"));
        let cell = row.values[0].as_ref().unwrap();
        assert_eq!(cell.value, 1.0);
        assert_eq!(cell.note.as_deref(), Some("Noten-Kommentar"));
        let row2 = overview.rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(row2.values[0].as_ref().unwrap().note, None);

        // Score-Seite: Schüler-Kommentar im Kopf, Noten-Kommentar je Leistung.
        let score = student_score_overview_impl(&conn, 1, 1).unwrap();
        assert_eq!(score.student_comment.as_deref(), Some("Schüler-Kommentar"));
        assert_eq!(score.subject_name, "Mathe");
        assert_eq!(score.subject_id, 1);
        let exam = score.exams.iter().find(|e| e.exam_id == 1).unwrap();
        assert_eq!(exam.value, Some(1.0));
        assert_eq!(exam.note.as_deref(), Some("Noten-Kommentar"));
    }

    #[test]
    fn class_score_overview_matches_student_score_and_class_overview() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        set_grade_note_impl(&mut conn, 1, 1, Some("Noten-Kommentar".to_string())).unwrap();
        update_student_comment_impl(&mut conn, 1, Some("Schüler-Kommentar".to_string())).unwrap();
        // Einzelnote in Mathe (Gewicht 1) — Klassen- und Einzelnoten gemischt in einer Klasse.
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 2, NULL, 3.0, '2024-03-01', 1.0, 'muendlich')",
            [],
        )
        .unwrap();

        // Unbekannte Klasse -> Klartext-Fehler (Validierung wie überall).
        assert!(class_score_overview_impl(&conn, 999).is_err());

        let score = class_score_overview_impl(&conn, 1).unwrap();
        assert_eq!(score.class_id, 1);
        assert_eq!(score.class_name, "10a");
        assert!(!score.archived);
        assert_eq!(score.scheme.kind, SchemeKind::Grade);
        // Eine Klasse = ein Fach: Fach inkl. Farben im Kopf, keine Fach-Sektionen.
        assert_eq!(score.subject_id, 1);
        assert_eq!(score.subject_name, "Mathe");
        assert_eq!(score.subject_color, "#6b7280"); // DEFAULT aus Migration 0010
        assert_eq!(score.class_color, None);

        // Schüler: Nachname aufsteigend (fest), Kommentar mitgeliefert.
        let names: Vec<&str> = score
            .students
            .iter()
            .map(|s| s.last_name.as_str())
            .collect();
        assert_eq!(names, ["Hopper", "Lovelace", "Turing"]);
        let ada = score.students.iter().find(|s| s.student_id == 1).unwrap();
        assert_eq!(ada.comment.as_deref(), Some("Schüler-Kommentar"));

        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();

        for (i, student) in score.students.iter().enumerate() {
            // Endnote == Schüler-Score-Seite (gleiche Backend-Berechnung).
            let student_score =
                student_score_overview_impl(&conn, 1, student.student_id).unwrap();
            let expected = student_score.average;
            let actual = student.overall_average;
            assert_eq!(
                actual.is_some(),
                expected.is_some(),
                "Klasse 1 Schüler {}",
                student.student_id
            );
            if let (Some(a), Some(e)) = (actual, expected) {
                assert!((a - e).abs() < 1e-12);
            }
            // Matrix-Zelle == Raster-Zelle der Klassen-Übersicht (Wert + Kommentar).
            if let Some(col) = score.columns.first() {
                let ov_col = overview
                    .columns
                    .iter()
                    .position(|c| c.exam_id == col.exam_id)
                    .unwrap();
                let ov_row = overview
                    .rows
                    .iter()
                    .find(|r| r.student_id == student.student_id)
                    .unwrap();
                let cell = &score.matrix[i][0];
                let ov_cell = &ov_row.values[ov_col];
                assert_eq!(
                    cell.as_ref().and_then(|c| c.value),
                    ov_cell.as_ref().map(|c| c.value)
                );
                assert_eq!(
                    cell.as_ref().and_then(|c| c.note.as_deref()),
                    ov_cell.as_ref().and_then(|c| c.note.as_deref())
                );
            }
        }

        // Gesamtkachel == Schüler-Zeile der Klassen-Übersicht (gleiche Backend-Berechnung).
        for student in &score.students {
            let ov_row = overview
                .rows
                .iter()
                .find(|r| r.student_id == student.student_id)
                .unwrap();
            assert_eq!(student.overall_average.is_some(), ov_row.average.is_some());
            if let (Some(a), Some(e)) = (student.overall_average, ov_row.average) {
                assert!((a - e).abs() < 1e-12);
            }
        }

        // Konkrete Werte: Ada 1,0 (40/40, Gewicht 1); Alan (4,0 + Einzelnote 3,0)/2 = 3,5.
        let ada = score.students.iter().find(|s| s.student_id == 1).unwrap();
        assert!((ada.overall_average.unwrap() - 1.0).abs() < 1e-12);
        let alan = score.students.iter().find(|s| s.student_id == 2).unwrap();
        assert!((alan.overall_average.unwrap() - 3.5).abs() < 1e-12);
        let grace = score.students.iter().find(|s| s.student_id == 3).unwrap();
        assert_eq!(grace.overall_average, None);

        // Matrix: eine Spalte (KA 1, Punkte-Modus, Nenner 40).
        assert_eq!(score.columns.len(), 1);
        assert_eq!(score.columns[0].exam_id, 1);
        assert_eq!(score.columns[0].input_mode, InputMode::Points);
        assert_eq!(score.columns[0].points_denominator, Some(40.0));
        // weight_percent: Klassen-Gesamtgewicht = KA 1,0 + Einzelnote 1,0 = 2,0.
        assert!((score.columns[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        let ada_row = &score.matrix[score
            .students
            .iter()
            .position(|s| s.student_id == 1)
            .unwrap()];
        let ada_cell = ada_row[0].as_ref().unwrap();
        assert_eq!(ada_cell.value, Some(1.0));
        assert_eq!(ada_cell.sum_points, Some(40.0));
        assert_eq!(ada_cell.percent, Some(100.0));
        assert_eq!(ada_cell.note.as_deref(), Some("Noten-Kommentar"));
        let alan_row = &score.matrix[score
            .students
            .iter()
            .position(|s| s.student_id == 2)
            .unwrap()];
        let alan_cell = alan_row[0].as_ref().unwrap();
        assert_eq!(alan_cell.value, Some(4.0));
        assert_eq!(alan_cell.sum_points, Some(15.0));
        assert!((alan_cell.percent.unwrap() - 37.5).abs() < 1e-12);
        let grace_row = &score.matrix[score
            .students
            .iter()
            .position(|s| s.student_id == 3)
            .unwrap()];
        let grace_cell = grace_row[0].as_ref().unwrap();
        assert_eq!(grace_cell.value, None);
        assert_eq!(grace_cell.sum_points, None);

        // Einzelnoten der Klasse mit Schülernamen (top-level, ohne Fach-Sektion).
        assert_eq!(score.individual_grades.len(), 1);
        let ig = &score.individual_grades[0];
        assert_eq!(ig.grade.student_id, 2);
        assert_eq!(ig.first_name, "Alan");
        assert_eq!(ig.last_name, "Turing");
        assert_eq!(ig.grade.value, 3.0);
        // weight_percent relativ zum Gesamtgewicht der Noten des Schülers (KA 1,0 + Einzelnote 1,0).
        assert!((ig.weight_percent.unwrap() - 0.5).abs() < 1e-12);
    }

    fn scalar_i64(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Erweitert die Seed-DB um eine Einzelnote (exam_id NULL, Schüler 1) und eine zweite
    /// Leistung (id 2) mit eigener Aufgabe, Punkten und Note (Schüler 2) — zum Prüfen,
    /// dass delete_exam nur die gewählte Leistung samt Abhängigkeiten entfernt.
    fn add_exam2_and_individual_grade(conn: &Connection) {
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, NULL, 2.5, '2024-03-01', 0.5, 'heft')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (2, 1, '2024-02-01', 'Test', 1.0, 10.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (3, 2, 1, 'A', 10.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points) VALUES (3, 2, 10.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 2, 2, 3.0, '2024-02-01')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn delete_exam_removes_exam_with_grades_tasks_and_points_atomically() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        add_exam2_and_individual_grade(&conn);
        // Ausgang: Leistung 1 hat 2 Aufgaben, 5 Punkte, 2 Noten (Ada, Alan); plus Einzelnote.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 2);
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            2
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            2
        );
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM task_points WHERE task_id IN (SELECT id FROM exam_tasks WHERE exam_id = 1)"
            ),
            5
        );

        delete_exam_tx(&mut conn, 1).unwrap();

        // Leistung 1 samt aller Abhängigkeiten ist weg — keine Waisen in grades/exam_tasks/task_points.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM task_points p WHERE NOT EXISTS (SELECT 1 FROM exam_tasks t WHERE t.id = p.task_id)"
            ),
            0
        );
        // Einzelnote (exam_id NULL) und die andere Leistung samt Daten sind unberührt.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id IS NULL"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE id = 2"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 2"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 2"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM task_points WHERE task_id = 3"),
            1
        );
        // Abgeleitete Berechnungen rechnen ohne die gelöschte Leistung:
        // Ada hat nur noch die Einzelnote (2,5 mit Gewichtung 0,5).
        let averages = query_student_averages(&conn, 1).unwrap();
        let ada = averages.iter().find(|a| a.student_id == 1).unwrap();
        assert_eq!(ada.average, Some(2.5));
        let alan = averages.iter().find(|a| a.student_id == 2).unwrap();
        assert_eq!(alan.average, Some(3.0));
    }

    #[test]
    fn delete_exam_cleans_children_even_without_foreign_keys_pragma() {
        // Ohne PRAGMA foreign_keys greifen ON DELETE CASCADE nicht — die expliziten
        // DELETEs in delete_exam_tx müssen trotzdem alle Abhängigkeiten entfernen.
        let mut conn = seeded_points_conn();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        add_exam2_and_individual_grade(&conn);

        delete_exam_tx(&mut conn, 1).unwrap();

        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            0
        );
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM task_points p WHERE NOT EXISTS (SELECT 1 FROM exam_tasks t WHERE t.id = p.task_id)"
            ),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id IS NULL"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 2"),
            1
        );
    }

    #[test]
    fn delete_exam_rejects_unknown_id_and_changes_nothing() {
        let mut conn = seeded_points_conn();
        let err = delete_exam_tx(&mut conn, 999).unwrap_err();
        assert!(
            err.contains("Keine Klassenarbeit mit der ID 999"),
            "unerwartete Meldung: {err}"
        );
        // Nichts wurde gelöscht.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 1);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks"), 2);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM task_points"), 5);
    }

    /// delete_subject: In-Use-Ablehnung läuft seit Migration 0011 ausschließlich über
    /// classes.subject_id (die Legacy-Prüfungen auf exams/grades.subject_id entfallen).
    #[test]
    fn delete_subject_is_blocked_only_while_a_class_uses_it() {
        let mut conn = seeded_points_conn();
        // Fach 1 wird von Klasse 1 verwendet -> Löschen blockiert.
        let err = delete_subject_impl(&mut conn, 1).unwrap_err();
        assert!(
            err.contains("1 Klasse verwendet dieses Fach"),
            "unerwartete Meldung: {err}"
        );
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM subjects"), 1);

        // Unbekanntes Fach -> Fehler.
        let err = delete_subject_impl(&mut conn, 999).unwrap_err();
        assert!(err.contains("Kein Fach mit der ID 999"), "Meldung: {err}");

        // Fach ohne Klasse (z. B. übrig geblieben) -> löschbar, auch wenn noch Leistungen
        // existieren, die keiner Klasse mit diesem Fach gehören (fach-los ab 0010/0011).
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Sport')", [])
            .unwrap();
        delete_subject_impl(&mut conn, 2).unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM subjects"), 1);
        // Leistungen/Noten der Klasse 1 bleiben unberührt.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 1);
    }

    /// B1: delete_class_impl löscht die Klasse ohne FK-Fehler, obwohl Zeiteinträge sie
    /// verknüpfen — die Einträge bleiben als Journal erhalten, class_id/exam_id werden NULL.
    #[test]
    fn delete_class_keeps_time_entries_and_nulls_references() {
        let mut conn = seeded_points_conn();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, subject_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1, 1), (2, '2024-01-11', 30, 6, 1, NULL, NULL)",
            [],
        )
        .unwrap();

        delete_class_impl(&mut conn, 1).unwrap();

        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM classes"), 0);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 0);
        // Zeiteinträge bleiben erhalten; class_id/exam_id sind NULL, subject_id unberührt.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM time_entries"), 2);
        let refs: (Option<i64>, Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT MAX(class_id), MAX(subject_id), MAX(exam_id) FROM time_entries",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(refs, (None, Some(1), None));
    }

    /// B1: gleicher Pfad ohne aktives PRAGMA foreign_keys — die expliziten UPDATEs in
    /// delete_class_impl stellen sicher, dass keine Verknüpfung hängen bleibt.
    #[test]
    fn delete_class_keeps_time_entries_even_without_foreign_keys_pragma() {
        let mut conn = seeded_points_conn();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1)",
            [],
        )
        .unwrap();

        delete_class_impl(&mut conn, 1).unwrap();

        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM time_entries"), 1);
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM time_entries WHERE class_id IS NULL AND exam_id IS NULL"
            ),
            1
        );
    }

    /// B1: delete_subject_impl erhält Zeiteinträge, die das Fach verknüpfen — subject_id
    /// wird NULL, kein FK-Fehler.
    #[test]
    fn delete_subject_keeps_time_entries_and_nulls_reference() {
        let mut conn = seeded_points_conn();
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Sport')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, subject_id)
             VALUES (1, '2024-01-10', 45, 1, 2)",
            [],
        )
        .unwrap();

        delete_subject_impl(&mut conn, 2).unwrap();

        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM subjects WHERE id = 2"),
            0
        );
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM time_entries"), 1);
        let subject_ref: Option<i64> = conn
            .query_row(
                "SELECT subject_id FROM time_entries WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subject_ref, None);
    }

    /// B1: delete_exam_tx erhält Zeiteinträge der Leistung — exam_id wird NULL,
    /// class_id-Verknüpfung bleibt unberührt.
    #[test]
    fn delete_exam_keeps_time_entries_and_nulls_exam_reference() {
        let mut conn = seeded_points_conn();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, exam_id)
             VALUES (1, '2024-01-10', 45, 4, 1, 1)",
            [],
        )
        .unwrap();

        delete_exam_tx(&mut conn, 1).unwrap();

        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 0);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM time_entries"), 1);
        let (exam_ref, class_ref): (Option<i64>, Option<i64>) = conn
            .query_row(
                "SELECT exam_id, class_id FROM time_entries WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(exam_ref, None);
        assert_eq!(class_ref, Some(1));
    }

    #[test]
    fn recompute_uses_task_max_sum_as_denominator_without_max_points() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        // Leistung mit Aufgabe (25 P), aber OHNE max_points: Nenner = Aufgaben-Summe 25.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (1, 1, 1, 'A', 25.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points) VALUES (1, 1, 20.0)",
            [],
        )
        .unwrap();

        recompute_all_exam_grades(&conn, 1).unwrap();
        // 20/25 = 80 % -> Note 2,0 (Schema "Noten (1-6)").
        assert_eq!(grade_value(&conn, 1, 1), Some(2.0));
    }

    #[test]
    fn update_exam_task_max_points_change_recomputes_grades() {
        let mut conn = seeded_points_conn();
        // Leistung ohne max_points: Nenner ist die Aufgaben-Summe (25 + 15 = 40).
        conn.execute("UPDATE exams SET max_points = NULL WHERE id = 1", [])
            .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Ada: vollständig, 40/40 = 100 % -> Note 1,0.
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Aufgabe 2 von 15 auf 40 Maximalpunkte hochsetzen (wie update_exam_task):
        // tasks_max_sum = 65 -> Ada 40/65 = 61,54 % -> Note 3,0 (Schwelle 3,0 ab > 57,5 %).
        let task = update_exam_task_tx(&mut conn, 2, Some("B".to_string()), 40.0).unwrap();
        assert_eq!(task.max_points, 40.0);
        assert_eq!(grade_value(&conn, 1, 1), Some(3.0));
        // Alan: 15/65 = 23,08 % -> Note 4,75 (Schwelle 4,75 ab > 22,5 %).
        assert_eq!(grade_value(&conn, 1, 2), Some(4.75));
    }

    #[test]
    fn update_exam_task_max_points_change_keeps_incomplete_grades_removed() {
        let mut conn = seeded_points_conn();
        // Leistung ohne max_points: Nenner ist die Aufgaben-Summe (25 + 15 = 40).
        conn.execute("UPDATE exams SET max_points = NULL WHERE id = 1", [])
            .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Grace: unvollständig (nur Aufgabe 1) -> keine Note.
        assert_eq!(grade_value(&conn, 1, 3), None);

        // Maximalpunktzahl einer Aufgabe ändern -> Recompute läuft, Grace bleibt ohne Note.
        update_exam_task_tx(&mut conn, 1, Some("A".to_string()), 30.0).unwrap();
        assert_eq!(grade_value(&conn, 1, 3), None);
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM grades WHERE exam_id = 1 AND student_id = 3"
            ),
            0
        );
    }

    /// Hilfsabfrage: (nr, title, max_points) einer Aufgabe.
    fn task_row(conn: &Connection, task_id: i64) -> (i64, Option<String>, f64) {
        conn.query_row(
            "SELECT nr, title, max_points FROM exam_tasks WHERE id = ?1",
            params![task_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    }

    #[test]
    fn add_exam_task_assigns_nr_server_side_sequentially() {
        let mut conn = seeded_points_conn();
        // Aufgaben entfernen, damit die Vergabe bei 1 starten kann.
        conn.execute("DELETE FROM task_points", []).unwrap();
        conn.execute("DELETE FROM exam_tasks", []).unwrap();

        // Erste Aufgabe erhält Nr 1, zweite Nr 2 — serverseitig in der Transaktion vergeben.
        let t1 = add_exam_task_tx(&mut conn, 1, Some("A".to_string()), 25.0).unwrap();
        assert_eq!(t1.nr, 1);
        let t2 = add_exam_task_tx(&mut conn, 1, Some("B".to_string()), 15.0).unwrap();
        assert_eq!(t2.nr, 2);
        let t3 = add_exam_task_tx(&mut conn, 1, None, 10.0).unwrap();
        assert_eq!(t3.nr, 3);
        assert_eq!(t3.title, None);
        assert_eq!(task_row(&conn, t1.id), (1, Some("A".to_string()), 25.0));
        assert_eq!(task_row(&conn, t3.id), (3, None, 10.0));

        // Lücke in der Nummerierung (z. B. nach manuellem Löschen) bleibt bestehen:
        // neue Nr = höchste vorhandene + 1, nicht lückenlos.
        conn.execute("DELETE FROM exam_tasks WHERE id = ?1", params![t2.id])
            .unwrap();
        let t4 = add_exam_task_tx(&mut conn, 1, None, 5.0).unwrap();
        assert_eq!(t4.nr, 4);
    }

    #[test]
    fn add_exam_task_rejects_unknown_exam_and_direct_mode() {
        let mut conn = seeded_points_conn();
        assert!(add_exam_task_tx(&mut conn, 999, None, 10.0).is_err());
        let mut direct = seeded_direct_conn();
        let err = add_exam_task_tx(&mut direct, 1, None, 10.0).unwrap_err();
        assert!(err.contains("direkte Leistungen"), "ungeprüfte Meldung: {err}");
    }

    #[test]
    fn bulk_add_exam_tasks_creates_all_with_sequential_nr_after_existing() {
        let mut conn = seeded_points_conn();
        // Ausgang: Aufgaben nr 1 ('A', 25) und nr 2 ('B', 15) existieren bereits.
        let tasks = vec![
            NewExamTask {
                title: Some("C".to_string()),
                max_points: 10.0,
            },
            NewExamTask {
                title: Some("   ".to_string()), // trimmt zu None
                max_points: 5.5,
            },
            NewExamTask {
                title: None,
                max_points: 20.0,
            },
        ];
        let created = add_exam_tasks_bulk_impl(&mut conn, 1, tasks).unwrap();
        assert_eq!(created.len(), 3);
        // Fortlaufend nach der höchsten bestehenden Nr: 3, 4, 5.
        assert_eq!(created[0].nr, 3);
        assert_eq!(created[1].nr, 4);
        assert_eq!(created[2].nr, 5);
        assert_eq!(created[0].title, Some("C".to_string()));
        assert_eq!(created[1].title, None);
        assert_eq!(created[1].max_points, 5.5);
        assert_eq!(created[2].title, None);
        // Persistiert mit korrekten Positionen.
        assert_eq!(task_row(&conn, created[0].id), (3, Some("C".to_string()), 10.0));
        assert_eq!(task_row(&conn, created[1].id), (4, None, 5.5));
        assert_eq!(task_row(&conn, created[2].id), (5, None, 20.0));
    }

    #[test]
    fn bulk_add_exam_tasks_rejects_empty_list_and_unknown_exam() {
        let mut conn = seeded_points_conn();
        assert!(add_exam_tasks_bulk_impl(&mut conn, 1, vec![]).is_err());
        let tasks = vec![NewExamTask {
            title: None,
            max_points: 10.0,
        }];
        assert!(add_exam_tasks_bulk_impl(&mut conn, 999, tasks).is_err());
        // Nichts geschrieben.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            2
        );
    }

    #[test]
    fn bulk_add_exam_tasks_invalid_max_points_aborts_without_writing() {
        let mut conn = seeded_points_conn();
        for bad in [0.0, -3.0, f64::NAN] {
            let tasks = vec![
                NewExamTask {
                    title: Some("ok".to_string()),
                    max_points: 10.0,
                },
                NewExamTask {
                    title: None,
                    max_points: bad,
                },
            ];
            assert!(
                add_exam_tasks_bulk_impl(&mut conn, 1, tasks).is_err(),
                "max_points {bad} muss abgelehnt werden"
            );
        }
        // All-or-nothing: trotz gültigem ersten Eintrag landet nichts in der DB.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            2
        );
    }

    #[test]
    fn reorder_exam_tasks_renumbers_1_to_n_in_given_order_and_keeps_everything_else() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Ausgang: Aufgabe 1 -> nr 1 ('A', 25), Aufgabe 2 -> nr 2 ('B', 15); 5 task_points; Ada Note 1,0.
        assert_eq!(task_row(&conn, 1), (1, Some("A".to_string()), 25.0));
        assert_eq!(task_row(&conn, 2), (2, Some("B".to_string()), 15.0));
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));

        // Tausch: [2, 1] -> Aufgabe 2 wird nr 1, Aufgabe 1 wird nr 2.
        reorder_exam_tasks_tx(&mut conn, 1, &[2, 1]).unwrap();
        assert_eq!(task_row(&conn, 1), (2, Some("A".to_string()), 25.0));
        assert_eq!(task_row(&conn, 2), (1, Some("B".to_string()), 15.0));

        // task_points bleiben vollständig erhalten (IDs stabil, Punkte unverändert).
        assert_eq!(
            scalar_i64(
                &conn,
                "SELECT COUNT(*) FROM task_points WHERE task_id IN (SELECT id FROM exam_tasks WHERE exam_id = 1)"
            ),
            5
        );
        let (sid, pts): (i64, f64) = conn
            .query_row(
                "SELECT student_id, points FROM task_points WHERE task_id = 2 ORDER BY student_id LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((sid, pts), (1, 15.0));

        // Noten sind reihenfolgeunabhängig -> unverändert (Recompute lief mit, Ergebnis identisch).
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
        assert_eq!(grade_value(&conn, 1, 3), None);

        // Nochmal zurücktauschen -> wieder 1..n in Originalreihenfolge.
        reorder_exam_tasks_tx(&mut conn, 1, &[1, 2]).unwrap();
        assert_eq!(task_row(&conn, 1).0, 1);
        assert_eq!(task_row(&conn, 2).0, 2);
    }

    #[test]
    fn reorder_exam_tasks_normalizes_gaps_to_1_to_n() {
        let mut conn = seeded_points_conn();
        // Lücken in der Nummerierung (Bestandsschutz ohne Reorder) — erst der Reorder normalisiert.
        conn.execute("UPDATE exam_tasks SET nr = 5 WHERE id = 1", [])
            .unwrap();
        conn.execute("UPDATE exam_tasks SET nr = 9 WHERE id = 2", [])
            .unwrap();
        reorder_exam_tasks_tx(&mut conn, 1, &[2, 1]).unwrap();
        assert_eq!(task_row(&conn, 2).0, 1);
        assert_eq!(task_row(&conn, 1).0, 2);
    }

    #[test]
    fn reorder_exam_tasks_rejects_incomplete_foreign_or_duplicate_lists_without_changes() {
        let mut conn = seeded_points_conn();
        let before = vec![task_row(&conn, 1), task_row(&conn, 2)];
        let points_before = scalar_i64(&conn, "SELECT COUNT(*) FROM task_points");

        let invalid: Vec<Vec<i64>> = vec![
            vec![1],          // fehlende ID
            vec![1, 2, 99],   // fremde ID
            vec![1, 1],       // Duplikat
            vec![2, 2],       // Duplikat
            vec![],           // leer, obwohl 2 Aufgaben existieren
            vec![1, 2, 2],    // Duplikat + Länge stimmt nicht
        ];
        for list in &invalid {
            let err = reorder_exam_tasks_tx(&mut conn, 1, list).unwrap_err();
            assert!(
                err.contains("genau alle Aufgaben"),
                "Liste {list:?} -> unerwartete Meldung: {err}"
            );
        }
        // Unbekannte Leistung wird abgelehnt.
        assert!(reorder_exam_tasks_tx(&mut conn, 999, &[1]).is_err());

        // DB unverändert (Rollback bzw. nie begonnen): Nr, Titel, Punkte wie zuvor.
        assert_eq!(vec![task_row(&conn, 1), task_row(&conn, 2)], before);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM task_points"), points_before);
        // Keine negativen Nummern hängengeblieben.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE nr < 1"),
            0
        );
    }

    #[test]
    fn reorder_exam_tasks_allows_empty_list_for_exam_without_tasks() {
        let mut conn = seeded_direct_conn();
        // Leistung ohne Aufgaben: leere Liste ist die exakte Menge -> OK, kein Fehler.
        reorder_exam_tasks_tx(&mut conn, 1, &[]).unwrap();
    }

    #[test]
    fn recompute_uses_class_scheme_points_kind() {
        // Klasse mit Punkte-Schema (aufrunden): 100-Punkte-Arbeit, 26,6 % -> 2 Punkte.
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, grading_scheme_id, subject_id) VALUES (1, 'K1', 3, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0, 100.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (1, 1, 1, 'A', 100.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points) VALUES (1, 1, 26.6)",
            [],
        )
        .unwrap();

        recompute_all_exam_grades(&conn, 1).unwrap();
        // Aufrunden (ceil): 26,6 % -> 27 % -> 2 Notenpunkte.
        assert_eq!(grade_value(&conn, 1, 1), Some(2.0));

        // Dasselbe Schema ohne Aufrunden (id 2): 26,6 % -> 1 Punkt.
        conn.execute("UPDATE classes SET grading_scheme_id = 2 WHERE id = 1", [])
            .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
    }

    #[test]
    fn class_scheme_impact_counts_out_of_range_grades() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        // Drei Noten im alten Schema (1-6, 0,25-Raster): 2,0 und 5,5 und 7,0 (7,0 per Hand eingetragen).
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 2.0, '2024-01-10'), (1, 1, 1, 5.5, '2024-01-11'),
                    (1, 1, NULL, 7.0, '2024-01-12')",
            [],
        )
        .unwrap();
        // Wechsel zu Punkte-Schema (0-15, ganze Schritte): 2,0 und 7,0 liegen auf dem Raster,
        // 5,5 nicht -> out_of_range = 1.
        let impact = class_scheme_impact_impl(&conn, 1, 2).unwrap();
        assert_eq!(impact.total_grades, 3);
        assert_eq!(impact.out_of_range, 1);
        // Schema mit kleinerem Bereich (1-6, Schritt 1): 7,0 liegt außerhalb des Bereichs,
        // 5,5 nicht auf dem Raster -> out_of_range = 2.
        conn.execute(
            "INSERT INTO grading_schemes (id, name, kind, min_value, max_value, step, rounding_mode)
             VALUES (9, 'Test 1-6 glatt', 'grade', 1.0, 6.0, 1.0, 'none')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent)
             VALUES (9, 1.0, 90.0), (9, 6.0, 0.0)",
            [],
        )
        .unwrap();
        let impact = class_scheme_impact_impl(&conn, 1, 9).unwrap();
        assert_eq!(impact.total_grades, 3);
        assert_eq!(impact.out_of_range, 2);
    }

    #[test]
    fn bulk_add_students_is_all_or_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();

        let students = vec![
            NewStudent {
                first_name: "Tim".into(),
                last_name: "Cook".into(),
            },
            NewStudent {
                first_name: "Sundar".into(),
                last_name: "Pijay".into(),
            },
            NewStudent {
                first_name: "Apple".into(),
                last_name: "von Nerd".into(),
            },
        ];
        let created = add_students_bulk_impl(&mut conn, 1, students).unwrap();
        assert_eq!(created.len(), 3);
        assert_eq!(created[2].last_name, "von Nerd");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM students WHERE class_id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 3);

        // Ein ungültiger Eintrag (leer) -> Fehler, und KEINER der neuen Schüler landet in der DB.
        let mixed = vec![
            NewStudent {
                first_name: "Ada".into(),
                last_name: "Lovelace".into(),
            },
            NewStudent {
                first_name: "   ".into(),
                last_name: "X".into(),
            },
        ];
        assert!(add_students_bulk_impl(&mut conn, 1, mixed).is_err());
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM students WHERE class_id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 3);

        // Leere Liste und unbekannte Klasse werden abgelehnt.
        assert!(add_students_bulk_impl(&mut conn, 1, vec![]).is_err());
        assert!(
            add_students_bulk_impl(
                &mut conn,
                99,
                vec![NewStudent {
                    first_name: "A".into(),
                    last_name: "B".into()
                }],
            )
            .is_err()
        );
    }

    /// Hilfs-DB: Klasse 1, Fach 1, Schüler 1 (Ada). Zwei Klassenarbeiten mit
    /// Gewichtung 2 (Noten 2,0 und 4,0) und zwei Einzelnoten mit Gewichtung 1
    /// (Noten 3,0 und 5,0) — das manuelle Verifikationsbeispiel.
    fn seeded_weighting_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 2.0), (2, 1, '2024-02-10', 'Test', 2.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10'), (2, 1, 1, 2, 4.0, '2024-02-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (3, 1, 1, NULL, 3.0, '2024-03-01', 1.0, 'muendlich'),
                    (4, 1, 1, NULL, 5.0, '2024-03-02', 1.0, 'heft')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn endnote_scenario_two_exams_weight_2_two_individual_weight_1() {
        // Manuelles Verifikationsbeispiel:
        // 2 KA-Noten (2,0 und 4,0) mit Gewicht 2, 2 Einzelnoten (3,0 und 5,0) mit Gewicht 1.
        // Endnote = (2*2 + 4*2 + 3*1 + 5*1) / (2+2+1+1) = 20/6 ≈ 3,333 (Anzeige: 3,3).
        let conn = seeded_weighting_conn();
        let averages = query_student_averages(&conn, 1).unwrap();
        assert_eq!(averages.len(), 1);
        let avg = averages[0].average.unwrap();
        assert!((avg - 20.0 / 6.0).abs() < 1e-12, "Endnote {avg} != 20/6");

        // Gleiche Endnote über die Klassen-Übersicht (Backend-Berechnung).
        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        let row_avg = overview.rows[0].average.unwrap();
        assert!((row_avg - 20.0 / 6.0).abs() < 1e-12);
        // Klassenschnitt über alle Noten inkl. Einzelnoten: ebenfalls 20/6.
        let class_avg = overview.class_average.unwrap();
        assert!((class_avg - 20.0 / 6.0).abs() < 1e-12);

        // Prozentwirkung der BESTENDEHENDEN Noten (replace_weight = bisherige Gewichtung):
        // KA mit Gewicht 2 -> 2/6 = 33 %, Einzelnote mit Gewicht 1 -> 1/6 = 17 %.
        let ka_share = weight_percent_impl(&conn, 1, 2.0, Some(1), Some(2.0))
            .unwrap()
            .unwrap();
        assert!((ka_share - 2.0 / 6.0).abs() < 1e-12);
        let ind_share = weight_percent_impl(&conn, 1, 1.0, Some(1), Some(1.0))
            .unwrap()
            .unwrap();
        assert!((ind_share - 1.0 / 6.0).abs() < 1e-12);
        // Potenzielle NEUE Einzelnote mit Gewicht 1: 1 / (6 + 1) = 1/7.
        let new_share = weight_percent_impl(&conn, 1, 1.0, Some(1), None)
            .unwrap()
            .unwrap();
        assert!((new_share - 1.0 / 7.0).abs() < 1e-12);
        // Klassenweite Prozentwirkung je Leistungsspalte (Fach gesamt: 2+2+1+1 = 6).
        for col in &overview.columns {
            let p = col.weight_percent.unwrap();
            assert!((p - 2.0 / 6.0).abs() < 1e-12);
        }

        // Gewicht nachträglich ändern: KA 1 von 2 auf 1 ->
        // Endnote = (2*1 + 4*2 + 3*1 + 5*1) / (1+2+1+1) = 18/5 = 3,6 (Anzeige: 3,6).
        conn.execute("UPDATE exams SET weighting = 1.0 WHERE id = 1", [])
            .unwrap();
        let averages = query_student_averages(&conn, 1).unwrap();
        let avg = averages[0].average.unwrap();
        assert!(
            (avg - 3.6).abs() < 1e-12,
            "Endnote nach Änderung {avg} != 3,6"
        );
        // Neue Prozentwirkung der KA 1 nach Änderung (bisherige Gewichtung 1 ersetzt sich selbst):
        // Gesamtgewicht des Schülers im Fach ist jetzt 1+2+1+1 = 5 -> 1/5 = 20 %.
        let ka1_share = weight_percent_impl(&conn, 1, 1.0, Some(1), Some(1.0))
            .unwrap()
            .unwrap();
        assert!((ka1_share - 0.2).abs() < 1e-12);
    }

    #[test]
    fn weight_percent_without_student_uses_class_wide_subject_total() {
        let conn = seeded_weighting_conn();
        // Ohne Schülerbezug: Gesamtgewicht des Fachs in der Klasse = 2+2 (KA) + 1+1 (Einzel) = 6.
        // Eine neue Leistung mit Gewicht 3 -> 3 / (6 + 3) = 1/3.
        let share = weight_percent_impl(&conn, 1, 3.0, None, None)
            .unwrap()
            .unwrap();
        assert!((share - 1.0 / 3.0).abs() < 1e-12);
        // Bestehende KA mit Gewicht 2 ersetzt sich selbst: 2/6.
        let existing = weight_percent_impl(&conn, 1, 2.0, None, Some(2.0))
            .unwrap()
            .unwrap();
        assert!((existing - 2.0 / 6.0).abs() < 1e-12);
        // Ungültige Gewichtung wird abgelehnt.
        assert!(weight_percent_impl(&conn, 1, 0.0, None, None).is_err());
        assert!(weight_percent_impl(&conn, 1, -1.0, Some(1), None).is_err());
    }

    /// Frische DB mit Klasse 10a (Fach Mathe, Default-Schema „Noten (1-6)“), drei Schülern
    /// und einer Durchschnittsleistung (input_mode 'average', weighting 2.0).
    fn seeded_average_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 1, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (1, 1, '2024-09-15', 'Mündlich', 2.0, 'average')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn average_exam_overview_aggregates_live_unrounded() {
        let mut conn = seeded_average_conn();
        // Ada: 2,0 + 2,0 + 3,0 -> Rohwert 2,333.. (ungerundet, keine 0,25-Rundung mehr).
        add_grade_impl(&mut conn, 1, 1, 2.0, "2024-09-20".into(), None).unwrap();
        add_grade_impl(&mut conn, 1, 1, 2.0, "2024-10-04".into(), Some("ok".into())).unwrap();
        add_grade_impl(&mut conn, 1, 1, 3.0, "2024-10-18".into(), None).unwrap();
        // Alan: 2,0 + 2,5 -> exakt 2,25.
        add_grade_impl(&mut conn, 1, 2, 2.0, "2024-09-20".into(), None).unwrap();
        add_grade_impl(&mut conn, 1, 2, 2.5, "2024-10-04".into(), None).unwrap();
        // Grace: keine Einzelnote.

        let rows = list_exam_overview_impl(&conn, 1).unwrap();
        assert_eq!(rows.len(), 3);
        let ada = rows.iter().find(|r| r.student_id == 1).unwrap();
        assert!((ada.value.unwrap() - 7.0 / 3.0).abs() < 1e-12);
        let avg = ada.average.unwrap();
        assert!((avg.raw - 7.0 / 3.0).abs() < 1e-12);
        assert_eq!(avg.n_grades, 3);
        let alan = rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(alan.value, Some(2.25));
        assert_eq!(alan.average.unwrap().n_grades, 2);
        // Grace: Zelle bleibt leer (NULL), average None.
        let grace = rows.iter().find(|r| r.student_id == 3).unwrap();
        assert_eq!(grace.value, None);
        assert!(grace.average.is_none());

        // list_exam_grades liefert die einzelnen Einzelnoten.
        let entries = {
            let mut stmt = conn
                .prepare(&format!("SELECT {GRADE_COLUMNS} FROM grades WHERE exam_id = 1 ORDER BY date, id"))
                .unwrap();
            stmt.query_map([], map_grade)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(entries.len(), 5);
        assert!(entries.iter().all(|g| g.exam_id == Some(1) && g.class_id == 1));
    }

    #[test]
    fn average_flows_once_with_exam_weighting_into_class_overview() {
        let mut conn = seeded_average_conn();
        // Zweite Leistung (direct, Gewichtung 2.0) mit Note 4,0 für Ada.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (2, 1, '2024-01-10', 'Test', 2.0, 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 2, 4.0, '2024-01-10')",
            [],
        )
        .unwrap();
        add_grade_impl(&mut conn, 1, 1, 2.0, "2024-09-20".into(), None).unwrap();
        add_grade_impl(&mut conn, 1, 1, 2.0, "2024-10-04".into(), None).unwrap();
        add_grade_impl(&mut conn, 1, 1, 3.0, "2024-10-18".into(), None).unwrap();

        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        // Spalte 1 = Durchschnittsleistung: Zelle = ungerundeter Durchschnitt 2,333.. mit Details.
        let col = overview.columns.iter().find(|c| c.exam_id == 1).unwrap();
        assert_eq!(col.input_mode, InputMode::Average);
        let ada = overview.rows.iter().find(|r| r.student_id == 1).unwrap();
        let avg_idx = overview.columns.iter().position(|c| c.exam_id == 1).unwrap();
        let cell = ada.values[avg_idx].as_ref().unwrap();
        assert!((cell.value - 7.0 / 3.0).abs() < 1e-12);
        let summary = cell.average.unwrap();
        assert!((summary.raw - 7.0 / 3.0).abs() < 1e-12);
        assert_eq!(summary.n_grades, 3);
        // Gewichteter Schnitt: (2,333..*2 + 4,0*2) / 4 = 19/6 — die Durchschnittsnote zählt
        // genau EINMAL mit der Gewichtung der Leistung, egal wie viele Einzelnoten.
        assert!((ada.average.unwrap() - 19.0 / 6.0).abs() < 1e-12);
        // Grace ohne Noten: average None, Zelle None.
        let grace = overview.rows.iter().find(|r| r.student_id == 3).unwrap();
        assert_eq!(grace.average, None);
        assert!(grace.values.iter().all(|v| v.is_none()));

        // Stabilität: vierte Einzelnote (3,0) ändert den Durchschnitt auf exakt 2,5,
        // das Gewicht in der Endnote bleibt aber 2,0 (nicht 4 Zeilen à 2,0).
        add_grade_impl(&mut conn, 1, 1, 3.0, "2024-11-01".into(), None).unwrap();
        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        let ada = overview.rows.iter().find(|r| r.student_id == 1).unwrap();
        let avg_idx = overview.columns.iter().position(|c| c.exam_id == 1).unwrap();
        let cell = ada.values[avg_idx].as_ref().unwrap();
        assert_eq!(cell.value, 2.5);
        assert_eq!(cell.average.unwrap().n_grades, 4);
        assert_eq!(ada.average, Some((2.5 * 2.0 + 4.0 * 2.0) / 4.0));
    }

    #[test]
    fn add_grade_rejects_non_average_exam_off_grid_and_foreign_student() {
        let mut conn = seeded_average_conn();
        // Fremde Klasse/Schüler.
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (2, '11b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (9, 2, 'X', 'Y')",
            [],
        )
        .unwrap();
        // Andere Modi: 'direct'-Leistung ablehnen.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, input_mode) VALUES (2, 1, '2024-01-10', 'Test', 'direct')",
            [],
        )
        .unwrap();
        assert!(add_grade_impl(&mut conn, 2, 1, 2.0, "2024-01-10".into(), None).is_err());
        // 'points'-Leistung ablehnen.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, input_mode) VALUES (3, 1, '2024-01-11', 'Klausur', 'points')",
            [],
        )
        .unwrap();
        assert!(add_grade_impl(&mut conn, 3, 1, 2.0, "2024-01-11".into(), None).is_err());
        // Nicht auf dem 0,25-Raster / außerhalb der Skala.
        assert!(add_grade_impl(&mut conn, 1, 1, 2.3, "2024-09-20".into(), None).is_err());
        assert!(add_grade_impl(&mut conn, 1, 1, 6.5, "2024-09-20".into(), None).is_err());
        // Ungültiges Datum.
        assert!(add_grade_impl(&mut conn, 1, 1, 2.0, "20.09.2024".into(), None).is_err());
        // Schüler einer anderen Klasse.
        assert!(add_grade_impl(&mut conn, 1, 9, 2.0, "2024-09-20".into(), None).is_err());
        // Unbekannte Leistung/Schüler.
        assert!(add_grade_impl(&mut conn, 99, 1, 2.0, "2024-09-20".into(), None).is_err());
        assert!(add_grade_impl(&mut conn, 1, 99, 2.0, "2024-09-20".into(), None).is_err());
        // OK: gültiger Wert landet in grades mit exam_id = Container.
        let g = add_grade_impl(&mut conn, 1, 1, 2.25, "2024-09-20".into(), Some("s. Tafel".into()))
            .unwrap();
        assert_eq!(g.exam_id, Some(1));
        assert_eq!(g.value, 2.25);
        assert_eq!(g.note.as_deref(), Some("s. Tafel"));
        assert_eq!(g.class_id, 1);
    }

    #[test]
    fn update_grade_changes_only_value_of_average_single_grade() {
        let mut conn = seeded_average_conn();
        // Freie Einzelnote (exam_id NULL) und direct-Exam-Note: update_grade lehnt ab.
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, 1, NULL, 3.0, '2024-03-01', 1.0, 'muendlich')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, input_mode) VALUES (2, 1, '2024-01-10', 'Test', 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (2, 1, 1, 2, 4.0, '2024-01-10')",
            [],
        )
        .unwrap();
        assert!(update_grade_impl(&mut conn, 1, 2.0).unwrap_err().contains("update_individual_grade"));
        assert!(update_grade_impl(&mut conn, 2, 2.0).is_err());
        assert!(update_grade_impl(&mut conn, 99, 2.0).is_err());
        // Wert außerhalb des Schema-Rasters wird abgelehnt.
        let g = add_grade_impl(&mut conn, 1, 1, 2.0, "2024-09-20".into(), Some("s. Tafel".into()))
            .unwrap();
        assert!(update_grade_impl(&mut conn, g.id, 2.3).is_err());
        // OK: nur der Wert ändert sich, Datum/Notiz bleiben stehen.
        let updated = update_grade_impl(&mut conn, g.id, 3.5).unwrap();
        assert_eq!(updated.value, 3.5);
        assert_eq!(updated.date, "2024-09-20");
        assert_eq!(updated.note.as_deref(), Some("s. Tafel"));
        // Der Durchschnitt der Leistung folgt dem neuen Wert live.
        let rows = list_exam_overview_impl(&conn, 1).unwrap();
        let ada = rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(ada.value, Some(3.5));
        assert_eq!(ada.average.unwrap().n_grades, 1);
    }

    #[test]
    fn delete_grade_only_for_average_container_and_exam_delete_cascades() {
        let mut conn = seeded_average_conn();
        // Freie Einzelnote (exam_id NULL) und direct-Exam-Note: delete_grade lehnt ab.
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, 1, NULL, 3.0, '2024-03-01', 1.0, 'muendlich')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, input_mode) VALUES (2, 1, '2024-01-10', 'Test', 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (2, 1, 1, 2, 4.0, '2024-01-10')",
            [],
        )
        .unwrap();
        assert!(delete_grade_impl(&mut conn, 1).unwrap_err().contains("delete_individual_grade"));
        assert!(delete_grade_impl(&mut conn, 2).is_err());
        assert!(delete_grade_impl(&mut conn, 99).is_err());

        // Average-Einzelnoten: löschbar.
        let g1 = add_grade_impl(&mut conn, 1, 1, 2.0, "2024-09-20".into(), None).unwrap();
        let g2 = add_grade_impl(&mut conn, 1, 1, 3.0, "2024-10-04".into(), None).unwrap();
        delete_grade_impl(&mut conn, g1.id).unwrap();
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            1
        );
        let rows = list_exam_overview_impl(&conn, 1).unwrap();
        let ada = rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(ada.value, Some(3.0));
        assert_eq!(ada.average.unwrap().n_grades, 1);

        // delete_exam löscht die verknüpften Einzelnoten mit (explizites DELETE + CASCADE).
        delete_exam_tx(&mut conn, 1).unwrap();
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            0
        );
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE id = 1"), 0);
        // Andere Noten bleiben: freie Einzelnote und direct-Note existieren weiter.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM grades"), 2);
        let _ = g2;
    }

    #[test]
    fn set_grade_rejects_average_exam() {
        let mut conn = seeded_average_conn();
        let err = set_grade_impl(&mut conn, 1, 1, 2.0, None).unwrap_err();
        assert!(err.contains("Note direkt"));
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            0
        );
    }

    #[test]
    fn delete_exam_grade_only_for_direct_exam_and_missing_grade_errors() {
        let mut conn = seeded_direct_conn();
        // Unbekannte Leistung / unbekannter Schüler.
        assert!(delete_exam_grade_impl(&mut conn, 99, 1).unwrap_err().contains("Klassenarbeit"));
        assert!(delete_exam_grade_impl(&mut conn, 1, 99).unwrap_err().contains("Schüler"));
        // Ohne vorhandene Note: Fehler, nichts wird angelegt.
        assert!(delete_exam_grade_impl(&mut conn, 1, 1)
            .unwrap_err()
            .contains("keine Note"));
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM grades"), 0);

        // Direkte Note setzen, dann löschen — Zeile ist weg, Schüler-Schnitt fällt auf NULL.
        set_grade_impl(&mut conn, 1, 1, 2.0, Some("Kommentar".to_string())).unwrap();
        delete_exam_grade_impl(&mut conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), None);
        let avgs = query_student_averages(&conn, 1).unwrap();
        let ada = avgs.iter().find(|a| a.student_id == 1).unwrap();
        assert_eq!(ada.average, None);

        // Nochmaliges Löschen: wieder Fehler.
        assert!(delete_exam_grade_impl(&mut conn, 1, 1).is_err());

        // Average-Leistung: delete_exam_grade lehnt ab (dort greift delete_grade).
        let mut avg_conn = seeded_average_conn();
        let g = add_grade_impl(&mut avg_conn, 1, 1, 3.0, "2024-09-20".into(), None).unwrap();
        assert!(delete_exam_grade_impl(&mut avg_conn, 1, 1).is_err());
        assert_eq!(
            scalar_i64(&avg_conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"),
            1
        );
        let _ = g;
    }

    #[test]
    fn class_weight_total_sums_exam_and_individual_weights() {
        let conn = seeded_weighting_conn();
        // 2 KA mit Gewicht 2 + 2 Einzelnoten mit Gewicht 1 = 6.
        assert_eq!(class_weight_total(&conn, 1).unwrap(), 6.0);
        // Klasse ohne Noten: 0.
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (2, '11b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (2, 2, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        assert_eq!(class_weight_total(&conn, 2).unwrap(), 0.0);
        // Schüler ohne Noten in der Klasse: 0 -> weight_percent liefert Some(1,0) (0 + neue Gewichtung).
        assert_eq!(student_class_weight_total(&conn, 2, 2).unwrap(), 0.0);
        assert_eq!(
            weight_percent_impl(&conn, 2, 1.0, Some(2), None).unwrap(),
            Some(1.0)
        );
    }

    #[test]
    fn student_notes_with_weights_weights_each_grade_exactly_once() {
        let conn = seeded_weighting_conn();
        let mut pairs = student_notes_with_weights(&conn, 1, 1).unwrap();
        pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        // KA-Noten mit exams.weighting (2), Einzelnoten mit grades.weighting (1) —
        // die grades.weighting-Spalte der KA-Zeilen (Default 1) darf NICHT zusätzlich zählen.
        assert_eq!(pairs, vec![(2.0, 2.0), (3.0, 1.0), (4.0, 2.0), (5.0, 1.0)]);
    }

    #[test]
    fn class_overview_row_average_null_without_grades() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 2.0)",
            [],
        )
        .unwrap();
        // Nur Ada hat eine Note (2,0); Alan keine.
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        assert_eq!(overview.rows.len(), 2);
        let ada = overview.rows.iter().find(|r| r.student_id == 1).unwrap();
        let alan = overview.rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(ada.average, Some(2.0));
        assert_eq!(alan.average, None);
        assert_eq!(overview.class_average, Some(2.0));
        // Spalte: Prozentwirkung 2 / 2 = 100 % (einzige Note im Fach).
        assert_eq!(overview.columns[0].weight_percent, Some(1.0));
    }

    #[test]
    fn class_overview_excluded_exam_ids_remove_exam_from_averages_only() {
        // Seed: 2 KA (Gewicht je 2) mit Noten 2,0 / 4,0 + 2 Einzelnoten (Gewicht je 1)
        // mit 3,0 / 5,0. Baseline: Schnitt = 20/6, Gesamtgewicht = 6, jede Spalte 2/6.
        let conn = seeded_weighting_conn();
        let baseline = class_overview_impl_excluded(&conn, 1, None).unwrap();
        assert!((baseline.rows[0].average.unwrap() - 20.0 / 6.0).abs() < 1e-12);

        // Szenario: Leistung 1 deaktiviert.
        let overview = class_overview_impl_excluded(&conn, 1, Some(&[1])).unwrap();
        // Spalten bleiben vollständig mitgeliefert (Anzeige + Kennzeichnung im Frontend).
        assert_eq!(overview.columns.len(), 2);
        // Deaktivierte Spalte: keine Prozentwirkung; verbleibende Spalte neu gerechnet
        // gegen Gesamtgewicht ohne die deaktivierte Leistung (2 + 1 + 1 = 4).
        assert_eq!(overview.columns[0].exam_id, 1);
        assert_eq!(overview.columns[0].weight_percent, None);
        assert_eq!(overview.columns[1].exam_id, 2);
        assert!((overview.columns[1].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        // Zellenwerte der deaktivierten Spalte bleiben sichtbar, Einzelnoten unberührt.
        assert!(overview.rows[0].values[0].is_some());
        assert!((overview.rows[0].values[0].as_ref().unwrap().value - 2.0).abs() < 1e-12);
        assert_eq!(overview.rows[0].individual_grades.len(), 2);
        // Schüler-Schnitt ohne KA 1, aber MIT Einzelnoten: (4*2 + 3*1 + 5*1) / 4 = 4,0.
        assert!((overview.rows[0].average.unwrap() - 4.0).abs() < 1e-12);
        // Klassenschnitt ebenfalls ohne die deaktivierte Leistung.
        assert!((overview.class_average.unwrap() - 4.0).abs() < 1e-12);
        // Gespeicherte Daten bleiben unverändert (read-only Szenario).
        let grade_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM grades WHERE class_id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(grade_count, 4);
        let w: f64 = conn
            .query_row("SELECT weighting FROM exams WHERE id = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(w, 2.0);
    }

    #[test]
    fn class_overview_excluded_all_exams_keeps_individual_grades() {
        let conn = seeded_weighting_conn();
        // Beide Leistungen deaktiviert: Gesamtgewicht = nur Einzelnoten (1 + 1 = 2).
        let overview = class_overview_impl_excluded(&conn, 1, Some(&[1, 2])).unwrap();
        assert!(overview.columns.iter().all(|c| c.weight_percent.is_none()));
        // Schnitt nur aus Einzelnoten: (3 + 5) / 2 = 4,0; Zellen bleiben sichtbar.
        assert!((overview.rows[0].average.unwrap() - 4.0).abs() < 1e-12);
        assert!((overview.class_average.unwrap() - 4.0).abs() < 1e-12);
        assert!(overview.rows[0].values.iter().all(|v| v.is_some()));
        assert_eq!(overview.rows[0].individual_grades.len(), 2);
    }

    #[test]
    fn class_overview_excluded_foreign_ids_are_ignored_deterministically() {
        let conn = seeded_weighting_conn();
        // Fremde Leistung einer anderen Klasse (ID 10) + unbekannte ID 999.
        conn.execute("INSERT INTO subjects (id, name) VALUES (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (2, '11b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (10, 2, '2024-01-15', 'Klausur', 3.0)",
            [],
        )
        .unwrap();

        let baseline = class_overview_impl_excluded(&conn, 1, None).unwrap();
        let empty = class_overview_impl_excluded(&conn, 1, Some(&[])).unwrap();
        let foreign = class_overview_impl_excluded(&conn, 1, Some(&[10, 999])).unwrap();
        // Fremde/unbekannte IDs wirken nicht: identisches Ergebnis wie ohne Ausschluss.
        for other in [&empty, &foreign] {
            assert_eq!(baseline.rows[0].average, other.rows[0].average);
            assert_eq!(baseline.class_average, other.class_average);
            assert_eq!(baseline.columns.len(), other.columns.len());
            for (a, b) in baseline.columns.iter().zip(&other.columns) {
                assert_eq!(a.weight_percent, b.weight_percent);
                assert!(a.weight_percent.is_some());
            }
        }
        // Konkret: Gesamtgewicht 6, jede Spalte 2/6, Schnitt 20/6.
        assert!((baseline.rows[0].average.unwrap() - 20.0 / 6.0).abs() < 1e-12);
        for col in &baseline.columns {
            assert!((col.weight_percent.unwrap() - 2.0 / 6.0).abs() < 1e-12);
        }
    }

    /// Hilfs-DB für die Halbjahres-Tests (Grenze 01-31): Klasse 1 '10a', Schüler 1 (Ada)
    /// und 2 (Alan, ohne Noten). Leistungen: 1 (2024-01-10, HJ1), 2 (2024-04-10, HJ2),
    /// Gewicht je 1. Noten von Ada: KA 1 = 1,0, KA 2 = 4,0, Einzelnoten 3 (2024-01-20, HJ1,
    /// 2,0) und 4 (2024-05-01, HJ2, 5,0), Gewicht je 1.
    fn seeded_terms_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0), (2, 1, '2024-04-10', 'Test', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1.0, '2024-01-10'), (2, 1, 1, 2, 4.0, '2024-04-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (3, 1, 1, NULL, 2.0, '2024-01-20', 1.0, 'muendlich'),
                    (4, 1, 1, NULL, 5.0, '2024-05-01', 1.0, 'heft')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn class_overview_term_filter_removes_other_term_columns_and_averages() {
        let conn = seeded_terms_conn();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();

        // Ohne Filter: beide Spalten, Schnitt (1+4+2+5)/4 = 3,0, jede Spalte 1/4.
        let all = class_overview_impl_term(&conn, 1, None, None).unwrap();
        assert_eq!(all.columns.len(), 2);
        let ada = all.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert!((ada.average.unwrap() - 3.0).abs() < 1e-12);
        assert!((all.class_average.unwrap() - 3.0).abs() < 1e-12);
        assert_eq!(ada.individual_grades.len(), 2);
        for col in &all.columns {
            assert!((col.weight_percent.unwrap() - 0.25).abs() < 1e-12);
        }

        // HJ1: nur Leistung 1 als Spalte, nur Einzelnote 3; Schnitt (1+2)/2 = 1,5;
        // Prozentwirkung 1/(1+1) = 0,5.
        let hj1 = class_overview_impl_term(&conn, 1, None, Some("hj1")).unwrap();
        assert_eq!(hj1.columns.len(), 1);
        assert_eq!(hj1.columns[0].exam_id, 1);
        let ada = hj1.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert!((ada.average.unwrap() - 1.5).abs() < 1e-12);
        assert!((hj1.class_average.unwrap() - 1.5).abs() < 1e-12);
        assert_eq!(ada.individual_grades.len(), 1);
        assert_eq!(ada.individual_grades[0].id, 3);
        assert!((hj1.columns[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        // Schüler ohne Noten bleibt ohne Schnitt.
        let alan = hj1.rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(alan.average, None);
        assert!(alan.individual_grades.is_empty());

        // HJ2: nur Leistung 2, nur Einzelnote 4; Schnitt (4+5)/2 = 4,5.
        let hj2 = class_overview_impl_term(&conn, 1, None, Some("hj2")).unwrap();
        assert_eq!(hj2.columns.len(), 1);
        assert_eq!(hj2.columns[0].exam_id, 2);
        let ada = hj2.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert!((ada.average.unwrap() - 4.5).abs() < 1e-12);
        assert!((hj2.class_average.unwrap() - 4.5).abs() < 1e-12);
        assert_eq!(ada.individual_grades.len(), 1);
        assert_eq!(ada.individual_grades[0].id, 4);
        assert!((hj2.columns[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
    }

    #[test]
    fn class_overview_term_filter_school_year_november_is_hj1() {
        // Regression: Schuljahr läuft August–Juli — eine November-Leistung gehört mit
        // Default-Grenze „01-31“ ins HJ1 (nicht ins HJ2 wie im Kalenderjahr).
        let conn = seeded_terms_conn();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (3, 1, '2024-11-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (5, 1, 1, 3, 3.0, '2024-11-10')",
            [],
        )
        .unwrap();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();

        // HJ1 enthält Januar- UND November-Leistung: Spalten 1 und 3,
        // Schnitt (1,0 + 3,0 + Einzelnote 2,0)/3 = 2,0.
        let hj1 = class_overview_impl_term(&conn, 1, None, Some("hj1")).unwrap();
        let ids: Vec<i64> = hj1.columns.iter().map(|c| c.exam_id).collect();
        assert_eq!(ids, [1, 3]);
        assert!((hj1.rows[0].average.unwrap() - 2.0).abs() < 1e-12);

        // HJ2 enthält nur die April-Leistung: Schnitt (4,0 + 5,0)/2 = 4,5.
        let hj2 = class_overview_impl_term(&conn, 1, None, Some("hj2")).unwrap();
        let ids: Vec<i64> = hj2.columns.iter().map(|c| c.exam_id).collect();
        assert_eq!(ids, [2]);
        assert!((hj2.rows[0].average.unwrap() - 4.5).abs() < 1e-12);
    }

    #[test]
    fn class_overview_term_filter_derives_half_year_of_average_exam_from_date() {
        // Durchschnittsleistung OHNE eigene Halbjahr-Spalte: das Halbjahr wird wie bei
        // allen Leistungen aus dem DATUM abgeleitet (term_of_date, Schuljahr Aug–Jul).
        // Hier: average-Leistung vom 2024-04-10 -> mit Default-Grenze „01-31“ im HJ2.
        let mut conn = seeded_terms_conn();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (5, 1, '2024-04-15', 'Mündlich', 2.0, 'average')",
            [],
        )
        .unwrap();
        add_grade_impl(&mut conn, 5, 1, 2.0, "2024-04-15".into(), None).unwrap();
        add_grade_impl(&mut conn, 5, 1, 3.0, "2024-04-20".into(), None).unwrap();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();

        // HJ1 (bis 31.01.): nur Klausur 1 + Einzelnote 3 -> average-Leistung samt
        // Einzelnoten entfällt komplett (Spalte AND Schnitt-Anteil).
        let hj1 = class_overview_impl_term(&conn, 1, None, Some("hj1")).unwrap();
        let ids: Vec<i64> = hj1.columns.iter().map(|c| c.exam_id).collect();
        assert_eq!(ids, [1]);
        // Schnitt (1,0*1 + 2,0*1)/2 = 1,5 — der Durchschnitt 2,5 zählt NICHT mit.
        assert!((hj1.rows[0].average.unwrap() - 1.5).abs() < 1e-12);

        // HJ2 (ab 01.02.): Test 2 + average-Leistung 5 + Einzelnoten 4 (05-01).
        // Average-Zelle = ungerundeter Durchschnitt 2,5, gewichtet mit 2,0:
        // Schnitt (4,0*1 + 2,5*2 + 5,0*1)/4 = 14/4 = 3,5.
        let hj2 = class_overview_impl_term(&conn, 1, None, Some("hj2")).unwrap();
        let ids: Vec<i64> = hj2.columns.iter().map(|c| c.exam_id).collect();
        assert_eq!(ids, [2, 5]);
        let avg_idx = hj2.columns.iter().position(|c| c.exam_id == 5).unwrap();
        let cell = hj2.rows[0].values[avg_idx].as_ref().unwrap();
        assert_eq!(cell.value, 2.5);
        assert_eq!(cell.average.unwrap().n_grades, 2);
        assert!((hj2.rows[0].average.unwrap() - 3.5).abs() < 1e-12);
    }

    #[test]
    fn class_overview_term_filter_is_noop_when_feature_disabled() {
        let conn = seeded_terms_conn();
        // Funktion deaktiviert (Default): term-Parameter wird ignoriert, kein Fehler.
        let baseline = class_overview_impl_term(&conn, 1, None, None).unwrap();
        let filtered = class_overview_impl_term(&conn, 1, None, Some("hj1")).unwrap();
        assert_eq!(filtered.columns.len(), baseline.columns.len());
        assert_eq!(filtered.class_average, baseline.class_average);
        assert_eq!(
            filtered.rows[0].average,
            baseline.rows[0].average
        );
        assert_eq!(filtered.rows[0].individual_grades.len(), 2);
        // Ungültiger term-String wird ebenfalls ignoriert (aktiv wie inaktiv).
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();
        let invalid = class_overview_impl_term(&conn, 1, None, Some("hj3")).unwrap();
        assert_eq!(invalid.columns.len(), 2);
        assert!((invalid.rows[0].average.unwrap() - 3.0).abs() < 1e-12);
    }

    #[test]
    fn class_overview_term_filter_boundary_day_counts_as_hj1_and_combines_with_excluded() {
        let conn = seeded_terms_conn();
        // Grenze auf den Tag der Leistung 2 (2024-04-10): gleiches MM-TT zählt zu HJ1.
        crate::terms::save_term_settings(&conn, true, "04-10").unwrap();
        let hj1 = class_overview_impl_term(&conn, 1, None, Some("hj1")).unwrap();
        // Beide Leistungen in HJ1, aber nur Einzelnote 3 (2024-01-20 <= 04-10):
        // Schnitt (1+4+2)/3 = 7/3.
        assert_eq!(hj1.columns.len(), 2);
        assert!((hj1.rows[0].average.unwrap() - 7.0 / 3.0).abs() < 1e-12);
        assert_eq!(hj1.rows[0].individual_grades.len(), 1);
        // HJ2: keine Spalten, nur Einzelnote 4 -> Schnitt 5,0.
        let hj2 = class_overview_impl_term(&conn, 1, None, Some("hj2")).unwrap();
        assert_eq!(hj2.columns.len(), 0);
        assert!((hj2.rows[0].average.unwrap() - 5.0).abs() < 1e-12);
        assert_eq!(hj2.rows[0].individual_grades.len(), 1);

        // Kombination mit Szenario-Ausschluss: HJ1 + Leistung 1 deaktiviert — Spalte 1
        // bleibt (Szenario-Modus: Spalte sichtbar, weight_percent None), ihr Schnitt-Anteil
        // entfällt; Einzelnote 3 bleibt: Schnitt = 2,0.
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();
        let combo = class_overview_impl_term(&conn, 1, Some(&[1]), Some("hj1")).unwrap();
        assert_eq!(combo.columns.len(), 1);
        assert_eq!(combo.columns[0].exam_id, 1);
        assert_eq!(combo.columns[0].weight_percent, None);
        assert!((combo.rows[0].average.unwrap() - 2.0).abs() < 1e-12);
        assert!((combo.class_average.unwrap() - 2.0).abs() < 1e-12);
        assert_eq!(combo.rows[0].individual_grades.len(), 1);
    }

    #[test]
    fn score_overviews_term_filter_columns_grades_and_averages() {
        let conn = seeded_terms_conn();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();

        // Schüler-Score HJ1: nur Leistung 1 + Einzelnote 3, average 1,5, Gewichtsanteile 0,5.
        let s = student_score_overview_impl_term(&conn, 1, 1, Some("hj1")).unwrap();
        assert_eq!(s.exams.len(), 1);
        assert_eq!(s.exams[0].exam_id, 1);
        assert_eq!(s.individual_grades.len(), 1);
        assert_eq!(s.individual_grades[0].grade.id, 3);
        assert!((s.average.unwrap() - 1.5).abs() < 1e-12);
        assert!((s.exams[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        assert!((s.individual_grades[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);

        // Klassen-Score HJ2: nur Spalte 2, Matrix-Zelle 4,0, Endnote 4,5, Einzelnote 4.
        let c = class_score_overview_impl_term(&conn, 1, Some("hj2")).unwrap();
        assert_eq!(c.columns.len(), 1);
        assert_eq!(c.columns[0].exam_id, 2);
        assert!((c.columns[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(c.individual_grades.len(), 1);
        assert_eq!(c.individual_grades[0].grade.id, 4);
        assert!((c.individual_grades[0].weight_percent.unwrap() - 0.5).abs() < 1e-12);
        let ada = c.students.iter().find(|s| s.student_id == 1).unwrap();
        assert!((ada.overall_average.unwrap() - 4.5).abs() < 1e-12);
        let alan = c.students.iter().find(|s| s.student_id == 2).unwrap();
        assert_eq!(alan.overall_average, None);
        let ada_row = &c.matrix[c.students.iter().position(|s| s.student_id == 1).unwrap()];
        assert!((ada_row[0].as_ref().unwrap().value.unwrap() - 4.0).abs() < 1e-12);

        // Deaktiviert: term-Parameter ist No-Op (identisch zu None).
        crate::terms::save_term_settings(&conn, false, "01-31").unwrap();
        let off = student_score_overview_impl_term(&conn, 1, 1, Some("hj2")).unwrap();
        let none = student_score_overview_impl_term(&conn, 1, 1, None).unwrap();
        assert_eq!(off.exams.len(), 2);
        assert_eq!(off.average, none.average);
        assert!((off.average.unwrap() - 3.0).abs() < 1e-12);
    }

    /// Hilfs-DB fürs Dashboard: Klassen 1 '10a' (Ada, Alan) und 2 '10b' (Grace),
    /// Fächer 1 'Mathe' (Klasse 10a) und 2 'Deutsch' (Klasse 10b). Leistungen: 1 (10a,
    /// 2024-01-10, vergangen, vollständig 2/2), 2 (10a, 2024-06-10 = today, anstehend),
    /// 3 (10b, 2024-06-20, zukünftig, anstehend), 4 (10b, 2024-01-05, vergangen, 0/2 ->
    /// unvollständig). Noten: KA 1: Ada 2,0 (Gew. 2), Alan 4,0 (Gew. 2); KA 2: Ada 3,0
    /// (Gew. 1); Einzelnote: Grace 5,0 heft (Gew. 1) am 2024-06-01 in Deutsch.
    fn seeded_dashboard_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Deutsch')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1), (2, '10b', 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 2, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, title, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', NULL, 2.0),
                    (2, 1, '2024-06-10', 'Test', 'Bruchterme', 1.0),
                    (3, 2, '2024-06-20', 'Klausur', NULL, 1.0),
                    (4, 2, '2024-01-05', 'Test', NULL, 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10'), (2, 1, 2, 1, 4.0, '2024-01-10'),
                    (3, 1, 1, 2, 3.0, '2024-06-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (4, 2, 3, NULL, 5.0, '2024-06-01', 1.0, 'heft')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn dashboard_summary_splits_upcoming_and_incomplete_by_today() {
        let conn = seeded_dashboard_conn();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();

        // Anstehend (>= today), baldeste zuerst: KA 2 (heute), KA 3 (Zukunft).
        let upcoming: Vec<i64> = summary.upcoming_exams.iter().map(|e| e.exam_id).collect();
        assert_eq!(upcoming, vec![2, 3]);
        let ka2 = &summary.upcoming_exams[0];
        assert_eq!(ka2.date, "2024-06-10");
        assert_eq!(ka2.class_name, "10a");
        assert_eq!(ka2.subject_name, "Mathe");
        assert_eq!(ka2.kind, "Test");
        assert_eq!(ka2.title.as_deref(), Some("Bruchterme"));

        // Unvollständig (Vergangenheit, entered < total): nur KA 4 (0 von 1 — Klasse 10b
        // hat nur Grace). KA 1 ist vollständig (2/2) und taucht nicht auf.
        assert_eq!(summary.incomplete_exams.len(), 1);
        let inc = &summary.incomplete_exams[0];
        assert_eq!(inc.exam_id, 4);
        assert_eq!(inc.entered, 0);
        assert_eq!(inc.total, 1);
        assert_eq!(inc.class_name, "10b");
        assert_eq!(inc.subject_name, "Deutsch");
    }

    #[test]
    fn dashboard_summary_class_counts_and_weighted_averages() {
        let conn = seeded_dashboard_conn();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();

        // Klassen sortiert nach Name: 10a, 10b.
        assert_eq!(summary.classes.len(), 2);
        let a = &summary.classes[0];
        assert_eq!(a.class_id, 1);
        assert_eq!(a.name, "10a");
        assert_eq!(a.student_count, 2);
        // Gewichteter Schnitt 10a: (2,0*2 + 4,0*2 + 3,0*1) / (2+2+1) = 15/5 = 3,0.
        assert_eq!(a.class_average, Some(3.0));
        let b = &summary.classes[1];
        assert_eq!(b.class_id, 2);
        assert_eq!(b.student_count, 1);
        // 10b: nur die Einzelnote 5,0 mit Gewicht 1.
        assert_eq!(b.class_average, Some(5.0));
    }

    #[test]
    fn dashboard_summary_recent_grades_chronological_desc() {
        let conn = seeded_dashboard_conn();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();

        // Neueste zuerst (Datum DESC, dann ID DESC): KA2-Note (2024-06-10), Einzelnote
        // Grace (2024-06-01), dann die beiden KA1-Noten (2024-01-10, ID DESC: Alan vor Ada).
        let ids: Vec<i64> = summary.recent_grades.iter().map(|g| g.grade_id).collect();
        assert_eq!(ids, vec![3, 4, 2, 1]);
        let first = &summary.recent_grades[0];
        assert_eq!(first.exam_id, Some(2));
        assert_eq!(first.kind, "Test");
        assert_eq!(first.first_name, "Ada");
        assert_eq!(first.class_name, "10a");
        assert_eq!(first.subject_name, "Mathe");
        assert_eq!(first.value, 3.0);
        // Einzelnote: exam_id NULL, kind = Notentyp.
        let individual = &summary.recent_grades[1];
        assert_eq!(individual.exam_id, None);
        assert_eq!(individual.kind, "heft");
        assert_eq!(individual.value, 5.0);
    }

    #[test]
    fn dashboard_summary_limits_recent_grades_to_ten() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        // 12 Einzelnoten, aufsteigende Daten.
        for i in 1..=12 {
            conn.execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type)
                 VALUES (1, 1, NULL, 3.0, ?1, 1.0, 'sonstige')",
                params![format!("2024-01-{i:02}")]
            )
            .unwrap();
        }
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert_eq!(summary.recent_grades.len(), 10);
        // Neuestes zuerst: 2024-01-12 bis 2024-01-03.
        assert_eq!(summary.recent_grades[0].date, "2024-01-12");
        assert_eq!(summary.recent_grades[9].date, "2024-01-03");
    }

    #[test]
    fn dashboard_summary_on_empty_db_returns_empty_widgets() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert!(summary.upcoming_exams.is_empty());
        assert!(summary.incomplete_exams.is_empty());
        assert!(summary.classes.is_empty());
        assert!(summary.recent_grades.is_empty());
    }

    #[test]
    fn dashboard_summary_rejects_invalid_today() {
        let conn = seeded_dashboard_conn();
        assert!(dashboard_summary_impl(&conn, "10.06.2024").is_err());
        assert!(dashboard_summary_impl(&conn, "2024-13-01").is_err());
        assert!(dashboard_summary_impl(&conn, "").is_err());
    }

    #[test]
    fn dashboard_summary_past_exam_without_students_is_not_incomplete() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        // Klasse ohne Schüler mit einer vergangenen Leistung.
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        // entered == total == 0 -> nicht unvollständig; Klasse erscheint mit Schnitt NULL.
        assert!(summary.incomplete_exams.is_empty());
        assert_eq!(summary.classes.len(), 1);
        assert_eq!(summary.classes[0].student_count, 0);
        assert_eq!(summary.classes[0].class_average, None);
    }

    #[test]
    fn days_between_iso_matches_utc_day_math() {
        // Gleicher Tag.
        assert_eq!(days_between_iso("2024-06-10", "2024-06-10"), 0);
        // Ein Tag.
        assert_eq!(days_between_iso("2024-06-09", "2024-06-10"), 1);
        assert_eq!(days_between_iso("2024-06-10", "2024-06-11"), 1);
        // Monatswechsel.
        assert_eq!(days_between_iso("2024-01-31", "2024-02-01"), 1);
        assert_eq!(days_between_iso("2024-02-29", "2024-03-01"), 1); // Schaltjahr 2024
        assert_eq!(days_between_iso("2023-02-28", "2023-03-01"), 1); // kein Schaltjahr
        // Jahreswechsel.
        assert_eq!(days_between_iso("2023-12-31", "2024-01-01"), 1);
        // Längerer Abstand über Schaltag: 2024-02-28 -> 2024-03-01 = 2 Tage.
        assert_eq!(days_between_iso("2024-02-28", "2024-03-01"), 2);
        // Größerer Abstand: 2024-01-05 -> 2024-06-10 = 157 Tage.
        assert_eq!(days_between_iso("2024-01-05", "2024-06-10"), 157);
        // Zukunft (negativ), gespiegelt zur dayDiff-Logik des Frontends.
        assert_eq!(days_between_iso("2024-06-10", "2024-06-01"), -9);
    }

    #[test]
    fn missing_grades_is_total_minus_entered() {
        assert_eq!(missing_grades(0, 0), 0); // Klasse ohne Schüler
        assert_eq!(missing_grades(0, 1), 1);
        assert_eq!(missing_grades(2, 3), 1);
        assert_eq!(missing_grades(3, 3), 0);
    }

    #[test]
    fn dashboard_summary_incomplete_exams_carry_days_since_and_missing() {
        let conn = seeded_dashboard_conn();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert_eq!(summary.incomplete_exams.len(), 1);
        let inc = &summary.incomplete_exams[0];
        assert_eq!(inc.exam_id, 4);
        assert_eq!(inc.date, "2024-01-05");
        // 2024-01-05 -> 2024-06-10 = 157 Tage offen.
        assert_eq!(inc.days_since, 157);
        // 0 von 1 Noten erfasst -> 1 fehlend.
        assert_eq!(inc.missing, inc.total - inc.entered);
        assert_eq!(inc.missing, 1);
    }

    #[test]
    fn dashboard_summary_incomplete_exams_sorted_oldest_open_first() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 1, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        // Drei vergangene Leistungen mit offenen Noten: KA 1 und KA 3 am selben Tag
        // (2024-05-01, 40 Tage offen), KA 2 gestern (1 Tag offen).
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-05-01', 'Klausur', 1.0),
                    (2, 1, '2024-06-09', 'Test', 1.0),
                    (3, 1, '2024-05-01', 'Test', 1.0)",
            [],
        )
        .unwrap();
        // Nur KA 1 hat eine erfasste Note (1/3).
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 2.0, '2024-05-01')",
            [],
        )
        .unwrap();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        // Primär days_since DESC (40, 40, 1), sekundär date DESC, id DESC:
        // KA 3 und KA 1 teilen sich das Datum -> höherer id zuerst.
        let ids: Vec<i64> = summary.incomplete_exams.iter().map(|e| e.exam_id).collect();
        assert_eq!(ids, vec![3, 1, 2]);
        let days: Vec<i64> = summary.incomplete_exams.iter().map(|e| e.days_since).collect();
        assert_eq!(days, vec![40, 40, 1]);
        // missing = total - entered: KA 3 (0/3) und KA 2 (0/3) -> 3, KA 1 (1/3) -> 2.
        assert_eq!(summary.incomplete_exams[0].missing, 3);
        assert_eq!(summary.incomplete_exams[1].missing, 2);
        assert_eq!(summary.incomplete_exams[2].missing, 3);
    }

    // ---------- Zeiterfassung-Wochenwidget (time_week) ----------

    /// In-Memory-DB mit Migrationen (seedt time_categories 1..6: unterricht, vorbereitung, …).
    fn time_week_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn
    }

    fn insert_time_entry(conn: &Connection, date: &str, minutes: i64, category_id: i64) {
        conn.execute(
            "INSERT INTO time_entries (date, duration_minutes, category_id) VALUES (?1, ?2, ?3)",
            params![date, minutes, category_id],
        )
        .unwrap();
    }

    #[test]
    fn week_monday_maps_all_seven_weekdays_to_the_same_monday() {
        // 2024-06-10 war ein Montag; die Woche läuft bis Sonntag 2024-06-16 —
        // jeder Wochentag (inkl. Sonntag) muss auf denselben Montag zeigen.
        for day in 10..=16 {
            let today = format!("2024-06-{day:02}");
            assert_eq!(week_monday(&today).unwrap(), "2024-06-10", "today = {today}");
        }
        // Vorwoche: Montag 2024-06-03 bis Sonntag 2024-06-09.
        assert_eq!(week_monday("2024-06-03").unwrap(), "2024-06-03");
        assert_eq!(week_monday("2024-06-09").unwrap(), "2024-06-03");
        // Jahreswechsel: 2023-12-31 war ein Sonntag -> Montag 2023-12-25.
        assert_eq!(week_monday("2023-12-31").unwrap(), "2023-12-25");
        assert_eq!(week_monday("2024-01-01").unwrap(), "2024-01-01");
        // Unix-Epoche 1970-01-01 war ein Donnerstag -> Montag 1969-12-29.
        assert_eq!(week_monday("1970-01-01").unwrap(), "1969-12-29");
    }

    #[test]
    fn time_week_aggregates_two_categories_per_week_sorted_desc() {
        let conn = time_week_conn();
        // today = Mittwoch 2024-06-12; aktuelle Woche = 06-10..16, Vorwoche = 06-03..09.
        insert_time_entry(&conn, "2024-06-10", 60, 1); // unterricht, Montag der aktuellen Woche
        insert_time_entry(&conn, "2024-06-12", 30, 1); // unterricht, heute
        insert_time_entry(&conn, "2024-06-16", 45, 2); // vorbereitung, Sonntag
        insert_time_entry(&conn, "2024-06-03", 30, 1); // unterricht, Montag der Vorwoche
        insert_time_entry(&conn, "2024-06-09", 120, 2); // vorbereitung, Sonntag der Vorwoche
        let week = time_week_impl(&conn, "2024-06-12").unwrap();
        // Aktuelle Woche: unterricht 90, vorbereitung 45 (Minuten absteigend).
        let current: Vec<(&str, i64)> = week
            .current
            .iter()
            .map(|c| (c.category.as_str(), c.minutes))
            .collect();
        assert_eq!(current, vec![("unterricht", 90), ("vorbereitung", 45)]);
        assert_eq!(week.current_total_minutes, 135);
        // Vorwoche: vorbereitung 120, unterricht 30.
        let previous: Vec<(&str, i64)> = week
            .previous
            .iter()
            .map(|c| (c.category.as_str(), c.minutes))
            .collect();
        assert_eq!(previous, vec![("vorbereitung", 120), ("unterricht", 30)]);
        assert_eq!(week.previous_total_minutes, 150);
    }

    #[test]
    fn time_week_counts_boundaries_and_ignores_entries_outside_the_windows() {
        let conn = time_week_conn();
        insert_time_entry(&conn, "2024-06-02", 100, 1); // Sonntag vor der Vorwoche -> ignoriert
        insert_time_entry(&conn, "2024-06-17", 100, 1); // Montag nach der aktuellen Woche -> ignoriert
        insert_time_entry(&conn, "2024-06-10", 60, 1); // exakt Wochenanfang -> aktuelle Woche
        insert_time_entry(&conn, "2024-06-16", 60, 1); // exakt Wochenende -> aktuelle Woche
        insert_time_entry(&conn, "2024-06-03", 60, 1); // exakt Vorwochen-Montag -> Vorwoche
        insert_time_entry(&conn, "2024-06-09", 60, 1); // exakt Vorwochen-Sonntag -> Vorwoche
        let week = time_week_impl(&conn, "2024-06-12").unwrap();
        assert_eq!(week.current.len(), 1);
        assert_eq!(week.current[0].category, "unterricht");
        assert_eq!(week.current[0].minutes, 120);
        assert_eq!(week.current_total_minutes, 120);
        assert_eq!(week.previous.len(), 1);
        assert_eq!(week.previous[0].minutes, 120);
        assert_eq!(week.previous_total_minutes, 120);
    }

    #[test]
    fn time_week_empty_weeks_yield_empty_vectors_and_zero_totals() {
        let conn = time_week_conn();
        let week = time_week_impl(&conn, "2024-06-12").unwrap();
        assert!(week.current.is_empty());
        assert!(week.previous.is_empty());
        assert_eq!(week.current_total_minutes, 0);
        assert_eq!(week.previous_total_minutes, 0);
    }

    #[test]
    fn dashboard_summary_carries_time_week() {
        let conn = time_week_conn();
        insert_time_entry(&conn, "2024-06-12", 90, 4); // korrektur, aktuelle Woche
        let summary = dashboard_summary_impl(&conn, "2024-06-12").unwrap();
        assert_eq!(summary.time_week.current.len(), 1);
        assert_eq!(summary.time_week.current[0].category, "korrektur");
        assert_eq!(summary.time_week.current[0].minutes, 90);
        assert_eq!(summary.time_week.current_total_minutes, 90);
        assert!(summary.time_week.previous.is_empty());
        assert_eq!(summary.time_week.previous_total_minutes, 0);
    }

    #[test]
    fn db_stats_counts_rows_and_reports_migration_state() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.5, '2024-01-10')",
            [],
        )
        .unwrap();

        // Pfad existiert nicht -> Größe 0 (best-effort).
        let stats =
            db_stats_impl(&conn, std::path::Path::new("/nonexistent/classmate.db")).unwrap();
        assert_eq!(stats.db_path, "/nonexistent/classmate.db");
        assert_eq!(stats.db_size_bytes, 0);
        assert_eq!(stats.user_version, 24);
        let counts: std::collections::HashMap<&str, i64> = stats
            .tables
            .iter()
            .map(|t| (t.table.as_str(), t.count))
            .collect();
        assert_eq!(
            counts,
            [
                ("classes", 1),
                ("students", 1),
                ("subjects", 1),
                ("exams", 1),
                ("grades", 1)
            ]
            .into_iter()
            .collect()
        );
        assert_eq!(stats.migrations.len(), 24);
        assert!(stats.migrations.iter().all(|m| m.applied));
        assert_eq!(stats.migrations[0].name, "0001_baseline");
        assert_eq!(stats.migrations[6].version, 7);
        assert_eq!(stats.migrations[7].version, 8);
        assert_eq!(stats.migrations[8].version, 9);
        assert_eq!(stats.migrations[9].version, 10);
        assert_eq!(stats.migrations[10].version, 11);
        assert_eq!(stats.migrations[12].version, 13);
        assert_eq!(stats.migrations[14].version, 15);
        assert_eq!(stats.migrations[7].name, "0008_exam_input_mode");
        assert_eq!(stats.migrations[8].name, "0009_comments");
        assert_eq!(stats.migrations[9].name, "0010_class_subject_color");
        assert_eq!(stats.migrations[10].name, "0011_drop_legacy_subject_columns");
        assert_eq!(stats.migrations[11].name, "0012_exam_kinds");
        assert_eq!(stats.migrations[12].name, "0013_exam_row_locks");
        assert_eq!(stats.migrations[13].name, "0014_exam_kinds_icon");
        assert_eq!(stats.migrations[6].name, "0007_archived_classes");
    }

    #[test]
    fn db_stats_marks_unapplied_migrations_and_reads_file_size() {
        // DB nur bis Version 2 migriert -> Migrationen 3..=24 als nicht angewendet.
        let mut conn = Connection::open_in_memory().unwrap();
        rusqlite_migration::Migrations::from_slice(&crate::migrations::MIGRATIONS[..2])
            .to_latest(&mut conn)
            .unwrap();
        // Temporäre Datei als DB-Pfad, damit die Größe gelesen werden kann.
        let dir = std::env::temp_dir().join(format!("classmate-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("classmate.db");
        std::fs::write(&file, vec![0u8; 4096]).unwrap();

        let stats = db_stats_impl(&conn, &file).unwrap();
        assert_eq!(stats.user_version, 2);
        assert_eq!(stats.db_size_bytes, 4096);
        assert_eq!(stats.tables.len(), 5);
        assert!(stats.tables.iter().all(|t| t.count == 0));
        let applied: Vec<i64> = stats
            .migrations
            .iter()
            .filter(|m| m.applied)
            .map(|m| m.version)
            .collect();
        assert_eq!(applied, vec![1, 2]);
        assert_eq!(stats.migrations.len(), 24);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In-Memory-DB mit zwei Klassen (Noten- und Punkte-Schema), Leistungen mit und ohne
    /// Punktesystem, Einzelnoten und Schülern mit/ohne Noten — Fixture für die Score-Seite.
    fn seeded_score_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Deutsch')",
            [],
        )
        .unwrap();
        // Klasse 1: 10a, Fach Mathe, Default-Schema "Noten (1-6)" (id 1);
        // Klasse 2: 11b, Fach Deutsch, Punkte-Schema (id 2).
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, grading_scheme_id, subject_id) VALUES (2, '11b', 2, 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (5, 2, 'Edsger', 'Dijkstra')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, title, weighting, max_points)
             VALUES (1, 1, '2024-01-10', 'Klausur', 'Geometrie', 2.0, 40.0),
                    (2, 1, '2024-02-10', 'Test', NULL, 1.0, NULL),
                    (5, 2, '2024-01-15', 'Klausur', NULL, 1.0, 20.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points)
             VALUES (1, 1, 1, 'A', 25.0), (2, 1, 2, 'B', 15.0), (3, 5, 1, 'A', 20.0)",
            [],
        )
        .unwrap();
        // Ada: beide Aufgaben von KA 1 vollständig (Summe 40/40); Dijkstra: 17/20 in Klasse 2.
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points)
             VALUES (1, 1, 25.0), (2, 1, 15.0), (3, 5, 17.0)",
            [],
        )
        .unwrap();
        // Noten: KA 1 -> 1,0 (Ada, wie recompute aus 100 % berechnet), KA 2 -> 4,0 (manuell),
        // Einzelnote 3,0 (Gewicht 1), KA 5 -> 13 Punkte (85 % im Punkte-Schema, Klasse 2).
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, note, weighting, grade_type)
             VALUES (1, 1, 1, 1, 1.0, '2024-01-10', NULL, 1.0, 'muendlich'),
                    (2, 1, 1, 2, 4.0, '2024-02-10', NULL, 1.0, 'muendlich'),
                    (3, 1, 1, NULL, 3.0, '2024-01-20', 'Vortrag', 1.0, 'muendlich'),
                    (4, 2, 5, 5, 13.0, '2024-01-15', NULL, 1.0, 'muendlich')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn student_score_overview_bundles_exams_points_individual_grades_and_averages() {
        let conn = seeded_score_conn();
        let overview = student_score_overview_impl(&conn, 1, 1).unwrap();

        assert_eq!(overview.student_id, 1);
        assert_eq!(overview.first_name, "Ada");
        assert_eq!(overview.class_id, 1);
        assert_eq!(overview.class_name, "10a");
        assert_eq!(overview.scheme.kind, SchemeKind::Grade);
        // Eine Klasse = ein Fach: Mathe (Fach der Klasse) direkt im Kopf.
        assert_eq!(overview.subject_id, 1);
        assert_eq!(overview.subject_name, "Mathe");
        assert_eq!(overview.subject_color, "#6b7280"); // DEFAULT aus Migration 0010
        assert_eq!(overview.class_color, None);

        // Zwei Leistungen, chronologisch aufsteigend.
        assert_eq!(overview.exams.len(), 2);
        let ka1 = &overview.exams[0];
        assert_eq!(ka1.exam_id, 1);
        assert_eq!(ka1.kind, "Klausur");
        assert_eq!(ka1.title.as_deref(), Some("Geometrie"));
        assert_eq!(ka1.tasks.len(), 2);
        assert_eq!(ka1.points, vec![Some(25.0), Some(15.0)]);
        assert_eq!(ka1.sum_points, Some(40.0));
        assert_eq!(ka1.percent, Some(100.0));
        assert_eq!(ka1.value, Some(1.0));
        // Gesamtgewicht in der Klasse = 2 (KA1) + 1 (KA2) + 1 (Einzelnote) = 4.
        assert_eq!(ka1.weight_percent, Some(0.5));
        let ka2 = &overview.exams[1];
        assert_eq!(ka2.tasks.len(), 0);
        assert_eq!(ka2.sum_points, None);
        assert_eq!(ka2.percent, None);
        assert_eq!(ka2.value, Some(4.0));
        assert_eq!(ka2.weight_percent, Some(0.25));
        // Einzelnote mit Typ, Gewichtung, Notiz und Prozentanteil.
        assert_eq!(overview.individual_grades.len(), 1);
        let ig = &overview.individual_grades[0];
        assert_eq!(ig.grade.value, 3.0);
        assert_eq!(ig.grade.grade_type, "muendlich");
        assert_eq!(ig.grade.note.as_deref(), Some("Vortrag"));
        assert_eq!(ig.weight_percent, Some(0.25));
        // Endnote: (1,0*2 + 4,0*1 + 3,0*1) / 4 = 2,25 (bestehende weighted_average-Logik).
        assert_eq!(overview.average, Some(2.25));
        // Abgleich mit der Klassen-Schnitt-Query (list_student_averages, gleiche Backend-Logik):
        // Die Score-Seite muss exakt dieselbe Endnote liefern.
        let avgs = query_student_averages(&conn, 1).unwrap();
        let ada = avgs.iter().find(|a| a.student_id == 1).unwrap();
        assert_eq!(ada.average, overview.average);
    }

    #[test]
    fn student_score_overview_points_scheme_passes_percent_and_value_through() {
        let conn = seeded_score_conn();
        let overview = student_score_overview_impl(&conn, 2, 5).unwrap();
        assert_eq!(overview.scheme.kind, SchemeKind::Points);
        // Klasse 2 hat das Fach Deutsch (id 2).
        assert_eq!(overview.subject_id, 2);
        assert_eq!(overview.subject_name, "Deutsch");
        assert_eq!(overview.exams.len(), 1);
        let ka = &overview.exams[0];
        assert_eq!(ka.sum_points, Some(17.0));
        assert_eq!(ka.percent, Some(85.0)); // 17/20 * 100
        assert_eq!(ka.value, Some(13.0)); // 85 % -> 13 Punkte (Punktetabelle)
        assert_eq!(ka.weight_percent, Some(1.0));
        assert_eq!(overview.average, Some(13.0));
    }

    #[test]
    fn student_score_overview_student_without_grades_gets_null_averages() {
        let conn = seeded_score_conn();
        let overview = student_score_overview_impl(&conn, 1, 2).unwrap();
        // Leistungen der Klasse gelistet, aber ohne Noten des Schülers.
        assert_eq!(overview.exams.len(), 2);
        assert!(overview.exams.iter().all(|e| e.value.is_none()));
        assert!(overview.individual_grades.is_empty());
        assert_eq!(overview.average, None);
    }

    #[test]
    fn student_score_overview_validates_class_student_and_membership() {
        let conn = seeded_score_conn();
        // Unbekannte Klasse/Schüler.
        assert!(
            student_score_overview_impl(&conn, 99, 1)
                .unwrap_err()
                .contains("Keine Klasse mit der ID 99")
        );
        assert!(
            student_score_overview_impl(&conn, 1, 99)
                .unwrap_err()
                .contains("Kein Schüler mit der ID 99")
        );
        // Schüler gehört nicht zur Klasse.
        assert_eq!(
            student_score_overview_impl(&conn, 2, 1).unwrap_err(),
            "Schüler gehört nicht zu dieser Klasse."
        );
    }

    /// In-Memory-DB mit Klasse 1 "10a" (2 Schüler, 1 Leistung mit Aufgabe/Punkten, 1 KA-Note,
    /// 1 Einzelnote) und Klasse 2 "9b" (leer, dient als Namens-Kollision für Duplizieren).
    fn seeded_archive_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1), (2, '9b', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing')",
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
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (1, 1, 1, 'A', 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (id, task_id, student_id, points) VALUES (1, 1, 1, 30.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (2, 1, 2, NULL, 3.0, '2024-02-01', 1.0, 'muendlich')",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn duplicate_class_supports_all_copy_and_archive_combinations() {
        for copy_grades in [false, true] {
            for archive_source in [false, true] {
                let mut conn = seeded_archive_conn();
                // Unveränderter Name ist ausdrücklich erlaubt.
                let new = duplicate_class_impl(
                    &mut conn,
                    1,
                    "10a",
                    copy_grades,
                    false,
                    archive_source,
                )
                .unwrap();
                assert_ne!(new.id, 1);
                assert_eq!(new.name, "10a");
                assert_eq!(new.subject_id, 1);
                assert_eq!(new.grading_scheme_id, 1);
                assert!(!new.archived);
                assert_eq!(load_class(&conn, 1).unwrap().archived, archive_source);

                // Schüler werden in jeder Kombination als neue Datensätze kopiert.
                assert_eq!(
                    scalar_i64(
                        &conn,
                        &format!("SELECT COUNT(*) FROM students WHERE class_id = {}", new.id)
                    ),
                    2
                );
                assert_eq!(
                    scalar_i64(
                        &conn,
                        &format!(
                            "SELECT COUNT(*) FROM students
                             WHERE class_id = {} AND id IN (1, 2)",
                            new.id
                        )
                    ),
                    0
                );
                assert_eq!(
                    scalar_i64(&conn, "SELECT COUNT(*) FROM students WHERE class_id = 1"),
                    2
                );

                let expected_exams = if copy_grades { 1 } else { 0 };
                let expected_grades = if copy_grades { 2 } else { 0 };
                assert_eq!(
                    scalar_i64(
                        &conn,
                        &format!("SELECT COUNT(*) FROM exams WHERE class_id = {}", new.id)
                    ),
                    expected_exams
                );
                assert_eq!(
                    scalar_i64(
                        &conn,
                        &format!("SELECT COUNT(*) FROM grades WHERE class_id = {}", new.id)
                    ),
                    expected_grades
                );
                // Die Quelle behält ihren Bewertungsbestand in beiden Archivzuständen.
                assert_eq!(
                    scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE class_id = 1"),
                    1
                );
                assert_eq!(
                    scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE class_id = 1"),
                    2
                );
            }
        }
    }

    #[test]
    fn duplicate_class_copies_student_comments_only_when_requested() {
        for copy_comments in [false, true] {
            let mut conn = seeded_archive_conn();
            conn.execute(
                "UPDATE students SET comment = 'Sehr engagiert, mehr Selbstständigkeit üben.' WHERE id = 1",
                [],
            )
            .unwrap();

            // Auch ein bereits vergebener, geänderter Name ist erlaubt.
            let new = duplicate_class_impl(
                &mut conn,
                1,
                "9b",
                false,
                copy_comments,
                false,
            )
            .unwrap();
            assert_eq!(new.name, "9b");
            assert_eq!(
                scalar_i64(&conn, "SELECT COUNT(*) FROM classes WHERE name = '9b'"),
                2
            );

            let comment: Option<String> = conn
                .query_row(
                    "SELECT comment FROM students
                     WHERE class_id = ?1 AND first_name = 'Ada'",
                    [new.id],
                    |row| row.get(0),
                )
                .unwrap();
            if copy_comments {
                assert_eq!(
                    comment.as_deref(),
                    Some("Sehr engagiert, mehr Selbstständigkeit üben.")
                );
            } else {
                assert_eq!(comment, None);
            }
            // Die Checkbox verändert ausschließlich students.comment der Kopie.
            let source_comment: Option<String> = conn
                .query_row("SELECT comment FROM students WHERE id = 1", [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(
                source_comment.as_deref(),
                Some("Sehr engagiert, mehr Selbstständigkeit üben.")
            );
        }
    }

    #[test]
    fn duplicate_class_rejects_invalid_input_and_rolls_back_complete_transaction() {
        let mut conn = seeded_archive_conn();
        assert!(
            duplicate_class_impl(&mut conn, 99, "11a", false, false, false)
                .unwrap_err()
                .contains("Keine Klasse mit der ID 99")
        );
        assert!(duplicate_class_impl(&mut conn, 1, "   ", false, false, false).is_err());
        assert!(duplicate_class_impl(
            &mut conn,
            1,
            &"x".repeat(MAX_CLASS_NAME_LEN + 1),
            false,
            false,
            false
        )
        .is_err());

        set_class_archived_impl(&mut conn, 1, true).unwrap();
        assert!(
            duplicate_class_impl(&mut conn, 1, "11a", false, false, false)
                .unwrap_err()
                .contains("bereits archiviert")
        );
        set_class_archived_impl(&mut conn, 1, false).unwrap();

        // Der Fehler tritt erst nach Anlage von Klasse, Schülern, Leistungen, Aufgaben
        // und Punkten auf. Die Transaktion muss auch die Archivierung rückgängig machen.
        conn.execute_batch(
            "CREATE TRIGGER fail_duplicate_grade BEFORE INSERT ON grades
             WHEN NEW.class_id != 1
             BEGIN SELECT RAISE(ABORT, 'forced duplicate failure'); END;",
        )
        .unwrap();
        assert!(
            duplicate_class_impl(&mut conn, 1, "11a", true, true, true).is_err()
        );
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM classes"), 2);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM students"), 2);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams"), 1);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exam_tasks"), 1);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM task_points"), 1);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM grades"), 2);
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM classes WHERE name = '11a'"),
            0
        );
        assert!(!load_class(&conn, 1).unwrap().archived);
    }

    #[test]
    fn duplicate_class_copies_complete_assessment_graph_without_source_references() {
        let mut conn = seeded_archive_conn();
        conn.execute_batch(
            "UPDATE exams SET title = 'Klausur', weighting = 2.5, max_points = 40.0,
                              input_mode = 'points', grade1_from = NULL, grade6_upto = NULL
             WHERE id = 1;
             UPDATE grades SET note = 'KA-Notiz', weighting = 1.5, grade_type = 'sonstige'
             WHERE id = 1;
             INSERT INTO exam_tasks (id, exam_id, nr, title, max_points)
             VALUES (2, 1, 2, 'B', 10.0);
             INSERT INTO task_points (task_id, student_id, points) VALUES
                 (1, 2, 20.0), (2, 1, 8.0), (2, 2, 5.0);
             INSERT INTO exams (id, class_id, date, kind, title, weighting, max_points,
                                input_mode, grade1_from, grade6_upto)
             VALUES (2, 1, '2024-01-11', 'Test', 'Direkt', 1.5, NULL,
                     'direct', 80.0, 20.0);
             INSERT INTO grades (id, class_id, student_id, exam_id, value, date, note,
                                 weighting, grade_type)
             VALUES (3, 1, 1, 2, 1.5, '2024-01-11', 'Direktnotiz', 1.25, 'heft'),
                    (4, 1, 1, NULL, 4.5, '2024-02-02', 'Einzelnotiz', 2.0, 'sonstige');
             INSERT INTO time_entries (date, duration_minutes, category_id, class_id, exam_id, note)
             VALUES ('2024-01-10', 30, 1, 1, 1, 'Nur Quelle');
             INSERT INTO exam_row_locks (exam_id, student_id) VALUES (1, 1);",
        )
        .unwrap();

        // Kommentarübernahme ist aus; Noten-Notizen müssen trotz dessen mitkopiert werden.
        let new = duplicate_class_impl(&mut conn, 1, "10a Kopie", true, false, false).unwrap();
        assert!(!new.archived);
        assert!(!load_class(&conn, 1).unwrap().archived);

        let copied_exam: DuplicateExamRow = conn
            .query_row(
                "SELECT id, date, kind, title, weighting, max_points, input_mode,
                        grade1_from, grade6_upto
                 FROM exams WHERE class_id = ?1 AND title = 'Klausur'",
                [new.id],
                |row| {
                    Ok((
                        row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?,
                        row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?,
                    ))
                },
            )
            .unwrap();
        assert_ne!(copied_exam.0, 1);
        assert_eq!(copied_exam.1, "2024-01-10");
        assert_eq!(copied_exam.2, "Klausur");
        assert_eq!(copied_exam.3.as_deref(), Some("Klausur"));
        assert_eq!(copied_exam.4, 2.5);
        assert_eq!(copied_exam.5, Some(40.0));
        assert_eq!(copied_exam.6, "points");
        assert_eq!(copied_exam.7, None);
        assert_eq!(copied_exam.8, None);
        let copied_exam_id = copied_exam.0;

        // Zwei Aufgaben und vier Punkte mit komplett neuen IDs und Zuordnungen.
        assert_eq!(
            scalar_i64(
                &conn,
                &format!("SELECT COUNT(*) FROM exam_tasks WHERE exam_id = {copied_exam_id}")
            ),
            2
        );
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM exam_tasks
                     WHERE exam_id = {copied_exam_id} AND id IN (1, 2)"
                )
            ),
            0
        );
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM task_points p
                     JOIN exam_tasks t ON t.id = p.task_id
                     WHERE t.exam_id = {copied_exam_id}"
                )
            ),
            4
        );
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM task_points p
                     JOIN exam_tasks t ON t.id = p.task_id
                     WHERE t.exam_id = {copied_exam_id}
                       AND (p.student_id IN (SELECT id FROM students WHERE class_id = 1)
                            OR t.id IN (1, 2))"
                )
            ),
            0
        );

        // Punktbasierte Noten werden neu berechnet; Notizen bleiben erhalten.
        let scheme = class_scheme(&conn, new.id).unwrap();
        let thresholds = exam_effective_thresholds(&scheme, InputMode::Points, None, None);
        let expected_ada =
            scheme_value_for_sum_thresholds(&scheme, &thresholds, 38.0, 50.0).unwrap();
        let expected_alan =
            scheme_value_for_sum_thresholds(&scheme, &thresholds, 25.0, 50.0).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT s.first_name, g.value, g.note FROM grades g
                 JOIN students s ON s.id = g.student_id
                 JOIN exams e ON e.id = g.exam_id
                 WHERE e.class_id = ?1 AND e.title = 'Klausur'",
            )
            .unwrap();
        let point_grades: Vec<(String, f64, Option<String>)> = stmt
            .query_map([new.id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        drop(stmt);
        assert_eq!(point_grades.len(), 2);
        let ada = point_grades.iter().find(|g| g.0 == "Ada").unwrap();
        let alan = point_grades.iter().find(|g| g.0 == "Alan").unwrap();
        assert!((ada.1 - expected_ada).abs() < 1e-9);
        assert!((alan.1 - expected_alan).abs() < 1e-9);
        assert_eq!(ada.2.as_deref(), Some("KA-Notiz"));

        // Direkte Noten und Einzelnoten werden nicht neu berechnet oder verändert.
        let direct: (f64, String, Option<String>, f64, String) = conn
            .query_row(
                "SELECT g.value, g.date, g.note, g.weighting, g.grade_type
                 FROM grades g JOIN exams e ON e.id = g.exam_id
                 WHERE e.class_id = ?1 AND e.title = 'Direkt'",
                [new.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .unwrap();
        assert_eq!(direct.0, 1.5);
        assert_eq!(direct.1, "2024-01-11");
        assert_eq!(direct.2.as_deref(), Some("Direktnotiz"));
        assert_eq!(direct.3, 1.25);
        assert_eq!(direct.4, "heft");
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM grades
                     WHERE class_id = {} AND exam_id IS NULL",
                    new.id
                )
            ),
            2
        );
        let individual_note: Option<String> = conn
            .query_row(
                "SELECT g.note FROM grades g JOIN students s ON s.id = g.student_id
                 WHERE g.class_id = ?1 AND g.exam_id IS NULL AND s.first_name = 'Ada'",
                [new.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(individual_note.as_deref(), Some("Einzelnotiz"));

        // Keine kopierte Zeile verweist noch auf eine Quell-ID.
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM grades g
                     WHERE g.class_id = {0}
                       AND (g.student_id IN (SELECT id FROM students WHERE class_id = 1)
                            OR (g.exam_id IS NOT NULL AND
                                g.exam_id IN (SELECT id FROM exams WHERE class_id = 1)))",
                    new.id
                )
            ),
            0
        );

        // Zeiterfassung und transiente Zeilen-Sperren werden nicht kopiert.
        assert_eq!(
            scalar_i64(
                &conn,
                &format!("SELECT COUNT(*) FROM time_entries WHERE class_id = {}", new.id)
            ),
            0
        );
        assert_eq!(
            scalar_i64(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM exam_row_locks l
                     JOIN exams e ON e.id = l.exam_id WHERE e.class_id = {}",
                    new.id
                )
            ),
            0
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM time_entries WHERE class_id = 1"),
            1
        );
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exam_row_locks"), 1);

        // Die Quelle bleibt inhaltlich unverändert.
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE class_id = 1"), 2);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE class_id = 1"), 4);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM task_points"), 8);
    }

    #[test]
    fn duplicate_class_with_active_source_documents_dashboard_aggregation() {
        let mut conn = seeded_archive_conn();
        // Klasse 2 aus dem Weg räumen, damit nur Quelle und Kopie aktiv sind.
        set_class_archived_impl(&mut conn, 2, true).unwrap();
        let new = duplicate_class_impl(&mut conn, 1, "10a", true, false, false).unwrap();

        let summary = dashboard_summary_impl(&conn, "2024-06-01").unwrap();
        assert_eq!(summary.classes.len(), 2);
        assert!(summary.classes.iter().any(|c| c.class_id == 1));
        assert!(summary.classes.iter().any(|c| c.class_id == new.id));
        // Dokumentierter Ist-Zustand: Das Dashboard aggregiert je aktiver Klassen-ID.
        // Die summierte Schülerzahl im Classes-Widget enthält daher beide Bestände;
        // upcoming/recent/grade_basis enthalten ebenfalls beide Datensätze. Eine
        // Deduplizierung wäre eine separate fachliche Entscheidung und wird hier nicht
        // stillschweigend in die Duplizierungs- oder Kennzahlenlogik eingebaut.
        assert_eq!(
            summary.classes.iter().map(|c| c.student_count).sum::<i64>(),
            4
        );
        assert_eq!(summary.grade_basis.len(), 2);
        assert!(summary.grade_basis.iter().all(|b| !b.kinds.is_empty()));
    }

    /// Seit Migration 0024 sind Klassennamen nicht mehr eindeutig: Umbenennen auf den
    /// Namen einer anderen Klasse (gleiches Fach eingeschlossen) und Wiederherstellen
    /// einer archivierten Klasse trotz Namensgleichheit sind erlaubt — die Klasse wird
    /// über ihre ID identifiziert.
    #[test]
    fn class_names_may_collide_on_rename_and_restore() {
        let mut conn = seeded_archive_conn();
        // Umbenennen auf den Namen der anderen Klasse (9b, gleiches Fach).
        let c = update_class_impl(&mut conn, 1, "9b", 1, 1).unwrap();
        assert_eq!(c.name, "9b");
        assert_eq!(c.id, 1);
        assert_eq!(scalar_i64(&conn, "SELECT COUNT(*) FROM classes WHERE name = '9b'"), 2);
        // Umbenennen auf den eigenen Namen (No-Op) funktioniert ebenfalls.
        let c = update_class_impl(&mut conn, 1, "9b", 1, 1).unwrap();
        assert_eq!(c.id, 1);
        // Archivieren und Wiederherstellen trotz Namensgleichheit.
        set_class_archived_impl(&mut conn, 1, true).unwrap();
        let restored = set_class_archived_impl(&mut conn, 1, false).unwrap();
        assert!(!restored.archived);
        assert_eq!(restored.name, "9b");
        // Zwei aktive Klassen mit gleichem Namen und gleichem Fach sind beide gelistet.
        let active = list_classes_impl(&conn, false).unwrap();
        assert_eq!(active.len(), 2);
        assert!(active.iter().all(|c| c.name == "9b" && c.subject_id == 1));
    }

    #[test]
    fn set_class_archived_toggles_flag_and_keeps_data_intact() {
        let mut conn = seeded_archive_conn();
        let archived = set_class_archived_impl(&mut conn, 1, true).unwrap();
        assert!(archived.archived);
        assert_eq!(archived.name, "10a");
        assert_eq!(archived.id, 1);
        // Reines Archivieren lässt alle Daten stehen.
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM students WHERE class_id = 1"),
            2
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM exams WHERE class_id = 1"),
            1
        );
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM grades WHERE class_id = 1"),
            2
        );
        // Liste blendet die archivierte Klasse im Default aus.
        let names: Vec<String> = list_classes_impl(&conn, false)
            .unwrap()
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names, vec!["9b".to_string()]);
        // Wiederherstellen setzt archived zurück auf 0.
        let restored = set_class_archived_impl(&mut conn, 1, false).unwrap();
        assert!(!restored.archived);
        let names: Vec<String> = list_classes_impl(&conn, false)
            .unwrap()
            .iter()
            .map(|c| c.name.clone())
            .collect();
        assert_eq!(names.len(), 2);
        // Unbekannte Klasse -> Fehler.
        assert!(
            set_class_archived_impl(&mut conn, 99, true)
                .unwrap_err()
                .contains("Keine Klasse mit der ID 99")
        );
    }

    #[test]
    fn dashboard_summary_excludes_archived_classes_everywhere() {
        let mut conn = seeded_archive_conn();
        // Klasse 2 "9b": 2 Schüler, eine vergangene unvollständige Leistung (1 von 2 Noten)
        // und eine zukünftige Leistung; dazu eine erfasste Note (recent).
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (3, 2, 'Grace', 'Hopper'), (4, 2, 'Edsger', 'Dijkstra')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (2, 2, '2024-01-05', 'Test', 1.0), (3, 2, '2024-12-02', 'Klausur', 1.0),
                    (4, 1, '2024-12-01', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (3, 2, 3, 2, 3.0, '2024-01-05')",
            [],
        )
        .unwrap();
        // Klasse 1 archivieren.
        set_class_archived_impl(&mut conn, 1, true).unwrap();

        let summary = dashboard_summary_impl(&conn, "2024-06-01").unwrap();
        // Klassenliste: nur die aktive 9b.
        assert_eq!(summary.classes.len(), 1);
        assert_eq!(summary.classes[0].name, "9b");
        assert_eq!(summary.classes[0].student_count, 2);
        // Anstehend: nur die zukünftige Leistung der aktiven Klasse (nicht die von 10a).
        assert_eq!(summary.upcoming_exams.len(), 1);
        assert_eq!(summary.upcoming_exams[0].class_name, "9b");
        // Unvollständig: Test der 9b (1 von 2 erfasst).
        assert_eq!(summary.incomplete_exams.len(), 1);
        assert_eq!(summary.incomplete_exams[0].entered, 1);
        assert_eq!(summary.incomplete_exams[0].total, 2);
        // Zuletzt erfasst: nur die Note der aktiven Klasse.
        assert_eq!(summary.recent_grades.len(), 1);
        assert_eq!(summary.recent_grades[0].class_name, "9b");
    }

    #[test]
    fn dashboard_summary_grade_basis_counts_mixed_per_class() {
        let conn = seeded_dashboard_conn();
        // Halbjahres-Feature deaktiviert (Default): alle Noten zählen, Label None.
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert_eq!(summary.grade_basis_label, None);
        assert_eq!(summary.grade_basis.len(), 2);
        // Gleiche Reihenfolge wie classes (10a, 10b).
        let a = &summary.grade_basis[0];
        assert_eq!(a.class_id, 1);
        // 10a: Noten je Leistungsart — Klausur 2 (Noten 1, 2 an KA 1), Test 1 (Note 3
        // an KA 2); kinds sortiert nach name. 2 Schüler.
        let a_kinds: Vec<(&str, i64)> = a.kinds.iter().map(|k| (k.name.as_str(), k.count)).collect();
        assert_eq!(a_kinds, vec![("Klausur", 2), ("Test", 1)]);
        assert_eq!(a.student_count, 2);
        let b = &summary.grade_basis[1];
        assert_eq!(b.class_id, 2);
        // 10b: eine Einzelnote heft (Grace, kein exam_id -> grade_type als Art), 1 Schüler.
        let b_kinds: Vec<(&str, i64)> = b.kinds.iter().map(|k| (k.name.as_str(), k.count)).collect();
        assert_eq!(b_kinds, vec![("heft", 1)]);
        assert_eq!(b.student_count, 1);
    }

    #[test]
    fn dashboard_summary_grade_basis_term_window_follows_today() {
        let mut conn = seeded_dashboard_conn();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();

        // Heute 2024-06-10 -> HJ2 (Default-Grenze 01-31: HJ2 = 01.02.–31.07.).
        // Zählen nur Noten mit grades.date im HJ2: Note 3 (2024-06-10, Test) und die
        // Heft-Note von Grace (2024-06-01); die Klausur-Noten 1/2 (2024-01-10, HJ1) nicht.
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert_eq!(summary.grade_basis_label.as_deref(), Some("Halbjahr 2"));
        let a = &summary.grade_basis[0];
        let a_kinds: Vec<(&str, i64)> = a.kinds.iter().map(|k| (k.name.as_str(), k.count)).collect();
        assert_eq!(a_kinds, vec![("Test", 1)]);
        let b = &summary.grade_basis[1];
        let b_kinds: Vec<(&str, i64)> = b.kinds.iter().map(|k| (k.name.as_str(), k.count)).collect();
        assert_eq!(b_kinds, vec![("heft", 1)]);

        // Heute 2024-11-15 -> HJ1 (August–Januar). Jetzt zählen nur die Klausur-Noten
        // 1/2 (2024-01-10, HJ1); Test-Note 3 (2024-06-10) und die Heft-Note (2024-06-01, HJ2) nicht.
        let summary = dashboard_summary_impl(&conn, "2024-11-15").unwrap();
        assert_eq!(summary.grade_basis_label.as_deref(), Some("Halbjahr 1"));
        let a = &summary.grade_basis[0];
        let a_kinds: Vec<(&str, i64)> = a.kinds.iter().map(|k| (k.name.as_str(), k.count)).collect();
        assert_eq!(a_kinds, vec![("Klausur", 2)]);
        assert!(summary.grade_basis[1].kinds.is_empty());

        // Grenztag: heute 2025-01-31 liegt noch im HJ1, 2025-02-01 im HJ2.
        let summary = dashboard_summary_impl(&conn, "2025-01-31").unwrap();
        assert_eq!(summary.grade_basis_label.as_deref(), Some("Halbjahr 1"));
        assert_eq!(summary.grade_basis[0].kinds[0].name, "Klausur");
        assert_eq!(summary.grade_basis[0].kinds[0].count, 2);
        let summary = dashboard_summary_impl(&conn, "2025-02-01").unwrap();
        assert_eq!(summary.grade_basis_label.as_deref(), Some("Halbjahr 2"));
        assert_eq!(summary.grade_basis[0].kinds[0].name, "Test");
        assert_eq!(summary.grade_basis[0].kinds[0].count, 1);
    }

    #[test]
    fn dashboard_summary_grade_basis_disabled_counts_all_grades() {
        let mut conn = seeded_dashboard_conn();
        // Explizit deaktiviert: kein Datumsfilter — Verhalten wie der Rest der App.
        crate::terms::save_term_settings(&conn, false, "01-31").unwrap();
        // Heute im HJ1: ohne Filter zählen trotzdem ALLE Noten (auch HJ2-Datum 2024-06-10).
        let summary = dashboard_summary_impl(&conn, "2024-11-15").unwrap();
        assert_eq!(summary.grade_basis_label, None);
        let a_kinds: Vec<(&str, i64)> = summary.grade_basis[0]
            .kinds
            .iter()
            .map(|k| (k.name.as_str(), k.count))
            .collect();
        assert_eq!(a_kinds, vec![("Klausur", 2), ("Test", 1)]);
        assert_eq!(summary.grade_basis[1].kinds[0].name, "heft");
        assert_eq!(summary.grade_basis[1].kinds[0].count, 1);
    }

    #[test]
    fn dashboard_summary_grade_basis_class_without_grades_is_all_zero() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        assert_eq!(summary.grade_basis.len(), 1);
        let g = &summary.grade_basis[0];
        assert_eq!(g.class_id, 1);
        assert!(g.kinds.is_empty());
        assert_eq!(g.student_count, 1);
    }

    #[test]
    fn dashboard_summary_upcoming_carries_has_tasks_input_mode_and_max_points() {
        let mut conn = seeded_dashboard_conn();
        // Leistung 5: input_mode 'direct', keine Aufgaben, kein max_points.
        // Leistung 6: input_mode 'points', max_points 20, eine Aufgabe.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode, max_points)
             VALUES (5, 1, '2024-06-12', 'Mündlich', 1.0, 'direct', NULL),
                    (6, 1, '2024-06-14', 'Klausur', 1.0, 'points', 20.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (exam_id, nr, title, max_points) VALUES (6, 1, 'A1', 10.0)",
            [],
        )
        .unwrap();
        let summary = dashboard_summary_impl(&conn, "2024-06-10").unwrap();
        let upcoming: Vec<i64> = summary.upcoming_exams.iter().map(|e| e.exam_id).collect();
        assert_eq!(upcoming, vec![2, 5, 6, 3]);
        let direct = &summary.upcoming_exams[1];
        assert_eq!(direct.exam_id, 5);
        assert_eq!(direct.input_mode, InputMode::Direct);
        assert_eq!(direct.max_points, None);
        assert!(!direct.has_tasks);
        let with_task = &summary.upcoming_exams[2];
        assert_eq!(with_task.exam_id, 6);
        assert_eq!(with_task.input_mode, InputMode::Points);
        assert_eq!(with_task.max_points, Some(20.0));
        assert!(with_task.has_tasks);
        // Seed-Leistungen ohne Aufgaben: has_tasks false, max_points NULL, Modus 'points'.
        let seeded = &summary.upcoming_exams[0];
        assert_eq!(seeded.exam_id, 2);
        assert_eq!(seeded.input_mode, InputMode::Points);
        assert_eq!(seeded.max_points, None);
        assert!(!seeded.has_tasks);
    }

    #[test]
    fn student_score_overview_reports_archived_flag_and_keeps_grades_visible() {
        let mut conn = seeded_archive_conn();
        let overview = student_score_overview_impl(&conn, 1, 1).unwrap();
        assert!(!overview.archived);
        set_class_archived_impl(&mut conn, 1, true).unwrap();
        let overview = student_score_overview_impl(&conn, 1, 1).unwrap();
        assert!(overview.archived);
        // Score-Seite der archivierten Klasse zeigt alle Noten weiter an.
        assert_eq!(overview.subject_id, 1);
        assert_eq!(overview.subject_name, "Mathe");
        assert_eq!(overview.exams.len(), 1);
        assert_eq!(overview.exams[0].value, Some(2.0));
        assert_eq!(overview.exams[0].points, vec![Some(30.0)]);
    }

    // ---------- Leistungs-Modell: input_mode + pro-Leistungs-Schwellen (Migration 0008) ----------

    #[test]
    fn input_mode_parsing_defaults_to_points() {
        assert_eq!(valid_input_mode(None).unwrap(), InputMode::Points);
        assert_eq!(
            valid_input_mode(Some("".to_string())).unwrap(),
            InputMode::Points
        );
        assert_eq!(
            valid_input_mode(Some("points".to_string())).unwrap(),
            InputMode::Points
        );
        assert_eq!(
            valid_input_mode(Some(" direct ".to_string())).unwrap(),
            InputMode::Direct
        );
        assert!(valid_input_mode(Some("manuell".to_string())).is_err());
    }

    #[test]
    fn exam_thresholds_are_only_stored_for_points_mode() {
        let s = noten_scheme();
        // 'grade'-Schema + 'points': Werte werden validiert und gespeichert.
        let (g1, g6) =
            valid_exam_thresholds(&s, InputMode::Points, Some(90.0), Some(10.0)).unwrap();
        assert_eq!(g1, Some(90.0));
        assert_eq!(g6, Some(10.0));
        // Gleich dem Schema-Default (97,5 / 0) -> NULL-Normalisierung.
        let (g1, g6) = valid_exam_thresholds(&s, InputMode::Points, Some(97.5), Some(0.0)).unwrap();
        assert_eq!(g1, None);
        assert_eq!(g6, None);
        // Ordnung „1 ab“ > „6 bis“ (effektiv, Default der anderen Seite greift):
        // 5 % für die 1 gegen 10 % für die 6 -> ungültig; 6 bis 99 % gegen Default 97,5 % -> ungültig.
        assert!(valid_exam_thresholds(&s, InputMode::Points, Some(5.0), Some(10.0)).is_err());
        assert!(valid_exam_thresholds(&s, InputMode::Points, None, Some(99.0)).is_err());
        // „1 ab 5 %“ gegen Default „6 bis 0 %“ ist formal gültig (5 > 0).
        assert_eq!(
            valid_exam_thresholds(&s, InputMode::Points, Some(5.0), None).unwrap(),
            (Some(5.0), None)
        );
        // Bereich 0..=100 und Endlichkeit.
        assert!(valid_exam_thresholds(&s, InputMode::Points, Some(-1.0), None).is_err());
        assert!(valid_exam_thresholds(&s, InputMode::Points, Some(100.5), None).is_err());
        assert!(valid_exam_thresholds(&s, InputMode::Points, Some(f64::NAN), None).is_err());
        // 'direct' -> immer NULL (Schwellen fachlich nicht relevant).
        let (g1, g6) =
            valid_exam_thresholds(&s, InputMode::Direct, Some(90.0), Some(10.0)).unwrap();
        assert_eq!((g1, g6), (None, None));
        // 'points'-Schema: Overrides werden für BEIDE Kinds validiert und gespeichert
        // (Freischaltung; Best/Worst-Anker). Schema-Defaults hier: 95 / 0.
        let p = kmk_bw_scheme();
        let (g1, g6) =
            valid_exam_thresholds(&p, InputMode::Points, Some(90.0), Some(10.0)).unwrap();
        assert_eq!((g1, g6), (Some(90.0), Some(10.0)));
        // Gleich dem Schema-Default (95 / 0) -> NULL-Normalisierung auch beim Punkte-Schema.
        let (g1, g6) = valid_exam_thresholds(&p, InputMode::Points, Some(95.0), Some(0.0)).unwrap();
        assert_eq!((g1, g6), (None, None));
        // Ordnung „Beste Note ab“ > „Schlechteste Note bis“ (effektiv):
        // 5 % gegen 10 % -> ungültig; Worst 99 % gegen Default-Best 95 % -> ungültig.
        let err = valid_exam_thresholds(&p, InputMode::Points, Some(5.0), Some(10.0))
            .unwrap_err();
        assert!(err.contains("Beste Note ab"), "Meldung: {err}");
        assert!(valid_exam_thresholds(&p, InputMode::Points, None, Some(99.0)).is_err());
        // Bereich 0..=100 auch beim Punkte-Schema.
        assert!(valid_exam_thresholds(&p, InputMode::Points, Some(-1.0), None).is_err());
        assert!(valid_exam_thresholds(&p, InputMode::Points, Some(100.5), None).is_err());
    }

    #[test]
    fn exam_effective_thresholds_applies_overrides_for_points_mode_both_kinds() {
        let s = noten_scheme();
        // Ohne Override: identisch zur Schema-Tabelle.
        let eff = exam_effective_thresholds(&s, InputMode::Points, None, None);
        assert_eq!(eff, s.thresholds);
        // Mit Override: reskaliert (Endpunkte 90 / 10).
        let eff = exam_effective_thresholds(&s, InputMode::Points, Some(90.0), Some(10.0));
        let p_of = |target: f64| {
            eff.iter()
                .find(|(v, _)| (v - target).abs() <= 1e-9)
                .unwrap()
                .1
        };
        assert!((p_of(1.0) - 90.0).abs() < 1e-12);
        assert!((p_of(6.0) - 10.0).abs() < 1e-12);
        // 'direct': Schema-Tabelle unverändert (dort wird nicht aus Punkten gerechnet).
        assert_eq!(
            exam_effective_thresholds(&s, InputMode::Direct, Some(90.0), Some(10.0)),
            s.thresholds
        );
        // 'points'-Schema: Overrides reskalieren jetzt AUCH hier (Freischaltung) —
        // Best/Worst-Konvention: beste Stufe 15 landet auf 90, schlechteste 0 auf 10.
        let p = kmk_bw_scheme();
        let eff = exam_effective_thresholds(&p, InputMode::Points, Some(90.0), Some(10.0));
        let p_of = |target: f64| {
            eff.iter()
                .find(|(v, _)| (v - target).abs() <= 1e-9)
                .unwrap()
                .1
        };
        assert!((p_of(15.0) - 90.0).abs() < 1e-12);
        assert!((p_of(0.0) - 10.0).abs() < 1e-12);
        // Ohne Override bleibt das Punkte-Schema bit-identisch (Nicht-Regression).
        assert_eq!(
            exam_effective_thresholds(&p, InputMode::Points, None, None),
            p.thresholds
        );
    }

    // ---------- Schwellen-Vorschau (preview_exam_thresholds) + Freischaltung der
    // Anker-Overrides für 'points'-Schemata ----------

    /// Wie `seeded_points_conn`, aber die Klasse nutzt das gegebene Notenschema
    /// (z. B. ID 2 = 'Punkte KMK-Standard', Kind 'points'; ID 3 = Aufrund-Variante).
    fn seeded_conn_with_scheme(scheme_id: i64) -> Connection {
        let conn = seeded_points_conn();
        conn.execute(
            "UPDATE classes SET grading_scheme_id = ?1 WHERE id = 1",
            params![scheme_id],
        )
        .unwrap();
        conn
    }

    #[test]
    fn preview_null_anchors_matches_default_flow_grade_scheme() {
        // NULL/NULL-Anker: projizierte Noten identisch zu den berechneten Noten des
        // Default-Flows ('grade'-Schema).
        let conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Default-Flow: Ada 40/40 = 100 % -> 1,0; Alan 15/40 = 37,5 % -> 4,0; Grace
        // unvollständig -> keine Note.
        let preview = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap();
        assert_eq!(preview.tasks_max_sum, 40.0);
        // Effektive Anker nach Schema-Default-Fallback: „1 ab 97,5 %“ / „6 bis 0 %“.
        assert!((preview.effective_grade1_from - 97.5).abs() < 1e-12);
        assert!((preview.effective_grade6_upto - 0.0).abs() < 1e-12);
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        // Ada: vollständig, Projektion == gespeicherte Note.
        assert_eq!(row(1).points_sum, Some(40.0));
        assert_eq!(row(1).percent, Some(100.0));
        assert_eq!(row(1).current_value, Some(1.0));
        assert_eq!(row(1).projected_value, Some(1.0));
        // Alan: vollständig, Projektion == gespeicherte Note.
        assert_eq!(row(2).points_sum, Some(15.0));
        assert!((row(2).percent.unwrap() - 37.5).abs() < 1e-12);
        assert_eq!(row(2).current_value, Some(4.0));
        assert_eq!(row(2).projected_value, Some(4.0));
        // Grace: nur Aufgabe 1 erfasst -> Punktesumme vorhanden, aber kein Prozent/
        // Projektion (unvollständig); keine gespeicherte Note.
        assert_eq!(row(3).points_sum, Some(20.0));
        assert_eq!(row(3).percent, None);
        assert_eq!(row(3).current_value, None);
        assert_eq!(row(3).projected_value, None);
        // Mitgeschrieben: alle drei haben mindestens einen Punktewert.
        assert_eq!(preview.mitgeschrieben, 3);
        // Notenspiegel alt == neu (NULL-Anker -> identische Projektion), beste Stufe zuerst.
        assert_eq!(preview.distribution_current, preview.distribution_projected);
        assert_eq!(preview.distribution_current.len(), 2);
        assert_eq!(preview.distribution_current[0].value, 1.0);
        assert_eq!(preview.distribution_current[0].count, 1);
        assert_eq!(preview.distribution_current[1].value, 4.0);
        assert_eq!(preview.distribution_current[1].count, 1);
        // Schnitt alt == neu: Mittel der gerundeten Noten (1,0 und 4,0) = 2,5.
        assert_eq!(preview.average_current, Some(2.5));
        assert_eq!(preview.average_projected, Some(2.5));
    }

    #[test]
    fn preview_null_anchors_matches_default_flow_points_scheme() {
        // NULL/NULL-Anker beim 'points'-Schema: Projektion == Default-Flow.
        let conn = seeded_conn_with_scheme(2); // 'Punkte KMK-Standard (15-0)', Kind 'points'
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Default: Ada 100 % -> 15 Punkte; Alan 37,5 % -> 3 Punkte (33-%-Schwelle inklusiv).
        assert_eq!(grade_value(&conn, 1, 1), Some(15.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(3.0));
        let preview = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap();
        // Effektive Anker: beste Stufe 15 ab 95 %, schlechteste Stufe 0 bis 0 %.
        assert!((preview.effective_grade1_from - 95.0).abs() < 1e-12);
        assert!((preview.effective_grade6_upto - 0.0).abs() < 1e-12);
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        assert_eq!(row(1).projected_value, Some(15.0));
        assert_eq!(row(1).current_value, Some(15.0));
        assert_eq!(row(2).projected_value, Some(3.0));
        assert_eq!(row(2).current_value, Some(3.0));
        assert_eq!(row(3).projected_value, None);
        assert_eq!(preview.distribution_current, preview.distribution_projected);
        // Spiegel 'points': größte Stufe zuerst -> 15 vor 3.
        assert_eq!(preview.distribution_projected[0].value, 15.0);
        assert_eq!(preview.distribution_projected[1].value, 3.0);
        // Schnitt: Mittel(15, 3) = 9.
        assert_eq!(preview.average_current, Some(9.0));
        assert_eq!(preview.average_projected, Some(9.0));
    }

    #[test]
    fn preview_override_changes_spread_and_average_plausibly() {
        // 'grade'-Schema: „6 bis 50 %“ (Worst-Anker hoch) -> schlechtere Noten.
        let conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        let preview = preview_exam_thresholds_impl(&conn, 1, None, Some(50.0)).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        // Alan (37,5 %): alle reskalierten Schwellen liegen über 37,5 % -> keine Stufe
        // erreicht -> schlechteste Note 6,0 (Default: 4,0).
        assert_eq!(row(2).projected_value, Some(6.0));
        // Ada (100 %) erreicht weiter die 1,0 (Best-Anker unverändert 97,5 %).
        assert_eq!(row(1).projected_value, Some(1.0));
        // Effektive Anker: Best = Schema-Default 97,5, Worst = 50.
        assert!((preview.effective_grade1_from - 97.5).abs() < 1e-12);
        assert!((preview.effective_grade6_upto - 50.0).abs() < 1e-12);
        // Spiegel ändert sich: projiziert {1,0: 1, 6,0: 1} statt {1,0: 1, 4,0: 1}.
        assert_eq!(preview.distribution_projected[1].value, 6.0);
        // Schnitt verschlechtert sich: Mittel(1,0; 6,0) = 3,5 statt 2,5.
        assert_eq!(preview.average_projected, Some(3.5));
        assert_eq!(preview.average_current, Some(2.5));
        // Kleinerer Best-Anker („1 ab 50 %“) -> bessere Noten (richtungsrichtig für 'grade').
        let conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        let preview = preview_exam_thresholds_impl(&conn, 1, Some(50.0), None).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        // Alan (37,5 %): reskalierte Tabelle -> beste erreichte Stufe 2,25 (Default: 4,0).
        assert_eq!(row(2).projected_value, Some(2.25));
        assert!(row(2).projected_value.unwrap() < 4.0); // 'grade': kleiner = besser
        // 'points'-Schema: kleinerer Best-Anker („15 ab 50 %“) -> bessere (höhere) Punkte.
        let conn = seeded_conn_with_scheme(2);
        let preview = preview_exam_thresholds_impl(&conn, 1, Some(50.0), None).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        // Alan (37,5 %): reskalierte Tabelle -> 10 Punkte (Default: 3).
        assert_eq!(row(2).projected_value, Some(10.0));
        assert!(row(2).projected_value.unwrap() > 3.0); // 'points': größer = besser
        // Ada (100 %) -> weiterhin Beststufe 15.
        assert_eq!(row(1).projected_value, Some(15.0));
        // Schlechterer Worst-Anker („0 bis 50 %“) -> Alan fällt auf die schlechteste Stufe 0.
        let conn = seeded_conn_with_scheme(2);
        let preview = preview_exam_thresholds_impl(&conn, 1, None, Some(50.0)).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        assert_eq!(row(2).projected_value, Some(0.0));
    }

    #[test]
    fn preview_bonus_points_above_100_percent_project_to_best_stage() {
        // Bonuspunkte über 100 % projizieren auf die beste Stufe (beide Kinds).
        let conn = seeded_points_conn();
        // Ada: Aufgabe 1 mit 27 statt max 25 (Bonus) -> Summe 42/40 = 105 %.
        conn.execute(
            "UPDATE task_points SET points = 27.0 WHERE task_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        let preview = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        assert!((row(1).percent.unwrap() - 105.0).abs() < 1e-12);
        assert_eq!(row(1).projected_value, Some(1.0)); // 'grade': Bestnote 1,0
        // 'points'-Schema: Beststufe 15.
        let conn = seeded_conn_with_scheme(2);
        conn.execute(
            "UPDATE task_points SET points = 27.0 WHERE task_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        let preview = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        assert!((row(1).percent.unwrap() - 105.0).abs() < 1e-12);
        assert_eq!(row(1).projected_value, Some(15.0));
    }

    #[test]
    fn preview_students_without_points_stay_out_of_average_and_spread() {
        // Schüler ohne jegliche Punkteerfassung: außen vor in Schnitt und Spiegel,
        // mitgeschrieben-Zähler korrekt.
        let conn = seeded_points_conn();
        // Vierter Schüler ohne JEGLICHE Punkteerfassung.
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name)
             VALUES (4, 1, 'Edsger', 'Dijkstra')",
            [],
        )
        .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        let preview = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap();
        let row = |id: i64| preview.rows.iter().find(|r| r.student_id == id).unwrap();
        // Kein Punktewert -> keine Punktesumme, kein Prozent, keine Projektion, keine Note.
        assert_eq!(row(4).points_sum, None);
        assert_eq!(row(4).percent, None);
        assert_eq!(row(4).projected_value, None);
        assert_eq!(row(4).current_value, None);
        // mitgeschrieben zählt nur Schüler MIT Punktesumme: Ada, Alan, Grace (unvollständig,
        // aber mit erfasstem Wert) = 3 von 4 Schülern.
        assert_eq!(preview.mitgeschrieben, 3);
        assert_eq!(preview.rows.len(), 4);
        // Schnitt nur über die Schüler MIT Wert: Mittel(1,0; 4,0) = 2,5.
        assert_eq!(preview.average_current, Some(2.5));
        assert_eq!(preview.average_projected, Some(2.5));
        // Spiegel: nur 2 Stufen, je 1 Schüler.
        assert_eq!(preview.distribution_projected.len(), 2);
        assert!(preview.distribution_projected.iter().all(|c| c.count == 1));
    }

    #[test]
    fn preview_rejects_invalid_anchors() {
        // Ungültige Anker (Bereich, g1 <= g6) -> Err mit deutscher Meldung.
        let conn = seeded_points_conn();
        assert!(preview_exam_thresholds_impl(&conn, 1, Some(-1.0), None).is_err());
        assert!(preview_exam_thresholds_impl(&conn, 1, Some(100.5), None).is_err());
        assert!(preview_exam_thresholds_impl(&conn, 1, Some(f64::NAN), None).is_err());
        assert!(preview_exam_thresholds_impl(&conn, 1, Some(5.0), Some(10.0)).is_err());
        let err = preview_exam_thresholds_impl(&conn, 1, Some(5.0), Some(10.0)).unwrap_err();
        assert!(err.contains("1 ab"), "Meldung: {err}");
        // Gleiche Regeln beim 'points'-Schema (Best/Worst-Labels in der Meldung).
        let conn = seeded_conn_with_scheme(2);
        let err = preview_exam_thresholds_impl(&conn, 1, Some(5.0), Some(10.0)).unwrap_err();
        assert!(err.contains("Beste Note ab"), "Meldung: {err}");
        assert!(preview_exam_thresholds_impl(&conn, 1, Some(101.0), None).is_err());
    }

    #[test]
    fn preview_rejects_wrong_input_mode_missing_tasks_and_unknown_exam() {
        // input_mode != 'points' -> Err.
        let conn = seeded_direct_conn();
        let err = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap_err();
        assert!(err.contains("points"), "Meldung: {err}");
        // Leistung ohne Aufgaben (tasks_max_sum = 0) -> Err.
        let conn = seeded_points_conn();
        conn.execute("DELETE FROM task_points", []).unwrap();
        conn.execute("DELETE FROM exam_tasks WHERE exam_id = 1", [])
            .unwrap();
        let err = preview_exam_thresholds_impl(&conn, 1, None, None).unwrap_err();
        assert!(err.contains("Maximum"), "Meldung: {err}");
        // Unbekannte Leistung -> Err.
        let conn = seeded_points_conn();
        assert!(preview_exam_thresholds_impl(&conn, 999, None, None).is_err());
    }

    #[test]
    fn recompute_points_scheme_with_persisted_anchors_rescales_linearly() {
        // Freischaltung: Punkte-Schema mit persistierten Ankern -> Recalc liefert die
        // korrekt reskalierten Noten (Best/Worst-Anker auf 15 bzw. 0, Zwischenstufen
        // linear, Rundung des Schemas beachtet).
        let conn = seeded_conn_with_scheme(3); // 'Punkte (15–0, Aufrunden)', ceil
        // Persistierte Anker: „15 ab 90 %“, „0 bis 5 %“ (Best/Worst).
        conn.execute(
            "UPDATE exams SET grade1_from = 90.0, grade6_upto = 5.0 WHERE id = 1",
            [],
        )
        .unwrap();
        // Alan auf 29,1 % bringen (Summe 11,64 von 40): ceil(29,1) = 30.
        conn.execute(
            "UPDATE task_points SET points = 7.64 WHERE task_id = 1 AND student_id = 2",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE task_points SET points = 4.0 WHERE task_id = 2 AND student_id = 2",
            [],
        )
        .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Reskalierte Tabelle (Spanne 95): Stufe 15 @ 90, Stufe 0 @ 5, linear dazwischen.
        // Alan: ceil(29,1) = 30 -> Stufe 2 @ 5 + 85*27/95 = 29,16 erreicht (30 >= 29,16),
        // Stufe 3 @ 34,53 nicht -> 2 Punkte. Ohne Aufrunden wäre 29,1 < 29,16 -> 1 Punkt:
        // beweist, dass die Rundung des Schemas auf der reskalierten Tabelle greift.
        assert_eq!(grade_value(&conn, 1, 2), Some(2.0));
        // Ada: 100 % -> Beststufe 15 (Best-Anker 90 erreicht).
        assert_eq!(grade_value(&conn, 1, 1), Some(15.0));
        // Grace: unvollständig -> keine Note.
        assert_eq!(grade_value(&conn, 1, 3), None);
        // Zwischenstufen linear: direkte Prüfung der effektiven Tabelle.
        let scheme = class_scheme(&conn, 1).unwrap();
        let eff = exam_effective_thresholds(&scheme, InputMode::Points, Some(90.0), Some(5.0));
        let p_of = |target: f64| {
            eff.iter()
                .find(|(v, _)| (v - target).abs() <= 1e-9)
                .unwrap()
                .1
        };
        assert!((p_of(15.0) - 90.0).abs() < 1e-12); // Best-Anker landet auf Stufe 15
        assert!((p_of(0.0) - 5.0).abs() < 1e-12); // Worst-Anker landet auf Stufe 0
        // Linear: Stufe 10 (Schema 70 %) -> 5 + 85 * 70/95.
        assert!((p_of(10.0) - (5.0 + 85.0 * 70.0 / 95.0)).abs() < 1e-9);
    }

    #[test]
    fn recompute_points_scheme_without_anchors_keeps_default_flow() {
        // Nicht-Regression: ohne Anker bleibt der Default-Flow unverändert ('points'-Schema).
        let conn = seeded_conn_with_scheme(2);
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Ada 100 % -> 15; Alan 37,5 % -> 3 (33-%-Schwelle inklusiv); Grace keine Note.
        assert_eq!(grade_value(&conn, 1, 1), Some(15.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(3.0));
        assert_eq!(grade_value(&conn, 1, 3), None);
        // Anker exakt auf den Schema-Defaults (95 / 0) verhalten sich identisch
        // (effective_thresholds liefert bei Default-Gleichstand die Originaltabelle).
        conn.execute(
            "UPDATE exams SET grade1_from = 95.0, grade6_upto = 0.0 WHERE id = 1",
            [],
        )
        .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(15.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(3.0));
    }

    #[test]
    fn recompute_uses_exam_threshold_overrides_for_points_grade_exams() {
        let conn = seeded_points_conn();
        // Alan: 15/40 = 37,5 % -> Default-Note 4,0 (Grenze inklusiv).
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
        // Override „6 bis 50 %“: 37,5 % liegt unter allen reskalierten Schwellen -> 6,0.
        conn.execute("UPDATE exams SET grade6_upto = 50.0 WHERE id = 1", [])
            .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 2), Some(6.0));
        // Ada: 40/40 = 100 % -> weiter 1,0 (Override ändert die Bestnote nicht).
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        // Override zurücknehmen -> wieder Default-Verhalten.
        conn.execute("UPDATE exams SET grade6_upto = NULL WHERE id = 1", [])
            .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
    }

    #[test]
    fn recompute_is_noop_for_direct_exams_and_keeps_manual_grades() {
        let conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        // Modus-Wechsel auf 'direct' (wie update_exam): task_points bleiben in der DB,
        // werden aber nicht mehr verwendet.
        conn.execute(
            "UPDATE exams SET input_mode = 'direct', max_points = NULL, grade1_from = NULL, grade6_upto = NULL WHERE id = 1",
            [],
        )
        .unwrap();
        assert_eq!(
            scalar_i64(&conn, "SELECT COUNT(*) FROM task_points"),
            5,
            "task_points bleiben bei Modus-Wechsel erhalten (ungenutzt)"
        );
        // Manuelle direkte Note setzen (wie set_grade) und Recompute laufen lassen.
        conn.execute(
            "UPDATE grades SET value = 2.5 WHERE exam_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Recompute für 'direct' ist ein No-Op: manuelle Note bleibt, auch mit Punkten.
        assert_eq!(grade_value(&conn, 1, 1), Some(2.5));
        // Auch bei fehlenden Punkten wird die direkte Note nicht entfernt.
        conn.execute(
            "DELETE FROM task_points WHERE task_id = 2 AND student_id = 1",
            [],
        )
        .unwrap();
        recompute_exam_grade(&conn, 1, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 1), Some(2.5));
    }

    #[test]
    fn exam_point_overview_reflects_mode_overrides_and_effective_grades() {
        let conn = seeded_points_conn();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.input_mode, InputMode::Points);
        assert_eq!(o.grade1_from, None);
        assert_eq!(o.grade6_upto, None);
        // Alan: 15/40 = 37,5 % -> 4,0 ohne Override (Grenze inklusiv).
        let alan = o.rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(alan.sum, Some(15.0));
        assert_eq!(alan.grade, Some(4.0));

        // Override „1 ab 90 %“: 37,5 % -> reskalierte Tabelle -> weiterhin 4,0.
        conn.execute("UPDATE exams SET grade1_from = 90.0 WHERE id = 1", [])
            .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade1_from, Some(90.0));
        let alan = o.rows.iter().find(|r| r.student_id == 2).unwrap();
        // 90-%-Skala: p_eff(4,0) = 90 * 37,5/97,5 = 34,6 < 37,5 -> 4,0 erreicht;
        // p_eff(3,75) = 90 * 42,5/97,5 = 39,2 > 37,5 -> 3,75 nicht erreicht -> 4,0.
        assert_eq!(alan.grade, Some(4.0));
        // Ada 100 % -> weiter 1,0.
        let ada = o.rows.iter().find(|r| r.student_id == 1).unwrap();
        assert_eq!(ada.grade, Some(1.0));

        // 'direct': Modus und NULL-Overrides werden gemeldet, Raster bleibt lesbar.
        conn.execute("UPDATE exams SET input_mode = 'direct' WHERE id = 1", [])
            .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.input_mode, InputMode::Direct);
    }

    /// „Note bei 50 % der Punkte“ (grade_at_half_points): über dieselbe Umrechnung wie die
    /// Schüler-Note gerechnet (effektive Schwellen + Rundung des Schemas); im Punkte-Modus
    /// mit mindestens einer Aufgabe immer über die Hälfte der Aufgaben-Summe (effektiver
    /// Nenner = tasks_max_sum, exams.max_points wird nicht mehr gelesen), sonst None
    /// (Frontend: keine Anzeige/„–“).
    #[test]
    fn exam_point_overview_grade_at_half_points() {
        let conn = seeded_points_conn();
        // 40 Punkte Aufgaben-Summe -> Hälfte = 20 Punkte = 50 % -> Note 3,5 (Seed-Schema „Noten (1-6)“).
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, Some(3.5));

        // (a) exams.max_points NULL, zwei Aufgaben à 5 P -> Some(Hälfte von 10 P = 50 % -> 3,5).
        conn.execute("UPDATE exams SET max_points = NULL WHERE id = 1", [])
            .unwrap();
        conn.execute("UPDATE exam_tasks SET max_points = 5.0 WHERE id IN (1, 2)", [])
            .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, Some(3.5));

        // (b) exams.max_points abweichend gesetzt (40), Aufgaben summieren 10 -> Kachel UND
        // Schüler-Noten nutzen beide den effektiven Nenner 10 (kein Splitting mehr):
        // Kachel = Note bei 5/10 = 50 % -> 3,5; Alan mit 10/10 = 100 % -> 1,0 (statt 10/40 = 25 % -> 4,75).
        conn.execute("UPDATE exams SET max_points = 40.0 WHERE id = 1", [])
            .unwrap();
        conn.execute(
            "UPDATE task_points SET points = 5.0 WHERE task_id IN (1, 2) AND student_id = 2",
            [],
        )
        .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, Some(3.5));
        let alan = o.rows.iter().find(|r| r.student_id == 2).unwrap();
        assert_eq!(alan.sum, Some(10.0));
        assert_eq!(alan.grade, Some(1.0));
        // Dasselbe gilt für den gespeicherten Noten-Recompute (gleicher Helper, gleicher Nenner).
        recompute_all_exam_grades(&conn, 1).unwrap();
        assert_eq!(grade_value(&conn, 1, 2), Some(1.0));

        // (c) Keine Aufgaben -> None (keine Anzeige).
        let conn = seeded_direct_conn();
        conn.execute("UPDATE exams SET input_mode = 'points' WHERE id = 1", [])
            .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, None);

        // (d) 'direct' und 'average' -> None (kein Punktesystem -> Kennzahl sinnlos).
        let conn = seeded_direct_conn();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, None);
        let conn = seeded_average_conn();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(o.grade_at_half_points, None);
    }

    /// Migration 0013: row_state in der Punkte-Übersicht (locked > complete > incomplete)
    /// und idempotentes Sperren über lock_exam_rows_impl.
    #[test]
    fn exam_point_overview_row_state_and_lock_exam_rows() {
        let mut conn = seeded_points_conn();
        // Ohne Sperren: Ada/Alan vollständig (complete), Grace unvollständig (incomplete).
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        let state_of = |id: i64| {
            o.rows
                .iter()
                .find(|r| r.student_id == id)
                .unwrap()
                .row_state
        };
        assert_eq!(state_of(1), RowState::Complete);
        assert_eq!(state_of(2), RowState::Complete);
        assert_eq!(state_of(3), RowState::Incomplete);

        // Sperren (idempotent): doppeltes Sperren ändert nichts.
        lock_exam_rows_impl(&mut conn, 1, &[1, 2]).unwrap();
        lock_exam_rows_impl(&mut conn, 1, &[1, 2]).unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        let state_of = |id: i64| {
            o.rows
                .iter()
                .find(|r| r.student_id == id)
                .unwrap()
                .row_state
        };
        assert_eq!(state_of(1), RowState::Locked);
        assert_eq!(state_of(2), RowState::Locked);
        assert_eq!(state_of(3), RowState::Incomplete);

        // Unbekannte Leistung -> Fehler; unbekannter Schüler -> FK-Fehler.
        assert!(lock_exam_rows_impl(&mut conn, 99, &[1]).is_err());
        assert!(lock_exam_rows_impl(&mut conn, 1, &[99]).is_err());

        // Leistungen ohne Aufgaben: Vollständigkeit = gesetzte Note (grades).
        let mut conn = seeded_direct_conn();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        let state_of = |id: i64| {
            o.rows
                .iter()
                .find(|r| r.student_id == id)
                .unwrap()
                .row_state
        };
        assert_eq!(state_of(1), RowState::Complete);
        assert_eq!(state_of(2), RowState::Incomplete);
        lock_exam_rows_impl(&mut conn, 1, &[1]).unwrap();
        let o = exam_point_overview_impl(&conn, 1).unwrap();
        assert_eq!(
            o.rows
                .iter()
                .find(|r| r.student_id == 1)
                .unwrap()
                .row_state,
            RowState::Locked
        );
    }

    #[test]
    fn exam_grade_average_uses_only_grades_of_the_exam() {
        let conn = seeded_points_conn();
        // Noch keine Noten -> None (Frontend zeigt Platzhalter statt NaN/0).
        assert_eq!(exam_grade_average_impl(&conn, 1).unwrap(), None);
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Ada 1,0 und Alan 4,0 -> Schnitt 2,5; Grace ohne Note zählt nicht.
        let avg = exam_grade_average_impl(&conn, 1).unwrap();
        assert!((avg.unwrap() - 2.5).abs() < 1e-9);

        // Unbekannte Leistung -> Fehler.
        assert!(exam_grade_average_impl(&conn, 99).is_err());

        // 'direct': dieselbe Berechnung über die direkt erfassten Noten; Einzelnoten
        // (exam_id NULL) fließen nicht ein.
        let conn = seeded_direct_conn();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, grade_type)
             VALUES (1, 1, 1, 2.0, '2024-01-10', 'muendlich'),
                    (1, 2, 1, 3.0, '2024-01-10', 'muendlich'),
                    (1, 3, NULL, 5.0, '2024-01-11', 'heft')",
            [],
        )
        .unwrap();
        let avg = exam_grade_average_impl(&conn, 1).unwrap();
        assert!((avg.unwrap() - 2.5).abs() < 1e-9);
        // Ohne Noten zur Leistung -> None.
        let conn = seeded_direct_conn();
        assert_eq!(exam_grade_average_impl(&conn, 1).unwrap(), None);
    }

    #[test]
    fn class_overview_columns_carry_input_mode() {
        let conn = seeded_points_conn();
        conn.execute("INSERT INTO exams (id, class_id, date, kind, input_mode) VALUES (2, 1, '2024-02-01', 'Mündlich', 'direct')", [])
            .unwrap();
        let overview = class_overview_impl_excluded(&conn, 1, None).unwrap();
        let col1 = overview.columns.iter().find(|c| c.exam_id == 1).unwrap();
        let col2 = overview.columns.iter().find(|c| c.exam_id == 2).unwrap();
        assert_eq!(col1.input_mode, InputMode::Points);
        assert_eq!(col2.input_mode, InputMode::Direct);
    }

    #[test]
    fn student_score_overview_marks_direct_exams() {
        let conn = seeded_points_conn();
        conn.execute("UPDATE exams SET input_mode = 'direct' WHERE id = 1", [])
            .unwrap();
        let overview = student_score_overview_impl(&conn, 1, 1).unwrap();
        assert_eq!(overview.exams[0].input_mode, InputMode::Direct);
        // Direkt erfasste Note bleibt sichtbar.
        assert_eq!(overview.exams[0].value, None);
    }

    // ---------- Migration 0010: Fach auf Klassenebene + Farbsystem ----------

    #[test]
    fn hex_color_validation_normalizes_and_rejects_bad_input() {
        assert_eq!(valid_hex_color(None, "Farbe").unwrap(), None);
        assert_eq!(valid_hex_color(Some("   ".into()), "Farbe").unwrap(), None);
        assert_eq!(
            valid_hex_color(Some("#A1B2C3".into()), "Farbe").unwrap(),
            Some("#a1b2c3".to_string())
        );
        assert_eq!(
            valid_hex_color(Some("#e11d48".into()), "Farbe").unwrap(),
            Some("#e11d48".to_string())
        );
        for bad in ["#fff", "#12345", "#1234567", "rot", "123456", "#12345g"] {
            assert!(valid_hex_color(Some(bad.into()), "Farbe").is_err(), "bad: {bad}");
        }
        assert_eq!(required_hex_color(Some("#ABCDEF".into())).unwrap(), "#abcdef");
        assert!(required_hex_color(None).is_err());
        assert!(required_hex_color(Some("blau".into())).is_err());
        // Die Palette ist valide (Spiegel zu src/lib/class-colors.ts).
        for c in COLOR_PALETTE {
            assert_eq!(required_hex_color(Some(c.to_string())).unwrap(), c);
        }
    }

    #[test]
    fn add_class_requires_existing_subject_and_validates_color() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name, color) VALUES (1, 'Mathe', '#2563eb')", [])
            .unwrap();

        // subject_id Pflicht: unbekanntes Fach -> Fehler.
        let err = add_class_impl(&mut conn, "10a", 99, None, None).unwrap_err();
        assert!(err.contains("Kein Fach mit der ID 99"), "Meldung: {err}");
        // Ungültige Farbe -> Fehler.
        assert!(add_class_impl(&mut conn, "10a", 1, None, Some("rot".into())).is_err());
        // Ohne Farbe (NULL = Fachfarbe) und mit Override anlegen.
        let c1 = add_class_impl(&mut conn, "10a", 1, None, None).unwrap();
        assert_eq!(c1.subject_id, 1);
        assert_eq!(c1.color, None);
        let c2 = add_class_impl(&mut conn, "10a-M", 1, None, Some("#E11D48".into())).unwrap();
        assert_eq!(c2.color.as_deref(), Some("#e11d48"));
        // Gleicher Name im selben Fach ist seit Migration 0024 erlaubt (Klasse wird
        // über ihre ID identifiziert, nicht über den Namen).
        let c3 = add_class_impl(&mut conn, "10a", 1, None, None).unwrap();
        assert_ne!(c3.id, c1.id);
        // list_classes liefert subject_id + color mit.
        let classes = list_classes_impl(&conn, false).unwrap();
        assert_eq!(classes.len(), 3);
        assert!(classes.iter().all(|c| c.subject_id == 1));
        assert_eq!(classes.iter().find(|c| c.name == "10a-M").unwrap().color.as_deref(), Some("#e11d48"));
    }

    #[test]
    fn update_class_changes_subject_and_update_class_color_sets_and_resets_override() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute(
            "INSERT INTO subjects (id, name, color) VALUES (1, 'Mathe', '#2563eb'), (2, 'Deutsch', '#e11d48')",
            [],
        )
        .unwrap();
        let c = add_class_impl(&mut conn, "10a", 1, None, None).unwrap();

        // Fachwechsel über update_class (bestehende Leistungen/Noten bleiben unberührt).
        let c = update_class_impl(&mut conn, c.id, "10a", 2, 1).unwrap();
        assert_eq!(c.subject_id, 2);
        assert_eq!(c.color, None);
        // Unbekanntes Fach -> Fehler, Klasse unverändert.
        assert!(update_class_impl(&mut conn, c.id, "10a", 99, 1).is_err());
        assert_eq!(load_class(&conn, c.id).unwrap().subject_id, 2);

        // Farbübersteuerung setzen, lesen, auf Fachfarbe zurücksetzen (NULL).
        let c = update_class_color_impl(&mut conn, c.id, Some("#16a34a".into())).unwrap();
        assert_eq!(c.color.as_deref(), Some("#16a34a"));
        assert!(update_class_color_impl(&mut conn, c.id, Some("kaputt".into())).is_err());
        assert_eq!(load_class(&conn, c.id).unwrap().color.as_deref(), Some("#16a34a"));
        let c = update_class_color_impl(&mut conn, c.id, None).unwrap();
        assert_eq!(c.color, None);
        // Unbekannte Klasse -> Fehler.
        assert!(update_class_color_impl(&mut conn, 999, None).is_err());
    }

    /// Schema-Wechsel über update_class: die grades-Zeilen der Klasse werden in derselben
    /// Transaktion neu berechnet (Noten 1-6 -> KMK-Punkte 15-0: 100 % -> 15 P, 37,5 % -> 3 P).
    #[test]
    fn update_class_recomputes_grades_when_grading_scheme_changes() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Schema 1 (Noten 1-6): Ada 40/40 = 100 % -> 1,0; Alan 15/40 = 37,5 % -> 4,0;
        // Grace unvollständig -> keine Note.
        assert_eq!(grade_value(&conn, 1, 1), Some(1.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
        assert_eq!(grade_value(&conn, 1, 3), None);

        // Schema-Wechsel auf Punkte-Schema 2 (KMK 15-0) über update_class.
        let c = update_class_impl(&mut conn, 1, "10a", 1, 2).unwrap();
        assert_eq!(c.grading_scheme_id, 2);
        // Noten konsistent zum neuen Schema: 100 % -> 15 Punkte, 37,5 % -> 3 Punkte.
        assert_eq!(grade_value(&conn, 1, 1), Some(15.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(3.0));
        assert_eq!(grade_value(&conn, 1, 3), None);
    }

    /// Kontrollfall: update_class OHNE Schema-Wechsel darf keinen Recompute auslösen —
    /// eine manuell verzerrte Note bleibt unverändert.
    #[test]
    fn update_class_without_scheme_change_leaves_grades_untouched() {
        let mut conn = seeded_points_conn();
        recompute_all_exam_grades(&conn, 1).unwrap();
        // Manuell verzerrte Note (Ada hätte berechnet 1,0): ohne Schema-Wechsel darf
        // kein Recompute laufen.
        conn.execute(
            "UPDATE grades SET value = 5.0 WHERE exam_id = 1 AND student_id = 1",
            [],
        )
        .unwrap();

        let c = update_class_impl(&mut conn, 1, "10a umbenannt", 1, 1).unwrap();
        assert_eq!(c.name, "10a umbenannt");
        assert_eq!(c.grading_scheme_id, 1);
        // Noten unverändert (verzerrte 5,0 bleibt, kein Recompute).
        assert_eq!(grade_value(&conn, 1, 1), Some(5.0));
        assert_eq!(grade_value(&conn, 1, 2), Some(4.0));
        assert_eq!(grade_value(&conn, 1, 3), None);
    }

    #[test]
    fn subject_commands_validate_color_and_subject_list_carries_it() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        // color ist Pflicht und hex-validiert.
        assert!(add_subject_impl(&mut conn, "Mathe", None).is_err());
        assert!(add_subject_impl(&mut conn, "Mathe", Some("blau".into())).is_err());
        let s = add_subject_impl(&mut conn, "Mathe", Some("#2563EB".into())).unwrap();
        assert_eq!(s.color, "#2563eb");
        // update_subject ändert Name + Farbe.
        let s = update_subject_impl(&mut conn, s.id, "Mathe neu", Some("#e11d48".into())).unwrap();
        assert_eq!(s.name, "Mathe neu");
        assert_eq!(s.color, "#e11d48");
        assert!(update_subject_impl(&mut conn, s.id, "X", Some("#12345".into())).is_err());
        assert!(update_subject_impl(&mut conn, 99, "X", Some("#123456".into())).is_err());
        // list_subjects liefert die Farbe mit.
        let subjects = list_subjects_impl(&conn).unwrap();
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].color, "#e11d48");
    }

    /// Hilfs-DB: frische Migration (exam_kinds ist mit den 6 Defaults geseeded), plus
    /// Klasse + Fach + eine Leistung mit kind 'Klausur'.
    fn seeded_exam_kinds_conn() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn exam_kinds_are_seeded_and_sorted_by_sort_order_then_name() {
        let conn = seeded_exam_kinds_conn();
        let kinds = list_exam_kinds_impl(&conn).unwrap();
        let names: Vec<&str> = kinds.iter().map(|k| k.name.as_str()).collect();
        // Exakt die bisherige Festwertliste in derselben Reihenfolge (sort_order 0..5).
        assert_eq!(
            names,
            vec!["Klausur", "Test", "Mündlich", "Referat", "Hausaufgabe", "Sonstiges"]
        );
        let orders: Vec<i64> = kinds.iter().map(|k| k.sort_order).collect();
        assert_eq!(orders, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn create_exam_kind_appends_at_the_end_and_validates_name() {
        let mut conn = seeded_exam_kinds_conn();
        // Leer/zu lang -> Fehler.
        assert!(create_exam_kind_impl(&mut conn, "   ", None).is_err());
        assert!(create_exam_kind_impl(&mut conn, &"x".repeat(51), None).is_err());
        // Icon-Schlüssel zu lang -> Fehler.
        assert!(create_exam_kind_impl(&mut conn, "Ok", Some("i".repeat(51))).is_err());
        // Dublette -> Fehler.
        assert!(create_exam_kind_impl(&mut conn, "Klausur", None).is_err());
        // Neu: landet hinten mit MAX(sort_order)+1.
        let k = create_exam_kind_impl(&mut conn, "  Projekt  ", Some("star".into())).unwrap();
        assert_eq!(k.name, "Projekt");
        assert_eq!(k.sort_order, 6);
        assert_eq!(k.icon.as_deref(), Some("star"));
        let kinds = list_exam_kinds_impl(&conn).unwrap();
        assert_eq!(kinds.len(), 7);
        assert_eq!(kinds.last().unwrap().name, "Projekt");
    }

    #[test]
    fn update_exam_kind_renames_and_cascades_to_existing_exams() {
        let mut conn = seeded_exam_kinds_conn();
        let klausur = list_exam_kinds_impl(&conn)
            .unwrap()
            .into_iter()
            .find(|k| k.name == "Klausur")
            .unwrap();
        // Rename: exams.kind wird in derselben Transaktion mitgezogen.
        let renamed = update_exam_kind_impl(&mut conn, klausur.id, "Klassenarbeit", 0, None).unwrap();
        assert_eq!(renamed.name, "Klassenarbeit");
        let exam_kind: String = conn
            .query_row("SELECT kind FROM exams WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(exam_kind, "Klassenarbeit");
        // Sortierung änderbar; negative Sortierung -> Fehler.
        assert!(update_exam_kind_impl(&mut conn, klausur.id, "Klassenarbeit", -1, None).is_err());
        let reordered = update_exam_kind_impl(&mut conn, klausur.id, "Klassenarbeit", 9, Some("award".into())).unwrap();
        assert_eq!(reordered.sort_order, 9);
        assert_eq!(reordered.icon.as_deref(), Some("award"));
        // Icon kann auch zurückgesetzt werden (NULL = Standard-Icon).
        let cleared = update_exam_kind_impl(&mut conn, klausur.id, "Klassenarbeit", 9, None).unwrap();
        assert_eq!(cleared.icon, None);
        let kinds = list_exam_kinds_impl(&conn).unwrap();
        assert_eq!(kinds.last().unwrap().name, "Klassenarbeit");
        // Rename auf vorhandenen Namen -> Fehler; unbekannte ID -> Fehler.
        assert!(update_exam_kind_impl(&mut conn, klausur.id, "Test", 0, None).is_err());
        assert!(update_exam_kind_impl(&mut conn, 999, "Neu", 0, None).is_err());
    }

    #[test]
    fn delete_exam_kind_refuses_when_exams_reference_it() {
        let mut conn = seeded_exam_kinds_conn();
        let klausur = list_exam_kinds_impl(&conn)
            .unwrap()
            .into_iter()
            .find(|k| k.name == "Klausur")
            .unwrap();
        // In-Use: Leistung mit kind 'Klausur' existiert -> Löschung verweigert, mit Anzahl.
        let err = delete_exam_kind_impl(&mut conn, klausur.id).unwrap_err();
        assert!(
            err.contains("Klausur") && err.contains('1'),
            "Fehlermeldung soll Art und Anzahl nennen: {err}"
        );
        assert!(exam_kind_exists(&conn, klausur.id).unwrap());
        // Art ohne Referenzen löschbar; unbekannte ID -> Fehler.
        let test = list_exam_kinds_impl(&conn)
            .unwrap()
            .into_iter()
            .find(|k| k.name == "Test")
            .unwrap();
        delete_exam_kind_impl(&mut conn, test.id).unwrap();
        assert!(!exam_kind_exists(&conn, test.id).unwrap());
        assert!(delete_exam_kind_impl(&mut conn, 999).is_err());
    }

    #[test]
    fn reorder_subjects_sets_sort_order_to_position_index() {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::migrations::migrations()
            .to_latest(&mut conn)
            .unwrap();
        let a = add_subject_impl(&mut conn, "Mathe", Some("#2563eb".into())).unwrap();
        let b = add_subject_impl(&mut conn, "Deutsch", Some("#e11d48".into())).unwrap();
        let c = add_subject_impl(&mut conn, "Englisch", Some("#16a34a".into())).unwrap();
        // Ausgang: Anlage-Reihenfolge (MAX+1) — Mathe, Deutsch, Englisch.
        let ids = |v: &[Subject]| v.iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(&list_subjects_impl(&conn).unwrap()), vec![a.id, b.id, c.id]);
        // Umkehrung: sort_order = Positionsindex 0..n, in einer Transaktion.
        reorder_sort_order_tx(&mut conn, "subjects", &[c.id, b.id, a.id]).unwrap();
        let subjects = list_subjects_impl(&conn).unwrap();
        assert_eq!(ids(&subjects), vec![c.id, b.id, a.id]);
        let orders: Vec<i64> = subjects.iter().map(|s| s.sort_order).collect();
        assert_eq!(orders, vec![0, 1, 2]);
        // Idempotent: erneuter Aufruf mit derselben Reihenfolge ändert nichts.
        reorder_sort_order_tx(&mut conn, "subjects", &[c.id, b.id, a.id]).unwrap();
        assert_eq!(ids(&list_subjects_impl(&conn).unwrap()), vec![c.id, b.id, a.id]);
        // Ungültig (fehlende/fremde/doppelte ID) -> Fehler, ohne etwas zu schreiben.
        assert!(reorder_sort_order_tx(&mut conn, "subjects", &[a.id, b.id]).is_err());
        assert!(reorder_sort_order_tx(&mut conn, "subjects", &[a.id, b.id, c.id, 999]).is_err());
        assert!(reorder_sort_order_tx(&mut conn, "subjects", &[a.id, a.id, c.id]).is_err());
        assert_eq!(ids(&list_subjects_impl(&conn).unwrap()), vec![c.id, b.id, a.id]);
        // update_subject lässt die Reihenfolge unangetastet.
        update_subject_impl(&mut conn, a.id, "Mathe neu", Some("#0d9488".into())).unwrap();
        assert_eq!(ids(&list_subjects_impl(&conn).unwrap()), vec![c.id, b.id, a.id]);
    }

    #[test]
    fn reorder_exam_kinds_sets_sort_order_to_position_index() {
        let mut conn = seeded_exam_kinds_conn();
        let kinds = list_exam_kinds_impl(&conn).unwrap();
        let mut ids: Vec<i64> = kinds.iter().map(|k| k.id).collect();
        // Umdrehen.
        ids.reverse();
        reorder_sort_order_tx(&mut conn, "exam_kinds", &ids).unwrap();
        let reordered = list_exam_kinds_impl(&conn).unwrap();
        assert_eq!(
            reordered.iter().map(|k| k.id).collect::<Vec<_>>(),
            ids
        );
        let orders: Vec<i64> = reordered.iter().map(|k| k.sort_order).collect();
        assert_eq!(orders, vec![0, 1, 2, 3, 4, 5]);
        // Idempotent + ungültige Listen abgelehnt (exams bleiben unberührt).
        reorder_sort_order_tx(&mut conn, "exam_kinds", &ids).unwrap();
        assert!(reorder_sort_order_tx(&mut conn, "exam_kinds", &ids[..5]).is_err());
        assert!(reorder_sort_order_tx(&mut conn, "exam_kinds", &[ids[0], ids[0], ids[1], ids[2], ids[3], ids[4], 999]).is_err());
        let exam_kind: String = conn
            .query_row("SELECT kind FROM exams WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(exam_kind, "Klausur");
    }
}
