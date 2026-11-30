/**
 * Sitzungslokale UI-Präferenz für die Eingabeeinheit der Benotungsschwellen
 * („Prozent“ vs. „Punkte“) in den Anlege-/Bearbeitungs-Dialogen der Leistungen.
 *
 * Bewusst NICHT persistiert (kein localStorage, keine DB): Nach dem App-Neustart gilt
 * wieder „Prozent“. Modul-Level-$state — die Präferenz gilt app-weit für alle Dialoge
 * der laufenden Sitzung („zuletzt genutzter Modus“ beim erneuten Öffnen).
 */
export type ThresholdUnitMode = "percent" | "points";

let current = $state<ThresholdUnitMode>("percent");

export function getThresholdUnitMode(): ThresholdUnitMode {
  return current;
}

export function setThresholdUnitMode(mode: ThresholdUnitMode): void {
  current = mode;
}
