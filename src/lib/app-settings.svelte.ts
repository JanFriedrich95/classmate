import { browser } from "$app/environment";
import { getSettings, setSetting } from "$lib/ipc.js";
import { type NameDisplayMode } from "$lib/utils/student-name.js";

const STORAGE_KEY = "classmate-settings";

/**
 * Persistenz der App-Einstellungen (Startansicht, Akzentfarbe).
 *
 * Bewusst localStorage nach dem Muster von sidebar-state.svelte.ts / mode-watcher
 * (Theme, Pin-Zustand): Diese Werte sind reine Frontend-UI-Präferenzen und müssen
 * synchron beim App-Start verfügbar sein — die Akzentfarbe vor dem ersten Paint
 * (siehe Inline-Script in app.html), die Startansicht in der load()-Funktion der
 * Root-Route. Die serverseitige Settings-Tabelle `app_settings` (Migration 0005)
 * bleibt Backend-eigenem Zustand vorbehalten (Fenstergeometrie in window_state.rs),
 * den das Backend selbst vor dem Webview-Load liest; dafür wären hier weder Migration
 * noch Tauri-Commands nötig, und ein Backend-Roundtrip beim Start würde nur verzögern.
 *
 * Ausnahme: `passFallbackPercent` (globaler Bestehensgrenze-Fallback, Migration 0022) ist
 * fachlicher Zustand und liegt in der serverseitigen `app_settings`-Tabelle — Laden/Speichern
 * über die generischen get_settings/set_setting-Commands (loadPassFallbackPercent /
 * savePassFallbackPercent), nicht in localStorage.
 */

export const START_VIEWS = ["dashboard", "classes", "assessments", "config"] as const;
export type StartView = (typeof START_VIEWS)[number];

/** Route je Startansicht (Schlüssel = StartView). „config" zeigt auf den ersten
 *  Konfigurations-Untereintrag, da /config selbst per Redirect dorthin weiterleitet. */
export const START_VIEW_ROUTES: Record<StartView, string> = {
  dashboard: "/dashboard",
  classes: "/classes",
  assessments: "/assessments",
  config: "/config/allgemein",
};

/** Feste Akzentfarben-Palette (CSS: data-accent auf <html>, siehe app.css). */
export const ACCENTS = [
  "indigo",
  "blue",
  "violet",
  "rose",
  "slate",
  "cyan",
  "emerald",
  "amber",
] as const;
export type Accent = (typeof ACCENTS)[number];

/** Grenzen und Default für die Breite der Namensspalte im Notenraster (Drag-Resize, in px). */
export const NAME_COL_WIDTH_MIN = 160;
export const NAME_COL_WIDTH_MAX = 480;
export const DEFAULT_NAME_COL_WIDTH = 224;

/** Erlaubte Werte des Namensmodus (Anzeige/Sortierung von Schülernamen). */
export const NAME_DISPLAY_MODES = ["firstLast", "lastFirst"] as const;

/** Darstellungsmodus der Aufgaben-Statistik in der Leistungs-Detailansicht:
 *  „absolute“ = Ø Punkte je Aufgabe als Zahlenwert, „relative“ = Ø Punkte / max Punkte als Prozentwert. */
export const TASK_STAT_MODES = ["absolute", "relative"] as const;
export type TaskStatMode = (typeof TASK_STAT_MODES)[number];

/** Dauer des Zeilen-Hinweises „zuletzt bearbeitet“ im Punkte-Raster der Leistungs-Detailansicht
 *  in Millisekunden (Rahmen in Akzentfarbe nach Abschluss einer Zeile; 18 s, gewünscht waren
 *  15–20 s). 0 = Hinweis aus. Der Hinweis endet außerdem sofort, sobald der Fokus das
 *  Suchfeld/Raster in Richtung einer anderen Zeile oder eines anderen Elements verlässt. */
export const LAST_ROW_HINT_MS = 18000;

/** Dauer des Bestätigungs-Flash auf Summen-/Notenzelle nach Abschluss einer Zeile (ms).
 *  Muss zur CSS-Animation `cell-flash` in app.css passen (dort 600 ms). */
export const CELL_FLASH_MS = 600;

/** app_settings-Key des globalen Bestehensgrenze-Fallbacks (Seed in Migration 0022). */
export const PASS_FALLBACK_PERCENT_KEY = "pass_fallback_percent";
/** Default des Bestehensgrenze-Fallbacks in Prozent (Seed-Wert der Migration 0022). */
export const DEFAULT_PASS_FALLBACK_PERCENT = 50;

/**
 * Parst den gespeicherten Fallback-Wert zu einer Zahl 0..100; fehlender oder unparsebarer
 * bzw. außerhalb von 0..100 liegender Wert -> Default 50.
 */
export function parsePassFallbackPercent(raw: string | null): number {
  if (raw === null) return DEFAULT_PASS_FALLBACK_PERCENT;
  const n = Number(raw.trim().replace(",", "."));
  if (!Number.isFinite(n) || n < 0 || n > 100) return DEFAULT_PASS_FALLBACK_PERCENT;
  return n;
}

type PersistedSettings = {
  startView: StartView;
  accent: Accent;
  /** Notenwerte farblich kennzeichnen (grün bis rot), Default an. */
  colorGrades: boolean;
  /** Breite der Namensspalte im Notenraster in px (Drag-Resize, siehe Klassen-Detailseite). */
  nameColumnWidth: number;
  /** Klassen-Detailseite nutzt die volle Fensterbreite statt des max-w-6xl-Containers. */
  classPageFullWidth: boolean;
  /** Namensformat in der Leistungs-Detailansicht ("firstLast" = „Anna Berg", "lastFirst" = „Berg, Anna"). */
  nameDisplayMode: NameDisplayMode;
  /** Darstellungsmodus der Aufgaben-Statistik in der Leistungs-Detailansicht ("absolute" = Ø Punkte, "relative" = % von max). */
  taskStatMode: TaskStatMode;
};

const DEFAULT_SETTINGS: PersistedSettings = {
  startView: "dashboard",
  accent: "indigo",
  colorGrades: true,
  nameColumnWidth: DEFAULT_NAME_COL_WIDTH,
  classPageFullWidth: true,
  nameDisplayMode: "lastFirst",
  taskStatMode: "absolute",
};

function isStartView(value: unknown): value is StartView {
  return typeof value === "string" && (START_VIEWS as readonly string[]).includes(value);
}

function isAccent(value: unknown): value is Accent {
  return typeof value === "string" && (ACCENTS as readonly string[]).includes(value);
}

function isNameDisplayMode(value: unknown): value is NameDisplayMode {
  return typeof value === "string" && (NAME_DISPLAY_MODES as readonly string[]).includes(value);
}

function isTaskStatMode(value: unknown): value is TaskStatMode {
  return typeof value === "string" && (TASK_STAT_MODES as readonly string[]).includes(value);
}

function loadSettings(): PersistedSettings {
  if (!browser) return DEFAULT_SETTINGS;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return DEFAULT_SETTINGS;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return DEFAULT_SETTINGS;
    const {
      startView,
      accent,
      colorGrades,
      nameColumnWidth,
      classPageFullWidth,
      nameDisplayMode,
      taskStatMode,
    } = parsed as Record<string, unknown>;
    return {
      startView: isStartView(startView) ? startView : DEFAULT_SETTINGS.startView,
      accent: isAccent(accent) ? accent : DEFAULT_SETTINGS.accent,
      colorGrades: typeof colorGrades === "boolean" ? colorGrades : DEFAULT_SETTINGS.colorGrades,
      nameColumnWidth:
        typeof nameColumnWidth === "number" && Number.isFinite(nameColumnWidth)
          ? Math.min(NAME_COL_WIDTH_MAX, Math.max(NAME_COL_WIDTH_MIN, Math.round(nameColumnWidth)))
          : DEFAULT_SETTINGS.nameColumnWidth,
      classPageFullWidth:
        typeof classPageFullWidth === "boolean" ? classPageFullWidth : DEFAULT_SETTINGS.classPageFullWidth,
      nameDisplayMode: isNameDisplayMode(nameDisplayMode)
        ? nameDisplayMode
        : DEFAULT_SETTINGS.nameDisplayMode,
      taskStatMode: isTaskStatMode(taskStatMode) ? taskStatMode : DEFAULT_SETTINGS.taskStatMode,
    };
  } catch {
    return DEFAULT_SETTINGS;
  }
}

function createAppSettings() {
  const initial = loadSettings();
  let startView = $state<StartView>(initial.startView);
  let accent = $state<Accent>(initial.accent);
  let colorGrades = $state<boolean>(initial.colorGrades);
  let nameColumnWidth = $state<number>(initial.nameColumnWidth);
  let classPageFullWidth = $state<boolean>(initial.classPageFullWidth);
  let nameDisplayMode = $state<NameDisplayMode>(initial.nameDisplayMode);
  let taskStatMode = $state<TaskStatMode>(initial.taskStatMode);
  // Globaler Bestehensgrenze-Fallback (% Punkteanteil, Default 50) — NICHT in localStorage,
  // sondern in der serverseitigen app_settings-Tabelle (Seed Migration 0022), geladen über
  // die generischen get_settings/set_setting-Commands (async, daher eigener Load beim Start).
  let passFallbackPercent = $state<number>(DEFAULT_PASS_FALLBACK_PERCENT);
  let passFallbackLoadPromise: Promise<void> | null = null;

  /** Lädt den Fallback einmalig aus app_settings; fehlender/ungültiger Key -> Default 50. */
  function loadPassFallbackPercent(): Promise<void> {
    passFallbackLoadPromise ??= (async () => {
      try {
        const rows = await getSettings([PASS_FALLBACK_PERCENT_KEY]);
        passFallbackPercent = parsePassFallbackPercent(rows[0]?.[1] ?? null);
      } catch {
        // Backend nicht erreichbar: mit Default arbeiten.
        passFallbackPercent = DEFAULT_PASS_FALLBACK_PERCENT;
      }
    })();
    return passFallbackLoadPromise;
  }

  /**
   * Validiert (0..100, inklusive 0 und 100) und speichert den Fallback über set_setting
   * (sofort, ohne Neustart). Liefert null bei Erfolg, sonst die Fehlermeldung — es wird
   * dann nichts persistiert und der State nicht geändert.
   */
  async function savePassFallbackPercent(value: number): Promise<string | null> {
    if (!Number.isFinite(value) || value < 0 || value > 100) {
      return "Der Fallback muss eine Zahl zwischen 0 und 100 sein (inklusive).";
    }
    await setSetting(PASS_FALLBACK_PERCENT_KEY, String(value));
    passFallbackPercent = value;
    return null;
  }

  function persist() {
    if (!browser) return;
    try {
      const settings: PersistedSettings = {
        startView,
        accent,
        colorGrades,
        nameColumnWidth,
        classPageFullWidth,
        nameDisplayMode,
        taskStatMode,
      };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // localStorage nicht verfügbar: Zustand nur im Speicher halten.
    }
  }

  return {
    get startView() {
      return startView;
    },
    set startView(value: StartView) {
      startView = value;
      persist();
    },
    get accent() {
      return accent;
    },
    set accent(value: Accent) {
      accent = value;
      persist();
    },
    get colorGrades() {
      return colorGrades;
    },
    set colorGrades(value: boolean) {
      colorGrades = value;
      persist();
    },
    get nameColumnWidth() {
      return nameColumnWidth;
    },
    set nameColumnWidth(value: number) {
      nameColumnWidth = Math.min(NAME_COL_WIDTH_MAX, Math.max(NAME_COL_WIDTH_MIN, Math.round(value)));
      persist();
    },
    get classPageFullWidth() {
      return classPageFullWidth;
    },
    set classPageFullWidth(value: boolean) {
      classPageFullWidth = value;
      persist();
    },
    get nameDisplayMode() {
      return nameDisplayMode;
    },
    set nameDisplayMode(value: NameDisplayMode) {
      nameDisplayMode = value;
      persist();
    },
    get taskStatMode() {
      return taskStatMode;
    },
    set taskStatMode(value: TaskStatMode) {
      taskStatMode = value;
      persist();
    },
    get passFallbackPercent() {
      return passFallbackPercent;
    },
    loadPassFallbackPercent,
    savePassFallbackPercent,
  };
}

export const appSettings = createAppSettings();
