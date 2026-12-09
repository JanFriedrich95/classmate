/**
 * Theme-Anbindung für die Chart.js-Charts auf /time: Achsen-, Grid- und Tooltip-Farben
 * werden zur Laufzeit aus den CSS-Variablen des App-Themes gelesen (Light/Dark über die
 * .dark-Klasse auf <html>), nicht hartkodiert. Die Kategorie-Farben werden pro Kategorie-ID
 * aus der Palette in time-categories.ts abgeleitet (categoryChartColor).
 */

export interface ChartThemeColors {
  /** Achsenbeschriftung und Legende. */
  tick: string;
  /** Gitterlinien. */
  grid: string;
  /** Akzentfarbe (--primary) für einfarbige Balken. */
  accent: string;
  /** Tooltip-Hintergrund/-Text/-Rand. */
  tooltipBg: string;
  tooltipText: string;
  tooltipBorder: string;
}

let probe: CanvasRenderingContext2D | null = null;

/**
 * Löst einen CSS-Farbwert (z. B. oklch aus den Theme-Variablen) über einen
 * Canvas-Kontext in einen vom Canvas-Renderer verstandenen Wert (#rrggbb/rgba) auf.
 */
function resolveColor(raw: string, fallback: string): string {
  if (!raw) return fallback;
  if (!probe) probe = document.createElement("canvas").getContext("2d");
  if (!probe) return raw;
  probe.fillStyle = "#000000";
  probe.fillStyle = raw;
  const resolved = probe.fillStyle;
  // Ungültige Werte lassen fillStyle unverändert — dann Fallback verwenden.
  return resolved === "#000000" && raw.replace(/\s/g, "").toLowerCase() !== "#000000" ? fallback : resolved;
}

function cssVar(name: string, fallback: string): string {
  const raw = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return resolveColor(raw, fallback);
}

/** Liest die aktuellen Theme-Farben aus den CSS-Variablen (muss im Browser laufen). */
export function readChartTheme(): ChartThemeColors {
  return {
    tick: cssVar("--muted-foreground", "#71717a"),
    grid: cssVar("--border", "#e4e4e7"),
    accent: cssVar("--primary", "#4f46e5"),
    tooltipBg: cssVar("--popover", "#ffffff"),
    tooltipText: cssVar("--popover-foreground", "#18181b"),
    tooltipBorder: cssVar("--border", "#e4e4e7"),
  };
}
