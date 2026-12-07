/**
 * Reaktiver Store für die konfigurierbaren Viertelschritt-Zeichen (Teil B der
 * Schnellerfassung). Persistenz: bestehende `app_settings`-Key-Value-Tabelle
 * (Migration 0005), Defaults geseeded in Migration 0016. Laden einmalig beim App-Start
 * (loadQuarterChars), Änderungen über die Konfigurationsseite wirken sofort, weil der
 * Store derselbe Zustand ist, den die Raster-Handler lesen.
 */

import { getSettings, setSetting } from "./ipc.js";
import {
  DEFAULT_QUARTER_CHARS,
  QUARTER_CHAR_KEYS,
  QUARTER_STEPS,
  validateQuarterChar,
  validateQuarterCharsDistinct,
  type QuarterChars,
  type QuarterStep,
} from "./quarter-chars.js";

let chars = $state<QuarterChars>({ ...DEFAULT_QUARTER_CHARS });
let loadPromise: Promise<void> | null = null;

/** Aktuellen Stand reaktiv lesen (Getter, damit Raster-Handler und UI denselben Stand sehen). */
export const quarterChars = {
  get step25() {
    return chars.step25;
  },
  get step50() {
    return chars.step50;
  },
  get step75() {
    return chars.step75;
  },
};

/** Lädt die Zeichen einmalig aus app_settings; fehlende/ungültige Keys -> Default. */
export function loadQuarterChars(): Promise<void> {
  loadPromise ??= (async () => {
    try {
      const keys = QUARTER_STEPS.map((s) => QUARTER_CHAR_KEYS[s]);
      const rows = await getSettings(keys);
      const next = { ...DEFAULT_QUARTER_CHARS };
      for (const [key, value] of rows) {
        const step = QUARTER_STEPS.find((s) => QUARTER_CHAR_KEYS[s] === key);
        if (step && value !== null && validateQuarterChar(value) === null) {
          next[step] = value;
        }
      }
      // Gespeicherte Kombination auf Kollision prüfen; bei Kollision -> Defaults.
      chars = validateQuarterCharsDistinct(next) === null ? next : { ...DEFAULT_QUARTER_CHARS };
    } catch {
      // Backend nicht erreichbar: mit Defaults arbeiten.
      chars = { ...DEFAULT_QUARTER_CHARS };
    }
  })();
  return loadPromise;
}

/**
 * Validiert und speichert ein Zeichen für einen Schritt (sofort, ohne Neustart).
 * Liefert null bei Erfolg, sonst die Fehlermeldung — es wird dann nichts persistiert.
 */
export async function saveQuarterChar(step: QuarterStep, value: string): Promise<string | null> {
  const singleError = validateQuarterChar(value);
  if (singleError !== null) return singleError;
  const next: QuarterChars = { ...chars, [step]: value };
  const distinctError = validateQuarterCharsDistinct(next);
  if (distinctError !== null) return distinctError;
  await setSetting(QUARTER_CHAR_KEYS[step], value);
  chars = next;
  return null;
}
