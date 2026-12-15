// Reine Logik für den Anlegen-/Bearbeiten-Dialog der Notenschemata
// (src/lib/components/config/grading-schemes-section.svelte): Erzeugung der Zeilen der
// Umrechnungstabelle, kanonische Wert-Schlüssel, Erhalt bestehender Prozentwerte bei
// Metadaten-Änderungen, lineare Neu-Berechnung (bester Wert 95 %, schlechtester 0 %) und
// das Verteilen eingefügter Wertelisten in leere Zellen. Ausgelagert aus der Komponente,
// damit sie unit-testbar ist (siehe grading-scheme-form.test.ts).

import type { SchemeKind } from "$lib/ipc";
import { formatNumDe } from "./grading-model.ts";

/** Maximale Zeilenzahl der Umrechnungstabelle (darüber Formularfehler „Zu viele Stufen“). */
export const MAX_TABLE_ROWS = 100;

/** Prozentwert des besten Skalenwerts bei „Neu berechnen“. */
export const BEST_PERCENT = 95;

/** Prozentwert des schlechtesten Skalenwerts bei „Neu berechnen“. */
export const WORST_PERCENT = 0;

/** Eine Zeile der Umrechnungstabelle: Skalenwert plus Prozent-Entwurf (leer = offen). */
export interface PercentRow {
  value: number;
  /** Kanonischer Schlüssel des Werts (Epsilon-Rundung, nie roher f64 als Key). */
  key: string;
  text: string;
}

/**
 * Kanonischer Schlüssel eines Skalenwerts: Epsilon-Rundung auf 10 Nachkommastellen
 * (wie in grading-model.ts), als String — nie der rohe f64 als Objekt-/Map-Key.
 */
export function canonicalValueKey(value: number): string {
  return String(Number(value.toFixed(10)));
}

/**
 * Zeilenzahl der Tabelle: n = round((max - min) / step) + 1. Der letzte Wert ist
 * min + (n-1)*step — bei nicht glatt teilbarem Abstand entsteht KEINE Phantom-Zeile
 * jenseits von max (z. B. 1–10 mit Schritt 3: 10, 7, 4, 1).
 */
export function tableRowCount(min: number, max: number, step: number): number {
  return Math.round((max - min) / step) + 1;
}

/**
 * Skalenprüfung für die Tabelle: min < max, Schritt > 0, (max - min) glatt durch step
 * teilbar, höchstens MAX_TABLE_ROWS Zeilen.
 *
 * BEWUSSTER SPIEGEL der Backend-Validierung valid_scheme_input
 * (src-tauri/src/commands/mod.rs): Bei Änderung der Backend-Regel BEIDE Stellen anpassen.
 * Die Teilbarkeitsprüfung samt Toleranz 1e-6 und Fehlerwortlaut ist identisch zum Backend,
 * damit der Dialog den Fehler inline anzeigt statt erst beim Speichern zu scheitern.
 */
export function scaleErrorOf(min: number, max: number, step: number): string | null {
  if (!(min < max)) return "Der Minimalwert muss kleiner als der Maximalwert sein.";
  if (!(step > 0)) return "Die Schrittweite muss größer als 0 sein.";
  const steps = (max - min) / step;
  if (Math.abs(steps - Math.round(steps)) > 1e-6) {
    return "Der Abstand von Minimal- zu Maximalwert muss glatt durch die Schrittweite teilbar sein.";
  }
  if (tableRowCount(min, max, step) > MAX_TABLE_ROWS) return `Zu viele Stufen (max. ${MAX_TABLE_ROWS}).`;
  return null;
}

/**
 * Werte der Skala als best-first sortierte Liste (grade: aufsteigend, points: absteigend).
 * Index-Arithmetik value = min + i * step mit Epsilon-Rundung — NIE wiederholte
 * Fließkomma-Akkumulation.
 */
export function tableValues(min: number, max: number, step: number, kind: SchemeKind): number[] {
  const n = tableRowCount(min, max, step);
  const values: number[] = [];
  for (let i = 0; i < n; i++) {
    values.push(Number((min + i * step).toFixed(10)));
  }
  values.sort((a, b) => (kind === "grade" ? a - b : b - a));
  return values;
}

/**
 * Linearer Prozentwert der i-ten Zeile (best-first): bester Wert (Index 0) = 95 %,
 * schlechtester (Index count-1) = 0 %, dazwischen streng monoton linear.
 */
export function linearPercent(index: number, count: number): number {
  if (count <= 1) return BEST_PERCENT;
  return BEST_PERCENT + ((WORST_PERCENT - BEST_PERCENT) * index) / (count - 1);
}

/**
 * Baut die Tabellenzeilen zu einer Wertliste. Bestehende Prozent-Entwürfe werden über den
 * kanonischen Wert-Schlüssel erhalten (eine nicht-leere Zelle wird NIE überschrieben);
 * neue Zeilen bleiben leer. Gespeicherte Schwellen außerhalb der Skala matchen keinen
 * Schlüssel und werden verworfen; fehlende Werte bleiben leer.
 */
export function rowsFromValues(values: number[], prev?: { value: number; text: string }[]): PercentRow[] {
  const prevByKey = new Map<string, string>();
  for (const p of prev ?? []) {
    if (p.text.trim() === "") continue;
    const key = canonicalValueKey(p.value);
    if (!prevByKey.has(key)) prevByKey.set(key, p.text);
  }
  return values.map((v) => {
    const key = canonicalValueKey(v);
    return { value: v, key, text: prevByKey.get(key) ?? "" };
  });
}

/**
 * „Neu berechnen“: füllt ALLE Prozentzellen neu mit der linearen Interpolation
 * (bester Wert 95 %, schlechtester 0 %) — überschreibt auch vom Nutzer gesetzte Werte.
 */
export function recalculateRows(rows: PercentRow[]): PercentRow[] {
  const n = rows.length;
  return rows.map((row, i) => ({ ...row, text: formatNumDe(linearPercent(i, n), 2) }));
}

/**
 * Zerlegt eingefügten Text in eine Wertliste: Zeilenumbrüche und Semikolons trennen immer;
 * Kommas trennen nur, wenn Leerzeichen folgen/vorausgehen („95, 90, 85“), sonst gelten sie als
 * Dezimalkomma („89,72“). Leerzeichen trennen ebenfalls. Ungültige Tokens werden verworfen.
 */
export function parsePastedNumbers(raw: string): number[] {
  const out: number[] = [];
  for (const line of raw.split(/[\n\r;]+/)) {
    const commaParts = line.split(/,(?=\s)|(?<=\s),/).filter((s) => s.trim() !== "");
    const tokens = commaParts.length > 1 ? commaParts : line.split(/\s+/).filter((s) => s !== "");
    for (const t of tokens) {
      const n = Number(t.trim().replace(",", "."));
      if (Number.isFinite(n)) out.push(n);
    }
  }
  return out;
}

/**
 * Verteilt eingefügte Werte ab Zeile `startIndex` nach unten — nur in leere Prozentzellen,
 * nicht-leere Zellen werden übersprungen. Werte ohne freie Zielzelle verfallen.
 */
export function distributeIntoEmptyCells(rows: PercentRow[], startIndex: number, values: number[]): PercentRow[] {
  const next = rows.map((r) => ({ ...r }));
  let vi = 0;
  for (let i = Math.max(0, startIndex); i < next.length && vi < values.length; i++) {
    if (next[i].text.trim() === "") {
      next[i].text = formatNumDe(values[vi], 4);
      vi++;
    }
  }
  return next;
}
