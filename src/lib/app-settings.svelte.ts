import { browser } from "$app/environment";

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

type PersistedSettings = {
  startView: StartView;
  accent: Accent;
  /** Notenwerte farblich kennzeichnen (grün bis rot), Default an. */
  colorGrades: boolean;
  /** Breite der Namensspalte im Notenraster in px (Drag-Resize, siehe Klassen-Detailseite). */
  nameColumnWidth: number;
  /** Klassen-Detailseite nutzt die volle Fensterbreite statt des max-w-6xl-Containers. */
  classPageFullWidth: boolean;
};

const DEFAULT_SETTINGS: PersistedSettings = {
  startView: "dashboard",
  accent: "indigo",
  colorGrades: true,
  nameColumnWidth: DEFAULT_NAME_COL_WIDTH,
  classPageFullWidth: true,
};

function isStartView(value: unknown): value is StartView {
  return typeof value === "string" && (START_VIEWS as readonly string[]).includes(value);
}

function isAccent(value: unknown): value is Accent {
  return typeof value === "string" && (ACCENTS as readonly string[]).includes(value);
}

function loadSettings(): PersistedSettings {
  if (!browser) return DEFAULT_SETTINGS;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return DEFAULT_SETTINGS;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return DEFAULT_SETTINGS;
    const { startView, accent, colorGrades, nameColumnWidth, classPageFullWidth } =
      parsed as Record<string, unknown>;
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

  function persist() {
    if (!browser) return;
    try {
      const settings: PersistedSettings = {
        startView,
        accent,
        colorGrades,
        nameColumnWidth,
        classPageFullWidth,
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
  };
}

export const appSettings = createAppSettings();
