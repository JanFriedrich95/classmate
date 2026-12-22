pub mod assessment_views;
pub mod commands;
pub mod grading;
pub mod migrations;
pub mod settings;
pub mod state;
pub mod terms;
pub mod window_state;

use std::sync::Mutex;

use rusqlite::Connection;
use tauri::Manager;

use assessment_views::{
    delete_assessment_view, list_assessment_views, rename_assessment_view, save_assessment_view,
};
use commands::{
    add_class, add_exam, add_exam_task, add_exam_tasks_bulk, add_grade, add_grading_scheme,
    add_individual_grade,
    add_student, add_students_bulk, add_subject, class_overview, class_scheme_impact,
    class_score_overview, create_time_category, create_time_entry, export_class_pdf,
    export_exam_pdf,
    create_backup, create_exam_kind, dashboard_summary, db_stats, delete_class, delete_entity,
    delete_exam, delete_exam_grade, delete_exam_kind, delete_exam_task, delete_grade,
    delete_grading_scheme,
    delete_individual_grade, delete_student, delete_subject, delete_time_category,
    delete_time_entry, deletion_preview,
    exam_grade_average,
    exam_point_overview, exam_statistics, export_csv, export_score_pdf, list_classes, list_exam_grades,
    list_exam_kinds, list_exam_overview, list_exam_tasks, list_exams, list_grading_schemes,
    list_individual_grades, list_student_averages, list_students, list_subjects,
    list_time_categories, list_time_entries,
    lock_exam_rows,
    duplicate_class, reorder_exam_kinds, reorder_exam_tasks, reorder_subjects,
    preview_exam_thresholds, reset_database, restore_backup, set_class_archived, set_grade, set_grade_note,
    set_task_points, student_score_overview, task_statistics, update_class, update_class_color, update_exam,
    update_exam_kind, update_exam_task, update_time_category, update_time_entry,
    update_grading_scheme, update_individual_grade, update_student, update_student_comment,
    update_subject, update_grade, restart_app, weight_percent,
};
use settings::{get_settings, set_setting};
use state::AppState;
use terms::{get_term_settings, set_term_settings};

const DB_FILE_NAME: &str = "classmate.db";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        // Datei-Dialoge (Backup speichern/öffnen, CSV-Zielverzeichnis) — Permissions
        // über "dialog:default" in capabilities/default.json (enthält allow-open/allow-save).
        .plugin(tauri_plugin_dialog::init())
        // In-App-Updater (manueller Check nur über Button auf /config/ueber, kein
        // automatischer Check beim Start). Permissions über "updater:default" in
        // capabilities/default.json; Endpoint/pubkey in tauri.conf.json (plugins.updater).
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            list_classes,
            add_class,
            update_class,
            update_class_color,
            delete_class,
            set_class_archived,
            duplicate_class,
            list_students,
            add_student,
            add_students_bulk,
            update_student,
            update_student_comment,
            delete_student,
            class_overview,
            class_score_overview,
            list_subjects,
            add_subject,
            update_subject,
            delete_subject,
            reorder_subjects,
            list_exams,
            add_exam,
            update_exam,
            delete_exam,
            list_exam_kinds,
            create_exam_kind,
            update_exam_kind,
            delete_exam_kind,
            reorder_exam_kinds,
            set_grade,
            set_grade_note,
            list_exam_overview,
            list_exam_grades,
            add_grade,
            delete_grade,
            delete_exam_grade,
            update_grade,
            list_student_averages,
            add_individual_grade,
            list_individual_grades,
            delete_individual_grade,
            update_individual_grade,
            weight_percent,
            list_exam_tasks,
            add_exam_task,
            add_exam_tasks_bulk,
            reorder_exam_tasks,
            update_exam_task,
            delete_exam_task,
            set_task_points,
            exam_point_overview,
            preview_exam_thresholds,
            lock_exam_rows,
            exam_grade_average,
            exam_statistics,
            task_statistics,
            student_score_overview,
            dashboard_summary,
            db_stats,
            list_grading_schemes,
            add_grading_scheme,
            update_grading_scheme,
            delete_grading_scheme,
            class_scheme_impact,
            create_backup,
            restore_backup,
            export_csv,
            export_class_pdf,
            export_exam_pdf,
            export_score_pdf,
            reset_database,
            deletion_preview,
            delete_entity,
            get_term_settings,
            set_term_settings,
            list_assessment_views,
            save_assessment_view,
            rename_assessment_view,
            delete_assessment_view,
            get_settings,
            set_setting,
            restart_app,
            create_time_entry,
            update_time_entry,
            delete_time_entry,
            list_time_entries,
            list_time_categories,
            create_time_category,
            update_time_category,
            delete_time_category,
        ])
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;
            let db_path = app_data_dir.join(DB_FILE_NAME);
            let mut conn = Connection::open(&db_path)?;
            // rusqlite aktiviert PRAGMA foreign_keys automatisch — für Migrationen
            // muss es AUS sein (Table-Rebuild in 0010, sonst ON DELETE CASCADE).
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            // Migration 0010 (Fach auf Klassenebene): Klassen, deren Leistungen vor der
            // Migration MEHREREN Fächern zugeordnet waren, übernehmen das häufigste Fach —
            // Warnung ins Log, damit im Log prüfbar ist, ob eine Klasse geteilt werden muss.
            // Der Check läuft VOR den Migrationen und nur, solange die Legacy-Spalte
            // exams.subject_id existiert (Migration 0011 entfernt sie; pragma_table_info
            // liefert für eine nicht existierende Tabelle leer, daher auch auf frischen
            // DBs sicher).
            let legacy_subject_column: i64 = conn.query_row(
                "SELECT COUNT(*) FROM pragma_table_info('exams') WHERE name = 'subject_id'",
                [],
                |row| row.get(0),
            )?;
            if legacy_subject_column == 1 {
                let mut stmt = conn.prepare(
                    "SELECT c.id, c.name, COUNT(DISTINCT e.subject_id) AS n,
                            (SELECT GROUP_CONCAT(DISTINCT e2.subject_id)
                             FROM exams e2 WHERE e2.class_id = c.id) AS faecher
                     FROM classes c
                     JOIN exams e ON e.class_id = c.id
                     GROUP BY c.id
                     HAVING n > 1",
                )?;
                let rows = stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                })?;
                for row in rows {
                    let (id, name, n, faecher) = row?;
                    log::warn!(
                        "Migration 0010: Klasse „{name}“ (ID {id}) hatte Leistungen in {n} Fächern \
                         (subject_id: {faecher}) und übernimmt das häufigste Fach — bitte prüfen, ob \
                         die Klasse geteilt werden muss."
                    );
                }
            }
            migrations::migrations().to_latest(&mut conn)?;
            let user_version: i64 =
                conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
            log::info!("Schema-Migrationen angewendet, PRAGMA user_version = {user_version}");
            conn.execute_batch("PRAGMA foreign_keys = ON;")?;
            // PersistThrottle zuerst managen: register_persistence liest den State
            // bereits beim Registrieren (Cache der Ausgangsgeometrie).
            app.manage(window_state::PersistThrottle(Mutex::new(
                window_state::PersistState::default(),
            )));
            // Fenstergeometrie wiederherstellen (nur wenn sie in die aktuellen Screens
            // passt) und Persistenz beim Schließen registrieren. Config-Fenster existieren
            // zu diesem Zeitpunkt bereits (Tauri erstellt sie vor dem setup-Hook).
            if let Some(window) = app.get_webview_window("main") {
                window_state::restore(&window, &conn);
                window_state::register_persistence(&window);
            }
            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
