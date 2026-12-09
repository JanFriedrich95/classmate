/**
 * Reaktiver Widget-Registry-State fürs Dashboard (Runes-Singleton nach dem Muster
 * quarter-chars.svelte.ts). Persistenz über die bestehende Settings-Infrastruktur:
 * ein JSON-Wert unter dem app_settings-Key "dashboard.widgets" (getSettings /
 * setSetting aus ipc.ts), geladen einmalig via loadDashboardWidgets().
 *
 * Reine Logik (Defaults, Parse, Sortierung) liegt in dashboard-widgets.ts.
 */

import { getSettings, setSetting } from "./ipc.js";
import {
  DASHBOARD_WIDGETS_SETTINGS_KEY,
  allWidgetKeysByOrder,
  defaultDashboardWidgets,
  parseDashboardWidgets,
  serializeDashboardWidgets,
  visibleWidgetKeysByOrder,
  type DashboardWidgetKey,
  type DashboardWidgetsSettings,
} from "./dashboard-widgets.js";

let settings = $state<DashboardWidgetsSettings>(defaultDashboardWidgets());
let loadPromise: Promise<void> | null = null;

export const dashboardWidgets = {
  /** Kompletter persistierter Zustand (Reihenfolge merken für spätere Sessions). */
  get settings() {
    return settings;
  },
  isVisible(key: DashboardWidgetKey): boolean {
    return settings[key].visible;
  },
  /** Alle Keys (auch versteckte) nach order sortiert — für das Anpassen-Menü. */
  allKeysByOrder(): DashboardWidgetKey[] {
    return allWidgetKeysByOrder(settings);
  },
  /** Sichtbare Keys nach order sortiert — Render-Reihenfolge des Grids. */
  visibleKeysByOrder(): DashboardWidgetKey[] {
    return visibleWidgetKeysByOrder(settings);
  },
};

/** Lädt die Widget-Einstellungen einmalig aus app_settings; fehlend/ungültig -> Defaults. */
export function loadDashboardWidgets(): Promise<void> {
  loadPromise ??= (async () => {
    try {
      const rows = await getSettings([DASHBOARD_WIDGETS_SETTINGS_KEY]);
      const raw = rows.find(([key]) => key === DASHBOARD_WIDGETS_SETTINGS_KEY)?.[1] ?? null;
      settings = parseDashboardWidgets(raw);
    } catch {
      // Backend nicht erreichbar: mit Defaults arbeiten.
      settings = defaultDashboardWidgets();
    }
  })();
  return loadPromise;
}

/** Schaltet die Sichtbarkeit eines Widgets um und persistiert sofort. */
export async function setDashboardWidgetVisible(key: DashboardWidgetKey, visible: boolean): Promise<void> {
  const next: DashboardWidgetsSettings = {
    ...settings,
    [key]: { ...settings[key], visible },
  };
  await setSetting(DASHBOARD_WIDGETS_SETTINGS_KEY, serializeDashboardWidgets(next));
  settings = next;
}
