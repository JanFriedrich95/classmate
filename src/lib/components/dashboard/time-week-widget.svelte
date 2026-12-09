<script lang="ts">
  import type { DashboardTimeWeek, TimeCategory } from "$lib/ipc";
  import { formatHoursDe, timeSegments } from "$lib/dashboard-utils.js";
  import { categoryChartColor } from "$lib/time-categories.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import DashboardSection from "$lib/components/dashboard/dashboard-section.svelte";

  /**
   * Sektion „Zeiterfassung“ (rechte Spalte, kompakt und ohne eigenen Rahmen): erfasste
   * Arbeitszeit der aktuellen Woche, Vergleich zur Vorwoche, segmentierter Balken zur
   * Zeitverteilung (dynamisch aus den tatsächlichen Werten) und Kategorieliste mit den
   * bestehenden Kategoriefarben. Navigation zur bestehenden Zeiterfassung (/time).
   */
  let {
    week,
    categories,
    loading = false,
  }: {
    week: DashboardTimeWeek;
    /** Kategorien aus listTimeCategories() zur Farbauflösung (Namen sind UNIQUE). */
    categories: TimeCategory[];
    loading?: boolean;
  } = $props();

  /** Differenz aktuelle vs. Vorwoche in Minuten (negativ = weniger als Vorwoche). */
  const diffMinutes = $derived(week.current_total_minutes - week.previous_total_minutes);

  /** „+2,0 h zur Vorwoche“ / „−1,5 h zur Vorwoche“; bei 0 ohne Vorzeichen. */
  const diffLabel = $derived(
    diffMinutes === 0 ? "0 h" : `${diffMinutes > 0 ? "+" : "−"}${formatHoursDe(Math.abs(diffMinutes))}`,
  );

  /** Segmente des Balkens (Prozent je Kategorie, Summe exakt 100). */
  const segments = $derived(timeSegments(week.current));

  /** Kategorie-ID zur Farbauflösung über den Namen (unbekannt -> null -> dezentes Grau). */
  function categoryId(name: string): number | null {
    return categories.find((c) => c.name === name)?.id ?? null;
  }
</script>

<section aria-labelledby="dashboard-zeit">
  <DashboardSection id="dashboard-zeit" title="Zeiterfassung" meta="Diese Woche">
    {#if loading}
      <Skeleton class="h-40" aria-label="Zeiterfassung lädt" />
    {:else}
      <div class="flex flex-col gap-3">
        <div>
          <p class="text-3xl font-semibold tabular-nums">{formatHoursDe(week.current_total_minutes)}</p>
          {#if week.previous_total_minutes > 0}
            <p class="mt-0.5 text-xs text-muted-foreground">
              <span class="tabular-nums">{diffLabel}</span> zur Vorwoche
            </p>
          {:else if week.current_total_minutes > 0}
            <p class="mt-0.5 text-xs text-muted-foreground">Erste erfasste Woche</p>
          {:else}
            <p class="mt-0.5 text-xs text-muted-foreground">Noch keine Zeit diese Woche erfasst.</p>
          {/if}
        </div>
        {#if segments.length > 0}
          <div
            class="flex h-1.5 w-full overflow-hidden rounded-full bg-muted"
            role="img"
            aria-label={`Zeitverteilung: ${segments
              .map((s) => `${s.category} ${formatHoursDe(s.minutes)}`)
              .join(", ")}`}
          >
            {#each segments as seg (seg.category)}
              {@const id = categoryId(seg.category)}
              <span
                class="h-full"
                style:width={`${seg.percent}%`}
                style:background-color={id !== null ? categoryChartColor(categories, id) : "var(--muted-foreground)"}
              ></span>
            {/each}
          </div>
          <ul class="flex flex-col gap-1">
            {#each segments as seg (seg.category)}
              {@const id = categoryId(seg.category)}
              <li class="flex items-center gap-2 text-[13px]">
                <span
                  class="size-2 shrink-0 rounded-full"
                  style:background-color={id !== null
                    ? categoryChartColor(categories, id)
                    : "var(--muted-foreground)"}
                  aria-hidden="true"
                ></span>
                <span class="truncate">{seg.category}</span>
                <span class="ml-auto shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
                  {formatHoursDe(seg.minutes)}
                </span>
              </li>
            {/each}
          </ul>
        {/if}
        <a
          href="/time"
          class="self-start text-xs font-medium text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 rounded-sm"
        >
          Zeiterfassung öffnen →
        </a>
      </div>
    {/if}
  </DashboardSection>
</section>
