/**
 * Gemeinsame Keydown-Handler-Schicht für Erfassungsraster (Punkteraster der Leistungs-
 * Detailansicht, Direktnoteneingabe im Klassen-Notenraster) — generisch über
 * data-Attribute, nicht über tabindex, damit dynamische Tabellen (Aufgaben/Spalten
 * ändern sich) ohne Anpassung greifen.
 *
 * Die Eingabefelder tragen data-row (Zeilenindex = Schüler) und data-col (Spaltenindex =
 * Aufgabe bzw. Notenfeld). Der Handler wird per onkeydown direkt am Eingabefeld angehängt
 * und greift daher nur, solange das Feld selbst fokussiert ist (keine globalen Keydowns,
 * keine Navigation während ein Dialog/Modal offen ist).
 *
 * handleGridKeydown kombiniert:
 *  - Pfeiltasten-Navigation (bestehend, siehe handleGridArrowKeys),
 *  - Viertelschritt-Zeichen (konfigurierbar, quarter-chars.ts): „2“ + Zeichen -> „2,25“,
 *  - Enter verhält sich wie Tab (nächste Zelle derselben Zeile),
 *  - Zeilenende (Enter/Tab/Pfeil-rechts in der letzten editierbaren Zelle der Zeile) ruft
 *    onRowEnd auf — die Seite springt dann z. B. zurück ins Schüler-Suchfeld.
 *    Ein Fokuswechsel per Mausklick außerhalb der Zeile löst onRowEnd NICHT aus.
 */

import { applyQuarterStep, quarterStepForKey, type QuarterChars } from "./quarter-chars.js";

const ARROW_DIRECTIONS: Record<string, "up" | "down" | "left" | "right"> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
};

export interface GridKeydownOptions {
  /** Konfigurierte Viertelschritt-Zeichen (Snapshot oder Getter für den aktuellen Stand). */
  quarterChars?: QuarterChars | (() => QuarterChars);
  /** Aufgerufen, wenn die letzte editierbare Zelle der Zeile per Enter/Tab/Pfeil-rechts verlassen wird. */
  onRowEnd?: (el: HTMLElement) => void;
}

/** Das editierbare Eingabefeld einer Rasterzelle (oder null, wenn keins/readonly). */
function editableInputOf(cell: HTMLElement): HTMLInputElement | null {
  const input = cell instanceof HTMLInputElement ? cell : cell.querySelector("input");
  if (input && !input.disabled && !input.readOnly) return input;
  return null;
}

function rowColOf(el: HTMLElement): { row: number; col: number } | null {
  const row = Number(el.dataset.row);
  const col = Number(el.dataset.col);
  if (!Number.isInteger(row) || !Number.isInteger(col)) return null;
  return { row, col };
}

/** Alle editierbaren Zellen derselben Tabelle (Scope = eigene <table>). */
function editableCells(scope: HTMLElement): { el: HTMLElement; input: HTMLInputElement; row: number; col: number }[] {
  const out: { el: HTMLElement; input: HTMLInputElement; row: number; col: number }[] = [];
  for (const cell of scope.querySelectorAll<HTMLElement>("[data-row][data-col]")) {
    const rc = rowColOf(cell);
    const input = editableInputOf(cell);
    if (rc && input) out.push({ el: cell, input, row: rc.row, col: rc.col });
  }
  return out;
}

/** Nächste editierbare Zelle derselben Zeile (col > aktuelle Spalte), sonst null. */
function findNextInRow(el: HTMLElement): HTMLInputElement | null {
  const scope = el.closest("table");
  const rc = rowColOf(el);
  if (!scope || !rc) return null;
  let target: HTMLInputElement | null = null;
  let best = Infinity;
  for (const c of editableCells(scope)) {
    if (c.row === rc.row && c.col > rc.col && c.col - rc.col < best) {
      best = c.col - rc.col;
      target = c.input;
    }
  }
  return target;
}

/** true, wenn es in derselben Zeile keine editierbare Zelle rechts der aktuellen gibt. */
function isLastInRow(el: HTMLElement): boolean {
  return findNextInRow(el) === null;
}

/** Fokus auf das Zielfeld; blur des alten Felds feuert synchron vorher (onblur-Speichern greift). */
function focusInput(input: HTMLInputElement): void {
  input.focus();
  input.select();
}

/**
 * Setzt den Wert eines Inputs programmatisch UND informiert Svelte (bind:value) über das
 * input-Event — ohne diesen Trick bliebe der Draft-State hinter dem angezeigten Wert zurück.
 */
function setInputValue(input: HTMLInputElement, value: string): void {
  const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set;
  if (setter) setter.call(input, value);
  else input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

/**
 * Keydown-Handler für Raster-Eingabefelder. Navigiert bei Pfeiltasten zum nächsten Feld
 * (gleiche Spalte/Zeile davor bzw. danach, Lücken in der Zeile — z. B. nicht-editierbare
 * Spalten — werden übersprungen). Readonly-/disabled-Felder (z. B. gesperrte Schülerzeilen
 * im View-Mode der Leistungs-Detailansicht) werden als Ziele übersprungen. Am Rand
 * (erste/letzte Zeile bzw. Spalte) passiert bei up/down/left nichts, es gibt keinen Umbruch
 * auf die Gegenseite; Pfeil-rechts in der letzten Spalte der Zeile ruft stattdessen
 * onRowEnd auf. Enter und Tab in der letzten Spalte rufen ebenfalls onRowEnd auf.
 */
export function handleGridKeydown(event: KeyboardEvent, options: GridKeydownOptions = {}): void {
  const el = event.currentTarget;
  if (!(el instanceof HTMLElement)) return;

  // 1) Viertelschritt-Zeichen: Wert + Zeichen -> Nachkommaanteil setzen (idempotent).
  const input = el instanceof HTMLInputElement ? el : null;
  if (input && event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
    const chars =
      typeof options.quarterChars === "function" ? options.quarterChars() : options.quarterChars;
    if (chars) {
      const step = quarterStepForKey(event.key, chars);
      if (step !== null) {
        event.preventDefault();
        setInputValue(input, applyQuarterStep(input.value, step));
        return;
      }
    }
  }

  // 2) Enter verhält sich wie Tab: nächste editierbare Zelle derselben Zeile, sonst Zeilenende.
  if (event.key === "Enter") {
    event.preventDefault();
    const next = findNextInRow(el);
    if (next) focusInput(next);
    else options.onRowEnd?.(el);
    return;
  }

  // 3) Tab in der letzten editierbaren Zelle der Zeile: Zeilenende (sonst normales Tab).
  if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey && !event.altKey && !event.metaKey) {
    if (isLastInRow(el)) {
      event.preventDefault();
      options.onRowEnd?.(el);
    }
    return;
  }

  // 4) Pfeiltasten-Navigation (bestehende Logik).
  const direction = ARROW_DIRECTIONS[event.key];
  if (!direction) return;
  const rc = rowColOf(el);
  const scope = el.closest("table");
  if (!scope || !rc) return;
  let target: HTMLInputElement | null = null;
  let bestDistance = Infinity;
  for (const c of editableCells(scope)) {
    let distance = 0;
    if (direction === "up" && c.col === rc.col && c.row < rc.row) distance = rc.row - c.row;
    else if (direction === "down" && c.col === rc.col && c.row > rc.row) distance = c.row - rc.row;
    else if (direction === "left" && c.row === rc.row && c.col < rc.col) distance = rc.col - c.col;
    else if (direction === "right" && c.row === rc.row && c.col > rc.col) distance = c.col - rc.col;
    if (distance > 0 && distance < bestDistance) {
      bestDistance = distance;
      target = c.input;
    }
  }
  if (!target) {
    // Nur Pfeil-rechts am Zeilenende ist der „Zeilen-Ende-Weg“ (up/down/left bleiben Rand-Stopp).
    if (direction === "right") {
      event.preventDefault();
      options.onRowEnd?.(el);
    }
    return; // Am Rand: Navigation anhalten, kein Umbruch.
  }
  event.preventDefault();
  focusInput(target);
}

/** Bestehender Pfeiltasten-Handler (Kompatibilität): reine Navigation, ohne Quarter-Logik. */
export function handleGridArrowKeys(event: KeyboardEvent): void {
  handleGridKeydown(event);
}
