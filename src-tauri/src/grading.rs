//! Gewichtetes Notensystem (Soll-Modell): Jede erfasste Leistung trägt einen freien
//! relativen Zahlenwert (Default 1, beliebige positive Dezimalwerte). Die Endnote
//! eines Schülers je Fach ist der gewichtete Mittelwert
//! `Summe(Notenwert * Gewichtung) / Summe(Gewichtung)` über alle Noten des Schülers
//! in diesem Fach. Die prozentuale Wirkung einer Note ist
//! `Gewichtung / Gesamtgewicht der Noten des Schülers im Fach`.
//!
//! Rundung: `weighted_average` liefert den exakten f64-Mittelwert (keine Rundung);
//! die Anzeige rundet scheme-abhängig (Frontend `grading-model.ts`).
//!
//! Notenschemata: `value_from_percent` rechnet einen Prozentwert (0..=100, darüber als
//! Bonuspunkte -> Bestnote) über die Schwellentabelle eines Schemas in einen Schema-Wert
//! um — für beide `kind`-Richtungen
//! ('grade': kleiner ist besser; 'points': größer ist besser). `is_valid_scheme_value`
//! prüft, ob ein Notenwert auf der Skala (min/max/step) liegt. `SchemeKind::is_better`
//! bzw. `compare_best_first` liefern die Richtungslogik für Sortierung und Farbskala.

/// Gewichteter Mittelwert über `(Notenwert, Gewichtung)`-Paare.
///
/// Liefert `None`, wenn keine verwertbare Note vorliegt oder die Summe der
/// Gewichte 0 ist (Division durch Null wird abgefangen). Nicht-endliche Werte
/// und Gewichte <= 0 werden ignoriert — die Datenbank-Validierung
/// (`valid_weighting`) lässt ohnehin nur positive endliche Gewichte zu.
pub fn weighted_average(entries: &[(f64, f64)]) -> Option<f64> {
    let mut weighted_sum = 0.0;
    let mut weight_sum = 0.0;
    for (value, weight) in entries {
        if !value.is_finite() || !weight.is_finite() || *weight <= 0.0 {
            continue;
        }
        weighted_sum += value * weight;
        weight_sum += weight;
    }
    if weight_sum <= 0.0 {
        None
    } else {
        Some(weighted_sum / weight_sum)
    }
}

/// Prozentuale Wirkung eines Gewichts: `weight / total_weight` als Anteil in 0..=1.
/// Liefert `None`, wenn das Gesamtgewicht 0 oder nicht endlich ist.
pub fn weight_share(weight: f64, total_weight: f64) -> Option<f64> {
    if !weight.is_finite() || !total_weight.is_finite() || total_weight <= 0.0 {
        return None;
    }
    Some(weight / total_weight)
}

// ---------- Notenschemata ----------

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// Richtung eines Notenschemas. Bestimmt die Richtungslogik für Sortierung, Farbskala
/// und Anzeige: Bei 'grade' (Noten 1-6) ist der KLEINERE Wert besser (1 = Bestnote),
/// bei 'points' (Notenpunkte 15-0) ist der GRÖSSERE Wert besser (15 = Bestnote).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemeKind {
    Grade,
    Points,
}

impl SchemeKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "grade" => Some(Self::Grade),
            "points" => Some(Self::Points),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grade => "grade",
            Self::Points => "points",
        }
    }

    /// Richtungslogik: ist `a` besser als `b`?
    pub fn is_better(self, a: f64, b: f64) -> bool {
        match self {
            Self::Grade => a < b,
            Self::Points => a > b,
        }
    }

    /// Vergleich für Sortierung „beste zuerst“; `None` (keine Note) sortiert immer zuletzt.
    pub fn compare_best_first(self, a: Option<f64>, b: Option<f64>) -> Ordering {
        match (a, b) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(x), Some(y)) => {
                let ord = x.partial_cmp(&y).unwrap_or(Ordering::Equal);
                match self {
                    Self::Grade => ord,
                    Self::Points => ord.reverse(),
                }
            }
        }
    }
}

/// Erfassungsmodus einer Leistung (exams.input_mode, Migration 0008):
/// 'points' = berechnete Leistung (Note aus Aufgabenpunkten über das Schema der Klasse),
/// 'direct' = einfache Leistung (Note wird direkt im Raster erfasst, keine Punkte/Aufgaben),
/// 'average' = Durchschnittsleistung (Migration 0017: beliebig viele mündliche Einzelnoten
/// je Schüler, deren Durchschnitt als EINE Note mit der Gewichtung der Leistung zählt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputMode {
    Direct,
    Points,
    Average,
}

impl InputMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "direct" => Some(Self::Direct),
            "points" => Some(Self::Points),
            "average" => Some(Self::Average),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Points => "points",
            Self::Average => "average",
        }
    }
}

/// Bildet den Durchschnitt über `values` (alle Einzelnoten gleichgewichtet) — das exakte
/// arithmetische Mittel, OHNE Rundung auf 0,25-Stufen (die UI zeigt ihn mit zwei
/// Dezimalstellen an). Nicht-endliche Werte werden ignoriert; bei leerer Menge (bzw. nur
/// nicht-endlichen Werten) liefert die Funktion `None` — der Schüler zählt dann als
/// „ohne Note“ (Zelle bleibt NULL).
pub fn average_grade(values: &[f64]) -> Option<f64> {
    let vals: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if vals.is_empty() {
        return None;
    }
    let raw = vals.iter().sum::<f64>() / vals.len() as f64;
    if !raw.is_finite() {
        return None;
    }
    Some(raw)
}

/// Rundung des Prozentwerts VOR der Schwellenabfrage. 'ceil' rundet auf
/// (z. B. 26,6 % -> 27 %), 'none' lässt den Wert unverändert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoundingMode {
    None,
    Ceil,
}

impl RoundingMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(Self::None),
            "ceil" => Some(Self::Ceil),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Ceil => "ceil",
        }
    }
}

/// Epsilon für Schwellenvergleiche, damit Fließkomma-Rauschen an exakten Grenzen
/// (z. B. 39/40 = 97,5 %) nicht kippt.
const PERCENT_EPS: f64 = 1e-9;

/// Rundet den Prozentwert vor der Schwellenabfrage auf ('ceil'). Nicht-endliche
/// Werte werden unverändert durchgereicht.
pub fn round_percent(mode: RoundingMode, percent: f64) -> f64 {
    if !percent.is_finite() {
        return percent;
    }
    match mode {
        RoundingMode::None => percent,
        RoundingMode::Ceil => percent.ceil(),
    }
}

/// Effektiver Nenner einer Punkte-Leistung: IMMER die Summe der Maximalpunkte aller
/// Aufgaben (`tasks_max_sum` = SUM(exam_tasks.max_points)). Das Feld `exams.max_points`
/// wird als Nenner nicht mehr verwendet (es bleibt als DB-/DTO-Feld erhalten, aber ohne
/// Lesestelle als Rechenwert) — es gibt keinen Anwendungsfall, in dem die Gesamtpunktzahl
/// von der Aufgabensumme abweicht. Liefert `Some(sum)` nur bei endlicher Summe > 0
/// (mindestens eine Aufgabe mit positivem Maximum), sonst `None`.
pub fn effective_max_points(tasks_max_sum: f64) -> Option<f64> {
    if tasks_max_sum.is_finite() && tasks_max_sum > 0.0 {
        Some(tasks_max_sum)
    } else {
        None
    }
}

/// Prozentwert aus Punktsumme und Nenner. Liefert `None`, wenn die Summe oder der
/// Nenner nicht endlich ist oder der Nenner <= 0 ist. Werte über 100 % sind erlaubt
/// (Bonuspunkte: Summe > Nenner) und werden NICHT nach oben gekappt; negative Summen
/// werden auf 0 % gekappt (negative Punkte sind in der Eingabvalidierung unzulässig).
pub fn percent_from_points(sum_points: f64, denominator: f64) -> Option<f64> {
    if !sum_points.is_finite() || !denominator.is_finite() || denominator <= 0.0 {
        return None;
    }
    Some((sum_points / denominator * 100.0).max(0.0))
}

/// Prüft, ob `value` auf der Skala des Schemas liegt: endlich, innerhalb
/// [min_value, max_value] und auf dem Schritt-Raster ((value - min_value) / step ganzzahlig).
pub fn is_valid_scheme_value(min_value: f64, max_value: f64, step: f64, value: f64) -> bool {
    if !value.is_finite()
        || !min_value.is_finite()
        || !max_value.is_finite()
        || !step.is_finite()
        || step <= 0.0
    {
        return false;
    }
    if value < min_value - PERCENT_EPS || value > max_value + PERCENT_EPS {
        return false;
    }
    let k = (value - min_value) / step;
    (k - k.round()).abs() <= 1e-6
}

/// Bestehensentscheid anhand der optionalen Bestehensgrenze eines Schemas
/// (grading_schemes.passing_value, Migration 0020):
///   - `passing_value == None` -> `None` (keine Aussage, keine Grenze gesetzt).
///   - kind == Grade: `value <= passing_value` (kleiner ist besser, Grenze einschließlich).
///   - kind == Points: `value >= passing_value` (größer ist besser, Grenze einschließlich).
///
/// Nicht-endliche Eingaben liefern `None` (keine Aussage).
pub fn is_passed(kind: SchemeKind, passing_value: Option<f64>, value: f64) -> Option<bool> {
    let threshold = passing_value?;
    if !threshold.is_finite() || !value.is_finite() {
        return None;
    }
    Some(match kind {
        SchemeKind::Grade => value <= threshold,
        SchemeKind::Points => value >= threshold,
    })
}

/// Wandelt einen Prozentwert über die Schwellentabelle in einen Schema-Wert um.
/// `thresholds` sind `(value, min_percent)`-Paare.
///
/// Schwellenregel: Eine Zeile ist erreicht, wenn der (ggf. gerundete) Prozentwert die
/// Schwelle mindestens erreicht — für BEIDE Richtungen INKLUSIV (p >= min_percent,
/// z. B. 95 % -> 15 Punkte, 97,5 % -> Note 1,0). Das entspricht der Anzeige der
/// Notenschlüssel-Tabelle („ab Punktzahl“ / „ab Prozent“): Wer exakt die Schwelle
/// erreicht, bekommt die Note dieser Zeile. Gewählt wird der BESTE erreichte Wert
/// (grade: kleinster, points: größter); ist keine Zeile erreicht, ist der schlechteste
/// Wert der Skala erreicht (grade: max_value, points: min_value).
///
/// Prozentwerte über 100 % (Bonuspunkte) werden NICHT gekappt: Sie erreichen jede
/// Schwelle <= 100 % und liefern damit die Bestnote der Skala (grade: min_value,
/// points: max_value) — ohne Fehlschlag oder negative Klammerung der Interpolation.
/// Negative Prozentwerte erreichen keine Schwelle und liefern den schlechtesten Wert.
/// Liefert `None` nur bei nicht-endlichem Prozentwert.
pub fn value_from_percent(
    kind: SchemeKind,
    rounding_mode: RoundingMode,
    min_value: f64,
    max_value: f64,
    thresholds: &[(f64, f64)],
    percent: f64,
) -> Option<f64> {
    if !percent.is_finite() {
        return None;
    }
    let p = round_percent(rounding_mode, percent);
    // Inklusiv für beide Richtungen (konsistent zur Anzeige „ab Punktzahl“):
    let reached = |min_percent: f64| p >= min_percent - PERCENT_EPS;
    let mut best: Option<f64> = None;
    for (value, min_percent) in thresholds {
        if !value.is_finite() || !min_percent.is_finite() || !reached(*min_percent) {
            continue;
        }
        best = Some(match best {
            None => *value,
            Some(b) if kind.is_better(*value, b) => *value,
            Some(b) => b,
        });
    }
    Some(best.unwrap_or(match kind {
        SchemeKind::Grade => max_value,
        SchemeKind::Points => min_value,
    }))
}

// ---------- Effektive Benotungsschwellen (pro-Leistungs-Overrides, Migration 0008) ----------

/// Beste und schlechteste Stufe eines Schemas in der Aufrufkonvention der
/// Override-Funktionen (`scheme_grade_boundaries`, `effective_grade_thresholds`,
/// `effective_thresholds`): erstes Argument = BESTE Stufe, zweites Argument =
/// SCHLECHTESTE Stufe. Bei 'grade' (kleiner ist besser) ist das `min_value` die beste
/// Stufe, bei 'points' (größer ist besser) das `max_value` — die Argumentreihenfolge
/// ist also kind-abhängig vertauscht.
pub fn best_worst_values(kind: SchemeKind, min_value: f64, max_value: f64) -> (f64, f64) {
    match kind {
        SchemeKind::Grade => (min_value, max_value),
        SchemeKind::Points => (max_value, min_value),
    }
}

/// Schema-Defaults der Benotungsschwellen als Prozentgrenzen in der Aufrufkonvention
/// „erstes Argument = beste Stufe, zweites = schlechteste Stufe“ (siehe
/// `best_worst_values`): `(min_percent der besten Stufe, min_percent der schlechtesten
/// Stufe)`, also („Beste Note ab X %“, „Schlechteste Note bis Y %“). Bei 'grade'-Schemata
/// entspricht das („1 ab X %“, „6 bis Y %“), bei 'points'-Schemata („15 ab X %“, „0 bis Y %“).
/// Fehlt die jeweilige Zeile (fachlich durch die Schema-Validierung ausgeschlossen),
/// greifen die konservativen Fallbacks (100, 0).
///
/// Hinweis: Die DB-Spaltennamen `exams.grade1_from` / `exams.grade6_upto` sind historisch
/// (Migration 0008) und meinen für BEIDE Schema-Kinds die Best/Worst-Anker („Beste Note
/// ab X %“ / „Schlechteste Note bis Y %“).
pub fn scheme_grade_boundaries(
    min_value: f64,
    max_value: f64,
    thresholds: &[(f64, f64)],
) -> (f64, f64) {
    let find = |target: f64| {
        thresholds
            .iter()
            .find(|(v, _)| (v - target).abs() <= 1e-9)
            .map(|(_, p)| *p)
    };
    (
        find(min_value).unwrap_or(100.0),
        find(max_value).unwrap_or(0.0),
    )
}

/// Effektive Benotungsschwellen (Prozent) aus Schema + optionalen pro-Leistungs-Overrides:
/// Liefert `(anchor_der_besten_Stufe, anchor_der_schlechtesten_Stufe)` — „Beste Note ab
/// X %“ und „Schlechteste Note bis Y %“ (bei 'grade': „1 ab X %“ / „6 bis Y %“). Die
/// Argumentreihenfolge folgt `best_worst_values` (beste Stufe zuerst). Ein `None`-Override
/// (oder ein nicht-endlicher Wert) fällt auf den Schema-Default zurück, damit NULL exakt
/// „Schema-Default der Klasse“ bedeutet.
///
/// Hinweis: Die DB-Spaltennamen `grade1_from` / `grade6_upto` sind historisch und meinen
/// für BEIDE Schema-Kinds die Best/Worst-Anker.
pub fn effective_grade_thresholds(
    min_value: f64,
    max_value: f64,
    thresholds: &[(f64, f64)],
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> (f64, f64) {
    let (default1, default6) = scheme_grade_boundaries(min_value, max_value, thresholds);
    (
        grade1_from.filter(|v| v.is_finite()).unwrap_or(default1),
        grade6_upto.filter(|v| v.is_finite()).unwrap_or(default6),
    )
}

/// Effektive Schwellentabelle aus Schema + Overrides: Die Schema-Tabelle wird linear auf
/// die effektiven Grenzen reskaliert — die SCHLECHTESTE Stufe liegt auf dem Worst-Anker
/// (`grade6_upto`), die BESTE Stufe auf dem Best-Anker (`grade1_from`), die Zwischenstufen
/// behalten ihre relative Position. Die Argumentreihenfolge folgt `best_worst_values`
/// (beste Stufe zuerst): bei 'grade' also (min_value, max_value) = („1 ab“, „6 bis“), bei
/// 'points' vertauscht (max_value, min_value) = („15 ab“, „0 bis“). Ohne Override (effektive
/// Grenzen = Schema-Defaults) ist das Ergebnis exakt die unveränderte Schema-Tabelle, d. h.
/// der Default-Flow bleibt bit-identisch — für BEIDE Schema-Kinds.
///
/// Semantik der Schwellen ist die inklusive Regel aus `value_from_percent`
/// (p >= min_percent): „Beste Note ab X %“ heißt Beststufe für p >= X (exakt an der
/// Grenze), und „Schlechteste Note bis Y %“ verankert die schlechteste Stufe an der
/// Grenze Y (sie greift bis zur reskalierten Schwelle der nächstbesseren Note, analog
/// zum Schema-Default).
///
/// Hinweis: Die DB-Spaltennamen `grade1_from` / `grade6_upto` sind historisch und meinen
/// für BEIDE Schema-Kinds die Best/Worst-Anker.
pub fn effective_thresholds(
    min_value: f64,
    max_value: f64,
    thresholds: &[(f64, f64)],
    grade1_from: Option<f64>,
    grade6_upto: Option<f64>,
) -> Vec<(f64, f64)> {
    let (g1, g6) =
        effective_grade_thresholds(min_value, max_value, thresholds, grade1_from, grade6_upto);
    let (d1, d6) = scheme_grade_boundaries(min_value, max_value, thresholds);
    // Ohne effektives Override (g1/g6 == Schema-Defaults) exakt die Originaltabelle zurückgeben —
    // bit-identisch, damit der Default-Flow garantiert unverändert bleibt.
    if (g1 - d1).abs() <= 1e-12 && (g6 - d6).abs() <= 1e-12 {
        return thresholds.to_vec();
    }
    let span = d1 - d6;
    thresholds
        .iter()
        .map(|(v, p)| {
            let t = if span.abs() <= 1e-12 {
                1.0
            } else {
                (p - d6) / span
            };
            (*v, g6 + (g1 - g6) * t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_average_of_empty_list_is_none() {
        assert_eq!(weighted_average(&[]), None);
    }

    #[test]
    fn weighted_average_with_all_zero_weights_is_none() {
        // Division durch Null abfangen.
        assert_eq!(weighted_average(&[(2.0, 0.0), (4.0, 0.0)]), None);
    }

    #[test]
    fn weighted_average_ignores_non_finite_and_non_positive_weights() {
        assert_eq!(
            weighted_average(&[(2.0, f64::NAN), (4.0, -1.0), (3.0, 2.0)]),
            Some(3.0)
        );
        assert_eq!(weighted_average(&[(f64::INFINITY, 1.0)]), None);
    }

    #[test]
    fn weighted_average_is_weighted_mean() {
        // Einzelnoten-Szenario: 2 KA (Gewicht 2) + 2 Einzelnoten (Gewicht 1).
        // (2*2 + 4*2 + 3*1 + 5*1) / (2+2+1+1) = 20/6.
        let entries = [(2.0, 2.0), (4.0, 2.0), (3.0, 1.0), (5.0, 1.0)];
        let avg = weighted_average(&entries).unwrap();
        assert!((avg - 20.0 / 6.0).abs() < 1e-12);
        // Gewicht nachträglich geändert (KA1 von 2 auf 1): (2*1 + 4*2 + 3 + 5) / 5 = 18/5 = 3,6.
        let changed = [(2.0, 1.0), (4.0, 2.0), (3.0, 1.0), (5.0, 1.0)];
        let avg2 = weighted_average(&changed).unwrap();
        assert!((avg2 - 3.6).abs() < 1e-12);
        // Dezimalgewichte: (1,0 * 0,5 + 6,0 * 1,5) / 2 = 4,75.
        let decimal = weighted_average(&[(1.0, 0.5), (6.0, 1.5)]).unwrap();
        assert!((decimal - 4.75).abs() < 1e-12);
        // Alle Gewichte gleich -> einfacher Mittelwert.
        let equal = weighted_average(&[(1.0, 1.0), (3.0, 1.0), (5.0, 1.0)]).unwrap();
        assert!((equal - 3.0).abs() < 1e-12);
    }

    #[test]
    fn weight_share_is_relative_partition() {
        assert_eq!(weight_share(2.0, 6.0), Some(2.0 / 6.0));
        assert_eq!(weight_share(1.0, 6.0), Some(1.0 / 6.0));
        // Gesamtgewicht 0 oder ungültig -> None (keine Division durch Null).
        assert_eq!(weight_share(1.0, 0.0), None);
        assert_eq!(weight_share(1.0, -2.0), None);
        assert_eq!(weight_share(f64::NAN, 4.0), None);
        assert_eq!(weight_share(1.0, f64::INFINITY), None);
    }

    // ---------- Notenschemata ----------

    /// Seed-Tabelle "Noten (1-6)" (min_percent(v) = (6-v)*20 - 2,5, bei 6,0 auf 0 gekappt),
    /// wie in Migration 0006 geseeded.
    fn noten_thresholds() -> Vec<(f64, f64)> {
        (0..=20)
            .map(|i| {
                let v = 6.0 - i as f64 * 0.25;
                (v, (i as f64 * 5.0 - 2.5).max(0.0))
            })
            .collect()
    }

    /// Standardtabelle 0-15 Punkte (Prozentanteil -> Notenpunkte), wie in Migration 0006 geseeded.
    fn kmk_thresholds() -> Vec<(f64, f64)> {
        vec![
            (15.0, 95.0),
            (14.0, 90.0),
            (13.0, 85.0),
            (12.0, 80.0),
            (11.0, 75.0),
            (10.0, 70.0),
            (9.0, 65.0),
            (8.0, 60.0),
            (7.0, 55.0),
            (6.0, 50.0),
            (5.0, 45.0),
            (4.0, 40.0),
            (3.0, 33.0),
            (2.0, 27.0),
            (1.0, 20.0),
            (0.0, 0.0),
        ]
    }

    #[test]
    fn scheme_value_validation_checks_range_and_step_grid() {
        // Noten-Skala 1..6 in 0,25-Schritten.
        assert!(is_valid_scheme_value(1.0, 6.0, 0.25, 1.0));
        assert!(is_valid_scheme_value(1.0, 6.0, 0.25, 2.25));
        assert!(is_valid_scheme_value(1.0, 6.0, 0.25, 6.0));
        assert!(!is_valid_scheme_value(1.0, 6.0, 0.25, 0.75));
        assert!(!is_valid_scheme_value(1.0, 6.0, 0.25, 6.25));
        assert!(!is_valid_scheme_value(1.0, 6.0, 0.25, 2.3)); // nicht auf dem Raster
        assert!(!is_valid_scheme_value(1.0, 6.0, 0.25, f64::NAN));
        // Punkte-Skala 0..15 in 1er-Schritten.
        assert!(is_valid_scheme_value(0.0, 15.0, 1.0, 0.0));
        assert!(is_valid_scheme_value(0.0, 15.0, 1.0, 15.0));
        assert!(!is_valid_scheme_value(0.0, 15.0, 1.0, 7.5));
        assert!(!is_valid_scheme_value(0.0, 15.0, 1.0, -1.0));
        assert!(!is_valid_scheme_value(0.0, 15.0, 1.0, 16.0));
        // Ungültige Skalenparameter.
        assert!(!is_valid_scheme_value(1.0, 6.0, 0.0, 2.0));
        assert!(!is_valid_scheme_value(f64::NAN, 6.0, 0.25, 2.0));
    }

    #[test]
    fn is_passed_without_threshold_makes_no_statement() {
        // Keine Bestehensgrenze -> None, egal welcher Wert/kind.
        assert_eq!(is_passed(SchemeKind::Grade, None, 1.0), None);
        assert_eq!(is_passed(SchemeKind::Grade, None, 6.0), None);
        assert_eq!(is_passed(SchemeKind::Points, None, 15.0), None);
        assert_eq!(is_passed(SchemeKind::Points, None, 0.0), None);
        // Nicht-endliche Grenze oder nicht-endlicher Wert -> ebenfalls None.
        assert_eq!(is_passed(SchemeKind::Grade, Some(f64::NAN), 3.0), None);
        assert_eq!(is_passed(SchemeKind::Points, Some(5.0), f64::INFINITY), None);
    }

    #[test]
    fn is_passed_grade_passes_at_or_below_threshold() {
        // kind 'grade': kleiner ist besser, Grenze EINSCHLIEßLICH (value <= passing_value).
        let pv = Some(4.0);
        assert_eq!(is_passed(SchemeKind::Grade, pv, 1.0), Some(true));
        assert_eq!(is_passed(SchemeKind::Grade, pv, 4.0), Some(true)); // exakt an der Grenze
        assert_eq!(is_passed(SchemeKind::Grade, pv, 4.25), Some(false));
        assert_eq!(is_passed(SchemeKind::Grade, pv, 6.0), Some(false));
    }

    #[test]
    fn is_passed_points_passes_at_or_above_threshold() {
        // kind 'points': größer ist besser, Grenze EINSCHLIEßLICH (value >= passing_value).
        let pv = Some(5.0);
        assert_eq!(is_passed(SchemeKind::Points, pv, 15.0), Some(true));
        assert_eq!(is_passed(SchemeKind::Points, pv, 5.0), Some(true)); // exakt an der Grenze
        assert_eq!(is_passed(SchemeKind::Points, pv, 4.0), Some(false));
        assert_eq!(is_passed(SchemeKind::Points, pv, 0.0), Some(false));
    }

    #[test]
    fn kmk_points_lookup_is_inclusive_at_thresholds() {
        let t = kmk_thresholds();
        let f =
            |p: f64| value_from_percent(SchemeKind::Points, RoundingMode::None, 0.0, 15.0, &t, p);
        assert_eq!(f(100.0), Some(15.0));
        assert_eq!(f(95.0), Some(15.0)); // Grenze inklusive
        assert_eq!(f(94.9), Some(14.0));
        assert_eq!(f(90.0), Some(14.0));
        assert_eq!(f(33.0), Some(3.0));
        assert_eq!(f(32.999), Some(2.0));
        assert_eq!(f(27.0), Some(2.0));
        assert_eq!(f(26.6), Some(1.0)); // unter 27 % -> 1 Punkt
        assert_eq!(f(20.0), Some(1.0));
        assert_eq!(f(19.9), Some(0.0));
        assert_eq!(f(0.0), Some(0.0));
        // Clamping und NaN.
        assert_eq!(f(250.0), Some(15.0));
        assert_eq!(f(-5.0), Some(0.0));
        assert_eq!(
            value_from_percent(
                SchemeKind::Points,
                RoundingMode::None,
                0.0,
                15.0,
                &t,
                f64::NAN
            ),
            None
        );
    }

    #[test]
    fn bw_rounding_mode_ceil_changes_lower_thresholds() {
        let t = kmk_thresholds();
        let f =
            |p: f64| value_from_percent(SchemeKind::Points, RoundingMode::Ceil, 0.0, 15.0, &t, p);
        // Grenzfall mit Aufrunden: 26,6 % wird auf 27 % aufgerundet -> 2 Punkte (statt 1 ohne Aufrunden).
        assert_eq!(f(26.6), Some(2.0));
        assert_eq!(f(26.0), Some(1.0)); // exakt 26 bleibt 1 Punkt
        assert_eq!(f(94.2), Some(15.0)); // ceil(94,2) = 95 -> 15 Punkte
        assert_eq!(f(94.0), Some(14.0));
        assert_eq!(f(0.0), Some(0.0));
    }

    #[test]
    fn grade_scheme_thresholds_are_inclusive() {
        let t = noten_thresholds();
        let f = |p: f64| {
            value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &t, p).unwrap()
        };
        // Spot-Checks: exakt an der Schwelle gilt die Note dieser Zeile („ab Punktzahl“).
        assert_eq!(f(100.0), 1.0);
        assert_eq!(f(97.5), 1.0); // Grenze INKLUSIV (zuvor: 1,25)
        assert_eq!(f(97.6), 1.0);
        assert_eq!(f(92.5), 1.25);
        assert_eq!(f(90.0), 1.5);
        assert_eq!(f(88.0), 1.5);
        assert_eq!(f(87.5), 1.5); // 35/40 Punkte -> 1,5 (zuvor: 1,75)
        assert_eq!(f(87.49), 1.75); // knapp darunter -> nächstschlechtere Note
        assert_eq!(f(75.0), 2.25);
        assert_eq!(f(50.0), 3.5);
        assert_eq!(f(37.5), 4.0); // Grenze INKLUSIV (zuvor: 4,25)
        assert_eq!(f(25.0), 4.75);
        assert_eq!(f(0.0), 6.0);
        // Eigenschaft über die gesamte Tabelle: Exakt an der Schwelle p_v wird der
        // Wert v geliefert; knapp darunter der nächstschlechtere Wert.
        let mut by_percent = t.clone();
        by_percent.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        for w in by_percent.windows(2) {
            let (v_worse, _p_worse) = w[0]; // niedrigere Schwelle = schlechterer Wert
            let (v_better, p_better) = w[1]; // höhere Schwelle = besserer Wert
            assert_eq!(f(p_better), v_better, "Schwelle {p_better} -> {v_better}");
            assert_eq!(
                f(p_better - 0.001),
                v_worse,
                "knapp unter {p_better} -> {v_worse}"
            );
        }
        assert_eq!(f(by_percent[0].1), by_percent[0].0); // unterste Schwelle (0 %)
    }

    #[test]
    fn scheme_kind_direction_logic() {
        assert!(SchemeKind::Grade.is_better(2.0, 3.0));
        assert!(!SchemeKind::Grade.is_better(3.0, 2.0));
        assert!(SchemeKind::Points.is_better(12.0, 9.0));
        assert!(!SchemeKind::Points.is_better(9.0, 12.0));
        // Sortierung beste zuerst: grade -> aufsteigend, points -> absteigend; None zuletzt.
        assert_eq!(
            SchemeKind::Grade.compare_best_first(Some(2.0), Some(4.0)),
            Ordering::Less
        );
        assert_eq!(
            SchemeKind::Points.compare_best_first(Some(12.0), Some(9.0)),
            Ordering::Less
        );
        assert_eq!(
            SchemeKind::Points.compare_best_first(Some(9.0), None),
            Ordering::Less
        );
        assert_eq!(
            SchemeKind::Grade.compare_best_first(None, Some(6.0)),
            Ordering::Greater
        );
        assert_eq!(
            SchemeKind::Grade.compare_best_first(None, None),
            Ordering::Equal
        );
        assert_eq!(SchemeKind::parse("grade"), Some(SchemeKind::Grade));
        assert_eq!(SchemeKind::parse("points"), Some(SchemeKind::Points));
        assert_eq!(SchemeKind::parse("zeugnis"), None);
        assert_eq!(RoundingMode::parse("ceil"), Some(RoundingMode::Ceil));
        assert_eq!(RoundingMode::parse("none"), Some(RoundingMode::None));
        assert_eq!(RoundingMode::parse("floor"), None);
    }

    #[test]
    fn effective_max_points_is_always_the_task_sum() {
        // Effektiver Nenner ist immer die Aufgaben-Summe, unabhängig von exams.max_points.
        assert_eq!(effective_max_points(40.0), Some(40.0));
        assert_eq!(effective_max_points(10.0), Some(10.0));
        // Keine Aufgaben bzw. ungültige Summe -> None.
        assert_eq!(effective_max_points(0.0), None);
        assert_eq!(effective_max_points(-5.0), None);
        assert_eq!(effective_max_points(f64::NAN), None);
        assert_eq!(effective_max_points(f64::INFINITY), None);
    }

    #[test]
    fn percent_from_points_is_sum_over_denominator() {
        assert_eq!(percent_from_points(40.0, 40.0), Some(100.0));
        assert_eq!(percent_from_points(15.0, 40.0), Some(37.5));
        assert_eq!(percent_from_points(0.0, 40.0), Some(0.0));
        // Über 100 % (Bonuspunkte) wird NICHT gekappt; negative Summen kappen auf 0 %.
        assert_eq!(percent_from_points(45.0, 40.0), Some(112.5));
        assert_eq!(percent_from_points(27.0, 25.0), Some(108.0));
        assert_eq!(percent_from_points(-5.0, 40.0), Some(0.0));
        // Ungültige Nenner.
        assert_eq!(percent_from_points(5.0, 0.0), None);
        assert_eq!(percent_from_points(5.0, -1.0), None);
        assert_eq!(percent_from_points(f64::NAN, 40.0), None);
    }

    #[test]
    fn value_from_percent_above_100_percent_yields_best_value() {
        // Bonuspunkte: > 100 % darf die Schwellen-Interpolation nicht fehlschlagen lassen
        // oder negativ klammern — Ergebnis ist die Bestnote der Skala (points: max_value,
        // grade: min_value).
        let kmk = kmk_thresholds();
        let f_points = |p: f64| {
            value_from_percent(SchemeKind::Points, RoundingMode::None, 0.0, 15.0, &kmk, p)
        };
        assert_eq!(f_points(100.0), Some(15.0));
        assert_eq!(f_points(108.0), Some(15.0));
        assert_eq!(f_points(112.5), Some(15.0));
        assert_eq!(f_points(1000.0), Some(15.0));
        // Mit Aufrunden: ceil(100,4) = 101 -> ebenfalls Bestnote.
        assert_eq!(
            value_from_percent(
                SchemeKind::Points,
                RoundingMode::Ceil,
                0.0,
                15.0,
                &kmk,
                100.4
            ),
            Some(15.0)
        );
        let noten = noten_thresholds();
        let f_grade = |p: f64| {
            value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &noten, p)
        };
        assert_eq!(f_grade(100.0), Some(1.0));
        assert_eq!(f_grade(108.0), Some(1.0));
        // Negativer Prozentwert: keine Schwelle erreicht -> schlechtester Wert.
        assert_eq!(f_points(-5.0), Some(0.0));
        assert_eq!(f_grade(-5.0), Some(6.0));
    }

    #[test]
    fn round_percent_only_ceil_rounds_up() {
        assert_eq!(round_percent(RoundingMode::None, 26.6), 26.6);
        assert_eq!(round_percent(RoundingMode::Ceil, 26.6), 27.0);
        assert_eq!(round_percent(RoundingMode::Ceil, 26.0), 26.0);
        assert!(round_percent(RoundingMode::Ceil, f64::NAN).is_nan());
    }

    // ---------- Durchschnittsleistung (input_mode 'average', Migration 0017) ----------

    #[test]
    fn average_grade_empty_or_non_finite_yields_none() {
        assert_eq!(average_grade(&[]), None);
        assert_eq!(average_grade(&[f64::NAN, f64::INFINITY]), None);
        // Nicht-endliche Werte werden ignoriert, endliche zählen.
        assert_eq!(average_grade(&[f64::NAN, 2.0]), Some(2.0));
    }

    #[test]
    fn average_grade_returns_raw_arithmetic_mean_without_rounding() {
        // Exakte Werte bleiben exakt — es gibt keine 0,25-Rundung mehr.
        for v in [1.0, 2.25, 2.5, 4.75, 6.0] {
            assert_eq!(average_grade(&[v]), Some(v));
        }
        // (2,0 + 3,0) / 2 = 2,5.
        assert_eq!(average_grade(&[2.0, 3.0]), Some(2.5));
        // (1,0 + 1,0 + 2,0) / 3 = 1,333.. — Rohwert, NICHT auf 1,25 gerundet.
        let a = average_grade(&[1.0, 1.0, 2.0]).unwrap();
        assert!((a - 4.0 / 3.0).abs() < 1e-12);
        // (2,0 + 2,0 + 3,0) / 3 = 2,333.. — Rohwert, NICHT auf 2,25 gerundet.
        let a = average_grade(&[2.0, 2.0, 3.0]).unwrap();
        assert!((a - 7.0 / 3.0).abs() < 1e-12);
        // 4,76 bleibt 4,76 (keine kaufmännische Rundung auf 4,75).
        assert_eq!(average_grade(&[4.76]), Some(4.76));
    }

    // ---------- Effektive Benotungsschwellen (Overrides, Migration 0008) ----------

    #[test]
    fn scheme_grade_boundaries_reads_min_max_rows() {
        let t = noten_thresholds();
        // Seed "Noten (1-6)": beste Note 1,0 ab 97,5 %, schlechteste 6,0 ab 0 %.
        assert_eq!(scheme_grade_boundaries(1.0, 6.0, &t), (97.5, 0.0));
        // Punkteskala in 'grade'-Lesart (beste Note = max_value 15 ab 95 %, schlechteste 0 ab 0 %).
        assert_eq!(
            scheme_grade_boundaries(15.0, 0.0, &kmk_thresholds()),
            (95.0, 0.0)
        );
        // Fehlende Zeilen -> konservative Fallbacks.
        assert_eq!(scheme_grade_boundaries(1.0, 6.0, &[]), (100.0, 0.0));
        assert_eq!(
            scheme_grade_boundaries(1.0, 6.0, &[(3.0, 50.0)]),
            (100.0, 0.0)
        );
    }

    #[test]
    fn best_worst_values_orders_by_kind() {
        // Aufrufkonvention der Override-Funktionen: erst BESTE, dann SCHLECHTESTE Stufe.
        // 'grade' (kleiner ist besser): beste Stufe = min_value, schlechteste = max_value.
        assert_eq!(best_worst_values(SchemeKind::Grade, 1.0, 6.0), (1.0, 6.0));
        // 'points' (größer ist besser): beste Stufe = max_value, schlechteste = min_value.
        assert_eq!(best_worst_values(SchemeKind::Points, 0.0, 15.0), (15.0, 0.0));
    }

    #[test]
    fn effective_grade_thresholds_falls_back_to_scheme_defaults() {
        let t = noten_thresholds();
        // Ohne Override exakt die Schema-Defaults.
        assert_eq!(
            effective_grade_thresholds(1.0, 6.0, &t, None, None),
            (97.5, 0.0)
        );
        // Nur eine Seite überfahren.
        assert_eq!(
            effective_grade_thresholds(1.0, 6.0, &t, Some(90.0), None),
            (90.0, 0.0)
        );
        assert_eq!(
            effective_grade_thresholds(1.0, 6.0, &t, None, Some(10.0)),
            (97.5, 10.0)
        );
        // Beide Seiten; nicht-endliche Overrides werden ignoriert.
        assert_eq!(
            effective_grade_thresholds(1.0, 6.0, &t, Some(90.0), Some(10.0)),
            (90.0, 10.0)
        );
        assert_eq!(
            effective_grade_thresholds(1.0, 6.0, &t, Some(f64::NAN), Some(f64::INFINITY)),
            (97.5, 0.0)
        );
    }

    #[test]
    fn effective_thresholds_without_override_is_identity() {
        let t = noten_thresholds();
        let eff = effective_thresholds(1.0, 6.0, &t, None, None);
        assert_eq!(eff.len(), t.len());
        for ((v, p), (ev, ep)) in t.iter().zip(eff.iter()) {
            assert_eq!(v, ev);
            assert!((p - ep).abs() < 1e-12, "Abweichung bei v={v}: {p} vs {ep}");
        }
        // Punktetabelle ebenso bit-identisch (Overrides wirken für beide Kinds, ohne
        // Override bleibt der Default-Flow unverändert).
        let kmk = kmk_thresholds();
        let eff_kmk = effective_thresholds(0.0, 15.0, &kmk, None, None);
        for ((v, p), (ev, ep)) in kmk.iter().zip(eff_kmk.iter()) {
            assert!((p - ep).abs() < 1e-12);
            assert_eq!(v, ev);
        }
    }

    #[test]
    fn effective_thresholds_rescales_linearly_between_overrides() {
        let t = noten_thresholds();
        // "1 ab 90 %", "6 bis 10 %": Endpunkte landen exakt auf den Overrides.
        let eff = effective_thresholds(1.0, 6.0, &t, Some(90.0), Some(10.0));
        let p_of = |target: f64| {
            eff.iter()
                .find(|(v, _)| (v - target).abs() <= 1e-9)
                .unwrap()
                .1
        };
        assert!((p_of(1.0) - 90.0).abs() < 1e-12);
        assert!((p_of(6.0) - 10.0).abs() < 1e-12);
        // Lineare Reskalierung: 3,5 (Schema 47,5 %) -> 10 + 80 * 47,5/97,5.
        let expected_35 = 10.0 + 80.0 * 47.5 / 97.5;
        assert!((p_of(3.5) - expected_35).abs() < 1e-9);
        // Monotonie bleibt erhalten: t baut die Werte absteigend (6,0 -> 1,0) auf, die
        // Schwellen müssen dabei monoton steigen (bessere Note = höhere Schwelle).
        let mut prev = f64::NEG_INFINITY;
        for (v, p) in &eff {
            assert!(*p >= prev - 1e-12, "Monotonie verletzt bei v={v}");
            prev = *p;
        }
        // Auch eine andere Skala reskaliert analog (hier Punkte in 'grade'-Lesart:
        // beste Note = 15 -> g1, schlechteste = 0 -> g6).
        let kmk = kmk_thresholds();
        let eff_kmk = effective_thresholds(15.0, 0.0, &kmk, Some(90.0), Some(5.0));
        let p15 = eff_kmk.iter().find(|(v, _)| *v == 15.0).unwrap().1;
        let p0 = eff_kmk.iter().find(|(v, _)| *v == 0.0).unwrap().1;
        assert!((p15 - 90.0).abs() < 1e-12);
        assert!((p0 - 5.0).abs() < 1e-12);
    }

    #[test]
    fn value_from_percent_with_overrides_changes_grade_boundaries() {
        let t = noten_thresholds();
        // Default: 90 % -> 1,5 (p >= 87,5); 97,5 % -> 1,0 (Grenze inklusiv).
        let f_def =
            |p: f64| value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &t, p);
        assert_eq!(f_def(90.0), Some(1.5));
        assert_eq!(f_def(97.5), Some(1.0));
        // Override "1 ab 90 %": effektive Tabelle -> 90 % reicht für die 1 (p >= 90,
        // exakt an der Grenze).
        let eff = effective_thresholds(1.0, 6.0, &t, Some(90.0), None);
        let f_ov =
            |p: f64| value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &eff, p);
        assert_eq!(f_ov(90.5), Some(1.0));
        assert_eq!(f_ov(90.0), Some(1.0)); // exakt 90 % -> 1,0 (Grenze inklusiv)
        assert_eq!(f_ov(89.9), Some(1.25));
        // Override "6 bis 50 %": 90 % landet nicht mehr bei 1,5, sondern schlechter.
        let eff2 = effective_thresholds(1.0, 6.0, &t, None, Some(50.0));
        let f_ov2 =
            |p: f64| value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &eff2, p);
        assert_eq!(f_ov2(90.0), Some(2.0)); // reskalierte Schwelle 2,0 bei ~87,7 %
        assert_eq!(f_ov2(40.0), Some(6.0)); // unterhalb der reskalierten 5,75-Schwelle
        assert_eq!(f_ov2(0.0), Some(6.0));
        // Defaults unverändert, wenn Overrides den Schema-Defaults entsprechen.
        let eff_same = effective_thresholds(1.0, 6.0, &t, Some(97.5), Some(0.0));
        for p in [0.0, 2.5, 37.5, 50.0, 87.5, 90.0, 97.5, 100.0] {
            assert_eq!(
                value_from_percent(
                    SchemeKind::Grade,
                    RoundingMode::None,
                    1.0,
                    6.0,
                    &eff_same,
                    p
                ),
                f_def(p),
                "Abweichung bei p={p}"
            );
        }
    }

    #[test]
    fn input_mode_parse_and_as_str() {
        assert_eq!(InputMode::parse("direct"), Some(InputMode::Direct));
        assert_eq!(InputMode::parse("points"), Some(InputMode::Points));
        assert_eq!(InputMode::parse("POINTS"), None);
        assert_eq!(InputMode::parse(""), None);
        assert_eq!(InputMode::Direct.as_str(), "direct");
        assert_eq!(InputMode::Points.as_str(), "points");
    }
}
