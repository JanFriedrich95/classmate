<script lang="ts">
  import {
    createTimeEntry,
    deleteTimeEntry,
    errorMessage,
    updateTimeEntry,
    type Class,
    type Exam,
    type Subject,
    type TimeCategory,
    type TimeEntry,
    type TimeEntryInput,
  } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import { categoryName } from "$lib/time-categories.js";
  import {
    isValidHhmm,
    timeWindowMinutes,
  } from "$lib/time-utils.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Textarea } from "$lib/components/ui/textarea/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  /** Vorbelegung für den Anlege-Dialog (Klickposition im Wochen-Grid bzw. Tageszelle). */
  export interface TimeEntryPreset {
    date: string;
    startTime?: string | null;
    endTime?: string | null;
    durationMinutes?: number;
  }

  type Props = {
    open: boolean;
    mode: "create" | "edit";
    /** Edit-Modus: der bearbeitete Eintrag. */
    entry: TimeEntry | null;
    /** Create-Modus: vorbefüllte Werte (Datum/Zeitfenster aus der Klickposition). */
    preset: TimeEntryPreset | null;
    classes: Class[];
    subjects: Subject[];
    exams: Exam[];
    /** Kategorien in ID-Reihenfolge (Dropdown; Migration 0019). */
    categories: TimeCategory[];
    /** Nach erfolgreichem Anlegen/Ändern/Löschen (Page lädt die Liste neu). */
    onChanged: () => void;
  };

  let { open = $bindable(), mode, entry, preset, classes, subjects, exams, categories, onChanged }: Props = $props();

  /** Sentinel der Verknüpfungs-Selects für „nicht zugeordnet“ (Backend: null). */
  const NONE = "none";

  // --- Formularzustand ---
  let formDate = $state("");
  let formStart = $state("");
  let formEnd = $state("");
  let formDuration = $state<number>(60);
  // Select-Wert (String der Kategorie-ID; leer = kein Default verfügbar).
  let formCategory = $state<string>("");
  let formClassId = $state<string>(NONE);
  let formSubjectId = $state<string>(NONE);
  let formExamId = $state<string>(NONE);
  let formNote = $state("");
  let formError = $state<string | null>(null);
  let busy = $state(false);

  function idToValue(id: number | null): string {
    return id === null ? NONE : String(id);
  }

  function valueToId(value: string): number | null {
    return value === NONE ? null : Number(value);
  }

  function examLabel(exam: Exam): string {
    const title = exam.title ? ` — ${exam.title}` : "";
    return `${formatDateDe(exam.date)} — ${exam.kind}${title}`;
  }

  /** Klassen-Label mit Fachname (Klassennamen sind nicht eindeutig, Migration 0024) —
   *  nutzt die bereits übergebenen Fächer, keine zusätzliche Abfrage. */
  function classLabel(c: Class): string {
    const subject = subjects.find((s) => s.id === c.subject_id)?.name;
    return subject ? `${c.name} · ${subject}` : c.name;
  }

  /** Setzt das Formular auf die Vorbelegung (create) bzw. den Eintrag (edit) zurück. */
  function resetForm() {
    formError = null;
    busy = false;
    if (mode === "edit" && entry) {
      formDate = entry.date;
      formStart = entry.start_time ?? "";
      formEnd = entry.end_time ?? "";
      formDuration = entry.duration_minutes;
      formCategory = String(entry.category_id);
      formClassId = idToValue(entry.class_id);
      formSubjectId = idToValue(entry.subject_id);
      formExamId = idToValue(entry.exam_id);
      formNote = entry.note ?? "";
    } else {
      formDate = preset?.date ?? "";
      formStart = preset?.startTime ?? "";
      formEnd = preset?.endTime ?? "";
      formDuration = preset?.durationMinutes ?? 60;
      // Default: letzte Kategorie der ID-Reihenfolge (Seed: „sonstiges“).
      formCategory = categories.at(-1) ? String(categories.at(-1)!.id) : "";
      formClassId = NONE;
      formSubjectId = NONE;
      formExamId = NONE;
      formNote = "";
    }
  }

  // Formular bei jedem Öffnen neu aufbauen.
  $effect(() => {
    if (open) resetForm();
  });

  // Sind beide Uhrzeiten gesetzt, leitet sich die Dauer automatisch aus dem
  // Fenster ab (Mitternachtüberschreitung +24h wie im Backend) — die
  // Konsistenzprüfung kann dann nicht mehr fehlschlagen.
  $effect(() => {
    if (isValidHhmm(formStart) && isValidHhmm(formEnd)) {
      formDuration = timeWindowMinutes(formStart, formEnd);
    }
  });

  /**
   * Validierung analog Backend-Regeln (commands/mod.rs validate_time_entry_input):
   * beide oder keine Uhrzeit, HH:MM, Fensterdauer == duration_minutes
   * (end < start = +24h), Dauer 1..=1440. Klartext-Fehlermeldung oder null.
   */
  function validate(): string | null {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(formDate)) {
      return "Bitte ein gültiges Datum angeben.";
    }
    const hasStart = formStart.trim() !== "";
    const hasEnd = formEnd.trim() !== "";
    if (hasStart !== hasEnd) {
      return "Startzeit und Endzeit müssen entweder beide angegeben oder beide leer sein.";
    }
    if (hasStart && !isValidHhmm(formStart)) {
      return "Startzeit muss im Format HH:MM sein (00:00 bis 23:59).";
    }
    if (hasEnd && !isValidHhmm(formEnd)) {
      return "Endzeit muss im Format HH:MM sein (00:00 bis 23:59).";
    }
    if (hasStart && hasEnd) {
      const window = timeWindowMinutes(formStart, formEnd);
      if (window !== formDuration) {
        return `Die Dauer (${formDuration} Min.) stimmt nicht mit der Zeitspanne ${formStart}–${formEnd} überein (${window} Min.).`;
      }
    }
    if (!(formDuration >= 1 && formDuration <= 1440)) {
      return "Dauer muss zwischen 1 und 1440 Minuten liegen.";
    }
    return null;
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const validationError = validate();
    if (validationError) {
      formError = validationError;
      return;
    }
    const input: TimeEntryInput = {
      date: formDate,
      startTime: formStart.trim() === "" ? null : formStart,
      endTime: formEnd.trim() === "" ? null : formEnd,
      durationMinutes: formDuration,
      categoryId: Number(formCategory),
      classId: valueToId(formClassId),
      subjectId: valueToId(formSubjectId),
      examId: valueToId(formExamId),
      note: formNote.trim() === "" ? null : formNote.trim(),
    };
    busy = true;
    formError = null;
    try {
      if (mode === "edit") {
        if (!entry) throw new Error("Kein Eintrag zum Bearbeiten ausgewählt.");
        await updateTimeEntry({ ...input, id: entry.id });
      } else {
        await createTimeEntry(input);
      }
      open = false;
      onChanged();
    } catch (e) {
      formError = errorMessage(e);
    } finally {
      busy = false;
    }
  }

  // --- Löschen (nur Edit-Modus, mit Bestätigungsdialog) ---
  let deleteOpen = $state(false);
  let deleteError = $state<string | null>(null);
  let deleteBusy = $state(false);

  async function handleDelete() {
    if (!entry || deleteBusy) return;
    deleteBusy = true;
    deleteError = null;
    try {
      await deleteTimeEntry(entry.id);
      deleteOpen = false;
      open = false;
      onChanged();
    } catch (e) {
      deleteError = errorMessage(e);
    } finally {
      deleteBusy = false;
    }
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="sm:max-w-lg">
    <Dialog.Header>
      <Dialog.Title>
        {mode === "edit" ? "Zeiteintrag bearbeiten" : "Zeiteintrag anlegen"}
      </Dialog.Title>
      <Dialog.Description>
        {#if mode === "edit" && entry}
          Eintrag vom {formatDateDe(entry.date)} bearbeiten oder löschen.
        {:else}
          Neuen Zeiteintrag erfassen. Uhrzeiten sind optional (beide oder keine).
        {/if}
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleSubmit}>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="time-date" class="text-xs text-muted-foreground">Datum</Label>
          <Input id="time-date" type="date" bind:value={formDate} required class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="time-category" class="text-xs text-muted-foreground">Kategorie</Label>
          <Select.Root
            type="single"
            items={categories.map((c) => ({ value: String(c.id), label: c.name }))}
            bind:value={formCategory}
          >
            <Select.Trigger id="time-category" size="sm" class="w-full">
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
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="time-start" class="text-xs text-muted-foreground">Startzeit (optional)</Label>
          <Input id="time-start" type="time" bind:value={formStart} class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="time-end" class="text-xs text-muted-foreground">Endzeit (optional)</Label>
          <Input id="time-end" type="time" bind:value={formEnd} class="h-8" />
        </div>
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="time-duration" class="text-xs text-muted-foreground">
            Dauer in Minuten (bei Zeitfenster automatisch abgeleitet)
          </Label>
          <Input
            id="time-duration"
            type="number"
            min={1}
            max={1440}
            step={1}
            bind:value={formDuration}
            required
            class="h-8"
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="time-class" class="text-xs text-muted-foreground">Klasse (optional)</Label>
          <Select.Root
            type="single"
            items={[{ value: NONE, label: "—" }, ...classes.map((c) => ({ value: String(c.id), label: classLabel(c) }))]}
            bind:value={formClassId}
          >
            <Select.Trigger id="time-class" size="sm" class="w-full">
              <Select.Value placeholder="—" />
            </Select.Trigger>
            <Select.Content>
              <Select.Item value={NONE} label="—">—</Select.Item>
              {#each classes as cls (cls.id)}
                <Select.Item value={String(cls.id)} label={classLabel(cls)}>{classLabel(cls)}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="time-subject" class="text-xs text-muted-foreground">Fach (optional)</Label>
          <Select.Root
            type="single"
            items={[{ value: NONE, label: "—" }, ...subjects.map((s) => ({ value: String(s.id), label: s.name }))]}
            bind:value={formSubjectId}
          >
            <Select.Trigger id="time-subject" size="sm" class="w-full">
              <Select.Value placeholder="—" />
            </Select.Trigger>
            <Select.Content>
              <Select.Item value={NONE} label="—">—</Select.Item>
              {#each subjects as subject (subject.id)}
                <Select.Item value={String(subject.id)} label={subject.name}>{subject.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="time-exam" class="text-xs text-muted-foreground">Leistung (optional)</Label>
          <Select.Root
            type="single"
            items={[{ value: NONE, label: "—" }, ...exams.map((e) => ({ value: String(e.id), label: examLabel(e) }))]}
            bind:value={formExamId}
          >
            <Select.Trigger id="time-exam" size="sm" class="w-full">
              <Select.Value placeholder="—" />
            </Select.Trigger>
            <Select.Content>
              <Select.Item value={NONE} label="—">—</Select.Item>
              {#each exams as exam (exam.id)}
                <Select.Item value={String(exam.id)} label={examLabel(exam)}>{examLabel(exam)}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="time-note" class="text-xs text-muted-foreground">Notiz (optional)</Label>
          <Textarea id="time-note" bind:value={formNote} rows={2} class="text-xs" />
        </div>
      </div>
      {#if formError}
        <p role="alert" class="text-xs text-destructive">{formError}</p>
      {/if}
      <Dialog.Footer class="flex-row justify-between sm:justify-between">
        <div>
          {#if mode === "edit"}
            <Button
              type="button"
              variant="outline"
              class="text-destructive hover:text-destructive"
              disabled={busy}
              onclick={() => (deleteOpen = true)}
            >
              <Trash2Icon /> Löschen…
            </Button>
          {/if}
        </div>
        <div class="flex gap-2">
          <Button type="button" variant="outline" disabled={busy} onclick={() => (open = false)}>Abbrechen</Button>
          <Button type="submit" disabled={busy}>
            {busy ? "Speichern …" : mode === "edit" ? "Speichern" : "Anlegen"}
          </Button>
        </div>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<!-- Lösch-Bestätigung (nur Edit-Modus); Fehler als Klartext inline. -->
<AlertDialog.Root bind:open={deleteOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Zeiteintrag löschen?</AlertDialog.Title>
      <AlertDialog.Description>
        {#if entry}
          Der Eintrag vom {formatDateDe(entry.date)} ({categoryName(categories, entry.category_id)},
          {entry.duration_minutes} Min.) wird dauerhaft gelöscht.
        {/if}
      </AlertDialog.Description>
    </AlertDialog.Header>
    {#if deleteError}
      <p role="alert" class="text-xs text-destructive">{deleteError}</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={deleteBusy}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={deleteBusy}
        onclick={(event) => {
          event.preventDefault();
          void handleDelete();
        }}
      >
        {deleteBusy ? "Löschen …" : "Löschen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
