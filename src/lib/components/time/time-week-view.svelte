<script lang="ts">
  import type { TimeCategory, TimeEntry } from "$lib/ipc";
  import { showToast } from "$lib/toast.svelte.js";
  import { categoryName, categoryTone } from "$lib/time-categories.js";
  import {
    blockGeometry,
    clampMinutes,
    clickToTimeWindow,
    DAY_END_HOUR,
    DAY_SPAN_MINUTES,
    DAY_START_HOUR,
    formatDuration,
    hhmmToMinutes,
    minutesToHhmm,
    moveTargetStart,
    resizeEdgeMinutes,
    roundToQuarterHour,
    timeWindowMinutes,
    todayIso,
    WEEKDAY_NAMES_DE,
    windowsOverlap,
  } from "$lib/time-utils.js";
  import { formatDateShortDe } from "$lib/date-format.js";
  import { cn } from "$lib/utils.js";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";

  /** Ziel einer Drag-Operation (Move/Resize): neuer Tag + neues Zeitfenster + Dauer. */
  export type DragTarget = {
    date: string;
    start: string;
    end: string;
    durationMinutes: number;
    /** true, wenn das Zielfenster von einem anderen Eintrag belegt ist. */
    occupied: boolean;
  };

  type Props = {
    /** Die 7 ISO-Tage der Woche (Mo–So). Sa/So-Spalten werden nur gerendert, wenn Einträge vorliegen. */
    days: string[];
    entries: TimeEntry[];
    /** Kategorien in ID-Reihenfolge (Namen + Farbtöne, Migration 0019). */
    categories: TimeCategory[];
    /** Klick auf einen Block oder Badge (Edit-Dialog). */
    onEntryClick: (entry: TimeEntry) => void;
    /** Klick auf freie Fläche einer Tagesspalte (Anlege-Dialog mit vorbefülltem Fenster). */
    onSlotClick: (date: string, start: string, end: string) => void;
    /**
     * Drag-Ende (Move): persistiert die neue Position über updateTimeEntry.
     * Liefert true bei Erfolg (Block übernimmt die neue Position), false bei Fehler
     * (Rückrollen an die Ursprungsposition; Fehlermeldung als Toast im Aufrufer).
     */
    onEntryMove: (entry: TimeEntry, target: DragTarget) => Promise<boolean>;
  };

  let { days, entries, categories, onEntryClick, onSlotClick, onEntryMove }: Props = $props();

  /** Höhe einer Stunde in px (als CSS-Variable für Grid und Geometrie). */
  const HOUR_H = 56;
  const columnHeightPx = DAY_SPAN_MINUTES / 60 * HOUR_H;

  /** Bewegungsschwelle in px: darunter gilt die Geste als Klick, nicht als Drag. */
  const DRAG_THRESHOLD_PX = 5;

  type DragState = {
    entry: TimeEntry;
    mode: "move" | "resize";
    /** nur bei mode "resize": welche Kante gezogen wird */
    edge: "top" | "bottom" | null;
    startX: number;
    startY: number;
    /** Minuten zwischen Pointer und Block-Start (nur Move) — Dauer bleibt erhalten. */
    grabOffset: number;
    /** erst true, wenn die Schwelle überschritten wurde */
    active: boolean;
    target: DragTarget | null;
  };

  let drag = $state<DragState | null>(null);
  /** ID des Eintrags, für den gerade ein updateTimeEntry läuft (kein Doppel-Drop). */
  let busyId = $state<number | null>(null);
  /**
   * true, wenn die letzte Pointer-Geste ein Drag war: Der danach feuernde Click
   * (Common Ancestor von pointerdown auf dem Block und pointerup evtl. auf der
   * freien Spalte) darf nicht den Anlege-Dialog öffnen. Wird per setTimeout(0)
   * zurückgesetzt, falls der Click ausbleibt (z. B. pointerup außerhalb des Fensters).
   */
  let suppressClickAfterDrag = false;
  /** Anlege-Hint auf freien Flächen: horizontale Linie an der gerundeten 15-Min-Position. */
  let hint = $state<{ date: string; minutes: number } | null>(null);

  /** Live-Vorschau (Ghost) des Drag-Ziels: Tag + Geometrie + Belegt-Status. */
  const preview = $derived(
    drag?.active && drag.target
      ? { day: drag.target.date, geo: blockGeometry(drag.target.start, drag.target.end), occupied: drag.target.occupied }
      : null,
  );

  /** Referenzen auf die Tagesspalten (Index = Index in visibleDays) für container-relative Koordinaten. */
  let dayColumns: HTMLElement[] = [];
  /** Das gesamte Wochen-Grid (innere Grid-Zeile) — Abgrenzung für „Drop außerhalb des Rasters“. */
  let gridEl: HTMLElement | undefined;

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

  /**
   * Overlap-Tiefe je Eintrag: Blöcke einer Spalte nach start_time sortiert; überlappt
   * ein Block einen früheren, liegt er "auf" diesem (depth 1, 2, …). Wird für die
   * Inset-/z-index-Darstellung verwendet.
   */
  const overlapDepth = $derived.by(() => {
    const map = new Map<number, number>();
    for (const day of days) {
      const timed = (byDay.get(day)?.timed ?? [])
        .slice()
        .sort((a, b) => hhmmToMinutes(a.start_time!) - hhmmToMinutes(b.start_time!) || a.id - b.id);
      const placed: { end: number; depth: number }[] = [];
      for (const entry of timed) {
        const start = hhmmToMinutes(entry.start_time!);
        const end = start + timeWindowMinutes(entry.start_time!, entry.end_time!);
        // platzierte Blöcke starten alle nicht später als der aktuelle -> Überlappung gdw. p.end > start
        const overlapping = placed.filter((p) => p.end > start);
        const depth = overlapping.length === 0 ? 0 : Math.min(Math.max(...overlapping.map((p) => p.depth)) + 1, 3);
        placed.push({ end, depth });
        map.set(entry.id, depth);
      }
    }
    return map;
  });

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
    // Click direkt nach einem Drag: Der Drag endete auf der freien Spalte -> Anlegen unterdrücken.
    if (suppressClickAfterDrag) {
      suppressClickAfterDrag = false;
      return;
    }
    // Klicks, die von einem Block (oder dessen Edit-Button) stammen, nicht als Anlegen werten.
    if ((event.target as HTMLElement).closest("[data-time-block]")) return;
    const target = event.currentTarget as HTMLElement;
    const rect = target.getBoundingClientRect();
    const { start, end } = clickToTimeWindow(event.clientY - rect.top, rect.height || columnHeightPx);
    onSlotClick(date, start, end);
  }

  // ---------- Drag (Move/Resize) ----------
  //
  // Die Move/Up-Events laufen als Listener auf `window` (nicht per setPointerCapture
  // am Block): So gehen keine Events verloren, egal wohin der Pointer wandert, und
  // das Ziel wird auch über Kopfzeile/Spaltenrand hinaus sauber geklemmt statt abzubrechen.

  /** Tagesspalte per X-Position (geclampt auf die sichtbaren Spalten). */
  function columnIndexAt(clientX: number): number {
    const first = dayColumns[0];
    if (!first || dayColumns.length === 0) return 0;
    const rect = first.getBoundingClientRect();
    if (rect.width <= 0) return 0;
    return Math.min(Math.max(Math.floor((clientX - rect.left) / rect.width), 0), dayColumns.length - 1);
  }

  /** Pointer-Y in Minuten seit Mitternacht, relativ zum oberen Rand der Tagesspalten. */
  function pointerMinutes(clientY: number): number {
    const first = dayColumns[0];
    if (!first) return DAY_START_HOUR * 60;
    const rect = first.getBoundingClientRect();
    const ratio = rect.height > 0 ? (clientY - rect.top) / rect.height : 0;
    return DAY_START_HOUR * 60 + ratio * DAY_SPAN_MINUTES;
  }

  /** Belegt ein anderer Eintrag (nicht `excludeId`) das Fenster [startMin, endMin) am Tag `date`? */
  function isOccupied(date: string, startMin: number, endMin: number, excludeId: number): boolean {
    const others = byDay.get(date)?.timed ?? [];
    return others.some((other) => {
      if (other.id === excludeId || !other.start_time || !other.end_time) return false;
      const otherStart = hhmmToMinutes(other.start_time);
      const otherEnd = otherStart + timeWindowMinutes(other.start_time, other.end_time);
      return windowsOverlap(startMin, endMin, otherStart, otherEnd);
    });
  }

  function handleBlockPointerDown(event: PointerEvent, entry: TimeEntry) {
    if (event.button !== 0 || busyId !== null || drag !== null) return;
    if (!entry.start_time || !entry.end_time) return;
    event.preventDefault(); // verhindert Text-Selektion während des Drags
    // Ziehpunkt an der Ober-/Unterkante (data-resize) -> Resize, sonst Move.
    const resizeEdge = (event.target as HTMLElement).dataset?.resize;
    const mode = resizeEdge === "top" || resizeEdge === "bottom" ? "resize" : "move";
    const grabOffset = mode === "move" ? pointerMinutes(event.clientY) - hhmmToMinutes(entry.start_time) : 0;
    drag = {
      entry,
      mode,
      edge: mode === "resize" ? (resizeEdge as "top" | "bottom") : null,
      startX: event.clientX,
      startY: event.clientY,
      grabOffset,
      active: false,
      target: null,
    };
    hint = null;
    window.addEventListener("pointermove", handleWindowPointerMove);
    window.addEventListener("pointerup", handleWindowPointerUp);
    window.addEventListener("pointercancel", handleWindowPointerCancel);
  }

  function removeDragListeners() {
    window.removeEventListener("pointermove", handleWindowPointerMove);
    window.removeEventListener("pointerup", handleWindowPointerUp);
    window.removeEventListener("pointercancel", handleWindowPointerCancel);
  }

  /**
   * Berechnet das Drag-Ziel zur Pointer-Position. Liefert null, wenn der Pointer das
   * gesamte Grid verlassen hat (Drop dort = Abbruch). Innerhalb des Grids wird die
   * Spalte per X geklemmt und die Zeit per Y auf 07:00–19:00 geklemmt — der Block
   * folgt damit frei der Maus, ohne dass ein Drop am Rand abbricht.
   */
  function computeDragTarget(clientX: number, clientY: number): DragTarget | null {
    const d = drag;
    if (!d || !gridEl) return null;
    const gridRect = gridEl.getBoundingClientRect();
    if (
      clientX < gridRect.left ||
      clientX > gridRect.right ||
      clientY < gridRect.top ||
      clientY > gridRect.bottom
    ) {
      return null;
    }
    const minutes = pointerMinutes(clientY);
    if (d.mode === "resize") {
      // Resize bleibt im Tag des Eintrags; Fenster bleibt innerhalb 07:00–19:00.
      const start0 = hhmmToMinutes(d.entry.start_time!);
      const end0 = start0 + timeWindowMinutes(d.entry.start_time!, d.entry.end_time!);
      const edge = d.edge === "top" ? "top" : "bottom";
      const newEdge = resizeEdgeMinutes(minutes, edge === "top" ? end0 : start0, edge);
      const startMin = edge === "top" ? newEdge : start0;
      const endMin = edge === "top" ? end0 : newEdge;
      return {
        date: d.entry.date,
        start: minutesToHhmm(startMin),
        end: minutesToHhmm(endMin),
        durationMinutes: endMin - startMin,
        occupied: false,
      };
    }
    const duration = d.entry.duration_minutes;
    // Fenster, die nicht mehr in die Skala passen (Mitternachtsfälle), sind nicht per Drag verschiebbar.
    if (duration >= DAY_SPAN_MINUTES) return null;
    const day = visibleDays[columnIndexAt(clientX)];
    const startMin = moveTargetStart(minutes - d.grabOffset, duration);
    const endMin = startMin + duration;
    return {
      date: day,
      start: minutesToHhmm(startMin),
      end: minutesToHhmm(endMin),
      durationMinutes: duration,
      occupied: isOccupied(day, startMin, endMin, d.entry.id),
    };
  }

  function handleWindowPointerMove(event: PointerEvent) {
    const d = drag;
    if (!d) return;
    if (!d.active) {
      if (Math.hypot(event.clientX - d.startX, event.clientY - d.startY) < DRAG_THRESHOLD_PX) return;
      d.active = true;
    }
    d.target = computeDragTarget(event.clientX, event.clientY);
  }

  async function handleWindowPointerUp(event: PointerEvent) {
    const d = drag;
    removeDragListeners();
    if (!d) return;
    // Ziel aus der Release-Position berechnen, BEVOR drag zurückgesetzt wird —
    // das letzte pointermove vor dem pointerup fehlt u. U. (Event-Coalescing).
    const target = d.active ? (computeDragTarget(event.clientX, event.clientY) ?? d.target) : null;
    drag = null;
    if (!d.active) return; // Geste war ein Klick, kein Drag
    // War ein Drag: der Folge-Click (pointerup evtl. auf freier Fläche) darf nicht Anlegen auslösen.
    suppressClickAfterDrag = true;
    setTimeout(() => {
      suppressClickAfterDrag = false;
    }, 0);
    if (!target) return; // außerhalb des Rasters abgelegt -> Abbruch, Block bleibt stehen
    if (target.occupied) {
      showToast("Hier liegt bereits ein Eintrag");
      return;
    }
    busyId = d.entry.id;
    try {
      // Kein optimistisches Update: erst bei Erfolg übernimmt der Block die neue Position.
      await onEntryMove(d.entry, target);
    } finally {
      busyId = null;
    }
  }

  function handleWindowPointerCancel() {
    removeDragListeners();
    drag = null;
  }

  // ---------- Anlege-Hint auf freien Flächen ----------

  function handleColumnPointerMove(event: PointerEvent, day: string) {
    if (drag) {
      hint = null;
      return;
    }
    // Nur auf freier Fläche (nicht über einem Block) anzeigen.
    if (event.target !== event.currentTarget) {
      hint = null;
      return;
    }
    const minutes = pointerMinutes(event.clientY);
    const snapped = roundToQuarterHour(clampMinutes(minutes, DAY_START_HOUR * 60, DAY_END_HOUR * 60));
    hint = { date: day, minutes: snapped };
  }
</script>

<div class="overflow-x-auto rounded-md border bg-background">
  <div
    class="grid min-w-[720px]"
    style:grid-template-columns={`3rem repeat(${visibleDays.length}, minmax(0, 1fr))`}
    bind:this={gridEl}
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
                data-cat={categoryTone(categories, entry.category_id)}
                onclick={() => onEntryClick(entry)}
                title={`${categoryName(categories, entry.category_id)} — ${formatDuration(entry.duration_minutes)} (bearbeiten)`}
              >
                {categoryName(categories, entry.category_id)} · {entry.duration_minutes} Min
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
    {#each visibleDays as day, i (day)}
      {@const bucket = byDay.get(day)}
      <div
        class="relative cursor-crosshair border-r last:border-r-0"
        style:height="{columnHeightPx}px"
        role="button"
        tabindex="0"
        aria-label={`Neuen Eintrag am ${day} anlegen`}
        bind:this={dayColumns[i]}
        onpointermove={(event) => handleColumnPointerMove(event, day)}
        onpointerleave={() => {
          if (!drag) hint = null;
        }}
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
            {@const depth = overlapDepth.get(entry.id) ?? 0}
            {@const insetPx = 2 + depth * 6}
            <div
              class={cn(
                "time-cat group absolute cursor-grab touch-none select-none overflow-hidden rounded px-1 py-0.5 pr-4 text-left text-[11px] leading-tight hover:brightness-95 active:cursor-grabbing",
                drag?.active && drag.entry.id === entry.id && "opacity-50",
                busyId === entry.id && "pointer-events-none",
              )}
              data-cat={categoryTone(categories, entry.category_id)}
              data-time-block
              role="group"
              aria-label={`${entry.start_time}–${entry.end_time} · ${categoryName(categories, entry.category_id)} · ${formatDuration(entry.duration_minutes)}`}
              style="top: {geo.top}%; height: {geo.height}%; left: {insetPx}px; right: {insetPx}px; z-index: {10 + depth}"
              onpointerdown={(event) => handleBlockPointerDown(event, entry)}
            >
              <!-- Ziehpunkte zum Vergrößern/Verkleinern (oben/unten, 15-Min-Schritte) -->
              <div class="absolute inset-x-0 top-0 z-10 h-2 cursor-ns-resize" data-resize="top" aria-hidden="true"></div>
              <div class="absolute inset-x-0 bottom-0 z-10 h-2 cursor-ns-resize" data-resize="bottom" aria-hidden="true"></div>
              <!-- Edit-Button: erst bei hover sichtbar, öffnet den Edit-Dialog -->
              <button
                type="button"
                class="absolute top-0.5 right-0.5 z-20 rounded-sm bg-background/80 p-0.5 text-muted-foreground opacity-0 hover:text-foreground focus-visible:opacity-100 group-hover:opacity-100"
                aria-label="Eintrag bearbeiten"
                title="Bearbeiten"
                onpointerdown={(event) => event.stopPropagation()}
                onclick={(event) => {
                  event.stopPropagation();
                  onEntryClick(entry);
                }}
              >
                <PencilIcon class="size-3" />
              </button>
              <span class="block truncate font-semibold tabular-nums">
                {entry.start_time}–{entry.end_time}
              </span>
              <span class="block truncate">{categoryName(categories, entry.category_id)}</span>
              {#if geo.height > 6}
                <span class="block truncate text-[10px] opacity-80">{formatDuration(entry.duration_minutes)}</span>
              {/if}
            </div>
          {/each}
        {/if}
        {#if preview && preview.day === day}
          <div
            class={cn(
              "pointer-events-none absolute right-0.5 left-0.5 z-20 rounded border-2 border-dashed",
              preview.occupied ? "border-destructive bg-destructive/10" : "border-primary bg-primary/10",
            )}
            style="top: {preview.geo.top}%; height: {preview.geo.height}%"
            aria-hidden="true"
          ></div>
        {/if}
        {#if hint && !drag && hint.date === day}
          {@const hintTop = ((hint.minutes - DAY_START_HOUR * 60) / DAY_SPAN_MINUTES) * 100}
          <div
            class="pointer-events-none absolute right-0 left-0 z-30 border-t-2 border-primary"
            style="top: {hintTop}%"
            aria-hidden="true"
          >
            <span class="absolute -top-[11px] left-0.5 inline-flex items-center gap-0.5 rounded-sm bg-primary px-1 py-px text-[10px] font-medium text-primary-foreground tabular-nums">
              <PlusIcon class="size-2.5" />
              {minutesToHhmm(hint.minutes)}
            </span>
          </div>
        {/if}
      </div>
    {/each}
  </div>
</div>
