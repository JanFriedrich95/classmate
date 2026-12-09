// Gemeinsame Hilfsfunktionen der Dashboard-Widgets (ehemals inline in
// routes/dashboard/+page.svelte). Rein presentation, type-only-Imports aus ipc,
// damit das Modul per node --test prüfbar bleibt.

import type {
  DashboardClass,
  DashboardIncompleteExam,
  DashboardRecentGrade,
  DashboardUpcomingExam,
  GradingScheme,
} from "$lib/ipc";
// Relative Imports (statt $lib), damit das Modul per node --test ohne Alias-Auflösung läuft.
import { formatDateDe, formatDateShortDe } from "./date-format.ts";
import { formatNumDe, formatSchemeValue } from "./grading-model.ts";

/** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit. */
export function todayIso(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}-${month}-${day}`;
}

/** Ganze Tage zwischen ISO-Datum und `today` (positiv = Zukunft). */
export function dayDiff(iso: string, today: string): number {
  const [y, m, d] = iso.split("-").map(Number);
  const [ty, tm, td] = today.split("-").map(Number);
  return Math.round((Date.UTC(y, m - 1, d) - Date.UTC(ty, tm - 1, td)) / 86_400_000);
}

/** „Heute"/„Morgen"/„Übermorgen", sonst TT.MM.JJJJ. */
export function whenLabel(iso: string, today: string): string {
  const diff = dayDiff(iso, today);
  if (diff === 0) return "Heute";
  if (diff === 1) return "Morgen";
  if (diff === 2) return "Übermorgen";
  return formatDateDe(iso);
}

/** Relatives Datum für die Kompakt-Liste: „heute", „gestern", sonst TT.MM. */
export function relativeDateLabel(iso: string, today: string): string {
  const diff = dayDiff(iso, today);
  if (diff === 0) return "heute";
  if (diff === -1) return "gestern";
  return formatDateShortDe(iso);
}

/** Notenschema einer Klasse über ihre ID (null, wenn unbekannt). */
export function schemeForClass(
  schemes: GradingScheme[],
  classes: DashboardClass[],
  classId: number,
): GradingScheme | null {
  return (
    schemes.find((s) => s.id === classes.find((c) => c.class_id === classId)?.grading_scheme_id) ??
    null
  );
}

/** Wert gemäß dem Notenschema formatieren; „–“ wenn keine vorliegt. */
export function formatGrade(value: number | null, scheme: GradingScheme | null): string {
  return formatSchemeValue(scheme?.kind ?? "grade", value);
}

const gradeTypeLabels: Record<string, string> = {
  muendlich: "Mündlich",
  heft: "Heft",
  sonstige: "Sonstige",
};

/** Anzeige der Art: bei KA-Noten die Art der Leistung, sonst der Notentyp der Einzelnote. */
export function kindLabel(grade: DashboardRecentGrade): string {
  return grade.exam_id !== null ? grade.kind : (gradeTypeLabels[grade.kind] ?? grade.kind);
}

/** „Art — Titel“ bzw. nur die Art, wenn kein Titel vorliegt. */
export function examTitle(exam: DashboardUpcomingExam | DashboardIncompleteExam): string {
  return exam.title ? `${exam.kind} — ${exam.title}` : exam.kind;
}

/**
 * Minuten als Stunden mit deutscher Dezimalformatierung (eine Nachkommastelle,
 * volle Stunden ohne Nachkommastellen): 750 -> „12,5 h“, 720 -> „12 h“, 45 -> „0,8 h“.
 */
export function formatHoursDe(minutes: number): string {
  return `${formatNumDe(minutes / 60, 1)} h`;
}
