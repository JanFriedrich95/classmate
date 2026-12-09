<script lang="ts">
  import type { DashboardClass, DashboardRecentGrade, GradingScheme } from "$lib/ipc";
  import { formatGrade, kindLabel, relativeDateLabel, schemeForClass } from "$lib/dashboard-utils.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import DashboardWidget from "$lib/components/dashboard-widget.svelte";
  import ClockIcon from "@lucide/svelte/icons/clock";

  /** Maximal sichtbare Einträge der Kompakt-Liste (das Widget kappt nur die Anzeige). */
  const MAX_ROWS = 5;

  /**
   * Widget „Zuletzt erfasste Noten“ (span 3, self-hiding): kompakte Liste mit maximal
   * 5 Einträgen, einzeilig je Eintrag — Schüler · Note (Score-Farbe) · Art · Klasse ·
   * relatives Datum. interner Scroll über maxHeight des Wrappers (max-h-64).
   */
  let {
    grades,
    schemes,
    classes,
    today,
    loading = false,
  }: {
    grades: DashboardRecentGrade[];
    schemes: GradingScheme[];
    classes: DashboardClass[];
    /** Heutiges Datum als ISO-String (JJJJ-MM-TT) für das relative Datum. */
    today: string;
    loading?: boolean;
  } = $props();

  const visibleGrades = $derived(grades.slice(0, MAX_ROWS));

  /** Score-Farbe der Note; null wenn Färbung deaktiviert (Einstellungen) oder außerhalb der Skala. */
  function gradeColorTextClass(grade: DashboardRecentGrade): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(grade.value, schemeForClass(schemes, classes, grade.class_id));
  }
</script>

<DashboardWidget
  title="Zuletzt erfasste Noten"
  icon={ClockIcon}
  count={grades.length}
  span={3}
  maxHeight="max-h-64"
  {loading}
  selfHiding
>
  <ul class="flex flex-col divide-y divide-border">
    {#each visibleGrades as grade (grade.grade_id)}
      {@const scheme = schemeForClass(schemes, classes, grade.class_id)}
      <li class="flex items-baseline gap-2 px-3 py-1.5 text-sm">
        <span class="truncate font-medium">{grade.first_name} {grade.last_name}</span>
        <span class="text-muted-foreground" aria-hidden="true">·</span>
        <span class={cn("font-semibold whitespace-nowrap tabular-nums", gradeColorTextClass(grade))}>
          {formatGrade(grade.value, scheme)}
        </span>
        <span class="text-muted-foreground" aria-hidden="true">·</span>
        <span class="whitespace-nowrap text-xs text-muted-foreground">{kindLabel(grade)}</span>
        <span class="truncate text-xs text-muted-foreground">{grade.class_name}</span>
        <span class="ml-auto shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
          {relativeDateLabel(grade.date, today)}
        </span>
      </li>
    {/each}
  </ul>
</DashboardWidget>
