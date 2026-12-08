<script lang="ts">
  import type { TimeEntry } from "$lib/ipc";
  import {
    blockGeometry,
    clickToTimeWindow,
    DAY_END_HOUR,
    DAY_SPAN_MINUTES,
    DAY_START_HOUR,
    formatDuration,
    TIME_CATEGORY_LABELS,
    todayIso,
    WEEKDAY_NAMES_DE,
  } from "$lib/time-utils.js";
  import { formatDateShortDe } from "$lib/date-format.js";
  import { cn } from "$lib/utils.js";

  type Props = {
    /** Die 7 ISO-Tage der Woche (Mo–So). Sa/So-Spalten werden nur gerendert, wenn Einträge vorliegen. */
    days: string[];
    entries: TimeEntry[];
    /** Klick auf einen Block oder Badge (Edit-Dialog). */
    onEntryClick: (entry: TimeEntry) => void;
    /** Klick auf freie Fläche einer Tagesspalte (Anlege-Dialog mit vorbefülltem Fenster). */
    onSlotClick: (date: string, start: string, end: string) => void;
  };

  let { days, entries, onEntryClick, onSlotClick }: Props = $props();

  /** Höhe einer Stunde in px (als CSS-Variable für Grid und Geometrie). */
  const HOUR_H = 56;
  const columnHeightPx = DAY_SPAN_MINUTES / 60 * HOUR_H;

  /** Einträge je Tag, aufgeteilt in Blöcke (mit Uhrzeit) und Badges (ohne Uhrzeit). */
  const byDay = $derived.by(() => {
    const map = new Map<string, { timed: TimeEntry[]; untimed: TimeEntry[] }>();
    for (const day of days) map.set(day, { timed: [], untimed: [] });
    for (const entry of entries) {
      const bucket = map.get(entry.date);
      if (!bucket) continue;
      if (entry.start_time && entry.end_time) bucket.timed.push(entry);
      else bucket.untimed.push(entry);
    }
    return map;
  });

  /** Sa/So nur anzeigen, wenn in der Woche Einträge an diesen Tagen existieren. */
  const visibleDays = $derived(
    days.filter((day, index) => index < 5 || entries.some((e) => e.date === day)),
  );

  /** Stunden der Zeitskala (07:00 bis 18:00 als Label). */
  const hours = Array.from(
    { length: DAY_END_HOUR - DAY_START_HOUR },
    (_, i) => DAY_START_HOUR + i,
  );

  function weekdayIndex(iso: string): number {
    // days[0] ist Montag; Wochentag direkt aus dem Datum: Mo=1 … So=0 -> Index Mo=0.
    const d = new Date(`${iso}T12:00:00`);
    return (d.getDay() + 6) % 7;
  }

  function handleSlotClick(event: MouseEvent, date: string) {
    const target = event.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const { start, end } = clickToTimeWindow(event.clientY - rect.top, rect.height || columnHeightPx);
    onSlotClick(date, start, end);
  }
</script>

<div class="overflow-x-auto rounded-md border bg-background">
  <div
    class="grid min-w-[720px]"
    style:grid-template-columns={`3rem repeat(${visibleDays.length}, minmax(0, 1fr))`}
  >
    <!-- Kopfzeile: leere Ecke + Spaltenköpfe mit Datum und Badges (Einträge ohne Uhrzeit) -->
    <div class="border-b border-r bg-muted/30"></div>
    {#each visibleDays as day (day)}
      {@const bucket = byDay.get(day)}
      <div class={cn("border-b border-r px-1.5 py-1.5 last:border-r-0", day === todayIso() && "bg-primary/5")}>
        <div class="flex items-baseline gap-1.5">
          <span class="text-xs font-semibold">{WEEKDAY_NAMES_DE[weekdayIndex(day)]}</span>
          <span class="text-xs text-muted-foreground tabular-nums">{formatDateShortDe(day)}</span>
        </div>
        {#if bucket && bucket.untimed.length > 0}
          <div class="mt-1 flex flex-wrap gap-1">
            {#each bucket.untimed as entry (entry.id)}
              <button
                type="button"
                class="time-cat rounded px-1.5 py-0.5 text-[11px] font-medium leading-tight hover:brightness-95 focus-visible:ring-2 focus-visible:ring-focus/80"
                data-cat={entry.category}
                onclick={() => onEntryClick(entry)}
                title={`${TIME_CATEGORY_LABELS[entry.category]} — ${formatDuration(entry.duration_minutes)} (bearbeiten)`}
              >
                {TIME_CATEGORY_LABELS[entry.category]} · {entry.duration_minutes} Min
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/each}

    <!-- Zeitlabels links -->
    <div class="border-r bg-muted/30">
      {#each hours as hour (hour)}
        <div
          class="relative border-b border-border/60 pr-1 text-right text-[10px] text-muted-foreground"
          style:height="{HOUR_H}px"
        >
          <span class="absolute -top-2 right-1 bg-transparent">{String(hour).padStart(2, "0")}:00</span>
        </div>
      {/each}
    </div>

    <!-- Tagesspalten -->
    {#each visibleDays as day (day)}
      {@const bucket = byDay.get(day)}
      <div
        class="relative border-r last:border-r-0"
        style:height="{columnHeightPx}px"
        role="button"
        tabindex="0"
        aria-label={`Neuen Eintrag am ${day} anlegen`}
        onclick={(event) => handleSlotClick(event, day)}
        onkeydown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            onSlotClick(day, "09:00", "10:00");
          }
        }}
      >
        {#each hours as hour (hour)}
          <div class="pointer-events-none absolute right-0 left-0 border-b border-border/60" style:top="{(hour - DAY_START_HOUR) * HOUR_H}px"></div>
        {/each}
        {#if bucket}
          {#each bucket.timed as entry (entry.id)}
            {@const geo = blockGeometry(entry.start_time!, entry.end_time!)}
            <button
              type="button"
              class="time-cat absolute right-0.5 left-0.5 z-10 overflow-hidden rounded px-1 py-0.5 text-left text-[11px] leading-tight hover:brightness-95 focus-visible:ring-2 focus-visible:ring-focus/80"
              data-cat={entry.category}
              style:top="{geo.top}%; height: {geo.height}%"
              onclick={(event) => {
                event.stopPropagation();
                onEntryClick(entry);
              }}
              title={`${entry.start_time}–${entry.end_time} · ${TIME_CATEGORY_LABELS[entry.category]} · ${formatDuration(entry.duration_minutes)} (bearbeiten)`}
            >
              <span class="block truncate font-semibold tabular-nums">
                {entry.start_time}–{entry.end_time}
              </span>
              <span class="block truncate">{TIME_CATEGORY_LABELS[entry.category]}</span>
              {#if geo.height > 6}
                <span class="block truncate text-[10px] opacity-80">{formatDuration(entry.duration_minutes)}</span>
              {/if}
            </button>
          {/each}
        {/if}
      </div>
    {/each}
  </div>
</div>
