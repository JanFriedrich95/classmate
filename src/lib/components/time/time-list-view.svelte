<script lang="ts">
  import type { TimeCategory, TimeEntry } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import { categoryName, categoryTone } from "$lib/time-categories.js";
  import { formatDuration } from "$lib/time-utils.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";

  type Props = {
    entries: TimeEntry[];
    /** Kategorien in ID-Reihenfolge (Name + Farbton, Migration 0019). */
    categories: TimeCategory[];
    className: (id: number) => string;
    subjectName: (id: number) => string;
    examLabel: (id: number) => string;
    onEntryClick: (entry: TimeEntry) => void;
  };

  let { entries, categories, className, subjectName, examLabel, onEntryClick }: Props = $props();
</script>

{#if entries.length > 0}
  <div class="rounded-md border bg-background">
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>Datum</TableHead>
          <TableHead>Zeit</TableHead>
          <TableHead>Dauer</TableHead>
          <TableHead>Kategorie</TableHead>
          <TableHead>Klasse</TableHead>
          <TableHead>Fach</TableHead>
          <TableHead>Leistung</TableHead>
          <TableHead>Notiz</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {#each entries as entry (entry.id)}
          <TableRow
            class="cursor-pointer"
            onclick={() => onEntryClick(entry)}
            onkeydown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onEntryClick(entry);
              }
            }}
            tabindex={0}
            aria-label={`Eintrag vom ${formatDateDe(entry.date)} bearbeiten`}
          >
            <TableCell class="whitespace-nowrap text-xs tabular-nums">{formatDateDe(entry.date)}</TableCell>
            <TableCell class="whitespace-nowrap text-xs tabular-nums">
              {entry.start_time && entry.end_time ? `${entry.start_time}–${entry.end_time}` : "—"}
            </TableCell>
            <TableCell class="whitespace-nowrap text-xs tabular-nums">{formatDuration(entry.duration_minutes)}</TableCell>
            <TableCell>
              <span
                class="time-cat inline-flex items-center rounded px-1.5 py-0.5 text-[11px] font-medium"
                data-cat={categoryTone(categories, entry.category_id)}
              >
                {categoryName(categories, entry.category_id)}
              </span>
            </TableCell>
            <TableCell class="text-xs">{entry.class_id !== null ? className(entry.class_id) : "—"}</TableCell>
            <TableCell class="text-xs">{entry.subject_id !== null ? subjectName(entry.subject_id) : "—"}</TableCell>
            <TableCell class="text-xs">{entry.exam_id !== null ? examLabel(entry.exam_id) : "—"}</TableCell>
            <TableCell class="max-w-48 truncate text-xs text-muted-foreground">{entry.note ?? "—"}</TableCell>
          </TableRow>
        {/each}
      </TableBody>
    </Table>
  </div>
{:else}
  <p class="rounded-md border bg-background px-3 py-6 text-center text-sm text-muted-foreground">
    Keine Zeiteinträge gefunden.
  </p>
{/if}
