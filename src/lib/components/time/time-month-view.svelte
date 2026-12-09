<script lang="ts">
  import type { TimeCategory, TimeEntry } from "$lib/ipc";
  import { categoryName, categoryTone } from "$lib/time-categories.js";
  import {
    formatDuration,
    monthGridDays,
    monthOfIso,
    WEEKDAY_NAMES_DE,
  } from "$lib/time-utils.js";
  import { cn } from "$lib/utils.js";

  type Props = {
    /** Anzuzeigender Monat als JJJJ-MM. */
    month: string;
    entries: TimeEntry[];
    /** Kategorien in ID-Reihenfolge (Namen + Farbtöne, Migration 0019). */
    categories: TimeCategory[];
    /** Klick auf eine Tageszelle (Anlege-Dialog mit vorbefülltem Datum). */
    onDayClick: (date: string) => void;
  };

  let { month, entries, categories, onDayClick }: Props = $props();

  const days = $derived(monthGridDays(month));

  /** Summen je Tag: Gesamtminuten + Minuten je Kategorie-ID. */
  const byDay = $derived.by(() => {
    const map = new Map<string, { total: number; perCategory: Map<number, number> }>();
    for (const entry of entries) {
      let bucket = map.get(entry.date);
      if (!bucket) {
        bucket = { total: 0, perCategory: new Map() };
        map.set(entry.date, bucket);
      }
      bucket.total += entry.duration_minutes;
      bucket.perCategory.set(
        entry.category_id,
        (bucket.perCategory.get(entry.category_id) ?? 0) + entry.duration_minutes,
      );
    }
    return map;
  });
</script>

<div class="overflow-x-auto rounded-md border bg-background">
  <div class="grid min-w-[720px] grid-cols-7">
    {#each WEEKDAY_NAMES_DE as name (name)}
      <div class="border-b border-r px-2 py-1.5 text-center text-xs font-semibold text-muted-foreground last:border-r-0">
        {name}
      </div>
    {/each}
    {#each days as day, i (day)}
      {@const bucket = byDay.get(day)}
      {@const inMonth = monthOfIso(day) === month}
      <div
        class={cn(
          "flex min-h-20 flex-col gap-1 border-b border-r p-1.5",
          (i + 1) % 7 === 0 && "border-r-0",
          !inMonth && "bg-muted/30",
        )}
        role="button"
        tabindex="0"
        aria-label={`Neuen Eintrag am ${day} anlegen`}
        title="Neuen Eintrag anlegen"
        onclick={() => onDayClick(day)}
        onkeydown={(event) => {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            onDayClick(day);
          }
        }}
      >
        <span
          class={cn(
            "text-xs tabular-nums",
            inMonth ? "font-semibold" : "text-muted-foreground/60",
          )}
        >
          {Number(day.slice(8, 10))}
        </span>
        {#if bucket}
          <span class="flex flex-wrap gap-1">
            {#each [...bucket.perCategory.entries()] as [categoryId, minutes] (categoryId)}
              <span
                class="time-cat inline-flex items-center gap-1 rounded px-1 py-px text-[10px] font-medium leading-tight"
                data-cat={categoryTone(categories, categoryId)}
                title={categoryName(categories, categoryId)}
              >
                <span class="size-1.5 rounded-full bg-current opacity-70" aria-hidden="true"></span>
                {minutes} Min
              </span>
            {/each}
          </span>
          <span class="mt-auto text-[10px] font-medium text-muted-foreground tabular-nums">
            Σ {formatDuration(bucket.total)}
          </span>
        {/if}
      </div>
    {/each}
  </div>
</div>
