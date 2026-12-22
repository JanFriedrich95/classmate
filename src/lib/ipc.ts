import { invoke } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import type { TermFilter } from "./terms.js";
import type { NameDisplayMode } from "./utils/student-name.js";

// Spiegeln die serde-Serialisierung der Rust-Typen in src-tauri/src/commands/mod.rs
// (Feldnamen bleiben snake_case, nur Command-Argumente werden von Tauri camelCase erwartet).

export type { TermFilter } from "./terms.js";
export type { NameDisplayMode } from "./utils/student-name.js";

export interface Class {
  id: number;
  name: string;
  /** Notenschema der Klasse (Bewertungssystem), siehe grading_schemes. */
  grading_scheme_id: number;
  /** Archiv-Flag (Migration 0007): archivierte Klassen erscheinen nur im Archiv-Bereich. */
  archived: boolean;
  /** Fach der Klasse (Migration 0010: eine Klasse = ein Fach, NOT NULL + FK). */
  subject_id: number;
  /** Individuelle Farbübersteuerung der Klasse (CSS-Hexcode); null = Fachfarbe des Fachs (Default). */
  color: string | null;
}

/** Richtung eines Notenschemas: 'grade' (Noten, kleiner ist besser) oder 'points' (Punkte, größer ist besser). */
export type SchemeKind = "grade" | "points";

/** Erfassungsmodus einer Leistung (Migration 0008): 'points' = berechnet aus Punkten, 'direct' = Note direkt im Raster. */
/**
 * Erfassungsmodus einer Leistung (Migration 0008, erweitert 0017): 'points' = berechnet
 * aus Punkten, 'direct' = Note direkt im Raster, 'average' = Durchschnittsleistung
 * mündlicher Einzelnoten (Durchschnitt als eine Spalte mit der Gewichtung der Leistung).
 */
export type InputMode = "direct" | "points" | "average";

/** Rundung des Prozentwerts vor der Schwellenabfrage: 'none' oder 'ceil' (aufrunden). */
export type RoundingMode = "none" | "ceil";

/** Eine Schwellenzeile eines Notenschemas: Wert `value` ab Prozentanteil `min_percent`. */
export interface SchemeThreshold {
  scheme_id: number;
  value: number;
  min_percent: number;
}

/** Ein Notenschema (Bewertungssystem) inkl. seiner Schwellenzeilen. */
export interface GradingScheme {
  id: number;
  name: string;
  kind: SchemeKind;
  min_value: number;
  max_value: number;
  step: number;
  rounding_mode: RoundingMode;
  /** Optionale Bestehensgrenze auf der Skala (Migration 0020); null = keine Grenze. */
  passing_value: number | null;
  thresholds: SchemeThreshold[];
}

/** Eingabe für add_grading_scheme / update_grading_scheme (Command-Argumente camelCase). */
export interface NewGradingScheme {
  name: string;
  kind: SchemeKind;
  minValue: number;
  maxValue: number;
  step: number;
  roundingMode: RoundingMode;
  /** Optionale Bestehensgrenze auf der Skala (Migration 0020); null = keine Grenze. */
  passingValue: number | null;
  thresholds: { value: number; minPercent: number }[];
}

/** Auswirkung eines Schema-Wechsels auf die bestehenden Noten einer Klasse (Warnung im Edit-Dialog). */
export interface SchemeChangeImpact {
  total_grades: number;
  out_of_range: number;
}

export interface Student {
  id: number;
  class_id: number;
  first_name: string;
  last_name: string;
  /** Allgemeiner Schüler-Kommentar (students.comment, Migration 0009); null = keiner. */
  comment: string | null;
}

export interface Subject {
  id: number;
  name: string;
  /** Fachfarbe als CSS-Hexcode #RRGGBB (Migration 0010, NOT NULL). */
  color: string;
  /** Reihenfolge in der Stammdaten-Liste (Migration 0015); geändert nur über reorderSubjects. */
  sort_order: number;
}

export interface Exam {
  id: number;
  /** Fach der Leistung — vom Backend aus classes.subject_id befüllt (Migration 0010/0011). */
  subject_id: number;
  class_id: number;
  date: string;
  kind: string;
  title: string | null;
  weighting: number;
  /** Gesamtpunktzahl der Arbeit — nur noch DTO/DB-Feld, wird nicht mehr als Nenner gelesen (effektiver Nenner ist immer die Summe der Aufgaben-Maxima). */
  max_points: number | null;
  /** Erfassungsmodus (Migration 0008): 'points' = berechnet aus Punkten, 'direct' = Note direkt im Raster. */
  input_mode: InputMode;
  /** Pro-Leistungs-Schwelle „1 ab X %“ (Prozent), nur bei 'points' + 'grade'-Schema; null = Schema-Default. */
  grade1_from: number | null;
  /** Pro-Leistungs-Schwelle „6 bis Y %“ (Prozent), Semantik wie grade1_from; null = Schema-Default. */
  grade6_upto: number | null;
}

/**
 * Eine konfigurierbare Leistungsart (exam_kinds, Migration 0012) — Eintrag des
 * Dropdowns „Leistungsart“. Sortierung: aufsteigend nach sort_order, dann name.
 */
export interface ExamKind {
  id: number;
  name: string;
  sort_order: number;
  /** Lucide-Icon-Schlüssel aus EXAM_KIND_ICON_OPTIONS (Migration 0014); null = Standard-Icon. */
  icon: string | null;
}

/** Eine Aufgabe einer Leistung (Punktesystem). */
export interface ExamTask {
  id: number;
  exam_id: number;
  nr: number;
  title: string | null;
  max_points: number;
}

/** Ein eingetragener Punktwert eines Schülers für eine Aufgabe. */
export interface TaskPoint {
  id: number;
  task_id: number;
  student_id: number;
  points: number;
}

/** Eine Aufgaben-Spalte der Punkte-Übersicht einer Leistung. */
export interface ExamPointOverviewTask {
  id: number;
  nr: number;
  title: string | null;
  max_points: number;
}

/** Sperrzustand einer Schülerzeile der Leistungs-Detailansicht (Migration 0013): "locked" = persistent gesperrt, "complete" = vollständig erfasst (noch nicht gesperrt), "incomplete" = unvollständig. */
export type RowState = "locked" | "complete" | "incomplete";

/** Eine Schülerzeile der Punkte-Übersicht; `points[i]` gehört zu `tasks[i]` (null = nicht eingetragen). `sum`/`grade` sind null, solange nicht alle Aufgaben Punkte haben. */
export interface ExamPointOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  points: (number | null)[];
  sum: number | null;
  grade: number | null;
  /** Sperrzustand der Zeile, datenbasiert bei jedem Laden neu ermittelt. */
  row_state: RowState;
}

/** EIN Aufruf für die Punkte-Übersicht einer Leistung: Aufgaben als Spalten, Schüler als Zeilen. Die Note wird über das Schema umgerechnet; das Schema liegt bei. */
export interface ExamPointOverview {
  exam_id: number;
  tasks: ExamPointOverviewTask[];
  /** Nur noch DTO-Feld (exams.max_points): nicht mehr als Nenner gelesen — effektiver Nenner ist die Summe der Aufgaben-Maxima. */
  max_points: number | null;
  /** Erfassungsmodus (Migration 0008): 'points' = Punkte-Raster, 'direct' = Noteneingabe im Klassenraster. */
  input_mode: InputMode;
  /** Gespeicherte Schwellen-Overrides (null = Schema-Defaults), nur bei 'points' + 'grade'-Schema relevant. */
  grade1_from: number | null;
  grade6_upto: number | null;
  /** Notenschema der Klasse dieser Leistung (inkl. Schwellen für Anzeige/Notenspiegel). */
  scheme: GradingScheme;
  /** „Note bei 50 % der Punkte“: Schema-Wert für die Hälfte der Summe der Aufgaben-Maxima, serverseitig über dieselbe Umrechnung wie die Schüler-Noten gerechnet. Nur bei input_mode 'points' mit mindestens einer Aufgabe, sonst null. */
  grade_at_half_points: number | null;
  rows: ExamPointOverviewRow[];
}

/** Eine Schüler-Zeile der Schwellen-Vorschau (`preview_exam_thresholds`). */
export interface ExamThresholdPreviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  /** Summe der ERFASSTEN Punkte über die Aufgaben; null, wenn gar keine Punkte erfasst. */
  points_sum: number | null;
  /** Prozentwert (points_sum / tasks_max_sum * 100); null ohne vollständige Erfassung. */
  percent: number | null;
  /** Aktuell GESPEICHERTE Note aus grades; null, wenn keine Note existiert. */
  current_value: number | null;
  /** Projizierte Note mit den übergebenen Ankern; null ohne vollständige Erfassung. */
  projected_value: number | null;
}

/** Zähler einer Schema-Stufe im Notenspiegel der Schwellen-Vorschau (alt oder neu). */
export interface ExamThresholdPreviewCount {
  /** Schema-Wert (Stufe), aufsteigend nach Schema-Richtung sortiert (beste zuerst). */
  value: number;
  /** Anzahl der Schüler mit diesem Wert (nur Schüler MIT Wert zählen). */
  count: number;
}

/**
 * Read-only Vorschau einer Notenschlüssel-Anpassung (`preview_exam_thresholds`):
 * projizierte Noten, Notenspiegel und Schnitt für die übergebenen Anker-Overrides,
 * OHNE etwas zu persistieren. null-Anker = Schema-Default (wie im Persistenzpfad).
 */
export interface ExamThresholdPreview {
  exam_id: number;
  /** Summe der Maximumpunkte aller Aufgaben (effektiver Nenner der Prozentwerte). */
  tasks_max_sum: number;
  /** Effektiver Best-Anker nach Schema-Default-Fallback („Beste Note ab X %“). */
  effective_grade1_from: number;
  /** Effektiver Worst-Anker nach Schema-Default-Fallback („Schlechteste Note bis Y %“). */
  effective_grade6_upto: number;
  /** Eine Zeile je Schüler der Klasse (Reihenfolge wie in der Punkte-Übersicht). */
  rows: ExamThresholdPreviewRow[];
  /** Notenspiegel der GESPEICHERTEN Noten (alt): Zähler je Schema-Stufe, beste zuerst. */
  distribution_current: ExamThresholdPreviewCount[];
  /** Notenspiegel der PROJIZIERTEN Noten (neu) mit den übergebenen Ankern. */
  distribution_projected: ExamThresholdPreviewCount[];
  /** Notendurchschnitt der gespeicherten Noten (alt); null ohne gespeicherte Noten. */
  average_current: number | null;
  /** Notendurchschnitt der projizierten Noten (neu); null ohne projizierte Noten. */
  average_projected: number | null;
  /** Schüler mit mindestens einem erfassten Punktewert für diese Leistung. */
  mitgeschrieben: number;
}

/** Erfassungsfortschritt einer Leistung: `recorded` = Schüler der Klasse mit stehender Note (grades.value NOT NULL) für diese Arbeit, `total` = Schülerzahl der Klasse. */
export interface ProgressInfo {
  recorded: number;
  total: number;
}

/**
 * Kennzahlen einer Leistung für die Detailansicht (Command `exam_statistics`, Backend-Berechnung).
 * Notenbasis sind die gerundeten Noten (0,25-Schritte) aus grades.value; Schüler ohne Note fließen
 * in keine Kennzahl ein außer `progress.recorded`. Option-Felder sind null, wenn nicht berechenbar.
 */
export interface ExamStatistics {
  /** Arithmetisches Mittel der gerundeten Noten; null ohne erfasste Note. */
  grade_average: number | null;
  /** Median der gerundeten Noten (bei gerader Anzahl Mittel der beiden mittleren); null ohne erfasste Note. */
  grade_median: number | null;
  /** Anteil der Schüler, die an der Bestehensgrenze des aktiven Schemas bestehen (0..=1); null ohne erfasste Note. */
  pass_rate: number | null;
  /** Standardabweichung der gerundeten Noten als Stichprobenschätzer (n-1); null bei weniger als 2 Noten. */
  grade_std_dev: number | null;
  /** Note bei exakt 50 % der Maximalpunktzahl (lineare Notenformel, gerundet auf 0,25); null bei Arbeiten ohne Aufgaben. */
  grade_at_half_points: number | null;
  /** Summe der Maximumpunkte aller Aufgaben; null bei Arbeiten ohne Aufgaben. */
  max_points: number | null;
  /** Erfassungsfortschritt (recorded/total) — immer gesetzt. */
  progress: ProgressInfo;
  /** Summe aller erreichten Punkte / (Aufgaben-Maxima x Schüler mit Punkten) als Verhältnis 0..1; null bei Arbeiten ohne Aufgaben oder ohne erfasste Punkte. */
  overall_solution_rate: number | null;
}

/**
 * Kennzahlen einer Aufgabe einer Leistung (Command `task_statistics`). Die Reihenfolge
 * des Arrays entspricht der Aufgabenliste (listExamTasks) — Zuordnung per Index.
 */
export interface TaskStatistics {
  /** Erreichte Punkte / (Maximumpunkte der Aufgabe x Schüler mit Punktwert für diese Aufgabe), 0..1; null wenn kein Schüler einen Punktwert hat. */
  solution_rate: number | null;
  /** Korrigierte punktbiseriale Korrelation (Aufgabenpunkte vs. Gesamtpunktzahl ohne diese Aufgabe); null bei undefinierten Fällen (Varianz 0, < 2 Paare). */
  discrimination: number | null;
  /** Maximumpunkte der Aufgabe / Summe aller Aufgaben-Maxima, 0..1. */
  weight: number | null;
}

/** Feste Notentypen für Einzelnoten (CHECK-Constraint in Migration 0004). */
export type GradeType = "muendlich" | "heft" | "sonstige";

/** Eine Note. `exam_id` ist null bei Einzelnoten; `weighting`/`grade_type` sind nur dort relevant. Das Fach läuft über die Klasse (classes.subject_id, Migration 0011 entfernt die Legacy-Spalte grades.subject_id). */
export interface Grade {
  id: number;
  class_id: number;
  student_id: number;
  exam_id: number | null;
  value: number;
  date: string;
  note: string | null;
  /** Gewichtung der Einzelnote (bei Klassenarbeitsnoten ignoriert, dort gilt exams.weighting). */
  weighting: number;
  grade_type: GradeType;
}

/** Eine Einzelnote (exam_id null) inkl. Fachname für die Anzeige im Dialog. Das Fach wird über die Klasse aufgelöst (classes.subject_id, Migration 0011). */
export interface IndividualGrade {
  id: number;
  subject_name: string;
  class_id: number;
  student_id: number;
  value: number;
  weighting: number;
  grade_type: GradeType;
  date: string;
  note: string | null;
}

/**
 * Durchschnitts-Zusammenfassung einer Durchschnittsleistung (input_mode 'average'):
 * `raw` = exaktes arithmetisches Mittel der Einzelnoten (ungerundet, gleich `value` der
 * Zelle — UI zeigt zwei Dezimalstellen), `n_grades` = Anzahl erfasster Einzelnoten.
 */
export interface AverageGradeSummary {
  raw: number;
  n_grades: number;
}

/** Eine Zeile der Leistungs-Übersicht; `value` ist null, wenn noch keine Note vergeben wurde. Bei 'average' ist `value` die ungerundete Durchschnittsnote, `average` null ohne erfasste Einzelnote. */
export interface ExamOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  value: number | null;
  average: AverageGradeSummary | null;
}

/** Gewichteter Notenschnitt eines Schülers im Fach; `average` ist null, wenn noch keine Noten vorliegen. */
export interface StudentAverage {
  student_id: number;
  first_name: string;
  last_name: string;
  average: number | null;
}

/** Eine Spalte der Klassen-Übersicht: eine Leistung der Klasse. */
export interface ClassOverviewColumn {
  exam_id: number;
  subject_id: number;
  subject_name: string;
  kind: string;
  date: string;
  /** Erfassungsmodus: 'direct'-Spalten sind im Raster direkt editierbar, 'points'-Spalten read-only. */
  input_mode: InputMode;
  /** Gewichtung der Leistung für gewichtete Schnitte. */
  weighting: number;
  /** Prozentuale Wirkung der Gewichtung im Fach der Klasse (Anteil 0..=1), null wenn nicht berechenbar oder die Leistung per excludedExamIds deaktiviert ist. */
  weight_percent: number | null;
  /** Titel der Leistung (für Inline-Bearbeitung der Gewichtung via updateExam). */
  title: string | null;
  /** Gesamtpunktzahl der Arbeit — nur noch DTO-Feld (nicht mehr gepflegt); Nenner ist immer die Summe der Aufgaben-Maxima. */
  max_points: number | null;
  /** Pro-Leistungs-Schwelle „1 ab X %“ (nur 'points' + 'grade'-Schema; null = Schema-Default). */
  grade1_from: number | null;
  /** Pro-Leistungs-Schwelle „6 bis Y %“ (nur 'points' + 'grade'-Schema; null = Schema-Default). */
  grade6_upto: number | null;
}

/** Eine Raster-Zelle der Klassen-Übersicht: erfasste Note inkl. Kommentar zu dieser Note (`note`, grades.note; null = keiner). Bei Durchschnittsleistungen ist `value` die ungerundete Durchschnittsnote und `average` trägt Rohwert/Anzahl. */
export interface ClassOverviewCell {
  value: number;
  note: string | null;
  average: AverageGradeSummary | null;
}

/** Eine Zeile der Klassen-Übersicht; `values[i]` gehört zu `columns[i]`, null = keine Note. `individual_grades` sind die Einzelnoten des Schülers (keine Raster-Spalten, fließen aber gewichtet in den Schnitt ein). `average` ist der gewichtete Schnitt über alle Noten des Schülers in der Klasse (Backend), null = keine Noten. `comment` ist der allgemeine Schüler-Kommentar (null = keiner). */
export interface ClassOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  comment: string | null;
  values: (ClassOverviewCell | null)[];
  individual_grades: IndividualGrade[];
  average: number | null;
}

/** Notenmatrix einer Klasse: Spalten = Leistungen, Zeilen = Schüler. `class_average` ist der gewichtete Klassenschnitt über alle Noten der Klasse (KA + Einzelnoten), null = keine Noten. */
export interface ClassOverview {
  /** Notenschema der Klasse (Bewertungssystem für Anzeige/Sortierung der Werte). */
  grading_scheme_id: number;
  columns: ClassOverviewColumn[];
  rows: ClassOverviewRow[];
  class_average: number | null;
}

/** Argumente für add_exam/update_exam (Command-Argumente sind camelCase). Das Fach ergibt sich aus der Klasse (Migration 0010) und wird nicht mehr übergeben. */
export interface NewExam {
  classId: number;
  date: string;
  kind: string;
  title?: string | null;
  weighting?: number | null;
  maxPoints?: number | null;
  /** Erfassungsmodus (Default 'points'); bei 'direct' werden maxPoints/Overrides im Backend auf null gesetzt. */
  inputMode?: InputMode;
  /** Pro-Leistungs-Schwelle „1 ab X %“ (nur 'points' + 'grade'-Schema; null = Schema-Default). */
  grade1From?: number | null;
  /** Pro-Leistungs-Schwelle „6 bis Y %“ (nur 'points' + 'grade'-Schema; null = Schema-Default). */
  grade6Upto?: number | null;
}

/** Normalisiert einen abgefangenen invoke-Fehler zu einer anzeigbaren Meldung. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error !== null) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.length > 0) return message;
  }
  return String(error);
}

/** Fängt invoke-Fehler ab und wirft sie als Error mit Klartext-Meldung neu. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new Error(errorMessage(error));
  }
}

// ---------- Notenschemata ----------

export function listGradingSchemes(): Promise<GradingScheme[]> {
  return call<GradingScheme[]>("list_grading_schemes");
}

export function addGradingScheme(scheme: NewGradingScheme): Promise<GradingScheme> {
  return call<GradingScheme>("add_grading_scheme", { scheme });
}

export function updateGradingScheme(id: number, scheme: NewGradingScheme): Promise<GradingScheme> {
  return call<GradingScheme>("update_grading_scheme", { id, scheme });
}

export function deleteGradingScheme(id: number): Promise<void> {
  return call<void>("delete_grading_scheme", { id });
}

/** Auswirkung eines Schema-Wechsels auf die bestehenden Noten einer Klasse (Warnung im Edit-Dialog). */
export function classSchemeImpact(classId: number, newSchemeId: number): Promise<SchemeChangeImpact> {
  return call<SchemeChangeImpact>("class_scheme_impact", { classId, newSchemeId });
}

// ---------- Klassen ----------

/**
 * Liste der Klassen. Standardmäßig nur aktive Klassen (`archived = false`); mit
 * `includeArchived = true` zusätzlich die archivierten (Archiv-Bereich auf /classes/archive).
 */
export function listClasses(includeArchived = false): Promise<Class[]> {
  return call<Class[]>("list_classes", { includeArchived });
}

/**
 * Legt eine Klasse an. `subjectId` ist PFLICHT (Migration 0010: eine Klasse = ein Fach);
 * ohne `gradingSchemeId` verwendet das Backend das Default-Schema (Noten 1-6).
 * `color` ist optional: null = Fachfarbe des Fachs, sonst Hex-Farbcode #RRGGBB als Override.
 */
export function addClass(
  name: string,
  subjectId: number,
  gradingSchemeId?: number | null,
  color?: string | null,
): Promise<Class> {
  return call<Class>("add_class", {
    name,
    subjectId,
    gradingSchemeId: gradingSchemeId ?? null,
    color: color ?? null,
  });
}

/** Ändert Name, Fach und Notenschema einer Klasse (Fach ist Pflicht; Farbe siehe updateClassColor). */
export function updateClass(
  id: number,
  name: string,
  subjectId: number,
  gradingSchemeId: number,
): Promise<Class> {
  return call<Class>("update_class", { id, name, subjectId, gradingSchemeId });
}

/**
 * Setzt die individuelle Farbübersteuerung einer Klasse. `color = null` setzt zurück auf
 * die Fachfarbe des zugeordneten Fachs (Default). Hex-Validierung (#RRGGBB) im Backend.
 */
export function updateClassColor(classId: number, color: string | null): Promise<Class> {
  return call<Class>("update_class_color", { classId, color: color ?? null });
}

export function deleteClass(id: number): Promise<void> {
  return call<void>("delete_class", { id });
}

/**
 * Schaltet das Archiv-Flag einer Klasse um (archivieren / wiederherstellen).
 * Klassennamen sind seit Migration 0024 nicht mehr eindeutig; die Klasse wird über ihre ID
 * identifiziert, auch beim Wiederherstellen.
 */
export function setClassArchived(classId: number, archived: boolean): Promise<Class> {
  return call<Class>("set_class_archived", { classId, archived });
}

/**
 * Dupliziert eine aktive Klasse transaktional im Backend (alles oder nichts).
 * Schüler werden immer als neue Datensätze kopiert. `copyGrades` umfasst sämtliche
 * Leistungen inklusive Aufgaben, Punkten und Noten; `copyComments` steuert ausschließlich
 * students.comment. Bei `archiveSource` wird die Quelle nach erfolgreicher Kopie archiviert.
 * Liefert die neue, stets aktive Klasse zurück.
 */
export function duplicateClass(
  classId: number,
  newName: string,
  copyGrades: boolean,
  copyComments: boolean,
  archiveSource: boolean,
): Promise<Class> {
  return call<Class>("duplicate_class", {
    classId,
    newName,
    copyGrades,
    copyComments,
    archiveSource,
  });
}

// ---------- Schüler ----------

export function listStudents(classId: number): Promise<Student[]> {
  return call<Student[]>("list_students", { classId });
}

export function addStudent(classId: number, firstName: string, lastName: string): Promise<Student> {
  return call<Student>("add_student", { classId, firstName, lastName });
}

/** Ein Schüler für die Bulk-Anlage (Felder sind camelCase, siehe NewStudent in commands/mod.rs). */
export interface NewStudent {
  firstName: string;
  lastName: string;
}

/** Legt alle Schüler in einer Transaktion an (entweder alle oder keiner). */
export function addStudentsBulk(classId: number, students: NewStudent[]): Promise<Student[]> {
  return call<Student[]>("add_students_bulk", { classId, students });
}

export function updateStudent(
  id: number,
  classId: number,
  firstName: string,
  lastName: string,
): Promise<Student> {
  return call<Student>("update_student", { id, classId, firstName, lastName });
}

/**
 * Setzt oder löscht den allgemeinen Schüler-Kommentar (students.comment, Migration 0009).
 * `comment = null` bzw. Leerstring löscht den Kommentar; max. 2000 Zeichen (Backend-Validierung).
 */
export function updateStudentComment(studentId: number, comment: string | null): Promise<Student> {
  return call<Student>("update_student_comment", { studentId, comment: comment ?? null });
}

export function deleteStudent(id: number): Promise<void> {
  return call<void>("delete_student", { id });
}

// ---------- Halbjahre (Einstellungen + Filter) ----------

/**
 * Halbjahres-Einstellungen (app_settings: `term_feature_enabled` „0“/„1“ und
 * `term_boundary` „MM-TT“, Default „01-31“). `enabled = false` (Default): die Funktion
 * ist global deaktiviert und die App verhält sich wie ohne Halbjahres-Funktion.
 */
export interface TermSettings {
  enabled: boolean;
  boundary: string;
}

/** Liest die Halbjahres-Einstellungen (inkl. Defaults). */
export function getTermSettings(): Promise<TermSettings> {
  return call<TermSettings>("get_term_settings");
}

/**
 * Speichert die Halbjahres-Einstellungen. `boundary` muss ein gültiges Datum ohne Jahr
 * („MM-TT“, Tag existiert im Monat) sein — ungültig -> deutscher Klartext-Fehler.
 * Liefert die gespeicherten Werte zurück (Roundtrip).
 */
export function setTermSettings(enabled: boolean, boundary: string): Promise<TermSettings> {
  return call<TermSettings>("set_term_settings", { enabled, boundary });
}

// ---------- Klassen-Übersicht ----------

/**
 * Notenmatrix der Klasse. `excludedExamIds` (Szenario-Modus, reine Anzeige): die betroffenen
 * Leistungen werden weiterhin als Spalten mitgeliefert, fließen aber nicht in rows[].average
 * und class_average ein (Einzelnoten bleiben unberührt); ihre weight_percent ist null, die
 * übrigen Spalten rechnen gegen das Gesamtgewicht ohne die ausgeschlossenen Leistungen.
 * Gespeicherte Daten werden nicht verändert.
 * `term` („hj1“/„hj2“, optional): Halbjahres-Filter — bei aktivierter Funktion
 * (term_feature_enabled = 1) entfallen die Leistungsspalten des anderen Halbjahrs aus
 * columns und aus allen Schnitt-Berechnungen (rows[].average, class_average,
 * weight_percent); Einzelnoten werden nach abgeleitetem Halbjahr ihres Datums gefiltert
 * (zentral über `terms::term_of_date`, Schuljahr August–Juli: HJ1 = August bis Grenze,
 * HJ2 = danach bis Juli). Bei deaktivierter Funktion oder `null` wird der Parameter ignoriert.
 */
export function classOverview(
  classId: number,
  excludedExamIds?: number[] | null,
  term?: TermFilter | null,
): Promise<ClassOverview> {
  return call<ClassOverview>("class_overview", {
    classId,
    excludedExamIds: excludedExamIds ?? null,
    term: term ?? null,
  });
}

// ---------- Fächer ----------

export function listSubjects(): Promise<Subject[]> {
  return call<Subject[]>("list_subjects");
}

/** Legt ein Fach an; `color` ist Pflicht (Hex-Farbcode #RRGGBB, UI: feste Palette). */
export function addSubject(name: string, color: string): Promise<Subject> {
  return call<Subject>("add_subject", { name, color });
}

/** Ändert Name und Farbe eines Fachs; die neue Farbe wirkt sofort auf alle Klassen ohne Override. */
export function updateSubject(id: number, name: string, color: string): Promise<Subject> {
  return call<Subject>("update_subject", { id, name, color });
}

export function deleteSubject(id: number): Promise<void> {
  return call<void>("delete_subject", { id });
}

/**
 * Setzt die Fächer-Reihenfolge (Drag-and-Drop/Pfeile in der Stammdaten-Liste):
 * `orderedIds` in der gewünschten Reihenfolge, sort_order = Positionsindex.
 * Idempotent, eine Transaktion im Backend.
 */
export function reorderSubjects(orderedIds: number[]): Promise<void> {
  return call<void>("reorder_subjects", { orderedIds });
}

// ---------- Leistungen ----------

/**
 * Leistungsliste. Standardmäßig ohne Leistungen archivierter Klassen; mit
 * `includeArchived = true` werden sie einbezogen (Archiv-Bereich / Detailauflösung
 * einer archivierten Klasse).
 */
export function listExams(
  classId?: number | null,
  subjectId?: number | null,
  includeArchived = false,
): Promise<Exam[]> {
  return call<Exam[]>("list_exams", {
    classId: classId ?? null,
    subjectId: subjectId ?? null,
    includeArchived,
  });
}

export function addExam(exam: NewExam): Promise<Exam> {
  return call<Exam>("add_exam", {
    classId: exam.classId,
    date: exam.date,
    kind: exam.kind,
    title: exam.title ?? null,
    weighting: exam.weighting ?? null,
    maxPoints: exam.maxPoints ?? null,
    inputMode: exam.inputMode ?? "points",
    grade1From: exam.grade1From ?? null,
    grade6Upto: exam.grade6Upto ?? null,
  });
}

export function updateExam(id: number, exam: NewExam): Promise<Exam> {
  return call<Exam>("update_exam", {
    id,
    classId: exam.classId,
    date: exam.date,
    kind: exam.kind,
    title: exam.title ?? null,
    weighting: exam.weighting ?? null,
    maxPoints: exam.maxPoints ?? null,
    inputMode: exam.inputMode ?? "points",
    grade1From: exam.grade1From ?? null,
    grade6Upto: exam.grade6Upto ?? null,
  });
}

/**
 * Löscht eine Leistung physisch und atomar (Backend-Transaktion): die zugehörigen
 * Noten (grades.exam_id), Aufgaben (exam_tasks) und Aufgabenpunkte (task_points)
 * werden mitgelöscht, Einzelnoten (exam_id NULL) bleiben unberührt.
 */
export function deleteExam(id: number): Promise<void> {
  return call<void>("delete_exam", { id });
}

// ---------- Leistungsarten (exam_kinds, Migration 0012) ----------

/**
 * Liste der konfigurierbaren Leistungsarten (Dropdown „Leistungsart“), sortiert nach
 * sort_order, dann name. Beim Start mit den Default-Werten geseeded (Migration 0012).
 */
export function listExamKinds(): Promise<ExamKind[]> {
  return call<ExamKind[]>("list_exam_kinds");
}

/** Legt eine Leistungsart an; sie landet hinten im Dropdown (sort_order = MAX + 1). `icon` ist optional (Lucide-Schlüssel, null = Standard-Icon). */
export function createExamKind(name: string, icon?: string | null): Promise<ExamKind> {
  return call<ExamKind>("create_exam_kind", { name, icon: icon ?? null });
}

/**
 * Benennt eine Leistungsart um und/oder setzt ihre Sortierung und ihr Icon. Ein Rename
 * zieht bestehende Leistungen mit (exams.kind ist String-Referenz, Backend-Transaktion).
 */
export function updateExamKind(
  id: number,
  name: string,
  sortOrder: number,
  icon?: string | null,
): Promise<ExamKind> {
  return call<ExamKind>("update_exam_kind", { id, name, sortOrder, icon: icon ?? null });
}

/**
 * Löscht eine Leistungsart. Wird abgelehnt, solange Leistungen (exams) mit diesem kind
 * existieren — die Fehlermeldung nennt die Anzahl der betroffenen Leistungen.
 */
export function deleteExamKind(id: number): Promise<void> {
  return call<void>("delete_exam_kind", { id });
}

/**
 * Setzt die Reihenfolge der Leistungsarten (Drag-and-Drop/Pfeile in der Stammdaten-Liste):
 * `orderedIds` in der gewünschten Reihenfolge, sort_order = Positionsindex.
 * Idempotent, eine Transaktion im Backend; bestehende Leistungen (String-Referenz) bleiben unberührt.
 */
export function reorderExamKinds(orderedIds: number[]): Promise<void> {
  return call<void>("reorder_exam_kinds", { orderedIds });
}

// ---------- Gespeicherte Views (Leistungen, /assessments) ----------

// Typen + Vergleichslogik liegen zentral in assessment-views.ts (unit-testbar ohne Tauri).
export type {
  AssessmentSort,
  AssessmentUiState,
  AssessmentView,
  AssessmentViewFilters,
} from "./assessment-views.js";
import { migrateStoredView, type AssessmentView, type AssessmentViewFilters } from "./assessment-views.js";

/** Listet alle gespeicherten Views der Leistungsseite (app_settings-Key „assessment_views“).
 *  Gespeicherte Altform-Views (Einzelfacet-Werte) werden hier zentral migriert. */
export function listAssessmentViews(): Promise<AssessmentView[]> {
  return call<unknown[]>("list_assessment_views").then((raw) => raw.map(migrateStoredView));
}

/** Speichert einen Filter-/Sortierzustand als neue View (Name Pflicht, eindeutig). */
export function saveAssessmentView(
  name: string,
  filters: AssessmentViewFilters,
  sort: string,
): Promise<AssessmentView> {
  return call<AssessmentView>("save_assessment_view", { name, filters, sort });
}

/** Benennt eine gespeicherte View um. */
export function renameAssessmentView(viewId: string, newName: string): Promise<AssessmentView> {
  return call<AssessmentView>("rename_assessment_view", { viewId, newName });
}

/** Löscht eine gespeicherte View. */
export function deleteAssessmentView(viewId: string): Promise<void> {
  return call<void>("delete_assessment_view", { viewId });
}

// ---------- Noten ----------

export function listExamOverview(examId: number): Promise<ExamOverviewRow[]> {
  return call<ExamOverviewRow[]>("list_exam_overview", { examId });
}

/** Alle grades-Zeilen einer Leistung (bei 'average' die mündlichen Einzelnoten je Schüler, chronologisch aufsteigend). */
export function listExamGrades(examId: number): Promise<Grade[]> {
  return call<Grade[]>("list_exam_grades", { examId });
}

/**
 * Erfasst eine mündliche Einzelnote in einer Durchschnittsleistung (input_mode 'average'):
 * grades-Zeile mit exam_id = Container. `note` optional (null = keine Notiz).
 */
export function addGrade(
  examId: number,
  studentId: number,
  value: number,
  date: string,
  note?: string | null,
): Promise<Grade> {
  return call<Grade>("add_grade", {
    examId,
    studentId,
    value,
    date,
    note: note ?? null,
  });
}

/** Löscht eine einzelne mündliche Einzelnote einer Durchschnittsleistung. */
export function deleteGrade(gradeId: number): Promise<void> {
  return call<void>("delete_grade", { gradeId });
}

/**
 * Löscht die direkt erfasste Note einer Leistung (input_mode 'direct') — Löschweg im
 * Notenraster der Klassen-Übersicht (setGrade mit leerem Feld bedeutet dort „keine
 * Änderung“). Fehler, wenn für (examId, studentId) noch keine Note existiert.
 */
export function deleteExamGrade(examId: number, studentId: number): Promise<void> {
  return call<void>("delete_exam_grade", { examId, studentId });
}

/**
 * Ändert nachträglich den Notenwert einer mündlichen Einzelnote einer
 * Durchschnittsleistung (Inline-Edit des Noten-Chips in der Detailansicht).
 * Nur `value` wird geändert; Datum und Notiz bleiben unangetastet.
 */
export function updateGrade(gradeId: number, value: number): Promise<Grade> {
  return call<Grade>("update_grade", { gradeId, value });
}

/** Gewichtete Schnitte aller Schüler einer Klasse (Fach ergibt sich aus der Klasse, Migration 0010). */
export function listStudentAverages(classId: number): Promise<StudentAverage[]> {
  return call<StudentAverage[]>("list_student_averages", { classId });
}

/**
 * Setzt die Note einer Leistung direkt (Upsert in grades; Validierung gegen die Skala des
 * Klassenschemas im Backend). Erfassungsweg für Leistungen mit input_mode 'direct'
 * (einfache Leistung) — im Notenraster der Klassen-Übersicht per onBlur.
 * `note` ist optional und zweistufig: wird es weggelassen (oder null übergeben), bleibt der
 * bestehende Noten-Kommentar (grades.note) UNVERÄNDERT — der onBlur-Upsert wische ihn nicht;
 * ein String setzt den Kommentar (Leerstring löscht ihn).
 */
export function setGrade(
  examId: number,
  studentId: number,
  value: number,
  note?: string | null,
): Promise<Grade> {
  return call<Grade>("set_grade", { examId, studentId, value, note: note ?? null });
}

/**
 * Setzt oder löscht den Kommentar (grades.note) zu einer BESTEHENDEN Note einer Leistung —
 * Erfassungsweg für den Noten-Kommentar im Raster (unabhängig vom input_mode, also auch für
 * 'points'-Leistungen). `note = null` bzw. Leerstring löscht den Kommentar. Wert/Datum der
 * Note bleiben unverändert; Fehler, wenn noch keine Note existiert.
 */
export function setGradeNote(examId: number, studentId: number, note: string | null): Promise<Grade> {
  return call<Grade>("set_grade_note", { examId, studentId, note: note ?? null });
}

// ---------- Einzelnoten (Noten ohne Klassenarbeitsbezug) ----------

/** Argumente für add_individual_grade (Command-Argumente sind camelCase). Das Fach ergibt sich aus der Klasse (Migration 0010). */
export interface NewIndividualGrade {
  classId: number;
  studentId: number;
  value: number;
  weighting?: number | null;
  gradeType: GradeType;
  date: string;
  note?: string | null;
}

export function addIndividualGrade(grade: NewIndividualGrade): Promise<Grade> {
  return call<Grade>("add_individual_grade", {
    classId: grade.classId,
    studentId: grade.studentId,
    value: grade.value,
    weighting: grade.weighting ?? null,
    gradeType: grade.gradeType,
    date: grade.date,
    note: grade.note ?? null,
  });
}

/** Alle Einzelnoten eines Schülers (des Fachs seiner Klasse), chronologisch absteigend. */
export function listIndividualGrades(studentId: number): Promise<IndividualGrade[]> {
  return call<IndividualGrade[]>("list_individual_grades", { studentId });
}

export function deleteIndividualGrade(gradeId: number): Promise<void> {
  return call<void>("delete_individual_grade", { gradeId });
}

/** Argumente für update_individual_grade (Command-Argumente sind camelCase). */
export interface UpdateIndividualGrade extends NewIndividualGrade {
  gradeId: number;
}

/** Ändert eine Einzelnote nachträglich (Wert, Gewichtung, Typ, Datum, Notiz). */
export function updateIndividualGrade(grade: UpdateIndividualGrade): Promise<Grade> {
  return call<Grade>("update_individual_grade", {
    gradeId: grade.gradeId,
    classId: grade.classId,
    studentId: grade.studentId,
    value: grade.value,
    weighting: grade.weighting ?? null,
    gradeType: grade.gradeType,
    date: grade.date,
    note: grade.note ?? null,
  });
}

// ---------- Gewichtung: aufgelöste Prozentwirkung ----------

/**
 * Prozentuale Wirkung einer Gewichtung in der Klasse (Anteil 0..=1, null wenn nicht
 * berechenbar; Migration 0010: fach-los, da eine Klasse genau ein Fach hat).
 * `studentId`: relativ zum Gesamtgewicht der Noten dieses Schülers in der Klasse;
 * ohne: relativ zum Gesamtgewicht aller Noten der Klasse.
 * `replaceWeight`: bisherige Gewichtung des bearbeiteten Datensatzes (Edit-Flow),
 * sonst null (Create-Flow — die Gewichtung käme neu hinzu).
 */
export function weightPercent(
  classId: number,
  weighting: number,
  studentId?: number | null,
  replaceWeight?: number | null,
): Promise<number | null> {
  return call<number | null>("weight_percent", {
    classId,
    weighting,
    studentId: studentId ?? null,
    replaceWeight: replaceWeight ?? null,
  });
}

// ---------- Aufgaben/Punkte (Punktesystem) ----------

export function listExamTasks(examId: number): Promise<ExamTask[]> {
  return call<ExamTask[]>("list_exam_tasks", { examId });
}

export function addExamTask(
  examId: number,
  title: string | null,
  maxPoints: number,
): Promise<ExamTask> {
  // Die Nr wird serverseitig vergeben (höchste vorhandene + 1).
  return call<ExamTask>("add_exam_task", { examId, title, maxPoints });
}

/** Eine Aufgabe für die Bulk-Anlage (Felder sind camelCase, siehe NewExamTask in commands/mod.rs). */
export interface NewExamTask {
  title: string | null;
  maxPoints: number;
}

/** Legt alle Aufgaben in einer Transaktion an (entweder alle oder keiner). */
export function addExamTasksBulk(examId: number, tasks: NewExamTask[]): Promise<ExamTask[]> {
  return call<ExamTask[]>("add_exam_tasks_bulk", { examId, tasks });
}

export function updateExamTask(
  id: number,
  title: string | null,
  maxPoints: number,
): Promise<ExamTask> {
  // Nr ist nicht mehr editierbar — die Reihenfolge ändert nur reorderExamTasks.
  return call<ExamTask>("update_exam_task", { id, title, maxPoints });
}

/** Setzt die Aufgaben-Reihenfolge per Drag-and-Drop: taskIds in der gewünschten Reihenfolge. */
export function reorderExamTasks(examId: number, taskIds: number[]): Promise<void> {
  return call<void>("reorder_exam_tasks", { examId, taskIds });
}

export function deleteExamTask(id: number): Promise<void> {
  return call<void>("delete_exam_task", { id });
}

/** Punktwert setzen (points = null entfernt den Eintrag). */
export function setTaskPoints(
  taskId: number,
  studentId: number,
  points: number | null,
): Promise<TaskPoint | null> {
  return call<TaskPoint | null>("set_task_points", { taskId, studentId, points });
}

export function examPointOverview(examId: number): Promise<ExamPointOverview> {
  return call<ExamPointOverview>("exam_point_overview", { examId });
}

/**
 * Read-only Vorschau einer Notenschlüssel-Anpassung (`preview_exam_thresholds`):
 * projizierte Noten, Notenspiegel und Schnitt für die übergebenen Anker-Overrides,
 * OHNE etwas zu persistieren. `null` = Schema-Default (gleiche Semantik wie
 * `update_exam`). Validierung wie im Persistenzpfad: 0..=100, endlich,
 * Best-Anker > Worst-Anker.
 */
export function previewExamThresholds(
  examId: number,
  grade1From: number | null,
  grade6Upto: number | null,
): Promise<ExamThresholdPreview> {
  return call<ExamThresholdPreview>("preview_exam_thresholds", {
    examId,
    grade1From,
    grade6Upto,
  });
}

/**
 * Sperrt Schülerzeilen einer Leistung persistent (Migration 0013, idempotenter Upsert).
 * Wird aufgerufen, sobald eine Zeile vollständig erfasst ist bzw. (best-effort) beim
 * Verlassen der Detailansicht für alle vollständigen Zeilen.
 */
export function lockExamRows(examId: number, studentIds: number[]): Promise<void> {
  return call<void>("lock_exam_rows", { examId, studentIds });
}

/**
 * Gesamtnotendurchschnitt einer Leistung: arithmetisches Mittel aller vergebenen Noten in
 * `grades` mit dieser exam_id (Backend, eine Quelle der Wahrheit — gilt auch für
 * 'direct'-Leistungen, deren Noten nicht im Frontend vorliegen). Nur vergebene Noten zählen;
 * null, wenn noch keine Note vergeben wurde (Frontend zeigt dann einen Platzhalter).
 */
export function examGradeAverage(examId: number): Promise<number | null> {
  return call<number | null>("exam_grade_average", { examId });
}

/**
 * Kennzahlen einer Leistung für die Detailansicht (Noten-Statistik, Erfassungsfortschritt,
 * Punkt-Kennzahlen) — reine Backend-Berechnung, read-only.
 */
export function getExamStatistics(examId: number): Promise<ExamStatistics> {
  return call<ExamStatistics>("exam_statistics", { examId });
}

/**
 * Kennzahlen je Aufgabe einer Leistung (Lösungsquote, Trennschärfe, Gewicht) in der
 * Reihenfolge der Aufgabenliste (listExamTasks). Read-only.
 */
export function getTaskStatistics(examId: number): Promise<TaskStatistics[]> {
  return call<TaskStatistics[]>("task_statistics", { examId });
}

// ---------- Score-Seite eines Schülers (read-only) ----------

/**
 * Eine Leistung auf der Score-Seite eines Schülers: Metadaten plus eingetragene Punkte je
 * Aufgabe, Punktsumme, daraus berechneter Prozentwert und Schema-Wert der Note
 * (`value` = grades.value, dieselbe Quelle wie der gewichtete Schnitt).
 */
export interface StudentScoreExam {
  exam_id: number;
  date: string;
  kind: string;
  title: string | null;
  weighting: number;
  /** Erfassungsmodus: 'direct' = Note direkt erfasst (keine Punkte), 'points' = berechnet. */
  input_mode: InputMode;
  /** Gesamtpunktzahl der Arbeit — nur noch DTO-Feld; Nenner ist immer die Summe der Aufgaben-Maxima (tasks). */
  max_points: number | null;
  /** Aufgaben der Leistung (Punktesystem); leer bei rein manueller Notenvergabe. */
  tasks: ExamPointOverviewTask[];
  /** Punkte des Schülers je Aufgabe (`points[i]` gehört zu `tasks[i]`, null = nicht eingetragen). */
  points: (number | null)[];
  /** Punktsumme — nur wenn für alle Aufgaben Punkte vorliegen, sonst null. */
  sum_points: number | null;
  /** Prozentwert der Punktsumme (>= 0, bei Bonuspunkten auch > 100); null ohne vollständige Summe/bestimmbaren Nenner. */
  percent: number | null;
  /** Schema-Wert der Note (Note bzw. Notenpunkte); null, wenn keine Note vorliegt. */
  value: number | null;
  /** Kommentar zu dieser Note (grades.note); null, wenn keiner vorliegt bzw. keine Note existiert. */
  note: string | null;
  /** Prozentuale Wirkung der Gewichtung im Fach des Schülers (Anteil 0..=1), null wenn nicht berechenbar. */
  weight_percent: number | null;
}

/** Eine Einzelnote des Schülers auf der Score-Seite inkl. aufgelöstem Prozentanteil. */
export interface StudentScoreIndividualGrade extends IndividualGrade {
  weight_percent: number | null;
}

/**
 * EIN read-only Aufruf für die Score-Seite eines Schülers: Kopf (Schüler, Klasse, Fach
 * inkl. Farben, Notenschema) plus Leistungen und Einzelnoten der Klasse (Migration 0010:
 * eine Klasse = ein Fach, keine Fach-Sektionen mehr) sowie die voraussichtliche Endnote.
 */
export interface StudentScoreOverview {
  student_id: number;
  first_name: string;
  last_name: string;
  /** Allgemeiner Schüler-Kommentar (students.comment, Migration 0009); null = keiner. */
  student_comment: string | null;
  class_id: number;
  class_name: string;
  /** Archiv-Flag der Klasse — die Score-Seite ist auch für archivierte Klassen aufrufbar. */
  archived: boolean;
  /** Notenschema der Klasse (Bewertungssystem für Anzeige/Farbskala der Werte). */
  scheme: GradingScheme;
  /** Fach der Klasse (classes.subject_id) inkl. Fachfarbe; class_color ist die individuelle
   * Übersteuerung der Klasse (null = Fachfarbe, Default). */
  subject_id: number;
  subject_name: string;
  subject_color: string;
  class_color: string | null;
  /** Leistungen der Klasse (chronologisch aufsteigend). */
  exams: StudentScoreExam[];
  /** Einzelnoten des Schülers (chronologisch absteigend). */
  individual_grades: StudentScoreIndividualGrade[];
  /** Gewichteter Mittelwert aller Noten des Schülers in der Klasse; null ohne Noten. */
  average: number | null;
}

/**
 * Lädt die Score-Seite eines Schülers in EINEM read-only Aufruf: Leistungen der Klasse
 * mit Punkten/Prozent/Schema-Wert und Einzelnoten (jeweils mit Gewichtung und aufgelöstem
 * Prozentanteil) sowie die voraussichtliche Endnote (gewichteter Mittelwert, bestehende
 * Backend-Berechnung). `term` („hj1“/„hj2“, optional): Halbjahres-Filter wie in
 * `classOverview` — bei deaktivierter Funktion wird der Parameter ignoriert.
 */
export function studentScoreOverview(
  classId: number,
  studentId: number,
  term?: TermFilter | null,
): Promise<StudentScoreOverview> {
  return call<StudentScoreOverview>("student_score_overview", { classId, studentId, term: term ?? null });
}

// ---------- Score-Seite einer Klasse (read-only) ----------

/**
 * Eine Zelle der Klassen-Score-Matrix: Note des Schülers in einer Leistung inkl.
 * Kommentar (`note`, grades.note). Bei 'points'-Leistungen zusätzlich Punktsumme und
 * Prozentwert (null, solange nicht für alle Aufgaben Punkte vorliegen).
 */
export interface ClassScoreCell {
  /** Schema-Wert der Note; null, wenn keine Note vergeben wurde. */
  value: number | null;
  note: string | null;
  sum_points: number | null;
  percent: number | null;
}

/** Eine Leistungs-Spalte der Klassen-Score-Matrix (Kopfzeile: Datum, Art, Gewichtung). */
export interface ClassScoreExamColumn {
  exam_id: number;
  date: string;
  kind: string;
  title: string | null;
  weighting: number;
  input_mode: InputMode;
  max_points: number | null;
  /** Nenner für die Punkte-Anzeige: immer die Summe der Aufgaben-Maxima, nie exams.max_points. */
  points_denominator: number | null;
  /** Prozentuale Wirkung der Gewichtung im Fach der Klasse (Anteil 0..=1), null wenn nicht berechenbar. */
  weight_percent: number | null;
}

/** Eine Einzelnote in der Detailsektion der Klassen-Score-Seite (inkl. Schülername). */
export interface ClassScoreIndividualGrade extends IndividualGrade {
  first_name: string;
  last_name: string;
  /** Prozentuale Wirkung der Gewichtung in der Klasse (Anteil 0..=1), null wenn nicht berechenbar. */
  weight_percent: number | null;
}

/** Ein Schüler der Klassen-Score-Seite mit voraussichtlicher Endnote. */
export interface ClassScoreStudent {
  student_id: number;
  first_name: string;
  last_name: string;
  /** Allgemeiner Schüler-Kommentar (students.comment); null = keiner. */
  comment: string | null;
  /** Gewichteter Schnitt über ALLE Noten des Schülers in der Klasse (identisch zur
   * Klassen-Übersicht und Schüler-Score-Seite); null ohne Noten. */
  overall_average: number | null;
}

/**
 * EIN read-only Aufruf für die Score-Seite einer Klasse (`/classes/[classId]/score`):
 * Kopf (Klasse, Fach inkl. Farben, Notenschema), Schüler mit Endnote, Notenmatrix
 * Schüler x Leistung und Einzelnoten — fach-los (Migration 0010: eine Klasse = ein Fach).
 */
export interface ClassScoreOverview {
  class_id: number;
  class_name: string;
  /** Archiv-Flag der Klasse — die Seite ist auch für archivierte Klassen aufrufbar. */
  archived: boolean;
  /** Notenschema der Klasse (Bewertungssystem für Anzeige/Farbskala der Werte). */
  scheme: GradingScheme;
  /** Fach der Klasse inkl. Fachfarbe; class_color = individuelle Übersteuerung (null = Fachfarbe). */
  subject_id: number;
  subject_name: string;
  subject_color: string;
  class_color: string | null;
  /** Schüler der Klasse, sortiert nach Nachname aufsteigend (fest). */
  students: ClassScoreStudent[];
  /** Leistungen der Klasse (chronologisch aufsteigend). */
  columns: ClassScoreExamColumn[];
  /** `matrix[i][j]` = Zelle des Schülers `students[i]` in Leistung `columns[j]`; null = keine Note. */
  matrix: (ClassScoreCell | null)[][];
  /** Einzelnoten der Klasse (chronologisch absteigend). */
  individual_grades: ClassScoreIndividualGrade[];
}

/**
 * Lädt die Score-Seite einer Klasse in EINEM read-only Aufruf: Schüler mit
 * voraussichtlicher Endnote (bestehende Backend-Berechnung) sowie die Notenmatrix
 * Schüler x Leistung inkl. Einzelnoten — ohne Fach-Sektionen (eine Klasse = ein Fach).
 * `term` („hj1“/„hj2“, optional): Halbjahres-Filter wie in `classOverview` — bei
 * deaktivierter Funktion wird der Parameter ignoriert.
 */
export function classScoreOverview(
  classId: number,
  term?: TermFilter | null,
): Promise<ClassScoreOverview> {
  return call<ClassScoreOverview>("class_score_overview", { classId, term: term ?? null });
}

// ---------- Score-Export (direktes PDF via Typst im Backend) ----------

/** Ergebnis von export_score_pdf: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt). */
export interface ScorePdfExportResult {
  path: string;
}

/** Export-Variante für export_score_pdf: nur noch "student" (id = Schüler-ID). Der Klassen-PDF-Export („Notenübersicht Fach · Klasse“) läuft über exportClassPdf/export_class_pdf. */
export type ScoreExportVariant = "class" | "student";

/**
 * Exportiert eine Score-Seite direkt als PDF-Datei an `targetPath` (Rust-seitig via Typst
 * in-process kompiliert — identisch auf allen Plattformen, unabhängig vom Theme).
 * Daten kommen aus denselben read-only Commands der Score-Seiten
 * (`class_score_overview` / `student_score_overview`), keine neuen Queries.
 * `showComments` / `colorGrades` / `stichtag` spiegeln den Zustand der exportierten Ansicht
 * (Kommentar-Toggle, Farb-Einstellung, Stichtag als ISO JJJJ-MM-TT wie auf der Seite).
 * `term` („hj1“/„hj2“, optional): Halbjahres-Filter wie in `classOverview` — bei aktivierter
 * Funktion erscheint „Halbjahr 1“/„Halbjahr 2“ (ohne Filter „Ganzjährig“) im PDF-Kopf und
 * die Daten sind entsprechend gefiltert; bei deaktivierter Funktion wird der Parameter
 * ignoriert (kein Halbjahr-Hinweis im Kopf).
 */
export function exportScorePdf(
  targetPath: string,
  variant: ScoreExportVariant,
  id: number,
  showComments: boolean,
  colorGrades: boolean,
  stichtag: string,
  term?: TermFilter | null,
): Promise<ScorePdfExportResult> {
  return call<ScorePdfExportResult>("export_score_pdf", {
    targetPath,
    variant,
    id,
    showComments,
    colorGrades,
    stichtag,
    term: term ?? null,
  });
}

/** Ergebnis von export_class_pdf: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt). */
export interface ClassPdfExportResult {
  path: string;
}

/**
 * Exportiert die Klassenübersicht (Notenübersicht Fach · Klasse, Template
 * klassenuebersicht.typ) direkt als PDF-Datei an `targetPath` (Rust-seitig via Typst
 * in-process kompiliert). `classId` ist die Klassen-ID (eine Klasse = ein Fach),
 * `nameMode` das aktuell gewählte Namensformat („lastFirst“/„firstLast“), `colorGrades`
 * spiegelt die Farb-Einstellung.
 */
export function exportClassPdf(
  targetPath: string,
  classId: number,
  nameMode: NameDisplayMode,
  colorGrades: boolean,
): Promise<ClassPdfExportResult> {
  return call<ClassPdfExportResult>("export_class_pdf", {
    targetPath,
    classId,
    nameMode,
    colorGrades,
  });
}

// ---------- Leistungs-Export (Detailansicht /assessments/[id], direktes PDF via Typst im Backend) ----------

/** Ergebnis von export_exam_pdf: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt). */
export interface ExamPdfExportResult {
  path: string;
}

/**
 * Exportiert die Leistungs-Detailansicht (exam_id) direkt als PDF-Datei an `targetPath`
 * (Rust-seitig via Typst in-process kompiliert — identisch auf allen Plattformen, unabhängig
 * vom Theme). Alle Daten kommen in einem Durchgang aus dem Backend (bestehende read-only
 * Impls der Detailansicht), es gibt keine neuen Queries.
 * `nameMode` ist das aktuell gewählte Namensformat („lastFirst“/„firstLast“), `studentOrder`
 * die in der UI angezeigte Reihenfolge der Schüler-IDs (sortStudents, deutsche Collation) —
 * das PDF sortiert exakt wie die Detailansicht. `colorGrades` spiegelt die Farb-Einstellung,
 * `stichtag` (ISO JJJJ-MM-TT) wird als Exportdatum ausgegeben.
 */
export function exportExamPdf(
  targetPath: string,
  examId: number,
  nameMode: NameDisplayMode,
  studentOrder: number[],
  colorGrades: boolean,
  stichtag: string,
): Promise<ExamPdfExportResult> {
  return call<ExamPdfExportResult>("export_exam_pdf", {
    targetPath,
    examId,
    nameMode,
    studentOrder,
    colorGrades,
    stichtag,
  });
}

// ---------- Dashboard (read-only) ----------

/** Eine anstehende Leistung (Datum heute oder in der Zukunft) für das Dashboard. */
export interface DashboardUpcomingExam {
  exam_id: number;
  class_id: number;
  class_name: string;
  subject_name: string;
  date: string;
  kind: string;
  title: string | null;
  /** Erfassungsmodus der Leistung (Migration 0008): "points" | "direct" | "average". */
  input_mode: InputMode;
  /** Gesamtpunktzahl der Leistung — nur noch DTO-Feld (nicht mehr gepflegt); für die Readiness zählt allein has_tasks. */
  max_points: number | null;
  /** Hat die Leistung mindestens eine Aufgabe (EXISTS auf exam_tasks)? */
  has_tasks: boolean;
}

/** Eine vergangene Leistung mit noch fehlenden Noten inkl. Erfassungs-Zähler. */
export interface DashboardIncompleteExam {
  exam_id: number;
  class_id: number;
  class_name: string;
  subject_name: string;
  date: string;
  kind: string;
  title: string | null;
  /** Schüler der Klasse mit erfasster Note. */
  entered: number;
  /** Schüler der Klasse insgesamt. */
  total: number;
  /** Ganze Tage zwischen date und dem übergebenen today (positiv = Vergangenheit). */
  days_since: number;
  /** Fehlende Noten (total - entered). */
  missing: number;
}

/** Eine Klasse des Dashboards: Fach inkl. Farben, Schülerzahl und gewichteter Klassenschnitt. */
export interface DashboardClass {
  class_id: number;
  name: string;
  /** Notenschema der Klasse (Bewertungssystem für die Anzeige des Schnitts). */
  grading_scheme_id: number;
  /** Fach der Klasse (classes.subject_id, Migration 0010). */
  subject_id: number;
  /** Individuelle Farbübersteuerung der Klasse (null = Fachfarbe des Fachs). */
  color: string | null;
  student_count: number;
  /** Gewichteter Klassenschnitt (KA + Einzelnoten), null wenn keine Noten vorliegen. */
  class_average: number | null;
}

/** Eine zuletzt erfasste Note (Klassenarbeits- oder Einzelnote) für das Dashboard. */
export interface DashboardRecentGrade {
  grade_id: number;
  student_id: number;
  first_name: string;
  last_name: string;
  class_id: number;
  class_name: string;
  subject_name: string;
  exam_id: number | null;
  /** Art der Leistung bei KA-Noten, sonst Notentyp der Einzelnote. */
  kind: string;
  value: number;
  date: string;
}

/** Eine Leistungsart mit ihrer Notenzahl in der Notenbasis einer Klasse. */
export interface GradeBasisKind {
  /**
   * Leistungsart der zugehörigen Leistung (exams.kind) bzw. Notentyp der Einzelnote
   * (grades.grade_type, wenn exam_id null).
   */
  name: string;
  count: number;
}

/** Notenbasis einer aktiven Klasse für den Dashboard-Hinweisstreifen. */
export interface GradeBasis {
  class_id: number;
  /**
   * Noten je Leistungsart (nur count > 0), sortiert nach name — die sichtbare
   * Reihenfolge nach den Stammdaten-Leistungsarten (listExamKinds) macht das Frontend.
   */
  kinds: GradeBasisKind[];
  /** Schülerzahl der Klasse (wie in DashboardClass.student_count). */
  student_count: number;
}

/** Summe der erfassten Minuten je Zeiterfassungs-Kategorie für eine Kalenderwoche. */
export interface DashboardTimeCategoryMinutes {
  /**
   * Name der Kategorie (time_categories.name) — die Farbe fehlt bewusst, die
   * Farbauflösung läuft im Frontend über die Kategorie-Verwaltung (listTimeCategories).
   */
  category: string;
  minutes: number;
}

/** Zeiterfassung der aktuellen Kalenderwoche (Mo–So, aus `today` abgeleitet) vs. Vorwoche. */
export interface DashboardTimeWeek {
  /** Summen je Kategorie für die aktuelle Woche, nach Minuten absteigend. */
  current: DashboardTimeCategoryMinutes[];
  /** Summen je Kategorie für die Vorwoche, nach Minuten absteigend. */
  previous: DashboardTimeCategoryMinutes[];
  current_total_minutes: number;
  previous_total_minutes: number;
}

/** EIN read-only Aufruf für das Dashboard: alle Widgets in einem Ergebnis. */
export interface DashboardSummary {
  upcoming_exams: DashboardUpcomingExam[];
  incomplete_exams: DashboardIncompleteExam[];
  classes: DashboardClass[];
  recent_grades: DashboardRecentGrade[];
  /** Notenbasis je aktiver Klasse (gleiche Reihenfolge wie `classes`). */
  grade_basis: GradeBasis[];
  /**
   * Anzeige-Label des Zeitfensters der Notenbasis („Halbjahr 1“/„Halbjahr 2“, aus `today`
   * abgeleitet) — null, wenn das Halbjahres-Feature deaktiviert ist („gesamten Bestand“).
   */
  grade_basis_label: string | null;
  /** Zeiterfassung: aktuelle Woche vs. Vorwoche (Kalenderwoche Mo–So aus `today`). */
  time_week: DashboardTimeWeek;
}

/**
 * Lädt die Dashboard-Daten in EINEM Aufruf. `today` ist das heutige Datum als
 * ISO-String (JJJJ-MM-TT, lokale Zeit) und wird im Backend validiert; die Aufteilung
 * anstehend (>= today) / unvollständig (< today) läuft dort lexikografisch auf den ISO-Strings.
 */
export function dashboardSummary(today: string): Promise<DashboardSummary> {
  return call<DashboardSummary>("dashboard_summary", { today });
}

// ---------- Nerd-Statistics (read-only) ----------

/** Datensatz-Anzahl einer Tabelle. */
export interface TableRowCount {
  table: string;
  count: number;
}

/** Eine Schema-Migration mit ihrem Anwendungsstand. */
export interface MigrationInfo {
  version: number;
  name: string;
  /** true, wenn die Migration angewendet ist (version <= PRAGMA user_version). */
  applied: boolean;
}

/** Read-only Diagnose-Informationen zur SQLite-Datenbank (Abschnitt "Nerd-Statistics" auf /config). */
export interface DbStats {
  db_path: string;
  db_size_bytes: number;
  tables: TableRowCount[];
  user_version: number;
  migrations: MigrationInfo[];
}

/** EIN read-only Aufruf für die Nerd-Statistics: Pfad/Größe der DB, Zeilen je Tabelle, Migrationsstand. */
export function dbStats(): Promise<DbStats> {
  return call<DbStats>("db_stats");
}

// ---------- Backup & Export / Danger Zone (Config-Bereich „Daten“) ----------

/** Ergebnis von create_backup: der absolute Pfad der erstellten Backup-Datei. */
export interface BackupResult {
  path: string;
}

/**
 * Ergebnis von restore_backup. `safety_backup_path` ist das zwingend vor dem Restore
 * automatisch angelegte Sicherheits-Backup der Live-DB im App-Data-Verzeichnis;
 * `backup_user_version`/`user_version` zeigen, ob Migrationen nachgezogen wurden
 * (ältere Backup-DB: backup_user_version < user_version).
 */
export interface RestoreResult {
  source_path: string;
  safety_backup_path: string;
  backup_user_version: number;
  user_version: number;
}

/** Ergebnis von export_csv: Zielverzeichnis und die geschriebenen Dateien (eine je Tabelle). */
export interface CsvExportResult {
  dir: string;
  files: string[];
}

/** Einheit, die in der Danger Zone gezielt gelöscht werden kann. */
export type DeletionKind = "class" | "subject" | "grading_scheme";

/**
 * Vorschau/Zusammenfassung einer gezielten Löschung (Zahlen aus der DB) — wird vor dem
 * Bestätigungsdialog ans UI geliefert und nach erfolgreichem Löschen als Ergebnis zurückgegeben.
 * `confirm_text` ist der Text, den der Nutzer zur Bestätigung tippen muss (Name der Einheit).
 */
export interface DeletionPreview {
  kind: DeletionKind;
  id: number;
  label: string;
  confirm_text: string;
  students: number;
  exams: number;
  grades: number;
  exam_tasks: number;
  task_points: number;
  /** Betroffene Zeiteinträge (time_entries): bleiben als Journal erhalten, verlieren aber die Verknüpfung. */
  time_entries: number;
  /** Nur bei grading_scheme: Anzahl der Klassen, die das Schema verwenden. */
  in_use_classes: number;
  /** true, wenn die Löschung blockiert ist (z. B. Notenschema in Benutzung). */
  blocked: boolean;
  block_reason: string | null;
}

/**
 * Sichert die Live-DB per SQLite-Backup-API an `targetPath` (vom Nutzer per Datei-Dialog
 * gewählt; Default-Name mit Zeitstempel, z. B. classmate-backup-2026-11-29.sqlite).
 */
export function createBackup(targetPath: string): Promise<BackupResult> {
  return call<BackupResult>("create_backup", { targetPath });
}

/**
 * Stellt die DB aus `sourcePath` wieder her. Validiert die Datei als ClassMate-DB, legt
 * zwingend ein Sicherheits-Backup der aktuellen DB im App-Data-Dir an (Pfad im Ergebnis),
 * ersetzt die aktive DB, zieht fehlende Migrationen nach. Das Frontend lädt danach die App neu.
 */
export function restoreBackup(sourcePath: string): Promise<RestoreResult> {
  return call<RestoreResult>("restore_backup", { sourcePath });
}

/**
 * Exportiert eine CSV-Datei je Tabelle (UTF-8 mit BOM, `;`-Trennzeichen für de-DE Excel)
 * in `targetDir`. Read-only.
 */
export function exportCsv(targetDir: string): Promise<CsvExportResult> {
  return call<CsvExportResult>("export_csv", { targetDir });
}

/**
 * Danger Zone: löscht ALLE Daten und spielt alle Migrationen von null ab (frisches Schema).
 * Das Frontend lädt danach die App neu.
 */
export function resetDatabase(): Promise<void> {
  return call<void>("reset_database");
}

/** Vorschau einer gezielten Löschung: betroffene Zahlen + Blockade-Status (für den Bestätigungsdialog). */
export function deletionPreview(kind: DeletionKind, id: number): Promise<DeletionPreview> {
  return call<DeletionPreview>("deletion_preview", { kind, id });
}

/**
 * Gezielte Löschung einer Einheit (transaktional, alles oder nichts; Kaskaden über die
 * FKs/explizite Child-DELETEs). Liefert die tatsächlich betroffenen Zahlen zurück.
 * Vorher muss ein Backup angelegt worden sein (UI-Flow: Datei-Dialog → createBackup).
 */
export function deleteEntity(kind: DeletionKind, id: number): Promise<DeletionPreview> {
  return call<DeletionPreview>("delete_entity", { kind, id });
}

// ---------- App-Info (read-only) ----------

/**
 * App-Version aus tauri.conf.json — nicht hardcoded. Nutzt die bestehende Tauri-Mechanik
 * `plugin:app|version` (entspricht `getVersion()` aus @tauri-apps/api/app; über `core:default`
 * in capabilities/default.json freigegeben), hier zentral über invoke() gebündelt.
 */
export function appVersion(): Promise<string> {
  return call<string>("plugin:app|version");
}

// ---------- In-App-Update (tauri-plugin-updater) ----------

// `check`/`Update` kommen vom Plugin (kein eigener Command) — die Wrapper normalisieren
// Fehler nur wie `call<T>`: Klartext-Meldung via errorMessage. Es gibt bewusst KEINEN
// automatischen Check beim Start; einziger Auslöser ist der Button auf /config/ueber.

export type { Update } from "@tauri-apps/plugin-updater";

/**
 * Prüft den in tauri.conf.json konfigurierten Update-Endpunkt. Ergebnis `null`, wenn die
 * laufende Version aktuell ist, sonst das `Update`-Objekt (version, currentVersion, date, body).
 */
export async function updateCheck(): Promise<Update | null> {
  try {
    return await check();
  } catch (error) {
    throw new Error(errorMessage(error));
  }
}

/** Kumulierter Download-Fortschritt: heruntergeladene Bytes und Gesamtgröße (falls bekannt). */
export interface UpdateProgress {
  downloadedBytes: number;
  totalBytes: number | null;
}

/**
 * Lädt das Update herunter und installiert es (downloadAndInstall). `onProgress` erhält
 * kumulierte Bytes + Gesamtgröße (Prozent nur, wenn der Server contentLength liefert).
 * Auf Linux/macOS ist danach ein Neustart nötig — siehe restartApp().
 */
export async function updateInstall(
  update: Update,
  onProgress?: (progress: UpdateProgress) => void,
): Promise<void> {
  try {
    let downloadedBytes = 0;
    let totalBytes: number | null = null;
    await update.downloadAndInstall((event) => {
      if (!onProgress) return;
      if (event.event === "Started") {
        totalBytes = event.data.contentLength ?? null;
      } else if (event.event === "Progress") {
        downloadedBytes += event.data.chunkLength;
        onProgress({ downloadedBytes, totalBytes });
      }
    });
  } catch (error) {
    throw new Error(errorMessage(error));
  }
}

/** Startet die App neu, damit ein installiertes Update aktiv wird (AppHandle::restart im Backend). */
export function restartApp(): Promise<void> {
  return call<void>("restart_app");
}

// ---------- Generische App-Settings (app_settings-Key-Value-Tabelle, Migration 0005) ----------

/**
 * Liest mehrere Keys aus der `app_settings`-Tabelle (Migration 0005). Ergebnis in der
 * Reihenfolge der Anfrage: (key, value) mit value = null, wenn der Key nicht existiert.
 */
export function getSettings(keys: string[]): Promise<[string, string | null][]> {
  return call<[string, string | null][]>("get_settings", { keys });
}

/** Schreibt einen einzelnen Key in die `app_settings`-Tabelle (UPSERT, generisch). */
export function setSetting(key: string, value: string): Promise<void> {
  return call<void>("set_setting", { key, value });
}

// ---------- Zeiterfassung (time_entries, Migration 0018; Kategorien: 0019) ----------

/**
 * Eine konfigurierbare Zeiterfassungs-Kategorie (time_categories, Migration 0019).
 * Liste kommt aus listTimeCategories in ID-Reihenfolge.
 */
export interface TimeCategory {
  id: number;
  name: string;
}

/** Eingabe für createTimeCategory / updateTimeCategory (nur der Name; trimmt das Backend). */
export interface TimeCategoryInput {
  name: string;
}

/**
 * Ein Zeiteintrag. `start_time`/`end_time` sind null, wenn der Eintrag keine Uhrzeit hat;
 * `class_id`/`subject_id`/`exam_id` sind optionale Referenzen (null = nicht zugeordnet);
 * `category_id` verweist auf time_categories (NOT NULL, Migration 0019).
 */
export interface TimeEntry {
  id: number;
  date: string;
  start_time: string | null;
  end_time: string | null;
  duration_minutes: number;
  category_id: number;
  class_id: number | null;
  subject_id: number | null;
  exam_id: number | null;
  note: string | null;
}

/**
 * Eingabe für createTimeEntry / updateTimeEntry (Command-Argumente camelCase).
 * `id` ist nur bei updateTimeEntry relevant (dort Pflicht).
 * Validierung im Backend: Datum JJJJ-MM-TT; Start-/Endzeit beide oder keins (HH:MM,
 * Mitternachtüberschreitung +24h erlaubt, Fensterdauer muss zu durationMinutes passen);
 * durationMinutes 1..=1440; categoryId muss in time_categories existieren;
 * classId/subjectId/examId müssen existieren, falls gesetzt.
 */
export interface TimeEntryInput {
  id?: number | null;
  date: string;
  startTime?: string | null;
  endTime?: string | null;
  durationMinutes: number;
  categoryId: number;
  classId?: number | null;
  subjectId?: number | null;
  examId?: number | null;
  note?: string | null;
}

/**
 * Filter für listTimeEntries — alle Felder optional, kombinatorisch per UND verknüpft.
 * `dateFrom`/`dateTo` sind inklusive Grenzen (ISO JJJJ-MM-TT); `categoryId` filtert
 * über die Kategorie-ID (Migration 0019).
 */
export interface TimeEntryFilter {
  dateFrom?: string | null;
  dateTo?: string | null;
  categoryId?: number | null;
  classId?: number | null;
  subjectId?: number | null;
  examId?: number | null;
}

/** Legt einen Zeiteintrag an (Einträge ohne Uhrzeit sind zulässig). */
export function createTimeEntry(input: TimeEntryInput): Promise<TimeEntry> {
  return call<TimeEntry>("create_time_entry", { input });
}

/** Aktualisiert einen Zeiteintrag (`input.id` Pflicht). Fehler, wenn die ID nicht existiert. */
export function updateTimeEntry(input: TimeEntryInput): Promise<TimeEntry> {
  return call<TimeEntry>("update_time_entry", { input });
}

/** Löscht einen Zeiteintrag. Fehler, wenn die ID nicht existiert. */
export function deleteTimeEntry(id: number): Promise<void> {
  return call<void>("delete_time_entry", { id });
}

/** Listet Zeiteinträge, optional gefiltert; Sortierung: Datum aufsteigend, dann ID. */
export function listTimeEntries(filter?: TimeEntryFilter | null): Promise<TimeEntry[]> {
  return call<TimeEntry[]>("list_time_entries", { filter: filter ?? {} });
}

// ---------- Zeiterfassungs-Kategorien (time_categories, Migration 0019) ----------

/** Listet alle Kategorien in ID-Reihenfolge (sichtbare Reihenfolge in Dropdowns/Charts). */
export function listTimeCategories(): Promise<TimeCategory[]> {
  return call<TimeCategory[]>("list_time_categories");
}

/** Legt eine Kategorie an (Name wird getrimmt; UNIQUE-Verstoß als Klartext-Fehler). */
export function createTimeCategory(input: TimeCategoryInput): Promise<TimeCategory> {
  return call<TimeCategory>("create_time_category", { name: input.name });
}

/** Benennt eine Kategorie um (ID + neuer Name; UNIQUE-Verstoß als Klartext-Fehler). */
export function updateTimeCategory(id: number, input: TimeCategoryInput): Promise<TimeCategory> {
  return call<TimeCategory>("update_time_category", { id, name: input.name });
}

/**
 * Löscht eine Kategorie. Verweigert, wenn noch Zeiteinträge sie verwenden, und wenn sie
 * die letzte verbleibende Kategorie ist — beides als Klartext-Fehler.
 */
export function deleteTimeCategory(id: number): Promise<void> {
  return call<void>("delete_time_category", { id });
}
