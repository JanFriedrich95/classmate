//! PDF/HTML-Export der Score-Seiten (Stufe 2) — Plan B: HTML-Datei-Export.
//!
//! **Diagnose `window.print()` (Anforderung 0, dokumentiert):**
//! - **Windows (WebView2/Chromium):** `window.print()` öffnet den Druckdialog des
//!   WebView (inkl. „Als PDF speichern“) — Microsoft bestätigt das Verhalten
//!   (WebView2Feedback#42). Dort genügt Plan A (Print-CSS + `window.print()`).
//! - **Linux (WebKitGTK via Wry):** `window.print()` ist ein **No-Op** — WebKitGTK
//!   koppelt den JS-Aufruf nicht an eine Druckoperation; der Embedder müsste host-seitig
//!   `webkit_web_view_print()`/`WebKitPrintOperation` aufrufen (WebKitGTK-API, siehe
//!   wry-PR #1317 und tauri#3066). Wry/Tauri v2 stellt das JS nicht bereit. Daher auf
//!   Linux Plan B: diese HTML-Datei exportieren und im System-Browser als PDF drucken.
//! - Das UI wählt zur Laufzeit automatisch den verfügbaren Pfad
//!   (`window.chrome.webview` existiert nur in WebView2 → Plan A, sonst Plan B,
//!   siehe `src/lib/score-export.ts`).
//!
//! **Design:**
//! - `export_score_html(target_path, variant, id, ...)` baut die Daten über DIESELBEN
//!   read-only Impls der Score-Seiten auf (`class_score_overview_impl` /
//!   `student_score_overview_impl`) — keine neuen Queries, keine Logik-Duplizierung.
//!   Beim `variant = "student"` ist `id` die Schüler-ID; die Klasse wird aus
//!   `students.class_id` aufgelöst (eindeutig).
//! - Zusätzliche Anzeige-Parameter (`show_comments`, `color_grades`, `stichtag`) spiegeln
//!   den Zustand der Ansicht, die exportiert wird (Kommentar-Toggle, Farb-Einstellung,
//!   Stichtag wie auf der Seite angezeigt) — reine View-Daten, keine neuen Queries.
//! - Ergebnis ist eine **eigenständige HTML-Datei** (Inline-CSS, UTF-8, keine externen
//!   Abhängigkeiten) im Print-Look (A4, `@page`, Farbskala als Inline-CSS-Stufen `g0..g5`,
//!   gespiegelt zu `SCORE_COLOR_LEVELS` in `src/lib/score-color.ts`). Der Nutzer druckt
//!   sie im Standard-Browser als PDF (Frontend öffnet sie über tauri-plugin-opener).
//! - Keine neuen Rust-Dependencies (kein printpdf/wkhtmltopdf — bewusst nicht).

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tauri::State;

use super::{
    ClassScoreOverview, GradingScheme, StudentScoreOverview, class_score_overview_impl, lock_conn,
    student_score_overview_impl, to_err, valid_date,
};
use crate::grading::{InputMode, SchemeKind};
use crate::state::AppState;

/// Ergebnis von `export_score_html`: der tatsächlich geschriebene Pfad (ggf. um `.html` ergänzt).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoreHtmlExportResult {
    pub path: String,
}

/// Ansichtszustand, der in den Export gespiegelt wird (siehe Modul-Doku).
struct ExportView {
    show_comments: bool,
    color_grades: bool,
    /// Stichtag als TT.MM.JJJJ (aus dem validierten ISO-Datum des Frontends).
    stichtag: String,
}

/// Exportiert die Score-Seite als eigenständige HTML-Datei an `target_path`.
/// `variant`: "class" (id = Klassen-ID) oder "student" (id = Schüler-ID, Klasse via students.class_id).
#[tauri::command]
pub fn export_score_html(
    state: State<'_, AppState>,
    target_path: String,
    variant: String,
    id: i64,
    show_comments: bool,
    color_grades: bool,
    stichtag: String,
) -> Result<ScoreHtmlExportResult, String> {
    let conn = lock_conn(&state)?;
    export_score_html_impl(
        &conn,
        &target_path,
        &variant,
        id,
        show_comments,
        color_grades,
        &stichtag,
    )
}

pub(crate) fn export_score_html_impl(
    conn: &Connection,
    target_path: &str,
    variant: &str,
    id: i64,
    show_comments: bool,
    color_grades: bool,
    stichtag: &str,
) -> Result<ScoreHtmlExportResult, String> {
    if target_path.trim().is_empty() {
        return Err("Zielpfad darf nicht leer sein.".to_string());
    }
    let stichtag = valid_date(stichtag, "Stichtag")?;
    let view = ExportView {
        show_comments,
        color_grades,
        stichtag: fmt_date_de(&stichtag),
    };
    let html = match variant {
        "class" => render_class_html(&class_score_overview_impl(conn, id)?, &view),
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
            render_student_html(&student_score_overview_impl(conn, class_id, id)?, &view)
        }
        other => {
            return Err(format!(
                "Unbekannte Export-Variante „{other}“ (erwartet: „class“ oder „student“)."
            ));
        }
    };
    let path = write_html_file(target_path, &html)?;
    Ok(ScoreHtmlExportResult { path })
}

/// Schreibt die HTML-Datei (UTF-8) und liefert den finalen Pfad. Fehlende `.html`-Endung
/// wird ergänzt; fehlende Zielverzeichnisse werden angelegt (wie export_csv).
fn write_html_file(target_path: &str, html: &str) -> Result<String, String> {
    let mut path = PathBuf::from(target_path.trim());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    if ext.as_deref() != Some("html") {
        path.set_extension("html");
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Zielverzeichnis nicht anlegbar: {e}"))?;
    }
    std::fs::write(&path, html.as_bytes())
        .map_err(|e| format!("Zieldatei nicht schreibbar: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

// ---------- Format-Helfer (Presentation only — gespiegelt zu grading-model.ts /
// weighting-model.ts / score-color.ts im Frontend; Anzeige, keine Fachlogik) ----------

/// HTML-Escaping für Text und Attributwerte (& < > " ').
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `toFixed(prec)`-Äquivalent (JS rundet bei exaktem Tie „half up“, hier für n >= 0 identisch;
/// die Anzeige-Werte sind nicht-negativ) als Dezimalstring mit Punkt.
fn to_fixed(n: f64, prec: usize) -> String {
    if !n.is_finite() {
        return format!("{n}");
    }
    let factor = 10f64.powi(prec as i32);
    let rounded = ((n * factor) + 0.5).floor() / factor;
    format!("{rounded:.prec$}")
}

/// `formatNumDe` (grading-model.ts): Dezimalkomma, ohne überflüssige Nullen.
fn fmt_num_de(n: f64, max_decimals: usize) -> String {
    let mut s = to_fixed(n, max_decimals).replace('.', ",");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with(',') {
        s.pop();
    }
    s
}

/// `formatSchemeValue` (grading-model.ts): grade → mind. eine, max. zwei Nachkommastellen;
/// points → bis zwei; `None` → „–“.
fn fmt_scheme_value(kind: SchemeKind, value: Option<f64>) -> String {
    match value {
        None => "–".to_string(),
        Some(v) if kind == SchemeKind::Points => fmt_num_de(v, 2),
        Some(v) => {
            let mut s = to_fixed(v, 2).replace('.', ",");
            if s.ends_with('0') {
                s.pop(); // JS: .replace(/0$/, "") — genau ein trailing zero wird entfernt
            }
            s
        }
    }
}

/// `formatWeighting` (weighting-model.ts): JS-Number-String mit Dezimalkomma.
fn fmt_weighting(w: f64) -> String {
    format!("{w}").replace('.', ",")
}

/// `formatWeightingWithPercent` (weighting-model.ts): „2 (50 %)“; percent None → nur die Zahl.
fn fmt_weighting_pct(w: f64, percent: Option<f64>) -> String {
    let base = fmt_weighting(w);
    match percent {
        Some(p) if p.is_finite() => format!("{base} ({} %)", (p * 100.0).round()),
        _ => base,
    }
}

/// `formatPercent` der Schüler-Score-Seite: „83,3 %“ bzw. „–“.
fn fmt_percent(p: Option<f64>) -> String {
    match p {
        Some(v) if v.is_finite() => format!("{} %", fmt_num_de(v, 1)),
        _ => "–".to_string(),
    }
}

/// ISO-Datum JJJJ-MM-TT als TT.MM.JJJJ (Frontend-Logik formatDate).
fn fmt_date_de(iso: &str) -> String {
    let mut parts = iso.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d)) => format!("{d}.{m}.{y}"),
        _ => iso.to_string(),
    }
}

/// `schemeScaleLabel` (grading-model.ts).
fn scheme_scale_label(scheme: &GradingScheme) -> String {
    format!(
        "{} bis {}, Schritt {}",
        fmt_num_de(scheme.min_value, 4),
        fmt_num_de(scheme.max_value, 4),
        fmt_num_de(scheme.step, 4)
    )
}

const GRADE_TYPE_LABELS: &[(&str, &str)] = &[
    ("muendlich", "Mündlich"),
    ("heft", "Heft"),
    ("sonstige", "Sonstige"),
];

fn grade_type_label(t: &str) -> &str {
    GRADE_TYPE_LABELS
        .iter()
        .find(|(k, _)| *k == t)
        .map(|(_, l)| *l)
        .unwrap_or(t)
}

// ---------- Farbskala (gespiegelt zu score-color.ts — nur Anzeige) ----------

const SCORE_COLOR_LEVEL_COUNT: usize = 6;
const EPS: f64 = 1e-9;

/// `scoreQualityPercent` (score-color.ts): Qualitätsposition 0..100 innerhalb der Skala.
fn quality_percent(kind: SchemeKind, min: f64, max: f64, value: f64) -> Option<f64> {
    if !value.is_finite() || !min.is_finite() || !max.is_finite() || max <= min {
        return None;
    }
    if value < min - EPS || value > max + EPS {
        return None;
    }
    let clamped = value.clamp(min, max);
    let span = max - min;
    let ratio = if kind == SchemeKind::Points {
        (clamped - min) / span
    } else {
        (max - clamped) / span
    };
    Some(ratio * 100.0)
}

/// `scoreColorLevel` (score-color.ts): Index der Farbstufe 0..5 (0 = beste), None ohne Färbung.
fn color_level(kind: SchemeKind, min: f64, max: f64, value: Option<f64>) -> Option<usize> {
    let q = quality_percent(kind, min, max, value?)?;
    for i in 0..SCORE_COLOR_LEVEL_COUNT {
        let min_quality = (100.0 / SCORE_COLOR_LEVEL_COUNT as f64) * (SCORE_COLOR_LEVEL_COUNT - 1 - i) as f64;
        if q >= min_quality - EPS {
            return Some(i);
        }
    }
    Some(SCORE_COLOR_LEVEL_COUNT - 1)
}

/// CSS-Klasse der Farbstufe („ g0“…„ g5“), leer wenn nicht gefärbt werden soll
/// (color_grades aus, keine Note, Wert außerhalb der Skala).
fn level_class(scheme: &GradingScheme, value: Option<f64>, color_grades: bool) -> String {
    if !color_grades {
        return String::new();
    }
    match color_level(scheme.kind, scheme.min_value, scheme.max_value, value) {
        Some(l) => format!(" g{l}"),
        None => String::new(),
    }
}

/// Noten-Chip: `<span class="lv …">Wert</span>`; None → „–“ in dezenter Textfarbe.
fn grade_chip(scheme: &GradingScheme, value: Option<f64>, color_grades: bool, extra: &str) -> String {
    let label = fmt_scheme_value(scheme.kind, value);
    let level = level_class(scheme, value, color_grades);
    let cls = match value {
        Some(_) => format!("lv{level}{extra}"),
        None => format!("lv muted{extra}"),
    };
    format!("<span class=\"{cls}\">{}</span>", esc(&label))
}

// ---------- HTML-Template ----------

/// Eigenständiges Print-Stylesheet (hell, A4). Farbstufen g0..g5 entsprechen den
/// Tailwind-Klassen in SCORE_COLOR_LEVELS (500er-Hintergrund mit Alpha + 700er-Text).
const EXPORT_CSS: &str = r#"
:root { color-scheme: light; }
* { box-sizing: border-box; }
html { font-size: 13px; }
body { margin: 0; background: #fff; color: #171717; line-height: 1.45;
  font-family: Inter, ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif; }
@page { size: A4; margin: 16mm 14mm; }
* { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
.doc-header { margin: 0 0 16px; }
.kicker { margin: 0 0 2px; font-size: 11px; font-weight: 500; color: #737373; }
h1 { margin: 0; font-size: 23px; font-weight: 600; letter-spacing: -0.01em; }
.meta { margin: 4px 0 0; font-size: 12px; color: #737373; }
.badge { display: inline-block; margin-right: 4px; padding: 0 6px; border: 1px solid #f59e0b;
  border-radius: 6px; background: rgba(245,158,11,.12); color: #b45309; font-size: 11px; font-weight: 500; }
section.block { margin: 0 0 16px; }
h2 { margin: 0 0 8px; font-size: 13px; font-weight: 600; break-after: avoid; }
h2 .sub { font-weight: 400; color: #737373; }
h3 { margin: 12px 0 6px; font-size: 10px; font-weight: 500; letter-spacing: .05em;
  text-transform: uppercase; color: #737373; break-after: avoid; }
.table-wrap { border: 1px solid #d4d4d4; border-radius: 8px; overflow: hidden; }
table { width: 100%; border-collapse: collapse; table-layout: fixed; }
th, td { border-bottom: 1px solid #e5e5e5; padding: 3px 6px; font-size: 12px; text-align: left; vertical-align: top; }
th:not(:last-child), td:not(:last-child) { border-right: 1px solid #eee; }
thead { display: table-header-group; }
thead th { background: #f5f5f5; font-size: 10px; color: #525252; }
tbody tr:last-child td, tbody tr:last-child th { border-bottom: none; }
tr { break-inside: avoid; }
td.num, th.num { text-align: right; font-variant-numeric: tabular-nums; }
td.center, th.center { text-align: center; }
.muted { color: #737373; }
.small { font-size: 10px; }
.nowrap { white-space: nowrap; }
.lv { display: inline-block; min-width: 2.2rem; padding: 1px 6px; border-radius: 6px;
  font-weight: 600; font-variant-numeric: tabular-nums; text-align: center; background: transparent; }
.lv.muted { color: #737373; font-weight: 400; }
.lv.overall { background: #f5f5f5; }
.lv.big { font-size: 22px; padding: 2px 10px; }
.lv.cell { font-size: 12px; font-weight: 500; min-width: 0; padding: 0 4px; }
.g0 { background: rgba(34,197,94,.12); color: #15803d; }
.g1 { background: rgba(132,204,22,.14); color: #4d7c0f; }
.g2 { background: rgba(234,179,8,.16); color: #a16207; }
.g3 { background: rgba(245,158,11,.16); color: #b45309; }
.g4 { background: rgba(249,115,22,.16); color: #c2410c; }
.g5 { background: rgba(239,68,68,.12); color: #b91c1c; }
.note-line { display: block; margin-top: 1px; font-size: 10px; color: #737373;
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; }
.card { border: 1px solid #d4d4d4; border-radius: 8px; padding: 8px 10px; break-inside: avoid; }
.card .name { margin: 0; font-size: 12px; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.card .label { margin: 2px 0 0; font-size: 10px; color: #737373; }
.subject { border: 1px solid #d4d4d4; border-radius: 8px; margin: 0 0 16px; overflow: hidden; }
.subject-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between;
  gap: 4px 10px; padding: 6px 10px; border-bottom: 1px solid #e5e5e5; break-after: avoid; }
.subject-head h2 { margin: 0; }
.subject-head .meta { margin: 0; }
.subject-endnote { display: flex; align-items: baseline; gap: 6px; }
.subject-body { padding: 10px; display: flex; flex-direction: column; gap: 12px; }
.hint { margin: 0 0 16px; padding: 18px 12px; border: 1px dashed #d4d4d4; border-radius: 8px;
  text-align: center; font-size: 12px; color: #737373; }
.comment-box { margin: 0 0 16px; padding: 8px 12px; border: 1px solid #d4d4d4; border-radius: 8px; }
.comment-box h2 { margin-bottom: 4px; }
.comment-box p { margin: 0; font-size: 12px; white-space: pre-wrap; }
.doc-footer { margin-top: 20px; padding-top: 6px; border-top: 1px solid #e5e5e5;
  display: flex; justify-content: space-between; font-size: 10px; color: #737373; }
.direct-badge { margin-left: 2px; padding: 0 3px; border: 1px solid #d4d4d4; border-radius: 4px;
  font-size: 9px; color: #737373; }
/* Farbpunkt der effektiven Klassenfarbe (Override ?? Fachfarbe) im Kopf — als Punkt,
   nicht als Fläche, damit der Kontrast unabhängig vom Druckmodus kontrolliert bleibt. */
.dot { display: inline-block; width: 10px; height: 10px; border-radius: 50%;
  margin-right: 6px; border: 1px solid rgba(0,0,0,0.25); vertical-align: baseline; }
"#;

fn html_document(title: &str, body: &str, stichtag: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"de\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>{EXPORT_CSS}</style>\n</head>\n<body>\n{body}\n\
         <footer class=\"doc-footer\"><span>Erstellt mit ClassMate</span><span>Stichtag: {}</span></footer>\n\
         </body>\n</html>\n",
        esc(title),
        esc(stichtag)
    )
}

fn archived_badge(archived: bool) -> String {
    if archived {
        "<span class=\"badge\">Archiviert</span>".to_string()
    } else {
        String::new()
    }
}

fn schema_meta(scheme: &GradingScheme) -> String {
    format!(
        "Schema „{}“ ({})",
        esc(&scheme.name),
        esc(&scheme_scale_label(scheme))
    )
}

/// Kommentar-Zeile (Noten- oder Schüler-Kommentar), nur wenn show_comments und vorhanden.
fn comment_line(note: &Option<String>, view: &ExportView) -> String {
    match (view.show_comments, note) {
        (true, Some(n)) if !n.is_empty() => {
            format!("<span class=\"note-line\" title=\"{}\">{}</span>", esc(n), esc(n))
        }
        _ => String::new(),
    }
}

/// Kopf einer Fach-Sektion (Name + rechtsUNTER Meta bzw. Endnote).
fn subject_head(subject_name: &str, meta: &str) -> String {
    format!(
        "<div class=\"subject-head\"><h2>{}</h2><p class=\"meta\">{meta}</p></div>",
        esc(subject_name)
    )
}

/// Effektive Klassenfarbe (Override ?? Fachfarbe, gespiegelt zu effectiveClassColor im
/// Frontend) als Farbpunkt für den Dokumentkopf.
fn class_color_dot(class_color: &Option<String>, subject_color: &str) -> String {
    let color = class_color.as_deref().unwrap_or(subject_color);
    format!("<span class=\"dot\" style=\"background-color:{}\"></span>", esc(color))
}

// ---------- Klassen-Score ----------

fn render_class_html(ov: &ClassScoreOverview, view: &ExportView) -> String {
    let scheme = &ov.scheme;
    let mut b = String::new();
    b.push_str("<header class=\"doc-header\">\n");
    b.push_str("<p class=\"kicker\">Score · Klassenliste</p>\n");
    // Migration 0010: eine Klasse = ein Fach — prominent im Kopf mit Farbpunkt.
    b.push_str(&format!(
        "<h1>{}Klasse {} — {}</h1>\n",
        class_color_dot(&ov.class_color, &ov.subject_color),
        esc(&ov.class_name),
        esc(&ov.subject_name)
    ));
    b.push_str(&format!(
        "<p class=\"meta\">{}{} · {} Schüler · Stichtag: {}</p>\n",
        archived_badge(ov.archived),
        schema_meta(scheme),
        ov.students.len(),
        esc(&view.stichtag)
    ));
    b.push_str("</header>\n");

    let has_any_grades = ov.students.iter().any(|s| s.overall_average.is_some());

    // Notenliste: Schüler als Zeilen, voraussichtliche Endnote (eine Klasse = ein Fach).
    b.push_str("<section class=\"block\">\n");
    b.push_str("<h2>Notenliste <span class=\"sub\">— voraussichtliche Endnote (gewichteter Schnitt der Noten des Schülers)</span></h2>\n");
    if !ov.students.is_empty() {
        b.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
        b.push_str("<th style=\"width:22%\">Schüler</th>");
        b.push_str("<th class=\"center\" style=\"width:12%\" title=\"{} — voraussichtliche Endnote (gewichteter Schnitt)\"><span>{}</span><br><span class=\"small muted\">vorauss. Endnote</span></th>");
        b.push_str("</tr></thead>\n<tbody>\n");
        for student in &ov.students {
            b.push_str("<tr>");
            b.push_str(&format!(
                "<td><p style=\"margin:0;font-weight:500\" title=\"{}\">{}</p>{}</td>",
                esc(&format!("{}, {}", student.last_name, student.first_name)),
                esc(&format!("{}, {}", student.last_name, student.first_name)),
                comment_line(&student.comment, view)
            ));
            b.push_str(&format!(
                "<td class=\"center\">{}</td>",
                grade_chip(scheme, student.overall_average, view.color_grades, " overall")
            ));
            b.push_str("</tr>\n");
        }
        b.push_str("</tbody></table></div>\n");
    } else {
        b.push_str("<p class=\"muted\">In dieser Klasse sind keine Schüler angelegt.</p>\n");
    }
    b.push_str("</section>\n");

    if !has_any_grades {
        b.push_str(&format!(
            "<p class=\"hint\">Für die Klasse {} sind noch keine Noten erfasst.</p>\n",
            esc(&ov.class_name)
        ));
    }

    render_class_matrix(ov, view, &mut b);

    html_document(
        &format!("ClassMate — Score · Klasse {} — {}", ov.class_name, ov.subject_name),
        &b,
        &view.stichtag,
    )
}

fn render_class_matrix(
    ov: &ClassScoreOverview,
    view: &ExportView,
    b: &mut String,
) {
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
    b.push_str("<section class=\"subject\">\n");
    b.push_str(&subject_head(&ov.subject_name, &meta));
    b.push_str("<div class=\"subject-body\">\n");

    if ov.columns.is_empty() {
        b.push_str("<p class=\"muted\">Keine Leistungen in dieser Klasse angelegt.</p>\n");
    } else {
        // Matrix: Spalten = Leistungen, Zeilen = Schüler.
        b.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
        b.push_str("<th style=\"width:20%\">Schüler</th>");
        for col in &ov.columns {
            let head_title = format!(
                "{} · {}{} · Gewichtung {}{}",
                fmt_date_de(&col.date),
                col.kind,
                col.title.as_deref().map(|t| format!(" — {t}")).unwrap_or_default(),
                fmt_weighting(col.weighting),
                match col.weight_percent {
                    Some(p) if p.is_finite() => format!(" ({} %)", (p * 100.0).round()),
                    _ => String::new(),
                }
            );
            let mut label = format!(
                "{}{}",
                esc(&col.kind),
                col.title
                    .as_deref()
                    .map(|t| format!(" — {}", esc(t)))
                    .unwrap_or_default()
            );
            if col.input_mode == InputMode::Direct {
                label.push_str("<span class=\"direct-badge\">direkt</span>");
            }
            b.push_str(&format!(
                "<th class=\"center\" title=\"{}\"><span class=\"small nowrap\">{}</span><br><span>{}</span><br><span class=\"small muted\">Gew. {}</span></th>",
                esc(&head_title),
                esc(&fmt_date_de(&col.date)),
                label,
                esc(&fmt_weighting(col.weighting)),
            ));
        }
        b.push_str("<th class=\"center\" style=\"width:10%\"><span>Endnote</span><br><span class=\"small muted\">vorauss.</span></th>");
        b.push_str("</tr></thead>\n<tbody>\n");
        for (i, student) in ov.students.iter().enumerate() {
            let row = &ov.matrix[i];
            b.push_str("<tr>");
            b.push_str(&format!(
                "<td><p style=\"margin:0\" title=\"{}\">{}</p>{}</td>",
                esc(&format!("{}, {}", student.last_name, student.first_name)),
                esc(&format!("{}, {}", student.last_name, student.first_name)),
                comment_line(&student.comment, view)
            ));
            for (k, cell) in row.iter().enumerate() {
                let col = &ov.columns[k];
                b.push_str("<td class=\"center\">");
                match cell {
                    None => b.push_str("<span class=\"muted\">–</span>"),
                    Some(cell) => {
                        if cell.value.is_none() {
                            b.push_str("<span class=\"muted\">–</span>");
                        } else {
                            b.push_str(&format!(
                                "<span class=\"lv cell{}\">{}</span>",
                                level_class(scheme, cell.value, view.color_grades),
                                esc(&fmt_scheme_value(scheme.kind, cell.value))
                            ));
                        }
                        if let (Some(sum), Some(denom)) = (cell.sum_points, col.points_denominator)
                            && sum.is_finite()
                            && denom.is_finite()
                            && denom > 0.0
                        {
                            b.push_str(&format!(
                                "<span class=\"note-line\">{} / {}</span>",
                                esc(&fmt_num_de(sum, 4)),
                                esc(&fmt_num_de(denom, 4))
                            ));
                        }
                        b.push_str(&comment_line(&cell.note, view));
                    }
                }
                b.push_str("</td>");
            }
            b.push_str(&format!(
                "<td class=\"center\">{}</td>",
                grade_chip(scheme, student.overall_average, view.color_grades, " cell")
            ));
            b.push_str("</tr>\n");
        }
        b.push_str("</tbody></table></div>\n");
    }

    // Einzelnoten des Fachs.
    if !ov.individual_grades.is_empty() {
        b.push_str("<div><h3>Einzelnoten</h3><div class=\"table-wrap\"><table>\n<thead><tr>");
        b.push_str("<th style=\"width:22%\">Schüler</th><th>Datum</th><th>Typ</th><th class=\"num\">Note</th>");
        if view.show_comments {
            b.push_str("<th>Kommentar</th>");
        }
        b.push_str("<th class=\"num\">Gewichtung</th>");
        b.push_str("</tr></thead>\n<tbody>\n");
        for g in &ov.individual_grades {
            b.push_str("<tr>");
            b.push_str(&format!(
                "<td class=\"nowrap\">{}</td>",
                esc(&format!("{}, {}", g.last_name, g.first_name))
            ));
            b.push_str(&format!("<td class=\"nowrap num\">{}</td>", esc(&fmt_date_de(&g.grade.date))));
            b.push_str(&format!("<td class=\"nowrap\">{}</td>", esc(grade_type_label(&g.grade.grade_type))));
            b.push_str(&format!(
                "<td class=\"num\">{}</td>",
                grade_chip(scheme, Some(g.grade.value), view.color_grades, " cell")
            ));
            if view.show_comments {
                let note = g.grade.note.as_deref().unwrap_or("");
                b.push_str(&format!(
                    "<td class=\"muted\" title=\"{}\">{}</td>",
                    esc(note),
                    esc(note)
                ));
            }
            b.push_str(&format!(
                "<td class=\"num nowrap\">{}</td>",
                esc(&fmt_weighting_pct(g.grade.weighting, g.weight_percent))
            ));
            b.push_str("</tr>\n");
        }
        b.push_str("</tbody></table></div></div>\n");
    }

    b.push_str("</div>\n</section>\n");
}

// ---------- Schüler-Score ----------

fn render_student_html(ov: &StudentScoreOverview, view: &ExportView) -> String {
    let scheme = &ov.scheme;
    let mut b = String::new();
    b.push_str("<header class=\"doc-header\">\n");
    b.push_str("<p class=\"kicker\">Score</p>\n");
    b.push_str(&format!(
        "<h1>{}, {}</h1>\n",
        esc(&ov.last_name),
        esc(&ov.first_name)
    ));
    // Migration 0010: Fach der Klasse prominent im Kopf (eine Klasse = ein Fach), mit Farbpunkt.
    b.push_str(&format!(
        "<p class=\"meta\">{}Klasse {} — {}{} · {} · Stichtag: {}</p>\n",
        class_color_dot(&ov.class_color, &ov.subject_color),
        esc(&ov.class_name),
        esc(&ov.subject_name),
        if ov.archived {
            " <span class=\"badge\">Archiviert</span>".to_string()
        } else {
            String::new()
        },
        schema_meta(scheme),
        esc(&view.stichtag)
    ));
    b.push_str("</header>\n");

    let has_any_grades = ov.average.is_some();

    // Schüler-Kommentar als eigener Abschnitt (nur bei aktivem Toggle, wie die Ansicht).
    if view.show_comments
        && let Some(c) = &ov.student_comment
        && !c.is_empty()
    {
        b.push_str("<section class=\"comment-box\"><h2>Kommentar</h2>\n");
        b.push_str(&format!("<p>{}</p>\n", esc(c)));
        b.push_str("</section>\n");
    }

    // Gesamtübersicht: eine Kachel mit der voraussichtlichen Endnote (eine Klasse = ein Fach).
    b.push_str("<section class=\"block\">\n");
    b.push_str("<h2>Gesamtübersicht <span class=\"sub\">— voraussichtliche Endnote</span></h2>\n");
    b.push_str("<div class=\"cards\">\n");
    b.push_str("<div class=\"card\">");
    b.push_str(&format!("<p class=\"name\" title=\"{}\">{}</p>", esc(&ov.subject_name), esc(&ov.subject_name)));
    b.push_str(&grade_chip(scheme, ov.average, view.color_grades, " big"));
    b.push_str("<p class=\"label\">Voraussichtliche Endnote</p>");
    b.push_str("</div>\n");
    b.push_str("</div>\n");
    b.push_str("</section>\n");

    if !has_any_grades {
        b.push_str(&format!(
            "<p class=\"hint\">Für {} {} sind noch keine Noten erfasst.</p>\n",
            esc(&ov.first_name),
            esc(&ov.last_name)
        ));
    }

    render_student_detail(ov, scheme, view, &mut b);

    html_document(
        &format!(
            "ClassMate — Score · {}, {} · {} — {}",
            ov.last_name, ov.first_name, ov.class_name, ov.subject_name
        ),
        &b,
        &view.stichtag,
    )
}

fn render_student_detail(
    ov: &StudentScoreOverview,
    scheme: &GradingScheme,
    view: &ExportView,
    b: &mut String,
) {
    b.push_str("<section class=\"subject\">\n");
    b.push_str("<div class=\"subject-head\">");
    b.push_str(&format!("<h2>{}</h2>", esc(&ov.subject_name)));
    b.push_str(&format!(
        "<p class=\"meta subject-endnote\"><span>Voraussichtliche Endnote</span>{}</p>",
        grade_chip(scheme, ov.average, view.color_grades, " big")
    ));
    b.push_str("</div>\n<div class=\"subject-body\">\n");

    // Leistungen
    b.push_str("<div><h3>Leistungen</h3>\n");
    if ov.exams.is_empty() {
        b.push_str("<p class=\"muted\">Keine Leistungen in dieser Klasse angelegt.</p>\n");
    } else {
        b.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
        b.push_str("<th>Datum</th><th>Leistung</th><th class=\"num\">Punkte</th><th class=\"num\">Prozent</th><th class=\"num\">Note</th>");
        if view.show_comments {
            b.push_str("<th class=\"num\">Kommentar</th>");
        }
        b.push_str("<th class=\"num\">Gewichtung</th>");
        b.push_str("</tr></thead>\n<tbody>\n");
        for exam in &ov.exams {
            let breakdown = if exam.tasks.is_empty() {
                None
            } else {
                Some(
                    exam.tasks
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
                        .join(", "),
                )
            };
            let points_label = exam_points_label(exam);
            b.push_str("<tr>");
            b.push_str(&format!("<td class=\"nowrap num\">{}</td>", esc(&fmt_date_de(&exam.date))));
            let leistung = format!(
                "{}{}",
                esc(&exam.kind),
                exam.title.as_deref().map(|t| format!(" — {}", esc(t))).unwrap_or_default()
            );
            let leistung = if exam.input_mode == InputMode::Direct {
                format!("{leistung}<span class=\"direct-badge\">direkt</span>")
            } else {
                leistung
            };
            b.push_str(&format!("<td class=\"nowrap\">{leistung}</td>"));
            let points_cell = match &points_label {
                Some(l) => format!("<td class=\"num\" title=\"{}\">{}</td>", esc(breakdown.as_deref().unwrap_or("")), esc(l)),
                None => "<td class=\"num muted\">–</td>".to_string(),
            };
            b.push_str(&points_cell);
            let percent_cls = if exam.percent.is_some() { "num" } else { "num muted" };
            b.push_str(&format!("<td class=\"{percent_cls}\">{}</td>", esc(&fmt_percent(exam.percent))));
            b.push_str(&format!(
                "<td class=\"num\">{}</td>",
                grade_chip(scheme, exam.value, view.color_grades, " cell")
            ));
            if view.show_comments {
                let note = exam.note.as_deref().unwrap_or("");
                b.push_str(&format!(
                    "<td class=\"num muted\" style=\"max-width:180px\" title=\"{}\">{}</td>",
                    esc(note),
                    esc(note)
                ));
            }
            b.push_str(&format!(
                "<td class=\"num nowrap\">{}</td>",
                esc(&fmt_weighting_pct(exam.weighting, exam.weight_percent))
            ));
            b.push_str("</tr>\n");
        }
        b.push_str("</tbody></table></div>\n");
    }
    b.push_str("</div>\n");

    // Einzelnoten
    b.push_str("<div><h3>Einzelnoten</h3>\n");
    if ov.individual_grades.is_empty() {
        b.push_str("<p class=\"muted\">Keine Einzelnoten erfasst.</p>\n");
    } else {
        b.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
        b.push_str("<th>Datum</th><th>Typ</th>");
        if view.show_comments {
            b.push_str("<th>Kommentar</th>");
        }
        b.push_str("<th class=\"num\">Note</th><th class=\"num\">Gewichtung</th>");
        b.push_str("</tr></thead>\n<tbody>\n");
        for g in &ov.individual_grades {
            b.push_str("<tr>");
            b.push_str(&format!("<td class=\"nowrap num\">{}</td>", esc(&fmt_date_de(&g.grade.date))));
            b.push_str(&format!("<td class=\"nowrap\">{}</td>", esc(grade_type_label(&g.grade.grade_type))));
            if view.show_comments {
                let note = g.grade.note.as_deref().unwrap_or("");
                b.push_str(&format!(
                    "<td class=\"muted\" style=\"max-width:180px\" title=\"{}\">{}</td>",
                    esc(note),
                    esc(note)
                ));
            }
            b.push_str(&format!(
                "<td class=\"num\">{}</td>",
                grade_chip(scheme, Some(g.grade.value), view.color_grades, " cell")
            ));
            b.push_str(&format!(
                "<td class=\"num nowrap\">{}</td>",
                esc(&fmt_weighting_pct(g.grade.weighting, g.weight_percent))
            ));
            b.push_str("</tr>\n");
        }
        b.push_str("</tbody></table></div>\n");
    }
    b.push_str("</div>\n");

    if ov.average.is_none() {
        b.push_str(&format!(
            "<p class=\"small muted\">Für {} sind noch keine Noten erfasst.</p>\n",
            esc(&ov.first_name)
        ));
    }

    b.push_str("</div>\n</section>\n");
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

    /// Seed auf Basis von seeded_points_conn (eine Klasse = ein Fach Mathe), ergänzt um
    /// Noten-Kommentar an der KA, Einzelnote mit Kommentar und Schüler-Kommentar — deckt
    /// „Kommentare an/aus, Farbskala an/aus“ ab.
    fn seeded_rich_conn() -> Connection {
        let conn = seeded_points_conn();
        // Noten-Kommentar an der KA-Note von Ada (Recompute erhält die Notiz).
        conn.execute(
            "INSERT INTO grades (subject_id, class_id, student_id, exam_id, value, date, note)
             VALUES (1, 1, 1, 1, 1.0, '2024-01-10', 'Noten-Kommentar <b>x</b>')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO grades (subject_id, class_id, student_id, exam_id, value, date, weighting, grade_type, note)
             VALUES (1, 1, 1, NULL, 3.0, '2024-03-01', 1.0, 'muendlich', 'Einzelnoten-Kommentar')",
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

    fn export_to_temp(conn: &Connection, variant: &str, id: i64, show_comments: bool, color_grades: bool) -> (String, String) {
        let dir = std::env::temp_dir().join(format!("classmate-export-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("nested").join("score-test"); // ohne .html — wird ergänzt
        let res = export_score_html_impl(conn, target.to_str().unwrap(), variant, id, show_comments, color_grades, "2026-11-29").unwrap();
        let html = std::fs::read_to_string(&res.path).unwrap();
        (res.path, html)
    }

    #[test]
    fn fmt_helpers_match_frontend_semantics() {
        // formatSchemeValue: grade keeps one decimal, points up to two, None -> „–“.
        assert_eq!(fmt_scheme_value(SchemeKind::Grade, Some(2.0)), "2,0");
        assert_eq!(fmt_scheme_value(SchemeKind::Grade, Some(2.5)), "2,5");
        assert_eq!(fmt_scheme_value(SchemeKind::Grade, Some(2.25)), "2,25");
        assert_eq!(fmt_scheme_value(SchemeKind::Points, Some(13.5)), "13,5");
        assert_eq!(fmt_scheme_value(SchemeKind::Grade, None), "–");
        // formatNumDe: no trailing zeros, decimal comma.
        assert_eq!(fmt_num_de(40.0, 4), "40");
        assert_eq!(fmt_num_de(2.5, 4), "2,5");
        assert_eq!(fmt_num_de(87.5, 1), "87,5");
        assert_eq!(fmt_num_de(0.25, 4), "0,25");
        // formatWeightingWithPercent
        assert_eq!(fmt_weighting_pct(2.0, Some(0.5)), "2 (50 %)");
        assert_eq!(fmt_weighting_pct(1.5, None), "1,5");
        // dates
        assert_eq!(fmt_date_de("2026-11-29"), "29.11.2026");
        // color levels: grade 1..6 -> 1 ist g0, 6 ist g5; points 15 -> g0, 0 -> g5.
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(1.0)), Some(0));
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(6.0)), Some(5));
        assert_eq!(color_level(SchemeKind::Points, 0.0, 15.0, Some(15.0)), Some(0));
        assert_eq!(color_level(SchemeKind::Points, 0.0, 15.0, Some(0.0)), Some(5));
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, None), None);
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(9.0)), None);
    }

    #[test]
    fn export_class_writes_standalone_escaped_utf8_html() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let (path, html) = export_to_temp(&conn, "class", 1, true, true);
        assert!(path.ends_with("score-test.html"), "Pfad: {path}");
        assert!(html.starts_with("<!DOCTYPE html>"));
        assert!(html.contains("<meta charset=\"utf-8\">"));
        assert!(html.contains("@page { size: A4;"));
        assert!(html.contains("Klasse 10a"));
        // Eine Klasse = ein Fach: Fach der Klasse steht im Kopf der Export-Seite.
        assert!(html.contains("Mathe"));
        assert!(html.contains("Klausur"));
        // Kommentare an: Schüler- und Noten-Kommentare drin, HTML-escaped.
        assert!(html.contains("Schüler-Kommentar &amp; Co"));
        assert!(!html.contains("<b>x</b>"));
        assert!(html.contains("Noten-Kommentar &lt;b&gt;x&lt;/b&gt;"));
        // Farbskala an: Stufe g0 (Note 1) und g5 (Note 6) tauchen auf.
        assert!(html.contains(" g0") || html.contains("g0\""));
        // Stichtag als TT.MM.JJJJ.
        assert!(html.contains("Stichtag: 29.11.2026"));
        // Keine externen Abhängigkeiten.
        assert!(!html.contains("http://") && !html.contains("https://") && !html.contains("<link") && !html.contains("<script"));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("classmate-export-test-{}", std::process::id())));
    }

    #[test]
    fn export_class_hides_comments_and_colors_when_disabled() {
        let conn = seeded_rich_conn();
        let (_path, html) = export_to_temp(&conn, "class", 1, false, false);
        assert!(!html.contains("Schüler-Kommentar"));
        assert!(!html.contains("Noten-Kommentar"));
        assert!(!html.contains("Einzelnoten-Kommentar"));
        assert!(!html.contains(" g0") && !html.contains(" g5"));
        // Struktur bleibt: Tabellen und Fachnamen drin.
        assert!(html.contains("Notenliste") && html.contains("Einzelnoten"));
    }

    #[test]
    fn export_student_variant_resolves_class_and_renders() {
        let conn = seeded_rich_conn();
        crate::commands::recompute_all_exam_grades(&conn, 1).unwrap();
        let (_path, html) = export_to_temp(&conn, "student", 1, true, true);
        assert!(html.contains("Lovelace, Ada"));
        assert!(html.contains("Klasse 10a"));
        assert!(html.contains("Gesamtübersicht"));
        assert!(html.contains("Schüler-Kommentar &amp; Co"));
        assert!(html.contains("40 / 40")); // Punkte-Anzeige der Klausur (25+15 von 40)
        assert!(html.contains("Einzelnoten-Kommentar"));
        // Unbekannter Schüler -> klarer Fehler.
        let err = export_score_html_impl(&conn, "/tmp/x.html", "student", 999, true, true, "2026-11-29").unwrap_err();
        assert!(err.contains("999"));

        // Kommentarloser + farbloser Zustand: keine Kommentare, keine Farbstufen-Klassen.
        let (_p2, html2) = export_to_temp(&conn, "student", 1, false, false);
        assert!(!html2.contains("Schüler-Kommentar"));
        assert!(!html2.contains("Noten-Kommentar"));
        assert!(!html2.contains("Einzelnoten-Kommentar"));
        assert!(!html2.contains(" g0") && !html2.contains(" g5"));
        // Werte und Struktur bleiben drin.
        assert!(html2.contains("Lovelace, Ada") && html2.contains("40 / 40") && html2.contains("2,0"));
    }

    #[test]
    fn export_rejects_unknown_variant_empty_path_and_bad_date() {
        let conn = seeded_rich_conn();
        assert!(export_score_html_impl(&conn, "/tmp/x.html", "klasse", 1, true, true, "2026-11-29")
            .unwrap_err()
            .contains("class"));
        assert!(export_score_html_impl(&conn, "   ", "class", 1, true, true, "2026-11-29").is_err());
        assert!(export_score_html_impl(&conn, "/tmp/x.html", "class", 1, true, true, "29.11.2026").is_err());
        assert!(export_score_html_impl(&conn, "/tmp/x.html", "class", 999, true, true, "2026-11-29").is_err());
    }

    #[test]
    fn escaping_covers_all_html_specials() {
        assert_eq!(esc("<a href=\"x\">&'"), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;");
    }
}
