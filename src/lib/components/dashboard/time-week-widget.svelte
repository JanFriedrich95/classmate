<script lang="ts">
  import type { DashboardTimeWeek, TimeCategory } from "$lib/ipc";
  import { formatHoursDe } from "$lib/dashboard-utils.js";
  import { categoryChartColor } from "$lib/time-categories.js";
  import DashboardWidget from "$lib/components/dashboard-widget.svelte";
  import ClockIcon from "@lucide/svelte/icons/clock";

  /**
   * Widget „Zeiterfassung“ (span 1, self-hiding): Summe der erfassten Minuten je
   * Kategorie für die aktuelle Woche (Mo–So) im Vergleich zur Vorwoche — reine
   * Zahlen, kein Chart. Self-hiding: rendert NULL, wenn BEIDE Wochen 0 Minuten haben.
   * Farbpunkte je Kategorie über die bestehende Kategorie-Farbverwaltung
   * (Name -> ID in listTimeCategories -> categoryChartColor).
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

  /** Self-hiding: beide Wochen ohne erfasste Minuten -> komplett NULL (nach dem Laden). */
  const hidden = $derived(
    !loading && week.current_total_minutes === 0 && week.previous_total_minutes === 0,
  );

  /** Differenz aktuelle vs. Vorwoche in Stunden (negativ = weniger als Vorwoche). */
  const diffMinutes = $derived(week.current_total_minutes - week.previous_total_minutes);

  /** „+2,0 h“ / „−1,5 h“ (Vorzeichen, deutsche Zahl); bei 0 ohne Vorzeichen. */
  const diffLabel = $derived(
    diffMinutes === 0 ? "0 h" : `${diffMinutes > 0 ? "+" : "−"}${formatHoursDe(Math.abs(diffMinutes))}`,
  );

  /** Kategorie-ID zur Farbauflösung über den Namen (unbekannt -> null -> dezentes Grau). */
  function categoryId(name: string): number | null {
    return categories.find((c) => c.name === name)?.id ?? null;
  }
</script>

{#if !hidden}
  <DashboardWidget title="Zeiterfassung" icon={ClockIcon} span={1} {loading}>
    <div class="flex flex-col gap-0.5 p-3">
      <p class="text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">Diese Woche</p>
      <p class="text-2xl font-semibold tabular-nums">{formatHoursDe(week.current_total_minutes)}</p>
      {#if week.previous_total_minutes > 0}
        <p class="text-xs text-muted-foreground">
          <span class="tabular-nums">{diffLabel}</span> gegenüber der Vorwoche
        </p>
      {:else if week.current_total_minutes > 0}
        <p class="text-xs text-muted-foreground">Erste erfasste Woche</p>
      {/if}
    </div>
    {#if week.current.length > 0}
      <ul class="flex max-h-48 flex-col gap-1.5 overflow-y-auto border-t px-3 py-2">
        {#each week.current as cat (cat.category)}
          {@const id = categoryId(cat.category)}
          <li class="flex items-center gap-2 text-sm">
            <span
              class="size-2 shrink-0 rounded-full"
              style:background-color={id !== null
                ? categoryChartColor(categories, id)
                : "var(--muted-foreground)"}
            ></span>
            <span class="truncate">{cat.category}</span>
            <span class="ml-auto shrink-0 text-xs whitespace-nowrap tabular-nums text-muted-foreground">
              {formatHoursDe(cat.minutes)}
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </DashboardWidget>
{/if}
