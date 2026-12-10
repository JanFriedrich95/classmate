/** Dezimalzahl mit fester Dezimalstellenzahl, Komma als Dezimaltrenner (z. B. „3,17“). */
export function formatDe(n: number, decimals: number): string {
  return n.toFixed(decimals).replace(".", ",");
}

/** Anteil (0..1) als ganzzahlige Prozent mit Leerzeichen vor dem Prozentzeichen (z. B. „57 %“); „–“ bei null. */
export function formatPercentDe(ratio: number | null): string {
  return ratio === null ? "–" : `${Math.round(ratio * 100)} %`;
}
