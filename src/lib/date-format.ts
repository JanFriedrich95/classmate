// Zentrale Datums-Formatierung — EIN Ort für die deutschen Datumsformate,
// überall wiederverwendet (statt inline in jeder Seite dupliziert).
// Eingabe jeweils ISO-Datum JJJJ-MM-TT (wie aus dem Backend).

/** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ (deutsches Langformat, z. B. „30.11.2026“). */
export function formatDateDe(iso: string): string {
  const [year, month, day] = iso.split("-");
  return `${day}.${month}.${year}`;
}

/** ISO-Datum (JJJJ-MM-TT) als TT.MM. (deutsches Kurzformat, z. B. „30.11.“ in Tabellenköpfen). */
export function formatDateShortDe(iso: string): string {
  const [, month, day] = iso.split("-");
  return `${day}.${month}.`;
}
