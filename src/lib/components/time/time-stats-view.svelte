<script lang="ts">
  import type { ChartConfiguration } from "chart.js";
  import { errorMessage, listTimeEntries, type Class, type Subject, type TimeCategory, type TimeEntry, type TimeEntryFilter } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import { categoryChartColor, categoryName, CATEGORY_TONES, CATEGORY_TONE_HEX } from "$lib/time-categories.js";
  import { addDaysIso, formatDuration, mondayOfWeek, monthNameDe, todayIso } from "$lib/time-utils.js";
  import {
    categoryDistribution,
    dailyTotals,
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
    /** Kategorien in ID-Reihenfolge (Namen + Chart-Farben, Migration 0019). */
    categories: TimeCategory[];
  };

  let { entries, filter, classes, subjects, categories }: Props = $props();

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
    const series = monthlySeries(monthEntries, months, categories);
    return {
      type: "bar",
      data: {
        labels: monthLabels,
        datasets: series.map((s) => ({
          label: categoryName(categories, s.category_id),
          data: s.data,
          backgroundColor: categoryChartColor(categories, s.category_id),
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
    const dist = categoryDistribution(entries, categories).filter((d) => d.minutes > 0);
    return {
      type: "doughnut",
      data: {
        labels: dist.map((d) => categoryName(categories, d.category_id)),
        datasets: [
          {
            data: dist.map((d) => d.minutes),
            backgroundColor: dist.map((d) => categoryChartColor(categories, d.category_id)),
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
            borderColor: CATEGORY_TONE_HEX[CATEGORY_TONES[0]],
            backgroundColor: CATEGORY_TONE_HEX[CATEGORY_TONES[0]],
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

  // --- Jahres-Heatmap (reines CSS-Grid, kein Chart.js) ---
  // Datensatz wie beim Monats-Chart (ohne Zeitraumfilter); Jahr = gewähltes Jahr bzw. aktuelles Jahr.
  const heatYear = $derived(yearSelection === ROLLING ? currentYear : Number(yearSelection));

  type HeatCell = { iso: string; minutes: number; level: 0 | 1 | 2 | 3 | 4 } | null;

  const heat = $derived.by(() => {
    const totals = dailyTotals(monthEntries);
    const max = Math.max(0, ...Object.values(totals));
    const start = mondayOfWeek(`${heatYear}-01-01`);
    const cells: HeatCell[] = [];
    const monthLabels: (string | null)[] = Array(53).fill(null);
    for (let i = 0; i < 53 * 7; i++) {
      const iso = addDaysIso(start, i);
      if (iso.slice(0, 4) !== String(heatYear)) {
        cells.push(null);
        continue;
      }
      const minutes = totals[iso] ?? 0;
      if (iso.slice(8, 10) === "01") {
        monthLabels[Math.floor(i / 7)] = monthNameDe(Number(iso.slice(5, 7))).slice(0, 3);
      }
      const level = (minutes === 0 ? 0 : Math.ceil((4 * minutes) / (max || 1))) as 0 | 1 | 2 | 3 | 4;
      cells.push({ iso, minutes, level });
    }
    const total = Object.values(totals).reduce((a, b) => a + b, 0);
    return { cells, monthLabels, max, total };
  });

  /** Hintergrundfarbe einer Heatmap-Zelle: 0 = Leer, sonst 4 Stufen in --primary. */
  function heatCellStyle(level: 0 | 1 | 2 | 3 | 4): string {
    if (level === 0) return "var(--muted)";
    const intensity = [0, 25, 45, 65, 90][level];
    return `color-mix(in oklab, var(--primary) ${intensity}%, transparent)`;
  }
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
        {#if filter.categoryId}
          <span class="text-xs text-muted-foreground">Kategorie: {categoryName(categories, filter.categoryId)}</span>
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
        {#if filter.categoryId}
          <span class="text-xs text-muted-foreground">Kategorie: {categoryName(categories, filter.categoryId)}</span>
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
        {#if filter.categoryId}
          <span class="text-xs text-muted-foreground">Kategorie: {categoryName(categories, filter.categoryId)}</span>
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

  <section class="space-y-2 rounded-md border bg-background p-3" aria-label="Jahres-Heatmap">
    <div class="flex flex-wrap items-baseline justify-between gap-2">
      <h2 class="text-sm font-semibold">Jahr {heatYear}</h2>
      <span class="text-xs text-muted-foreground">Gesamt: {formatDuration(heat.total)}</span>
    </div>
    {#if heat.total === 0}
      <p class="text-sm text-muted-foreground">Keine Einträge im Jahr {heatYear}.</p>
    {:else}
      <div class="overflow-x-auto pb-1">
        <!-- Monatsnamen über den Wochen-Spalten -->
        <div class="grid w-max gap-[2px] text-[10px] text-muted-foreground" style="grid-template-columns: repeat(53, 10px)">
          {#each heat.monthLabels as label, col (col)}
            <span class="truncate" style="grid-column-start: {col + 1}">{label ?? ""}</span>
          {/each}
        </div>
        <!-- 7 Zeilen (Mo–So), spaltenweise befüllt (grid-auto-flow: column) -->
        <div
          class="mt-1 grid w-max gap-[2px]"
          style="grid-template-rows: repeat(7, 10px); grid-auto-flow: column; grid-auto-columns: 10px"
        >
          {#each heat.cells as cell, i (i)}
            {#if cell}
              <div
                class="size-2.5 rounded-[2px]"
                style:background-color={heatCellStyle(cell.level)}
                title="{formatDateDe(cell.iso)}: {cell.minutes === 0 ? '—' : formatDuration(cell.minutes)}"
              ></div>
            {:else}
              <div class="size-2.5"></div>
            {/if}
          {/each}
        </div>
      </div>
      <div class="flex items-center gap-1 text-[10px] text-muted-foreground">
        <span>weniger</span>
        {#each [0, 1, 2, 3, 4] as level (level)}
          <div class="size-2.5 rounded-[2px]" style:background-color={heatCellStyle(level as 0 | 1 | 2 | 3 | 4)}></div>
        {/each}
        <span>mehr</span>
      </div>
    {/if}
  </section>
</div>
