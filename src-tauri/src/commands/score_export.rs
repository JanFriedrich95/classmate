//! Direkter PDF-Export der Schüler-Score-Seite („Leistungsstand Schüler“) via Typst
//! (ersetzt window.print()/Print-CSS und den früheren HTML-Datei-Export).
//!
//! **Design:**
//! - `export_score_pdf(target_path, variant, id, ...)` exportiert die Schüler-Score-Seite
//!   (`variant = "student"`, `id` = Schüler-ID; die Klasse wird über `students.class_id`
//!   aufgelöst) über dieselbe read-only Impl wie die Score-Seite
//!   (`student_score_overview_impl_term`) — keine neuen Queries, keine Logik-Duplizierung.
//!   Der Klassen-PDF-Export („Notenübersicht Fach · Klasse“) läuft separat über
//!   `export_class_pdf` (class_export.rs, eigenes Template klassenuebersicht.typ).
//! - **Template:** eigene Datei `src-tauri/templates/leistungsstand_schueler.typ` (per
//!   include_str! eingebunden). Rust generiert eine Daten-Präambel (alle `#let`-Werte,
//!   live aus der DB) und stellt sie dem Template voran — das Template selbst enthält keine
//!   hartkodierten Werte. Aus den DTOs wird die Quelle lokal kompiliert (keine Pakete,
//!   kein Netzwerk) und in-process per `typst_pdf::pdf` zu einer PDF-Datei exportiert.
//! - Die World-Implementierung (`ScoreWorld`) liefert genau eine virtuelle Quelle und die
//!   eingebetteten Inter-Fonts (TTF via include_bytes!, `src-tauri/assets/fonts/`).
//! - **Verbindliche Abweichungen vom alten Inline-Template:** keine Unterschriftszeilen;
//!   Notenfarben nicht fix über n < 2.5 / < 4.5, sondern über das Grading-Schema der
//!   Klasse (`farbe(n)` im Template, gespiegelt zu `color_level`/SCORE_COLOR_LEVELS) für
//!   Endnote-Karte, Noten je Leistung und Einzelnoten; Endnote-Karte mit dem
//!   voraussichtlichen gewichteten Schnitt (`weighted_average` der Score-Impl), Anzeige
//!   ungerundet mit zwei Dezimalstellen (Komma), Farbe nach der auf das Schema-Raster
//!   gerundeten Note (App-Rundung `round_to_step`); Kopf mit Klasse, Fach, Schuljahr aus
//!   dem jüngsten Leistungsdatum (August–Juli) und „Stand“ = echtes Exportdatum
//!   (Europe/Berlin); Footer mit echtem Export-Zeitpunkt + dynamischem Seitenzähler;
//!   Leistungsblöcke mit Aufgabenzellen nur bei Punktesystem, Kommentar je Leistung bzw.
//!   Abschnitt „Allgemeiner Kommentar“ entfallen bei leerem Kommentar; Einzelnoten-
//!   Abschnitt entfällt leer; jeder Leistungsblock ist unbrechbar (`breakable: false`),
//!   bricht aber als Ganzes sauber auf Folgeseiten um.
//! - Anzeige-Parameter (`show_comments`, `color_grades`) spiegeln den Zustand der
//!   exportierten Ansicht; `stichtag` bleibt API-stabil (ipc.ts unverändert) und wird nur
//!   validiert — im PDF steht der echte Export-Zeitpunkt. `term` („hj1“/„hj2“) filtert die
//!   Daten wie in der Ansicht.

use std::path::PathBuf;
use std::sync::OnceLock;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use super::exam_export::{
    export_timestamp_berlin, fmt_avg_de, schema_values_best_first, schuljahr_of_date, typst_num,
};
use super::score_format::{
    LEVEL_FG, color_level, fmt_date_de, fmt_scheme_value, grade_type_label, hex_rgb_expr,
    typst_string_escape,
};
use super::statistics::math::round_to_step;
use super::{StudentScoreExam, StudentScoreOverview, lock_conn, student_score_overview_impl_term, to_err, valid_date};
use crate::grading::{InputMode, SchemeKind, effective_max_points, weight_share};
use crate::state::AppState;

/// Das Template des schülerbezogenen Leistungsstands (eigene .typ-Datei, analog zu
/// leistungsuebersicht.typ / klassenuebersicht.typ).
const LEISTUNGSSTAND_SCHUELER_TYP: &str = include_str!("../../templates/leistungsstand_schueler.typ");

// ---------- Fonts (eingebettet, SIL OFL — siehe assets/fonts/Inter-OFL-LICENSE.txt) ----------

static INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
static INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-Bold.ttf");

/// Alle eingebetteten Fonts (einmalig pro Prozess geparst).
fn embedded_fonts() -> &'static [Font] {
    static FONTS: OnceLock<Vec<Font>> = OnceLock::new();
    FONTS.get_or_init(|| {
        [INTER_REGULAR, INTER_BOLD]
            .iter()
            .flat_map(|data| Font::iter(Bytes::new(*data)))
            .collect()
    })
}

// ---------- World ----------

/// Minimale Typst-World: eine virtuelle Hauptquelle + eingebettete Fonts, sonst nichts
/// (keine Dateien, keine Pakete — die Quelle kompiliert vollständig lokal).
struct ScoreWorld {
    main: FileId,
    source: Source,
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: &'static [Font],
}

impl ScoreWorld {
    fn new(source_text: String) -> Self {
        let main = FileId::new(RootedPath::new(
            VirtualRoot::Project,
            VirtualPath::new("score.typ").expect("„score.typ“ ist ein gültiger virtueller Pfad"),
        ));
        let fonts = embedded_fonts();
        Self {
            main,
            source: Source::new(main, source_text),
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(fonts)),
            fonts,
        }
    }
}

impl World for ScoreWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(PathBuf::from(id.vpath().get_with_slash())))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(PathBuf::from(id.vpath().get_with_slash())))
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    /// Wir setzen `document(date: none)` — damit wird `today()` nie aufgerufen.
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

// ---------- Command ----------

/// Ergebnis von `export_score_pdf`: der tatsächlich geschriebene Pfad (ggf. um `.pdf` ergänzt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScorePdfExportResult {
    pub path: String,
}

/// Ansichtszustand, der in den Export gespiegelt wird (siehe Modul-Doku).
#[derive(Clone)]
pub(crate) struct ExportView {
    pub(crate) show_comments: bool,
    pub(crate) color_grades: bool,
}

/// Exportiert die Schüler-Score-Seite als PDF-Datei an `target_path` (in-process via Typst).
/// `variant`: nur noch "student" (id = Schüler-ID, Klasse via students.class_id) — der
/// Klassen-Export („Notenübersicht“) läuft über `export_class_pdf` (class_export.rs).
/// `term` (optional, „hj1“/„hj2“): Halbjahres-Filter — wie in den Score-Commands; bei
/// aktivierter Funktion werden die Daten entsprechend gefiltert; bei deaktivierter Funktion
/// wird der Parameter ignoriert. `stichtag` bleibt API-stabil und wird validiert, erscheint
/// aber nicht mehr im PDF („Stand“/Footer tragen den echten Export-Zeitpunkt Europe/Berlin).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn export_score_pdf(
    state: State<'_, AppState>,
    target_path: String,
    variant: String,
    id: i64,
    show_comments: bool,
    color_grades: bool,
    stichtag: String,
    term: Option<String>,
) -> Result<ScorePdfExportResult, String> {
    let conn = lock_conn(&state)?;
    export_score_pdf_impl(
        &conn,
        &target_path,
        &variant,
        id,
        show_comments,
        color_grades,
        &stichtag,
        term.as_deref(),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn export_score_pdf_impl(
    conn: &Connection,
    target_path: &str,
    variant: &str,
    id: i64,
    show_comments: bool,
    color_grades: bool,
    stichtag: &str,
    term: Option<&str>,
) -> Result<ScorePdfExportResult, String> {
    if target_path.trim().is_empty() {
        return Err("Zielpfad darf nicht leer sein.".to_string());
    }
    // Stichtag bleibt API-stabil (ipc.ts unverändert) und wird weiter validiert; im PDF
    // steht stattdessen der echte Export-Zeitpunkt („Stand“ im Kopf, Fußzeile).
    let _stichtag = valid_date(stichtag, "Stichtag")?;
    let view = ExportView {
        show_comments,
        color_grades,
    };
    let exportiert_am = export_timestamp_berlin();
    let typst_source = build_typst_source(conn, variant, id, &view, term, &exportiert_am)?;
    let pdf = compile_to_pdf(&typst_source)?;
    let path = write_pdf_file(target_path, &pdf)?;
    Ok(ScorePdfExportResult { path })
}

/// Kompiliert die Typst-Quelle lokal (keine Pakete/Netzwerk) und exportiert sie zu PDF.
/// Liefert die PDF-Bytes; Warnungen werden geloggt (der Command selbst schlägt nur bei
/// Fehlern fehl).
pub(crate) fn compile_to_pdf(typst_source: &str) -> Result<Vec<u8>, String> {
    let (doc, warnings) = compile_doc(typst_source)?;
    for w in &warnings {
        log::warn!("typst-Warnung beim Score-PDF-Export: {w}");
    }
    typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|errs| {
        errs.iter()
            .map(|e| e.message.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

/// Kompiliert die Typst-Quelle zu einem PagedDocument; liefert die Warnungen mit.
pub(crate) fn compile_doc(
    typst_source: &str,
) -> Result<(typst_layout::PagedDocument, Vec<String>), String> {
    let world = ScoreWorld::new(typst_source.to_string());
    let warned = typst::compile::<typst_layout::PagedDocument>(&world);
    let warnings: Vec<String> = warned
        .warnings
        .iter()
        .map(|w| w.message.to_string())
        .collect();
    let doc = warned.output.map_err(|errs| {
        errs.iter()
            .map(|e| e.message.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })?;
    Ok((doc, warnings))
}

/// Schreibt die PDF-Datei und liefert den finalen Pfad. Fehlende `.pdf`-Endung wird
/// ergänzt; fehlende Zielverzeichnisse werden angelegt (wie export_csv).
pub(crate) fn write_pdf_file(target_path: &str, pdf: &[u8]) -> Result<String, String> {
    let mut path = PathBuf::from(target_path.trim());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    if ext.as_deref() != Some("pdf") {
        path.set_extension("pdf");
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Zielverzeichnis nicht anlegbar: {e}"))?;
    }
    std::fs::write(&path, pdf).map_err(|e| format!("Zieldatei nicht schreibbar: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

// ---------- Typst-Quellgenerierung ----------

/// Baut die Typst-Eingabedaten (die generierte Quelle) für eine Score-Seite — dieselben
/// read-only Impls wie die Ansicht, keine duplizierte Query-Logik. `term` („hj1“/„hj2“)
/// wird an die Impl durchgereicht (Halbjahres-Filter der Daten, wie in der Ansicht).
/// `exportiert_am` ist der echte Export-Zeitstempel Europe/Berlin („TT.MM.JJJJ, HH:MM
/// Uhr“) — „Stand“ im Kopf und Fußzeile; als Parameter, damit Tests deterministisch sind.
pub(crate) fn build_typst_source(
    conn: &Connection,
    variant: &str,
    id: i64,
    view: &ExportView,
    term: Option<&str>,
    exportiert_am: &str,
) -> Result<String, String> {
    match variant {
        "student" => {
            let class_id: i64 = conn
                .query_row(
                    "SELECT class_id FROM students WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(to_err)?
                .ok_or_else(|| format!("Kein Schüler mit der ID {id} gefunden."))?;
            Ok(build_student_typst(
                &student_score_overview_impl_term(conn, class_id, id, term)?,
                view,
                exportiert_am,
            ))
        }
        other => Err(format!(
            "Unbekannte Export-Variante „{other}“ (erwartet: „student“; der Klassen-Export läuft über „export_class_pdf“)."
        )),
    }
}

/// Baut die komplette Typst-Quelle: generierte Daten-Präambel + Template-Datei.
fn build_student_typst(
    ov: &StudentScoreOverview,
    view: &ExportView,
    exportiert_am: &str,
) -> String {
    format!(
        "{}\n{}",
        student_data_prelude(ov, view, exportiert_am),
        LEISTUNGSSTAND_SCHUELER_TYP
    )
}

/// Option<f64> als Typst-Wert: Zahl oder `none`.
fn typst_opt_num(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => typst_num(x),
        _ => "none".to_string(),
    }
}

/// Generiert die `#let`-Daten-Präambel für das Template (alle Werte live aus
/// `StudentScoreOverview` bzw. daraus abgeleitet — Vertrag siehe Template-Datei).
fn student_data_prelude(ov: &StudentScoreOverview, view: &ExportView, exportiert_am: &str) -> String {
    let scheme = &ov.scheme;
    let q = |s: &str| format!("\"{}\"", typst_string_escape(s));
    // „Stand“ = Exportdatum (TT.MM.JJJJ aus dem Berlin-Zeitstempel „TT.MM.JJJJ, HH:MM Uhr“).
    let stand = &exportiert_am[..10];
    let schueler_name = format!("{} {}", ov.first_name, ov.last_name);
    let titel = format!("Leistungsstand {} · {}", ov.subject_name, schueler_name);

    // Nur Leistungen, in denen der Schüler eine Note hat (Datenbasis des Exports);
    // Gesamtgewicht gs der berücksichtigten Leistungen für die Gewichtsanteile.
    let leistungen: Vec<&StudentScoreExam> =
        ov.exams.iter().filter(|e| e.value.is_some()).collect();
    let gs: f64 = leistungen.iter().map(|e| e.weighting).sum();

    // Schuljahr aus dem jüngsten Leistungsdatum (August–Juli); ohne Leistungen Fallback
    // auf das Exportdatum (ISO aus dem Berlin-Zeitstempel rekonstruiert).
    let stand_iso = format!(
        "{}-{}-{}",
        &exportiert_am[6..10],
        &exportiert_am[3..5],
        &exportiert_am[0..2]
    );
    let schuljahr = leistungen
        .iter()
        .map(|e| e.date.as_str())
        .max()
        .map(schuljahr_of_date)
        .unwrap_or_else(|| schuljahr_of_date(&stand_iso));

    // Endnote: voraussichtlicher gewichteter Schnitt (App-Logik weighted_average, über
    // student_score_overview_impl_term). Anzeige ungerundet mit zwei Dezimalstellen;
    // endnote_gerundet = App-Rundung round_to_step (Basis der Farbzuweisung im Template).
    let (endnote_t, endnote_gerundet_t, endnote_anzeige) = match ov.average {
        Some(a) if a.is_finite() => (
            typst_num(a),
            typst_num(round_to_step(scheme.step, a)),
            q(&fmt_avg_de(a)),
        ),
        _ => ("none".to_string(), "none".to_string(), q("–")),
    };

    // Schema-Achse aufsteigend ab min_value (für die farbe(n)-Indexrechnung im Template);
    // Farben je Schema-Wert aus dem aktiven Schema (color_level, gespiegelt zu
    // SCORE_COLOR_LEVELS); ohne Farb-Toggle alles neutral (ink).
    let mut notenwerte = schema_values_best_first(scheme);
    if scheme.kind == SchemeKind::Points {
        notenwerte.reverse();
    }
    let notenfarben: Vec<String> = notenwerte
        .iter()
        .map(|v| {
            if view.color_grades
                && let Some(level) =
                    color_level(scheme.kind, scheme.min_value, scheme.max_value, Some(*v))
            {
                hex_rgb_expr(LEVEL_FG[level])
            } else {
                "rgb(23, 23, 23)".to_string()
            }
        })
        .collect();

    // Leistungsblöcke: nur bei Punktesystem (input_mode 'points' mit Aufgaben) mit
    // Aufgabenzellen (x/max je Aufgabe), Punkte-Summe, max-Summe und Prozent; Direkt- und
    // Durchschnittsleistungen ohne Aufgabenzellen und ohne „x / y Punkte · z %“.
    let leistungen_t: Vec<String> = leistungen
        .iter()
        .map(|e| {
            let titel_l = match &e.title {
                Some(t) if !t.trim().is_empty() => format!("{} — {}", e.kind, t),
                _ => e.kind.clone(),
            };
            let hat_punkte = e.input_mode == InputMode::Points && !e.tasks.is_empty();
            let aufgaben_t: Vec<String> = e
                .tasks
                .iter()
                .zip(e.points.iter())
                .map(|(t, p)| {
                    format!(
                        "({}, {})",
                        p.map(typst_num).unwrap_or_else(|| "none".to_string()),
                        typst_num(t.max_points)
                    )
                })
                .collect();
            // Einzelnes Element ohne trailing comma wäre in Typst kein Array — daher immer
            // „(a, b,)“ bzw. „()“ bei leer.
            let aufgaben_arr = if aufgaben_t.is_empty() {
                "()".to_string()
            } else {
                format!("({},)", aufgaben_t.join(", "))
            };
            let tasks_max_sum: f64 = e.tasks.iter().map(|t| t.max_points).sum();
            let max_sum = effective_max_points(tasks_max_sum);
            // Gewichtsanteil live: l.gew / gs × 100 (kaufmännisch gerundet, wie
            // formatWeightingWithPercent der App).
            let gew_anteil = weight_share(e.weighting, gs)
                .map(|p| (p * 100.0).round() as i64)
                .unwrap_or(0);
            // Kommentar je Leistung = grades.note des Schülers zur Leistung; bei
            // deaktiviertem Kommentar-Toggle leer (Zeile entfällt im Template).
            let kommentar = if view.show_comments {
                e.note.clone().unwrap_or_default()
            } else {
                String::new()
            };
            let note = e.value.unwrap_or(0.0);
            format!(
                "  (titel: {}, datum: {}, gew: {}, gew_anteil: {}, note: {}, note_label: {}, kommentar: {}, hat_punkte: {}, punkte_sum: {}, max_sum: {}, pct: {}, aufgaben: {}),",
                q(&titel_l),
                q(&fmt_date_de(&e.date)),
                typst_num(e.weighting),
                gew_anteil,
                typst_num(note),
                q(&fmt_scheme_value(scheme.kind, Some(note))),
                q(&kommentar),
                hat_punkte,
                typst_opt_num(e.sum_points),
                typst_opt_num(max_sum),
                typst_opt_num(e.percent),
                aufgaben_arr,
            )
        })
        .collect();

    // Einzelnoten des Schülers im Fach (Datum, Typ, Note schema-formatiert).
    let einzelnoten_t: Vec<String> = ov
        .individual_grades
        .iter()
        .map(|g| {
            format!(
                "  ({}, {}, {}, {}),",
                q(&fmt_date_de(&g.grade.date)),
                q(grade_type_label(&g.grade.grade_type)),
                typst_num(g.grade.value),
                q(&fmt_scheme_value(scheme.kind, Some(g.grade.value))),
            )
        })
        .collect();
    let einzelnoten_arr = if einzelnoten_t.is_empty() {
        "()".to_string()
    } else {
        format!("({})", einzelnoten_t.join("\n"))
    };

    // Allgemeiner Kommentar des Schülers; leer -> Abschnitt entfällt im Template.
    let allgemein = if view.show_comments {
        ov.student_comment.clone().unwrap_or_default()
    } else {
        String::new()
    };

    let notenwerte_t = notenwerte
        .iter()
        .map(|v| typst_num(*v))
        .collect::<Vec<_>>()
        .join(", ");
    let leistungen_arr = if leistungen_t.is_empty() {
        "()".to_string()
    } else {
        format!("(\n{}\n)", leistungen_t.join("\n"))
    };
    format!(
        "#let titel = {}\n\
         #let schueler_name = {}\n\
         #let fach = {}\n\
         #let klasse = {}\n\
         #let schuljahr = {}\n\
         #let stand = {}\n\
         #let exportiert_am = {}\n\
         #let endnote = {}\n\
         #let endnote_gerundet = {}\n\
         #let endnote_anzeige = {}\n\
         #let mit_farbe = {}\n\
         #let schema_min = {}\n\
         #let schema_max = {}\n\
         #let schema_step = {}\n\
         #let notenwerte = ({})\n\
         #let notenfarben = ({})\n\
         #let leistungen = {}\n\
         #let allgemein = {}\n\
         #let einzelnoten = {}\n",
        q(&titel),
        q(&schueler_name),
        q(&ov.subject_name),
        q(&ov.class_name),
        q(&schuljahr),
        q(stand),
        q(exportiert_am),
        endnote_t,
        endnote_gerundet_t,
        endnote_anzeige,
        view.color_grades,
        typst_num(scheme.min_value),
        typst_num(scheme.max_value),
        typst_num(scheme.step),
        notenwerte_t,
        notenfarben.join(", "),
        leistungen_arr,
        q(&allgemein),
        einzelnoten_arr,
    )
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::seeded_points_conn;

    /// Fester Export-Zeitstempel für deterministische Tests („TT.MM.JJJJ, HH:MM Uhr“).
    const TS: &str = "29.11.2026, 10:15 Uhr";

    /// Seed mit 2 Schülern, points-Leistung mit 2 Aufgaben (vollständig erfasst für
    /// beide) und einer Einzelnote — Basis für die Inhalts-Tests.
    fn seeded_two_students_conn() -> Connection {
        let conn = seeded_points_conn();
        conn.execute("DELETE FROM students WHERE id = 3", []).unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type, note)
             VALUES (1, 2, NULL, 3.0, '2024-03-01', 1.0, 'muendlich', 'Einzelnoten-Kommentar')",
            [],
        )
        .unwrap();
        conn
    }

    /// Seed auf Basis von seeded_points_conn (eine Klasse = ein Fach Mathe), ergänzt um
    /// Noten-Kommentar an der KA, Einzelnote mit Kommentar und Schüler-Kommentar — deckt
    /// „Kommentare an/aus, Farbskala an/aus“ ab.
    fn seeded_rich_conn() -> Connection {
        let conn = seeded_points_conn();
        // Noten-Kommentar an der KA-Note von Ada (Recompute erhält die Notiz).
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, note)
             VALUES (1, 1, 1, 1.0, '2024-01-10', 'Noten-Kommentar <b>x</b>')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type, note)
             VALUES (1, 1, NULL, 3.0, '2024-03-01', 1.0, 'muendlich', 'Einzelnoten-Kommentar')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE students SET comment = 'Schüler-Kommentar & Co' WHERE id = 1",
            [],
        )
        .unwrap();
        conn
    }

    fn view(show_comments: bool, color_grades: bool) -> ExportView {
        ExportView {
            show_comments,
            color_grades,
        }
    }

    fn build_student_src(conn: &Connection, id: i64, view: &ExportView, term: Option<&str>) -> String {
        build_typst_source(conn, "student", id, view, term, TS).unwrap()
    }

    fn export_to_temp(
        conn: &Connection,
        variant: &str,
        id: i64,
        show_comments: bool,
        color_grades: bool,
    ) -> (String, Vec<u8>) {
        // Eindeutiges Verzeichnis PRO Aufruf (Tests laufen parallel im selben Prozess —
        // ein gemeinsames Verzeichnis wäre ein Race beim remove_dir_all/Neuschreiben).
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "classmate-pdf-test-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("nested").join("score-test"); // ohne .pdf — wird ergänzt
        let res = export_score_pdf_impl(
            conn,
            target.to_str().unwrap(),
            variant,
            id,
            show_comments,
            color_grades,
            "2026-11-29",
            None,
        )
        .unwrap();
        let pdf = std::fs::read(&res.path).unwrap();
        (res.path, pdf)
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

    fn doc_text(doc: &typst_layout::PagedDocument) -> String {
        let mut out = String::new();
        for page in doc.pages() {
            frame_text(&page.frame, &mut out);
        }
        out
    }

    #[test]
    fn compile_produces_nonempty_pdf_without_warnings() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc.pages().is_empty());
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"), "Magic Bytes fehlen");
        assert!(pdf.len() > 1000, "PDF zu klein: {} Bytes", pdf.len());
        // Fonts eingebettet?
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("Inter-Regular") && text.contains("Inter-Bold"));
    }

    #[test]
    fn export_student_pdf_content() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        // Kopf: Name (Vorname Nachname), Fach, Klasse, Schuljahr aus dem Leistungsdatum
        // (10.01.2024 -> 2023/24), Stand = Exportdatum — KEIN Lehrkraft-Feld.
        assert!(src.contains("#let titel = \"Leistungsstand Mathe · Ada Lovelace\""), "{src}");
        assert!(src.contains("#let schueler_name = \"Ada Lovelace\""));
        assert!(src.contains("#let fach = \"Mathe\""));
        assert!(src.contains("#let klasse = \"10a\""));
        assert!(src.contains("#let schuljahr = \"2023/24\""), "{src}");
        assert!(src.contains("#let stand = \"29.11.2026\""));
        assert!(src.contains("#let exportiert_am = \"29.11.2026, 10:15 Uhr\""));
        assert!(!src.contains("Lehrkraft"), "Lehrkraft-Feld noch da");
        // Keine Unterschriftszeilen.
        assert!(!src.contains("Unterschrift"), "Unterschriftszeile noch da");
        assert!(!src.contains("Kenntnis genommen"), "Kenntnisnahme-Zeile noch da");
        // Endnote-Karte: gewichteter Schnitt (KA 1,0 gew 1 + Einzelnote 3,0 gew 1 -> 2,0),
        // Anzeige ungerundet mit zwei Dezimalstellen, Farbe über App-Rundung.
        assert!(src.contains("#let endnote = 2"), "{src}");
        assert!(src.contains("#let endnote_gerundet = 2"));
        assert!(src.contains("#let endnote_anzeige = \"2,00\""));
        assert!(src.contains("Zwischenstand aus #leistungen.len() Leistung(en), keine Zeugnisnote"));
        assert_eq!(
            src.matches("hat_punkte: true").count() + src.matches("hat_punkte: false").count(),
            1,
            "ein Leistungsblock: {src}"
        );
        // Farben kommen aus dem Schema (notenwerte/notenfarben), nicht fix 2.5/4.5.
        assert!(src.contains("#let schema_min = 1"));
        assert!(src.contains("#let schema_step = 0.25"));
        assert!(src.contains("#let notenwerte = (1, 1.25,"), "{src}");
        assert!(src.contains("#let mit_farbe = true"));
        assert!(!src.contains("= if n < 2.5") && !src.contains("if n < 4.5"), "fixe Farbbänder noch da");
        // Leistungsblock: Klausur mit Punktesystem (Aufgaben 25/25, 15/15, Summe 40/40).
        assert!(src.contains("titel: \"Klausur\""));
        assert!(src.contains("datum: \"10.01.2024\""));
        assert!(src.contains("gew: 1, gew_anteil: 100"));
        assert!(src.contains("note: 1, note_label: \"1,0\""));
        assert!(src.contains("hat_punkte: true, punkte_sum: 40, max_sum: 40, pct: 100"));
        assert!(src.contains("aufgaben: ((25, 25), (15, 15),)"));
        // Kommentar je Leistung (grades.note) als String-Literal (Markup-Zeichen unescaped
        // im Literal, Rendern als String ist literal).
        assert!(src.contains("kommentar: \"Noten-Kommentar <b>x</b>\""), "{src}");
        // Allgemeiner Kommentar + Einzelnoten-Abschnitt.
        assert!(src.contains("#let allgemein = \"Schüler-Kommentar & Co\""), "{src}");
        assert!(src.contains("(\"01.03.2024\", \"Mündlich\", 3, \"3,0\")"), "{src}");
        // Fußzeile: echtes Export-Datum + dynamischer Seitenzähler.
        assert!(src.contains("Exportiert am #exportiert_am"));
        assert!(src.contains("Seite #counter(page).display(\"1 / 1\", both: true)"));
        assert!(!src.contains("Stichtag"), "„Stichtag“ noch im Template");

        // PDF-Grundstruktur.
        let (path, pdf) = export_to_temp(&conn, "student", 1, true, true);
        assert!(path.ends_with(".pdf"));
        assert!(pdf.starts_with(b"%PDF-") && !pdf.is_empty());

        // Unbekannter Schüler -> klarer Fehler.
        let err = export_score_pdf_impl(&conn, "/tmp/x.pdf", "student", 999, true, true, "2026-11-29", None)
            .unwrap_err();
        assert!(err.contains("999"));

        // Kommentare aus / Farben aus: Kommentarfelder leer, notenfarben neutral.
        let src2 = build_student_src(&conn, 1, &view(false, false), None);
        assert!(src2.contains("#let allgemein = \"\""), "{src2}");
        assert!(src2.contains("kommentar: \"\""), "{src2}");
        assert!(src2.contains("#let mit_farbe = false"));
        assert!(src2.contains("rgb(23, 23, 23)"), "{src2}");
        // Werte und Struktur bleiben drin.
        assert!(src2.contains("Ada Lovelace") && src2.contains("punkte_sum: 40") && src2.contains("\"2,00\""));
        let (_p2, pdf2) = export_to_temp(&conn, "student", 1, false, false);
        assert!(pdf2.starts_with(b"%PDF-"));
    }

    /// Testexport gemäß Session-Spezifikation: Schüler mit gemischten Leistungen
    /// (Punktesystem mit Bonuspunkten, Direktnote, Durchschnittsleistung), Einzelnoten
    /// und leerem sowie gefülltem Allgemeinkommentar.
    #[test]
    fn leistungsstand_gemischte_leistungen_bonus_einzelnoten_kommentar() {
        let conn = seeded_points_conn();
        // KA (id 1, Punkte, gew 1): Ada 25/25 + 20/15 -> Bonuspunkt (45 > 40) -> Note 1,0.
        conn.execute(
            "UPDATE task_points SET points = 20.0 WHERE task_id = 2 AND student_id = 1",
            [],
        )
        .unwrap();
        // Direkt-Leistung (gew 2) mit Noten-Kommentar.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, title, weighting, input_mode)
             VALUES (2, 1, '2024-02-05', 'Mündlich', 'Mündliche Prüfung', 2.0, 'direct')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, note)
             VALUES (1, 1, 2, 2.0, '2024-02-05', 'Direkt-Kommentar')",
            [],
        )
        .unwrap();
        // Durchschnittsleistung (gew 1): zwei mündliche Einzelnoten 1,0 und 3,0 -> Ø 2,0.
        conn.execute(
            "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode)
             VALUES (3, 1, '2024-03-10', 'Mündlich', 1.0, 'average')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date)
             VALUES (1, 1, 3, 1.0, '2024-03-01'), (1, 1, 3, 3.0, '2024-03-10')",
            [],
        )
        .unwrap();
        // Einzelnote (gew 1) im Fach.
        conn.execute(
            "INSERT INTO grades (class_id, student_id, exam_id, value, date, weighting, grade_type)
             VALUES (1, 1, NULL, 3.0, '2024-04-01', 1.0, 'heft')",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();

        let src = build_student_src(&conn, 1, &view(true, true), None);
        // Drei Leistungsblöcke, nur die KA mit Punktesystem.
        assert!(src.contains("Zwischenstand aus #leistungen.len() Leistung(en), keine Zeugnisnote"), "{src}");
        assert_eq!(
            src.matches("hat_punkte: true").count() + src.matches("hat_punkte: false").count(),
            3,
            "drei Leistungsblöcke: {src}"
        );
        assert!(src.contains("titel: \"Klausur\", datum: \"10.01.2024\", gew: 1, gew_anteil: 25"));
        assert!(src.contains("titel: \"Mündlich — Mündliche Prüfung\", datum: \"05.02.2024\", gew: 2, gew_anteil: 50"));
        assert!(src.contains("titel: \"Mündlich\", datum: \"10.03.2024\", gew: 1, gew_anteil: 25"));
        // Bonuspunkt live in den Aufgabenzellen (x > max), nicht trunkiert.
        assert!(src.contains("aufgaben: ((25, 25), (20, 15),)"), "{src}");
        assert!(src.contains("punkte_sum: 45, max_sum: 40, pct: 112.5"), "{src}");
        // Direkt-/Durchschnittsleistung: Block OHNE Aufgabenzellen und ohne Punkte-Zeile.
        assert!(src.contains("hat_punkte: false, punkte_sum: none, max_sum: none, pct: none"), "{src}");
        assert!(!src.contains("aufgaben: ((25, 25), (20, 15),)\", datum: \"05.02.2024\""));
        // Endnote = gewichteter Schnitt über alle Noten inkl. Einzelnote:
        // (1,0·1 + 2,0·2 + 2,0·1 + 3,0·1) / 4 = 2,0 -> Anzeige „2,00“.
        assert!(src.contains("#let endnote = 2"), "{src}");
        assert!(src.contains("#let endnote_anzeige = \"2,00\""));
        // Schuljahr aus dem jüngsten Leistungsdatum (10.03.2024 -> 2023/24).
        assert!(src.contains("#let schuljahr = \"2023/24\""), "{src}");
        // Einzelnoten-Abschnitt mit schema-formatierter Note.
        assert!(src.contains("(\"01.04.2024\", \"Heft\", 3, \"3,0\")"), "{src}");

        // Gefüllter Allgemeinkommentar -> Abschnitt im gerenderten PDF.
        conn.execute("UPDATE students SET comment = 'Konzentriert, Rechenwege notieren.' WHERE id = 1", [])
            .unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        assert!(src.contains("#let allgemein = \"Konzentriert, Rechenwege notieren.\""), "{src}");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let text = doc_text(&doc);
        assert!(text.contains("Allgemeiner Kommentar"), "{text}");
        assert!(text.contains("Konzentriert, Rechenwege notieren."), "{text}");
        assert!(text.contains("2,00"), "Endnote-Anzeige fehlt: {text}");
        assert!(text.contains("Stand 29.11.2026"), "{text}");
        assert!(text.contains("Exportiert am 29.11.2026, 10:15 Uhr"), "Footer fehlt: {text}");
        assert!(text.contains("20 / 15"), "Bonus-Aufgabe fehlt: {text}");
        assert!(text.contains("45 / 40 Punkte"), "{text}");
        assert!(!text.contains("Unterschrift"), "{text}");
        assert!(!text.contains("Kenntnis genommen"), "{text}");
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));

        // Leerer Allgemeinkommentar -> Abschnitt wird ausgeblendet.
        conn.execute("UPDATE students SET comment = '' WHERE id = 1", []).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        assert!(src.contains("#let allgemein = \"\""), "{src}");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let text = doc_text(&doc);
        assert!(!text.contains("Allgemeiner Kommentar"), "Abschnitt noch da: {text}");
        // Leistungen und Einzelnoten bleiben sichtbar.
        assert!(text.contains("Leistungen") && text.contains("Einzelnoten"), "{text}");

        // Ohne Einzelnoten -> Abschnitt entfällt.
        conn.execute("DELETE FROM grades WHERE exam_id IS NULL", []).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        assert!(src.contains("#let einzelnoten = ()"), "{src}");
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(!doc_text(&doc).contains("Einzelnoten"), "Abschnitt noch da");
    }

    #[test]
    fn export_rejects_unknown_variant_class_variant_empty_path_and_bad_date() {
        let conn = seeded_rich_conn();
        // Unbekannte Variante -> Fehler nennt die einzige gültige Variante „student“.
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "klasse", 1, true, true, "2026-11-29", None)
                .unwrap_err()
                .contains("student")
        );
        // Die frühere Klassen-Variante ist rausgereicht: Klassen-PDF läuft über export_class_pdf.
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "class", 1, true, true, "2026-11-29", None)
                .unwrap_err()
                .contains("export_class_pdf")
        );
        assert!(
            export_score_pdf_impl(&conn, "   ", "student", 1, true, true, "2026-11-29", None).is_err()
        );
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "student", 1, true, true, "29.11.2026", None).is_err()
        );
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "student", 999, true, true, "2026-11-29", None).is_err()
        );
    }

    #[test]
    fn many_exams_produce_multiple_pages() {
        let conn = seeded_rich_conn();
        // 40 Direkt-Leistungen mit je einer Note für Schüler 1 -> Schüler-PDF wird mehrseitig
        // (jeder Leistungsblock bricht als Ganzes um, breakable: false).
        for i in 2..42 {
            conn.execute(
                "INSERT INTO exams (id, class_id, date, kind, weighting, input_mode) VALUES (?1, 1, ?2, 'Test', 1.0, 'direct')",
                params![i, format!("2024-04-{:02}", (i % 28) + 1)],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO grades (class_id, student_id, exam_id, value, date) VALUES (1, 1, ?1, 2.0, '2024-04-01')",
                params![i],
            )
            .unwrap();
        }
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(doc.pages().len() > 1, "erwartet mehrseitig, got {}", doc.pages().len());
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn generated_source_compiles_for_nasty_text() {
        // Namen/Kommentare mit Typst-Sonderzeichen und Zeilenumbrüchen dürfen den Compiler
        // nicht stolpern lassen (String-Literale in der Präambel).
        let conn = seeded_rich_conn();
        conn.execute(
            "UPDATE students SET comment = '*fett* $x$ #h [b] <l> `r` ~ - / // = \"q\" \\ äöü <b>&amp;</b>\nZweite Zeile\tTab' WHERE id = 1",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE classes SET name = '10# [a] <b>' WHERE id = 1",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), None);
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn term_filter_filters_data_without_label_in_header() {
        // Seed: Klausur 2024-01-10 (HJ1 bei Grenze 01-31), Einzelnote 2024-03-01 (HJ2).
        let conn = seeded_two_students_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();

        // Deaktiviert (Default): term-Parameter ist No-Op, alle Daten ungefiltert.
        let src = build_student_src(&conn, 1, &view(true, true), Some("hj1"));
        assert!(src.contains("#let einzelnoten = ("), "ungefiltert: {src}");

        // Aktiviert, Filter hj1: HJ2-Einzelnote (2024-03-01) entfällt; Klausur (HJ1) bleibt.
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();
        let src = build_student_src(&conn, 1, &view(true, true), Some("hj1"));
        assert!(src.contains("#let einzelnoten = ()"), "HJ2-Einzelnote noch da: {src}");
        assert!(src.contains("datum: \"10.01.2024\""), "HJ1-Klausur fehlt: {src}");
        // Kopf enthält keine Halbjahres-Kennzeichnung (Kopf: Fach · Klasse · Schuljahr · Stand).
        assert!(!src.contains("Halbjahr 1") && !src.contains("Ganzjährig"), "{src}");

        // Filter hj2: Klausur (HJ1) entfällt -> keine Leistungen, Endnote ohne Noten.
        let src = build_student_src(&conn, 1, &view(true, true), Some("hj2"));
        assert!(src.contains("#let leistungen = ()"), "HJ1-Klausur noch da: {src}");
        assert!(src.contains("#let endnote = none"), "{src}");
        assert!(src.contains("#let einzelnoten = ("), "HJ2-Einzelnote fehlt: {src}");
    }

    #[test]
    fn export_score_pdf_impl_accepts_term_parameter() {
        let conn = seeded_two_students_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();
        let dir = std::env::temp_dir().join(format!("classmate-pdf-term-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("score-hj1");
        let res = export_score_pdf_impl(
            &conn,
            target.to_str().unwrap(),
            "student",
            1,
            true,
            true,
            "2026-11-29",
            Some("hj1"),
        )
        .unwrap();
        let pdf = std::fs::read(&res.path).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(res.path.ends_with("score-hj1.pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
