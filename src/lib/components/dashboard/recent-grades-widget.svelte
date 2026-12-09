<script lang="ts">
  import type { DashboardClass, DashboardRecentGrade, GradingScheme } from "$lib/ipc";
  import { dayDiff, formatGrade, kindLabel, schemeForClass } from "$lib/dashboard-utils.js";
  import { formatDateLongDe, formatDateWeekdayDe } from "$lib/date-format.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import DashboardSection from "$lib/components/dashboard/dashboard-section.svelte";

  /** Maximal sichtbare Einträge (das Widget kappt nur die Anzeige). */
  const MAX_ROWS = 5;

  /**
   * Sektion „Zuletzt erfasste Noten“ (rechte Spalte, kompakt ohne eigenen Rahmen): max. 5
   * Einträge, gruppiert nach Erfassungstag — Schüler, Art · Klasse, Note rechtsbündig mit
   * dezenter Notenfarblogik. Es existiert keine allgemeine Aktivitätsansicht, daher der
   * explizite Titel; „Alle Noten“ verweist auf die Klassenübersicht.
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
    /** Heutiges Datum als ISO-String (JJJJ-MM-TT) für die Tagesgruppen-Labels. */
    today: string;
    loading?: boolean;
  } = $props();

  /** Auf MAX_ROWS gekappte Einträge. */
  const visibleGrades = $derived(grades.slice(0, MAX_ROWS));

  interface DayGroup {
    date: string;
    label: string;
    items: DashboardRecentGrade[];
  }

  /** Gruppiert die sichtbaren Einträge nach Erfassungstag (Reihenfolge bleibt erhalten). */
  const groups = $derived.by(() => {
    const out: DayGroup[] = [];
    for (const grade of visibleGrades) {
      const last = out[out.length - 1];
      if (last && last.date === grade.date) {
        last.items.push(grade);
      } else {
        const diff = dayDiff(grade.date, today);
        const label =
          diff === 0
            ? "Heute"
            : diff === -1
              ? "Gestern"
              : grade.date.slice(0, 4) === today.slice(0, 4)
                ? formatDateWeekdayDe(grade.date)
                : formatDateLongDe(grade.date);
        out.push({ date: grade.date, label, items: [grade] });
      }
    }
    return out;
  });

  /** Dezente Score-Textfarbe der Note; null wenn Färbung deaktiviert oder außerhalb der Skala. */
  function gradeColorTextClass(grade: DashboardRecentGrade): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(grade.value, schemeForClass(schemes, classes, grade.class_id));
  }
</script>

<section aria-labelledby="dashboard-aktivitaeten">
  <DashboardSection id="dashboard-aktivitaeten" title="Zuletzt erfasste Noten">
    {#if loading}
      <Skeleton class="h-40" aria-label="Zuletzt erfasste Noten lädt" />
    {:else if groups.length === 0}
      <p class="px-1 py-1 text-sm text-muted-foreground">Noch keine Noten erfasst.</p>
    {:else}
      <div class="flex flex-col gap-3">
        {#each groups as group (group.date)}
          <div>
            <p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
              {group.label}
            </p>
            <ul class="flex flex-col divide-y divide-border">
              {#each group.items as grade (grade.grade_id)}
                {@const scheme = schemeForClass(schemes, classes, grade.class_id)}
                <li class="flex items-baseline gap-2 py-1.5 text-[13px]">
                  <span class="min-w-0 flex-1 truncate">
                    <span class="font-medium">{grade.first_name} {grade.last_name}</span>
                    <span class="block truncate text-xs text-muted-foreground">
                      {kindLabel(grade)} · {grade.class_name}
                    </span>
                  </span>
                  <span
                    class={cn(
                      "shrink-0 font-semibold whitespace-nowrap tabular-nums",
                      gradeColorTextClass(grade),
                    )}
                  >
                    {formatGrade(grade.value, scheme)}
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
        <a
          href="/classes"
          class="self-start text-xs font-medium text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 rounded-sm"
        >
          Alle Noten →
        </a>
      </div>
    {/if}
  </DashboardSection>
</section>
