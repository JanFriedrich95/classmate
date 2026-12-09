<script lang="ts">
  import type { DashboardIncompleteExam } from "$lib/ipc";
  import { examTitle } from "$lib/dashboard-utils.js";
  import { cn } from "$lib/utils.js";
  import DashboardWidget from "$lib/components/dashboard-widget.svelte";
  import HourglassIcon from "@lucide/svelte/icons/hourglass";

  /** Ab diesem Alter (Tage) gilt ein Eintrag als dringend (rote Hervorhebung). */
  const URGENT_DAYS = 7;

  /**
   * Widget „Korrektur-Rückstand" (span 3, self-hiding): unvollständige Leistungen in
   * der Backend-Sortierung (am längsten offen zuerst), einzeilig je Eintrag —
   * Klasse · Art/Titel · „x/y Noten" · „seit N Tagen". Ab 7 Tagen offen werden
   * Klasse/Art-Titel und der Zähler-Chip rot hervorgehoben (genau zwei Zustände).
   */
  let {
    exams,
    loading = false,
  }: {
    exams: DashboardIncompleteExam[];
    loading?: boolean;
  } = $props();

  /** „heute fällig" / „seit 1 Tag" / „seit N Tagen". */
  function sinceLabel(daysSince: number): string {
    if (daysSince === 0) return "heute fällig";
    if (daysSince === 1) return "seit 1 Tag";
    return `seit ${daysSince} Tagen`;
  }
</script>

<DashboardWidget
  title="Korrektur-Rückstand"
  icon={HourglassIcon}
  count={exams.length}
  span={3}
  maxHeight="max-h-64"
  {loading}
  selfHiding
>
  <ul class="flex flex-col divide-y divide-border">
    {#each exams as exam (exam.exam_id)}
      {@const urgent = exam.days_since >= URGENT_DAYS}
      <li>
        <a
          href={`/assessments/${exam.exam_id}`}
          class="flex items-baseline gap-2 px-3 py-1.5 text-sm hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
          title={`${examTitle(exam)} — Noten erfassen`}
        >
          <span
            class={cn("truncate font-medium", urgent && "text-destructive")}
            title={`${exam.class_name} · ${examTitle(exam)}`}
          >
            {exam.class_name} · {examTitle(exam)}
          </span>
          <span
            class={cn(
              "shrink-0 rounded-full border px-1.5 py-0.5 text-xs whitespace-nowrap tabular-nums",
              urgent
                ? "border-destructive/50 bg-destructive/10 text-destructive"
                : "text-muted-foreground",
            )}
            title={`${exam.entered} von ${exam.total} Noten erfasst`}
          >
            {exam.entered}/{exam.total}
          </span>
          <span
            class={cn(
              "ml-auto shrink-0 text-xs whitespace-nowrap tabular-nums",
              urgent ? "font-medium text-destructive" : "text-muted-foreground",
            )}
          >
            {sinceLabel(exam.days_since)}
          </span>
        </a>
      </li>
    {/each}
  </ul>
</DashboardWidget>
