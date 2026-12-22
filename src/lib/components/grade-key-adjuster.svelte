<script lang="ts">
  import { untrack } from "svelte";
  import {
    errorMessage,
    previewExamThresholds,
    type Exam,
    type ExamThresholdPreview,
    type GradingScheme,
  } from "$lib/ipc";
  import {
    effectiveGradeThresholds,
    effectiveThresholds,
    formatNumDe,
    formatSchemeValue,
    schemeGradeBoundaries,
  } from "$lib/grading-model.js";
  import { distributionAxis } from "$lib/grade-distribution.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { SCORE_COLOR_LEVELS } from "$lib/score-color.js";
  import { cn } from "$lib/utils.js";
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
  import {
    buildGradeKeyRows,
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import GradeDistributionDotPlot from "$lib/components/grade-distribution-dot-plot.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { Slider } from "$lib/components/ui/slider/index.js";
  import { ToggleGroup, ToggleGroupItem } from "$lib/components/ui/toggle-group/index.js";

  /**
   * Adjuster für die Notenschlüssel-Anker („Beste Note ab X %“ / „Schlechteste Note bis
   * Y %“) im Notenschlüssel-Panel — Draft-Modus mit Live-Preview (Teil 3).
   *
   * Zwei Slider (0..100 %, Step 0.5) plus exakte Editierfelder steuern die Drafts
   * (number | null; null = Schema-Default). Ein Tab über den Slidern schaltet die
   * Eingabeeinheit um: „Prozent“ oder „Punkte“ (Punkte nur bei Aufgaben mit Maxima;
   * Umrechnung über tasksMaxSum via points-units.js — Drafts bleiben intern immer
   * Prozent, DB-Spalten unverändert; die Sitzungspräferenz liegt in
   * threshold-unit-mode.svelte.ts). Bei jeder Draft-Änderung wird debounced
   * (~150 ms) `preview_exam_thresholds`
   * aufgerufen (read-only); nur die zuletzt angeforderte Antwort darf das UI setzen
   * (Sequenz-Token). „Übernehmen“ persistiert über den Callback `onApply` des
   * Aufrufers (update_exam-Pfad + Refresh), „Zurücksetzen“ stellt die persistierten
   * Werte wieder her (verwirft Drafts, Adjuster bleibt offen), „Abbrechen“ dasselbe
   * und schließt den Adjuster. Die Labels „Schema-Default“ zeigen die Defaults des
   * Schemas (unabhängig von persistierten Overrides); leere Felder (null) sind der
   * Weg zum Schema-Default. Die projizierte Schwellentabelle speist das Panel über
   * das bindbare `previewRows` (reine Frontend-Berechnung via buildGradeKeyRows).
   */
  let {
    /** Leistung mit den PERSISTIERTEN Ankern (grade1_from / grade6_upto). */
    exam,
    /** Notenschema der Klasse (Labels, Defaults, Reskalierung). */
    scheme,
    /** Summe der Aufgaben-Maxima (Nenner für die Punkte-Spalte). */
    tasksMaxSum,
    /** Persistierter Notenspiegel als Zähler (Fallback für die Tabellen-Spalte,
     *  bis die erste Vorschau geladen ist bzw. ohne Datenbasis). */
    currentCounts,
    /** Persistiert beide Drafts (update_exam-Pfad + Refresh des Aufrufers).
     *  Liefert die aktualisierte Leistung bei Erfolg, null bei Fehler (Toast durch
     *  den Aufrufer; Drafts bleiben dann erhalten). */
    onApply,
    /** Adjuster aufgeklappt (bindable; zugeklappt = kompakte Anker-Zeile mit „Anpassen“). */
    open = $bindable(false),
    /** Projizierte Tabellenzeilen für das Panel (bindable; null = persistierte Zeilen). */
    previewRows = $bindable<GradeKeyTableRow[] | null>(null),
  }: {
    exam: Exam;
    scheme: GradingScheme;
    tasksMaxSum: number;
    currentCounts: readonly { grade: number; count: number }[];
    onApply: (grade1From: number | null, grade6Upto: number | null) => Promise<Exam | null>;
    open?: boolean;
    previewRows?: GradeKeyTableRow[] | null;
  } = $props();

  const PREVIEW_DEBOUNCE_MS = 150;

  // ---------- Draft-Zustand ----------

  let grade1Draft = $state<number | null>(null);
  let grade6Draft = $state<number | null>(null);
  // Rohtext der Editierfelder (Zwischenzustände wie leer oder „9,“ sind erlaubt;
  // sie invalidieren nur den Übernehmen-Button, nicht die Preview-Cache-Daten).
  let text1 = $state("");
  let text6 = $state("");
  let fieldInvalid1 = $state(false);
  let fieldInvalid6 = $state(false);
  // Slider-Positionen werden ABgeleitet (keine eigene State, keine Follow-Effekte):
  // WICHTIG — bits-ui snappt Off-Grid-Werte beim Setzen und feuert dabei
  // onValueChange (Snap-Write-Back). Das würde die Drafts bei Einheitenwechsel
  // oder Draft-Updates verändern (z. B. 96 % -> 15,36 P off-grid -> Snap 15,5 ->
  // Draft 96,875 -> Preview-Neulauf). Darum: einseitig als `value` übergeben,
  // ausschließlich on-grid Werte (Vielfache von SLIDER_STEP).
  const SLIDER_STEP = 0.5;

  // ---------- Einheit der Schwellen (Tab über den Slidern) ----------
  // Sitzungspräferenz (wie im früheren grade-threshold-fields). Die Drafts bleiben
  // intern IMMER Prozent (DB-Spalten grade1_from/grade6_upto) — die Umrechnung ist
  // reine Eingabe-Darstellung, keine Semantik-Änderung. „Punkte“ ist nur verfügbar,
  // wenn Aufgaben mit Maxima vorliegen (Nenner = tasksMaxSum, Summe der Maxima).
  let unitMode = $state<ThresholdUnitMode>(getThresholdUnitMode());
  const pointsAvailable = $derived(isPointsModeAvailable(tasksMaxSum));
  const activeMode = $derived(pointsAvailable ? unitMode : "percent");
  const unitLabel = $derived(activeMode === "points" ? "P" : "%");

  /** Percent -> Anzeigewert in der aktiven Einheit. */
  function toDisplay(percent: number): number {
    return activeMode === "points" ? percentToPoints(percent, tasksMaxSum) : percent;
  }
  /** Anzeigewert (aktive Einheit) -> Percent für die Drafts; im Punkt-Modus auf
   *  4 Nachkommastellen gerundet, damit Punkt↔Prozent-Roundtrips nicht driften.
   *  null bei ungültigem Nenner. */
  function toPercent(value: number): number | null {
    if (activeMode !== "points") return value;
    const percent = pointsToPercent(value, tasksMaxSum);
    return percent === null ? null : Math.round(percent * 10000) / 10000;
  }

  function setUnitMode(mode: ThresholdUnitMode) {
    unitMode = mode;
    setThresholdUnitMode(mode);
  }

  // ---------- Preview-Zustand ----------

  let preview = $state<ExamThresholdPreview | null>(null);
  /** Die Drafts, aus denen die aktuelle Preview entstand (für eingefrorene Darstellung). */
  let previewDrafts = $state<{ g1: number | null; g6: number | null } | null>(null);
  let previewError = $state<string | null>(null);
  let previewLoading = $state(false);
  let applyBusy = $state(false);
  let previewSeq = 0;
  let debounceTimer: ReturnType<typeof setTimeout> | undefined;
  let lastInitKey = "";

  // Schema-Defaults der Anker („Beste Note ab“ / „Schlechteste Note bis“, best first).
  const defaults = $derived(schemeGradeBoundaries(scheme));
  const default1 = $derived(defaults[0]);
  const default6 = $derived(defaults[1]);

  // Slider-Werte: in der aktiven Einheit, auf das Step-Raster gesnappt (on-grid,
  // siehe Kommentar zu SLIDER_STEP oben). Letzter Step <= sliderMax.
  const sliderMax = $derived(activeMode === "points" ? tasksMaxSum : 100);
  const sliderMaxStep = $derived(Math.floor(sliderMax / SLIDER_STEP + 1e-9) * SLIDER_STEP);
  function snapSlider(v: number): number {
    return Math.min(sliderMaxStep, Math.max(0, Math.round(v / SLIDER_STEP) * SLIDER_STEP));
  }
  const sliderValue1 = $derived(snapSlider(toDisplay(grade1Draft ?? default1)));
  const sliderValue6 = $derived(snapSlider(toDisplay(grade6Draft ?? default6)));
  // Effektive Draft-Anker (null/nicht-endlich fallen auf den Schema-Default zurück).
  const effectiveDrafts = $derived(effectiveGradeThresholds(scheme, grade1Draft, grade6Draft));
  // Persistierte effektive Anker (kompakte Zeile im zugeklappten Zustand).
  const effectivePersisted = $derived(
    effectiveGradeThresholds(scheme, exam.grade1_from, exam.grade6_upto),
  );

  const kind = $derived(scheme.kind);

  function isRangeValid(v: number | null): boolean {
    return v === null || (Number.isFinite(v) && v >= 0 && v <= 100);
  }
  const draftsRangeValid = $derived(isRangeValid(grade1Draft) && isRangeValid(grade6Draft));
  // Vollständige Draft-Validierung wie im Backend: Bereich + Best-Anker > Worst-Anker.
  const draftsValid = $derived(draftsRangeValid && effectiveDrafts[0] > effectiveDrafts[1]);
  const draftsError = $derived.by((): string | null => {
    if (!draftsRangeValid) return "Schwellen müssen zwischen 0 und 100 Prozent liegen.";
    if (!draftsValid) return "„Beste Note ab“ muss größer sein als „Schlechteste Note bis“.";
    return null;
  });

  const applyDisabled = $derived(applyBusy || fieldInvalid1 || fieldInvalid6 || !draftsValid);

  /** Draft -> Feldtext in der aktiven Einheit (null = leer, Platzhalter zeigt den
   *  Schema-Default in der aktiven Einheit). */
  function draftToText(v: number | null): string {
    return v === null || !Number.isFinite(v) ? "" : formatNumDe(toDisplay(v), 4);
  }

  /** Setzt beide Drafts inklusive Feldtext und Invalid-Flags (programmatic). */
  function setDrafts(g1: number | null, g6: number | null) {
    grade1Draft = g1;
    grade6Draft = g6;
    text1 = draftToText(g1);
    text6 = draftToText(g6);
    fieldInvalid1 = false;
    fieldInvalid6 = false;
  }

  // Einheiten- oder Nenner-Wechsel: beide Feldtexte aus den Drafts neu anzeigen
  // (umgerechnet in die andere Einheit). Die Drafts selbst bleiben unverändert
  // (intern immer Prozent) — ein Einheitenwechsel löst daher KEINEN Preview-Neulauf aus.
  $effect(() => {
    void activeMode;
    void tasksMaxSum;
    untrack(() => {
      text1 = draftToText(grade1Draft);
      text6 = draftToText(grade6Draft);
      fieldInvalid1 = false;
      fieldInvalid6 = false;
    });
  });

  // Beim Öffnen (und nach einem Persistieren, dessen Anker sich geändert haben)
  // Drafts aus den PERSISTIERTEN Werten des Exam rebasen — nicht aus den
  // Schema-Defaults. Der Schlüssel nur über exam.id + Anker-Werte, damit ein
  // Reload ohne Anker-Änderung (z. B. Punkte-Erfassung) die Drafts NICHT verwirft.
  $effect(() => {
    const isOpen = open;
    const key = `${exam.id}|${exam.grade1_from}|${exam.grade6_upto}`;
    if (!isOpen) {
      lastInitKey = "";
      return;
    }
    if (key !== lastInitKey) {
      lastInitKey = key;
      setDrafts(exam.grade1_from, exam.grade6_upto);
      previewError = null;
    }
  });

  // ---------- Feld-Eingabe ----------

  /**
   * Parst ein Feld in der aktiven Einheit (Prozent oder Punkte): „valid“ aktualisiert
   * den Draft (intern Immer Prozent; LEER = null = Schema-Default), „invalid“
   * (Zwischenzustände wie „9,“) invalidiert nur den Button — Draft und
   * Preview-Cache-Daten bleiben unverändert.
   */
  function parseField(raw: string): { status: "valid" | "invalid"; value: number | null } {
    const text = raw.trim();
    if (text === "") return { status: "valid", value: null };
    if (/[.,]$/.test(text)) return { status: "invalid", value: null };
    const n = Number(text.replace(",", "."));
    if (!Number.isFinite(n)) return { status: "invalid", value: null };
    const percent = toPercent(n);
    if (percent === null || percent < 0 || percent > 100) return { status: "invalid", value: null };
    return { status: "valid", value: percent };
  }

  function onFieldInput(which: 1 | 6, raw: string) {
    const r = parseField(raw);
    if (which === 1) {
      text1 = raw;
      fieldInvalid1 = r.status === "invalid";
    } else {
      text6 = raw;
      fieldInvalid6 = r.status === "invalid";
    }
    if (r.status === "valid") {
      if (which === 1) grade1Draft = r.value;
      else grade6Draft = r.value;
    }
  }

  /** Slider-Wert (aktive Einheit) -> Draft (Prozent) + Feldtext in der aktiven Einheit.
   *  Echo-Guard: Events, die dem aktuellen Anzeigewert entsprechen, sind No-ops
   *  (programmatische Updates) und verändern keine Drafts. */
  function onSliderChange(which: 1 | 6, v: number) {
    const current = toDisplay(which === 1 ? (grade1Draft ?? default1) : (grade6Draft ?? default6));
    if (Math.abs(v - current) < 1e-9) return;
    const percent = toPercent(v);
    if (percent === null) return;
    if (which === 1) {
      grade1Draft = percent;
      text1 = draftToText(percent);
      fieldInvalid1 = false;
    } else {
      grade6Draft = percent;
      text6 = draftToText(percent);
      fieldInvalid6 = false;
    }
  }

  // ---------- Debounced Live-Preview mit Race-Schutz ----------

  $effect(() => {
    // Dependencies: Drafts, Öffnungszustand, Exam-Identität.
    const g1 = grade1Draft;
    const g6 = grade6Draft;
    const isOpen = open;
    const examId = exam.id;
    const inputMode = exam.input_mode;
    const valid = draftsValid;
    // Jeder Draft-Wechsel invalidiert sofort jede laufende Anfrage (Race-Schutz);
    // der Cleanup invalidiert zusätzlich beim Destroy der Komponente.
    const seq = ++previewSeq;
    if (debounceTimer !== undefined) clearTimeout(debounceTimer);
    if (!isOpen || inputMode !== "points" || !valid) {
      previewLoading = false;
      previewError = null;
      return () => {
        previewSeq++;
      };
    }
    previewLoading = true;
    debounceTimer = setTimeout(() => {
      previewExamThresholds(examId, g1, g6)
        .then((result) => {
          if (seq !== previewSeq) return; // veraltete Antwort verwerfen
          preview = result;
          previewDrafts = { g1, g6 };
          previewError = null;
          previewLoading = false;
          updatePreviewRows(result, g1, g6);
        })
        .catch((e) => {
          if (seq !== previewSeq) return;
          // Backend-Fehler (z. B. ungültige Anker-Kombination) dezent inline,
          // KEIN Toast pro Slider-Tick.
          previewError = errorMessage(e);
          previewLoading = false;
        });
    }, PREVIEW_DEBOUNCE_MS);
    return () => {
      if (debounceTimer !== undefined) clearTimeout(debounceTimer);
      previewSeq++;
    };
  });

  /** Speist die projizierte Schwellentabelle des Panels aus der Vorschau.
   *  Ohne Datenbasis (mitgeschrieben = 0) bleiben die persistierten Zähler als
   *  Fallback, die Schwellen sind trotzdem live. */
  function updatePreviewRows(result: ExamThresholdPreview, g1: number | null, g6: number | null) {
    const counts =
      result.mitgeschrieben > 0
        ? result.distribution_projected.map((c) => ({ grade: c.value, count: c.count }))
        : currentCounts;
    previewRows = buildGradeKeyRows(scheme, g1, g6, tasksMaxSum, counts);
  }

  // ---------- Preview-Darstellung ----------

  const hasPreviewData = $derived(
    preview !== null && preview.mitgeschrieben > 0 && preview.distribution_projected.length > 0,
  );
  const noDataHint = $derived(open && preview !== null && preview.mitgeschrieben === 0);

  // Achse und Ghost-Dots folgen den Drafts DER LETZTEN Preview (eingefroren, solange
  // die aktuellen Drafts ungültig sind oder eine neue Anfrage läuft).
  const previewAxis = $derived.by(() => {
    if (!preview || !previewDrafts || !hasPreviewData) return null;
    const counts = preview.distribution_projected.map((c) => ({
      grade: c.value,
      count: c.count,
    }));
    return distributionAxis(
      scheme,
      effectiveThresholds(scheme, previewDrafts.g1, previewDrafts.g6),
      counts,
      appSettings.passFallbackPercent,
    );
  });
  const ghostCounts = $derived(
    preview && hasPreviewData
      ? preview.distribution_current.map((c) => ({ grade: c.value, count: c.count }))
      : null,
  );

  /** Kompakte Spiegel-Darstellung „Wert (Zähler) · …“ aus dem DTO. */
  function formatDistribution(counts: readonly { value: number; count: number }[]): string {
    if (counts.length === 0) return "–";
    return counts.map((c) => `${formatSchemeValue(kind, c.value)} (${c.count})`).join(" · ");
  }

  // Schnitt-Delta: Richtung nach Schema-Kind (grade: kleiner = besser,
  // points: größer = besser); Farbe über die bestehende Score-Farb-Rampe.
  const averageDelta = $derived.by((): { text: string; class: string } | null => {
    if (!preview || preview.average_current === null || preview.average_projected === null)
      return null;
    const delta = preview.average_projected - preview.average_current;
    if (Math.abs(delta) < 1e-9) return { text: "±0", class: "text-muted-foreground" };
    const improved = kind === "points" ? delta > 0 : delta < 0;
    const level = improved
      ? SCORE_COLOR_LEVELS[0]
      : SCORE_COLOR_LEVELS[SCORE_COLOR_LEVELS.length - 1];
    const sign = delta > 0 ? "+" : "";
    return {
      text: `${sign}${formatNumDe(delta, 2)}`,
      class: cn("rounded-full px-1.5 py-0.5 text-[10px] font-medium", level.textClasses),
    };
  });

  // ---------- Aktionen ----------

  async function apply() {
    if (applyDisabled) return;
    applyBusy = true;
    try {
      const updated = await onApply(grade1Draft, grade6Draft);
      if (updated) {
        // Rebase auf die persistierten Werte (der Init-Effect fängt die
        // Anker-Änderung zusätzlich ab); bei Fehler (null) bleiben die Drafts.
        setDrafts(updated.grade1_from, updated.grade6_upto);
      }
    } finally {
      applyBusy = false;
    }
  }

  /** „Zurücksetzen“: Drafts auf die PERSISTIERTE Ausgangslage zurücksetzen —
   *  verwirft alle Änderungen, ohne zu speichern und ohne zu schließen (wie
   *  „Abbrechen“, nur bleibt der Adjuster offen). Der Schema-Default ist weiterhin
   *  über leere Felder (null) erreichbar. */
  function resetDrafts() {
    setDrafts(exam.grade1_from, exam.grade6_upto);
    // Stale Preview verwerfen: ohne Draft-Änderung feuert der Preview-Effect nicht
    // erneut, die Tabelle zeigt bis dahin die persistierten Zeilen (`rows`).
    previewRows = null;
    previewError = null;
  }

  function cancel() {
    // Drafts aus den persistierten Werten herstellen und den Adjuster schließen.
    setDrafts(exam.grade1_from, exam.grade6_upto);
    previewRows = null;
    previewError = null;
    open = false;
  }
</script>

{#if !open}
  <!-- Zugeklappt: kompakte Zeile mit den persistierten effektiven Ankern (aktive Einheit). -->
  <div class="flex items-center justify-between gap-2">
    <p class="text-xs text-muted-foreground">
      Beste Note ab {formatNumDe(toDisplay(effectivePersisted[0]), 4)} {unitLabel} ·
      Schlechteste Note bis {formatNumDe(toDisplay(effectivePersisted[1]), 4)} {unitLabel}
    </p>
    <Button size="sm" variant="outline" onclick={() => (open = true)}>Anpassen</Button>
  </div>
{:else}
  <div class="flex flex-col gap-3">
    <!-- Einheit der Schwellen (Tab über den Slidern): Prozent oder absolute Punkte.
         „Punkte“ nur verfügbar, wenn Aufgaben mit Maxima erfasst sind (Nenner > 0);
         die Umrechnung läuft über die Summe der Aufgaben-Maxima (tasksMaxSum). -->
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs text-muted-foreground">Einheit der Schwellen</span>
      <ToggleGroup
        type="single"
        value={activeMode}
        onValueChange={(v) => {
          if (v === "percent" || v === "points") setUnitMode(v);
        }}
        aria-label="Einheit der Schwellen"
      >
        <ToggleGroupItem value="percent" size="sm">Prozent</ToggleGroupItem>
        <ToggleGroupItem
          value="points"
          size="sm"
          disabled={!pointsAvailable}
          title={pointsAvailable
            ? "Grenzen in absoluten Punkten eingeben (Umrechnung über die Summe der Aufgaben-Maxima)"
            : "Punkte-Modus nicht verfügbar: noch keine Aufgaben mit Maxima angelegt"}
        >
          Punkte
        </ToggleGroupItem>
      </ToggleGroup>
    </div>

    <!-- Anker 1: „Beste Note ab“ -->
    <div class="flex flex-col gap-1.5">
      <div class="flex items-baseline justify-between gap-2">
        <Label for="adjuster-grade1" class="text-xs text-muted-foreground">Beste Note ab</Label>
        <span class="text-[11px] text-muted-foreground tabular-nums">
          Schema-Default {formatNumDe(toDisplay(default1), 4)} {unitLabel}
        </span>
      </div>
      <div class="flex items-center gap-2">
        <Slider
          value={sliderValue1}
          onValueChange={(v) => onSliderChange(1, v)}
          min={0}
          max={sliderMax}
          step={SLIDER_STEP}
          class="flex-1"
          thumbLabel={`Beste Note ab (${activeMode === "points" ? "Punkten" : "Prozent"})`}
          aria-label={`Beste Note ab (${activeMode === "points" ? "Punkten" : "Prozent"})`}
        />
        <Input
          id="adjuster-grade1"
          type="text"
          inputmode="decimal"
          bind:value={text1}
          oninput={(e) => onFieldInput(1, e.currentTarget.value)}
          placeholder={formatNumDe(toDisplay(default1), 4)}
          aria-invalid={fieldInvalid1 || undefined}
          aria-label={`Beste Note ab in ${activeMode === "points" ? "Punkten" : "Prozent"}`}
          class="h-8 w-20 text-right tabular-nums"
        />
        <span class="text-xs text-muted-foreground">{unitLabel}</span>
      </div>
    </div>

    <!-- Anker 2: „Schlechteste Note bis“ -->
    <div class="flex flex-col gap-1.5">
      <div class="flex items-baseline justify-between gap-2">
        <Label for="adjuster-grade6" class="text-xs text-muted-foreground">
          Schlechteste Note bis
        </Label>
        <span class="text-[11px] text-muted-foreground tabular-nums">
          Schema-Default {formatNumDe(toDisplay(default6), 4)} {unitLabel}
        </span>
      </div>
      <div class="flex items-center gap-2">
        <Slider
          value={sliderValue6}
          onValueChange={(v) => onSliderChange(6, v)}
          min={0}
          max={sliderMax}
          step={SLIDER_STEP}
          class="flex-1"
          thumbLabel={`Schlechteste Note bis (${activeMode === "points" ? "Punkten" : "Prozent"})`}
          aria-label={`Schlechteste Note bis (${activeMode === "points" ? "Punkten" : "Prozent"})`}
        />
        <Input
          id="adjuster-grade6"
          type="text"
          inputmode="decimal"
          bind:value={text6}
          oninput={(e) => onFieldInput(6, e.currentTarget.value)}
          placeholder={formatNumDe(toDisplay(default6), 4)}
          aria-invalid={fieldInvalid6 || undefined}
          aria-label={`Schlechteste Note bis in ${activeMode === "points" ? "Punkten" : "Prozent"}`}
          class="h-8 w-20 text-right tabular-nums"
        />
        <span class="text-xs text-muted-foreground">{unitLabel}</span>
      </div>
    </div>

    <!-- Dezente Inline-Meldungen (kein Toast pro Slider-Tick). -->
    {#if draftsError}
      <p role="alert" class="text-xs text-destructive">{draftsError}</p>
    {/if}
    {#if previewError}
      <p role="alert" class="text-xs text-destructive">{previewError}</p>
    {/if}
    {#if noDataHint}
      <p class="text-xs text-muted-foreground">
        Noch keine Punkte erfasst — Vorschau ab Punktstarterfassung
      </p>
    {/if}

    <!-- Live-Preview: Dot-Plot mit Ghost-Layer (alt = Ghost, neu = voll),
         Schnitt-Zeile und kompakter Spiegel alt/neu. Fester Platzhalter gegen
         Layout-Sprung während des Ladens. -->
    <div class="flex min-h-28 flex-col gap-2">
      {#if previewLoading && !hasPreviewData}
        <Skeleton class="h-24 w-full" />
        <Skeleton class="h-4 w-2/3" />
      {:else if hasPreviewData && previewAxis && preview}
        <GradeDistributionDotPlot
          axis={previewAxis}
          gradeAverage={preview.average_projected}
          {ghostCounts}
        />
        <div class="flex flex-wrap items-baseline gap-x-2 gap-y-1 text-xs">
          <span class="text-muted-foreground">Ø alt → Ø neu</span>
          <span class="tabular-nums">{formatSchemeValue(kind, preview.average_current)}</span>
          <span class="text-muted-foreground">→</span>
          <span class="font-medium tabular-nums">
            {formatSchemeValue(kind, preview.average_projected)}
          </span>
          {#if averageDelta}
            <span class={averageDelta.class}>{averageDelta.text}</span>
          {/if}
        </div>
        <div class="flex flex-col gap-0.5 text-[11px] text-muted-foreground">
          <span>Alt: {formatDistribution(preview.distribution_current)}</span>
          <span>Neu: {formatDistribution(preview.distribution_projected)}</span>
        </div>
      {/if}
    </div>

    <!-- Aktionszeile -->
    <div class="flex flex-wrap items-center gap-2">
      <Button size="sm" onclick={() => void apply()} disabled={applyDisabled}>
        {applyBusy ? "Speichert…" : "Übernehmen"}
      </Button>
      <Button
        size="sm"
        variant="outline"
        onclick={resetDrafts}
        disabled={applyBusy}
        title="Drafts auf die gespeicherten Werte zurücksetzen (Schema-Default über leere Felder)"
      >
        Zurücksetzen
      </Button>
      <Button size="sm" variant="ghost" onclick={cancel} disabled={applyBusy}>Abbrechen</Button>
    </div>
  </div>
{/if}
