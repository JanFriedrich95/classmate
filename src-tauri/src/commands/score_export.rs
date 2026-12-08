//! Direkter PDF-Export der Score-Seiten via Typst (ersetzt window.print()/Print-CSS
//! und den früheren HTML-Datei-Export).
//!
//! **Design:**
//! - `export_score_pdf(target_path, variant, id, ...)` baut die Daten über DIESELBEN
//!   read-only Impls der Score-Seiten auf (`class_score_overview_impl` /
//!   `student_score_overview_impl`) — keine neuen Queries, keine Logik-Duplizierung.
//!   Beim `variant = "student"` ist `id` die Schüler-ID; die Klasse wird aus
//!   `students.class_id` aufgelöst (eindeutig).
//! - Aus den DTOs wird eine Typst-Quelle generiert (lokal kompiliert, keine Pakete,
//!   kein Netzwerk) und in-process per `typst_pdf::pdf` zu einer PDF-Datei exportiert —
//!   identische Ausgabe auf allen Plattformen, unabhängig vom App-Theme (Dark Mode).
//! - Die World-Implementierung (`ScoreWorld`) liefert genau eine virtuelle Quelle und
//!   die eingebetteten Inter-Fonts (TTF via include_bytes!, `src-tauri/assets/fonts/`) —
//!   keine Dateisystem-Leserechte zur Laufzeit nötig.
//! - Zusätzliche Anzeige-Parameter (`show_comments`, `color_grades`, `stichtag`) spiegeln
//!   den Zustand der exportierten Ansicht (Kommentar-Toggle, Farb-Einstellung, Stichtag)
//!   — reine View-Daten. `show_comments = false`: Kommentarspalten/-boxen entfallen;
//!   `color_grades = false`: neutrale Textdarstellung der Noten.
//! - Gestaltung orientiert sich am bisherigen HTML-Export: Kopf mit Klasse/Schüler und
//!   Fach mit Farbpunkt (ohne „Score“-Kicker, ohne Schema-Zeile, überall „Exportdatum“
//!   statt „Stichtag“); Notenliste/Matrix mit Farbstufen g0–g5 (gespiegelt zu
//!   SCORE_COLOR_LEVELS, Formatierung in score_format.rs); Aufgaben-Breakdown;
//!   Einzelnoten-Tabelle; A4 mit wiederholten Tabellenkopfzeilen (table.header) und
//!   Fußzeile mit Exportdatum + Seitenzahlen (ohne App-Namen). Schüler-Template ohne
//!   Gesamtübersicht-Kachel, dafür Abschnitt „Übersicht“ mit der voraussichtlichen Endnote.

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

use super::score_format::{
    LEVEL_BG, LEVEL_BG_ALPHA, LEVEL_FG, color_level, fmt_date_de, fmt_num_de, fmt_percent,
    fmt_scheme_value, fmt_weighting, fmt_weighting_pct, grade_type_label, hex_rgb_expr,
    typst_escape, typst_escape_lines, typst_string_escape,
};
use super::{
    ClassScoreOverview, GradingScheme, StudentScoreOverview, class_score_overview_impl_term,
    lock_conn, student_score_overview_impl_term, to_err, valid_date,
};
use crate::grading::InputMode;
use crate::state::AppState;
use crate::terms;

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
    /// Stichtag als TT.MM.JJJJ (aus dem validierten ISO-Datum des Frontends).
    pub(crate) stichtag: String,
    /// Halbjahr-Kennzeichnung im PDF-Kopf: „Halbjahr 1“/„Halbjahr 2“ bei aktivem Filter,
    /// „Ganzjährig“ ohne Filter — nur wenn die Halbjahres-Funktion aktiv ist, sonst None
    /// (deaktiviert: Verhalten exakt wie ohne Halbjahres-Funktion, keine Kennzeichnung).
    pub(crate) term_label: Option<&'static str>,
}

/// Exportiert die Score-Seite als PDF-Datei an `target_path` (in-process via Typst).
/// `variant`: "class" (id = Klassen-ID) oder "student" (id = Schüler-ID, Klasse via students.class_id).
/// `term` (optional, „hj1“/„hj2“): Halbjahres-Filter — wie in den Score-Commands; bei
/// aktivierter Funktion erscheint die Kennzeichnung („Halbjahr 1“/„Halbjahr 2“, ohne Filter
/// „Ganzjährig“) im PDF-Kopf und die Daten sind entsprechend gefiltert; bei deaktivierter
/// Funktion wird der Parameter ignoriert.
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
    let stichtag = valid_date(stichtag, "Stichtag")?;
    let view = ExportView {
        show_comments,
        color_grades,
        stichtag: fmt_date_de(&stichtag),
        term_label: None,
    };
    let typst_source = build_typst_source(conn, variant, id, &view, term)?;
    let pdf = compile_to_pdf(&typst_source)?;
    let path = write_pdf_file(target_path, &pdf)?;
    Ok(ScorePdfExportResult { path })
}

/// Baut die Typst-Eingabedaten (die generierte Quelle) für eine Score-Seite — dieselben
/// read-only Impls wie die Ansicht, keine duplizierte Query-Logik. `term` („hj1“/„hj2“)
/// wird gegen die Halbjahres-Settings aufgelöst und an die Impls durchgereicht; das Label
/// für den PDF-Kopf landet im View (`term_label`).
pub(crate) fn build_typst_source(
    conn: &Connection,
    variant: &str,
    id: i64,
    view: &ExportView,
    term: Option<&str>,
) -> Result<String, String> {
    let settings = terms::load_term_settings(conn)?;
    let term_filter = terms::resolve_term_filter(conn, term)?;
    let view = ExportView {
        term_label: terms::term_label_for(&settings, term_filter.map(|(t, _)| t)),
        ..view.clone()
    };
    match variant {
        "class" => Ok(build_class_typst(
            &class_score_overview_impl_term(conn, id, term)?,
            &view,
        )),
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
                &view,
            ))
        }
        other => Err(format!(
            "Unbekannte Export-Variante „{other}“ (erwartet: „class“ oder „student“)."
        )),
    }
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

/// Vordefinierte Farben/Helfer + Seiten-Setup (A4, Kopfzeile ab Seite 2, Fußzeile mit
/// Exportdatum und Seitenzahlen „x / y“). Platzhalter @TITLE@/@HEADER@/@FOOTER@/@LEVELS@
/// werden ersetzt. `pub(crate)`, damit exam_export.rs dieselbe Basis mit eigener Fußzeile
/// wiederverwenden kann (export_score_pdf selbst bleibt unverändert).
pub(crate) const PRELUDE: &str = r##"#let c-ink = rgb("#171717")
#let c-muted = rgb("#737373")
#let c-cellline = rgb("#e5e5e5")
#let c-headbg = rgb("#f5f5f5")
#let c-headfg = rgb("#525252")
@LEVELS@
#let chip(val, level) = if level == none { val } else { text(fill: c-gfg.at(level))[#box(fill: c-gbg.at(level), inset: (x: 5pt, y: 1pt), radius: 3pt, val)] }
#let chip-big(val, level) = if level == none { text(size: 20pt, val) } else { text(size: 20pt, fill: c-gfg.at(level))[#box(fill: c-gbg.at(level), inset: (x: 8pt, y: 2pt), radius: 4pt, val)] }
#let hcell(content) = table.cell(fill: c-headbg)[#text(size: 8pt, fill: c-headfg, content)]
#let hcell-c(content) = table.cell(fill: c-headbg, align: center)[#text(size: 8pt, fill: c-headfg, content)]
#let hcell-r(content) = table.cell(fill: c-headbg, align: right)[#text(size: 8pt, fill: c-headfg, content)]
#let ndash = text(fill: c-muted)[–]
#let badge-archived = box(inset: (x: 4pt, y: 1pt), radius: 3pt, stroke: 0.5pt + rgb("#f59e0b"), fill: rgb("#f59e0b").transparentize(88%))[#text(size: 8pt, fill: rgb("#b45309"), weight: "bold")[Archiviert]]
#let badge-direct = box(inset: (x: 2pt, y: 0pt), radius: 2pt, stroke: 0.5pt + c-cellline)[#text(size: 7pt, fill: c-muted)[direkt]]
#let dot(color) = box(width: 9pt, height: 9pt, radius: 4.5pt, fill: color, stroke: 0.5pt + rgb("#00000040"), baseline: 2pt)
#set document(title: "@TITLE@", author: ("ClassMate",), date: none)
#set page(
  width: 210mm,
  height: 297mm,
  margin: (top: 20mm, bottom: 18mm, x: 14mm),
  header: context if here().page() > 1 { align(center, text(size: 8pt, fill: c-muted)[@HEADER@]) },
  footer: context align(center, text(size: 8pt, fill: c-muted)[@FOOTER@]),
)
#set text(font: "Inter", size: 10pt, lang: "de", fill: c-ink)
#set par(leading: 0.5em)
#set heading(numbering: none)
#show heading.where(level: 1): set text(size: 20pt, weight: "bold")
#show heading.where(level: 2): set text(size: 12pt, weight: "bold")
#show heading.where(level: 3): set text(size: 9pt, fill: c-muted)
#show heading: set block(above: 1.4em, below: 0.6em)
#show table.cell: set block(breakable: false)
#set table(stroke: 0.5pt + c-cellline, inset: (x: 5pt, y: 3pt))
"##;

/// Farbstufen-Arrays c-gbg/c-gfg als Typst-Definitionen (g0..g5, gespiegelt zu SCORE_COLOR_LEVELS).
/// `pub(crate)` für die eigene Präambel des Leistungs-Exports (exam_export.rs).
pub(crate) fn level_arrays_typst() -> String {
    let bg: Vec<String> = LEVEL_BG
        .iter()
        .zip(LEVEL_BG_ALPHA.iter())
        .map(|(hex, alpha)| {
            let transparent = ((1.0 - alpha) * 100.0).round() as i64;
            format!("rgb(\"{hex}\").transparentize({transparent}%)")
        })
        .collect();
    let fg: Vec<String> = LEVEL_FG
        .iter()
        .map(|hex| format!("rgb(\"{hex}\")"))
        .collect();
    format!(
        "#let c-gbg = ({})\n#let c-gfg = ({})",
        bg.join(", "),
        fg.join(", ")
    )
}

/// Baut die Präambel (Seiten-Setup inkl. Kopf-/Fußzeile). `title` ist der Dokumenttitel,
/// `header_line` die Kopfzeile ab Seite 2, `stichtag` der formatierte Stichtag
/// (TT.MM.JJJJ), der überall als „Exportdatum“ ausgegeben wird. Fußzeile (beide
/// Varianten): Exportdatum + Seitenzahlen, ohne App-Namen.
pub(crate) fn prelude(title: &str, header_line: &str, stichtag: &str) -> String {
    let footer = format!(
        "Exportdatum: {} · Seite #counter(page).display(\"1 / 1\", both: true)",
        typst_escape(stichtag)
    );
    PRELUDE
        .replace("@LEVELS@", &level_arrays_typst())
        .replace("@TITLE@", &typst_string_escape(title))
        .replace("@HEADER@", &typst_escape(header_line))
        .replace("@FOOTER@", &footer)
}

/// Noten-Chip als Typst-Code: `#chip("2,0", 0)` bzw. `#chip("2,0", none)` ohne Farbskala;
/// keine Note → `#ndash`.
pub(crate) fn chip_call(scheme: &GradingScheme, value: Option<f64>, color_grades: bool) -> String {
    let Some(v) = value else {
        return "#ndash".to_string();
    };
    let label = fmt_scheme_value(scheme.kind, Some(v));
    let level = if color_grades {
        color_level(scheme.kind, scheme.min_value, scheme.max_value, Some(v))
            .map(|l| l.to_string())
            .unwrap_or_else(|| "none".to_string())
    } else {
        "none".to_string()
    };
    format!("#chip(\"{}\", {level})", typst_string_escape(&label))
}

/// Effektive Klassenfarbe (Override ?? Fachfarbe) als Typst-Farb-Expression.
pub(crate) fn effective_color_expr(class_color: &Option<String>, subject_color: &str) -> String {
    hex_rgb_expr(class_color.as_deref().unwrap_or(subject_color))
}

/// Schüler-Namenszelle (optional mit Kommentar-Zeile darunter, nur bei show_comments).
fn student_name_cell(name: &str, comment: &Option<String>, view: &ExportView) -> String {
    let mut inner = format!("#text(weight: \"bold\")[{}]", typst_escape(name));
    if view.show_comments
        && let Some(c) = comment
        && !c.is_empty()
    {
        inner.push_str(&format!(
            "#linebreak()#text(size: 8pt, fill: c-muted)[{}]",
            typst_escape(c)
        ));
    }
    format!("table.cell[{inner}]")
}

/// "Archiviert"-Badge als Typst-Code, leer wenn nicht archiviert.
pub(crate) fn archived_badge(archived: bool) -> &'static str {
    if archived { "#badge-archived " } else { "" }
}

/// Kleiner dezenterner Text unter einer Zelle (z. B. Punktesumme oder Kommentar).
pub(crate) fn sub_line(text: &str) -> String {
    format!("#linebreak()#text(size: 7pt, fill: c-muted)[{}]", typst_escape(text))
}

// ---------- Klassen-Score ----------

fn build_class_typst(ov: &ClassScoreOverview, view: &ExportView) -> String {
    let scheme = &ov.scheme;
    let color = effective_color_expr(&ov.class_color, &ov.subject_color);
    let mut s = prelude(
        &format!(
            "ClassMate — Score · Klasse {} — {}",
            ov.class_name, ov.subject_name
        ),
        &format!("Score · Klasse {} · Exportdatum: {}", ov.class_name, view.stichtag),
        &view.stichtag,
    );

    // Kopf: Klasse + Fach (mit Farbpunkt), Schülerzahl, Halbjahr (falls aktiv), Exportdatum.
    s.push_str(&format!(
        "= #dot({color}) Klasse {} — {}\n",
        typst_escape(&ov.class_name),
        typst_escape(&ov.subject_name)
    ));
    let badge = archived_badge(ov.archived);
    // Halbjahres-Kennzeichnung nur bei aktivierter Funktion (term_label = None sonst).
    let term_part = view
        .term_label
        .map(|l| format!("{l} · "))
        .unwrap_or_default();
    s.push_str(&format!(
        "#text(size: 9pt, fill: c-muted)[{badge}{} Schüler · {term_part}Exportdatum: {}]\n",
        ov.students.len(),
        typst_escape(&view.stichtag)
    ));

    let has_any_grades = ov.students.iter().any(|s| s.overall_average.is_some());

    // Notenliste: Schüler als Zeilen, voraussichtliche Endnote.
    s.push_str("== Notenliste\n");
    s.push_str("#text(size: 8pt, fill: c-muted)[— voraussichtliche Endnote (gewichteter Schnitt der Noten des Schülers)]\n");
    if ov.students.is_empty() {
        s.push_str("#text(size: 9pt, fill: c-muted)[In dieser Klasse sind keine Schüler angelegt.]\n");
    } else {
        s.push_str("#table(\n  columns: (1fr, 16%),\n  table.header(hcell([Schüler]), hcell-c([Endnote #linebreak() #text(size: 7pt, fill: c-muted)[vorauss.]])),\n");
        for student in &ov.students {
            let name = format!("{}, {}", student.last_name, student.first_name);
            s.push_str(&format!(
                "  {},\n  table.cell(align: center)[{}],\n",
                student_name_cell(&name, &student.comment, view),
                chip_call(scheme, student.overall_average, view.color_grades)
            ));
        }
        s.push_str(")\n");
    }

    if !has_any_grades {
        s.push_str(&format!(
            "#box(inset: 10pt, width: 100%, stroke: (paint: c-cellline, thickness: 0.5pt, dash: \"dashed\"), radius: 4pt, align: center)[#text(size: 9pt, fill: c-muted)[Für die Klasse {} sind noch keine Noten erfasst.]]\n",
            typst_escape(&ov.class_name)
        ));
    }

    build_class_matrix(ov, view, &mut s);
    s
}

fn build_class_matrix(ov: &ClassScoreOverview, view: &ExportView, s: &mut String) {
    let scheme = &ov.scheme;
    let meta = format!(
        "{} {}{}",
        ov.columns.len(),
        if ov.columns.len() == 1 { "Leistung" } else { "Leistungen" },
        if ov.individual_grades.is_empty() {
            String::new()
        } else {
            format!(
                " · {} {}",
                ov.individual_grades.len(),
                if ov.individual_grades.len() == 1 { "Einzelnote" } else { "Einzelnoten" }
            )
        }
    );
    s.push_str(&format!(
        "== Notenmatrix — {}\n#text(size: 8pt, fill: c-muted)[{}]\n",
        typst_escape(&ov.subject_name),
        typst_escape(&meta)
    ));

    if ov.columns.is_empty() {
        s.push_str("#text(size: 9pt, fill: c-muted)[Keine Leistungen in dieser Klasse angelegt.]\n");
    } else {
        // Matrix: Spalten = Leistungen, Zeilen = Schüler; Kopfzeile wiederholt sich je Seite.
        let mut cols = String::from("  columns: (18%");
        for _ in &ov.columns {
            cols.push_str(", 1fr");
        }
        cols.push_str(", 12%),\n");
        s.push_str(&format!("#table(\n{cols}  table.header(hcell([Schüler])"));
        for col in &ov.columns {
            let mut head = format!(
                "#text(size: 7pt)[{}]{}",
                typst_escape(&fmt_date_de(&col.date)),
                sub_line(&format!(
                    "{}{}",
                    col.kind,
                    col.title
                        .as_deref()
                        .map(|t| format!(" — {t}"))
                        .unwrap_or_default()
                ))
            );
            if col.input_mode == InputMode::Direct {
                head.push_str(" #badge-direct");
            }
            head.push_str(&sub_line(&format!("Gew. {}", fmt_weighting(col.weighting))));
            s.push_str(&format!(", hcell-c([{head}])"));
        }
        s.push_str(", hcell-c([Endnote #linebreak() #text(size: 7pt, fill: c-muted)[vorauss.]])),\n");
        for (i, student) in ov.students.iter().enumerate() {
            let row = &ov.matrix[i];
            let name = format!("{}, {}", student.last_name, student.first_name);
            let mut cells = vec![student_name_cell(&name, &student.comment, view)];
            for (k, cell) in row.iter().enumerate() {
                let col = &ov.columns[k];
                let mut content = match cell {
                    None => "#ndash".to_string(),
                    Some(cell) => match cell.value {
                        None => "#ndash".to_string(),
                        Some(v) => chip_call(scheme, Some(v), view.color_grades),
                    },
                };
                if let Some(cell) = cell
                    && let (Some(sum), Some(denom)) = (cell.sum_points, col.points_denominator)
                    && sum.is_finite()
                    && denom.is_finite()
                    && denom > 0.0
                {
                    content.push_str(&sub_line(&format!(
                        "{} / {}",
                        fmt_num_de(sum, 4),
                        fmt_num_de(denom, 4)
                    )));
                }
                if let Some(cell) = cell
                    && view.show_comments
                    && let Some(note) = &cell.note
                    && !note.is_empty()
                {
                    content.push_str(&sub_line(note));
                }
                cells.push(format!("table.cell(align: center)[{content}]"));
            }
            cells.push(format!(
                "table.cell(align: center)[{}]",
                chip_call(scheme, student.overall_average, view.color_grades)
            ));
            s.push_str(&format!("  {},\n", cells.join(", ")));
        }
        s.push_str(")\n");
    }

    // Einzelnoten der Klasse.
    if !ov.individual_grades.is_empty() {
        let comment_col = if view.show_comments { ", 1fr" } else { "" };
        s.push_str(&format!(
            "=== Einzelnoten\n#table(\n  columns: (1fr, 12%, 12%, 10%{comment_col}, 12%),\n  table.header(hcell([Schüler]), hcell([Datum]), hcell([Typ]), hcell-r([Note]){}, hcell-r([Gewichtung])),\n",
            if view.show_comments { ", hcell([Kommentar])" } else { "" },
        ));
        for g in &ov.individual_grades {
            let name = format!("{}, {}", g.last_name, g.first_name);
            let mut cells = vec![
                format!("table.cell([{}])", typst_escape(&name)),
                format!(
                    "table.cell[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                    typst_escape(&fmt_date_de(&g.grade.date))
                ),
                format!(
                    "table.cell([{}])",
                    typst_escape(grade_type_label(&g.grade.grade_type))
                ),
                format!(
                    "table.cell(align: right)[{}]",
                    chip_call(scheme, Some(g.grade.value), view.color_grades)
                ),
            ];
            if view.show_comments {
                let note = g.grade.note.as_deref().unwrap_or("");
                cells.push(format!(
                    "table.cell[#text(size: 8pt, fill: c-muted)[{}]]",
                    typst_escape(note)
                ));
            }
            cells.push(format!(
                "table.cell(align: right)[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                typst_escape(&fmt_weighting_pct(g.grade.weighting, g.weight_percent))
            ));
            s.push_str(&format!("  {},\n", cells.join(", ")));
        }
        s.push_str(")\n");
    }
}

// ---------- Schüler-Score ----------

fn build_student_typst(ov: &StudentScoreOverview, view: &ExportView) -> String {
    let color = effective_color_expr(&ov.class_color, &ov.subject_color);
    let mut s = prelude(
        &format!(
            "ClassMate — Score · {}, {} · {} — {}",
            ov.last_name, ov.first_name, ov.class_name, ov.subject_name
        ),
        &format!(
            "Score · {}, {} · Klasse {} · Exportdatum: {}",
            ov.last_name, ov.first_name, ov.class_name, view.stichtag
        ),
        &view.stichtag,
    );

    s.push_str(&format!(
        "= {}, {}\n",
        typst_escape(&ov.last_name),
        typst_escape(&ov.first_name)
    ));
    // Halbjahres-Kennzeichnung nur bei aktivierter Funktion (term_label = None sonst).
    let term_part = view
        .term_label
        .map(|l| format!("{l} · "))
        .unwrap_or_default();
    s.push_str(&format!(
        "#text(size: 9pt, fill: c-muted)[#dot({color}) Klasse {} — {}{} · {term_part}Exportdatum: {}]\n",
        typst_escape(&ov.class_name),
        typst_escape(&ov.subject_name),
        if ov.archived { " #badge-archived" } else { "" },
        typst_escape(&view.stichtag)
    ));

    // Schüler-Kommentar als eigene Box (nur bei aktivem Toggle, wie die Ansicht).
    if view.show_comments
        && let Some(c) = &ov.student_comment
        && !c.is_empty()
    {
        s.push_str("== Kommentar\n");
        s.push_str(&format!(
            "#box(inset: 8pt, width: 100%, stroke: 0.5pt + c-cellline, radius: 4pt)[#text(size: 9pt)[{}]]\n",
            typst_escape_lines(c)
        ));
    }

    if ov.average.is_none() {
        s.push_str(&format!(
            "#box(inset: 10pt, width: 100%, stroke: (paint: c-cellline, thickness: 0.5pt, dash: \"dashed\"), radius: 4pt, align: center)[#text(size: 9pt, fill: c-muted)[Für {} {} sind noch keine Noten erfasst.]]\n",
            typst_escape(&ov.first_name),
            typst_escape(&ov.last_name)
        ));
    }

    build_student_detail(ov, view, &mut s);
    s
}

/// Wie chip_call, aber als große Kachel-Variante.
fn chip_call_big(scheme: &GradingScheme, value: Option<f64>, color_grades: bool) -> String {
    let Some(v) = value else {
        return "#text(size: 20pt, fill: c-muted)[–]".to_string();
    };
    let label = fmt_scheme_value(scheme.kind, Some(v));
    let level = if color_grades {
        color_level(scheme.kind, scheme.min_value, scheme.max_value, Some(v))
            .map(|l| l.to_string())
            .unwrap_or_else(|| "none".to_string())
    } else {
        "none".to_string()
    };
    format!("#chip-big(\"{}\", {level})", typst_string_escape(&label))
}

fn build_student_detail(ov: &StudentScoreOverview, view: &ExportView, s: &mut String) {
    let scheme = &ov.scheme;
    s.push_str("== Übersicht\n");
    s.push_str(&format!(
        "#text(size: 9pt, fill: c-muted)[Voraussichtliche Endnote:  {}]\n",
        chip_call_big(scheme, ov.average, view.color_grades)
    ));

    // Leistungen
    s.push_str("=== Leistungen\n");
    if ov.exams.is_empty() {
        s.push_str("#text(size: 9pt, fill: c-muted)[Keine Leistungen in dieser Klasse angelegt.]\n");
    } else {
        let comment_col = if view.show_comments { ", 1fr" } else { "" };
        s.push_str(&format!(
            "#table(\n  columns: (11%, 1fr, 14%, 10%, 9%{comment_col}, 12%),\n  table.header(hcell([Datum]), hcell([Leistung]), hcell-r([Punkte]), hcell-r([Prozent]), hcell-r([Note]){}, hcell-r([Gewichtung])),\n",
            if view.show_comments { ", hcell-r([Kommentar])" } else { "" },
        ));
        for exam in &ov.exams {
            let leistung = format!(
                "{}{}",
                exam.kind,
                exam.title
                    .as_deref()
                    .map(|t| format!(" — {t}"))
                    .unwrap_or_default()
            );
            let leistung = if exam.input_mode == InputMode::Direct {
                format!("{leistung} #badge-direct")
            } else {
                leistung
            };
            // Punkte + Aufgaben-Breakdown als zweite Zeile.
            let mut points_cell = exam_points_label(exam)
                .map(|l| format!("#text(size: 9pt, features: (\"tnum\",))[{}]", typst_escape(&l)))
                .unwrap_or_else(|| "#ndash".to_string());
            if !exam.tasks.is_empty() {
                let breakdown = exam
                    .tasks
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let p = exam.points.get(i).copied().flatten();
                        format!(
                            "Aufgabe {}: {} / {}",
                            t.nr,
                            p.map(|v| fmt_num_de(v, 4)).unwrap_or_else(|| "–".to_string()),
                            fmt_num_de(t.max_points, 4)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                points_cell.push_str(&sub_line(&breakdown));
            }
            let mut cells = vec![
                format!(
                    "table.cell[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                    typst_escape(&fmt_date_de(&exam.date))
                ),
                format!("table.cell([{}])", typst_escape(&leistung)),
                format!("table.cell(align: right)[{points_cell}]"),
                format!("table.cell(align: right)[{}]", percent_cell(exam.percent)),
                format!(
                    "table.cell(align: right)[{}]",
                    chip_call(scheme, exam.value, view.color_grades)
                ),
            ];
            if view.show_comments {
                let note = exam.note.as_deref().unwrap_or("");
                cells.push(format!(
                    "table.cell(align: right)[#text(size: 8pt, fill: c-muted)[{}]]",
                    typst_escape(note)
                ));
            }
            cells.push(format!(
                "table.cell(align: right)[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                typst_escape(&fmt_weighting_pct(exam.weighting, exam.weight_percent))
            ));
            s.push_str(&format!("  {},\n", cells.join(", ")));
        }
        s.push_str(")\n");
    }

    // Einzelnoten
    s.push_str("=== Einzelnoten\n");
    if ov.individual_grades.is_empty() {
        s.push_str("#text(size: 9pt, fill: c-muted)[Keine Einzelnoten erfasst.]\n");
    } else {
        let comment_col = if view.show_comments { ", 1fr" } else { "" };
        s.push_str(&format!(
            "#table(\n  columns: (12%, 14%{comment_col}, 10%, 12%),\n  table.header(hcell([Datum]), hcell([Typ]){}, hcell-r([Note]), hcell-r([Gewichtung])),\n",
            if view.show_comments { ", hcell([Kommentar])" } else { "" },
        ));
        for g in &ov.individual_grades {
            let mut cells = vec![
                format!(
                    "table.cell[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                    typst_escape(&fmt_date_de(&g.grade.date))
                ),
                format!(
                    "table.cell([{}])",
                    typst_escape(grade_type_label(&g.grade.grade_type))
                ),
            ];
            if view.show_comments {
                let note = g.grade.note.as_deref().unwrap_or("");
                cells.push(format!(
                    "table.cell[#text(size: 8pt, fill: c-muted)[{}]]",
                    typst_escape(note)
                ));
            }
            cells.push(format!(
                "table.cell(align: right)[{}]",
                chip_call(scheme, Some(g.grade.value), view.color_grades)
            ));
            cells.push(format!(
                "table.cell(align: right)[#text(size: 9pt, features: (\"tnum\",))[{}]]",
                typst_escape(&fmt_weighting_pct(g.grade.weighting, g.weight_percent))
            ));
            s.push_str(&format!("  {},\n", cells.join(", ")));
        }
        s.push_str(")\n");
    }

    if ov.average.is_none() {
        s.push_str(&format!(
            "#text(size: 8pt, fill: c-muted)[Für {} sind noch keine Noten erfasst.]\n",
            typst_escape(&ov.first_name)
        ));
    }
}

/// Prozent-Zelle („83,3 %“) oder „–“.
fn percent_cell(p: Option<f64>) -> String {
    let label = fmt_percent(p);
    if p.is_some() {
        format!("#text(size: 9pt, features: (\"tnum\",))[{}]", typst_escape(&label))
    } else {
        "#ndash".to_string()
    }
}

/// `examPointsLabel` der Schüler-Score-Seite: „40 / 40“ bei vollständiger Erfassung,
/// sonst „–“ bzw. nur die Summe.
fn exam_points_label(exam: &super::StudentScoreExam) -> Option<String> {
    if exam.tasks.is_empty() || exam.sum_points.is_none() {
        return None;
    }
    let sum = exam.sum_points.unwrap();
    let denom = match exam.max_points {
        Some(mp) if mp.is_finite() && mp > 0.0 => Some(mp),
        _ => {
            let s: f64 = exam.tasks.iter().map(|t| t.max_points).sum();
            if s.is_finite() && s > 0.0 {
                Some(s)
            } else {
                None
            }
        }
    };
    Some(match denom {
        Some(d) => format!("{} / {}", fmt_num_de(sum, 4), fmt_num_de(d, 4)),
        None => fmt_num_de(sum, 4),
    })
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tests::seeded_points_conn;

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
            stichtag: fmt_date_de("2026-11-29"),
            term_label: None,
        }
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

    #[test]
    fn compile_produces_nonempty_pdf_without_warnings() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(true, true), None).unwrap();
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
    fn export_class_pdf_content_and_structure() {
        let conn = seeded_two_students_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(true, true), None).unwrap();
        // DTO-Ebene (Typst-Eingabedaten): Kopf, Fach, Exportdatum, Schüler, Noten.
        assert!(src.contains("Klasse 10a"), "Klasse fehlt");
        assert!(src.contains("Mathe"), "Fach fehlt");
        assert!(src.contains("Notenliste"));
        assert!(src.contains("Notenmatrix"));
        assert!(src.contains("Lovelace, Ada"));
        assert!(src.contains("Turing, Alan"));
        // Kopf wie im Schüler-Template: Klasse + Fach ohne Klammern, kein „Score“-Kicker,
        // keine Schema-Zeile; überall „Exportdatum“ statt „Stichtag“, ohne App-Namen im Fuß.
        assert!(src.contains("= #dot("), "Überschrift ohne Klammern fehlt");
        assert!(!src.contains("= [#dot("), "Klammern um die Überschrift noch da");
        assert!(!src.contains("Score · Klassenliste"), "„Score“-Kicker noch da");
        assert!(!src.contains("Schema „"), "Schema-Zeile noch da");
        assert!(!src.contains("Stichtag"), "„Stichtag“ noch im Template");
        assert!(src.contains("Exportdatum: 29.11.2026"), "Exportdatum fehlt");
        assert!(!src.contains("ClassMate ·"), "App-Name im Footer noch da");
        // Farbskala an: Note 1,0 (Ada) ist Stufe 0, Note 4,25 (Alan) ist Stufe 3.
        assert!(src.contains("#chip(\"1,0\", 0)"), "g0-Chip fehlt: {src}");
        assert!(src.contains("#chip(\"4,25\", 3)"), "g3-Chip fehlt");
        // Punktesumme in der Matrix: 40 / 40 bzw. 15 / 40.
        assert!(src.contains("40 \\/ 40"));
        assert!(src.contains("15 \\/ 40"));
        // Einzelnote mit Kommentar (Kommentare an).
        assert!(src.contains("Einzelnoten"));
        assert!(src.contains("Einzelnoten\\-Kommentar"));
        // Tabellenkopf wiederholt sich je Seite.
        assert!(src.contains("table.header("));
        // PDF schreiben + Magic Bytes.
        let (path, pdf) = export_to_temp(&conn, "class", 1, true, true);
        assert!(path.ends_with("score-test.pdf"), "Pfad: {path}");
        assert!(pdf.starts_with(b"%PDF-") && !pdf.is_empty());
    }

    #[test]
    fn export_class_hides_comments_and_colors_when_disabled() {
        let conn = seeded_two_students_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(false, false), None).unwrap();
        assert!(!src.contains("Einzelnoten\\-Kommentar"));
        // Neutrale Darstellung: Stufe none statt 0/3.
        assert!(src.contains("#chip(\"1,0\", none)"));
        assert!(!src.contains("#chip(\"1,0\", 0)"));
        // Struktur bleibt: Tabellen und Namen drin.
        assert!(src.contains("Notenliste") && src.contains("Lovelace, Ada"));
        let (_path, pdf) = export_to_temp(&conn, "class", 1, false, false);
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn export_student_pdf_content_with_task_breakdown() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_typst_source(&conn, "student", 1, &view(true, true), None).unwrap();
        assert!(src.contains("Lovelace, Ada"));
        assert!(src.contains("Klasse 10a"));
        // Kopf: Name ohne Klammern als Überschrift, kein „Score“-Kicker, keine Schema-Zeile.
        assert!(src.contains("= Lovelace, Ada"), "Überschrift ohne Klammern fehlt");
        assert!(!src.contains("= [Lovelace, Ada]"), "Klammern um den Namen noch da");
        assert!(!src.contains("[Score]"), "„Score“-Kicker noch da");
        assert!(!src.contains("Schema „"), "Schema-Zeile im Schüler-Kopf noch da");
        // Gesamtübersicht-Kachel entfernt, Endnote bleibt in „Übersicht“ erhalten.
        assert!(!src.contains("Gesamtübersicht"), "Gesamtübersicht noch da");
        assert!(src.contains("== Übersicht"), "Abschnitt „Übersicht“ fehlt");
        assert!(src.contains("Voraussichtliche Endnote:"));
        assert!(src.contains("Schüler\\-Kommentar & Co"));
        // Überall „Exportdatum“ statt „Stichtag“ (Meta-Zeile, Kopfzeile ab Seite 2, Fußzeile),
        // ohne App-Namen im Fuß.
        assert!(!src.contains("Stichtag"), "„Stichtag“ noch im Template");
        assert!(src.contains("Exportdatum: 29.11.2026"), "Exportdatum fehlt");
        assert!(!src.contains("ClassMate ·"), "App-Name im Footer noch da");
        // Aufgaben-Breakdown und Punktsumme der Klausur (25+15 von 40).
        assert!(src.contains("Aufgabe 1: 25 \\/ 25"), "Breakdown fehlt");
        assert!(src.contains("Aufgabe 2: 15 \\/ 15"));
        assert!(src.contains("40 \\/ 40"));
        assert!(src.contains("Einzelnoten\\-Kommentar"));
        // Noten-Kommentar ist typst-escaped in der Quelle (kein rohes <b> im Markup).
        assert!(src.contains("Noten\\-Kommentar \\<b\\>x\\<\\/b\\>"));
        // PDF-Grundstruktur.
        let (path, pdf) = export_to_temp(&conn, "student", 1, true, true);
        assert!(path.ends_with(".pdf"));
        assert!(pdf.starts_with(b"%PDF-") && !pdf.is_empty());

        // Unbekannter Schüler -> klarer Fehler.
        let err = export_score_pdf_impl(&conn, "/tmp/x.pdf", "student", 999, true, true, "2026-11-29", None)
            .unwrap_err();
        assert!(err.contains("999"));

        // Kommentare aus / Farben aus.
        let src2 = build_typst_source(&conn, "student", 1, &view(false, false), None).unwrap();
        assert!(!src2.contains("Schüler\\-Kommentar"));
        assert!(!src2.contains("Noten\\-Kommentar"));
        assert!(!src2.contains("Einzelnoten\\-Kommentar"));
        assert!(src2.contains("#chip-big(\"2,0\", none)") || src2.contains("none)"));
        // Werte und Struktur bleiben drin.
        assert!(src2.contains("Lovelace, Ada") && src2.contains("40 \\/ 40") && src2.contains("\"2,0\""));
        let (_p2, pdf2) = export_to_temp(&conn, "student", 1, false, false);
        assert!(pdf2.starts_with(b"%PDF-"));
    }

    #[test]
    fn export_rejects_unknown_variant_empty_path_and_bad_date() {
        let conn = seeded_rich_conn();
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "klasse", 1, true, true, "2026-11-29", None)
                .unwrap_err()
                .contains("class")
        );
        assert!(
            export_score_pdf_impl(&conn, "   ", "class", 1, true, true, "2026-11-29", None).is_err()
        );
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "class", 1, true, true, "29.11.2026", None).is_err()
        );
        assert!(
            export_score_pdf_impl(&conn, "/tmp/x.pdf", "class", 999, true, true, "2026-11-29", None).is_err()
        );
    }

    #[test]
    fn many_students_produce_multiple_pages() {
        let conn = seeded_rich_conn();
        for i in 4..80 {
            conn.execute(
                "INSERT INTO students (id, class_id, first_name, last_name) VALUES (?1, 1, ?2, ?3)",
                params![i, format!("Vor{i:02}"), format!("Nach{i:02}")],
            )
            .unwrap();
        }
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(true, true), None).unwrap();
        let (doc, warnings) = compile_doc(&src).unwrap();
        assert!(warnings.is_empty(), "Warnungen: {warnings:?}");
        assert!(doc.pages().len() > 1, "erwartet mehrseitig, got {}", doc.pages().len());
        let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }

    #[test]
    fn generated_source_compiles_for_nasty_text() {
        // Namen/Kommentare mit Typst-Sonderzeichen dürfen den Compiler nicht stolpern lassen.
        let conn = seeded_rich_conn();
        conn.execute(
            "UPDATE students SET comment = '*fett* $x$ #h [b] <l> `r` ~ - / // = \"q\" \\ äöü <b>&amp;</b>' WHERE id = 1",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE classes SET name = '10# [a] <b>' WHERE id = 1",
            [],
        )
        .unwrap();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        for variant in ["class", "student"] {
            let src = build_typst_source(&conn, variant, 1, &view(true, true), None).unwrap();
            let (doc, warnings) = compile_doc(&src).unwrap();
            assert!(warnings.is_empty(), "Warnungen bei {variant}: {warnings:?}");
            let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).unwrap();
            assert!(pdf.starts_with(b"%PDF-"));
        }
    }

    #[test]
    fn pdf_header_shows_term_label_and_filters_data_when_enabled() {
        // Seed: Klausur 2024-01-10 (HJ1 bei Grenze 01-31), Einzelnote 2024-03-01 (HJ2).
        let conn = seeded_two_students_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();

        // Deaktiviert (Default): kein Halbjahr-Label im Kopf, term-Parameter ist No-Op.
        let src = build_typst_source(&conn, "class", 1, &view(true, true), Some("hj1")).unwrap();
        assert!(!src.contains("Halbjahr 1"), "Label bei deaktivierter Funktion: {src}");
        assert!(!src.contains("Ganzjährig"));
        assert!(src.contains("2 Schüler · Exportdatum:")); // ungefiltert

        // Aktiviert, ohne Filter: „Ganzjährig“ im Kopf, alle Daten.
        crate::terms::save_term_settings(&conn, true, "01-31").unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(true, true), None).unwrap();
        assert!(src.contains("2 Schüler · Ganzjährig · Exportdatum: 29.11.2026"));
        assert!(src.contains("Einzelnoten"));

        // Aktiviert, Filter hj1: „Halbjahr 1“ im Kopf; HJ2-Einzelnote (2024-03-01) entfällt.
        let src = build_typst_source(&conn, "class", 1, &view(true, true), Some("hj1")).unwrap();
        assert!(src.contains("2 Schüler · Halbjahr 1 · Exportdatum: 29.11.2026"), "{src}");
        assert!(!src.contains("Ganzjährig"));
        assert!(!src.contains("Einzelnoten"), "HJ2-Einzelnote noch da: {src}");
        // Klausur (HJ1) bleibt in der Matrix.
        assert!(src.contains("Notenmatrix"));

        // Filter hj2: „Halbjahr 2“, Klausur-Spalte entfällt, Einzelnote bleibt.
        let src = build_typst_source(&conn, "class", 1, &view(true, true), Some("hj2")).unwrap();
        assert!(src.contains("Halbjahr 2 · Exportdatum: 29.11.2026"));
        assert!(src.contains("Einzelnoten"));
        // Keine HJ1-Leistung mehr als Spalte: Matrix ohne Klausur-Spalte (0 Leistungen).
        assert!(src.contains("0 Leistungen"), "{src}");

        // Schüler-Variante: gleiches Label im Kopf.
        let src = build_typst_source(&conn, "student", 2, &view(true, true), Some("hj2")).unwrap();
        assert!(src.contains("Halbjahr 2 · Exportdatum: 29.11.2026"), "{src}");

        // Deaktiviert nach Re-Aktivierung: wieder kein Label.
        crate::terms::save_term_settings(&conn, false, "01-31").unwrap();
        let src = build_typst_source(&conn, "class", 1, &view(true, true), Some("hj1")).unwrap();
        assert!(!src.contains("Halbjahr 1") && !src.contains("Ganzjährig"));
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
            "class",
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
