pub mod commands;
pub mod grading;
pub mod migrations;
pub mod state;
pub mod window_state;

use std::sync::Mutex;

use rusqlite::Connection;
use tauri::Manager;

use commands::{
    add_class, add_exam, add_exam_task, add_grading_scheme, add_individual_grade, add_student,
    add_students_bulk, add_subject, class_overview, class_scheme_impact, dashboard_summary,
    db_stats, delete_class, delete_exam, delete_exam_task, delete_grading_scheme,
    delete_individual_grade, delete_student, delete_subject, exam_point_overview, list_classes,
    list_exam_overview, list_exam_tasks, list_exams, list_grading_schemes, list_individual_grades,
    list_student_averages, list_students, list_subjects, promote_class, set_class_archived,
    set_grade, set_task_points, student_score_overview, update_class, update_exam, update_exam_task,
    update_grading_scheme, update_individual_grade, update_student, update_subject, weight_percent,
};
use state::AppState;

const DB_FILE_NAME: &str = "classmate.db";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            list_classes,
            add_class,
            update_class,
            delete_class,
            set_class_archived,
            promote_class,
            list_students,
            add_student,
            add_students_bulk,
            update_student,
            delete_student,
            class_overview,
            list_subjects,
            add_subject,
            update_subject,
            delete_subject,
            list_exams,
            add_exam,
            update_exam,
            delete_exam,
            set_grade,
            list_exam_overview,
            list_student_averages,
            add_individual_grade,
            list_individual_grades,
            delete_individual_grade,
            update_individual_grade,
            weight_percent,
            list_exam_tasks,
            add_exam_task,
            update_exam_task,
            delete_exam_task,
            set_task_points,
            exam_point_overview,
            student_score_overview,
            dashboard_summary,
            db_stats,
            list_grading_schemes,
            add_grading_scheme,
            update_grading_scheme,
            delete_grading_scheme,
            class_scheme_impact,
        ])
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&app_data_dir)?;
            let db_path = app_data_dir.join(DB_FILE_NAME);
            let mut conn = Connection::open(&db_path)?;
            migrations::migrations().to_latest(&mut conn)?;
            let user_version: i64 =
                conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
            log::info!("Schema-Migrationen angewendet, PRAGMA user_version = {user_version}");
            conn.execute_batch("PRAGMA foreign_keys = ON;")?;
            // Fenstergeometrie wiederherstellen (nur wenn sie in die aktuellen Screens
            // passt) und Persistenz beim Schließen registrieren. Config-Fenster existieren
            // zu diesem Zeitpunkt bereits (Tauri erstellt sie vor dem setup-Hook).
            if let Some(window) = app.get_webview_window("main") {
                window_state::restore(&window, &conn);
                window_state::register_persistence(&window);
            }
            app.manage(window_state::PersistThrottle(Mutex::new(None)));
            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
