// Minimaler Toast-State (Runes) ohne externe Dependency: showToast() setzt die Meldung,
// ToastHost.svelte rendert sie fixiert unten rechts und blendet sie nach wenigen Sekunden
// automatisch aus. Gedacht für Backend-Fehlermeldungen, die sonst nur inline/console landen
// würden (z. B. abgelehntes Löschen wegen bestehender Referenzen).

const AUTO_DISMISS_MS = 6000;

/** Art der Meldung: „error“ (rot, Default — bisheriges Verhalten aller Aufrufer) oder
 *  „info“ (neutral mit Akzent-Border, z. B. Vollständigkeits-Hinweis). */
export type ToastKind = "error" | "info";

let message = $state<string | null>(null);
let kind = $state<ToastKind>("error");
let timer: ReturnType<typeof setTimeout> | undefined;

/** Zeigt eine Toast-Meldung an (ersetzt eine laufende, Timer wird neu gestartet). */
export function showToast(text: string, toastKind: ToastKind = "error"): void {
  message = text;
  kind = toastKind;
  if (timer !== undefined) clearTimeout(timer);
  timer = setTimeout(() => {
    message = null;
    timer = undefined;
  }, AUTO_DISMISS_MS);
}

/** Aktueller Toast-Text (null = keiner); nur für ToastHost.svelte. */
export function currentToast(): string | null {
  return message;
}

/** Art des aktuell angezeigten Toasts (null = keiner); nur für ToastHost.svelte bzw.
 *  Vorrang-Prüfungen (Fehlermeldung hat Vorrang vor Info-Hinweisen). */
export function currentToastKind(): ToastKind | null {
  return message === null ? null : kind;
}

/** Blendet den Toast sofort aus. */
export function dismissToast(): void {
  if (timer !== undefined) clearTimeout(timer);
  timer = undefined;
  message = null;
}
