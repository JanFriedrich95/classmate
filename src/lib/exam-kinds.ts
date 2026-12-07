// Leistungsarten (exams.kind / exam_kinds-Tabelle, Migration 0012): kuratierte
// Lucide-Icon-Liste für den Icon-Picker (Verwaltung unter /config/stammdaten) und
// Auflösung Icon-Schlüssel -> Komponente (z. B. Raster-Spaltenkopf der Klassen-Übersicht).
// Die wählbaren Arten selbst kommen aus der DB (listExamKinds()); in exam_kinds.icon
// liegt der Lucide-Schlüssel (Migration 0014). Unbekannte/null -> neutrales Standard-Icon.

import type { LucideIcon } from "@lucide/svelte";
import FileTextIcon from "@lucide/svelte/icons/file-text";
import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
import MessageCircleIcon from "@lucide/svelte/icons/message-circle";
import PresentationIcon from "@lucide/svelte/icons/presentation";
import BookOpenIcon from "@lucide/svelte/icons/book-open";
import CircleQuestionMarkIcon from "@lucide/svelte/icons/circle-question-mark";
import PencilIcon from "@lucide/svelte/icons/pencil";
import StarIcon from "@lucide/svelte/icons/star";
import AwardIcon from "@lucide/svelte/icons/award";
import MedalIcon from "@lucide/svelte/icons/medal";
import TrophyIcon from "@lucide/svelte/icons/trophy";
import CrownIcon from "@lucide/svelte/icons/crown";
import TargetIcon from "@lucide/svelte/icons/target";
import ZapIcon from "@lucide/svelte/icons/zap";
import LightbulbIcon from "@lucide/svelte/icons/lightbulb";
import RocketIcon from "@lucide/svelte/icons/rocket";
import GemIcon from "@lucide/svelte/icons/gem";
import DiamondIcon from "@lucide/svelte/icons/diamond";
import HeartIcon from "@lucide/svelte/icons/heart";
import ThumbsUpIcon from "@lucide/svelte/icons/thumbs-up";
import ThumbsDownIcon from "@lucide/svelte/icons/thumbs-down";
import CircleCheckIcon from "@lucide/svelte/icons/circle-check";
import InfoIcon from "@lucide/svelte/icons/info";
import BellIcon from "@lucide/svelte/icons/bell";
import BookmarkIcon from "@lucide/svelte/icons/bookmark";
import FlagIcon from "@lucide/svelte/icons/flag";
import TagIcon from "@lucide/svelte/icons/tag";
import FolderIcon from "@lucide/svelte/icons/folder";
import ArchiveIcon from "@lucide/svelte/icons/archive";
import GiftIcon from "@lucide/svelte/icons/gift";
import GamepadIcon from "@lucide/svelte/icons/gamepad";
import PuzzleIcon from "@lucide/svelte/icons/puzzle";
import BlocksIcon from "@lucide/svelte/icons/blocks";
import HammerIcon from "@lucide/svelte/icons/hammer";
import WrenchIcon from "@lucide/svelte/icons/wrench";
import CalculatorIcon from "@lucide/svelte/icons/calculator";
import FlaskConicalIcon from "@lucide/svelte/icons/flask-conical";
import MicroscopeIcon from "@lucide/svelte/icons/microscope";
import TelescopeIcon from "@lucide/svelte/icons/telescope";
import SigmaIcon from "@lucide/svelte/icons/sigma";
import GraduationCapIcon from "@lucide/svelte/icons/graduation-cap";
import SchoolIcon from "@lucide/svelte/icons/school";
import LandmarkIcon from "@lucide/svelte/icons/landmark";
import ScaleIcon from "@lucide/svelte/icons/scale";
import CalendarIcon from "@lucide/svelte/icons/calendar";
import ClockIcon from "@lucide/svelte/icons/clock";
import MailIcon from "@lucide/svelte/icons/mail";
import GlobeIcon from "@lucide/svelte/icons/globe";
import EyeIcon from "@lucide/svelte/icons/eye";
import ShieldIcon from "@lucide/svelte/icons/shield";
import type { ExamKind } from "./ipc";

/** Ein wählbares Icon im Picker: Lucide-Schlüssel (wird in exam_kinds.icon gespeichert). */
export interface ExamKindIconOption {
  key: string;
  label: string;
  icon: LucideIcon;
}

/**
 * Kuratierte Icon-Liste für den Icon-Picker der Leistungsarten (50 Icons).
 * Absichtlich eine Whitelist statt aller ~2000 Lucide-Icons: der Picker bleibt
 * übersichtlich und gespeicherte Schlüssel sind validierbar. key = Lucide-Name,
 * identisch mit dem Backfill der Default-Arten in Migration 0014.
 */
export const EXAM_KIND_ICON_OPTIONS: ExamKindIconOption[] = [
  { key: "file-text", label: "Dokument", icon: FileTextIcon },
  { key: "clipboard-list", label: "Klemmbrett", icon: ClipboardListIcon },
  { key: "message-circle", label: "Sprechblase", icon: MessageCircleIcon },
  { key: "presentation", label: "Präsentation", icon: PresentationIcon },
  { key: "book-open", label: "Buch", icon: BookOpenIcon },
  { key: "circle-question-mark", label: "Fragezeichen", icon: CircleQuestionMarkIcon },
  { key: "pencil", label: "Stift", icon: PencilIcon },
  { key: "star", label: "Stern", icon: StarIcon },
  { key: "award", label: "Auszeichnung", icon: AwardIcon },
  { key: "medal", label: "Medaille", icon: MedalIcon },
  { key: "trophy", label: "Pokal", icon: TrophyIcon },
  { key: "crown", label: "Krone", icon: CrownIcon },
  { key: "target", label: "Zielscheibe", icon: TargetIcon },
  { key: "zap", label: "Blitz", icon: ZapIcon },
  { key: "lightbulb", label: "Glühbirne", icon: LightbulbIcon },
  { key: "rocket", label: "Rakete", icon: RocketIcon },
  { key: "gem", label: "Edelstein", icon: GemIcon },
  { key: "diamond", label: "Diamant", icon: DiamondIcon },
  { key: "heart", label: "Herz", icon: HeartIcon },
  { key: "thumbs-up", label: "Daumen hoch", icon: ThumbsUpIcon },
  { key: "thumbs-down", label: "Daumen runter", icon: ThumbsDownIcon },
  { key: "circle-check", label: "Haken", icon: CircleCheckIcon },
  { key: "info", label: "Info", icon: InfoIcon },
  { key: "bell", label: "Glocke", icon: BellIcon },
  { key: "bookmark", label: "Lesezeichen", icon: BookmarkIcon },
  { key: "flag", label: "Flagge", icon: FlagIcon },
  { key: "tag", label: "Etikett", icon: TagIcon },
  { key: "folder", label: "Ordner", icon: FolderIcon },
  { key: "archive", label: "Archiv", icon: ArchiveIcon },
  { key: "gift", label: "Geschenk", icon: GiftIcon },
  { key: "gamepad", label: "Gamepad", icon: GamepadIcon },
  { key: "puzzle", label: "Puzzle", icon: PuzzleIcon },
  { key: "blocks", label: "Bausteine", icon: BlocksIcon },
  { key: "hammer", label: "Hammer", icon: HammerIcon },
  { key: "wrench", label: "Schraubenschlüssel", icon: WrenchIcon },
  { key: "calculator", label: "Taschenrechner", icon: CalculatorIcon },
  { key: "flask-conical", label: "Labor", icon: FlaskConicalIcon },
  { key: "microscope", label: "Mikroskop", icon: MicroscopeIcon },
  { key: "telescope", label: "Teleskop", icon: TelescopeIcon },
  { key: "sigma", label: "Sigma", icon: SigmaIcon },
  { key: "graduation-cap", label: "Abschlusshut", icon: GraduationCapIcon },
  { key: "school", label: "Schule", icon: SchoolIcon },
  { key: "landmark", label: "Gebäude", icon: LandmarkIcon },
  { key: "scale", label: "Waage", icon: ScaleIcon },
  { key: "calendar", label: "Kalender", icon: CalendarIcon },
  { key: "clock", label: "Uhr", icon: ClockIcon },
  { key: "mail", label: "Brief", icon: MailIcon },
  { key: "globe", label: "Globus", icon: GlobeIcon },
  { key: "eye", label: "Auge", icon: EyeIcon },
  { key: "shield", label: "Schild", icon: ShieldIcon },
];

const ICONS_BY_KEY: Map<string, LucideIcon> = new Map(
  EXAM_KIND_ICON_OPTIONS.map((o) => [o.key, o.icon]),
);

/** Neutrales Standard-Icon für Arten ohne gesetztes/unbekanntem Icon. */
export const DEFAULT_EXAM_KIND_ICON: LucideIcon = CircleQuestionMarkIcon;

/** Löst einen gespeicherten Icon-Schlüssel zur Komponente auf; unbekannt/null -> Standard-Icon. */
export function examKindIconComponent(key: string | null | undefined): LucideIcon {
  return (key && ICONS_BY_KEY.get(key)) || DEFAULT_EXAM_KIND_ICON;
}

/**
 * Icon zur Art einer Leistung, aufgelöst über die geladenen Leistungsarten
 * (deren icon-Spalte). Unbekannte Arten (ältere Daten, freie Namen) erhalten das Standard-Icon.
 */
export function examKindIcon(kindName: string, kinds: ExamKind[]): LucideIcon {
  const kind = kinds.find((k) => k.name === kindName);
  return examKindIconComponent(kind?.icon);
}
