// Zentrale Pflege der Leistungsarten (exams.kind) — EIN Ort für die Liste der wählbaren
// Arten und die Zuordnung Art → Lucide-Icon (z. B. Raster-Spaltenkopf der Klassen-Übersicht).
// Unbekannte Arten (ältere Daten, freie Eingaben) erhalten das neutrale Standard-Icon.

import type { LucideIcon } from "@lucide/svelte";
import FileTextIcon from "@lucide/svelte/icons/file-text";
import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
import MessageCircleIcon from "@lucide/svelte/icons/message-circle";
import PresentationIcon from "@lucide/svelte/icons/presentation";
import BookOpenIcon from "@lucide/svelte/icons/book-open";
import CircleQuestionMarkIcon from "@lucide/svelte/icons/circle-question-mark";

/** Wählbare Arten einer Leistung (Reihenfolge = Anzeige in Selects). */
export const EXAM_KINDS = ["Klausur", "Test", "Mündlich", "Referat", "Hausaufgabe", "Sonstiges"] as const;

export type ExamKind = (typeof EXAM_KINDS)[number];

/** Zuordnung Art → Icon; unbekannte Arten siehe DEFAULT_EXAM_KIND_ICON. */
export const EXAM_KIND_ICONS: Record<ExamKind, LucideIcon> = {
  Klausur: FileTextIcon,
  Test: ClipboardListIcon,
  Mündlich: MessageCircleIcon,
  Referat: PresentationIcon,
  Hausaufgabe: BookOpenIcon,
  Sonstiges: CircleQuestionMarkIcon,
};

/** Neutrales Standard-Icon für unbekannte Arten. */
export const DEFAULT_EXAM_KIND_ICON: LucideIcon = CircleQuestionMarkIcon;

/** Icon zur Art einer Leistung; unbekannte Arten erhalten das Standard-Icon. */
export function examKindIcon(kind: string): LucideIcon {
  return (EXAM_KIND_ICONS as Record<string, LucideIcon>)[kind] ?? DEFAULT_EXAM_KIND_ICON;
}
