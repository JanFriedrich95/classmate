/**
 * Umrechnung zwischen Prozent-Schwellen und absoluten Punkten für die
 * pro-Leistungs-Schwellen („Note 1 ab X“ / „Note 6 bis Y“) in den Anlege-/
 * Bearbeitungs-Dialogen. Reine Funktionen ohne Abhängigkeiten, damit sie per
 * Node-Testrunner (node --test) ohne Bundler geprüft werden können.
 *
 * Gespiegelt zu `percent_from_points` in src-tauri/src/grading.rs:
 * x Punkte = x / max_points * 100 % bzw. x % von max_points = x / 100 * max_points.
 * Gespeichert wird in der DB ausschließlich der Prozentsatz (gleiche Spalten,
 * keine Migration) — die Umrechnung ist reine Eingabe-Darstellung.
 */

/** true, wenn der Punkt-Modus nutzbar ist: max_points gesetzt und > 0. */
export function isPointsModeAvailable(maxPoints: number | null): boolean {
  return maxPoints !== null && Number.isFinite(maxPoints) && maxPoints > 0;
}

/** Prozentwert -> absolute Punkte: `percent` % von `maxPoints`. */
export function percentToPoints(percent: number, maxPoints: number): number {
  return (percent / 100) * maxPoints;
}

/**
 * Absolute Punkte -> Prozentwert: `points / maxPoints * 100`.
 * Liefert null bei ungültigem Nenner (maxPoints nicht gesetzt/<= 0) oder nicht-endlicher
 * Punktzahl — gespiegelt zu `percent_from_points` (None bei Nenner <= 0).
 */
export function pointsToPercent(points: number, maxPoints: number): number | null {
  if (!Number.isFinite(points) || !Number.isFinite(maxPoints) || maxPoints <= 0) return null;
  return (points / maxPoints) * 100;
}
