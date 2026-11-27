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
//! Notenschemata: `value_from_percent` rechnet einen Prozentwert (0..=100) über die
//! Schwellentabelle eines Schemas in einen Schema-Wert um — für beide `kind`-Richtungen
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
/// bei 'points' (Notenpunkte 15-0, KMK) ist der GRÖSSERE Wert besser (15 = Bestnote).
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
                let ord = x
                    .partial_cmp(&y)
                    .unwrap_or(Ordering::Equal);
                match self {
                    Self::Grade => ord,
                    Self::Points => ord.reverse(),
                }
            }
        }
    }
}

/// Rundung des Prozentwerts VOR der Schwellenabfrage. 'ceil' rundet auf (BW-Sonderfall:
/// 26,6 % -> 27 %), 'none' lässt den Wert unverändert.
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

/// Rundet den Prozentwert vor der Schwellenabfrage (BW: aufrunden). Nicht-endliche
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

/// Prozentwert (0..=100) aus Punktsumme und Nenner. Liefert `None`, wenn die Summe
/// oder der Nenner nicht endlich ist oder der Nenner <= 0 ist.
pub fn percent_from_points(sum_points: f64, denominator: f64) -> Option<f64> {
    if !sum_points.is_finite() || !denominator.is_finite() || denominator <= 0.0 {
        return None;
    }
    Some((sum_points / denominator * 100.0).clamp(0.0, 100.0))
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

/// Wandelt einen Prozentwert (0..=100) über die Schwellentabelle in einen Schema-Wert um.
/// `thresholds` sind `(value, min_percent)`-Paare.
///
/// Schwellenregel: Eine Zeile ist erreicht, wenn der (ggf. gerundete) Prozentwert die
/// Schwelle erreicht — bei 'points' INKLUSIV (p >= min_percent, KMK-Standard: 95 % -> 15
/// Punkte), bei 'grade' EXKLUSIV (p > min_percent), damit die Seed-Tabelle "Noten (1-6)"
/// die bisherige lineare Notenformel inkl. kaufmännischer 0,25-Rundung exakt reproduziert
/// (Halbschritt an der Grenze -> schlechtere Note, z. B. 97,5 % -> 1,25). Gewählt wird der
/// BESTE erreichte Wert (grade: kleinster, points: größter); ist keine Zeile erreicht,
/// ist der schlechteste Wert der Skala erreicht (grade: max_value, points: min_value).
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
    let p = round_percent(rounding_mode, percent.clamp(0.0, 100.0));
    let reached = |min_percent: f64| match kind {
        SchemeKind::Points => p >= min_percent - PERCENT_EPS,
        SchemeKind::Grade => p > min_percent + PERCENT_EPS,
    };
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

    /// KMK-Standardtabelle (Prozentanteil -> Notenpunkte), wie in Migration 0006 geseeded.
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

    /// Bisherige lineare Notenformel (exams: grade1_from = 40, grade6_upto = 0) mit
    /// kaufmännischer 0,25-Rundung — Referenz für die Schema-Tabelle "Noten (1-6)".
    fn legacy_grade(sum: f64) -> f64 {
        let t = ((40.0 - sum) / 40.0).clamp(0.0, 1.0);
        let g = 1.0 + 5.0 * t;
        (g * 4.0).round() / 4.0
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
    fn kmk_points_lookup_is_inclusive_at_thresholds() {
        let t = kmk_thresholds();
        let f = |p: f64| value_from_percent(SchemeKind::Points, RoundingMode::None, 0.0, 15.0, &t, p);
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
            value_from_percent(SchemeKind::Points, RoundingMode::None, 0.0, 15.0, &t, f64::NAN),
            None
        );
    }

    #[test]
    fn bw_rounding_mode_ceil_changes_lower_thresholds() {
        let t = kmk_thresholds();
        let f = |p: f64| value_from_percent(SchemeKind::Points, RoundingMode::Ceil, 0.0, 15.0, &t, p);
        // BW-Grenzfall: 26,6 % wird auf 27 % aufgerundet -> 2 Punkte (statt 1 ohne Aufrunden).
        assert_eq!(f(26.6), Some(2.0));
        assert_eq!(f(26.0), Some(1.0)); // exakt 26 bleibt 1 Punkt
        assert_eq!(f(94.2), Some(15.0)); // ceil(94,2) = 95 -> 15 Punkte
        assert_eq!(f(94.0), Some(14.0));
        assert_eq!(f(0.0), Some(0.0));
    }

    #[test]
    fn grade_scheme_reproduces_legacy_linear_formula_exactly() {
        let t = noten_thresholds();
        let f = |p: f64| {
            value_from_percent(SchemeKind::Grade, RoundingMode::None, 1.0, 6.0, &t, p).unwrap()
        };
        // Spot-Checks gegen die bisherige Formel (40 Punkte = Note 1, 0 Punkte = Note 6).
        assert_eq!(f(100.0), 1.0);
        assert_eq!(f(97.5), 1.25); // Halbschritt an der Grenze -> schlechtere Note (wie bisher)
        assert_eq!(f(97.6), 1.0);
        assert_eq!(f(90.0), 1.5);
        assert_eq!(f(88.0), 1.5);
        assert_eq!(f(87.5), 1.75);
        assert_eq!(f(75.0), 2.25);
        assert_eq!(f(50.0), 3.5);
        assert_eq!(f(37.5), 4.25);
        assert_eq!(f(25.0), 4.75);
        assert_eq!(f(0.0), 6.0); // Fallback: schlechtester Wert
        // Äquivalenz über einen Sweep: p = sum/40*100 für sum in 0..=40 in 0,25-Schritten.
        let mut sum = 0.0;
        while sum <= 40.0 + 1e-9 {
            let p = sum / 40.0 * 100.0;
            assert_eq!(
                f(p),
                legacy_grade(sum),
                "Abweichung bei sum={sum} (p={p})"
            );
            sum += 0.25;
        }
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
    fn percent_from_points_is_sum_over_denominator() {
        assert_eq!(percent_from_points(40.0, 40.0), Some(100.0));
        assert_eq!(percent_from_points(15.0, 40.0), Some(37.5));
        assert_eq!(percent_from_points(0.0, 40.0), Some(0.0));
        // Clamping über 100 % hinaus und ungültige Nenner.
        assert_eq!(percent_from_points(45.0, 40.0), Some(100.0));
        assert_eq!(percent_from_points(5.0, 0.0), None);
        assert_eq!(percent_from_points(5.0, -1.0), None);
        assert_eq!(percent_from_points(f64::NAN, 40.0), None);
    }

    #[test]
    fn round_percent_only_ceil_rounds_up() {
        assert_eq!(round_percent(RoundingMode::None, 26.6), 26.6);
        assert_eq!(round_percent(RoundingMode::Ceil, 26.6), 27.0);
        assert_eq!(round_percent(RoundingMode::Ceil, 26.0), 26.0);
        assert!(round_percent(RoundingMode::Ceil, f64::NAN).is_nan());
    }
}
