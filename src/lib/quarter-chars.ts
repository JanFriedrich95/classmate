/**
 * Konfigurierbare Viertelschritt-Zeichen für die Punkte-/Noteneingabe (Teil B der
 * Schnellerfassung). Reine Funktionen ohne Abhängigkeiten, damit sie per Node-Testrunner
 * (node --test) ohne Bundler geprüft werden können — gespiegelt zu den Defaults in
 * Migration 0016 (src-tauri/src/migrations.rs) und den app_settings-Keys.
 *
 * Semantik: Tippt der Nutzer in eine Rasterzelle einen Wert und danach eines der Zeichen,
 * wird der Nachkommaanteil gesetzt („2“ + Zeichen für x,25 -> „2,25“; ohne Ziffer ->
 * „0,25“). Wiederholtes Tippen desselben Zeichens ändert nichts (idempotent). Das Komma
 * bleibt für freie Dezimalwerte reserviert und wird von dieser Logik nie angerührt.
 */

// Import-Pfad in Tests mit .ts-Endung (wie sortStudents.ts), damit `pnpm test` das File
// direkt mit Node laden kann.

/** Die drei Viertelschritte. */
export type QuarterStep = "step25" | "step50" | "step75";

export const QUARTER_STEPS: readonly QuarterStep[] = ["step25", "step50", "step75"];

/** app_settings-Keys je Schritt (Migration 0016). */
export const QUARTER_CHAR_KEYS: Record<QuarterStep, string> = {
  step25: "quarter_char_25",
  step50: "quarter_char_50",
  step75: "quarter_char_75",
};

/** Defaults (gespiegelt zu Migration 0016): x,25 = „#“, x,5 = „.“, x,75 = „^“. */
export const DEFAULT_QUARTER_CHARS: Record<QuarterStep, string> = {
  step25: "#",
  step50: ".",
  step75: "^",
};

export type QuarterChars = Record<QuarterStep, string>;

/** Nachkomma-Anteil je Schritt als String („25“ / „5“ / „75“) für die Draft-Anzeige mit Komma. */
const QUARTER_FRACTION: Record<QuarterStep, string> = {
  step25: "25",
  step50: "5",
  step75: "75",
};

/**
 * Validiert ein einzelnes Zeichen: genau EIN druckbares Zeichen (ein Codepoint), keine
 * Ziffer und kein Komma. Liefert null bei gültigem Zeichen, sonst eine Fehlermeldung.
 */
export function validateQuarterChar(char: string): string | null {
  const points = [...char];
  if (points.length !== 1) {
    return "Es muss genau ein Zeichen eingegeben werden.";
  }
  const c = points[0];
  if (c >= "0" && c <= "9") {
    return "Ziffern sind als Viertelschritt-Zeichen nicht erlaubt.";
  }
  if (c === ",") {
    return "Das Komma ist reserviert für freie Dezimalwerte und nicht als Zeichen erlaubt.";
  }
  if (c === " " || c === "\t") {
    return "Leerzeichen sind als Zeichen nicht erlaubt.";
  }
  return null;
}

/**
 * Validiert die drei Zeichen gegeneinander: sie müssen paarweise verschieden sein.
 * Liefert null bei gültiger Kombination, sonst eine Fehlermeldung.
 */
export function validateQuarterCharsDistinct(chars: QuarterChars): string | null {
  const seen = new Map<string, QuarterStep>();
  for (const step of QUARTER_STEPS) {
    const c = chars[step];
    const other = seen.get(c);
    if (other !== undefined) {
      return `Das Zeichen „${c}“ ist bereits für ${labelOf(other)} vergeben — die drei Zeichen müssen verschieden sein.`;
    }
    seen.set(c, step);
  }
  return null;
}

/** Label je Schritt für UI-Texte („x,25“ usw.). */
export function labelOf(step: QuarterStep): string {
  return step === "step25" ? "x,25" : step === "step50" ? "x,5" : "x,75";
}

/**
 * Wendet ein Viertelschritt-Zeichen auf den aktuellen Zellen-Entwurf an und liefert den
 * neuen Entwurf (deutsches Komma) zurück: „2“ + step25 -> „2,25“; „“ + step50 -> „0,5“.
 * Idempotent: „2,25“ + step25 bleibt „2,25“. Ein vorhandener freier Nachkommaanteil
 * („2,3“) wird durch den Schritt ersetzt (Basis = Teil vor dem Komma).
 */
export function applyQuarterStep(raw: string, step: QuarterStep): string {
  const base = raw.split(",")[0].trim();
  const num = Number(base);
  const intPart = base !== "" && Number.isFinite(num) ? String(num) : "0";
  return `${intPart},${QUARTER_FRACTION[step]}`;
}

/**
 * Prüft, ob ein Tastendruck (event.key) einem der konfigurierten Zeichen entspricht, und
 * liefert ggf. den Schritt. Nur einfache druckbare Zeichen (Länge 1, kein Steuerzeichen)
 * werden betrachtet — Pfeiltasten/Enter/Tab fallen nie hierauf.
 */
export function quarterStepForKey(key: string, chars: QuarterChars): QuarterStep | null {
  if (key.length !== 1) return null;
  for (const step of QUARTER_STEPS) {
    if (chars[step] === key) return step;
  }
  return null;
}
