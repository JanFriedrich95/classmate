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

/**
 * Dynamische Tageszusammenfassung für den Dashboard-Kopfbereich, z. B.
 * „Heute steht eine Leistung an. 3 Noten sind noch offen.“
 * Singular/Plural und beide Leerzustände werden abgedeckt.
 */
export function daySummarySentence(upcomingTodayCount: number, missingGradesCount: number): string {
  const exams =
    upcomingTodayCount === 0
      ? "Heute stehen keine Leistungen an."
      : upcomingTodayCount === 1
        ? "Heute steht eine Leistung an."
        : `Heute stehen ${upcomingTodayCount} Leistungen an.`;
  const grades =
    missingGradesCount === 0
      ? "Alle Noten sind erfasst."
      : missingGradesCount === 1
        ? "1 Note ist noch offen."
        : `${missingGradesCount} Noten sind noch offen.`;
  return `${exams} ${grades}`;
}

/** „heute fällig“ / „seit 1 Tag“ / „seit N Tagen“ für offene Aufgaben. */
export function sinceLabel(daysSince: number): string {
  if (daysSince <= 0) return "heute fällig";
  if (daysSince === 1) return "seit 1 Tag";
  return `seit ${daysSince} Tagen`;
}

/** Ein Segment des segmentierten Wochenbalkens der Zeiterfassung. */
export interface TimeSegment {
  category: string;
  minutes: number;
  /** Anteil am Wochen-Gesamtwert in Prozent (0..100); bei 0 Minuten Gesamtwert -> 0. */
  percent: number;
}

/**
 * Segmentierte Balken-Anteile der Zeiterfassung: Prozent je Kategorie bezogen auf die
 * Summe der aktuellen Woche. Rundungsreste werden auf das größte Segment aufgeschlagen,
 * damit die Segmente zusammen genau 100 % ergeben (Balken nie kürzer als voll).
 */
export function timeSegments(current: { category: string; minutes: number }[]): TimeSegment[] {
  const total = current.reduce((sum, c) => sum + c.minutes, 0);
  if (total <= 0) return current.map((c) => ({ ...c, percent: 0 }));
  const segments = current.map((c) => ({ ...c, percent: (c.minutes / total) * 100 }));
  const rounded = segments.map((s) => ({ ...s, percent: Math.floor(s.percent * 10) / 10 }));
  const rest = Math.round((100 - rounded.reduce((sum, s) => sum + s.percent, 0)) * 10) / 10;
  if (rest !== 0 && rounded.length > 0) {
    let largest = 0;
    rounded.forEach((s, i) => {
      if (s.percent > rounded[largest].percent) largest = i;
    });
    rounded[largest].percent = Math.round((rounded[largest].percent + rest) * 10) / 10;
  }
  return rounded;
}
