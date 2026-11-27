// Zentrales Gewichtsmodell — Erklärtext und Anzeige-Helfer an EINER Stelle gepflegt
// und überall wiederverwendet (Leistung anlegen/bearbeiten, Einzelnoten-Dialog,
// Raster-Kopfzeile, Listen).

/**
 * Erklärtext für das Info-Tooltip überall dort, wo eine Gewichtung gesetzt oder
 * angezeigt wird.
 */
export const WEIGHTING_TOOLTIP_TEXT =
  "Gewichte sind relative Zahlenwerte. Sie geben an, wie stark eine Note im Verhältnis zu den anderen Noten des Fachs zählt. Beispiel: Gewichtung 2 zählt doppelt so viel wie Gewichtung 1. Die prozentuale Wirkung ergibt sich automatisch aus dem Verhältnis aller Noten: Gewicht geteilt durch Summe aller Gewichte. Änderst du ein Gewicht, rechnet sich die Endnote sofort neu.";

/** Dezimalzahl mit deutschem Komma. */
export function formatWeighting(weighting: number): string {
  return String(weighting).replace(".", ",");
}

/**
 * Gewichtung mit aufgelöstem Prozentwert, z. B. „2 (50 %)“.
 * `percent` ist der Anteil in 0..=1 (aus dem Backend `weight_percent` /
 * `weight_percent` der Spalte); null -> nur die Zahl.
 */
export function formatWeightingWithPercent(
  weighting: number,
  percent: number | null,
): string {
  const w = formatWeighting(weighting);
  if (percent === null || !Number.isFinite(percent)) return w;
  return `${w} (${Math.round(percent * 100)} %)`;
}
