<script lang="ts">
  import {
    addGradingScheme,
    deleteGradingScheme,
    errorMessage,
    listGradingSchemes,
    updateGradingScheme,
    type GradingScheme,
    type NewGradingScheme,
    type RoundingMode,
    type SchemeKind,
  } from "$lib/ipc";
  import { formatNumDe, schemeScaleLabel } from "$lib/grading-model.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import PencilIcon from "@lucide/svelte/icons/pencil";

  let schemes = $state<GradingScheme[]>([]);
  let loadError = $state<string | null>(null);

  // Dialog zum Anlegen/Bearbeiten.
  let dialogOpen = $state(false);
  let editingId = $state<number | null>(null);
  let formError = $state<string | null>(null);
  let saving = $state(false);

  let formName = $state("");
  let formKind = $state<SchemeKind>("grade");
  let formMin = $state<number | null>(1);
  let formMax = $state<number | null>(6);
  let formStep = $state<number | null>(0.25);
  let formRounding = $state<RoundingMode>("none");
  // Schwellenzeilen als Text-Puffer (leer = Zeile ohne Wert).
  let formThresholds = $state<{ value: string; minPercent: string }[]>([]);

  // Lösch-Kandidat für den Bestätigungsdialog.
  let schemeToDelete = $state<GradingScheme | null>(null);
  let deleteOpen = $state(false);
  let deleteError = $state<string | null>(null);

  const kindOptions: { value: SchemeKind; label: string }[] = [
    { value: "grade", label: "Noten (kleiner ist besser, z. B. 1–6)" },
    { value: "points", label: "Notenpunkte (größer ist besser, z. B. 15–0)" },
  ];

  const roundingOptions: { value: RoundingMode; label: string }[] = [
    { value: "none", label: "Keine Rundung" },
    { value: "ceil", label: "Prozentwert aufrunden (z. B. BW)" },
  ];

  function kindLabel(kind: SchemeKind): string {
    return kindOptions.find((o) => o.value === kind)?.label ?? kind;
  }

  function roundingLabel(mode: RoundingMode): string {
    return roundingOptions.find((o) => o.value === mode)?.label ?? mode;
  }

  // Start: Schemata laden.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        schemes = await listGradingSchemes();
        loadError = null;
      } catch (e) {
        loadError = errorMessage(e);
      }
    })();
  });

  async function reload() {
    schemes = await listGradingSchemes();
  }

  function parseNum(raw: string): number | null {
    const text = raw.trim().replace(",", ".");
    if (text === "") return null;
    const n = Number(text);
    return Number.isFinite(n) ? n : null;
  }

  function openCreateDialog() {
    editingId = null;
    formName = "";
    formKind = "grade";
    formMin = 1;
    formMax = 6;
    formStep = 0.25;
    formRounding = "none";
    // Vorbelegung: lineare Notenskala 1-6 in 0,25-Schritten (min_percent(v) = (6-v)*20 - 2,5).
    formThresholds = [];
    for (let i = 0; i <= 20; i++) {
      const v = 6 - i * 0.25;
      formThresholds.push({
        value: formatNumDe(v, 2),
        minPercent: formatNumDe(Math.max(0, i * 5 - 2.5), 1),
      });
    }
    formError = null;
    dialogOpen = true;
  }

  function openEditDialog(scheme: GradingScheme) {
    editingId = scheme.id;
    formName = scheme.name;
    formKind = scheme.kind;
    formMin = scheme.min_value;
    formMax = scheme.max_value;
    formStep = scheme.step;
    formRounding = scheme.rounding_mode;
    // Beim kind 'grade' steht der beste (kleinste) Wert oben — Anzeige absteigend nach Wert.
    const sorted = [...scheme.thresholds].sort((a, b) =>
      scheme.kind === "grade" ? a.value - b.value : b.value - a.value,
    );
    formThresholds = sorted.map((t) => ({
      value: formatNumDe(t.value),
      minPercent: formatNumDe(t.min_percent),
    }));
    formError = null;
    dialogOpen = true;
  }

  function addThresholdRow() {
    formThresholds = [...formThresholds, { value: "", minPercent: "" }];
  }

  function removeThresholdRow(index: number) {
    formThresholds = formThresholds.filter((_, i) => i !== index);
  }

  async function handleSave(event: SubmitEvent) {
    event.preventDefault();
    const min = formMin;
    const max = formMax;
    const step = formStep;
    if (min === null || max === null || step === null) {
      formError = "Minimalwert, Maximalwert und Schrittweite sind Pflichtfelder.";
      return;
    }
    const thresholds = formThresholds
      .map((t) => ({ value: parseNum(t.value), minPercent: parseNum(t.minPercent) }))
      .filter((t): t is { value: number; minPercent: number } => t.value !== null && t.minPercent !== null);
    if (thresholds.length === 0) {
      formError = "Mindestens eine Schwellenzeile ist erforderlich.";
      return;
    }
    const payload: NewGradingScheme = {
      name: formName,
      kind: formKind,
      minValue: min,
      maxValue: max,
      step,
      roundingMode: formRounding,
      thresholds: thresholds.map((t) => ({ value: t.value, minPercent: t.minPercent })),
    };
    saving = true;
    formError = null;
    try {
      if (editingId === null) {
        await addGradingScheme(payload);
      } else {
        await updateGradingScheme(editingId, payload);
      }
      dialogOpen = false;
      loadError = null;
      await reload();
    } catch (e) {
      formError = errorMessage(e);
    } finally {
      saving = false;
    }
  }

  function askDelete(scheme: GradingScheme) {
    schemeToDelete = scheme;
    deleteError = null;
    deleteOpen = true;
  }

  async function handleDelete() {
    const scheme = schemeToDelete;
    if (!scheme) return;
    deleteError = null;
    try {
      await deleteGradingScheme(scheme.id);
      deleteOpen = false;
      schemeToDelete = null;
      if (editingId === scheme.id) editingId = null;
      loadError = null;
      await reload();
    } catch (e) {
      // z. B. In-Use-Meldung, solange Klassen das Schema verwenden.
      deleteError = errorMessage(e);
    }
  }
</script>

<section class="rounded-md border bg-background" aria-label="Notenschemata">
  <div class="flex items-center justify-between border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Notenschemata</h2>
    <Button size="sm" onclick={openCreateDialog}>
      <PlusIcon /> Schema anlegen
    </Button>
  </div>
  <div class="flex flex-col gap-2 p-3">
    {#if loadError}
      <p role="alert" class="text-xs text-destructive">{loadError}</p>
    {/if}
    {#if schemes.length > 0}
      <ul class="flex flex-col gap-0.5">
        {#each schemes as scheme (scheme.id)}
          <li class="flex items-center gap-1">
            <div class="flex-1 truncate px-2 py-1.5">
              <span class="text-sm">{scheme.name}</span>
              <span class="block truncate text-xs text-muted-foreground">
                {kindLabel(scheme.kind)} · {schemeScaleLabel(scheme)} · {roundingLabel(scheme.rounding_mode)} ·
                {scheme.thresholds.length} Schwellen
              </span>
            </div>
            <Button
              variant="ghost"
              size="icon-sm"
              onclick={() => openEditDialog(scheme)}
              aria-label={`Notenschema ${scheme.name} bearbeiten`}
              title="Bearbeiten"
            >
              <PencilIcon />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              onclick={() => askDelete(scheme)}
              aria-label={`Notenschema ${scheme.name} löschen`}
              title="Löschen"
            >
              <Trash2Icon />
            </Button>
          </li>
        {/each}
      </ul>
    {:else if !loadError}
      <p class="text-sm text-muted-foreground">Noch keine Notenschemata angelegt.</p>
    {/if}
  </div>
</section>

<Dialog.Root bind:open={dialogOpen}>
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>{editingId === null ? "Notenschema anlegen" : "Notenschema bearbeiten"}</Dialog.Title>
      <Dialog.Description>
        Bewertungssystem mit Skala (Minimalwert, Maximalwert, Schrittweite) und Umrechnungstabelle
        Prozentanteil → Wert. Die Schwellen-Prozentwerte müssen streng monoton sein (bei Notenpunkten
        mit steigendem Wert steigend, bei Noten fallend) und die Skalen-Endwerte abdecken.
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleSave}>
      <div class="flex flex-col gap-1.5">
        <Label for="scheme-name" class="text-xs text-muted-foreground">Name</Label>
        <Input id="scheme-name" bind:value={formName} placeholder="z. B. Punkte KMK-Standard (15-0)" aria-label="Name des Notenschemas" class="h-8" />
      </div>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-kind" class="text-xs text-muted-foreground">Art</Label>
          <Select.Root type="single" items={kindOptions} bind:value={formKind}>
            <Select.Trigger id="scheme-kind" size="sm" class="w-full">
              <Select.Value />
            </Select.Trigger>
            <Select.Content>
              {#each kindOptions as option (option.value)}
                <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-rounding" class="text-xs text-muted-foreground">Rundung des Prozentwerts</Label>
          <Select.Root type="single" items={roundingOptions} bind:value={formRounding}>
            <Select.Trigger id="scheme-rounding" size="sm" class="w-full">
              <Select.Value />
            </Select.Trigger>
            <Select.Content>
              {#each roundingOptions as option (option.value)}
                <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-min" class="text-xs text-muted-foreground">Minimalwert</Label>
          <Input id="scheme-min" type="number" step="any" bind:value={formMin} required aria-label="Minimalwert der Skala" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-max" class="text-xs text-muted-foreground">Maximalwert</Label>
          <Input id="scheme-max" type="number" step="any" bind:value={formMax} required aria-label="Maximalwert der Skala" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-step" class="text-xs text-muted-foreground">Schrittweite</Label>
          <Input id="scheme-step" type="number" step="any" min="0" bind:value={formStep} required aria-label="Schrittweite der Skala" class="h-8" />
        </div>
      </div>

      <div class="flex flex-col gap-1.5">
        <div class="flex items-center justify-between">
          <span class="text-xs text-muted-foreground">Umrechnungstabelle (Wert ab Prozentanteil)</span>
          <Button type="button" variant="outline" size="sm" onclick={addThresholdRow}>
            <PlusIcon /> Zeile hinzufügen
          </Button>
        </div>
        <div class="max-h-64 overflow-y-auto rounded-md border">
          <Table>
            <TableHeader>
              <TableRow class="hover:bg-transparent">
                <TableHead class="h-8 px-2 text-xs">Wert</TableHead>
                <TableHead class="h-8 px-2 text-xs">Min. Prozent</TableHead>
                <TableHead class="h-8 w-12 px-2 text-right text-xs">Aktionen</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {#each formThresholds as row, i (i)}
                <TableRow>
                  <TableCell class="px-2 py-1">
                    <Input
                      type="text"
                      inputmode="decimal"
                      bind:value={row.value}
                      aria-label={`Wert der Schwellenzeile ${i + 1}`}
                      class="h-7"
                    />
                  </TableCell>
                  <TableCell class="px-2 py-1">
                    <Input
                      type="text"
                      inputmode="decimal"
                      bind:value={row.minPercent}
                      placeholder="0–100"
                      aria-label={`Minimaler Prozentanteil der Schwellenzeile ${i + 1}`}
                      class="h-7"
                    />
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right">
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      onclick={() => removeThresholdRow(i)}
                      aria-label={`Schwellenzeile ${i + 1} entfernen`}
                      title="Zeile entfernen"
                    >
                      <Trash2Icon />
                    </Button>
                  </TableCell>
                </TableRow>
              {/each}
            </TableBody>
          </Table>
        </div>
      </div>

      {#if formError}
        <p role="alert" class="text-xs text-destructive">{formError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (dialogOpen = false)}>Abbrechen</Button>
        <Button type="submit" disabled={saving}>
          {saving ? "Wird gespeichert …" : editingId === null ? "Anlegen" : "Speichern"}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={deleteOpen}>
  <Dialog.Content class="sm:max-w-sm">
    {#if schemeToDelete}
      <Dialog.Header>
        <Dialog.Title>Notenschema „{schemeToDelete.name}“ löschen?</Dialog.Title>
        <Dialog.Description>
          Das Schema wird dauerhaft entfernt. Das ist nur möglich, solange keine Klasse es verwendet.
        </Dialog.Description>
      </Dialog.Header>
      {#if deleteError}
        <p role="alert" class="text-xs text-destructive">{deleteError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (deleteOpen = false)}>Abbrechen</Button>
        <Button variant="destructive" onclick={() => void handleDelete()}>Löschen</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
