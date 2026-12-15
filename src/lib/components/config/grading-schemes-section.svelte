<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { showToast } from "$lib/toast.svelte.js";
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
  import {
    distributeIntoEmptyCells,
    parsePastedNumbers,
    recalculateRows,
    rowsFromValues,
    scaleErrorOf,
    tableValues,
    type PercentRow,
  } from "$lib/grading-scheme-form.js";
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
  let percentDrafts = $state<PercentRow[]>([]);
  // „Neu berechnen“: Inline-Bestätigung (einmalig pro Dialog-Öffnung), dann direkt ausführbar.
  let recalcPending = $state(false);
  let recalcArmed = $state(false);

  // Lösch-Kandidat für den Bestätigungsdialog.
  let schemeToDelete = $state<GradingScheme | null>(null);
  let deleteOpen = $state(false);
  let deleteError = $state<string | null>(null);

  // Globaler Bestehensgrenze-Fallback (% Punkteanteil) für Schemata ohne eigene
  // Bestehensgrenze — Persistenz in app_settings (Key pass_fallback_percent, Migration 0022)
  // über appSettings.savePassFallbackPercent; Default 50 %.
  let passFallbackText = $state("");
  let passFallbackError = $state<string | null>(null);

  onMount(() => {
    // Store ggf. nachladen (im Root-Layout schon geschehen) und Entwurf synchronisieren.
    void appSettings.loadPassFallbackPercent().then(() => {
      passFallbackText = formatNumDe(appSettings.passFallbackPercent);
    });
  });

  /** Speichert den Fallback (onBlur/Enter): parst (deutsches Komma), validiert 0..100, Fehler inline. */
  async function savePassFallback() {
    const parsed = parseNum(passFallbackText);
    if (parsed === null) {
      passFallbackError = "Bitte eine Zahl zwischen 0 und 100 eingeben.";
      return;
    }
    const error = await appSettings.savePassFallbackPercent(parsed);
    passFallbackError = error;
    if (error === null) {
      passFallbackText = formatNumDe(appSettings.passFallbackPercent);
      showToast(`Bestehensgrenze-Fallback gespeichert: ${formatNumDe(parsed)} %`);
    }
  }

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

  /**
   * Teilbarkeitsprüfung (Spiegel der Backend-Validierung in add_grading_scheme): Der Abstand
   * von Minimal- zu Maximalwert muss glatt durch die Schrittweite teilbar sein, sonst lehnt
   * das Backend das Speichern ab.
   */
  function divisibilityErrorOf(min: number, max: number, step: number): string | null {
    const steps = (max - min) / step;
    if (Math.abs(steps - Math.round(steps)) > 1e-6) {
      return "Der Abstand von Minimal- zu Maximalwert muss glatt durch die Schrittweite teilbar sein.";
    }
    return null;
  }

  let parsedScale = $derived.by(() => {
    const min = parseNum(formMinText);
    const max = parseNum(formMaxText);
    const step = parseNum(formStepText);
    if (min === null || max === null || step === null) {
      return { error: "Minimalwert, Maximalwert und Schrittweite sind Pflichtfelder.", values: [] as number[] };
    }
    const error = scaleErrorOf(min, max, step) ?? divisibilityErrorOf(min, max, step);
    return { error, values: error ? [] : tableValues(min, max, step, formKind) };
  });
  let scaleError = $derived(parsedScale.error);
  let scaleValues = $derived(parsedScale.values);

  // Bei Metadaten-Änderung (min/max/step/kind): nur die Wert-Spalte wird neu erzeugt (best-first
  // sortiert). Bestehende Prozentwerte werden über den kanonischen Wert-Schlüssel erhalten und
  // nie überschrieben; neue Zeilen bleiben leer. „Neu berechnen“ ist der explizite Weg zum
  // Neuberechnen. untracked, damit eigene Schreibzugriffe den Effekt nicht erneut auslösen.
  $effect(() => {
    const values = scaleValues;
    const prev = untrack(() => percentDrafts);
    percentDrafts = rowsFromValues(values, prev);
  });

  /**
   * „Neu berechnen“: füllt alle Prozentzellen linear neu (bester Wert 95 %, schlechtester 0 %).
   * Vor dem ersten Überschreiben pro Dialog-Öffnung wird inline bestätigt (recalcPending);
   * danach (recalcArmed) läuft der Klick direkt durch.
   */
  function handleRecalculate() {
    if (!recalcArmed) {
      if (!recalcPending) {
        recalcPending = true;
        return;
      }
      recalcArmed = true;
    }
    recalcPending = false;
    percentDrafts = recalculateRows(percentDrafts);
  }

  /**
   * Paste in die Prozentspalte: Bei mehreren Werten im Clipboard (mehrzeilig/kommagetrennt)
   * werden sie ab der Paste-Zeile nach unten in leere Zellen verteilt; bei einem einzelnen Wert
   * bleibt das normale Einfügen in die Zelle unverändert.
   */
  function handlePercentPaste(event: ClipboardEvent, index: number) {
    const raw = event.clipboardData?.getData("text/plain") ?? "";
    const values = parsePastedNumbers(raw);
    if (values.length <= 1) return;
    event.preventDefault();
    percentDrafts = distributeIntoEmptyCells(percentDrafts, index, values);
  }

  function openCreateDialog() {
    editingId = null;
    formName = "";
    formKind = "grade";
    formMinText = "1";
    formMaxText = "6";
    formStepText = "0,25";
    formRounding = "none";
    formPassingText = "";
    // Vorbelegung für den leeren Dialog: lineare Interpolation 95 % (beste) bis 0 % (schlechteste).
    percentDrafts = recalculateRows(rowsFromValues(tableValues(1, 6, 0.25, "grade")));
    recalcPending = false;
    recalcArmed = false;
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
    // Gespeicherte Schwellen nach kanonischem Wert-Schlüssel in die generierten Zeilen mappen;
    // fehlende Werte bleiben leer, Werte außerhalb [min, max] werden verworfen.
    const values = tableValues(scheme.min_value, scheme.max_value, scheme.step, scheme.kind);
    const stored = scheme.thresholds.map((t) => ({
      value: t.value,
      text: formatNumDe(t.min_percent),
    }));
    percentDrafts = rowsFromValues(values, stored);
    recalcPending = false;
    recalcArmed = false;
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
  <div class="border-b p-3">
    <div class="flex flex-col gap-1.5">
      <Label for="pass-fallback-percent" class="text-xs text-muted-foreground">
        Bestehensgrenze-Fallback (% Punkteanteil)
      </Label>
      <Input
        id="pass-fallback-percent"
        type="text"
        inputmode="decimal"
        bind:value={passFallbackText}
        onblur={() => void savePassFallback()}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            void savePassFallback();
          }
        }}
        aria-label="Bestehensgrenze-Fallback in Prozent"
        aria-describedby="pass-fallback-percent-helper"
        aria-invalid={passFallbackError !== null}
        class="h-8 w-28"
      />
      <p id="pass-fallback-percent-helper" class="text-xs text-muted-foreground">
        Gilt für alle Schemata ohne eigene Bestehensgrenze; Standard 50 %
      </p>
      {#if passFallbackError}
        <p role="alert" class="text-xs text-destructive">{passFallbackError}</p>
      {/if}
    </div>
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
        wird aus der Skala erzeugt; übernommene Prozentwerte bleiben bei Skalen-Änderungen erhalten,
        „Neu berechnen“ füllt alle Zellen linear von 95 % (bester Wert) bis 0 % (schlechtester Wert).
        Die Schwellen-Prozentwerte müssen streng monoton sein (bei Notenpunkten mit steigendem Wert
        steigend, bei Noten fallend) und liegen zwischen 0 und 100.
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
        <div class="flex items-center justify-between gap-2">
          <span class="text-xs text-muted-foreground">Umrechnungstabelle (Wert ab Prozentanteil)</span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            class="h-7"
            disabled={scaleError !== null || percentDrafts.length === 0}
            onclick={handleRecalculate}
          >
            Neu berechnen
          </Button>
        </div>
        {#if recalcPending}
          <p role="alert" class="flex flex-wrap items-center gap-x-1 text-xs text-amber-600">
            Alle Prozentzellen werden neu befüllt (linear von 95 % bis 0 %) — bestehende Eingaben
            werden überschrieben.
            <Button type="button" variant="link" size="sm" class="h-auto p-0" onclick={handleRecalculate}>
              Ja, alle überschreiben
            </Button>
            <Button type="button" variant="link" size="sm" class="h-auto p-0" onclick={() => (recalcPending = false)}>
              Abbrechen
            </Button>
          </p>
        {/if}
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
                {#each percentDrafts as row, i (row.key)}
                  <TableRow>
                    <TableCell class="px-2 py-0.5 text-sm whitespace-nowrap">{formatNumDe(row.value)}</TableCell>
                    <TableCell class="px-2 py-0.5">
                      <Input
                        type="text"
                        inputmode="decimal"
                        bind:value={row.text}
                        onpaste={(e) => handlePercentPaste(e, i)}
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
