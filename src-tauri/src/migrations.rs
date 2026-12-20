//! Schema-Migrationen via rusqlite_migration (Versionierung über PRAGMA user_version).

use rusqlite_migration::{M, Migrations};

/// Migration 0001_baseline: alle bisherigen CREATE-TABLE-Statements, unverändert.
pub(crate) const BASELINE_SQL: &str = "
CREATE TABLE IF NOT EXISTS classes (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS students (
    id INTEGER PRIMARY KEY,
    class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
    first_name TEXT NOT NULL,
    last_name TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS subjects (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS class_subjects (
    class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
    subject_id INTEGER NOT NULL REFERENCES subjects(id) ON DELETE CASCADE,
    PRIMARY KEY (class_id, subject_id)
);
CREATE TABLE IF NOT EXISTS exams (
    id INTEGER PRIMARY KEY,
    subject_id INTEGER NOT NULL REFERENCES subjects(id),
    class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT,
    weighting REAL NOT NULL DEFAULT 1.0
);
CREATE TABLE IF NOT EXISTS grades (
    id INTEGER PRIMARY KEY,
    subject_id INTEGER NOT NULL REFERENCES subjects(id) ON DELETE CASCADE,
    class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
    student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
    exam_id INTEGER REFERENCES exams(id) ON DELETE CASCADE,
    value REAL NOT NULL,
    date TEXT NOT NULL,
    note TEXT
);
";

/// Migration 0002: class_subjects entfällt — Fächer sind rein global und werden
/// ausschließlich über exams mit Klassen verknüpft.
const DROP_CLASS_SUBJECTS_SQL: &str = "DROP TABLE IF EXISTS class_subjects;";

/// Migration 0003: Punktesystem für Leistungen. `exams` wird um die optionalen
/// Spalten max_points (Gesamtpunktzahl), grade1_from (Punkteschwelle Note 1) und
/// grade6_upto (Punkteschwelle Note 6) erweitert; dazu die neuen Tabellen
/// exam_tasks (Aufgaben je Arbeit) und task_points (Punkte je Schüler und Aufgabe).
/// SQLite erlaubt pro ALTER TABLE nur eine Spalte, daher drei Statements.
const EXAM_POINTS_SQL: &str = "
ALTER TABLE exams ADD COLUMN max_points REAL;
ALTER TABLE exams ADD COLUMN grade1_from REAL;
ALTER TABLE exams ADD COLUMN grade6_upto REAL;
CREATE TABLE IF NOT EXISTS exam_tasks (
    id INTEGER PRIMARY KEY,
    exam_id INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
    nr INTEGER NOT NULL,
    title TEXT,
    max_points REAL NOT NULL,
    UNIQUE(exam_id, nr)
);
CREATE TABLE IF NOT EXISTS task_points (
    id INTEGER PRIMARY KEY,
    task_id INTEGER NOT NULL REFERENCES exam_tasks(id) ON DELETE CASCADE,
    student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
    points REAL NOT NULL,
    UNIQUE(task_id, student_id)
);
";

/// Migration 0004: Einzelnoten (Noten ohne Klassenarbeitsbezug, exam_id IS NULL).
/// `grades` wird um zwei Spalten erweitert: `weighting` (nur für Einzelnoten
/// relevant; bei Klassenarbeitsnoten bleibt die Gewichtung der Arbeit maßgeblich)
/// und `grade_type` mit CHECK-Constraint auf die festen Werte 'muendlich', 'heft',
/// 'sonstige' (kein Lookup-Table). SQLite erlaubt pro ALTER TABLE nur eine Spalte,
/// daher zwei Statements. Bestehende Zeilen erhalten die Defaults 1.0/'muendlich'.
const INDIVIDUAL_GRADES_SQL: &str = "
ALTER TABLE grades ADD COLUMN weighting REAL NOT NULL DEFAULT 1.0;
ALTER TABLE grades ADD COLUMN grade_type TEXT NOT NULL DEFAULT 'muendlich'
    CHECK (grade_type IN ('muendlich', 'heft', 'sonstige'));
";

/// Migration 0005: schlanke Key-Value-Tabelle für App-Einstellungen (z. B. Fenstergeometrie).
const APP_SETTINGS_SQL: &str = "
CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Migration 0006: Notenschemata (Bewertungssysteme) als konfigurierbare Umrechnungstabellen.
///
/// Designentscheidung (Dokumentation): Die Umrechnung Punktsumme -> Notenwert läuft ab jetzt
/// AUSSCHLIESSLICH über die Schema-Tabelle (Prozentanteil -> Wert). Die pro-Arbeit-Schwellen
/// `exams.grade1_from` / `exams.grade6_upto` entfallen (DROP COLUMN); `exams.max_points` bleibt
/// als Nenner für den Prozentwert. Bereits berechnete Noten in `grades` bleiben gespeichert und
/// nutzbar; Recomputes (z. B. nach Punkte-Änderung) laufen über die Schema-Tabelle der Klasse.
///
/// `kind` unterscheidet 'grade' (Noten, kleiner ist besser: 1 = Bestnote) von 'points'
/// (Notenpunkte, größer ist besser: 15 = Bestnote) — maßgeblich für Sortierung, Farbskala und
/// Anzeige. `rounding_mode` 'ceil' rundet den Prozentwert vor der Schwellenabfrage auf
/// (z. B. 26,6 % -> 27 %).
///
/// Schwellen-Semantik (siehe grading::value_from_percent): 'points' inklusiv (p >= min_percent),
/// 'grade' exklusiv (p > min_percent) — dadurch reproduziert die Seed-Tabelle
/// "Noten (1-6)" die bisherige lineare Notenformel inkl. kaufmännischer 0,25-Rundung exakt
/// (z. B. 39/40 = 97,5 % -> Note 1,25 wie bisher).
///
/// `classes.grading_scheme_id` bekommt das Default-Schema "Noten (1-6)" (id 1). ADD COLUMN mit
/// REFERENCES + NOT NULL DEFAULT ist unter aktiviertem PRAGMA foreign_keys nicht erlaubt, daher
/// ohne FK-Klausel; die Integrität wird app-seitig gehalten (commands: Existenzprüfung bei
/// add/update_class, Löschsperre für verwendete Schemata in delete_grading_scheme).
const GRADING_SCHEMES_SQL: &str = "
CREATE TABLE IF NOT EXISTS grading_schemes (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('grade', 'points')),
    min_value REAL NOT NULL,
    max_value REAL NOT NULL,
    step REAL NOT NULL CHECK (step > 0),
    rounding_mode TEXT NOT NULL DEFAULT 'none' CHECK (rounding_mode IN ('none', 'ceil'))
);
CREATE TABLE IF NOT EXISTS grading_scheme_thresholds (
    id INTEGER PRIMARY KEY,
    scheme_id INTEGER NOT NULL REFERENCES grading_schemes(id) ON DELETE CASCADE,
    value REAL NOT NULL,
    min_percent REAL NOT NULL CHECK (min_percent BETWEEN 0 AND 100),
    UNIQUE (scheme_id, value)
);
INSERT INTO grading_schemes (id, name, kind, min_value, max_value, step, rounding_mode) VALUES
    (1, 'Noten (1-6)', 'grade', 1.0, 6.0, 0.25, 'none'),
    (2, 'Punkte KMK-Standard (15-0)', 'points', 0.0, 15.0, 1.0, 'none'),
    (3, 'Punkte KMK (BW, aufrunden)', 'points', 0.0, 15.0, 1.0, 'ceil')
ON CONFLICT DO NOTHING;
-- Notenskala 1-6 in 0,25-Schritten: min_percent(v) = (6-v)*20 - 2,5, bei v = 6,0 auf 0 gekappt.
INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent) VALUES
    (1, 6.00, 0.0), (1, 5.75, 2.5), (1, 5.50, 7.5), (1, 5.25, 12.5), (1, 5.00, 17.5),
    (1, 4.75, 22.5), (1, 4.50, 27.5), (1, 4.25, 32.5), (1, 4.00, 37.5), (1, 3.75, 42.5),
    (1, 3.50, 47.5), (1, 3.25, 52.5), (1, 3.00, 57.5), (1, 2.75, 62.5), (1, 2.50, 67.5),
    (1, 2.25, 72.5), (1, 2.00, 77.5), (1, 1.75, 82.5), (1, 1.50, 87.5), (1, 1.25, 92.5),
    (1, 1.00, 97.5)
ON CONFLICT DO NOTHING;
-- KMK-Standardtabelle (Prozentanteil -> Notenpunkte) für Schema 2.
INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent) VALUES
    (2, 15, 95.0), (2, 14, 90.0), (2, 13, 85.0), (2, 12, 80.0), (2, 11, 75.0), (2, 10, 70.0),
    (2, 9, 65.0), (2, 8, 60.0), (2, 7, 55.0), (2, 6, 50.0), (2, 5, 45.0), (2, 4, 40.0),
    (2, 3, 33.0), (2, 2, 27.0), (2, 1, 20.0), (2, 0, 0.0)
ON CONFLICT DO NOTHING;
-- BW-Variante (Schema 3): gleiche Tabelle, Aufrunden steht in grading_schemes.rounding_mode.
INSERT INTO grading_scheme_thresholds (scheme_id, value, min_percent)
    SELECT 3, value, min_percent FROM grading_scheme_thresholds WHERE scheme_id = 2
ON CONFLICT DO NOTHING;
ALTER TABLE classes ADD COLUMN grading_scheme_id INTEGER NOT NULL DEFAULT 1;
ALTER TABLE exams DROP COLUMN grade1_from;
ALTER TABLE exams DROP COLUMN grade6_upto;
";

/// Migration 0007: Archiv-Flag für Klassen (Schuljahreswechsel). `archived = 1` blendet die
/// Klasse aus allen Standard-Ansichten aus (Listen, Dashboard, Dropdowns); erreichbar bleibt
/// sie ausschließlich über den Archiv-Bereich (list_classes/list_exams mit include_archived).
/// Alle Noten/Leistungen der archivierten Klasse bleiben vollständig erhalten; beim Duplizieren
/// (duplicate_class, reiner Command — kein Schema) werden die Schüler als NEUE Datensätze in die
/// neue Klasse kopiert.
///
/// Designentscheidung (historisch, durch Migration 0024 aufgehoben): `classes.name` blieb zunächst
/// GLOBAL UNIQUE (kein partieller Index "UNIQUE nur je archived-Zustand"). Begründung: (1) die
/// Migration blieb ein einfaches, idempotentes ADD COLUMN ohne Rebuild der Tabelle; (2) beim
/// Duplizieren war zunächst ein NEUER Name vorgesehen (10a -> 11a), ein Doppel-Name wäre
/// fachlich falsch gewesen; (3) das Wiederherstellen einer archivierten Klasse, deren Name
/// inzwischen anderweitig vergeben ist, schlug sauber mit SQLITE_CONSTRAINT_UNIQUE fehl und
/// wurde als Klartext-Meldung ausgegeben — statt stillschweigender Dubletten. Die Kopier-Logik
/// selbst liegt in commands::duplicate_class (Transaktion), nicht im Schema.
const ARCHIVED_CLASSES_SQL: &str =
    "ALTER TABLE classes ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;";

/// Migration 0008: Leistungs-Modell — Unterteilung in einfache und berechnete Leistungen.
///
/// `exams.input_mode` ('direct' | 'points', Default 'points') steuert, wie die Note einer
/// Leistung erfasst wird: 'points' = berechnete Leistung aus Aufgabenpunkten (bisheriger
/// Flow: max_points + exam_tasks + task_points, Auto-Note über das Schema der Klasse);
/// 'direct' = einfache Leistung, die Note wird direkt im Notenraster erfasst (kein
/// Punkte-/Aufgabenbezug).
///
/// `exams.grade1_from` / `exams.grade6_upto` (REAL NULL, Prozentwerte 0..=100) sind optionale
/// pro-Leistungs-Übersteuerungen der Benotungsschwellen („1 ab X %“, „6 bis Y %“) — nur
/// relevant bei input_mode 'points' in Verbindung mit einem 'grade'-Schema der Klasse;
/// NULL = Schema-Defaults der Klasse (siehe grading::effective_grade_thresholds). Bei
/// 'points'-Schemata greifen sie nicht (dort nicht übersteuerbar). Migration 0006
/// hatte die alten pro-Arbeit-Schwellen entfernt; 0008 führt sie als optionale, NULL-fähige
/// Overrides wieder ein.
///
/// Designentscheidung (Dokumentation): Bestehende Arbeiten bekommen input_mode 'points'
/// und NULL-Overrides — der bisherige Flow bleibt damit vollständig unverändert und alle
/// bestehenden Dev-Daten bleiben nutzbar. Beim nachträglichen Wechsel einer bestehenden
/// Leistung auf 'direct' bleiben exam_tasks/task_points in der DB erhalten, werden aber
/// nicht mehr verwendet (Recompute ignoriert 'direct'-Leistungen, siehe
/// commands::recompute_exam_grade); die bisher berechneten Noten bleiben als direkt
/// erfasste Noten stehen. Umgekehrt (Wechsel zurück auf 'points') greifen die Punkte
/// wieder und die Noten werden neu berechnet.
const EXAM_INPUT_MODE_SQL: &str = "
ALTER TABLE exams ADD COLUMN input_mode TEXT NOT NULL DEFAULT 'points'
    CHECK (input_mode IN ('direct', 'points'));
ALTER TABLE exams ADD COLUMN grade1_from REAL;
ALTER TABLE exams ADD COLUMN grade6_upto REAL;
";

/// Migration 0009: Kommentare. `students.comment` (TEXT NULL) ist der allgemeine
/// Schüler-Kommentar (Erfassung in der Schülerliste, Anzeige auf der Score-Seite);
/// bestehende Schüler erhalten NULL (unberührt). Kommentare zu einzelnen erfassten
/// Noten laufen weiter über die bestehende Spalte `grades.note` (seit 0001, bisher nur
/// über den Einzelnoten-Dialog befüllt) — bewusst KEINE neue Spalte, die Semantik
/// („Notiz/Kommentar zu dieser Note“) ist identisch; 0009 ergänzt nur das fehlende UI
/// und die Commands dafür (set_grade_note, optionaler note-Parameter in set_grade).
const COMMENTS_SQL: &str = "ALTER TABLE students ADD COLUMN comment TEXT;";

/// Migration 0010: Fach wandert von der Leistung auf die Klasse (eine Klasse = ein Fach)
/// plus Farbsystem.
///
/// - `subjects.color` TEXT NOT NULL: CSS-Farbcode als #RRGGBB (CHECK per GLOB, beide
///   Hex-Ziffernfälle). Default '#6b7280' (neutrales Grau); bestehende Fächer bekommen
///   danach deterministisch eine Farbe aus der festen 10er-Palette (CASE über (id-1)%10 —
///   die Hex-Werte spiegeln COLOR_PALETTE in commands/mod.rs, siehe Test
///   `palette_in_migration_sql_matches_color_palette`).
/// - `classes.subject_id` NOT NULL mit FK auf subjects(id): das Fach der Klasse.
/// - `classes.color` TEXT NULL: NULL = Fachfarbe (Default), Wert = individuelle
///   Übersteuerung der Klasse (CHECK wie bei subjects, NULL erlaubt).
///
/// Datenübernahme (Backfill, dokumentiert):
/// 1. Klasse MIT Leistungen: häufigstes Fach ihrer Leistungen (exams.subject_id,
///    GROUP BY + COUNT(*) DESC, Tie-Break kleinste subject_id für Determinismus).
/// 2. Klasse OHNE Leistungen: erstes Fach der subjects-Tabelle (ORDER BY id LIMIT 1).
/// 3. Edge Case „Klassen existieren, aber gar kein Fach“: Fallback-Fach „Allgemein“
///    wird angelegt, damit das NOT NULL-Feld erfüllbar ist (sonst würde der Rebuild
///    fehlschlagen). Betrifft nur Datenbestände, die vor 0010 ohne jegliches Fach
///    angelegt wurden.
///
/// `classes.subject_id` kann per ALTER TABLE ADD COLUMN nicht direkt NOT NULL gesetzt
/// werden (kein konstanter Default möglich), daher Table-Rebuild: neue Tabelle mit
/// NOT NULL + FK, Daten kopieren, alte droppen, umbenennen. WICHTIG: Das DROP TABLE
/// löst mit aktivem `PRAGMA foreign_keys` ein implizites DELETE aus, das per
/// ON DELETE CASCADE students/exams/grades löschen würde — `defer_foreign_keys` hilft
/// dagegen NICHT (Kaskaden sind Aktionen, keine Prüfungen). rusqlite schaltet
/// foreign_keys an jeder neuen Connection automatisch AN, und rusqlite_migration
/// lässt es innerhalb der Migrationstransaktion nicht mehr umstellen; alle
/// Aufrufstellen (lib.rs, backup.rs) setzen `PRAGMA foreign_keys = OFF` daher VOR
/// `to_latest()` und danach wieder AN. `PRAGMA defer_foreign_keys = ON` im SQL bleibt
/// als harmlose Absicherung bestehen.
///
/// `exams.subject_id` und `grades.subject_id` bleiben nach 0010 als Legacy-Spalten
/// bestehen (sie wurden von add_exam/update_exam/set_grade und den Recompute-Pfaden
/// noch mit dem Fach der Klasse beschrieben, aber von keiner Lese-Query mehr gelesen)
/// und werden in Migration 0011 entfernt.
///
/// Warnung bei mehreren Fächern je Klasse: die Migration selbst kann nichts „anzeigen“;
/// lib.rs loggt nach den Migrationen per log::warn! jede Klasse, deren Leistungen mehr
/// als ein Fach umfassen (diese Klassen müssen ggf. geteilt werden).
const CLASS_SUBJECT_COLOR_SQL: &str = "
PRAGMA defer_foreign_keys = ON;
ALTER TABLE subjects ADD COLUMN color TEXT NOT NULL DEFAULT '#6b7280'
    CHECK (color GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]');
UPDATE subjects SET color = CASE ((id - 1) % 10)
    WHEN 0 THEN '#e11d48' WHEN 1 THEN '#ea580c' WHEN 2 THEN '#d97706' WHEN 3 THEN '#65a30d'
    WHEN 4 THEN '#16a34a' WHEN 5 THEN '#0d9488' WHEN 6 THEN '#0284c7' WHEN 7 THEN '#2563eb'
    WHEN 8 THEN '#7c3aed' ELSE '#db2777' END;
ALTER TABLE classes ADD COLUMN subject_id INTEGER REFERENCES subjects(id);
ALTER TABLE classes ADD COLUMN color TEXT
    CHECK (color IS NULL OR color GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]');
INSERT INTO subjects (name, color) SELECT 'Allgemein', '#6b7280'
    WHERE NOT EXISTS (SELECT 1 FROM subjects) AND EXISTS (SELECT 1 FROM classes);
UPDATE classes SET subject_id = (
    SELECT e.subject_id FROM exams e WHERE e.class_id = classes.id
    GROUP BY e.subject_id ORDER BY COUNT(*) DESC, e.subject_id LIMIT 1
) WHERE EXISTS (SELECT 1 FROM exams e WHERE e.class_id = classes.id);
UPDATE classes SET subject_id = (SELECT id FROM subjects ORDER BY id LIMIT 1)
    WHERE subject_id IS NULL;
CREATE TABLE classes_new (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    grading_scheme_id INTEGER NOT NULL DEFAULT 1,
    archived INTEGER NOT NULL DEFAULT 0,
    subject_id INTEGER NOT NULL REFERENCES subjects(id),
    color TEXT CHECK (color IS NULL OR color GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]')
);
INSERT INTO classes_new (id, name, grading_scheme_id, archived, subject_id, color)
    SELECT id, name, grading_scheme_id, archived, subject_id, color FROM classes;
DROP TABLE classes;
ALTER TABLE classes_new RENAME TO classes;
";

/// Migration 0011: Legacy-Spalten `exams.subject_id` und `grades.subject_id` entfernen.
///
/// Seit 0010 („eine Klasse = ein Fach“) ist die Fachverknüpfung über `classes.subject_id`
/// modelliert. Die beiden Spalten wurden von add_exam/update_exam/set_grade und den
/// Recompute-Pfaden noch mit dem Fach der Klasse beschrieben, aber von keiner Lese-Query
/// mehr gelesen; delete_subject prüfte sie zuletzt noch als In-Use-Schutz — ab 0011 läuft
/// der Schutz ausschließlich über classes.subject_id.
///
/// Begründung DROP COLUMN statt Table-Rebuild: Der Rebuild in 0010 war nötig, weil
/// ADD COLUMN eine NOT-NULL-Spalte mit FK-Referenz nicht ausdrücken kann. DROP COLUMN
/// dagegen wird von SQLite ab 3.35 nativ unterstützt (rusqlite bundled liegt mit 3.51.1
/// darüber) und entfernt die FK-Klausel mit der Spalte — ein Rebuild der Tabellen ist
/// nicht nötig. PRAGMA foreign_keys wird wie gehabt vor der Migration OFF gesetzt (alle
/// Aufrufstellen in lib.rs/backup.rs) und danach wieder ON.
const DROP_LEGACY_SUBJECT_COLUMNS_SQL: &str = "
ALTER TABLE exams DROP COLUMN subject_id;
ALTER TABLE grades DROP COLUMN subject_id;
";

/// Migration 0012: Leistungsarten (exams.kind) als konfigurierbare Liste.
///
/// `exam_kinds` ist die Lookup-Tabelle für das Dropdown „Leistungsart“ beim Anlegen/
/// Bearbeiten einer Leistung (Commands list/create/update/delete_exam_kind, Verwaltungs-UI
/// unter /config/leistungsarten). Die Verknüpfung zu bestehenden Leistungen bleibt der
/// NAME als String (exams.kind ist TEXT, kein FK-Umbau): Ein Rename in update_exam_kind
/// zieht bestehende exams per UPDATE mit (gleiche Transaktion), ein Löschen wird verweigert,
/// solange exams mit diesem kind existieren (In-Use-Schutz im Command, nicht per FK).
///
/// Seed: exakt die bisherige Festwertliste des Frontends (EXAM_KINDS in src/lib/exam-kinds.ts:
/// Klausur, Test, Mündlich, Referat, Hausaufgabe, Sonstiges) mit sort_order 0..5 — damit
/// bestehende Dev-DBs keine „dangling kinds“ bekommen und das Dropdown nach der Migration
/// unverändert aussieht. ON CONFLICT DO NOTHING hält den Seed idempotent (analog zu 0006);
/// bestehende exams.kind-Werte werden NICHT migriert (Spalte bleibt TEXT).
const EXAM_KINDS_SQL: &str = "
CREATE TABLE IF NOT EXISTS exam_kinds (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0
);
INSERT INTO exam_kinds (name, sort_order) VALUES
    ('Klausur', 0),
    ('Test', 1),
    ('Mündlich', 2),
    ('Referat', 3),
    ('Hausaufgabe', 4),
    ('Sonstiges', 5)
ON CONFLICT DO NOTHING;
";

/// Migration 0013: Sperre vollständiger Schülerzeilen in der Leistungs-Detailansicht.
/// exam_row_locks speichert (exam_id, student_id)-Paare, deren Zeile als „gesperrt"
/// (readonly im View-Mode) markiert ist. Kein Timestamp: Die Vollständigkeitsprüfung
/// läuft datenbasiert bei jedem Laden der Detailansicht neu (idempotent).
const EXAM_ROW_LOCKS_SQL: &str = "
CREATE TABLE IF NOT EXISTS exam_row_locks (
    exam_id INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE,
    student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
    PRIMARY KEY (exam_id, student_id)
);
";

/// Migration 0014: Icon je Leistungsart. `exam_kinds.icon` (TEXT NULL) speichert den
/// Lucide-Icon-Schlüssel (z. B. 'file-text') aus der kuratierten Liste des Frontends
/// (EXAM_KIND_ICON_OPTIONS in src/lib/exam-kinds.ts); NULL = neutrales Standard-Icon.
/// Backfill: die sechs Default-Arten bekommen exakt die Icons, die bisher fest in
/// EXAM_KIND_ICONS (altes exam-kinds.ts) verdrahtet waren — Anzeige bleibt identisch.
/// Eigene (custom) Arten starten mit NULL. Es gibt bewusst keine FK/CHECK auf eine
/// Icon-Tabelle: Icons sind reine Frontend-Darstellung, die DB speichert nur den Schlüssel.
const EXAM_KINDS_ICON_SQL: &str = "
ALTER TABLE exam_kinds ADD COLUMN icon TEXT;
UPDATE exam_kinds SET icon = CASE name
    WHEN 'Klausur' THEN 'file-text'
    WHEN 'Test' THEN 'clipboard-list'
    WHEN 'Mündlich' THEN 'message-circle'
    WHEN 'Referat' THEN 'presentation'
    WHEN 'Hausaufgabe' THEN 'book-open'
    WHEN 'Sonstiges' THEN 'circle-question-mark'
    ELSE icon END;
";

/// Migration 0015: Sortierreihenfolge der Fächer. `subjects.sort_order` (INTEGER NOT NULL,
/// Default 0) ist die sichtbare Reihenfolge in der Stammdaten-Liste; geändert wird sie nur
/// über das Command reorder_subjects (sort_order = Positionsindex). Backfill: alphabetisch
/// nach name (COLLATE NOCASE, dann id) — damit bestehende Installationen dieselbe Reihenfolge
/// behalten, die list_subjects bisher per ORDER BY name geliefert hat.
const SUBJECTS_SORT_ORDER_SQL: &str = "
ALTER TABLE subjects ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;
UPDATE subjects SET sort_order = (
    SELECT COUNT(*) FROM subjects s2
    WHERE s2.name COLLATE NOCASE < subjects.name COLLATE NOCASE
       OR (s2.name = subjects.name COLLATE NOCASE AND s2.id < subjects.id)
);
";

/// Migration 0016: Defaults für die konfigurierbaren Viertelschritt-Zeichen der
/// Punkte-/Noteneingabe in der bestehenden Key-Value-Tabelle `app_settings` (0005).
/// Pro Schritt genau ein Zeichen (x,25 / x,5 / x,75); Default # / . / ^. INSERT OR IGNORE:
/// bestehende Werte (z. B. vom Nutzer geänderte Zeichen) bleiben erhalten. Validierung
/// (genau 1 Zeichen, keine Ziffer, kein Komma, paarweise verschieden) liegt im Frontend
/// (src/lib/quarter-chars.ts) bzw. in den set_setting-Aufrufen der Konfigurationsseite.
const QUARTER_CHAR_DEFAULTS_SQL: &str = "
INSERT OR IGNORE INTO app_settings (key, value) VALUES
    ('quarter_char_25', '#'),
    ('quarter_char_50', '.'),
    ('quarter_char_75', '^');
";

/// Migration 0017: Erfassungsmodus 'average' (Durchschnittsleistung mündlicher
/// Einzelnoten) für `exams.input_mode`.
///
/// SQLite kann eine CHECK-Constraint nicht per ALTER ändern, daher Table-Rebuild
/// (Muster wie 0010): neue Tabelle mit um 'average' erweitertem CHECK, Daten kopieren,
/// alte droppen, umbenennen. PRAGMA foreign_keys ist an allen Aufrufstellen (lib.rs,
/// backup.rs) vor den Migrationen OFF — das DROP löst sonst per ON DELETE CASCADE
/// grades/exam_tasks/exam_row_locks aus. Die FK-Klauseln der Child-Tabellen zeigen
/// weiter auf den Namen „exams“ und lösen nach dem RENAME auf die neue Tabelle auf.
///
/// Halbjahr-Dimension: bewusst KEINE term-Spalte an exams — das Halbjahr einer Leistung
/// wird wie bisher abgeleitet aus dem Datum über die konfigurierbare Grenze
/// (terms::term_of_date, Schuljahr August–Juli), nicht gespeichert.
const EXAM_AVERAGE_MODE_SQL: &str = "
PRAGMA defer_foreign_keys = ON;
CREATE TABLE exams_new (
    id INTEGER PRIMARY KEY,
    class_id INTEGER NOT NULL REFERENCES classes(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    kind TEXT NOT NULL,
    title TEXT,
    weighting REAL NOT NULL DEFAULT 1.0,
    max_points REAL,
    input_mode TEXT NOT NULL DEFAULT 'points'
        CHECK (input_mode IN ('direct', 'points', 'average')),
    grade1_from REAL,
    grade6_upto REAL
);
INSERT INTO exams_new (id, class_id, date, kind, title, weighting, max_points,
                        input_mode, grade1_from, grade6_upto)
    SELECT id, class_id, date, kind, title, weighting, max_points,
           input_mode, grade1_from, grade6_upto
    FROM exams;
DROP TABLE exams;
ALTER TABLE exams_new RENAME TO exams;
";

/// Migration 0018: Zeiterfassung (time_entries). Ein Eintrag erfasst Arbeitszeit an einem
/// Datum (ISO JJJJ-MM-TT) mit optionaler Uhrzeit-Spanne (start_time/end_time, HH:MM —
/// beide oder keins; end < start = Mitternachtüberschreitung, +24h) und einer Dauer in
/// Minuten. `category` bleibt bewusst TEXT mit CHECK (keine eigene Lookup-Tabelle).
/// class_id/subject_id/exam_id sind optionale FKs (NULL = nicht zugeordnet); die
/// Existenz wird app-seitig in den Commands geprüft (Klartext statt rotem SQLite-FK-Fehler).
const TIME_ENTRIES_SQL: &str = "
CREATE TABLE IF NOT EXISTS time_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    start_time TEXT,
    end_time TEXT,
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0 AND duration_minutes <= 1440),
    category TEXT NOT NULL CHECK (category IN
        ('unterricht','vorbereitung','nachbereitung','korrektur',
         'konferenz','sonstiges')),
    class_id INTEGER NULL REFERENCES classes(id),
    subject_id INTEGER NULL REFERENCES subjects(id),
    exam_id INTEGER NULL REFERENCES exams(id),
    note TEXT
);
CREATE INDEX IF NOT EXISTS idx_time_entries_date ON time_entries(date);
CREATE INDEX IF NOT EXISTS idx_time_entries_category ON time_entries(category);
";

/// Migration 0019: Zeiterfassungs-Kategorien als konfigurierbare Stammdaten
/// (time_categories). `time_entries.category` (TEXT mit CHECK auf sechs feste Werte,
/// Migration 0018) wird durch `category_id INTEGER NOT NULL REFERENCES time_categories(id)`
/// ersetzt.
///
/// Designentscheidung (Dokumentation): Table-Rebuild statt ADD COLUMN + DROP COLUMN —
/// eine NOT-NULL-Spalte ohne Default (bewusst KEIN Default: die Kategorie muss immer
/// explizit gesetzt werden) lässt sich per ALTER TABLE nicht anlegen, und das Entfernen
/// der alten Spalte plus Backfill ist im Rebuild in einem Schritt erledigt (Muster wie
/// 0010/0017). PRAGMA foreign_keys ist an allen Aufrufstellen (lib.rs, backup.rs) vor den
/// Migrationen OFF, daher löscht das DROP TABLE keine Child-Zeilen (time_entries hat keine).
/// Backfill: category_id wird über den Namen aus den geseedeten Kategorien zugeordnet;
/// ein Eintrag mit unbekanntem Alt-Kategorienamen (nur möglich bei manueller DB-Pflege,
/// das CHECK ließ nur die sechs Werte zu) fällt auf die erste Kategorie zurück, damit
/// das NOT NULL erfüllbar bleibt. Seed-Reihenfolge = bisherige Festwertliste, damit die
/// IDs 1..6 exakt den bisherigen Kategorien entsprechen (Farbzuordnung im Frontend).
/// ON CONFLICT DO NOTHING hält den Seed idempotent. Der alte Index idx_time_entries_category
/// fällt mit der Tabelle weg, idx_time_entries_category_id ersetzt ihn.
const TIME_CATEGORIES_SQL: &str = "
CREATE TABLE IF NOT EXISTS time_categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE
);
INSERT INTO time_categories (name) VALUES
    ('unterricht'),
    ('vorbereitung'),
    ('nachbereitung'),
    ('korrektur'),
    ('konferenz'),
    ('sonstiges')
ON CONFLICT DO NOTHING;
CREATE TABLE time_entries_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    start_time TEXT,
    end_time TEXT,
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0 AND duration_minutes <= 1440),
    category_id INTEGER NOT NULL REFERENCES time_categories(id),
    class_id INTEGER NULL REFERENCES classes(id),
    subject_id INTEGER NULL REFERENCES subjects(id),
    exam_id INTEGER NULL REFERENCES exams(id),
    note TEXT
);
INSERT INTO time_entries_new (id, date, start_time, end_time, duration_minutes,
                              category_id, class_id, subject_id, exam_id, note)
    SELECT id, date, start_time, end_time, duration_minutes,
           COALESCE((SELECT tc.id FROM time_categories tc WHERE tc.name = time_entries.category),
                    (SELECT MIN(id) FROM time_categories)),
           class_id, subject_id, exam_id, note
    FROM time_entries;
DROP TABLE time_entries;
ALTER TABLE time_entries_new RENAME TO time_entries;
CREATE INDEX IF NOT EXISTS idx_time_entries_date ON time_entries(date);
CREATE INDEX IF NOT EXISTS idx_time_entries_category_id ON time_entries(category_id);
";

/// Migration 0020: Bestehensgrenze (grading_schemes.passing_value). Optionaler REAL-Wert
/// auf der Skala des Schemas (min/max/step-Raster); NULL = keine Bestehensgrenze.
/// Additiv wie die früheren ADD-COLUMN-Migrationen (rusqlite_migration wendet jede
/// Migration nur einmal an).
const PASSING_VALUE_SQL: &str = "
ALTER TABLE grading_schemes ADD COLUMN passing_value REAL NULL;
";

/// Migration 0021: Neutrale Namen für die in 0006 geseedeten Punkteschemata
/// ('Punkte KMK-Standard (15-0)' -> 'Punkte (15–0)', 'Punkte KMK (BW, aufrunden)' ->
/// 'Punkte (15–0, Aufrunden)'). Reine Umbenennung der Seed-Zeilen; die IDs 1..3 bleiben
/// stabil, da Klassen per grading_scheme_id referenzieren. Der UPDATE läuft
/// AUSSCHLIESSLICH über exakten Namensvergleich (WHERE name = '...'), damit vom Nutzer
/// umbenannte Schemata (gleiche ID, anderer Name) unberührt bleiben. Die Down-Migration
/// stellt die alten Namen per exaktem Vergleich wieder her.
const SCHEMA_SEED_NAMES_SQL: &str = "
UPDATE grading_schemes SET name = 'Punkte (15–0)' WHERE name = 'Punkte KMK-Standard (15-0)';
UPDATE grading_schemes SET name = 'Punkte (15–0, Aufrunden)' WHERE name = 'Punkte KMK (BW, aufrunden)';
";
const SCHEMA_SEED_NAMES_DOWN_SQL: &str = "
UPDATE grading_schemes SET name = 'Punkte KMK-Standard (15-0)' WHERE name = 'Punkte (15–0)';
UPDATE grading_schemes SET name = 'Punkte KMK (BW, aufrunden)' WHERE name = 'Punkte (15–0, Aufrunden)';
";

/// Migration 0022: Globaler Fallback für die Bestehensgrenze (Frontend-Anzeige/KPIs) in der
/// bestehenden Key-Value-Tabelle `app_settings` (0005). Key `pass_fallback_percent`, Default '50':
/// Schemata ohne eigenes `passing_value` (Migration 0020) lösen die Bestehensgrenze als
/// Schema-Wert bei diesem Prozentanteil der Punktzahl auf (Default 50 %). Reine
/// Frontend-Einstellung — das Backend (grading.rs is_passed) bleibt bei seiner None-Semantik.
/// ON CONFLICT DO NOTHING: eine bestehende Nutzereinstellung bleibt erhalten. Storage/Laden
/// ausschließlich über die generischen Commands get_settings/set_setting (settings.rs),
/// Validierung (0..100) liegt im Frontend. Die Down-Migration entfernt den Key wieder.
const PASS_FALLBACK_PERCENT_SQL: &str = "
INSERT INTO app_settings (key, value) VALUES ('pass_fallback_percent', '50')
ON CONFLICT(key) DO NOTHING;
";
const PASS_FALLBACK_PERCENT_DOWN_SQL: &str = "
DELETE FROM app_settings WHERE key = 'pass_fallback_percent';
";

/// Migration 0023 (Release-Blocker B1 + L2): time_entries-Fremdschlüssel werden
/// lösch-sicher, und fehlende Indizes auf FK-/Filterspalten werden ergänzt.
///
/// B1 — Table-Rebuild von time_entries (SQLite kann FKs nicht per ALTER ändern):
/// `class_id`, `subject_id`, `exam_id` bekommen `ON DELETE SET NULL` — Zeiteinträge
/// bleiben als Journal erhalten und verlieren beim Löschen von Klasse/Fach/Leistung
/// nur die Verknüpfung (kein roher SQLITE_CONSTRAINT_FOREIGNKEY mehr).
/// `category_id` bleibt NOT NULL REFERENCES time_categories(id) ohne ON-DELETE-Klausel
/// (RESTRICT-Verhalten): SET NULL ist dort fachlich nicht möglich, weil die Spalte NOT
/// NULL ist. Der app-seitige Pre-Check in delete_time_category liefert dafür einen
/// verständlichen Klartext-Fehler, solange Einträge die Kategorie referenzieren.
///
/// PRAGMA foreign_keys: rusqlite_migration führt jede Migration in einer Transaktion
/// aus, in der `PRAGMA foreign_keys` ein No-Op wäre — alle Aufrufstellen (lib.rs,
/// backup.rs) setzen es daher VOR den Migrationen auf OFF und DANACH auf ON (DROP TABLE
/// darf ohne FK-Prüfung keine Child-Zeilen kaskadieren; time_entries hat ohnehin keine).
///
/// Idempotenz: CREATE TABLE ohne IF NOT EXISTS plus INSERT mit expliziter PK ist
/// fehlschlagsicher — ein Zweitlauf (nur manuell, rusqlite_migration wendet 0023 nur
/// einmal an) landet entweder auf identischem Ergebnis (leere neue Tabelle wird
/// 1:1 befüllt) oder bricht mit PK-Konflikt ab, bevor etwas gelöscht wird.
///
/// L2 — Indizes auf FK-/Filterspalten (alle IF NOT EXISTS, idempotent):
/// grades(exam_id, student_id, class_id), students(class_id), exams(class_id),
/// exam_tasks(exam_id), task_points(task_id, student_id),
/// time_entries(class_id, subject_id, exam_id). Die Kategorie-Spalte ist über den
/// bestehenden idx_time_entries_category_id (0019) bereits indiziert.
const TIME_ENTRIES_FK_SET_NULL_SQL: &str = "
CREATE TABLE time_entries_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    start_time TEXT,
    end_time TEXT,
    duration_minutes INTEGER NOT NULL CHECK (duration_minutes > 0 AND duration_minutes <= 1440),
    category_id INTEGER NOT NULL REFERENCES time_categories(id),
    class_id INTEGER NULL REFERENCES classes(id) ON DELETE SET NULL,
    subject_id INTEGER NULL REFERENCES subjects(id) ON DELETE SET NULL,
    exam_id INTEGER NULL REFERENCES exams(id) ON DELETE SET NULL,
    note TEXT
);
INSERT INTO time_entries_new (id, date, start_time, end_time, duration_minutes,
                              category_id, class_id, subject_id, exam_id, note)
    SELECT id, date, start_time, end_time, duration_minutes,
           category_id, class_id, subject_id, exam_id, note
    FROM time_entries;
DROP TABLE time_entries;
ALTER TABLE time_entries_new RENAME TO time_entries;
CREATE INDEX IF NOT EXISTS idx_time_entries_date ON time_entries(date);
CREATE INDEX IF NOT EXISTS idx_time_entries_category_id ON time_entries(category_id);
CREATE INDEX IF NOT EXISTS idx_time_entries_class_subject_exam
    ON time_entries(class_id, subject_id, exam_id);
CREATE INDEX IF NOT EXISTS idx_grades_exam_student_class
    ON grades(exam_id, student_id, class_id);
CREATE INDEX IF NOT EXISTS idx_students_class ON students(class_id);
CREATE INDEX IF NOT EXISTS idx_exams_class ON exams(class_id);
CREATE INDEX IF NOT EXISTS idx_exam_tasks_exam ON exam_tasks(exam_id);
CREATE INDEX IF NOT EXISTS idx_task_points_task_student ON task_points(task_id, student_id);
";

/// Migration 0024: Klassennamen sind nicht mehr eindeutig — `classes.name` verliert das
/// UNIQUE-Constraint. Die Klasse wird ausschließlich über ihre ID identifiziert; gleiche
/// Namen sind erlaubt (aktiv/archiviert, auch innerhalb desselben Fachs). Das ist eine
/// Fachentscheidung: Zwei Klassen mit gleichem Namen UND gleichem Fach dürfen identisch
/// beschriftet sein — es werden keine zusätzlichen Unterscheidungsmerkmale eingeführt.
///
/// Aufhebung der Designentscheidung aus Migration 0007 (dort noch GLOBAL UNIQUE
/// begründet): 0007 blieb bewusst ein einfaches ADD COLUMN ohne Rebuild; diese Migration
/// holt den Rebuild nach, der für die Aufhebung des Constraints nötig ist.
///
/// Table-Rebuild (Muster wie 0010/0017/0019/0023): SQLite kann UNIQUE-Constraints nicht
/// per ALTER entfernen. Neue Tabelle ohne UNIQUE auf `name`, Daten 1:1 kopieren (IDs,
/// grading_scheme_id, archived, subject_id, color inkl. Defaults und CHECK), alte Tabelle
/// droppen, umbenennen. Einziger entfernter Index ist der UNIQUE-Autoindex auf `name` —
/// es gibt keine weiteren expliziten Indizes auf `classes`. Die Child-Tabellen
/// (students/exams/grades/time_entries) referenzieren `classes(id)` weiterhin per Name
/// und lösen nach dem RENAME auf die neue Tabelle auf.
///
/// PRAGMA foreign_keys: wie bei allen Rebuild-Migrationen setzen die Aufrufstellen
/// (lib.rs, backup.rs) foreign_keys VOR `to_latest()` auf OFF und DANACH auf ON — das
/// DROP TABLE darf ohne FK-Prüfung keine Child-Zeilen kaskadieren. `defer_foreign_keys`
/// bleibt als harmlose Absicherung. Nach dem Rebuild wird per `PRAGMA foreign_key_check`
/// verifiziert, dass keine Fremdschlüsselverletzungen entstanden sind (Test unten).
const CLASS_NAME_NOT_UNIQUE_SQL: &str = "
PRAGMA defer_foreign_keys = ON;
CREATE TABLE classes_new (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    grading_scheme_id INTEGER NOT NULL DEFAULT 1,
    archived INTEGER NOT NULL DEFAULT 0,
    subject_id INTEGER NOT NULL REFERENCES subjects(id),
    color TEXT CHECK (color IS NULL OR color GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]')
);
INSERT INTO classes_new (id, name, grading_scheme_id, archived, subject_id, color)
    SELECT id, name, grading_scheme_id, archived, subject_id, color FROM classes;
DROP TABLE classes;
ALTER TABLE classes_new RENAME TO classes;
";

pub(crate) const MIGRATIONS: &[M] = &[
    M::up(BASELINE_SQL).comment("0001_baseline"),
    M::up(DROP_CLASS_SUBJECTS_SQL).comment("0002_drop_class_subjects"),
    M::up(EXAM_POINTS_SQL).comment("0003_exam_points"),
    M::up(INDIVIDUAL_GRADES_SQL).comment("0004_individual_grades"),
    M::up(APP_SETTINGS_SQL).comment("0005_app_settings"),
    M::up(GRADING_SCHEMES_SQL).comment("0006_grading_schemes"),
    M::up(ARCHIVED_CLASSES_SQL).comment("0007_archived_classes"),
    M::up(EXAM_INPUT_MODE_SQL).comment("0008_exam_input_mode"),
    M::up(COMMENTS_SQL).comment("0009_comments"),
    M::up(CLASS_SUBJECT_COLOR_SQL).comment("0010_class_subject_color"),
    M::up(DROP_LEGACY_SUBJECT_COLUMNS_SQL).comment("0011_drop_legacy_subject_columns"),
    M::up(EXAM_KINDS_SQL).comment("0012_exam_kinds"),
    M::up(EXAM_ROW_LOCKS_SQL).comment("0013_exam_row_locks"),
    M::up(EXAM_KINDS_ICON_SQL).comment("0014_exam_kinds_icon"),
    M::up(SUBJECTS_SORT_ORDER_SQL).comment("0015_subjects_sort_order"),
    M::up(QUARTER_CHAR_DEFAULTS_SQL).comment("0016_quarter_char_defaults"),
    M::up(EXAM_AVERAGE_MODE_SQL).comment("0017_exam_average_mode"),
    M::up(TIME_ENTRIES_SQL).comment("0018_time_entries"),
    M::up(TIME_CATEGORIES_SQL).comment("0019_time_categories"),
    M::up(PASSING_VALUE_SQL).comment("0020_passing_value"),
    M::up(SCHEMA_SEED_NAMES_SQL)
        .down(SCHEMA_SEED_NAMES_DOWN_SQL)
        .comment("0021_seed_scheme_names"),
    M::up(PASS_FALLBACK_PERCENT_SQL)
        .down(PASS_FALLBACK_PERCENT_DOWN_SQL)
        .comment("0022_pass_fallback_percent"),
    M::up(TIME_ENTRIES_FK_SET_NULL_SQL).comment("0023_time_entries_fk_set_null"),
    M::up(CLASS_NAME_NOT_UNIQUE_SQL).comment("0024_classes_name_not_unique"),
];

/// Alle Schema-Migrationen der App, aufsteigend sortiert.
pub fn migrations() -> Migrations<'static> {
    Migrations::from_slice(MIGRATIONS)
}

/// Namen der Migrationen in Anwendungsreihenfolge (Version = Index + 1, passend zu
/// PRAGMA user_version). Gespiegelt aus den Kommentaren in MIGRATIONS — der Test
/// `migration_names_match_migrations` hält beide synchron.
pub const MIGRATION_NAMES: &[&str] = &[
    "0001_baseline",
    "0002_drop_class_subjects",
    "0003_exam_points",
    "0004_individual_grades",
    "0005_app_settings",
    "0006_grading_schemes",
    "0007_archived_classes",
    "0008_exam_input_mode",
    "0009_comments",
    "0010_class_subject_color",
    "0011_drop_legacy_subject_columns",
    "0012_exam_kinds",
    "0013_exam_row_locks",
    "0014_exam_kinds_icon",
    "0015_subjects_sort_order",
    "0016_quarter_char_defaults",
    "0017_exam_average_mode",
    "0018_time_entries",
    "0019_time_categories",
    "0020_passing_value",
    "0021_seed_scheme_names",
    "0022_pass_fallback_percent",
    "0023_time_entries_fk_set_null",
    "0024_classes_name_not_unique",
];

/// Alle Migrationen als (version, name); rusqlite_migration wendet strikt sequenziell
/// an, daher sind genau die Versionen 1..=user_version angewendet.
pub fn migration_names() -> Vec<(i64, &'static str)> {
    MIGRATION_NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| (i as i64 + 1, *name))
        .collect()
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    /// Wie die App (lib.rs/backup.rs): Migrationen laufen mit PRAGMA foreign_keys = OFF —
    /// der Table-Rebuild in 0010 würde sonst per ON DELETE CASCADE die Child-Zeilen
    /// (students/exams/grades) löschen. Danach wieder ON, damit die Assertions mit
    /// aktivem FK prüfen.
    fn migrate_to_latest(conn: &mut Connection) {
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrations().to_latest(conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    }

    use super::*;

    fn user_version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    fn table_exists(conn: &Connection, table: &str) -> bool {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |row| row.get(0),
            )
            .unwrap();
        exists == 1
    }

    fn column_exists(conn: &Connection, table: &str, column: &str) -> bool {
        let mut stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        stmt.query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .any(|name| name.unwrap() == column)
    }

    #[test]
    fn migration_names_match_migrations() {
        // MIGRATION_NAMES und MIGRATIONS müssen dieselbe Länge/Reihenfolge haben,
        // damit migration_names() die Versionen korrekt zuordnet.
        assert_eq!(MIGRATION_NAMES.len(), MIGRATIONS.len());
        let names = migration_names();
        assert_eq!(names.len(), MIGRATIONS.len());
        assert_eq!(names[0], (1, "0001_baseline"));
        assert_eq!(
            names.last().copied(),
            Some((MIGRATIONS.len() as i64, "0024_classes_name_not_unique"))
        );
    }

    /// Hilfskonstrukt: alle Schema-Namen nach id sortiert auslesen.
    fn scheme_names(conn: &Connection) -> Vec<(i64, String)> {
        let mut stmt = conn
            .prepare("SELECT id, name FROM grading_schemes ORDER BY id")
            .unwrap();
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    #[test]
    fn migration_0021_renames_seed_schemes() {
        // Frische DB: nach allen Migrationen tragen die Seed-Schemata die neutralen Namen;
        // das Noten-Schema bleibt unverändert, die IDs bleiben stabil.
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert_eq!(
            scheme_names(&conn),
            vec![
                (1, "Noten (1-6)".to_string()),
                (2, "Punkte (15–0)".to_string()),
                (3, "Punkte (15–0, Aufrunden)".to_string()),
            ]
        );
    }

    #[test]
    fn migration_0021_leaves_user_renamed_schema_untouched() {
        // Bestand auf Stand 0020, bei dem der Nutzer Schema 2 umbenannt hat: Migration 0021
        // darf es nicht anfassen (exakter Namensvergleich), Schema 3 wird umbenannt.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..20]).to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 20);
        conn.execute(
            "UPDATE grading_schemes SET name = 'Mein eigenes Schema' WHERE id = 2",
            [],
        )
        .unwrap();

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 24);
        assert_eq!(
            scheme_names(&conn),
            vec![
                (1, "Noten (1-6)".to_string()),
                (2, "Mein eigenes Schema".to_string()),
                (3, "Punkte (15–0, Aufrunden)".to_string()),
            ]
        );
    }

    #[test]
    fn migration_0021_is_idempotent() {
        // Zweitlauf des UPDATE-Skripts (z. B. manuell erneut ausgeführt) ist ein No-Op:
        // die WHERE-Klauseln greifen nach der Umbenennung nicht mehr.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..20]).to_latest(&mut conn).unwrap();
        conn.execute_batch(SCHEMA_SEED_NAMES_SQL).unwrap();
        conn.execute_batch(SCHEMA_SEED_NAMES_SQL).unwrap();
        assert_eq!(
            scheme_names(&conn),
            vec![
                (1, "Noten (1-6)".to_string()),
                (2, "Punkte (15–0)".to_string()),
                (3, "Punkte (15–0, Aufrunden)".to_string()),
            ]
        );
        // Down-Migration stellt die alten Namen wieder her (exakter Vergleich).
        conn.execute_batch(SCHEMA_SEED_NAMES_DOWN_SQL).unwrap();
        assert_eq!(
            scheme_names(&conn),
            vec![
                (1, "Noten (1-6)".to_string()),
                (2, "Punkte KMK-Standard (15-0)".to_string()),
                (3, "Punkte KMK (BW, aufrunden)".to_string()),
            ]
        );
    }

    #[test]
    fn fresh_db_gets_complete_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        for table in [
            "classes",
            "students",
            "subjects",
            "exams",
            "grades",
            "exam_tasks",
            "task_points",
            "app_settings",
            "grading_schemes",
            "grading_scheme_thresholds",
            "exam_kinds",
            "exam_row_locks",
            "time_entries",
            "time_categories",
        ] {
            assert!(
                table_exists(&conn, table),
                "Tabelle {table} fehlt nach frischer Migration"
            );
        }
        // class_subjects wurde in 0002 entfernt.
        assert!(!table_exists(&conn, "class_subjects"));
        // Migration 0003: exams-Spalte für das Punktesystem. 0006 hatte die damaligen
        // pro-Arbeit-Schwellen entfernt (Schema-Tabelle griff); 0008 führt grade1_from /
        // grade6_upto als NULL-fähige pro-Leistungs-Overrides wieder ein.
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(
                column_exists(&conn, "exams", column),
                "Spalte exams.{column} fehlt nach Migration 0008"
            );
        }
        // Migration 0004: grades-Spalten für Einzelnoten.
        for column in ["weighting", "grade_type"] {
            assert!(
                column_exists(&conn, "grades", column),
                "Spalte grades.{column} fehlt nach frischer Migration"
            );
        }
        // Migration 0006: classes.grading_scheme_id mit Default 1.
        assert!(column_exists(&conn, "classes", "grading_scheme_id"));
        // Migration 0020: Bestehensgrenze als optionale Spalte (NULL = keine Grenze).
        assert!(column_exists(&conn, "grading_schemes", "passing_value"));
        let passing_null: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM grading_schemes WHERE passing_value IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(passing_null, 0);
        // Seed: drei Schemata mit ihren Schwellenzeilen.
        let scheme_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM grading_schemes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheme_count, 3);
        for (scheme_id, expected) in [(1, 21), (2, 16), (3, 16)] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM grading_scheme_thresholds WHERE scheme_id = ?1",
                    [scheme_id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                count, expected,
                "Schema {scheme_id}: falsche Schwellenanzahl"
            );
        }
        let (kind, min_value, max_value, step, rounding): (String, f64, f64, f64, String) = conn
            .query_row(
                "SELECT kind, min_value, max_value, step, rounding_mode FROM grading_schemes WHERE id = 1",
                [],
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
            .unwrap();
        assert_eq!(kind, "grade");
        assert_eq!((min_value, max_value, step), (1.0, 6.0, 0.25));
        assert_eq!(rounding, "none");
        // Schema mit Aufrunden: gleiches Raster, aber rounding_mode 'ceil'.
        let rounding_bw: String = conn
            .query_row(
                "SELECT rounding_mode FROM grading_schemes WHERE id = 3",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(rounding_bw, "ceil");
        // Migration 0018/0019/0023: time_entries mit drei Indizes (date, category_id,
        // class_id+subject_id+exam_id); die alte Spalte category ist weg, category_id
        // ist NOT NULL mit FK auf time_categories; CHECK auf duration_minutes greift.
        let index_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'time_entries'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(index_count, 3);
        assert!(!column_exists(&conn, "time_entries", "category"));
        assert!(column_exists(&conn, "time_entries", "category_id"));
        // Migration 0019: time_categories ist mit den sechs bisherigen Kategorien
        // in fester Reihenfolge geseedet (IDs 1..6).
        let seeded_categories: Vec<(i64, String)> = {
            let mut stmt = conn
                .prepare("SELECT id, name FROM time_categories ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            seeded_categories,
            vec![
                (1, "unterricht".to_string()),
                (2, "vorbereitung".to_string()),
                (3, "nachbereitung".to_string()),
                (4, "korrektur".to_string()),
                (5, "konferenz".to_string()),
                (6, "sonstiges".to_string()),
            ]
        );
        conn.execute(
            "INSERT INTO time_entries (date, duration_minutes, category_id)
             VALUES ('2024-01-10', 45, 1)",
            [],
        )
        .unwrap();
        // FK: unbekannte category_id wird abgelehnt (foreign_keys ist im Test ON).
        let err = conn
            .execute(
                "INSERT INTO time_entries (date, duration_minutes, category_id)
                 VALUES ('2024-01-10', 45, 99)",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
        ));
        // NOT NULL: category_id darf nicht fehlen.
        let err = conn
            .execute(
                "INSERT INTO time_entries (date, duration_minutes)
                 VALUES ('2024-01-10', 45)",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL
        ));
        let err = conn
            .execute(
                "INSERT INTO time_entries (date, duration_minutes, category_id)
                 VALUES ('2024-01-10', 1441, 6)",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        // Migration 0007: classes.archived mit Default 0 (neue Klasse landet auf aktiv).
        assert!(column_exists(&conn, "classes", "archived"));
        // Migration 0009: students.comment (TEXT NULL) für den allgemeinen Schüler-Kommentar.
        assert!(column_exists(&conn, "students", "comment"));
        // Migration 0010: subjects.color (NOT NULL + Hex-CHECK), classes.subject_id
        // (NOT NULL + FK) und classes.color (NULL = Fachfarbe, sonst Hex-CHECK).
        assert!(column_exists(&conn, "subjects", "color"));
        assert!(column_exists(&conn, "classes", "subject_id"));
        assert!(column_exists(&conn, "classes", "color"));
        // Migration 0011: die Legacy-Spalten exams.subject_id/grades.subject_id sind weg.
        assert!(!column_exists(&conn, "exams", "subject_id"));
        assert!(!column_exists(&conn, "grades", "subject_id"));
        // Migration 0012: exam_kinds existiert und ist mit exakt der bisherigen
        // Festwertliste des Frontends geseeded (Reihenfolge über sort_order 0..5).
        // Migration 0014: icon-Spalte existiert; die Defaults sind mit ihren bisherigen
        // Icons backfillt (identische Anzeige wie vor der Konfigurierbarkeit).
        assert!(column_exists(&conn, "exam_kinds", "icon"));
        let seeded_kinds: Vec<(String, i64, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT name, sort_order, icon FROM exam_kinds ORDER BY sort_order, name COLLATE NOCASE")
                .unwrap();
            stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        assert_eq!(
            seeded_kinds,
            vec![
                ("Klausur".to_string(), 0, Some("file-text".to_string())),
                ("Test".to_string(), 1, Some("clipboard-list".to_string())),
                ("Mündlich".to_string(), 2, Some("message-circle".to_string())),
                ("Referat".to_string(), 3, Some("presentation".to_string())),
                ("Hausaufgabe".to_string(), 4, Some("book-open".to_string())),
                ("Sonstiges".to_string(), 5, Some("circle-question-mark".to_string())),
            ]
        );
        // subjects.color NOT NULL: Insert ohne color greift auf den Default zurück.
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        let subject_color: String = conn
            .query_row("SELECT color FROM subjects WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(subject_color, "#6b7280");
        // CHECK: ungültiges Hex-Format wird abgelehnt.
        let err = conn
            .execute(
                "INSERT INTO subjects (id, name, color) VALUES (2, 'Deutsch', 'rot')",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        conn.execute("INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)", [])
            .unwrap();
        let archived: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(archived, 0);
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        let student_comment: Option<String> = conn
            .query_row("SELECT comment FROM students WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(student_comment, None);
        // Migration 0008: input_mode mit Default 'points', Overrides NULL; CHECK greift.
        // (Fach id 1 „Mathe“ wurde oben bereits angelegt.)
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        // Migration 0010: classes.subject_id NOT NULL — Insert ohne subject_id schlägt fehl;
        // classes.color ist NULL erlaubt, ungültiges Hex wird per CHECK abgelehnt.
        let err = conn
            .execute("INSERT INTO classes (id, name) VALUES (99, 'ohne-fach')", [])
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_NOTNULL
        ));
        conn.execute(
            "INSERT INTO classes (id, name, subject_id, color) VALUES (2, '10b', 1, '#ff0000')",
            [],
        )
        .unwrap();
        let err = conn
            .execute(
                "INSERT INTO classes (id, name, subject_id, color) VALUES (3, '10c', 1, 'blau')",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        let class_color: Option<String> = conn
            .query_row("SELECT color FROM classes WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(class_color, None);
        let (mode, g1, g6): (String, Option<f64>, Option<f64>) = conn
            .query_row(
                "SELECT input_mode, grade1_from, grade6_upto FROM exams WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(mode, "points");
        assert_eq!(g1, None);
        assert_eq!(g6, None);
        // CHECK-Constraint: ungültiger input_mode wird abgelehnt.
        let err = conn
            .execute(
                "INSERT INTO exams (class_id, date, kind, input_mode)
                 VALUES (1, '2024-01-11', 'Test', 'manuell')",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        // 'direct' ist zulässig.
        conn.execute(
            "INSERT INTO exams (class_id, date, kind, input_mode, grade1_from, grade6_upto)
             VALUES (1, '2024-01-12', 'Mündlich', 'direct', NULL, NULL)",
            [],
        )
        .unwrap();
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let scheme_count2: i64 = conn
            .query_row("SELECT COUNT(*) FROM grading_schemes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheme_count2, 3);
        // Auch nach erneutem Lauf bleibt archived erhalten (kein Reset auf Default).
        let archived2: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(archived2, 0);
    }

    /// Befüllt eine DB im Stand von Migration 0001 (user_version = 1) mit Daten,
    /// inklusive einer class_subjects-Zuordnung.
    fn seed_v1_db(conn: &Connection) {
        conn.execute_batch(BASELINE_SQL).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO class_subjects (class_id, subject_id) VALUES (1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }

    fn assert_v1_data_intact(conn: &Connection) {
        let class_name: String = conn
            .query_row("SELECT name FROM classes WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(class_name, "10a");
        let subject_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM subjects", [], |row| row.get(0))
            .unwrap();
        assert_eq!(subject_count, 1);
        let student_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM students", [], |row| row.get(0))
            .unwrap();
        assert_eq!(student_count, 1);
        let exam_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM exams", [], |row| row.get(0))
            .unwrap();
        assert_eq!(exam_count, 1);
    }

    #[test]
    fn existing_db_v1_is_migrated_without_data_loss() {
        // Realistischer Bestand: DB wurde bereits mit 0001 migriert (user_version = 1).
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v1_db(&conn);
        assert_eq!(user_version(&conn), 1);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        // Nur class_subjects fällt weg, alle anderen Daten bleiben erhalten.
        assert!(!table_exists(&conn, "class_subjects"));
        assert_v1_data_intact(&conn);
        // Migration 0003 legt die Punktesystem-Tabelle an und erweitert exams;
        // 0006 entfernt die damaligen pro-Arbeit-Schwellen, 0008 führt grade1_from/grade6_upto
        // als NULL-fähige Overrides wieder ein.
        assert!(table_exists(&conn, "exam_tasks"));
        assert!(table_exists(&conn, "task_points"));
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(column_exists(&conn, "exams", column));
        }
        // Migration 0004 erweitert grades um weighting/grade_type.
        for column in ["weighting", "grade_type"] {
            assert!(column_exists(&conn, "grades", column));
        }
        // Migration 0006: Notenschemata existieren, bestehende Klasse bekommt Default-Schema 1.
        assert!(table_exists(&conn, "grading_schemes"));
        assert!(table_exists(&conn, "grading_scheme_thresholds"));
        assert!(column_exists(&conn, "classes", "grading_scheme_id"));
        let scheme_id: i64 = conn
            .query_row(
                "SELECT grading_scheme_id FROM classes WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(scheme_id, 1);
    }

    /// Befüllt eine DB im Stand von Migration 0002 (user_version = 2) mit Daten,
    /// inklusive Leistung und Note.
    fn seed_v2_db(conn: &Connection) {
        conn.execute_batch(BASELINE_SQL).unwrap();
        conn.execute_batch(DROP_CLASS_SUBJECTS_SQL).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 2.5, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
    }

    #[test]
    fn existing_db_v2_is_migrated_without_data_loss() {
        // Realistischer Bestand: DB wurde bereits mit 0002 migriert (user_version = 2).
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v2_db(&conn);
        assert_eq!(user_version(&conn), 2);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        // Alle bisherigen Daten bleiben erhalten.
        assert_v1_data_intact(&conn);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(grade_value, 2.5);
        // Migration 0004: bestehende Noten-Zeile bekommt die Defaults 1.0/'muendlich'.
        let grade_defaults: (f64, String) = conn
            .query_row(
                "SELECT weighting, grade_type FROM grades WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(grade_defaults, (1.0, "muendlich".to_string()));
        // Migration 0003: neue Tabellen und exams-Spalte, bestehende exam-Zeile hat NULL.
        // 0006 entfernt die damaligen pro-Arbeit-Schwellen, 0008 ergänzt input_mode + Overrides.
        assert!(table_exists(&conn, "exam_tasks"));
        assert!(table_exists(&conn, "task_points"));
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(column_exists(&conn, "exams", column));
        }
        let max_points: Option<f64> = conn
            .query_row("SELECT max_points FROM exams WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(max_points, None);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
    }

    /// Befüllt eine DB im Stand von Migration 0003 (user_version = 3) mit Daten,
    /// inklusive Klassenarbeitsnote.
    fn seed_v3_db(conn: &Connection) {
        conn.execute_batch(BASELINE_SQL).unwrap();
        conn.execute_batch(DROP_CLASS_SUBJECTS_SQL).unwrap();
        conn.execute_batch(EXAM_POINTS_SQL).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 2.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 3.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
    }

    #[test]
    fn existing_db_v3_is_migrated_without_data_loss() {
        // Realistischer Dev-Bestand: DB wurde bereits mit 0003 migriert (user_version = 3).
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v3_db(&conn);
        assert_eq!(user_version(&conn), 3);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        // Alle bisherigen Daten bleiben erhalten.
        assert_v1_data_intact(&conn);
        let (grade_value, weighting, grade_type): (f64, f64, String) = conn
            .query_row(
                "SELECT value, weighting, grade_type FROM grades WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(grade_value, 3.0);
        // Bestehende Klassenarbeitsnote: Defaults greifen, Gewichtung der Arbeit bleibt maßgeblich.
        assert_eq!(weighting, 1.0);
        assert_eq!(grade_type, "muendlich");
        // CHECK-Constraint: ungültiger Notentyp wird abgelehnt.
        let err = conn
            .execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date, grade_type)
                 VALUES (1, 1, NULL, 2.0, '2024-03-01', 'unsere')",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        // Gültige Einzelnote mit exam_id NULL und eigener Gewichtung ist möglich.
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, NULL, 2.5, '2024-03-01', 0.5, 'heft')",
            [],
        )
        .unwrap();
        // 0006 hat die damaligen pro-Arbeit-Schwellen entfernt, 0008 führt sie als
        // NULL-fähige Overrides wieder ein; Klasse hat Default-Schema 1.
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(column_exists(&conn, "exams", column));
        }
        let scheme_id: i64 = conn
            .query_row(
                "SELECT grading_scheme_id FROM classes WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(scheme_id, 1);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
    }

    /// Befüllt eine DB im Stand von Migration 0005 (user_version = 5) mit Daten,
    /// inklusive einer Leistung mit gesetzten pro-Arbeit-Schwellen und einer Note.
    fn seed_v5_db(conn: &mut Connection) {
        // Alles bis 0005 anwenden.
        Migrations::from_slice(&MIGRATIONS[..5])
            .to_latest(conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting, max_points, grade1_from, grade6_upto)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0, 40.0, 40.0, 0.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 2.25, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 5).unwrap();
    }

    #[test]
    fn existing_db_v5_keeps_grades_and_drops_exam_threshold_columns() {
        // Realistischer Dev-Bestand auf Stand 0005: Schwellen pro Arbeit gesetzt, Note gespeichert.
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v5_db(&mut conn);
        assert_eq!(user_version(&conn), 5);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        // Die gespeicherte Note bleibt nutzbar und unverändert.
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(grade_value, 2.25);
        // Klasse bekommt das Default-Schema "Noten (1-6)".
        let scheme_id: i64 = conn
            .query_row(
                "SELECT grading_scheme_id FROM classes WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(scheme_id, 1);
        // max_points bleibt als Nenner; 0008 ergänzt input_mode + die Schwellen als
        // NULL-fähige Overrides (die alten Werte aus 0003/0005 waren in 0006 gefallen).
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(column_exists(&conn, "exams", column));
        }
        let max_points: Option<f64> = conn
            .query_row("SELECT max_points FROM exams WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(max_points, Some(40.0));
        // Seed-Schemata sind vorhanden.
        let scheme_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM grading_schemes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheme_count, 3);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
    }

    #[test]
    fn existing_db_v0_is_migrated_without_data_loss() {
        // Simuliert eine DB des allerersten Codes ohne user_version (bleibt 0):
        // execute_batch(SCHEMA) plus Daten, Migration 0001 und 0002 laufen nach.
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(BASELINE_SQL).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        assert_eq!(user_version(&conn), 0);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(!table_exists(&conn, "class_subjects"));
        assert_v1_data_intact(&conn);
        for column in ["weighting", "grade_type"] {
            assert!(column_exists(&conn, "grades", column));
        }
    }

    /// Befüllt eine DB im Stand von Migration 0006 (user_version = 6) mit einer Klasse,
    /// Schülern, einer Leistung und einer Note.
    fn seed_v6_db(conn: &mut Connection) {
        // Alles bis 0006 anwenden.
        Migrations::from_slice(&MIGRATIONS[..6])
            .to_latest(conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 6).unwrap();
    }

    #[test]
    fn existing_db_v6_gets_archived_column_without_data_loss() {
        // Realistischer Dev-Bestand auf Stand 0006: Migration 0007 ergänzt nur die
        // Spalte classes.archived (Default 0), alle Daten bleiben erhalten.
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v6_db(&mut conn);
        assert_eq!(user_version(&conn), 6);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(column_exists(&conn, "classes", "archived"));
        // Bestehende Klasse ist nach der Migration aktiv (archived = 0).
        let archived: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(archived, 0);
        // Alle Daten unverändert.
        assert_v1_data_intact(&conn);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(grade_value, 2.0);
        // Idempotenz: erneuter Lauf ist ein No-Op und überschreibt archived nicht.
        conn.execute("UPDATE classes SET archived = 1 WHERE id = 1", [])
            .unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let archived2: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(archived2, 1);
    }

    /// Befüllt eine DB im Stand von Migration 0007 (user_version = 7) mit Klasse, Fach,
    /// Schüler, einer Punkte-Leistung mit Aufgabe, Punkten und Note.
    fn seed_v7_db(conn: &mut Connection) {
        // Alles bis 0007 anwenden.
        Migrations::from_slice(&MIGRATIONS[..7])
            .to_latest(conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, title, max_points) VALUES (1, 1, 1, 'A', 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task_points (task_id, student_id, points) VALUES (1, 1, 36.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 1.5, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 7).unwrap();
    }

    #[test]
    fn existing_db_v7_gets_input_mode_columns_without_data_loss() {
        // Realistischer Dev-Bestand auf Stand 0007: Migration 0008 ergänzt input_mode
        // (Default 'points') und die NULL-fähigen Schwellen-Overrides; alle Daten bleiben.
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v7_db(&mut conn);
        assert_eq!(user_version(&conn), 7);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        for column in ["input_mode", "grade1_from", "grade6_upto"] {
            assert!(column_exists(&conn, "exams", column));
        }
        // Bestehende Arbeit: Modus 'points', Overrides NULL, max_points erhalten.
        let (mode, g1, g6, max_points): (String, Option<f64>, Option<f64>, Option<f64>) = conn
            .query_row(
                "SELECT input_mode, grade1_from, grade6_upto, max_points FROM exams WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(mode, "points");
        assert_eq!(g1, None);
        assert_eq!(g6, None);
        assert_eq!(max_points, Some(40.0));
        // Aufgabe, Punkte und Note sind unverändert.
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"),
            1
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM task_points WHERE task_id = 1"),
            1
        );
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(grade_value, 1.5);
        // CHECK-Constraint: ungültiger input_mode wird abgelehnt.
        let err = conn
            .execute(
                "INSERT INTO exams (class_id, date, kind, input_mode)
                 VALUES (1, '2024-01-11', 'Test', 'frei')",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(ref e, _)
                if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_CHECK
        ));
        // 'direct' mit Overrides ist zulässig.
        conn.execute(
            "INSERT INTO exams (class_id, date, kind, input_mode, grade1_from, grade6_upto)
             VALUES (1, '2024-01-12', 'Mündlich', 'direct', NULL, NULL)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (class_id, date, kind, input_mode, grade1_from, grade6_upto)
             VALUES (1, '2024-01-13', 'Test', 'points', 90.0, 10.0)",
            [],
        )
        .unwrap();
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exams"), 3);
    }

    /// Befüllt eine DB im Stand von Migration 0008 (user_version = 8) mit Klasse, Fach,
    /// Schüler (ohne Kommentar), Leistung und einer Note MIT gesetzter note-Spalte.
    fn seed_v8_db(conn: &mut Connection) {
        // Alles bis 0008 anwenden.
        Migrations::from_slice(&MIGRATIONS[..8])
            .to_latest(conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting, input_mode)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0, 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date, note)
             VALUES (1, 1, 1, 1, 1, 2.0, '2024-01-10', 'gute Mitarbeit')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 8).unwrap();
    }

    #[test]
    fn existing_db_v8_gets_student_comment_column_without_data_loss() {
        // Realistischer Dev-Bestand auf Stand 0008: Migration 0009 ergänzt nur die
        // Spalte students.comment (NULL), alle Daten inkl. grades.note bleiben erhalten.
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v8_db(&mut conn);
        assert_eq!(user_version(&conn), 8);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(column_exists(&conn, "students", "comment"));
        // Bestehender Schüler: comment ist NULL (unberührt), Name unverändert.
        let (first_name, comment): (String, Option<String>) = conn
            .query_row(
                "SELECT first_name, comment FROM students WHERE id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(first_name, "Ada");
        assert_eq!(comment, None);
        // Bestehende Noten-Kommentar (grades.note) bleibt unverändert erhalten.
        let note: Option<String> = conn
            .query_row("SELECT note FROM grades WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(note.as_deref(), Some("gute Mitarbeit"));
        // Kommentar kann nachträglich gesetzt und wieder geleert werden.
        conn.execute(
            "UPDATE students SET comment = 'ruft Eltern an' WHERE id = 1",
            [],
        )
        .unwrap();
        let comment2: Option<String> = conn
            .query_row("SELECT comment FROM students WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(comment2.as_deref(), Some("ruft Eltern an"));
        // Idempotenz: erneuter Lauf ist ein No-Op und überschreibt comment nicht.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let comment3: Option<String> = conn
            .query_row("SELECT comment FROM students WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(comment3.as_deref(), Some("ruft Eltern an"));
    }

    /// Befüllt eine DB im Stand von Migration 0009 (user_version = 9) mit Fächern,
    /// Klassen (eine mit Leistungen in ZWEI Fächern, eine ohne Leistungen), Schülern,
    /// Leistungen und Noten — FK aktiv, damit der Table-Rebuild in 0010 unter
    /// foreign_keys = ON getestet wird.
    fn seed_v9_db(conn: &mut Connection) {
        // Alles bis 0009 anwenden.
        Migrations::from_slice(&MIGRATIONS[..9])
            .to_latest(conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Deutsch'), (3, 'Englisch')",
            [],
        )
        .unwrap();
        // Klasse 1: 3 Leistungen, davon 2 in Mathe (1), 1 in Deutsch (2) -> häufigstes = 1.
        // Klasse 2: keine Leistungen -> Fallback erstes Fach (1).
        // Klasse 3: eine Leistung in Englisch (3).
        conn.execute(
            "INSERT INTO classes (id, name) VALUES (1, '10a'), (2, '11b'), (3, '9c')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0),
                    (2, 1, 1, '2024-02-10', 'Test', 1.0),
                    (3, 2, 1, '2024-03-10', 'Klausur', 1.0),
                    (4, 3, 3, '2024-01-15', 'Test', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 9).unwrap();
    }

    #[test]
    fn existing_db_v9_gets_subject_and_color_columns_with_backfill() {
        // Realistischer Dev-Bestand auf Stand 0009 mit FK aktiv: Migration 0010 baut
        // classes um (subject_id NOT NULL + FK, color NULL), subjects um (color NOT NULL)
        // und übernimmt die Fächer pro Klasse (häufigstes Fach bzw. erstes Fach).
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v9_db(&mut conn);
        assert_eq!(user_version(&conn), 9);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(column_exists(&conn, "subjects", "color"));
        assert!(column_exists(&conn, "classes", "subject_id"));
        assert!(column_exists(&conn, "classes", "color"));
        // NOT NULL auf classes.subject_id: Spalte ist in table_info als notnull=1 geführt.
        let mut stmt = conn.prepare("PRAGMA table_info(classes)").unwrap();
        let cols: Vec<(String, i64)> = stmt
            .query_map([], |row| Ok((row.get::<_, String>(1)?, row.get::<_, i64>(3)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let subject_id_col = cols.iter().find(|(n, _)| n == "subject_id").unwrap();
        assert_eq!(subject_id_col.1, 1, "classes.subject_id muss NOT NULL sein");
        drop(stmt);
        // Backfill: Klasse 1 -> häufigstes Fach 1 (Mathe), Klasse 2 ohne Leistungen ->
        // erstes Fach 1, Klasse 3 -> Fach 3 (Englisch).
        let backfill: Vec<(i64, Option<i64>, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT id, subject_id, color FROM classes ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?, row.get::<_, Option<String>>(2)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        assert_eq!(
            backfill,
            vec![
                (1, Some(1), None),
                (2, Some(1), None),
                (3, Some(3), None),
            ]
        );
        // subjects.color: deterministisch aus der Palette nach (id-1)%10, NOT NULL.
        let colors: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT color FROM subjects ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            colors,
            vec![
                crate::commands::COLOR_PALETTE[0].to_string(),
                crate::commands::COLOR_PALETTE[1].to_string(),
                crate::commands::COLOR_PALETTE[2].to_string(),
            ]
        );
        // Alle bisherigen Daten bleiben erhalten (Klassen, Fächer, Schüler, Leistungen,
        // Noten — der Rebuild kopiert alle Spalten, FK intakt).
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM classes"), 3);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM subjects"), 3);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM students"), 1);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(grade_value, 2.0);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exams"), 4);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM grades"), 1);
        // FK auch nach dem Rebuild aktiv und konsistent (table-valued pragma: eine Zeile pro Verstoß).
        let fk_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fk_count, 0);
        // Idempotenz: erneuter Lauf ist ein No-Op, Backfill wird nicht erneut ausgewürfelt.
        conn.execute("UPDATE classes SET color = '#123456' WHERE id = 2", [])
            .unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let color2: Option<String> = conn
            .query_row("SELECT color FROM classes WHERE id = 2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(color2.as_deref(), Some("#123456"));
    }

    /// Edge Case: Klassen existieren, aber kein Fach — das Fallback-Fach „Allgemein“
    /// wird angelegt, damit classes.subject_id NOT NULL erfüllbar bleibt.
    #[test]
    fn existing_db_v9_classes_without_any_subject_get_fallback_subject() {
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(&MIGRATIONS[..9])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        conn.pragma_update(None, "user_version", 9).unwrap();

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        let (name, color): (String, String) = conn
            .query_row("SELECT name, color FROM subjects ORDER BY id LIMIT 1", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(name, "Allgemein");
        assert_eq!(color, "#6b7280");
        let subject_id: i64 = conn
            .query_row("SELECT subject_id FROM classes WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(subject_id, 1);
    }

    /// Befüllt eine DB im Stand von Migration 0010 (user_version = 10) mit Klasse, Fach,
    /// Schüler, Leistung (mit Legacy-subject_id) und Note (mit Legacy-subject_id).
    fn seed_v10_db(conn: &mut Connection) {
        // Alles bis 0010 anwenden.
        Migrations::from_slice(&MIGRATIONS[..10])
            .to_latest(conn)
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
            "INSERT INTO exams (id, subject_id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, subject_id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 10).unwrap();
    }

    #[test]
    fn existing_db_v10_drops_legacy_subject_columns_without_data_loss() {
        // Realistischer Bestand auf Stand 0010: Migration 0011 entfernt per DROP COLUMN
        // die Legacy-Spalten exams.subject_id/grades.subject_id (PRAGMA table_info bestätigt
        // das), alle übrigen Daten bleiben erhalten, user_version = 11.
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v10_db(&mut conn);
        assert_eq!(user_version(&conn), 10);
        assert!(column_exists(&conn, "exams", "subject_id"));
        assert!(column_exists(&conn, "grades", "subject_id"));

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        // PRAGMA table_info: exams und grades haben kein subject_id mehr.
        assert!(!column_exists(&conn, "exams", "subject_id"));
        assert!(!column_exists(&conn, "grades", "subject_id"));
        // Die übrigen Spalten bleiben stehen (FK-Klauseln der Legacy-Spalten entfallen mit ihnen).
        assert!(column_exists(&conn, "exams", "class_id"));
        assert!(column_exists(&conn, "grades", "exam_id"));
        // classes.subject_id (das Fach der Klasse) bleibt NOT NULL + FK erhalten.
        assert!(column_exists(&conn, "classes", "subject_id"));
        // Alle Daten unverändert: Klasse, Fach, Schüler, Leistung, Note.
        assert_v1_data_intact(&conn);
        let exam_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM exams WHERE id = 1 AND class_id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(exam_count, 1);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(grade_value, 2.0);
        // FK-Prüfung nach der Migration: keine Verstöße.
        let fk_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fk_count, 0);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
    }

    /// Befüllt eine DB im Stand von Migration 0011 (user_version = 11) mit Klasse, Fach,
    /// Schüler und einer Leistung mit kind 'Klausur'.
    fn seed_v11_db(conn: &mut Connection) {
        // Alles bis 0011 anwenden.
        Migrations::from_slice(&MIGRATIONS[..11])
            .to_latest(conn)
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
            "INSERT INTO exams (id, class_id, date, kind, weighting, max_points)
             VALUES (1, 1, '2024-01-10', 'Klausur', 1.0, 40.0)",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 11).unwrap();
    }

    #[test]
    fn existing_db_v11_gets_exam_kinds_seeded_without_touching_exams() {
        // Realistischer Dev-Bestand auf Stand 0011: Migration 0012 legt exam_kinds an und
        // seedet die bisherige Festwertliste; bestehende exams.kind-Werte bleiben unverändert
        // (kein Rewrite, die Spalte bleibt TEXT — die Verknüpfung ist der Name als String).
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v11_db(&mut conn);
        assert_eq!(user_version(&conn), 11);

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(table_exists(&conn, "exam_kinds"));
        // Seed: exakt die bisherige Festwertliste, sort_order 0..5.
        let seeded: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT name FROM exam_kinds ORDER BY sort_order")
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            seeded,
            vec!["Klausur", "Test", "Mündlich", "Referat", "Hausaufgabe", "Sonstiges"]
        );
        // Bestehende Leistung bleibt unberührt (kind 'Klausur' matcht einen Seed-Eintrag).
        let exam_kind: String = conn
            .query_row("SELECT kind FROM exams WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(exam_kind, "Klausur");
        assert_v1_data_intact(&conn);
        // Idempotenz: erneuter Lauf ist ein No-Op, Seed wird nicht dupliziert.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exam_kinds"), 6);
    }

    /// Migration 0013 legt exam_row_locks mit zusammengesetztem Primärschlüssel an;
    /// erneuter Lauf ist ein No-Op (Idempotenz), ON DELETE CASCADE greift bei exams/students.
    #[test]
    fn migration_0013_creates_exam_row_locks_idempotently() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert!(table_exists(&conn, "exam_row_locks"));
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);

        // FK-Verhalten: Eintrag nur mit existierender Leistung und existierendem Schüler.
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting) VALUES (1, 1, '2024-01-10', 'Klausur', 1.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_row_locks (exam_id, student_id) VALUES (1, 1)",
            [],
        )
        .unwrap();
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM exam_row_locks"),
            1
        );
        // ON DELETE CASCADE: Leistung löschen entfernt die Sperre.
        conn.execute("DELETE FROM exams WHERE id = 1", []).unwrap();
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM exam_row_locks"),
            0
        );
    }

    #[test]
    fn existing_db_v12_gets_icon_column_with_default_backfill() {
        // Realistischer Dev-Bestand auf Stand 0012 (exam_kinds ohne icon-Spalte, eine
        // custom Art mit NULL): Migration 0013 (row_locks) und 0014 (icon + Backfill)
        // laufen nach; Default-Arten bekommen ihre bisherigen Icons, custom bleibt NULL.
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(&MIGRATIONS[..12])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO exam_kinds (name, sort_order) VALUES ('Projekt', 6)",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 12).unwrap();

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(table_exists(&conn, "exam_row_locks"));
        assert!(column_exists(&conn, "exam_kinds", "icon"));
        let icons: Vec<(String, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT name, icon FROM exam_kinds ORDER BY sort_order")
                .unwrap();
            stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            icons,
            vec![
                ("Klausur".to_string(), Some("file-text".to_string())),
                ("Test".to_string(), Some("clipboard-list".to_string())),
                ("Mündlich".to_string(), Some("message-circle".to_string())),
                ("Referat".to_string(), Some("presentation".to_string())),
                ("Hausaufgabe".to_string(), Some("book-open".to_string())),
                ("Sonstiges".to_string(), Some("circle-question-mark".to_string())),
                ("Projekt".to_string(), None),
            ]
        );
        // Idempotenz: erneuter Lauf ist ein No-Op, Backfill überschreibt nichts.
        conn.execute("UPDATE exam_kinds SET icon = 'star' WHERE name = 'Projekt'", [])
            .unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let projekt_icon: Option<String> = conn
            .query_row(
                "SELECT icon FROM exam_kinds WHERE name = 'Projekt'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(projekt_icon.as_deref(), Some("star"));
    }

    #[test]
    fn existing_db_v14_gets_subjects_sort_order_backfilled_alphabetically() {
        // Realistischer Dev-Bestand auf Stand 0014 (subjects ohne sort_order, NICHT
        // alphabetisch angelegt): Migration 0015 backfillt sort_order alphabetisch
        // (name COLLATE NOCASE, dann id) — dieselbe Reihenfolge wie das bisherige
        // ORDER BY name in list_subjects.
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(&MIGRATIONS[..14])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (name, color) VALUES ('Zebra', '#2563eb')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (name, color) VALUES ('mathe', '#e11d48')", [])
            .unwrap();
        conn.execute("INSERT INTO subjects (name, color) VALUES ('Deutsch', '#16a34a')", [])
            .unwrap();
        conn.pragma_update(None, "user_version", 14).unwrap();

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(column_exists(&conn, "subjects", "sort_order"));
        let order: Vec<(String, i64)> = {
            let mut stmt = conn
                .prepare("SELECT name, sort_order FROM subjects ORDER BY sort_order")
                .unwrap();
            stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            order,
            vec![
                ("Deutsch".to_string(), 0),
                ("mathe".to_string(), 1),
                ("Zebra".to_string(), 2),
            ]
        );
        // Idempotenz: erneuter Lauf ändert nichts (sort_order ist NOT NULL mit Default,
        // der Backfill würde bei einem No-Op-Lauf ohnehin dieselben Werte liefern).
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
    }

    /// Migration 0017: input_mode 'average' per Table-Rebuild. Bestandsdaten (inkl.
    /// grades/exam_tasks mit FK auf exams) bleiben erhalten; ein erneuter Lauf
    /// (idempotent) ändert nichts.
    #[test]
    fn migration_0017_adds_average_mode_without_data_loss() {
        let mut conn = Connection::open_in_memory().unwrap();
        // DB auf Stand 0016 bringen und einen Bestand anlegen.
        Migrations::from_slice(&MIGRATIONS[..16])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, grading_scheme_id, subject_id) VALUES (1, '10a', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES (1, 1, 'Ada', 'Lovelace')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (1, 1, '2024-01-10', 'Klausur', 2.0, 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exam_tasks (id, exam_id, nr, max_points) VALUES (1, 1, 1, 10.0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 2.0, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 16).unwrap();

        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        // Bestand unverändert: input_mode 'direct' erhalten.
        let input_mode: String = conn
            .query_row("SELECT input_mode FROM exams WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(input_mode, "direct");
        // Child-Daten überlebt den Rebuild (FK auf exams weiterhin auflösbar).
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM grades WHERE exam_id = 1"), 1);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exam_tasks WHERE exam_id = 1"), 1);
        // CHECK-Constraint greift: input_mode inkl. 'average'.
        conn.execute(
            "INSERT INTO exams (class_id, date, kind, input_mode) VALUES (1, '2024-02-01', 'Mündlich', 'average')",
            [],
        )
        .unwrap();
        assert!(
            conn.execute(
                "INSERT INTO exams (class_id, date, kind, input_mode) VALUES (1, '2024-02-01', 'Test', 'bogus')",
                []
            )
            .is_err()
        );
        // Idempotenz: erneuter Lauf ändert nichts.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exams"), 2);
    }

    /// Migration 0016 seedet die drei Viertelschritt-Zeichen als Defaults in app_settings
    /// (INSERT OR IGNORE): frische DB bekommt # / . / ^, geänderte Werte bleiben erhalten.
    #[test]
    fn migration_0016_seeds_quarter_char_defaults_idempotently() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let seeded: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT key, value FROM app_settings WHERE key LIKE 'quarter_char_%' ORDER BY key",
                )
                .unwrap();
            stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            seeded,
            vec![
                ("quarter_char_25".to_string(), "#".to_string()),
                ("quarter_char_50".to_string(), ".".to_string()),
                ("quarter_char_75".to_string(), "^".to_string()),
            ]
        );
        // INSERT OR IGNORE: ein geänderter Wert wird bei erneutem Lauf nicht überschrieben.
        conn.execute(
            "UPDATE app_settings SET value = 'q' WHERE key = 'quarter_char_25'",
            [],
        )
        .unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let kept: String = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = 'quarter_char_25'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, "q");
    }

    /// Die im Migrations-SQL hartkodierte Palette muss mit COLOR_PALETTE (commands)
    /// übereinstimmen, damit Backfill und UI dieselben Farben verwenden.
    #[test]
    fn palette_in_migration_sql_matches_color_palette() {
        for color in crate::commands::COLOR_PALETTE {
            assert!(
                CLASS_SUBJECT_COLOR_SQL.contains(color),
                "Palette-Farbe {color} fehlt im Migrations-SQL"
            );
        }
    }

    /// Migration 0019 auf einem realistischen Bestand (user_version = 18 mit Zeiteinträgen):
    /// time_categories wird geseedet, category_id wird über die Seed-Namen backfillt,
    /// die alte Spalte category fällt weg, Indizes sind neu gesetzt.
    #[test]
    fn existing_db_v18_time_entries_get_category_id_backfill() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Alles bis 0018 anwenden.
        Migrations::from_slice(&MIGRATIONS[..18])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category, note)
             VALUES (1, '2024-01-10', 45, 'unterricht', 'erste Stunde')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category)
             VALUES (2, '2024-01-11', 90, 'korrektur')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category)
             VALUES (3, '2024-01-12', 30, 'sonstiges')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 18).unwrap();

        migrate_to_latest(&mut conn);

        assert_eq!(user_version(&conn), 24);
        assert!(!column_exists(&conn, "time_entries", "category"));
        assert!(column_exists(&conn, "time_entries", "category_id"));
        // Backfill über die Seed-Namen: unterricht -> 1, korrektur -> 4, sonstiges -> 6.
        let backfilled: Vec<(i64, i64)> = {
            let mut stmt = conn
                .prepare("SELECT id, category_id FROM time_entries ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(backfilled, vec![(1, 1), (2, 4), (3, 6)]);
        // Weitere Spalten und Notiz bleiben erhalten.
        let note: Option<String> = conn
            .query_row("SELECT note FROM time_entries WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(note, Some("erste Stunde".to_string()));
        // Indizes: date + category_id + (class_id, subject_id, exam_id) aus 0023
        // (der alte category-Index ist mit der Tabelle weg).
        let index_names: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'time_entries' ORDER BY name",
                )
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        assert_eq!(
            index_names,
            vec![
                "idx_time_entries_category_id".to_string(),
                "idx_time_entries_class_subject_exam".to_string(),
                "idx_time_entries_date".to_string()
            ]
        );
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM time_categories"), 6);
    }

    fn scalar_count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Migration 0022 -> 0023 auf einem realistischen Bestand: Zeiteinträge mit Verknüpfungen
    /// zu Klasse/Fach/Leistung bleiben vollständig erhalten, user_version steigt auf 23,
    /// das FK-Schema trägt ON DELETE SET NULL, foreign_key_check ist leer und das
    /// foreign_keys-Pragma ist nach der Migration wieder aktiv.
    #[test]
    fn migration_0022_to_0023_preserves_time_entries_and_sets_user_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..22])
            .to_latest(&mut conn)
            .unwrap();
        assert_eq!(user_version(&conn), 22);
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind) VALUES (1, 1, '2024-01-10', 'Klausur')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, start_time, end_time, duration_minutes,
                                     category_id, class_id, subject_id, exam_id, note)
             VALUES (1, '2024-01-10', '08:00', '09:30', 90, 1, 1, 1, 1, 'KA-Korrektur')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id)
             VALUES (2, '2024-01-11', 30, 6, 1)",
            [],
        )
        .unwrap();

        // Wie die App (lib.rs/backup.rs): FK OFF während der Migration, danach ON.
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrations().to_latest(&mut conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();

        assert_eq!(user_version(&conn), 24);
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        // Daten 1:1 übernommen (alle Spalten inkl. Verknüpfungen und Notiz).
        type EntryRow = (
            i64,
            i64,
            Option<i64>,
            Option<i64>,
            Option<i64>,
            Option<String>,
        );
        let rows: Vec<EntryRow> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, category_id, class_id, subject_id, exam_id, note
                     FROM time_entries ORDER BY id",
                )
                .unwrap();
            stmt.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        assert_eq!(
            rows,
            vec![
                (
                    1,
                    1,
                    Some(1),
                    Some(1),
                    Some(1),
                    Some("KA-Korrektur".to_string())
                ),
                (2, 6, Some(1), None, None, None),
            ]
        );
        // duration_minutes/CHECK bleiben erhalten.
        let dur: i64 = conn
            .query_row(
                "SELECT duration_minutes FROM time_entries WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dur, 90);
        // FK-Schema: ON DELETE SET NULL auf class_id/subject_id/exam_id,
        // category_id ohne ON-DELETE-Klausel (RESTRICT bleibt).
        let schema: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'time_entries'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(schema.matches("ON DELETE SET NULL").count(), 3);
        assert!(!schema.contains("time_categories(id) ON DELETE"));
        // Keine FK-Verletzungen nach der Migration.
        let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let violations = stmt.query_map([], |_| Ok(())).unwrap().count();
        assert_eq!(violations, 0);
    }

    /// Migration 0023 (L2): die neuen Indizes auf FK-/Filterspalten existieren in
    /// sqlite_master und liegen auf der richtigen Tabelle.
    #[test]
    fn migration_0023_adds_missing_fk_indexes() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        let indexes: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT name, tbl_name FROM sqlite_master
                     WHERE type = 'index' AND name LIKE 'idx_%' ORDER BY name",
                )
                .unwrap();
            stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        for (name, table) in [
            ("idx_grades_exam_student_class", "grades"),
            ("idx_students_class", "students"),
            ("idx_exams_class", "exams"),
            ("idx_exam_tasks_exam", "exam_tasks"),
            ("idx_task_points_task_student", "task_points"),
            ("idx_time_entries_class_subject_exam", "time_entries"),
            // Kategorie-Index aus 0019 bleibt bestehen.
            ("idx_time_entries_category_id", "time_entries"),
            ("idx_time_entries_date", "time_entries"),
        ] {
            assert!(
                indexes.iter().any(|(n, t)| n == name && t == table),
                "Index {name} auf {table} fehlt in sqlite_master"
            );
        }
    }

    /// Migration 0023 (B1): mit aktivem PRAGMA foreign_keys setzt das Löschen von Klasse,
    /// Fach und Leistung die time_entries-Verknüpfungen auf NULL (Journal bleibt erhalten);
    /// category_id bleibt RESTRICT — Löschen einer referenzierten Kategorie schlägt mit
    /// SQLITE_CONSTRAINT_FOREIGNKEY fehl (app-seitig per Pre-Check abgefangen).
    #[test]
    fn migration_0023_on_delete_set_null_for_class_subject_exam_but_restrict_category() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        let fk: i64 = conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        conn.execute(
            "INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Sport')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind) VALUES (1, 1, '2024-01-10', 'Klausur')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, subject_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, subject_id)
             VALUES (2, '2024-01-11', 30, 6, 2)",
            [],
        )
        .unwrap();

        // Leistung löschen -> exam_id wird NULL, Eintrag bleibt erhalten.
        conn.execute("DELETE FROM exams WHERE id = 1", []).unwrap();
        let (count, exam_ref): (i64, Option<i64>) = conn
            .query_row(
                "SELECT COUNT(*), MAX(exam_id) FROM time_entries WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((count, exam_ref), (1, None));

        // Fach löschen -> subject_id wird NULL, Eintrag bleibt erhalten.
        conn.execute("DELETE FROM subjects WHERE id = 2", [])
            .unwrap();
        let subject_ref: Option<i64> = conn
            .query_row(
                "SELECT subject_id FROM time_entries WHERE id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subject_ref, None);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM time_entries"), 2);

        // Klasse löschen -> class_id wird NULL (Kaskade löscht Leistung 1 bereits vorher,
        // hier bleibt nur die class_id-Verknüpfung), Eintrag bleibt als Journal erhalten.
        conn.execute("DELETE FROM classes WHERE id = 1", [])
            .unwrap();
        let class_ref: Option<i64> = conn
            .query_row("SELECT class_id FROM time_entries WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(class_ref, None);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM time_entries"), 2);

        // Kategorie: RESTRICT bleibt — Löschen einer referenzierten Kategorie schlägt fehl.
        let err = conn
            .execute("DELETE FROM time_categories WHERE id = 1", [])
            .unwrap_err();
        assert!(
            matches!(
                err,
                rusqlite::Error::SqliteFailure(ref e, _)
                    if e.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY
            ),
            "erwartet SQLITE_CONSTRAINT_FOREIGNKEY, got: {err}"
        );
        // Erst nach Entfernen der Referenz ist das Löschen möglich.
        conn.execute("DELETE FROM time_entries WHERE id = 1", [])
            .unwrap();
        conn.execute("DELETE FROM time_categories WHERE id = 1", [])
            .unwrap();
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM time_categories"),
            5
        );
    }

    /// Idempotenz des 0023-SQLs: ein manueller Zweitlauf (execute_batch direkt, FK OFF wie
    /// an den Aufrufstellen) reproduziert den Bestand 1:1, ohne Zeilen zu verlieren oder
    /// zu duplizieren.
    #[test]
    fn migration_0023_sql_is_idempotent_on_rerun() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, note)
             VALUES (1, '2024-01-10', 45, 1, 1, 'Journal')",
            [],
        )
        .unwrap();

        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        conn.execute_batch(TIME_ENTRIES_FK_SET_NULL_SQL).unwrap();
        conn.execute_batch(TIME_ENTRIES_FK_SET_NULL_SQL).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();

        assert_eq!(user_version(&conn), 24);
        let (count, note, class_ref): (i64, Option<String>, Option<i64>) = conn
            .query_row(
                "SELECT COUNT(*), MAX(note), MAX(class_id) FROM time_entries",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(note, Some("Journal".to_string()));
        assert_eq!(class_ref, Some(1));
    }

    /// Migration 0024 (Upgrade): von Version 23 mit realistischen Bestandsdaten auf den
    /// neuesten Stand. Alle Klassen-Daten (IDs, Spalten, Defaults) und die Child-Daten
    /// (students/exams/grades/time_entries) bleiben 1:1 erhalten, die Child-FKs zeigen
    /// nach dem Rebuild weiter auf die neue classes-Tabelle (foreign_key_check leer).
    /// Danach sind gleiche Klassennamen erlaubt — auch im selben Fach und mit
    /// unterschiedlichem Archivstatus.
    #[test]
    fn migration_0024_upgrade_preserves_data_and_allows_duplicate_names() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        Migrations::from_slice(&MIGRATIONS[..23])
            .to_latest(&mut conn)
            .unwrap();
        assert_eq!(user_version(&conn), 23);
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Deutsch')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1), (2, '10b', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO students (id, class_id, first_name, last_name) VALUES
             (1, 1, 'Ada', 'Lovelace'), (2, 1, 'Alan', 'Turing'), (3, 2, 'Grace', 'Hopper')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind) VALUES (1, 1, '2024-01-10', 'Klausur')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (id, class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 1, 1, 1.0, '2024-01-10'), (2, 1, 2, 1, 2.5, '2024-01-10')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, date, duration_minutes, category_id, class_id, exam_id)
             VALUES (1, '2024-01-10', 45, 1, 1, 1)",
            [],
        )
        .unwrap();

        // Wie die App (lib.rs/backup.rs): FK OFF während der Migration, danach ON.
        conn.execute_batch("PRAGMA foreign_keys = OFF;").unwrap();
        migrations().to_latest(&mut conn).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();

        assert_eq!(user_version(&conn), 24);
        // Klassen 1:1 inkl. Defaults (grading_scheme_id 1, archived 0, color NULL).
        let classes: Vec<(i64, String, i64, i64, i64, Option<String>)> = {
            let mut stmt = conn
                .prepare("SELECT id, name, grading_scheme_id, archived, subject_id, color FROM classes ORDER BY id")
                .unwrap();
            stmt.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
        };
        assert_eq!(
            classes,
            vec![
                (1, "10a".to_string(), 1, 0, 1, None),
                (2, "10b".to_string(), 1, 0, 1, None),
            ]
        );
        // Child-Daten und Verknüpfungen über die Klassen-ID intakt.
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM students"), 3);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM exams"), 1);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM grades"), 2);
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM time_entries"), 1);
        let joined: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM students s JOIN classes c ON c.id = s.class_id
                 WHERE c.name = '10a'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(joined, 2);
        // Schema: kein UNIQUE mehr auf classes (einziger entfernter Index war der
        // UNIQUE-Autoindex auf name); CHECK auf color und Defaults bleiben.
        let schema: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'classes'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!schema.contains("UNIQUE"), "Schema enthält noch UNIQUE: {schema}");
        assert!(schema.contains("grading_scheme_id INTEGER NOT NULL DEFAULT 1"));
        assert!(schema.contains("archived INTEGER NOT NULL DEFAULT 0"));
        assert!(schema.contains("REFERENCES subjects(id)"));
        assert!(schema.contains("GLOB"));
        // Bestehende Indizes auf den Child-Tabellen bleiben bestehen.
        let idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index'
                 AND name IN ('idx_students_class', 'idx_exams_class', 'idx_grades_exam_student_class',
                              'idx_time_entries_class_subject_exam')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 4);
        // Gleiche Namen jetzt erlaubt: same Fach, anderer Archivstatus, anderes Fach.
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (3, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, archived, subject_id) VALUES (4, '10a', 1, 2)",
            [],
        )
        .unwrap();
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM classes WHERE name = '10a'"), 3);
        // Keine Fremdschlüsselverletzungen durch den Rebuild.
        let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let violations = stmt.query_map([], |_| Ok(())).unwrap().count();
        assert_eq!(violations, 0);
    }

    /// Migration 0024 (Neuinstallation): frisches Schema erlaubt mehrere Klassen mit
    /// identischem Namen — auch im selben Fach und mit unterschiedlichem Archivstatus —
    /// und Defaults/CHECK/FK der classes-Tabelle greifen weiterhin.
    #[test]
    fn migration_0024_fresh_install_allows_duplicate_class_names() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate_to_latest(&mut conn);
        assert_eq!(user_version(&conn), 24);
        conn.execute("INSERT INTO subjects (id, name) VALUES (1, 'Mathe'), (2, 'Deutsch')", [])
            .unwrap();
        // Gleicher Name, gleiches Fach, unterschiedliche Archivstatus.
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (1, '10a', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO classes (id, name, archived, subject_id) VALUES (2, '10a', 1, 1)",
            [],
        )
        .unwrap();
        // Gleicher Name, anderes Fach.
        conn.execute(
            "INSERT INTO classes (id, name, subject_id) VALUES (3, '10a', 2)",
            [],
        )
        .unwrap();
        assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM classes WHERE name = '10a'"), 3);
        // Defaults greifen (grading_scheme_id 1, archived 0, color NULL).
        let (scheme, archived, color): (i64, i64, Option<String>) = conn
            .query_row(
                "SELECT grading_scheme_id, archived, color FROM classes WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((scheme, archived, color), (1, 0, None));
        // FK auf subjects bleibt aktiv: unbekanntes Fach wird abgelehnt.
        assert!(conn
            .execute("INSERT INTO classes (name, subject_id) VALUES ('9a', 99)", [])
            .is_err());
        let mut stmt = conn.prepare("PRAGMA foreign_key_check").unwrap();
        let violations = stmt.query_map([], |_| Ok(())).unwrap().count();
        assert_eq!(violations, 0);
    }
}
