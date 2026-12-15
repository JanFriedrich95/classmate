//! Reine Statistik-Funktionen für die Kennzahlen der Leistungs-Detailansicht
//! (Commands `exam_statistics` / `task_statistics`). Kein DB- oder State-Zugriff —
//! die Commands in `super` (mod.rs) lesen die Daten und rufen nur diese Funktionen auf.

use std::cmp::Ordering;

use crate::grading::{InputMode, RoundingMode, SchemeKind, effective_max_points, value_from_percent};

use super::{ExamStatistics, ProgressInfo, TaskStatistics};

/// Epsilon für Vergleiche an der Bestehensgrenze (Fließkomma-Rauschen).
const EPS: f64 = 1e-9;

/// Rundet `value` kaufmännisch (halbe Werte vom Nullpunkt weg, wie `f64::round`) auf das
/// Schritt-Raster `step` des Schemas (z. B. 0,25-Schritte bei Noten 1-6). Ungültige
/// Parameter (step <= 0, nicht-endliche Werte) liefern den Eingabewert unverändert.
pub fn round_to_step(step: f64, value: f64) -> f64 {
    if !step.is_finite() || step <= 0.0 || !value.is_finite() {
        return value;
    }
    (value / step).round() * step
}

/// Arithmetisches Mittel; `None` bei leerer Liste oder nicht-endlicher Summe.
pub fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let m = values.iter().sum::<f64>() / values.len() as f64;
    m.is_finite().then_some(m)
}

/// Median; bei gerader Anzahl der Mittelwert der beiden mittleren Werte.
/// `None` bei leerer Liste. Sortiert eine Kopie, der Aufrufer-Slice bleibt unverändert.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let n = sorted.len();
    let m = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    m.is_finite().then_some(m)
}

/// Standardabweichung als Stichprobenschätzer (n-1). `None` bei weniger als 2 Werten
/// (bei genau einer Note ist die Stichprobenvarianz nicht definiert).
pub fn sample_std_dev(values: &[f64]) -> Option<f64> {
    let n = values.len();
    if n < 2 {
        return None;
    }
    let m = mean(values)?;
    let ss: f64 = values.iter().map(|v| (v - m) * (v - m)).sum();
    let var = ss / (n - 1) as f64;
    (var.is_finite() && var >= 0.0).then_some(var.sqrt())
}

/// Bestehensgrenze aus dem aktiven Notenschema: der Schema-Wert, den das Schema bei
/// exakt 40 % der Maximalpunktzahl vergibt (über dessen Schwellentabelle, nicht hart
/// kodiert — Seed „Noten (1-6)“ und die Punkte-Schemata liefern beide 4,0). Liefert `None` nur bei
/// nicht-endlichem Prozentwert (fachlich ausgeschlossen).
pub fn pass_threshold(
    kind: SchemeKind,
    rounding_mode: RoundingMode,
    min_value: f64,
    max_value: f64,
    thresholds: &[(f64, f64)],
) -> Option<f64> {
    value_from_percent(kind, rounding_mode, min_value, max_value, thresholds, 40.0)
}

/// Besteht `value` an der Bestehensgrenze `threshold`? Richtung über `kind`:
/// 'grade' (kleiner ist besser): value <= threshold; 'points' (größer ist besser):
/// value >= threshold.
pub fn is_passing(kind: SchemeKind, threshold: f64, value: f64) -> bool {
    match kind {
        SchemeKind::Grade => value <= threshold + EPS,
        SchemeKind::Points => value >= threshold - EPS,
    }
}

/// Anteil der Werte, die an der Bestehensgrenze bestehen (0..=1); `None` bei leerer Liste.
pub fn pass_rate(kind: SchemeKind, threshold: f64, values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let passed = values
        .iter()
        .filter(|v| is_passing(kind, threshold, **v))
        .count();
    Some(passed as f64 / values.len() as f64)
}

/// Verhältnis `numerator / denominator`; `None` bei nicht-endlichen Werten oder
/// Nenner <= 0 (keine Division durch Null, keine NaN-Ergebnisse).
pub fn ratio(numerator: f64, denominator: f64) -> Option<f64> {
    if !numerator.is_finite() || !denominator.is_finite() || denominator <= 0.0 {
        return None;
    }
    let r = numerator / denominator;
    r.is_finite().then_some(r)
}

/// Korrigierte punktbiseriale Korrelation (Trennschärfe mit part-whole-Korrektur):
/// Pearson-Korrelation zwischen den Punkten der Aufgabe `x` und der Restpunktzahl
/// `y` (Gesamtpunktzahl OHNE diese Aufgabe). `x` und `y` müssen gleich lang sein;
/// es werden die ersten `min(len)` Paare verwendet.
/// `None` bei weniger als 2 gültigen Paaren oder wenn eine der beiden Variablen
/// Varianz 0 hat (alle identischen Werte) — der Korrelationskoeffizient ist dann
/// undefiniert.
pub fn point_biserial(x: &[f64], y: &[f64]) -> Option<f64> {
    let n = x.len().min(y.len());
    if n < 2 {
        return None;
    }
    let mx = mean(&x[..n])?;
    let my = mean(&y[..n])?;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for i in 0..n {
        let dx = x[i] - mx;
        let dy = y[i] - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    let denom = (sxx * syy).sqrt();
    if !denom.is_finite() || denom <= 0.0 {
        return None;
    }
    let r = sxy / denom;
    r.is_finite().then_some(r.clamp(-1.0, 1.0))
}

/// Eingabe für `compute_exam_statistics` — vom Command aus DB-Zellen befüllt.
pub struct ExamStatisticsInput {
    /// Rohwerte `grades.value` (NOT NULL) der Arbeit, ungerundet.
    pub raw_grades: Vec<f64>,
    /// Skala und Schwellen des aktiven Notenschemas der Klasse.
    pub kind: SchemeKind,
    pub rounding_mode: RoundingMode,
    pub min_value: f64,
    pub max_value: f64,
    pub step: f64,
    /// Schwellentabelle des Schemas (Basis der Bestehensgrenze).
    pub scheme_thresholds: Vec<(f64, f64)>,
    /// Effektive Schwellentabelle inkl. pro-Leistungs-Overrides (Basis von
    /// grade_at_half_points — dieselbe Umrechnung wie die Schüler-Noten).
    pub effective_thresholds: Vec<(f64, f64)>,
    pub input_mode: InputMode,
    /// Summe der Maximumpunkte aller Aufgaben (0.0 bei keiner Aufgabe).
    pub tasks_max_sum: f64,
    /// Hat die Arbeit mindestens eine Aufgabe?
    pub has_tasks: bool,
    /// Schülerzahl der Klasse (Nenner des Erfassungsfortschritts).
    pub total_students: usize,
    /// Schüler mit stehender Note (value NOT NULL) für diese Arbeit.
    pub recorded: usize,
    /// Summe aller erreichten Punkte aller erfassten Schüler (task_points dieser Arbeit).
    pub earned_points_sum: f64,
    /// Schüler mit mindestens einem Punktewert in dieser Arbeit.
    pub students_with_any_points: usize,
}

/// Berechnet alle Kennzahlen einer Leistung aus den Roheingaben (rein, kein I/O).
///
/// Notenbasis sind die auf das Schema-Raster (z. B. 0,25-Schritte) gerundeten Noten.
/// Bei Arbeiten ohne Aufgaben sind `max_points`, `grade_at_half_points` und
/// `overall_solution_rate` immer `None`; die übrigen Kennzahlen entstehen aus den
/// Direktnoten. Bei keiner vergebenen Note sind alle Noten-Kennzahlen `None`.
pub fn compute_exam_statistics(input: &ExamStatisticsInput) -> ExamStatistics {
    let grades: Vec<f64> = input
        .raw_grades
        .iter()
        .map(|v| round_to_step(input.step, *v))
        .collect();
    let grade_average = mean(&grades);
    let grade_median = median(&grades);
    let pass = pass_threshold(
        input.kind,
        input.rounding_mode,
        input.min_value,
        input.max_value,
        &input.scheme_thresholds,
    )
    .and_then(|t| pass_rate(input.kind, t, &grades));
    let grade_std_dev = sample_std_dev(&grades);
    // Nenner der Punkt-Kennzahlen: immer die Summe der Aufgaben-Maxima
    // (effective_max_points) — konsistent zur serverseitigen Notenberechnung.
    let max_points = if input.has_tasks {
        effective_max_points(input.tasks_max_sum)
    } else {
        None
    };
    // „Note bei 50 %“ über dieselbe Umrechnung wie die Schüler-Noten (effektive
    // Schwellen); nur im Punkte-Modus mit Aufgaben (wie exam_point_overview).
    let grade_at_half_points = if input.input_mode == InputMode::Points {
        max_points.and_then(|_| {
            value_from_percent(
                input.kind,
                input.rounding_mode,
                input.min_value,
                input.max_value,
                &input.effective_thresholds,
                50.0,
            )
        })
    } else {
        None
    };
    let overall_solution_rate = if input.has_tasks {
        ratio(
            input.earned_points_sum,
            input.tasks_max_sum * input.students_with_any_points as f64,
        )
    } else {
        None
    };
    ExamStatistics {
        grade_average,
        grade_median,
        pass_rate: pass,
        grade_std_dev,
        grade_at_half_points,
        max_points,
        progress: ProgressInfo {
            recorded: input.recorded,
            total: input.total_students,
        },
        overall_solution_rate,
    }
}

/// Eingabe für `compute_task_statistics` — pro Aufgabe vom Command befüllt.
pub struct TaskStatisticsInput {
    /// Maximumpunkte der Aufgabe.
    pub task_max_points: f64,
    /// Summe der Maximumpunkte aller Aufgaben der Arbeit.
    pub tasks_max_sum: f64,
    /// (Punkte dieser Aufgabe, Restpunktzahl = Gesamtpunktzahl ohne diese Aufgabe)
    /// je Schüler mit erfasstem Punktwert für DIESE Aufgabe. Schüler ohne Punktwert
    /// für diese Aufgabe fehlen hier ganz (kein Null-Punkte-Substitut).
    pub pairs: Vec<(f64, f64)>,
}

/// Berechnet die Kennzahlen einer Aufgabe (rein, kein I/O). `solution_rate` ist
/// `None`, wenn kein Schüler einen Punktwert für diese Aufgabe hat; `discrimination`
/// ist `None` bei undefinierten Fällen (Varianz 0, < 2 Paare) — die UI blendet sie
/// unter 10 Schülern ohnehin aus.
pub fn compute_task_statistics(input: &TaskStatisticsInput) -> TaskStatistics {
    let n = input.pairs.len();
    let earned: f64 = input.pairs.iter().map(|(x, _)| x).sum();
    let solution_rate = ratio(earned, input.task_max_points * n as f64);
    let xs: Vec<f64> = input.pairs.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = input.pairs.iter().map(|(_, y)| *y).collect();
    let discrimination = point_biserial(&xs, &ys);
    let weight = ratio(input.task_max_points, input.tasks_max_sum);
    TaskStatistics {
        solution_rate,
        discrimination,
        weight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seed-Tabelle "Noten (1-6)" (min 1, max 6, Schritt 0,25), wie in Migration 0006 geseeded.
    fn noten_thresholds() -> Vec<(f64, f64)> {
        (0..=20)
            .map(|i| {
                let v = 6.0 - i as f64 * 0.25;
                (v, (i as f64 * 5.0 - 2.5).max(0.0))
            })
            .collect()
    }

    /// Standardtabelle 0-15 Punkte, wie in Migration 0006 geseeded.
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

    /// Minimale ExamStatisticsInput-Hilfe: Noten-Schema, 40 Punkte Max, sonst leer.
    fn noten_input(raw_grades: Vec<f64>) -> ExamStatisticsInput {
        ExamStatisticsInput {
            raw_grades,
            kind: SchemeKind::Grade,
            rounding_mode: RoundingMode::None,
            min_value: 1.0,
            max_value: 6.0,
            step: 0.25,
            scheme_thresholds: noten_thresholds(),
            effective_thresholds: noten_thresholds(),
            input_mode: InputMode::Points,
            tasks_max_sum: 40.0,
            has_tasks: true,
            total_students: 5,
            recorded: 0,
            earned_points_sum: 0.0,
            students_with_any_points: 0,
        }
    }

    #[test]
    fn round_to_step_rounds_half_away_from_zero() {
        assert_eq!(round_to_step(0.25, 2.3), 2.25);
        assert_eq!(round_to_step(0.25, 2.375), 2.5); // 9,5 -> 10 -> 2,5
        assert_eq!(round_to_step(0.25, 2.2), 2.25);
        assert_eq!(round_to_step(0.25, 4.0), 4.0);
        assert_eq!(round_to_step(1.0, 7.5), 8.0);
        // Ungültige Parameter liefern den Wert unverändert.
        assert_eq!(round_to_step(0.0, 2.3), 2.3);
        assert!(round_to_step(0.25, f64::NAN).is_nan());
    }

    #[test]
    fn mean_and_median_of_basic_lists() {
        assert_eq!(mean(&[]), None);
        assert_eq!(mean(&[2.0, 4.0]), Some(3.0));
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0)); // ungerade: mittlerer Wert
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5)); // gerade: Mittel der beiden mittleren
    }

    #[test]
    fn sample_std_dev_is_n_minus_1_estimator() {
        assert_eq!(sample_std_dev(&[]), None);
        assert_eq!(sample_std_dev(&[3.0]), None); // genau eine Note: null
        // [2, 4]: Mittel 3, ss = 2, var = 2/(2-1) = 2 -> sqrt(2).
        let sd = sample_std_dev(&[2.0, 4.0]).unwrap();
        assert!((sd - 2.0_f64.sqrt()).abs() < 1e-12);
        // [1, 2, 3]: Mittel 2, ss = 2, var = 2/2 = 1 -> 1.
        assert_eq!(sample_std_dev(&[1.0, 2.0, 3.0]), Some(1.0));
    }

    #[test]
    fn pass_threshold_comes_from_scheme_not_hardcoded() {
        // Seed „Noten (1-6)“: 40 % liegt in der 4,0-Band (37,5 < 40 <= 42,5).
        let t = pass_threshold(
            SchemeKind::Grade,
            RoundingMode::None,
            1.0,
            6.0,
            &noten_thresholds(),
        );
        assert_eq!(t, Some(4.0));
        // Punktetabelle: 40 % -> exakt 4 Punkte (Grenze inklusiv).
        let p = pass_threshold(
            SchemeKind::Points,
            RoundingMode::None,
            0.0,
            15.0,
            &kmk_thresholds(),
        );
        assert_eq!(p, Some(4.0));
    }

    #[test]
    fn pass_rate_counts_grades_at_or_below_threshold() {
        // Noten 1/3/4/5/6 mit Grenze 4,0 -> 3 von 5 bestehen -> 0,6.
        let rate = pass_rate(SchemeKind::Grade, 4.0, &[1.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        assert!((rate - 0.6).abs() < 1e-12);
        assert_eq!(pass_rate(SchemeKind::Grade, 4.0, &[]), None);
        // Punkte-Schema: größer ist besser -> 4, 5 und 6 bestehen von [3,4,5,6] -> 0,75.
        let rp = pass_rate(SchemeKind::Points, 4.0, &[3.0, 4.0, 5.0, 6.0]).unwrap();
        assert!((rp - 0.75).abs() < 1e-12);
    }

    #[test]
    fn ratio_guards_zero_and_non_finite_denominator() {
        assert_eq!(ratio(1.0, 4.0), Some(0.25));
        assert_eq!(ratio(1.0, 0.0), None);
        assert_eq!(ratio(1.0, -2.0), None);
        assert_eq!(ratio(f64::NAN, 4.0), None);
    }

    #[test]
    fn point_biserial_is_pearson_between_item_and_rest() {
        // Handstichprobe part-whole (3 Schüler, 2 Aufgaben): Aufgabe A = [1,2,3],
        // Rest (Aufgabe B) = [2,4,5]. x-quer = 2, y-quer = 11/3;
        // sxy = 3, sxx = 2, syy = 14/3 -> r = 3 / sqrt(2 * 14/3) = 3 / sqrt(28/3)
        // = 3*sqrt(3)/(2*sqrt(7)) ~= 0,9819805061 (extern vorgerechnet).
        let r = point_biserial(&[1.0, 2.0, 3.0], &[2.0, 4.0, 5.0]).unwrap();
        let expected = 3.0_f64 / (28.0_f64 / 3.0).sqrt();
        assert!((r - expected).abs() < 1e-12);
        assert!((r - 0.9819805060619657).abs() < 1e-12);
        // Perfekte Korrelation / Antikorrelation.
        assert_eq!(point_biserial(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]), Some(1.0));
        assert_eq!(point_biserial(&[1.0, 2.0, 3.0], &[6.0, 4.0, 2.0]), Some(-1.0));
    }

    #[test]
    fn point_biserial_undefined_cases_are_none() {
        // Weniger als 2 Paare.
        assert_eq!(point_biserial(&[5.0], &[3.0]), None);
        assert_eq!(point_biserial(&[], &[]), None);
        // Alle identischen Aufgabenpunkte -> Varianz 0 -> null.
        assert_eq!(point_biserial(&[5.0, 5.0, 5.0], &[1.0, 2.0, 3.0]), None);
        // Alle identischen Restwerte -> Varianz 0 -> null.
        assert_eq!(point_biserial(&[1.0, 2.0, 3.0], &[7.0, 7.0, 7.0]), None);
    }

    #[test]
    fn exam_statistics_empty_exam_all_null_except_progress_total() {
        let mut input = noten_input(vec![]);
        input.recorded = 0;
        input.total_students = 5;
        let s = compute_exam_statistics(&input);
        assert_eq!(s.grade_average, None);
        assert_eq!(s.grade_median, None);
        assert_eq!(s.pass_rate, None);
        assert_eq!(s.grade_std_dev, None);
        // Mit Aufgaben: max_points und grade_at_half_points gesetzt, solution_rate null
        // (kein Schüler mit Punkten -> Nenner 0).
        assert_eq!(s.max_points, Some(40.0));
        assert_eq!(s.grade_at_half_points, Some(3.5));
        assert_eq!(s.overall_solution_rate, None);
        assert_eq!(s.progress.recorded, 0);
        assert_eq!(s.progress.total, 5);
    }

    #[test]
    fn exam_statistics_without_tasks_nulls_point_fields() {
        let mut input = noten_input(vec![2.0, 4.0]);
        input.has_tasks = false;
        input.tasks_max_sum = 0.0;
        input.recorded = 2;
        let s = compute_exam_statistics(&input);
        // Ohne Aufgaben: Punkt-Kennzahlen null, Noten-Kennzahlen aus den Direktnoten.
        assert_eq!(s.max_points, None);
        assert_eq!(s.grade_at_half_points, None);
        assert_eq!(s.overall_solution_rate, None);
        assert_eq!(s.grade_average, Some(3.0));
        assert_eq!(s.grade_median, Some(3.0));
        assert_eq!(s.progress.recorded, 2);
        assert_eq!(s.progress.total, 5);
    }

    #[test]
    fn exam_statistics_single_student_std_dev_null() {
        let mut input = noten_input(vec![3.0]);
        input.recorded = 1;
        let s = compute_exam_statistics(&input);
        assert_eq!(s.grade_average, Some(3.0));
        assert_eq!(s.grade_median, Some(3.0));
        assert_eq!(s.grade_std_dev, None); // n-1 nicht definiert
        assert_eq!(s.pass_rate, Some(1.0)); // 3,0 <= 4,0
    }

    #[test]
    fn exam_statistics_outlier_mean_and_median_differ() {
        // Ausreißer 6,0 gegen 1,0 und 2,0: Mittel 3,0, Median 2,0 — der Median reagiert
        // nicht auf den Ausreißer. (Bei exakt 2 Schülern wären Mittel und Median stets
        // identisch, daher 3 Werte.)
        let input = noten_input(vec![1.0, 2.0, 6.0]);
        let s = compute_exam_statistics(&input);
        assert_eq!(s.grade_average, Some(3.0));
        assert_eq!(s.grade_median, Some(2.0));
    }

    #[test]
    fn exam_statistics_grades_are_rounded_to_quarter_steps() {
        // Rohwert 2,3 (z. B. ungerundeter Durchschnitt) -> gerundet 2,25.
        let input = noten_input(vec![2.3, 2.3]);
        let s = compute_exam_statistics(&input);
        assert_eq!(s.grade_average, Some(2.25));
        assert_eq!(s.grade_median, Some(2.25));
    }

    #[test]
    fn exam_statistics_grade_at_half_points_uses_linear_formula() {
        // 40 Punkte Max, 50 % = 20 Punkte. Lineare Formel (wie legacy_grade):
        // t = (40-20)/40 = 0,5 -> Note 1 + 5*0,5 = 3,5 -> gerundet 3,5.
        let input = noten_input(vec![]);
        let s = compute_exam_statistics(&input);
        assert_eq!(s.grade_at_half_points, Some(3.5));
    }

    #[test]
    fn exam_statistics_pass_rate_from_scheme_threshold() {
        // Noten 1/3/4/5/6, Bestehensgrenze aus dem Schema (4,0) -> 0,6.
        let mut input = noten_input(vec![1.0, 3.0, 4.0, 5.0, 6.0]);
        input.recorded = 5;
        let s = compute_exam_statistics(&input);
        assert!((s.pass_rate.unwrap() - 0.6).abs() < 1e-12);
    }

    #[test]
    fn exam_statistics_progress_mixed_recording() {
        // 2 von 5 Noten erfasst -> recorded 2, total 5.
        let mut input = noten_input(vec![2.0, 4.0]);
        input.recorded = 2;
        input.total_students = 5;
        let s = compute_exam_statistics(&input);
        assert_eq!(s.progress.recorded, 2);
        assert_eq!(s.progress.total, 5);
    }

    #[test]
    fn exam_statistics_overall_solution_rate_excludes_students_without_points() {
        // 40 Punkte Max, 12 erreichte Punkte, 3 Schüler mit Punkten (von 5 Schülern
        // der Klasse — die 2 ohne jeden Punktewert zählen nicht in den Nenner):
        // 12 / (40 * 3) = 0,1.
        let mut input = noten_input(vec![]);
        input.earned_points_sum = 12.0;
        input.students_with_any_points = 3;
        input.total_students = 5;
        let s = compute_exam_statistics(&input);
        assert!((s.overall_solution_rate.unwrap() - 0.1).abs() < 1e-12);
        // Ohne Aufgaben -> None (Direktnoten-Arbeit).
        input.has_tasks = false;
        input.tasks_max_sum = 0.0;
        assert_eq!(compute_exam_statistics(&input).overall_solution_rate, None);
    }

    #[test]
    fn task_statistics_solution_rate_and_weight() {
        // Aufgabe mit 10 von 40 Punkten; 2 Schüler mit Werten 8 und 6:
        // solution_rate = 14 / (10 * 2) = 0,7; weight = 10/40 = 0,25.
        let input = TaskStatisticsInput {
            task_max_points: 10.0,
            tasks_max_sum: 40.0,
            pairs: vec![(8.0, 12.0), (6.0, 14.0)],
        };
        let t = compute_task_statistics(&input);
        assert!((t.solution_rate.unwrap() - 0.7).abs() < 1e-12);
        assert!((t.weight.unwrap() - 0.25).abs() < 1e-12);
        assert!(t.discrimination.is_some()); // 2 Paare, beide Varianzen > 0
    }

    #[test]
    fn task_statistics_no_points_for_task_is_null_solution_rate() {
        let input = TaskStatisticsInput {
            task_max_points: 10.0,
            tasks_max_sum: 40.0,
            pairs: vec![],
        };
        let t = compute_task_statistics(&input);
        assert_eq!(t.solution_rate, None); // kein Schüler mit Punktwert -> Nenner 0
        assert_eq!(t.discrimination, None); // < 2 Paare
        assert_eq!(t.weight, Some(0.25));
    }

    #[test]
    fn task_statistics_identical_task_points_null_discrimination() {
        // Alle Schüler haben identische Punkte in dieser Aufgabe -> Varianz 0 -> null.
        let input = TaskStatisticsInput {
            task_max_points: 10.0,
            tasks_max_sum: 40.0,
            pairs: vec![(5.0, 10.0), (5.0, 12.0), (5.0, 11.0)],
        };
        let t = compute_task_statistics(&input);
        assert_eq!(t.discrimination, None);
        assert!(t.solution_rate.is_some());
    }

    #[test]
    fn task_statistics_single_student_null_discrimination() {
        let input = TaskStatisticsInput {
            task_max_points: 10.0,
            tasks_max_sum: 40.0,
            pairs: vec![(7.0, 13.0)],
        };
        let t = compute_task_statistics(&input);
        assert_eq!(t.discrimination, None); // nur 1 gültiges Paar
        assert!((t.solution_rate.unwrap() - 0.7).abs() < 1e-12);
    }

    #[test]
    fn task_statistics_part_whole_correction_sample() {
        // 3 Schüler, 2 Aufgaben (A: 10 max, B: 30 max). Punkte A = [1,2,3],
        // Rest = B = [2,4,5] -> r = 3/sqrt(28/3) ~= 0,9819805061 (siehe point_biserial-Test).
        let input = TaskStatisticsInput {
            task_max_points: 10.0,
            tasks_max_sum: 40.0,
            pairs: vec![(1.0, 2.0), (2.0, 4.0), (3.0, 5.0)],
        };
        let t = compute_task_statistics(&input);
        let expected = 3.0_f64 / (28.0_f64 / 3.0).sqrt();
        assert!((t.discrimination.unwrap() - expected).abs() < 1e-12);
    }
}
