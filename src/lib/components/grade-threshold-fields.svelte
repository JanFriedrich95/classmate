<script lang="ts">
  import { untrack } from "svelte";
  import type { GradingScheme } from "$lib/ipc";
  import { formatNumDe } from "$lib/grading-model.js";
  import {
    isPointsModeAvailable,
    percentToPoints,
    pointsToPercent,
  } from "$lib/points-units.js";
  import {
    getThresholdUnitMode,
    setThresholdUnitMode,
    type ThresholdUnitMode,
  } from "$lib/threshold-unit-mode.svelte.js";
  import { cn } from "$lib/utils.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";

  /**
   * Schwellen-Felder „Note 1 ab X“ / „Note 6 bis Y“ (nur 'grade'-Schemata) mit
   * Toggle-Switch zwischen den Eingabemoden „Prozent“ und „Punkte“ (absolut).
   *
   * Der Toggle ist NUR Eingabe-Darstellung: Gespeichert wird über die bindbaren
   * `grade1From`/`grade6Upto` weiterhin ausschließlich der Prozentsatz (gleiche DB-
   * Spalten, keine Migration). Beim Umschalten werden die aktuellen Werte über
   * maxPoints der Leistung in die andere Einheit umgerechnet (x P = x / maxPoints *
   * 100 %); die interne Genauigkeit bleibt in den Prozent-Werten erhalten, die
   * Anzeige rundet auf 4 Nachkommastellen. Der zuletzt genutzte Modus ist eine
   * sitzungslokale UI-Präferenz (threshold-unit-mode.svelte.ts).
   *
   * Randfall: maxPoints = 0 oder nicht gesetzt -> Punkt-Modus deaktiviert, Prozent
   * bleibt nutzbar.
   */
  let {
    scheme,
    maxPoints,
    grade1From = $bindable<number | null>(null),
    grade6Upto = $bindable<number | null>(null),
    invalidField = $bindable<"grade1" | "grade6" | null>(null),
  }: {
    scheme: GradingScheme;
    /** max_points der Leistung; null/0 -> Punkt-Modus deaktiviert. */
    maxPoints: number | null;
    /** Schwelle „1 ab“ in Prozent (null = Schema-Default). */
    grade1From?: number | null;
    /** Schwelle „6 bis“ in Prozent (null = Schema-Default). */
    grade6Upto?: number | null;
    /** Feld mit zuletzt ungültiger Eingabe (für die Fehlermeldung des Parent-Dialogs). */
    invalidField?: "grade1" | "grade6" | null;
  } = $props();

  let mode = $state<ThresholdUnitMode>(getThresholdUnitMode());
  const pointsAvailable = $derived(isPointsModeAvailable(maxPoints));
  // Ohne gültiges maxPoints fällt der Modus dezent auf Prozent zurück.
  const activeMode = $derived(pointsAvailable ? mode : "percent");
  const unitLabel = $derived(activeMode === "points" ? "P" : "%");

  // Anzeige-Texte der beiden Felder (in der Einheit des aktiven Modus, 4 Nachkommastellen).
  let text1 = $state("");
  let text6 = $state("");
  let invalid1 = $state(false);
  let invalid6 = $state(false);

  /** Prozentwert -> Anzeigetext in der aktiven Einheit (leer bei null). */
  function formatValue(percent: number | null): string {
    if (percent === null || !Number.isFinite(percent)) return "";
    const shown = activeMode === "points" ? percentToPoints(percent, maxPoints ?? 0) : percent;
    return formatNumDe(shown, 4);
  }

  // Zuletzt gemeldete Prozentwerte pro Feld — eigene Eingaben nicht durch das
  // Zurückschreiben der Anzeige überschreiben.
  let last1: number | null | undefined = undefined;
  let last6: number | null | undefined = undefined;

  // Externe Änderungen der Prozent-Werte (Vorbelegung beim Öffnen des Dialogs,
  // Klassenwechsel im Edit-Dialog) in die Anzeige übernehmen.
  $effect(() => {
    const v1 = grade1From;
    if (v1 !== last1) {
      last1 = v1;
      text1 = formatValue(v1);
    }
    const v6 = grade6Upto;
    if (v6 !== last6) {
      last6 = v6;
      text6 = formatValue(v6);
    }
  });

  // Modus- oder maxPoints-Wechsel: beide Felder aus den Prozent-Werten neu anzeigen
  // (Umrechnung in die jeweils andere Einheit, interne Genauigkeit bleibt erhalten).
  $effect(() => {
    void activeMode;
    void maxPoints;
    untrack(() => {
      last1 = grade1From;
      last6 = grade6Upto;
      text1 = formatValue(grade1From);
      text6 = formatValue(grade6Upto);
    });
  });

  function setMode(next: ThresholdUnitMode) {
    mode = next;
    // Sitzungslokale Präferenz: nächster Dialog öffnet im zuletzt genutzten Modus.
    setThresholdUnitMode(next);
  }

  /**
   * Parst ein Feld in der aktiven Einheit und rechnet in Prozent um. Schwellen sind
   * strikt Prozent 0..=100 (Backend-Validierung, unverändert) — im Punkt-Modus
   * entspricht das 0..maxPoints Punkten.
   */
  function parseField(raw: string): { percent: number | null; invalid: boolean } {
    const text = raw.trim().replace(",", ".");
    if (text === "") return { percent: null, invalid: false };
    const n = Number(text);
    if (!Number.isFinite(n)) return { percent: null, invalid: true };
    const percent = activeMode === "points" ? pointsToPercent(n, maxPoints ?? 0) : n;
    if (percent === null || percent < 0 || percent > 100) return { percent: null, invalid: true };
    return { percent, invalid: false };
  }

  function syncInvalid() {
    invalidField = invalid1 ? "grade1" : invalid6 ? "grade6" : null;
  }

  function onInput1(raw: string) {
    text1 = raw;
    const r = parseField(raw);
    invalid1 = r.invalid;
    last1 = r.percent;
    grade1From = r.percent;
    syncInvalid();
  }

  function onInput6(raw: string) {
    text6 = raw;
    const r = parseField(raw);
    invalid6 = r.invalid;
    last6 = r.percent;
    grade6Upto = r.percent;
    syncInvalid();
  }
</script>

<div class="flex flex-col gap-1.5">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <span id="threshold-unit-label" class="text-xs text-muted-foreground">Einheit der Schwellen</span>
    <div class="flex items-center gap-1.5">
      <span class={cn("text-xs", activeMode === "percent" ? "font-medium" : "text-muted-foreground")}>Prozent</span>
      <Switch
        id="threshold-unit-mode"
        size="sm"
        checked={activeMode === "points"}
        disabled={!pointsAvailable}
        onCheckedChange={(checked) => setMode(checked ? "points" : "percent")}
        aria-labelledby="threshold-unit-label"
        title={pointsAvailable
          ? "Zwischen Prozent und absoluten Punkten umschalten"
          : "Punkt-Modus nicht verfügbar: max_points ist 0 oder nicht gesetzt"}
      />
      <span class={cn("text-xs", activeMode === "points" ? "font-medium" : "text-muted-foreground")}>Punkte</span>
    </div>
  </div>
  <div class="grid grid-cols-2 gap-3">
    <div class="flex flex-col gap-1.5">
      <Label
        for="threshold-grade1"
        class="text-xs text-muted-foreground truncate"
        title={`Schwelle „Note 1 ab X ${unitLabel}“ — Schema „${scheme.name}“`}
      >
        Note 1 ab X {unitLabel}
      </Label>
      <Input
        id="threshold-grade1"
        type="text"
        inputmode="decimal"
        bind:value={text1}
        oninput={(e) => onInput1(e.currentTarget.value)}
        aria-label={`Schwelle Note 1 ab X ${activeMode === "points" ? "Punkten" : "Prozent"}, Schema ${scheme.name} (leer = Schema-Default)`}
        aria-invalid={invalid1 || undefined}
        class="h-8"
      />
    </div>
    <div class="flex flex-col gap-1.5">
      <Label
        for="threshold-grade6"
        class="text-xs text-muted-foreground truncate"
        title={`Schwelle „Note 6 bis Y ${unitLabel}“ — Schema „${scheme.name}“`}
      >
        Note 6 bis Y {unitLabel}
      </Label>
      <Input
        id="threshold-grade6"
        type="text"
        inputmode="decimal"
        bind:value={text6}
        oninput={(e) => onInput6(e.currentTarget.value)}
        aria-label={`Schwelle Note 6 bis Y ${activeMode === "points" ? "Punkten" : "Prozent"}, Schema ${scheme.name} (leer = Schema-Default)`}
        aria-invalid={invalid6 || undefined}
        class="h-8"
      />
    </div>
  </div>
  {#if !pointsAvailable}
    <p class="text-xs text-muted-foreground">
      Punkt-Modus nicht verfügbar: „Erreichbare Punkte gesamt“ (max_points) ist 0 oder nicht
      gesetzt — die Schwellen können nur in Prozent eingegeben werden.
    </p>
  {:else if activeMode === "points"}
    <p class="text-xs text-muted-foreground">
      Umrechnung über max_points = {formatNumDe(maxPoints ?? 0)} P: x P = x / {formatNumDe(maxPoints ?? 0)} × 100 %.
      Gespeichert wird weiterhin der Prozentsatz.
    </p>
  {/if}
</div>
