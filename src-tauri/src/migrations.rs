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
/// (BW-Sonderfall: 26,6 % -> 27 %).
///
/// Schwellen-Semantik (siehe grading::value_from_percent): 'points' inklusiv (p >= min_percent,
/// KMK-Standard), 'grade' exklusiv (p > min_percent) — dadurch reproduziert die Seed-Tabelle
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
/// Alle Noten/Leistungen der archivierten Klasse bleiben vollständig erhalten; beim Hochstufen
/// (promote_class, reiner Command — kein Schema) werden die Schüler als NEUE Datensätze in die
/// neue Klasse kopiert.
///
/// Designentscheidung (Dokumentation): `classes.name` bleibt GLOBAL UNIQUE (kein partieller
/// Index "UNIQUE nur je archived-Zustand"). Begründung: (1) die Migration bleibt ein einfaches,
/// idempotentes ADD COLUMN ohne Rebuild der Tabelle; (2) beim Hochstufen ist ohnehin ein NEUER
/// Name vorgesehen (10a -> 11a), ein Doppel-Name wäre fachlich falsch; (3) das Wiederherstellen
/// einer archivierten Klasse, deren Name inzwischen anderweitig vergeben ist, schlägt sauber mit
/// SQLITE_CONSTRAINT_UNIQUE fehl und wird als Klartext-Meldung ausgegeben — statt stillschweigender
/// Dubletten. Die Kopier-Logik selbst liegt in commands::promote_class (Transaktion), nicht im Schema.
const ARCHIVED_CLASSES_SQL: &str = "ALTER TABLE classes ADD COLUMN archived INTEGER NOT NULL DEFAULT 0;";

pub(crate) const MIGRATIONS: &[M] = &[
    M::up(BASELINE_SQL).comment("0001_baseline"),
    M::up(DROP_CLASS_SUBJECTS_SQL).comment("0002_drop_class_subjects"),
    M::up(EXAM_POINTS_SQL).comment("0003_exam_points"),
    M::up(INDIVIDUAL_GRADES_SQL).comment("0004_individual_grades"),
    M::up(APP_SETTINGS_SQL).comment("0005_app_settings"),
    M::up(GRADING_SCHEMES_SQL).comment("0006_grading_schemes"),
    M::up(ARCHIVED_CLASSES_SQL).comment("0007_archived_classes"),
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
        assert_eq!(names.last().copied(), Some((MIGRATIONS.len() as i64, "0007_archived_classes")));
    }

    #[test]
    fn fresh_db_gets_complete_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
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
        ] {
            assert!(
                table_exists(&conn, table),
                "Tabelle {table} fehlt nach frischer Migration"
            );
        }
        // class_subjects wurde in 0002 entfernt.
        assert!(!table_exists(&conn, "class_subjects"));
        // Migration 0003: exams-Spalte für das Punktesystem; 0006 hat die pro-Arbeit-Schwellen
        // entfernt (Umrechnung läuft über die Schema-Tabelle).
        assert!(column_exists(&conn, "exams", "max_points"));
        for column in ["grade1_from", "grade6_upto"] {
            assert!(
                !column_exists(&conn, "exams", column),
                "Spalte exams.{column} muss in 0006 entfernt sein"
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
            assert_eq!(count, expected, "Schema {scheme_id}: falsche Schwellenanzahl");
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
        // BW-Schema: gleiches Raster, aber rounding_mode 'ceil'.
        let rounding_bw: String = conn
            .query_row(
                "SELECT rounding_mode FROM grading_schemes WHERE id = 3",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(rounding_bw, "ceil");
        // Migration 0007: classes.archived mit Default 0 (neue Klasse landet auf aktiv).
        assert!(column_exists(&conn, "classes", "archived"));
        conn.execute("INSERT INTO classes (id, name) VALUES (1, '10a')", [])
            .unwrap();
        let archived: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(archived, 0);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
        let scheme_count2: i64 = conn
            .query_row("SELECT COUNT(*) FROM grading_schemes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheme_count2, 3);
        // Auch nach erneutem Lauf bleibt archived erhalten (kein Reset auf Default).
        let archived2: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| row.get(0))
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
        // Nur class_subjects fällt weg, alle anderen Daten bleiben erhalten.
        assert!(!table_exists(&conn, "class_subjects"));
        assert_v1_data_intact(&conn);
        // Migration 0003 legt die Punktesystem-Tabelle an und erweitert exams;
        // Migration 0006 entfernt die pro-Arbeit-Schwellen wieder (Schema-Tabelle greift).
        assert!(table_exists(&conn, "exam_tasks"));
        assert!(table_exists(&conn, "task_points"));
        assert!(column_exists(&conn, "exams", "max_points"));
        assert!(!column_exists(&conn, "exams", "grade1_from"));
        assert!(!column_exists(&conn, "exams", "grade6_upto"));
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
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
        // Migration 0006 entfernt grade1_from/grade6_upto wieder (Umrechnung über Schema-Tabelle).
        assert!(table_exists(&conn, "exam_tasks"));
        assert!(table_exists(&conn, "task_points"));
        assert!(column_exists(&conn, "exams", "max_points"));
        assert!(!column_exists(&conn, "exams", "grade1_from"));
        assert!(!column_exists(&conn, "exams", "grade6_upto"));
        let max_points: Option<f64> = conn
            .query_row(
                "SELECT max_points FROM exams WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(max_points, None);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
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
                "INSERT INTO grades (subject_id, class_id, student_id, exam_id, value, date, grade_type)
                 VALUES (1, 1, 1, NULL, 2.0, '2024-03-01', 'unsere')",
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
            "INSERT INTO grades (subject_id, class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, 1, NULL, 2.5, '2024-03-01', 0.5, 'heft')",
            [],
        )
        .unwrap();
        // Migration 0006: pro-Arbeit-Schwellen sind weg, Klasse hat Default-Schema 1.
        assert!(column_exists(&conn, "exams", "max_points"));
        assert!(!column_exists(&conn, "exams", "grade1_from"));
        assert!(!column_exists(&conn, "exams", "grade6_upto"));
        let scheme_id: i64 = conn
            .query_row(
                "SELECT grading_scheme_id FROM classes WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(scheme_id, 1);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
    }

    /// Befüllt eine DB im Stand von Migration 0005 (user_version = 5) mit Daten,
    /// inklusive einer Leistung mit gesetzten pro-Arbeit-Schwellen und einer Note.
    fn seed_v5_db(conn: &mut Connection) {
        // Alles bis 0005 anwenden.
        Migrations::from_slice(&MIGRATIONS[..5]).to_latest(conn).unwrap();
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
        // Die gespeicherte Note bleibt nutzbar und unverändert.
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| row.get(0))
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
        // max_points bleibt als Nenner, die pro-Arbeit-Schwellen sind entfernt.
        assert!(column_exists(&conn, "exams", "max_points"));
        assert!(!column_exists(&conn, "exams", "grade1_from"));
        assert!(!column_exists(&conn, "exams", "grade6_upto"));
        let max_points: Option<f64> = conn
            .query_row("SELECT max_points FROM exams WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(max_points, Some(40.0));
        // Seed-Schemata sind vorhanden.
        let scheme_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM grading_schemes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(scheme_count, 3);
        // Idempotenz: erneuter Lauf ist ein No-Op.
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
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
        Migrations::from_slice(&MIGRATIONS[..6]).to_latest(conn).unwrap();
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

        migrations().to_latest(&mut conn).unwrap();

        assert_eq!(user_version(&conn), 7);
        assert!(column_exists(&conn, "classes", "archived"));
        // Bestehende Klasse ist nach der Migration aktiv (archived = 0).
        let archived: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(archived, 0);
        // Alle Daten unverändert.
        assert_v1_data_intact(&conn);
        let grade_value: f64 = conn
            .query_row("SELECT value FROM grades WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(grade_value, 2.0);
        // Idempotenz: erneuter Lauf ist ein No-Op und überschreibt archived nicht.
        conn.execute("UPDATE classes SET archived = 1 WHERE id = 1", [])
            .unwrap();
        migrations().to_latest(&mut conn).unwrap();
        assert_eq!(user_version(&conn), 7);
        let archived2: i64 = conn
            .query_row("SELECT archived FROM classes WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(archived2, 1);
    }
}
