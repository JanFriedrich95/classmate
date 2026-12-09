/**
 * Reiner Helper für den Kontext-Titel in der Titelleiste (+layout.svelte):
 * leitet aus dem aktuellen Pfad den passenden Bereichstitel ab.
 *
 * Reine Funktion ohne State/DB-Zugriff — bewusst ohne classesState, damit im
 * Layout keine zusätzlichen Lade-Aufrufe entstehen. Klassen-Detailseiten
 * (/classes/<id>) zeigen daher den allgemeinen Kontext „Klassen“.
 *
 * Läuft ohne Abhängigkeiten im Node-Built-in-Testrunner (pnpm test).
 */
export function routeTitle(pathname: string): string | null {
  // Trailing Slash normalisieren (außer beim Root-Pfad).
  const path = pathname.length > 1 && pathname.endsWith("/") ? pathname.slice(0, -1) : pathname;

  if (path === "/dashboard") return "Dashboard";
  if (path === "/time") return "Zeiterfassung";

  if (path === "/classes" || path.startsWith("/classes/")) {
    return path === "/classes/archive" || path.startsWith("/classes/archive/") ? "Archiv" : "Klassen";
  }

  // Leistungen-Detailseiten tragen ihren eigenen Seitenkopf; hier nur der Bereichstitel.
  if (path === "/assessments" || path.startsWith("/assessments/")) return "Leistungen";

  if (path === "/config" || path.startsWith("/config/")) return "Konfiguration";

  return null;
}
