//! Gemeinsame Formatier- und Farb-Helfer für den Score-Export (PDF via Typst,
//! siehe score_export.rs). Presentation only — gespiegelt zu grading-model.ts /
//! weighting-model.ts / score-color.ts im Frontend; Anzeige, keine Fachlogik.

use super::GradingScheme;
use crate::grading::SchemeKind;

/// Anzahl der diskreten Farbstufen (gespiegelt zu SCORE_COLOR_LEVEL_COUNT in score-color.ts).
pub(crate) const SCORE_COLOR_LEVEL_COUNT: usize = 6;
const EPS: f64 = 1e-9;

// ---------- Zahlen & Datum ----------

/// `toFixed(prec)`-Äquivalent (JS rundet bei exaktem Tie „half up“, hier für n >= 0 identisch;
/// die Anzeige-Werte sind nicht-negativ) als Dezimalstring mit Punkt.
pub(crate) fn to_fixed(n: f64, prec: usize) -> String {
    if !n.is_finite() {
        return format!("{n}");
    }
    let factor = 10f64.powi(prec as i32);
    let rounded = ((n * factor) + 0.5).floor() / factor;
    format!("{rounded:.prec$}")
}

/// `formatNumDe` (grading-model.ts): Dezimalkomma, ohne überflüssige Nullen.
pub(crate) fn fmt_num_de(n: f64, max_decimals: usize) -> String {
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
pub(crate) fn fmt_scheme_value(kind: SchemeKind, value: Option<f64>) -> String {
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
pub(crate) fn fmt_weighting(w: f64) -> String {
    format!("{w}").replace('.', ",")
}

/// `formatWeightingWithPercent` (weighting-model.ts): „2 (50 %)“; percent None → nur die Zahl.
pub(crate) fn fmt_weighting_pct(w: f64, percent: Option<f64>) -> String {
    let base = fmt_weighting(w);
    match percent {
        Some(p) if p.is_finite() => format!("{base} ({} %)", (p * 100.0).round()),
        _ => base,
    }
}

/// `formatPercent` der Schüler-Score-Seite: „83,3 %“ bzw. „–“.
pub(crate) fn fmt_percent(p: Option<f64>) -> String {
    match p {
        Some(v) if v.is_finite() => format!("{} %", fmt_num_de(v, 1)),
        _ => "–".to_string(),
    }
}

/// ISO-Datum JJJJ-MM-TT als TT.MM.JJJJ (Frontend-Logik formatDate).
pub(crate) fn fmt_date_de(iso: &str) -> String {
    let mut parts = iso.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d)) => format!("{d}.{m}.{y}"),
        _ => iso.to_string(),
    }
}

/// `schemeScaleLabel` (grading-model.ts).
pub(crate) fn scheme_scale_label(scheme: &GradingScheme) -> String {
    format!(
        "{} bis {}, Schritt {}",
        fmt_num_de(scheme.min_value, 4),
        fmt_num_de(scheme.max_value, 4),
        fmt_num_de(scheme.step, 4)
    )
}

pub(crate) const GRADE_TYPE_LABELS: &[(&str, &str)] = &[
    ("muendlich", "Mündlich"),
    ("heft", "Heft"),
    ("sonstige", "Sonstige"),
];

pub(crate) fn grade_type_label(t: &str) -> &str {
    GRADE_TYPE_LABELS
        .iter()
        .find(|(k, _)| *k == t)
        .map(|(_, l)| *l)
        .unwrap_or(t)
}

// ---------- Farbskala (gespiegelt zu score-color.ts — nur Anzeige) ----------

/// `scoreQualityPercent` (score-color.ts): Qualitätsposition 0..100 innerhalb der Skala.
pub(crate) fn quality_percent(kind: SchemeKind, min: f64, max: f64, value: f64) -> Option<f64> {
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
pub(crate) fn color_level(kind: SchemeKind, min: f64, max: f64, value: Option<f64>) -> Option<usize> {
    let q = quality_percent(kind, min, max, value?)?;
    for i in 0..SCORE_COLOR_LEVEL_COUNT {
        let min_quality = (100.0 / SCORE_COLOR_LEVEL_COUNT as f64) * (SCORE_COLOR_LEVEL_COUNT - 1 - i) as f64;
        if q >= min_quality - EPS {
            return Some(i);
        }
    }
    Some(SCORE_COLOR_LEVEL_COUNT - 1)
}

/// Hintergrund-Farben der Stufen g0..g5 als Hex (gespiegelt zu den 500er-Tönen mit Alpha
/// aus dem bisherigen HTML-Export / SCORE_COLOR_LEVELS; hier als deckende RGB + transparentize).
pub(crate) const LEVEL_BG: [&str; SCORE_COLOR_LEVEL_COUNT] =
    ["#22c55e", "#84cc16", "#eab308", "#f59e0b", "#f97316", "#ef4444"];
/// Deckungsgrad (Alpha) der Hintergrund-Farben 0..1 (Rest transparent).
pub(crate) const LEVEL_BG_ALPHA: [f64; SCORE_COLOR_LEVEL_COUNT] =
    [0.12, 0.14, 0.16, 0.16, 0.16, 0.12];
/// Text-Farben der Stufen g0..g5 als Hex (700er-Töne wie bisher).
pub(crate) const LEVEL_FG: [&str; SCORE_COLOR_LEVEL_COUNT] =
    ["#15803d", "#4d7c0f", "#a16207", "#b45309", "#c2410c", "#b91c1c"];

// ---------- Typst-Escaping & Farben ----------

/// Escape für Typst-Markup: jedes Zeichen, das im Markup eine Sonderbedeutung hat
/// (Code `#`, Mathe `$`, Referenzen `@`, Labels `<…>`, Content-Blöcke `[…]`, Strong `*`,
/// Emph `_`, Raw `` ` ``, nbsp `~`, Aufzählung `-`/`+`, Trennlinie `|`, Kommentar `//`,
/// Zuweisung `=`, Backslash, Anführungszeichen), wird mit Backslash escaped.
pub(crate) fn typst_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '#' | '$' | '@' | '[' | ']' | '<' | '>' | '*' | '_' | '`' | '~' | '+' | '-'
            | '|' | '/' | '=' | '"' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Wie typst_escape, erhält aber Zeilenumbrüche als `#linebreak()` (für Kommentar-Boxen).
pub(crate) fn typst_escape_lines(s: &str) -> String {
    typst_escape(s).replace('\n', "#linebreak()")
}

/// Escape für einen Typst-String-Literal (z. B. `document(title: "…")`).
pub(crate) fn typst_string_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// CSS-Hex `#rrggbb` → Typst-Farb-Expression `rgb(r, g, b)`; ungültig → neutrales Grau.
pub(crate) fn hex_rgb_expr(hex: &str) -> String {
    let h = hex.trim();
    let parse = |from: usize| u8::from_str_radix(&h[from..from + 2], 16).ok();
    match h.len() {
        7 if h.starts_with('#') => match (parse(1), parse(3), parse(5)) {
            (Some(r), Some(g), Some(b)) => format!("rgb({r}, {g}, {b})"),
            _ => "rgb(107, 114, 128)".to_string(),
        },
        _ => "rgb(107, 114, 128)".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // formatPercent
        assert_eq!(fmt_percent(Some(83.33)), "83,3 %");
        assert_eq!(fmt_percent(None), "–");
        // dates
        assert_eq!(fmt_date_de("2026-11-29"), "29.11.2026");
        // color levels: grade 1..6 -> 1 ist g0, 6 ist g5; points 15 -> g0, 0 -> g5.
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(1.0)), Some(0));
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(6.0)), Some(5));
        assert_eq!(color_level(SchemeKind::Points, 0.0, 15.0, Some(15.0)), Some(0));
        assert_eq!(color_level(SchemeKind::Points, 0.0, 15.0, Some(0.0)), Some(5));
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, None), None);
        assert_eq!(color_level(SchemeKind::Grade, 1.0, 6.0, Some(9.0)), None);
        // grade type labels
        assert_eq!(grade_type_label("muendlich"), "Mündlich");
        assert_eq!(grade_type_label("sonstige"), "Sonstige");
        assert_eq!(grade_type_label("x"), "x");
    }

    #[test]
    fn typst_escape_covers_all_markup_specials() {
        assert_eq!(
            typst_escape("*fett* _k_ $x$ #h @r <l> [b] `r` ~ + - | / // = \"q\" \\ a/b"),
            "\\*fett\\* \\_k\\_ \\$x\\$ \\#h \\@r \\<l\\> \\[b\\] \\`r\\` \\~ \\+ \\- \\| \\/ \\/\\/ \\= \\\"q\\\" \\\\ a\\/b"
        );
        // Umlaute und „deutsche“ Anführungszeichen bleiben unberührt.
        assert_eq!(typst_escape("äöü ß „Zitat“ – —"), "äöü ß „Zitat“ – —");
        assert_eq!(typst_escape_lines("a\nb"), "a#linebreak()b");
        assert_eq!(typst_string_escape("a\"b\\c"), "a\\\"b\\\\c");
    }

    #[test]
    fn hex_rgb_expr_parses_palette_colors() {
        assert_eq!(hex_rgb_expr("#2563eb"), "rgb(37, 99, 235)");
        assert_eq!(hex_rgb_expr("#E11D48"), "rgb(225, 29, 72)");
        assert_eq!(hex_rgb_expr("kaputt"), "rgb(107, 114, 128)");
        assert_eq!(hex_rgb_expr("#12345"), "rgb(107, 114, 128)");
    }
}
