/**
 * Unit-Tests für den Kontext-Titel der Titelleiste (route-title.ts).
 * Laufen mit dem Node-Built-in-Testrunner: pnpm test (node --test "src/lib/*.test.ts").
 */
import { routeTitle } from "./route-title.ts";

let failures = 0;

function eq(name: string, actual: string | null, expected: string | null): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// Hauptnavigation
eq("dashboard", routeTitle("/dashboard"), "Dashboard");
eq("time", routeTitle("/time"), "Zeiterfassung");
eq("classes", routeTitle("/classes"), "Klassen");
eq("classes archive", routeTitle("/classes/archive"), "Archiv");
eq("classes detail", routeTitle("/classes/5"), "Klassen");
eq("classes detail tief", routeTitle("/classes/5/students/3/score"), "Klassen");
eq("assessments", routeTitle("/assessments"), "Leistungen");
eq("assessments detail", routeTitle("/assessments/12"), "Leistungen");
eq("config", routeTitle("/config"), "Konfiguration");
eq("config unterseite", routeTitle("/config/allgemein"), "Konfiguration");
eq("config unterseite tief", routeTitle("/config/daten/gefahr"), "Konfiguration");

// Trailing Slash wird toleriert
eq("dashboard slash", routeTitle("/dashboard/"), "Dashboard");
eq("classes slash", routeTitle("/classes/"), "Klassen");
eq("classes detail slash", routeTitle("/classes/5/"), "Klassen");
eq("archive slash", routeTitle("/classes/archive/"), "Archiv");

// Unbekannte Routen -> kein Titel
eq("root", routeTitle("/"), null);
eq("unbekannt", routeTitle("/gibts-nicht"), null);
eq("prefix kein match", routeTitle("/dashboard2"), null);
eq("classesX kein match", routeTitle("/classesX"), null);

if (failures > 0) {
  throw new Error(`${failures} Check(s) fehlgeschlagen`);
}
