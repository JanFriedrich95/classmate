/**
 * Unit-Tests für die Umrechnungstabellen-Logik des Notenschema-Dialogs
 * (grading-scheme-form.ts): deterministische Wertelisten (Index-Arithmetik, best-first),
 * kanonische Wert-Schlüssel, Erhalt von Prozentwerten bei Metadaten-Änderung,
 * „Neu berechnen“ (lineare 95/0-Interpolation, strikt monoton) und Paste-Verteilung.
 *
 * Lauf: pnpm test  (node --test "src/lib/*.test.ts")
 */
import {
  BEST_PERCENT,
  MAX_TABLE_ROWS,
  WORST_PERCENT,
  canonicalValueKey,
  distributeIntoEmptyCells,
  linearPercent,
  parsePastedNumbers,
  recalculateRows,
  rowsFromValues,
  scaleErrorOf,
  tableRowCount,
  tableValues,
  type PercentRow,
} from "./grading-scheme-form.ts";

let failures = 0;

function check(name: string, condition: boolean, detail = ""): void {
  if (!condition) {
    failures++;
    console.error(`FAIL: ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function eqNum(name: string, actual: number | null, expected: number | null): void {
  const ok =
    actual === null
      ? expected === null
      : expected !== null && Number.isFinite(actual) && Math.abs(actual - expected) < 1e-9;
  check(name, ok, `expected ${expected}, got ${actual}`);
}

function eqStr(name: string, actual: string, expected: string): void {
  check(name, actual === expected, `expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
}

function eqArr(name: string, actual: unknown[], expected: unknown[]): void {
  const ok =
    actual.length === expected.length &&
    actual.every((a, i) => (typeof a === "number" && typeof expected[i] === "number" ? Math.abs(a - (expected[i] as number)) < 1e-9 : a === expected[i]));
  check(name, ok, `expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
}

/** Prozentwert einer Zeile als Zahl (Text ist deutsch formatiert). */
function pct(row: PercentRow): number {
  return Number(row.text.replace(",", "."));
}

// --- Reproduktionsfall: points 1–10, Schritt 0,5 -> 19 Zeilen, 10 -> 1, 95 -> 0, strikt monoton ---
{
  const values = tableValues(1, 10, 0.5, "points");
  eqNum("points 1–10/0,5: 19 Zeilen", values.length, 19);
  eqArr("points 1–10/0,5: Werte absteigend 10 -> 1", values, [
    10, 9.5, 9, 8.5, 8, 7.5, 7, 6.5, 6, 5.5, 5, 4.5, 4, 3.5, 3, 2.5, 2, 1.5, 1,
  ]);
  const rows = recalculateRows(rowsFromValues(values));
  eqNum("points: bester Wert 10 -> 95 %", pct(rows[0]), 95);
  eqNum("points: schlechtester Wert 1 -> 0 %", pct(rows[18]), 0);
  eqNum("points: Wert 5,5 (Mitte) -> 47,5 %", pct(rows[9]), 47.5);
  let strictlyMonotonic = true;
  for (let i = 1; i < rows.length; i++) {
    if (!(pct(rows[i - 1]) > pct(rows[i]))) strictlyMonotonic = false;
  }
  check("points: Prozentwerte strikt monoton fallend (kein V-Verlauf)", strictlyMonotonic);
  // Jede Zeile eindeutiger Prozentwert.
  check(
    "points: alle Prozentwerte eindeutig",
    new Set(rows.map((r) => r.text)).size === rows.length,
  );
}

// --- grade 1–6, Schritt 0,25: 21 Zeilen aufsteigend 1 -> 6, 95 -> 0 ---
{
  const values = tableValues(1, 6, 0.25, "grade");
  eqNum("grade 1–6/0,25: 21 Zeilen", values.length, 21);
  eqNum("grade: erster Wert 1", values[0], 1);
  eqNum("grade: letzter Wert 6", values[20], 6);
  let ascending = true;
  for (let i = 1; i < values.length; i++) if (!(values[i] > values[i - 1])) ascending = false;
  check("grade: Werte streng aufsteigend", ascending);
  const rows = recalculateRows(rowsFromValues(values));
  eqNum("grade: Note 1 -> 95 %", pct(rows[0]), 95);
  eqNum("grade: Note 6 -> 0 %", pct(rows[20]), 0);
  let strictlyMonotonic = true;
  for (let i = 1; i < rows.length; i++) {
    if (!(pct(rows[i - 1]) > pct(rows[i]))) strictlyMonotonic = false;
  }
  check("grade: Prozentwerte strikt monoton fallend", strictlyMonotonic);
}

// --- Erhalt: Metadaten-Änderung Schritt 1 -> 0,5 erhält Prozentwerte am selben Wert-Schlüssel ---
{
  const coarse = rowsFromValues(tableValues(1, 10, 1, "points"));
  const edited = coarse.map((r) => ({ ...r, text: r.value === 10 ? "90" : r.value === 1 ? "5" : r.text }));
  const fine = rowsFromValues(tableValues(1, 10, 0.5, "points"), edited);
  eqNum("Erhalt: 19 Zeilen nach Schritt-Wechsel", fine.length, 19);
  eqStr("Erhalt: Wert 10 behält 90", fine.find((r) => r.key === "10")!.text, "90");
  eqStr("Erhalt: Wert 1 behält 5", fine.find((r) => r.key === "1")!.text, "5");
  eqStr("Erhalt: neue Zeile 9,5 bleibt leer", fine.find((r) => r.key === "9,5" || r.key === "9.5")!.text, "");
  const emptyNew = fine.filter((r) => !["10", "1"].includes(r.key));
  check("Erhalt: alle neuen Zeilen leer", emptyNew.every((r) => r.text === ""));
}

// --- Neu berechnen überschreibt alle Zellen inkl. Nutzer-Eingaben ---
{
  const values = tableValues(1, 10, 0.5, "points");
  const edited = rowsFromValues(values).map((r) => ({ ...r, text: "42" }));
  const recalculated = recalculateRows(edited);
  // Text ist auf 2 Nachkommastellen formatiert -> Toleranz halber Rundungs-Schritt.
  check(
    "Neu berechnen: überschreibt gesetzte Zellen",
    recalculated.every((r, i) => Math.abs(pct(r) - linearPercent(i, recalculated.length)) <= 0.005),
  );
  eqNum("Neu berechnen: 10 -> 95", pct(recalculated[0]), BEST_PERCENT);
  eqNum("Neu berechnen: 1 -> 0", pct(recalculated[18]), WORST_PERCENT);
}

// --- Teilbarkeit (Spiegel von valid_scheme_input im Backend): (max-min) muss glatt durch step teilbar sein ---
{
  check(
    "0–10/3: Teilbarkeitsfehler (Wortlaut wie Backend)",
    (scaleErrorOf(0, 10, 3) ?? "").includes("glatt durch die Schrittweite teilbar"),
  );
  check("1–10/4: Teilbarkeitsfehler", (scaleErrorOf(1, 10, 4) ?? "").includes("glatt durch die Schrittweite teilbar"));
  check("1–10/3: 9/3 = 3 glatt teilbar -> kein Fehler", scaleErrorOf(1, 10, 3) === null);
  check("1–10/0,5: teilbar -> kein Fehler", scaleErrorOf(1, 10, 0.5) === null);
  check("0–99/1: teilbar -> kein Fehler", scaleErrorOf(0, 99, 1) === null);
  check("1–6/0,25: teilbar -> kein Fehler (Dialog-Vorbelegung)", scaleErrorOf(1, 6, 0.25) === null);
}

// --- tableRowCount/tableValues nur für gültige (teilbare) Eingaben dokumentiert ---
{
  check("0–12/3: gültige Eingabe", scaleErrorOf(0, 12, 3) === null);
  eqNum("0–12/3: Zeilenzahl = 12/3+1 = 5", tableRowCount(0, 12, 3), 5);
  eqArr("0–12/3 points: 12, 9, 6, 3, 0", tableValues(0, 12, 3, "points"), [12, 9, 6, 3, 0]);
  check("1–10/0,5: gültige Eingabe", scaleErrorOf(1, 10, 0.5) === null);
  eqNum("1–10/0,5: Zeilenzahl = 18+1 = 19", tableRowCount(1, 10, 0.5), 19);
}

// --- Obergrenze 100 Zeilen ---
{
  eqNum("0–99/1: 100 Zeilen erlaubt", tableRowCount(0, 99, 1), MAX_TABLE_ROWS);
  eqNum("0–100/1: 101 Zeilen", tableRowCount(0, 100, 1), 101);
  check("0–100/1: Fehler ‚Zu viele Stufen‘", (scaleErrorOf(0, 100, 1) ?? "").includes("Zu viele Stufen"));
  check("min >= max: Fehler", scaleErrorOf(6, 1, 0.25) !== null);
  check("step <= 0: Fehler", scaleErrorOf(1, 6, 0) !== null);
}

// --- Kanonische Schlüssel: Epsilon-Rundung, nie roher f64 ---
{
  eqStr("0,1+0,2 -> „0.3“", canonicalValueKey(0.1 + 0.2), "0.3");
  eqStr("1 + 18*0,5 -> „10“", canonicalValueKey(1 + 18 * 0.5), "10");
  // Gespeicherte Backend-Werte mit Fließkomma-Rauschen matchen generierte Werte.
  const generated = rowsFromValues(tableValues(1, 10, 0.5, "points"));
  const stored = [{ value: 0.1 + 0.2 + 9.7, text: "77" }]; // ~10 mit Rauschen
  const mapped = rowsFromValues(tableValues(1, 10, 0.5, "points"), stored);
  eqStr("gespeicherter Wert mit f64-Rauschen mappt auf Wert 10", mapped[0].text, "77");
  check("unpassender gespeicherter Wert (außerhalb Skala) wird verworfen", generated.every((r) => r.text === ""));
}

// --- linearPercent: Endpunkte und Monotonie ---
{
  eqNum("linearPercent(0, 19) = 95", linearPercent(0, 19), 95);
  eqNum("linearPercent(18, 19) = 0", linearPercent(18, 19), 0);
  eqNum("linearPercent(0, 1) = 95 (Einzeiler)", linearPercent(0, 1), 95);
}

// --- Paste: Parsen und Verteilen in leere Zellen ---
{
  eqArr("Paste mehrzeilig", parsePastedNumbers("95\n90\n85"), [95, 90, 85]);
  eqArr("Paste kommagetrennt mit Leerzeichen", parsePastedNumbers("95, 90, 85"), [95, 90, 85]);
  eqArr("Paste Semikolon + Dezimalkomma", parsePastedNumbers("89,5; 47,5;0"), [89.5, 47.5, 0]);
  eqArr("Paste einzelner Wert mit Dezimalkomma", parsePastedNumbers("89,5"), [89.5]);

  const rows = rowsFromValues(tableValues(1, 4, 1, "points")); // 4,3,2,1 — alle leer
  rows[1].text = "50"; // Wert 3 bereits gesetzt
  const distributed = distributeIntoEmptyCells(rows, 0, [90, 80, 70, 60]);
  eqStr("Paste: Zeile 0 (Wert 4) leer -> 90", distributed[0].text, "90");
  eqStr("Paste: Zeile 1 (Wert 3) nicht leer -> bleibt 50", distributed[1].text, "50");
  eqStr("Paste: Zeile 2 (Wert 2) leer -> 80", distributed[2].text, "80");
  eqStr("Paste: Zeile 3 (Wert 1) leer -> 70, vierter Wert verfällt", distributed[3].text, "70");
}

if (failures > 0) {
  throw new Error(`grading-scheme-form: ${failures} Check(s) fehlgeschlagen`);
}
console.log("grading-scheme-form.test.ts: alle Checks ok");
