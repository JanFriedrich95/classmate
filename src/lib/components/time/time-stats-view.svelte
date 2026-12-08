<script lang="ts">
  import type { ChartConfiguration } from "chart.js";
  import { errorMessage, listTimeEntries, type Class, type Subject, type TimeEntry, type TimeEntryFilter } from "$lib/ipc";
  import { formatDuration, monthNameDe, TIME_CATEGORY_LABELS, todayIso } from "$lib/time-utils.js";
  import {
    CATEGORY_CHART_COLORS,
    monthlySeries,
    rollingMonthKeys,
    yearMonthKeys,
    yearsOf,
  } from "$lib/time-charts.js";
  import TimeChart from "$lib/components/time/time-chart.svelte";
  import { readChartTheme } from "$lib/components/time/time-chart-theme.js";
  import * as Select from "$lib/components/ui/select/index.js";

  type Props = {
    /** Einträge mit dem kompletten Filter der Filterleiste (inkl. Zeitraum) — Semantik wie Listenansicht. */
    entries: TimeEntry[];
    /** Effektiver Filter der Filterleiste (für die Auswertungs-Ladung ohne Zeitraum). */
    filter: TimeEntryFilter;
    classes: Class[];
    subjects: Subject[];
  };

  let { entries, filter, classes, subjects }: Props = $props();

  // --- Theme: .dark-Klasse auf <html> beobachten, Chart-Farben aus den CSS-Variablen lesen ---
  let dark = $state(false);
  $effect(() => {
    dark = document.documentElement.classList.contains("dark");
    const observer = new MutationObserver(() => {
      dark = document.documentElement.classList.contains("dark");
    });
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
    return () => observer.disconnect();
  });
  const theme = $derived.by(() => {
    void dark;
    return readChartTheme();
  });

  // --- Monats-Chart: eigener Datensatz ohne Zeitraumfilter (12 Monate rollierend bzw.
  // wählbares Jahr), aber mit den übrigen Filtern (Kategorie/Klasse/Fach/Leistung) der Leiste. ---
  let monthEntries = $state<TimeEntry[]>([]);
  let loadError = $state<string | null>(null);
  $effect(() => {
    void (async () => {
      try {
        monthEntries = await listTimeEntries({ ...filter, dateFrom: null, dateTo: null });
        loadError = null;
      } catch (e) {
        loadError = errorMessage(e);
      }
    })();
  });

  const ROLLING = "rolling";
  let yearSelection = $state<string>(ROLLING);
  const currentYear = $derived(Number(todayIso().slice(0, 4)));
  const yearOptions = $derived(
    [ROLLING, ...yearsOf(monthEntries, currentYear).map(String)].map((value) => ({
      value,
      label: value === ROLLING ? "Rollierend (12 Monate)" : value,
    })),
  );

  const months = $derived(
    yearSelection === ROLLING ? rollingMonthKeys(todayIso()) : yearMonthKeys(Number(yearSelection)),
  );
  const monthLabels = $derived(
    months.map((m) => {
      const short = monthNameDe(Number(m.slice(5, 7))).slice(0, 3);
      return m.slice(5, 7) === "01" ? `${short} ${m.slice(0, 4)}` : short;
    }),
  );
  const monthTotal = $derived(monthEntries.reduce((sum, e) => sum + e.duration_minutes, 0));

  const monthlyConfig = $derived.by<ChartConfiguration>(() => {
    const series = monthlySeries(monthEntries, months);
    return {
      type: "bar",
      data: {
        labels: monthLabels,
        datasets: series.map((s) => ({
          label: TIME_CATEGORY_LABELS[s.category],
          data: s.data,
          backgroundColor: CATEGORY_CHART_COLORS[s.category],
          borderWidth: 0,
          stack: "minuten",
        })),
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        plugins: {
          legend: { labels: { color: theme.tick, boxWidth: 12, boxHeight: 12, usePointStyle: true, pointStyle: "rect" } },
          tooltip: {
            backgroundColor: theme.tooltipBg,
            titleColor: theme.tooltipText,
            bodyColor: theme.tooltipText,
            borderColor: theme.tooltipBorder,
            borderWidth: 1,
            callbacks: {
              label: (ctx) => ` ${ctx.dataset.label ?? ""}: ${formatDuration(Number(ctx.parsed.y))}`,
            },
          },
        },
        scales: {
          x: { stacked: true, ticks: { color: theme.tick }, grid: { color: theme.grid } },
          y: {
            stacked: true,
            beginAtZero: true,
            title: { display: true, text: "Minuten", color: theme.tick },
            ticks: { color: theme.tick },
            grid: { color: theme.grid },
          },
        },
      },
    };
  });
</script>

<div class="space-y-3">
  {#if loadError}
    <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
      {loadError}
    </p>
  {/if}

  <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Minuten je Kategorie pro Monat">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 class="text-sm font-semibold">Minuten je Kategorie pro Monat</h2>
      <Select.Root type="single" items={yearOptions} bind:value={yearSelection}>
        <Select.Trigger size="sm" class="w-48" aria-label="Jahr wählen">
          <Select.Value placeholder="Rollierend (12 Monate)" />
        </Select.Trigger>
        <Select.Content>
          {#each yearOptions as option (option.value)}
            <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
          {/each}
        </Select.Content>
      </Select.Root>
    </div>
    {#if monthTotal === 0}
      <p class="text-sm text-muted-foreground">Keine Einträge vorhanden.</p>
    {:else}
      <div class="relative h-72">
        <TimeChart config={monthlyConfig} class="absolute inset-0" />
      </div>
    {/if}
  </section>
</div>
