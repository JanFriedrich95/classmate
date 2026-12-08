<script lang="ts">
  import type { ChartConfiguration } from "chart.js";
  import { errorMessage, listTimeEntries, type Class, type Subject, type TimeEntry, type TimeEntryFilter } from "$lib/ipc";
  import { formatDuration, monthNameDe, TIME_CATEGORY_LABELS, todayIso } from "$lib/time-utils.js";
  import {
    CATEGORY_CHART_COLORS,
    categoryDistribution,
    monthlySeries,
    rollingMonthKeys,
    sumByDimension,
    weeklySeries,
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

  // --- Donut: nur mit aktivem Zeitraumfilter (Semantik wie Listenansicht) ---
  const hasDateRange = $derived(Boolean(filter.dateFrom && filter.dateTo));
  const rangeTotal = $derived(entries.reduce((sum, e) => sum + e.duration_minutes, 0));

  const donutConfig = $derived.by<ChartConfiguration>(() => {
    const dist = categoryDistribution(entries).filter((d) => d.minutes > 0);
    return {
      type: "doughnut",
      data: {
        labels: dist.map((d) => TIME_CATEGORY_LABELS[d.category]),
        datasets: [
          {
            data: dist.map((d) => d.minutes),
            backgroundColor: dist.map((d) => CATEGORY_CHART_COLORS[d.category]),
            borderColor: theme.tooltipBg,
            borderWidth: 1,
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        cutout: "60%",
        plugins: {
          legend: { position: "bottom", labels: { color: theme.tick, boxWidth: 12, boxHeight: 12, usePointStyle: true, pointStyle: "rect" } },
          tooltip: {
            backgroundColor: theme.tooltipBg,
            titleColor: theme.tooltipText,
            bodyColor: theme.tooltipText,
            borderColor: theme.tooltipBorder,
            borderWidth: 1,
            callbacks: {
              label: (ctx) => ` ${ctx.label ?? ""}: ${formatDuration(Number(ctx.parsed))}`,
            },
          },
        },
      },
    };
  });

  // --- Wochen-Linienchart: Summe je ISO-Kalenderwoche (Kategorie-Filter wirkt über `entries`) ---
  const weeks = $derived(weeklySeries(entries));

  const weeklyConfig = $derived.by<ChartConfiguration>(() => {
    return {
      type: "line",
      data: {
        labels: weeks.map((w) => w.key),
        datasets: [
          {
            label: "Minuten je Woche",
            data: weeks.map((w) => w.minutes),
            borderColor: CATEGORY_CHART_COLORS.unterricht,
            backgroundColor: CATEGORY_CHART_COLORS.unterricht,
            pointRadius: 3,
            tension: 0.2,
            fill: false,
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        plugins: {
          legend: { display: false },
          tooltip: {
            backgroundColor: theme.tooltipBg,
            titleColor: theme.tooltipText,
            bodyColor: theme.tooltipText,
            borderColor: theme.tooltipBorder,
            borderWidth: 1,
            callbacks: {
              label: (ctx) => ` ${formatDuration(Number(ctx.parsed.y))}`,
            },
          },
        },
        scales: {
          x: { ticks: { color: theme.tick, maxRotation: 45 }, grid: { color: theme.grid } },
          y: {
            beginAtZero: true,
            title: { display: true, text: "Minuten", color: theme.tick },
            ticks: { color: theme.tick },
            grid: { color: theme.grid },
          },
        },
      },
    };
  });

  // --- Balken je Fach / je Klasse (Kategorie-Filter wirkt über `entries`) ---
  function dimensionConfig(
    rows: { id: number | null; minutes: number }[],
    labelOf: (id: number | null) => string,
  ): ChartConfiguration {
    return {
      type: "bar",
      data: {
        labels: rows.map((r) => labelOf(r.id)),
        datasets: [
          {
            label: "Minuten gesamt",
            data: rows.map((r) => r.minutes),
            backgroundColor: theme.accent,
            borderWidth: 0,
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        plugins: {
          legend: { display: false },
          tooltip: {
            backgroundColor: theme.tooltipBg,
            titleColor: theme.tooltipText,
            bodyColor: theme.tooltipText,
            borderColor: theme.tooltipBorder,
            borderWidth: 1,
            callbacks: {
              label: (ctx) => ` ${formatDuration(Number(ctx.parsed.y))}`,
            },
          },
        },
        scales: {
          x: { ticks: { color: theme.tick, maxRotation: 45 }, grid: { display: false } },
          y: {
            beginAtZero: true,
            title: { display: true, text: "Minuten", color: theme.tick },
            ticks: { color: theme.tick },
            grid: { color: theme.grid },
          },
        },
      },
    };
  }

  const bySubject = $derived(sumByDimension(entries, "subject_id"));
  const byClass = $derived(sumByDimension(entries, "class_id"));
  const subjectName = $derived((id: number | null) =>
    id === null ? "— (ohne Fach)" : (subjects.find((s) => s.id === id)?.name ?? "—"));
  const classLabel = $derived((id: number | null) =>
    id === null ? "— (ohne Klasse)" : (classes.find((c) => c.id === id)?.name ?? "—"));
  const subjectConfig = $derived(dimensionConfig(bySubject, subjectName));
  const classConfig = $derived(dimensionConfig(byClass, classLabel));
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

  <div class="grid gap-3 lg:grid-cols-2">
    <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Kategorie-Verteilung im Zeitraum">
      <h2 class="text-sm font-semibold">Kategorie-Verteilung</h2>
      {#if !hasDateRange}
        <p class="text-sm text-muted-foreground">
          Zeitraum „Von“/„Bis“ in der Filterleiste setzen, um die Verteilung zu sehen.
        </p>
      {:else if rangeTotal === 0}
        <p class="text-sm text-muted-foreground">Keine Einträge im gewählten Zeitraum.</p>
      {:else}
        <div class="relative h-64">
          <TimeChart config={donutConfig} class="absolute inset-0" />
        </div>
      {/if}
    </section>

    <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Summe je Kalenderwoche">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h2 class="text-sm font-semibold">Summe je Kalenderwoche</h2>
        {#if filter.category}
          <span class="text-xs text-muted-foreground">Kategorie: {TIME_CATEGORY_LABELS[filter.category]}</span>
        {/if}
      </div>
      {#if weeks.length === 0}
        <p class="text-sm text-muted-foreground">Keine Einträge vorhanden.</p>
      {:else}
        <div class="relative h-64">
          <TimeChart config={weeklyConfig} class="absolute inset-0" />
        </div>
      {/if}
    </section>
  </div>

  <div class="grid gap-3 lg:grid-cols-2">
    <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Summe Minuten je Fach">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h2 class="text-sm font-semibold">Summe je Fach</h2>
        {#if filter.category}
          <span class="text-xs text-muted-foreground">Kategorie: {TIME_CATEGORY_LABELS[filter.category]}</span>
        {/if}
      </div>
      {#if bySubject.length === 0}
        <p class="text-sm text-muted-foreground">Keine Einträge vorhanden.</p>
      {:else}
        <div class="relative h-64">
          <TimeChart config={subjectConfig} class="absolute inset-0" />
        </div>
      {/if}
    </section>

    <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Summe Minuten je Klasse">
      <div class="flex flex-wrap items-baseline justify-between gap-2">
        <h2 class="text-sm font-semibold">Summe je Klasse</h2>
        {#if filter.category}
          <span class="text-xs text-muted-foreground">Kategorie: {TIME_CATEGORY_LABELS[filter.category]}</span>
        {/if}
      </div>
      {#if byClass.length === 0}
        <p class="text-sm text-muted-foreground">Keine Einträge vorhanden.</p>
      {:else}
        <div class="relative h-64">
          <TimeChart config={classConfig} class="absolute inset-0" />
        </div>
      {/if}
    </section>
  </div>
</div>
