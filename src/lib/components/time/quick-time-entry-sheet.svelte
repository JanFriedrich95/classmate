<script lang="ts">
  import {
    createTimeEntry,
    errorMessage,
    listTimeCategories,
    type Exam,
    type TimeCategory,
    type TimeEntryInput,
  } from "$lib/ipc";
  import { showToast } from "$lib/toast.svelte.js";
  import {
    addMinutesHhmm,
    minutesToHhmm,
    todayIso,
  } from "$lib/time-utils.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import * as Sheet from "$lib/components/ui/sheet/index.js";

  /**
   * Quick-Erfassung „Korrekturzeit" aus der Leistungsübersicht: minimale Eingaben
   * (nur Dauer + optionale Notiz), alle übrigen Felder werden beim Öffnen vorbefüllt.
   */
  type Props = {
    open: boolean;
    /** Leistung, für die die Korrekturzeit erfasst wird (null = Sheet geschlossen). */
    exam: Exam | null;
    /** Anzeige-Name der Leistung (Titel + Klasse) für den Untertitel. */
    subtitle: string;
  };

  let { open = $bindable(false), exam, subtitle }: Props = $props();

  /** Quick-Chips für die Dauer. */
  const QUICK_MINUTES = [30, 45, 60] as const;

  // --- Automatisch belegte Werte (beim Öffnen gesetzt) ---
  let date = $state("");
  let startTime = $state("");

  // --- Sichtbare Eingaben ---
  let duration = $state(60);
  let note = $state("");

  // --- Kategorie: Namens-Lookup „korrektur"; null = Fallback-Select anzeigen ---
  let categories = $state<TimeCategory[]>([]);
  let fixedCategoryId = $state<number | null>(null);
  let fallbackCategory = $state("");

  let busy = $state(false);
  let error = $state<string | null>(null);

  // Beim Öffnen vorbelegen: Datum heute, Startzeit = aktuelle Uhrzeit (HH:MM, lokale Zeit).
  $effect(() => {
    if (!open || !exam) return;
    const now = new Date();
    date = todayIso();
    startTime = minutesToHhmm(now.getHours() * 60 + now.getMinutes());
    duration = 60;
    note = "";
    error = null;
    busy = false;
    fixedCategoryId = null;
    fallbackCategory = "";
    void (async () => {
      try {
        const cats = await listTimeCategories();
        categories = cats;
        // Seed-Kategorie heißt „korrektur" (Migration 0019) — Vergleich case-insensitiv.
        const correction = cats.find((c) => c.name.trim().toLowerCase() === "korrektur");
        if (correction) {
          fixedCategoryId = correction.id;
        } else {
          // Fallback: Kategorie wählbar, Default = erste Kategorie der ID-Reihenfolge.
          fallbackCategory = cats[0] ? String(cats[0].id) : "";
        }
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Endzeit = Start + Dauer (mod 24 h): Fenster hat immer exakt `duration` Länge und
  // bleibt damit konsistent zur Backend-Validierung (Mitternachtüberschreitung = +24 h).
  const endTime = $derived(addMinutesHhmm(startTime, duration));

  const categoryId = $derived(
    fixedCategoryId ?? (fallbackCategory === "" ? null : Number(fallbackCategory)),
  );

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !exam || categoryId === null) return;
    if (!(duration >= 1 && duration <= 1440)) {
      error = "Dauer muss zwischen 1 und 1440 Minuten liegen.";
      return;
    }
    const input: TimeEntryInput = {
      date,
      startTime,
      endTime,
      durationMinutes: duration,
      categoryId,
      classId: exam.class_id,
      subjectId: exam.subject_id,
      examId: exam.id,
      note: note.trim() === "" ? null : note.trim(),
    };
    busy = true;
    error = null;
    try {
      await createTimeEntry(input);
      open = false;
      showToast("Korrekturzeit erfasst", "info");
    } catch (e) {
      // Backend-Fehler inline anzeigen; Sheet bleibt offen, kein Toast.
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<Sheet.Root bind:open>
  <Sheet.Content side="right" class="w-full sm:max-w-xs">
    <form class="flex flex-1 flex-col" onsubmit={handleSubmit}>
      <Sheet.Header>
        <Sheet.Title>Korrekturzeit erfassen</Sheet.Title>
        <Sheet.Description>{subtitle}</Sheet.Description>
      </Sheet.Header>
      <div class="flex flex-1 flex-col gap-3 px-4">
        <div class="flex flex-col gap-1.5">
          <Label for="quick-time-duration" class="text-xs text-muted-foreground">Dauer in Minuten</Label>
          <div class="flex items-center gap-1.5">
            <Input
              id="quick-time-duration"
              type="number"
              min={1}
              max={1440}
              step={1}
              bind:value={duration}
              required
              aria-label="Dauer in Minuten"
              class="h-8"
            />
            {#each QUICK_MINUTES as minutes (minutes)}
              <Button
                type="button"
                variant="outline"
                size="sm"
                class="h-8 px-2 text-xs tabular-nums"
                onclick={() => (duration = minutes)}
              >
                {minutes}
              </Button>
            {/each}
          </div>
        </div>
        <p class="text-xs text-muted-foreground">
          {date} · {startTime}–{endTime} Uhr
        </p>
        {#if fixedCategoryId === null && categories.length > 0}
          <div class="flex flex-col gap-1.5">
            <Label for="quick-time-category" class="text-xs text-muted-foreground">Kategorie</Label>
            <Select.Root
              type="single"
              items={categories.map((c) => ({ value: String(c.id), label: c.name }))}
              bind:value={fallbackCategory}
            >
              <Select.Trigger id="quick-time-category" size="sm" class="w-full">
                <Select.Value />
              </Select.Trigger>
              <Select.Content>
                {#each categories as category (category.id)}
                  <Select.Item value={String(category.id)} label={category.name}>
                    {category.name}
                  </Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
            <p class="text-xs text-muted-foreground">
              Kategorie „Korrektur“ nicht gefunden — bitte eine Kategorie wählen.
            </p>
          </div>
        {/if}
        <div class="flex flex-col gap-1.5">
          <Label for="quick-time-note" class="text-xs text-muted-foreground">Notiz (optional)</Label>
          <Input
            id="quick-time-note"
            bind:value={note}
            placeholder="optional"
            aria-label="Notiz (optional)"
            class="h-8"
          />
        </div>
        {#if error}
          <p role="alert" class="text-xs text-destructive">{error}</p>
        {/if}
      </div>
      <Sheet.Footer class="flex-row justify-end">
        <Button type="button" variant="outline" disabled={busy} onclick={() => (open = false)}>
          Abbrechen
        </Button>
        <Button type="submit" disabled={busy || categoryId === null}>
          {busy ? "Erfassen …" : "Erfassen"}
        </Button>
      </Sheet.Footer>
    </form>
  </Sheet.Content>
</Sheet.Root>
