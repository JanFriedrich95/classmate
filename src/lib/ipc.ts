import { invoke } from "@tauri-apps/api/core";

// Spiegeln die serde-Serialisierung der Rust-Typen in src-tauri/src/commands/mod.rs
// (Feldnamen bleiben snake_case, nur Command-Argumente werden von Tauri camelCase erwartet).

export interface Class {
  id: number;
  name: string;
  /** Notenschema der Klasse (Bewertungssystem), siehe grading_schemes. */
  grading_scheme_id: number;
  /** Archiv-Flag (Migration 0007): archivierte Klassen erscheinen nur im Archiv-Bereich. */
  archived: boolean;
}

/** Richtung eines Notenschemas: 'grade' (Noten, kleiner ist besser) oder 'points' (Punkte, größer ist besser). */
export type SchemeKind = "grade" | "points";

/** Rundung des Prozentwerts vor der Schwellenabfrage: 'none' oder 'ceil' (BW: aufrunden). */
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
}

export interface Subject {
  id: number;
  name: string;
}

export interface Exam {
  id: number;
  subject_id: number;
  class_id: number;
  date: string;
  kind: string;
  title: string | null;
  weighting: number;
  /** Gesamtpunktzahl der Arbeit (Nenner für den Prozentwert im Punktesystem), sonst null. */
  max_points: number | null;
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

/** Eine Schülerzeile der Punkte-Übersicht; `points[i]` gehört zu `tasks[i]` (null = nicht eingetragen). `sum`/`grade` sind null, solange nicht alle Aufgaben Punkte haben. */
export interface ExamPointOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  points: (number | null)[];
  sum: number | null;
  grade: number | null;
}

/** EIN Aufruf für die Punkte-Übersicht einer Leistung: Aufgaben als Spalten, Schüler als Zeilen. Die Note wird über das Schema umgerechnet; das Schema liegt bei. */
export interface ExamPointOverview {
  exam_id: number;
  tasks: ExamPointOverviewTask[];
  max_points: number | null;
  /** Notenschema der Klasse dieser Leistung (inkl. Schwellen für Anzeige/Notenspiegel). */
  scheme: GradingScheme;
  rows: ExamPointOverviewRow[];
}

/** Feste Notentypen für Einzelnoten (CHECK-Constraint in Migration 0004). */
export type GradeType = "muendlich" | "heft" | "sonstige";

/** Eine Note. `exam_id` ist null bei Einzelnoten; `weighting`/`grade_type` sind nur dort relevant. */
export interface Grade {
  id: number;
  subject_id: number;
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

/** Eine Einzelnote (exam_id null) inkl. Fachname für die Anzeige im Dialog. */
export interface IndividualGrade {
  id: number;
  subject_id: number;
  subject_name: string;
  class_id: number;
  student_id: number;
  value: number;
  weighting: number;
  grade_type: GradeType;
  date: string;
  note: string | null;
}

/** Eine Zeile der Leistungs-Übersicht; `value` ist null, wenn noch keine Note vergeben wurde. */
export interface ExamOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  value: number | null;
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
  /** Gewichtung der Leistung für gewichtete Schnitte. */
  weighting: number;
  /** Prozentuale Wirkung der Gewichtung im Fach der Klasse (Anteil 0..=1), null wenn nicht berechenbar. */
  weight_percent: number | null;
}

/** Eine Zeile der Klassen-Übersicht; `values[i]` gehört zu `columns[i]`, null = keine Note. `individual_grades` sind die Einzelnoten des Schülers (keine Raster-Spalten, fließen aber gewichtet in den Schnitt ein). `average` ist der gewichtete Schnitt über alle Noten des Schülers in der Klasse (Backend), null = keine Noten. */
export interface ClassOverviewRow {
  student_id: number;
  first_name: string;
  last_name: string;
  values: (number | null)[];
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

/** Argumente für add_exam/update_exam (Command-Argumente sind camelCase). */
export interface NewExam {
  subjectId: number;
  classId: number;
  date: string;
  kind: string;
  title?: string | null;
  weighting?: number | null;
  maxPoints?: number | null;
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
 * Klassenliste. Standardmäßig nur aktive Klassen (`archived = false`); mit
 * `includeArchived = true` zusätzlich die archivierten (Archiv-Bereich auf /classes).
 */
export function listClasses(includeArchived = false): Promise<Class[]> {
  return call<Class[]>("list_classes", { includeArchived });
}

/** Legt eine Klasse an; ohne `gradingSchemeId` verwendet das Backend das Default-Schema (Noten 1-6). */
export function addClass(name: string, gradingSchemeId?: number | null): Promise<Class> {
  return call<Class>("add_class", { name, gradingSchemeId: gradingSchemeId ?? null });
}

export function updateClass(id: number, name: string, gradingSchemeId: number): Promise<Class> {
  return call<Class>("update_class", { id, name, gradingSchemeId });
}

export function deleteClass(id: number): Promise<void> {
  return call<void>("delete_class", { id });
}

/**
 * Schaltet das Archiv-Flag einer Klasse um (archivieren / wiederherstellen).
 * Beim Wiederherstellen kann der globale UNIQUE-Constraint auf `classes.name` greifen,
 * wenn der Name inzwischen vergeben ist — das Backend meldet dann eine Klartext-Fehlermeldung.
 */
export function setClassArchived(classId: number, archived: boolean): Promise<Class> {
  return call<Class>("set_class_archived", { classId, archived });
}

/**
 * Hochstufen einer Klasse (Schuljahreswechsel), transaktional im Backend (alles oder nichts):
 * neue Klasse mit `newName` und gleichem Notenschema, Schüler als NEUE Datensätze kopiert,
 * Quellklasse wird archiviert. Noten/Leistungen/Aufgaben werden NICHT kopiert — die neue
 * Klasse startet ohne Bewertungen. Liefert die neue Klasse zurück.
 */
export function promoteClass(classId: number, newName: string): Promise<Class> {
  return call<Class>("promote_class", { classId, newName });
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

export function deleteStudent(id: number): Promise<void> {
  return call<void>("delete_student", { id });
}

// ---------- Klassen-Übersicht ----------

export function classOverview(classId: number): Promise<ClassOverview> {
  return call<ClassOverview>("class_overview", { classId });
}

// ---------- Fächer ----------

export function listSubjects(): Promise<Subject[]> {
  return call<Subject[]>("list_subjects");
}

export function addSubject(name: string): Promise<Subject> {
  return call<Subject>("add_subject", { name });
}

export function updateSubject(id: number, name: string): Promise<Subject> {
  return call<Subject>("update_subject", { id, name });
}

export function deleteSubject(id: number): Promise<void> {
  return call<void>("delete_subject", { id });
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
    subjectId: exam.subjectId,
    classId: exam.classId,
    date: exam.date,
    kind: exam.kind,
    title: exam.title ?? null,
    weighting: exam.weighting ?? null,
    maxPoints: exam.maxPoints ?? null,
  });
}

export function updateExam(id: number, exam: NewExam): Promise<Exam> {
  return call<Exam>("update_exam", {
    id,
    subjectId: exam.subjectId,
    classId: exam.classId,
    date: exam.date,
    kind: exam.kind,
    title: exam.title ?? null,
    weighting: exam.weighting ?? null,
    maxPoints: exam.maxPoints ?? null,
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

// ---------- Noten ----------

export function listExamOverview(examId: number): Promise<ExamOverviewRow[]> {
  return call<ExamOverviewRow[]>("list_exam_overview", { examId });
}

export function listStudentAverages(classId: number, subjectId: number): Promise<StudentAverage[]> {
  return call<StudentAverage[]>("list_student_averages", { classId, subjectId });
}

export function setGrade(examId: number, studentId: number, value: number): Promise<void> {
  return call<void>("set_grade", { examId, studentId, value });
}

// ---------- Einzelnoten (Noten ohne Klassenarbeitsbezug) ----------

/** Argumente für add_individual_grade (Command-Argumente sind camelCase). */
export interface NewIndividualGrade {
  classId: number;
  studentId: number;
  subjectId: number;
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
    subjectId: grade.subjectId,
    value: grade.value,
    weighting: grade.weighting ?? null,
    gradeType: grade.gradeType,
    date: grade.date,
    note: grade.note ?? null,
  });
}

/** Alle Einzelnoten eines Schülers, optional auf ein Fach eingeschränkt, chronologisch absteigend. */
export function listIndividualGrades(
  studentId: number,
  subjectId?: number | null,
): Promise<IndividualGrade[]> {
  return call<IndividualGrade[]>("list_individual_grades", {
    studentId,
    subjectId: subjectId ?? null,
  });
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
    subjectId: grade.subjectId,
    value: grade.value,
    weighting: grade.weighting ?? null,
    gradeType: grade.gradeType,
    date: grade.date,
    note: grade.note ?? null,
  });
}

// ---------- Gewichtung: aufgelöste Prozentwirkung ----------

/**
 * Prozentuale Wirkung einer Gewichtung (Anteil 0..=1, null wenn nicht berechenbar).
 * `studentId`: relativ zum Gesamtgewicht der Noten dieses Schülers im Fach;
 * ohne: relativ zum Gesamtgewicht aller Noten des Fachs in der Klasse.
 * `replaceWeight`: bisherige Gewichtung des bearbeiteten Datensatzes (Edit-Flow),
 * sonst null (Create-Flow — die Gewichtung käme neu hinzu).
 */
export function weightPercent(
  classId: number,
  subjectId: number,
  weighting: number,
  studentId?: number | null,
  replaceWeight?: number | null,
): Promise<number | null> {
  return call<number | null>("weight_percent", {
    classId,
    subjectId,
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
  nr: number,
  title: string | null,
  maxPoints: number,
): Promise<ExamTask> {
  return call<ExamTask>("add_exam_task", { examId, nr, title, maxPoints });
}

export function updateExamTask(
  id: number,
  nr: number,
  title: string | null,
  maxPoints: number,
): Promise<ExamTask> {
  return call<ExamTask>("update_exam_task", { id, nr, title, maxPoints });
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

// ---------- Score-Seite eines Schülers (read-only) ----------

/**
 * Eine Leistung auf der Score-Seite eines Schülers: Metadaten plus eingetragene Punkte je
 * Aufgabe, Punktsumme, daraus berechneter Prozentwert und Schema-Wert der Note
 * (`value` = grades.value, dieselbe Quelle wie der gewichtete Schnitt).
 */
export interface StudentScoreExam {
  exam_id: number;
  subject_id: number;
  date: string;
  kind: string;
  title: string | null;
  weighting: number;
  /** Gesamtpunktzahl der Arbeit (Nenner), sonst null. */
  max_points: number | null;
  /** Aufgaben der Leistung (Punktesystem); leer bei rein manueller Notenvergabe. */
  tasks: ExamPointOverviewTask[];
  /** Punkte des Schülers je Aufgabe (`points[i]` gehört zu `tasks[i]`, null = nicht eingetragen). */
  points: (number | null)[];
  /** Punktsumme — nur wenn für alle Aufgaben Punkte vorliegen, sonst null. */
  sum_points: number | null;
  /** Prozentwert der Punktsumme (0..=100); null ohne vollständige Summe/bestimmbaren Nenner. */
  percent: number | null;
  /** Schema-Wert der Note (Note bzw. Notenpunkte); null, wenn keine Note vorliegt. */
  value: number | null;
  /** Prozentuale Wirkung der Gewichtung im Fach des Schülers (Anteil 0..=1), null wenn nicht berechenbar. */
  weight_percent: number | null;
}

/** Eine Einzelnote des Schülers auf der Score-Seite inkl. aufgelöstem Prozentanteil. */
export interface StudentScoreIndividualGrade extends IndividualGrade {
  weight_percent: number | null;
}

/** Ein Fach auf der Score-Seite: Leistungen + Einzelnoten + voraussichtliche Endnote. */
export interface StudentScoreSubject {
  subject_id: number;
  subject_name: string;
  exams: StudentScoreExam[];
  individual_grades: StudentScoreIndividualGrade[];
  /** Gewichteter Mittelwert aller Noten des Schülers im Fach (Backend `weighted_average`); null ohne Noten. */
  average: number | null;
}

/** EIN read-only Aufruf für die Score-Seite: Kopf (Schüler, Klasse, Notenschema) plus je Fach Leistungen und Einzelnoten. */
export interface StudentScoreOverview {
  student_id: number;
  first_name: string;
  last_name: string;
  class_id: number;
  class_name: string;
  /** Archiv-Flag der Klasse — die Score-Seite ist auch für archivierte Klassen aufrufbar. */
  archived: boolean;
  /** Notenschema der Klasse (Bewertungssystem für Anzeige/Farbskala der Werte). */
  scheme: GradingScheme;
  subjects: StudentScoreSubject[];
}

/**
 * Lädt die Score-Seite eines Schülers in EINEM read-only Aufruf: je Fach Leistungen mit
 * Punkten/Prozent/Schema-Wert und Einzelnoten (jeweils mit Gewichtung und aufgelöstem
 * Prozentanteil) sowie die voraussichtliche Endnote je Fach (gewichteter Mittelwert,
 * bestehende Backend-Berechnung).
 */
export function studentScoreOverview(classId: number, studentId: number): Promise<StudentScoreOverview> {
  return call<StudentScoreOverview>("student_score_overview", { classId, studentId });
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
}

/** Eine Klasse des Dashboards: Schülerzahl und gewichteter Klassenschnitt. */
export interface DashboardClass {
  class_id: number;
  name: string;
  /** Notenschema der Klasse (Bewertungssystem für die Anzeige des Schnitts). */
  grading_scheme_id: number;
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

/** EIN read-only Aufruf für das Dashboard: alle Widgets in einem Ergebnis. */
export interface DashboardSummary {
  upcoming_exams: DashboardUpcomingExam[];
  incomplete_exams: DashboardIncompleteExam[];
  classes: DashboardClass[];
  recent_grades: DashboardRecentGrade[];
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

// ---------- App-Info (read-only) ----------

/**
 * App-Version aus tauri.conf.json — nicht hardcoded. Nutzt die bestehende Tauri-Mechanik
 * `plugin:app|version` (entspricht `getVersion()` aus @tauri-apps/api/app; über `core:default`
 * in capabilities/default.json freigegeben), hier zentral über invoke() gebündelt.
 */
export function appVersion(): Promise<string> {
  return call<string>("plugin:app|version");
}
