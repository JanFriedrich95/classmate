// Reine Registry-Logik für die Dashboard-Widgets (ohne Runes, damit per node --test
// prüfbar — Muster wie quarter-chars.ts / quarter-chars.svelte.ts). Der reaktive
// State-Singleton liegt in dashboard-widgets.svelte.ts.

/** Widget-Keys des Dashboards (erweiterbar für spätere Widgets). */
export const DASHBOARD_WIDGET_KEYS = [
  "upcoming",
  "time-week",
  "classes",
  "grade-basis",
  "overdue",
  "recent-grades",
] as const;
export type DashboardWidgetKey = (typeof DASHBOARD_WIDGET_KEYS)[number];

/** Persistierte Einstellungen je Widget. */
export interface DashboardWidgetConfig {
  visible: boolean;
  order: number;
}

export type DashboardWidgetsSettings = Record<DashboardWidgetKey, DashboardWidgetConfig>;

/** Registry-Metadaten je Widget. */
export interface DashboardWidgetDef {
  /** Titel des Widgets (Header + Label im Anpassen-Menü). */
  title: string;
  /**
   * Registry-Contract: selfHiding=true bedeutet, ein Widget mit leerem Datenbestand
   * rendert NULL (verschwindet komplett, auch kein leerer Rahmen).
   * Seit dem Redesign (aufgabenorientierter Arbeitsplatz) false: Sektionen zeigen
   * definierte Empty States („Heute stehen keine Leistungen an.“ etc.).
   */
  selfHiding: boolean;
}

export const DASHBOARD_WIDGET_DEFS: Record<DashboardWidgetKey, DashboardWidgetDef> = {
  upcoming: { title: "Heute", selfHiding: false },
  "time-week": { title: "Zeiterfassung", selfHiding: false },
  classes: { title: "Meine Klassen", selfHiding: false },
  "grade-basis": { title: "Notenbasis je Klasse", selfHiding: false },
  overdue: { title: "Offene Aufgaben", selfHiding: false },
  "recent-grades": { title: "Zuletzt erfasste Noten", selfHiding: false },
};

/** Settings-Key in der app_settings-Tabelle (JSON-Wert, siehe getSettings/setSetting). */
export const DASHBOARD_WIDGETS_SETTINGS_KEY = "dashboard.widgets";

/** Defaults beim ersten Start: alle sichtbar, Reihenfolge upcoming, time-week, classes, grade-basis, overdue, recent-grades. */
export function defaultDashboardWidgets(): DashboardWidgetsSettings {
  const settings = {} as DashboardWidgetsSettings;
  DASHBOARD_WIDGET_KEYS.forEach((key, index) => {
    settings[key] = { visible: true, order: index };
  });
  return settings;
}

function isWidgetKey(value: unknown): value is DashboardWidgetKey {
  return typeof value === "string" && (DASHBOARD_WIDGET_KEYS as readonly string[]).includes(value);
}

function parseConfig(value: unknown, fallbackOrder: number): DashboardWidgetConfig {
  if (typeof value !== "object" || value === null) {
    return { visible: true, order: fallbackOrder };
  }
  const { visible, order } = value as Record<string, unknown>;
  return {
    visible: typeof visible === "boolean" ? visible : true,
    order: typeof order === "number" && Number.isFinite(order) ? order : fallbackOrder,
  };
}

/**
 * Parst den persistierten JSON-String (app_settings-Key "dashboard.widgets").
 * Ungültige/fehlende Werte fallen auf die Defaults zurück; unbekannte Widget-Keys
 * werden ignoriert, damit künftige Widgets abwärtskompatibel bleiben.
 */
export function parseDashboardWidgets(raw: string | null): DashboardWidgetsSettings {
  const defaults = defaultDashboardWidgets();
  if (raw === null) return defaults;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return defaults;
    const settings = { ...defaults };
    for (const key of DASHBOARD_WIDGET_KEYS) {
      settings[key] = parseConfig((parsed as Record<string, unknown>)[key], defaults[key].order);
    }
    return settings;
  } catch {
    return defaults;
  }
}

/** Serialisiert den Zustand für app_settings. */
export function serializeDashboardWidgets(settings: DashboardWidgetsSettings): string {
  const out: Record<string, DashboardWidgetConfig> = {};
  for (const key of DASHBOARD_WIDGET_KEYS) {
    out[key] = settings[key];
  }
  return JSON.stringify(out);
}

/** Alle Widget-Keys (auch versteckte), sortiert nach order — für das Anpassen-Menü. */
export function allWidgetKeysByOrder(settings: DashboardWidgetsSettings): DashboardWidgetKey[] {
  return [...DASHBOARD_WIDGET_KEYS].sort((a, b) => settings[a].order - settings[b].order);
}

/** Nur sichtbare Widget-Keys, sortiert nach order — Reihenfolge für den Grid-Renderer. */
export function visibleWidgetKeysByOrder(settings: DashboardWidgetsSettings): DashboardWidgetKey[] {
  return allWidgetKeysByOrder(settings).filter((key) => settings[key].visible);
}

export { isWidgetKey };
