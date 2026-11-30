<script lang="ts">
  import { goto } from "$app/navigation";
  import {
    addClass,
    classOverview,
    errorMessage,
    listGradingSchemes,
    type Class,
    type GradingScheme,
  } from "$lib/ipc";
  import { formatSchemeValue, schemeScaleLabel } from "$lib/grading-model.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { createClassActions } from "$lib/class-actions.svelte.js";
  import { COLOR_PALETTE, effectiveClassColor } from "$lib/class-colors";
  import ClassCard from "$lib/components/class-card.svelte";
  import ClassCardMenu from "$lib/components/class-card-menu.svelte";
  import ClassActionDialogs from "$lib/components/class-action-dialogs.svelte";
  import AddSubjectButton from "$lib/components/add-subject-button.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import UsersIcon from "@lucide/svelte/icons/users";

  /** Statistik je Klasse (Schüler/Leistungen/Schnitt), Schlüssel class.id — aus class_overview. */
  interface ClassStat {
    students: number;
    exams: number;
    average: number | null;
  }

  let schemes = $state<GradingScheme[]>([]);
  let stats = $state<Record<number, ClassStat>>({});
  let statsSeq = 0;
  let error = $state<string | null>(null);

  // ---------- Klasse anlegen (Dialog) ----------

  let createOpen = $state(false);
  let newClassName = $state("");
  // Fach der neuen Klasse (PFLICHT, Migration 0010: eine Klasse = ein Fach).
  let newClassSubjectId = $state<number | null>(null);
  // Notenschema für die neue Klasse (Default: erstes 'grade'-Schema, z. B. „Noten (1-6)“).
  let newClassSchemeId = $state<number | null>(null);
  /** null = Fachfarbe (Default); sonst Hex-Farbcode aus der Palette als Override. */
  let newClassColor = $state<string | null>(null);
  let createError = $state<string | null>(null);

  // Klassen-Aktionen (Bearbeiten/Löschen/Archivieren/Hochstufen) inkl. Dialoge; nach
  // Hochstufen zur Detailansicht der neuen Klasse navigieren.
  const classActions = createClassActions({
    onNavigate: (id) => void goto(`/classes/${id}`),
  });

  const activeClasses = $derived(classesState.active);

  /** Default-Schema für die Klassenanlage: erstes 'grade'-Schema (Seed: „Noten (1-6)“). */
  const defaultSchemeId = $derived(
    schemes.find((s) => s.kind === "grade")?.id ?? schemes[0]?.id ?? null,
  );

  // Start: Klassenbestand (für Sidebar/Karten) + Notenschemata laden.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSchemes] = await Promise.all([listGradingSchemes(), classesState.reload()]);
        schemes = loadedSchemes;
        newClassSchemeId ??= loadedSchemes.find((s) => s.kind === "grade")?.id ?? loadedSchemes[0]?.id ?? null;
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Statistik der aktiven Klassen nachladen (Schülerzahl, Leistungszahl, Klassenschnitt).
  $effect(() => {
    const ids = activeClasses.map((c) => c.id);
    const seq = ++statsSeq;
    void (async () => {
      const entries = await Promise.all(
        ids.map(async (id) => {
          try {
            const overview = await classOverview(id);
            return [
              id,
              { students: overview.rows.length, exams: overview.columns.length, average: overview.class_average },
            ] as const;
          } catch {
            return [id, null] as const;
          }
        }),
      );
      if (seq !== statsSeq) return;
      const next: Record<number, ClassStat> = {};
      for (const [id, stat] of entries) if (stat) next[id] = stat;
      stats = next;
    })();
  });

  /** Notenschema einer Klasse über ihre ID. */
  function schemeOf(cls: Class): GradingScheme | null {
    return schemes.find((s) => s.id === cls.grading_scheme_id) ?? null;
  }

  /** Klassenschnitt schema-abhängig formatiert („–“ wenn keine Noten vorliegen). */
  function averageText(cls: Class): string {
    return formatSchemeValue(schemeOf(cls)?.kind ?? "grade", stats[cls.id]?.average ?? null);
  }

  /** Im Anlege-Dialog: effektive Vorschau-Farbe = Override ?? Fachfarbe des gewählten Fachs. */
  const newClassEffectiveColor = $derived(
    effectiveClassColor(
      newClassColor,
      classesState.subjectById(newClassSubjectId ?? -1)?.color ?? "#6b7280",
    ),
  );

  function openCreateDialog() {
    createError = null;
    newClassSubjectId ??= classesState.subjects[0]?.id ?? null;
    createOpen = true;
  }

  /** Anlege-Flow: Name + Fach (Pflicht) + Notenschema + optionale Farbe, dann zur Detailansicht. */
  async function handleAddClass(event: SubmitEvent) {
    event.preventDefault();
    const name = newClassName.trim();
    if (!name) {
      createError = "Bitte einen Klassennamen eingeben.";
      return;
    }
    if (newClassSubjectId === null) {
      createError = "Bitte ein Fach wählen (eine Klasse hat genau ein Fach).";
      return;
    }
    try {
      const created = await addClass(name, newClassSubjectId, newClassSchemeId ?? defaultSchemeId, newClassColor);
      newClassName = "";
      newClassColor = null;
      createError = null;
      error = null;
      createOpen = false;
      await classesState.reload();
      await goto(`/classes/${created.id}`);
    } catch (e) {
      createError = errorMessage(e);
    }
  }
</script>

<svelte:head>
  <title>ClassMate — Klassen</title>
</svelte:head>

<div class="flex flex-col gap-6">

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="flex items-center gap-1.5 text-lg font-semibold tracking-tight">
    <UsersIcon class="size-5 text-muted-foreground" />
    Klassen
    {#if activeClasses.length > 0}
      <span class="text-sm font-normal text-muted-foreground tabular-nums">{activeClasses.length}</span>
    {/if}
  </h1>
  <Button onclick={openCreateDialog}>
    <PlusIcon /> Klasse anlegen
  </Button>
</div>

{#if error ?? classesState.error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error ?? classesState.error}
  </p>
{/if}

{#if activeClasses.length > 0}
  <div class="grid grid-cols-2 items-stretch gap-4 sm:grid-cols-3 xl:grid-cols-5">
    {#each activeClasses as cls (cls.id)}
      {@const scheme = schemeOf(cls)}
      <ClassCard
        name={cls.name}
        href={`/classes/${cls.id}`}
        studentCount={stats[cls.id]?.students ?? 0}
        examCount={stats[cls.id]?.exams ?? 0}
        averageText={averageText(cls)}
        schemeText={scheme?.name}
        schemeTitle={scheme ? schemeScaleLabel(scheme) : undefined}
        color={classesState.colorOf(cls)}
        subjectName={classesState.subjectById(cls.subject_id)?.name}
      >
        {#snippet actions()}
          <ClassCardMenu {cls} actions={classActions} />
        {/snippet}
      </ClassCard>
    {/each}
  </div>
{:else}
  <Card.Root class="border-dashed">
    <Card.Header>
      <Card.Title>Erste Klasse anlegen</Card.Title>
      <Card.Description>
        Lege deine erste Klasse an, um Schüler, Leistungen und Noten zu verwalten.
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <Button onclick={openCreateDialog}>
        <PlusIcon /> Klasse anlegen
      </Button>
    </Card.Content>
  </Card.Root>
{/if}

<ClassActionDialogs actions={classActions} />

<Dialog.Root bind:open={createOpen}>
  <Dialog.Content class="sm:max-w-sm">
    <Dialog.Header>
      <Dialog.Title>Klasse anlegen</Dialog.Title>
      <Dialog.Description>
        Name, Fach und Notenschema der neuen Klasse festlegen (eine Klasse hat genau ein Fach).
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleAddClass}>
      <div class="flex flex-col gap-1.5">
        <Label for="new-class-name" class="text-xs text-muted-foreground">Klassenname</Label>
        <Input
          id="new-class-name"
          bind:value={newClassName}
          placeholder="z. B. 10a"
          aria-label="Name der neuen Klasse"
          class="h-8"
        />
      </div>
      <div class="flex flex-col gap-1.5">
        <Label for="new-class-subject" class="text-xs text-muted-foreground">Fach (Pflicht)</Label>
        <div class="flex flex-wrap items-center gap-1.5">
          <div class="min-w-0 flex-1">
            <Select.Root
              type="single"
              items={classesState.subjects.map((s) => ({ value: String(s.id), label: s.name }))}
              value={newClassSubjectId === null ? "" : String(newClassSubjectId)}
              onValueChange={(value) => {
                newClassSubjectId = value === "" ? null : Number(value);
              }}
            >
              <Select.Trigger id="new-class-subject" size="sm" class="w-full" aria-label="Fach der neuen Klasse">
                <Select.Value placeholder="Fach wählen…" />
              </Select.Trigger>
              <Select.Content>
                {#each classesState.subjects as subject (subject.id)}
                  <Select.Item value={String(subject.id)} label={subject.name}>
                    <span class="mr-1.5 inline-block size-2 rounded-full" style:background-color={subject.color} aria-hidden="true"></span>
                    {subject.name}
                  </Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
          </div>
          <!-- Fach direkt anlegen (Popover); das neue Fach wird im Select automatisch gewählt. -->
          <AddSubjectButton onCreated={(subject) => (newClassSubjectId = subject.id)} />
        </div>
        {#if classesState.subjects.length === 0}
          <p class="text-xs text-muted-foreground">
            Noch kein Fach angelegt — lege über „Fach anlegen“ direkt eines an.
          </p>
        {/if}
      </div>
      <div class="flex flex-col gap-1.5">
        <Label class="text-xs text-muted-foreground">Farbe</Label>
        <div class="flex items-center gap-2">
          <!-- Vorschau der effektiven Farbe (Override ?? Fachfarbe des gewählten Fachs) -->
          <span
            class="size-6 shrink-0 rounded-md border border-border"
            style:background-color={newClassEffectiveColor}
            title={`Effektive Farbe: ${newClassEffectiveColor}`}
          ></span>
          <span class="text-xs text-muted-foreground">
            {newClassColor === null ? "Fachfarbe (Default)" : "Eigene Farbe"}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Eigene Farbe wählen">
          {#each COLOR_PALETTE as color (color)}
            <button
              type="button"
              role="radio"
              aria-checked={newClassColor === color}
              title={color}
              class="size-6 rounded-md border-2 {newClassColor === color ? 'border-foreground' : 'border-transparent'}"
              style:background-color={color}
              onclick={() => (newClassColor = color)}
            ></button>
          {/each}
          <Button
            type="button"
            variant={newClassColor === null ? "default" : "outline"}
            size="sm"
            class="h-6 px-2 text-xs"
            onclick={() => (newClassColor = null)}
          >
            Fachfarbe
          </Button>
        </div>
      </div>
      <div class="flex flex-col gap-1.5">
        <Label for="new-class-scheme" class="text-xs text-muted-foreground">Notenschema</Label>
        <Select.Root
          type="single"
          items={schemes.map((s) => ({ value: String(s.id), label: s.name }))}
          value={newClassSchemeId === null ? "" : String(newClassSchemeId)}
          onValueChange={(value) => {
            newClassSchemeId = value === "" ? null : Number(value);
          }}
        >
          <Select.Trigger id="new-class-scheme" size="sm" class="w-full" aria-label="Notenschema der neuen Klasse">
            <Select.Value placeholder="Notenschema wählen…" />
          </Select.Trigger>
          <Select.Content>
            {#each schemes as scheme (scheme.id)}
              <Select.Item value={String(scheme.id)} label={scheme.name}>{scheme.name}</Select.Item>
            {/each}
          </Select.Content>
        </Select.Root>
      </div>
      {#if createError}
        <p role="alert" class="text-xs text-destructive">{createError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (createOpen = false)}>Abbrechen</Button>
        <Button type="submit">Anlegen</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>
</div>
