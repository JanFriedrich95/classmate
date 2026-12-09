/**
 * Unit-Tests für die Widget-Registry-Logik (dashboard-widgets.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import {
  DASHBOARD_WIDGET_DEFS,
  DASHBOARD_WIDGET_KEYS,
  DASHBOARD_WIDGETS_SETTINGS_KEY,
  allWidgetKeysByOrder,
  defaultDashboardWidgets,
  parseDashboardWidgets,
  serializeDashboardWidgets,
  visibleWidgetKeysByOrder,
} from "./dashboard-widgets.ts";

let failures = 0;

function eq(name: string, actual: unknown, expected: unknown): void {
  const ok =
    typeof actual === "object" && typeof expected === "object"
      ? JSON.stringify(actual) === JSON.stringify(expected)
      : actual === expected;
  if (!ok) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// --- Defaults ---
const defaults = defaultDashboardWidgets();
eq(
  "Defaults: alle sichtbar in fester Reihenfolge",
  visibleWidgetKeysByOrder(defaults),
  ["upcoming", "time-week", "classes", "grade-basis", "overdue", "recent-grades"],
);
for (const key of DASHBOARD_WIDGET_KEYS) {
  eq(`Default ${key} sichtbar`, defaults[key].visible, true);
}

// --- Registry-Contract selfHiding: seit dem Redesign zeigen alle Sektionen Empty States ---
for (const key of DASHBOARD_WIDGET_KEYS) {
  eq(`${key} nicht self-hiding`, DASHBOARD_WIDGET_DEFS[key].selfHiding, false);
}

// --- Parse: ungültige Werte liefern Defaults ---
eq("parse null", parseDashboardWidgets(null), defaults);
eq("parse ungültiger JSON", parseDashboardWidgets("kein json"), defaults);
eq("parse Nicht-Objekt", parseDashboardWidgets("42"), defaults);
eq("parse kaputter Eintrag", parseDashboardWidgets('{"upcoming": "kaputt"}'), defaults);

// --- Parse: Teil-Override merget auf Defaults, unbekannte Keys ignoriert ---
const parsed = parseDashboardWidgets(
  JSON.stringify({ upcoming: { visible: false, order: 5 }, future: { visible: true, order: 0 } }),
);
eq("Override upcoming.visible", parsed.upcoming.visible, false);
eq("Override upcoming.order", parsed.upcoming.order, 5);
eq("classes bleibt Default sichtbar", parsed.classes.visible, true);
eq("classes behält Default-Reihenfolge", parsed.classes.order, 2);
eq("unbekannter Key wird ignoriert", "future" in parsed, false);

// --- Serialize/Parse Round-Trip ---
const settings = defaultDashboardWidgets();
settings["recent-grades"].visible = false;
settings.classes.order = 0;
settings["time-week"].order = 1;
settings["recent-grades"].order = 2;
settings["grade-basis"].order = 3;
settings.upcoming.order = 4;
settings.overdue.order = 5;
const roundTripped = parseDashboardWidgets(serializeDashboardWidgets(settings));
eq("Round-Trip erhält Zustand", roundTripped, settings);
eq(
  "Reihenfolge nach order sortiert",
  allWidgetKeysByOrder(roundTripped),
  ["classes", "time-week", "recent-grades", "grade-basis", "upcoming", "overdue"],
);
eq(
  "sichtbare Keys nach order sortiert",
  visibleWidgetKeysByOrder(roundTripped),
  ["classes", "time-week", "grade-basis", "upcoming", "overdue"],
);

// --- Settings-Key stabil ---
eq("Settings-Key", DASHBOARD_WIDGETS_SETTINGS_KEY, "dashboard.widgets");

if (failures > 0) {
  throw new Error(`dashboard-widgets: ${failures} Check(s) fehlgeschlagen`);
}
console.log("dashboard-widgets.test.ts: alle Checks ok");
