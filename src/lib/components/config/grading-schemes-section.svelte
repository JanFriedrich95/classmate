<script lang="ts">
  import { untrack } from "svelte";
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
  import { formatNumDe, isValidSchemeValue, schemeScaleLabel } from "$lib/grading-model.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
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
  // Fehler der Umrechnungstabelle (inline unter der Tabelle) und der Bestehensgrenze.
  let tableError = $state<string | null>(null);
  let passingError = $state<string | null>(null);
  let saving = $state(false);

  let formName = $state("");
  let formKind = $state<SchemeKind>("grade");
  // Dezimalfelder als Text-Puffer (deutsche Komma-Eingabe); Parsen ausschließlich über parseNum.
  let formMinText = $state("1");
  let formMaxText = $state("6");
  let formStepText = $state("0,25");
  let formRounding = $state<RoundingMode>("none");
  let formPassingText = $state("");
  // Prozent-Entwürfe der Umrechnungstabelle, je Schema-Wert (Wert-Spalte ist read-only).
  let percentDrafts = $state<{ value: number; text: string }[]>([]);

  // Lösch-Kandidat für den Bestätigungsdialog.
  let schemeToDelete = $state<GradingScheme | null>(null);
  let deleteOpen = $state(false);
  let deleteError = $state<string | null>(null);

  const kindOptions: { value: SchemeKind; label: string }[] = [
    { value: "grade", label: "Kleiner ist besser" },
    { value: "points", label: "Größer ist besser" },
  ];

  function kindLabel(kind: SchemeKind): string {
    return kindOptions.find((o) => o.value === kind)?.label ?? kind;
  }

  function roundingLabel(mode: RoundingMode): string {
    return mode === "ceil" ? "Prozentwert aufrunden" : "Keine Rundung";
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

  /** Hartrate für die Anzahl der Stufen der Umrechnungstabelle. */
  const MAX_STALE_STEPS = 100;

  /** Skalenprüfung (Spiegel der Backend-Validierung in add_grading_scheme). */
  function scaleErrorOf(min: number, max: number, step: number): string | null {
    if (!(min < max)) return "Der Minimalwert muss kleiner als der Maximalwert sein.";
    if (!(step > 0)) return "Die Schrittweite muss größer als 0 sein.";
    const steps = (max - min) / step;
    if (Math.abs(steps - Math.round(steps)) > 1e-6) {
      return "Der Abstand von Minimal- zu Maximalwert muss glatt durch die Schrittweite teilbar sein.";
    }
    if (Math.round(steps) + 1 > MAX_STALE_STEPS) return "Zu viele Stufen (max. 100).";
    return null;
  }

  /**
   * Werte der Skala von min bis max in Schrittweite (inklusive Endwerte), beste zuerst
   * (grade: kleinster Wert zuerst, points: größter zuerst). Epsilon-Bereinigung gegen
   * Fließkomma-Akkumulation (siehe PERCENT_EPS in grading-model.ts).
   */
  function scaleValuesOf(min: number, max: number, step: number, kind: SchemeKind): number[] {
    const n = Math.round((max - min) / step);
    const values: number[] = [];
    for (let i = 0; i <= n; i++) {
      values.push(Number((min + i * step).toFixed(10)));
    }
    values.sort((a, b) => (kind === "grade" ? a - b : b - a));
    return values;
  }

  /**
   * Mappt Prozent-Entwürfe auf neue Skalenwerte: Zeilen mit gleichem Wert behalten ihren
   * (nicht-leeren) Prozentwert, vorher leere Zeilen bleiben leer, brandneue Zeilen werden
   * linear vorbelegt (bester Wert 95 %, schlechtester 0 %).
   */
  function remapDrafts(
    values: number[],
    prev: { value: number; text: string }[],
    prefillNew: boolean,
  ): { value: number; text: string }[] {
    return values.map((v, i) => {
      const existing = prev.find((p) => Math.abs(p.value - v) <= 1e-9);
      if (existing) return { value: v, text: existing.text };
      if (!prefillNew) return { value: v, text: "" };
      const n = values.length;
      const p = n <= 1 ? 95 : 95 - (95 * i) / (n - 1);
      return { value: v, text: formatNumDe(p, 2) };
    });
  }

  let parsedScale = $derived.by(() => {
    const min = parseNum(formMinText);
    const max = parseNum(formMaxText);
    const step = parseNum(formStepText);
    if (min === null || max === null || step === null) {
      return { error: "Minimalwert, Maximalwert und Schrittweite sind Pflichtfelder.", values: [] as number[] };
    }
    const error = scaleErrorOf(min, max, step);
    return { error, values: error ? [] : scaleValuesOf(min, max, step, formKind) };
  });
  let scaleError = $derived(parsedScale.error);
  let scaleValues = $derived(parsedScale.values);

  // Bei Metadaten-Änderung: Prozent-Entwürfe nach Schema-Wert remappen (untracked, damit
  // eigene Schreibzugriffe den Effekt nicht erneut auslösen).
  $effect(() => {
    const values = scaleValues;
    if (values.length === 0) return;
    const prev = untrack(() => percentDrafts);
    percentDrafts = remapDrafts(values, prev, true);
  });

  function openCreateDialog() {
    editingId = null;
    formName = "";
    formKind = "grade";
    formMinText = "1";
    formMaxText = "6";
    formStepText = "0,25";
    formRounding = "none";
    formPassingText = "";
    // Vorbelegung: linear von 95 % (beste Note) bis 0 % (schlechteste).
    percentDrafts = remapDrafts(scaleValuesOf(1, 6, 0.25, "grade"), [], true);
    formError = null;
    tableError = null;
    passingError = null;
    dialogOpen = true;
  }

  function openEditDialog(scheme: GradingScheme) {
    editingId = scheme.id;
    formName = scheme.name;
    formKind = scheme.kind;
    formMinText = formatNumDe(scheme.min_value);
    formMaxText = formatNumDe(scheme.max_value);
    formStepText = formatNumDe(scheme.step);
    formRounding = scheme.rounding_mode;
    formPassingText = scheme.passing_value === null ? "" : formatNumDe(scheme.passing_value);
    // Gespeicherte Schwellen nach Wert gemappt; fehlende Werte bleiben leer, Werte außerhalb
    // der Skala werden verworfen (der Effekt remappt nur, weil alle Skalenwerte abgedeckt sind).
    const values = scaleValuesOf(scheme.min_value, scheme.max_value, scheme.step, scheme.kind);
    const stored = scheme.thresholds.map((t) => ({
      value: t.value,
      text: formatNumDe(t.min_percent),
    }));
    percentDrafts = remapDrafts(values, stored, false);
    formError = null;
    tableError = null;
    passingError = null;
    dialogOpen = true;
  }

  async function handleSave(event: SubmitEvent) {
    event.preventDefault();
    formError = null;
    tableError = null;
    passingError = null;
    const min = parseNum(formMinText);
    const max = parseNum(formMaxText);
    const step = parseNum(formStepText);
    if (min === null || max === null || step === null || scaleError) {
      formError = scaleError ?? "Minimalwert, Maximalwert und Schrittweite sind Pflichtfelder.";
      return;
    }
    // Bestehensgrenze (leer = keine Grenze): clientseitige Validierung gegen Skala + Raster.
    let passingValue: number | null = null;
    if (formPassingText.trim() !== "") {
      passingValue = parseNum(formPassingText);
      if (passingValue === null || !isValidSchemeValue(min, max, step, passingValue)) {
        passingError = `Bestehensgrenze muss zwischen ${formatNumDe(min)} und ${formatNumDe(max)} liegen und auf dem Schritt-Raster von ${formatNumDe(step)} liegen (Schema „${formName.trim()}“).`;
        return;
      }
    }
    // Umrechnungstabelle: alle Prozentwerte gesetzt, 0-100, streng monoton in Wert-Richtung
    // (Semantik wie die Backend-Validierung in add_grading_scheme, sortiert aufsteigend nach Wert).
    const parsed = percentDrafts.map((r) => ({ value: r.value, minPercent: parseNum(r.text) }));
    if (parsed.some((t) => t.minPercent === null)) {
      tableError = "Jede Zeile der Umrechnungstabelle braucht einen Prozentwert (0–100).";
      return;
    }
    const thresholds = parsed.map((t) => ({ value: t.value, minPercent: t.minPercent as number }));
    if (thresholds.some((t) => t.minPercent < 0 || t.minPercent > 100)) {
      tableError = "Die Prozentwerte müssen zwischen 0 und 100 liegen.";
      return;
    }
    const sorted = [...thresholds].sort((a, b) => a.value - b.value);
    for (let i = 1; i < sorted.length; i++) {
      const prev = sorted[i - 1];
      const cur = sorted[i];
      const increasing =
        formKind === "points" ? cur.minPercent > prev.minPercent : cur.minPercent < prev.minPercent;
      if (!increasing) {
        tableError =
          "Die Prozentwerte müssen streng monoton sein (bei Notenpunkten mit steigendem Wert steigend, bei Noten fallend) — Überlappungen sind nicht erlaubt.";
        return;
      }
    }
    const payload: NewGradingScheme = {
      name: formName,
      kind: formKind,
      minValue: min,
      maxValue: max,
      step,
      roundingMode: formRounding,
      passingValue,
      thresholds,
    };
    saving = true;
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
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-3xl">
    <Dialog.Header>
      <Dialog.Title>{editingId === null ? "Notenschema anlegen" : "Notenschema bearbeiten"}</Dialog.Title>
      <Dialog.Description>
        Bewertungssystem mit Skala (Minimalwert, Maximalwert, Schrittweite). Die Umrechnungstabelle
        wird aus der Skala erzeugt; die Schwellen-Prozentwerte müssen streng monoton sein (bei
        Notenpunkten mit steigendem Wert steigend, bei Noten fallend) und liegen zwischen 0 und 100.
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleSave}>
      <div class="flex flex-col gap-1.5">
        <Label for="scheme-name" class="text-xs text-muted-foreground">Name</Label>
        <Input id="scheme-name" bind:value={formName} placeholder="z. B. Punkte (15–0)" aria-label="Name des Notenschemas" class="h-8" />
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
          <div class="flex items-center gap-2">
            <Switch
              id="scheme-rounding"
              size="sm"
              checked={formRounding === "ceil"}
              onCheckedChange={(v) => (formRounding = v ? "ceil" : "none")}
            />
            <Label for="scheme-rounding" class="text-xs text-muted-foreground">Prozentwert aufrunden</Label>
          </div>
          <p class="text-xs text-muted-foreground">z. B. 26,6 % werden vor der Schwellenabfrage auf 27 % aufgerundet</p>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-min" class="text-xs text-muted-foreground">Minimalwert</Label>
          <Input id="scheme-min" type="text" inputmode="decimal" bind:value={formMinText} aria-label="Minimalwert der Skala" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-max" class="text-xs text-muted-foreground">Maximalwert</Label>
          <Input id="scheme-max" type="text" inputmode="decimal" bind:value={formMaxText} aria-label="Maximalwert der Skala" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-step" class="text-xs text-muted-foreground">Schrittweite</Label>
          <Input id="scheme-step" type="text" inputmode="decimal" bind:value={formStepText} aria-label="Schrittweite der Skala" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="scheme-passing" class="text-xs text-muted-foreground">
            {formKind === "grade" ? "Bestanden ab Note (einschließlich)" : "Bestanden ab Punktzahl"}
          </Label>
          <Input
            id="scheme-passing"
            type="text"
            inputmode="decimal"
            bind:value={formPassingText}
            placeholder="leer = keine Grenze"
            aria-label="Bestehensgrenze (optional)"
            class="h-8"
          />
          {#if passingError}
            <p role="alert" class="text-xs text-destructive">{passingError}</p>
          {/if}
        </div>
      </div>

      <div class="flex flex-col gap-1.5">
        <span class="text-xs text-muted-foreground">Umrechnungstabelle (Wert ab Prozentanteil)</span>
        {#if scaleError}
          <p role="alert" class="text-xs text-destructive">{scaleError}</p>
        {:else}
          <div class="max-h-80 overflow-y-auto rounded-md border">
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 px-2 text-xs">Wert</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Min. Prozent</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each percentDrafts as row (row.value)}
                  <TableRow>
                    <TableCell class="px-2 py-0.5 text-sm whitespace-nowrap">{formatNumDe(row.value)}</TableCell>
                    <TableCell class="px-2 py-0.5">
                      <Input
                        type="text"
                        inputmode="decimal"
                        bind:value={row.text}
                        placeholder="0–100"
                        aria-label={`Minimaler Prozentanteil für Wert ${formatNumDe(row.value)}`}
                        class="h-7"
                      />
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
          {#if tableError}
            <p role="alert" class="text-xs text-destructive">{tableError}</p>
          {/if}
        {/if}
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
