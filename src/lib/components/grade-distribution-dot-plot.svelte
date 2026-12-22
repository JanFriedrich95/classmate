<script lang="ts">
  import { axisFraction, type DistributionAxis } from "$lib/grade-distribution.js";

  let {
    axis,
    gradeAverage,
    ghostCounts = null,
  }: {
    /**
     * X-Achse des Notenspiegels, aus dem aktiven Schema abgeleitet (distributionAxis:
     * min/max/step/kind, Reihenfolge „beste zuerst“, Zählung je Stufe, failing-Flags,
     * Achsenbeschriftung). Keine Hartkodierung von 1..6/0,25.
     */
    axis: DistributionAxis;
    /** Notendurchschnitt (KPI aus den vorhandenen Noten); null ohne erfasste Note. */
    gradeAverage: number | null;
    /**
     * Optionale Zähler der ALTEN Werte als halbtransparente Ghost-Dots (Vorschau-Modus
     * des Notenschlüssel-Adjusters: volle Dots = projiziert, Ghost-Dots = aktuell).
     * Ohne diese Prop verhält sich die Komponente exakt wie bisher (Notenspiegel).
     */
    ghostCounts?: readonly { grade: number; count: number }[] | null;
  } = $props();

  // Stufen und Zählung kommen komplett aus der Achse (beste Stufe zuerst, Index 0 links).
  const steps = $derived(axis.steps);
  const counts = $derived(steps.map((s) => s.count));
  // Ghost-Zähler auf die Achsenstufen abgebildet (Wert-Match mit Epsilon).
  const ghostPerStep = $derived.by(() => {
    if (!ghostCounts) return null;
    return steps.map((s) => {
      const match = ghostCounts.find((c) => Math.abs(c.grade - s.value) < 1e-9);
      return match?.count ?? 0;
    });
  });
  const maxCount = $derived(Math.max(1, ...counts, ...(ghostPerStep ?? [])));
  const hasGrades = $derived(
    counts.some((c) => c > 0) || (ghostPerStep?.some((c) => c > 0) ?? false),
  );

  // Geometrie in ViewBox-Einheiten; die Breite skaliert responsiv über class="w-full".
  const W = 720;
  const H = 240;
  const padL = 10;
  const padR = 10;
  const padT = 26;
  const padB = 26;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;
  /** X-Position eines Schema-Werts: Anteil 0..1 (beste Stufe links) auf die Plotbreite. */
  const x = (v: number) => padL + axisFraction(axis, v) * plotW;

  // Dot-Radius und vertikaler Abstand: die maximale Stapelhöhe skaliert auf die höchste Anzahl.
  const dotR = $derived(maxCount > 24 ? 3 : 4);
  const spacing = $derived(
    maxCount > 1 ? Math.min(dotR * 2 + 3, (plotH - 2 * dotR) / (maxCount - 1)) : dotR * 2 + 3,
  );
  /** Y-Position des i-ten Dots einer Stufe (i = 0 unten). */
  const yFor = (i: number) => padT + plotH - dotR - i * spacing;

  /** Ø-Label mit zwei Dezimalstellen und Komma (z. B. „Ø 3,17“). */
  function fmtAvg(n: number): string {
    return `Ø ${n.toLocaleString("de-DE", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  }

  // „Nicht bestanden“: alle failing-Stufen liegen als zusammenhängender Block an einem
  // Achsenende (beste zuerst sortiert) — Rechteck von der ersten failing-Stufe bis zum Ende.
  const failSteps = $derived(steps.filter((s) => s.failing));
  const halfSlot = $derived(plotW / Math.max(1, steps.length - 1) / 2);
  const failRect = $derived(
    failSteps.length === 0
      ? null
      : {
          x: x(failSteps[0].value) - halfSlot,
          width: x(steps[steps.length - 1].value) + halfSlot - (x(failSteps[0].value) - halfSlot),
        },
  );

  // Mittelwertlinie (Position über axisFraction auf den Achsenbereich begrenzt).
  const avgX = $derived(gradeAverage === null ? null : x(gradeAverage));
  // Label-Anker: rechts der Mitte „end“, damit das Label nicht über die Dots läuft.
  const avgAnchor = $derived(avgX !== null && avgX > x((axis.min + axis.max) / 2) ? "end" : "start");

  // Achsenbeschriftung: die Achse liefert pro Stufe das labeled-Flag (erste/letzte immer).
  const labeledSteps = $derived(steps.filter((s) => s.labeled));
</script>

<svg viewBox="0 0 {W} {H}" class="h-auto w-full" role="img" aria-label="Notenspiegel als Dot-Plot">
  <title>Notenspiegel als Dot-Plot</title>

  <!-- schattierter Bereich „nicht bestanden“ -->
  {#if failRect}
    <rect x={failRect.x} y={padT} width={failRect.width} height={plotH} class="fill-primary/10" />
    <text
      x={failRect.x + failRect.width / 2}
      y={padT + plotH - 6}
      text-anchor="middle"
      font-size="10"
      class="fill-muted-foreground"
    >nicht bestanden</text>
  {/if}

  <!-- dezente vertikale Hilfslinien an den beschrifteten Stufen -->
  {#each labeledSteps as s}
    <line x1={x(s.value)} y1={padT} x2={x(s.value)} y2={padT + plotH} stroke-width="1" class="stroke-muted-foreground/20" />
  {/each}

  <!-- X-Achse mit Stufen-Labels aus dem Schema -->
  <line x1={padL} y1={padT + plotH} x2={W - padR} y2={padT + plotH} stroke-width="1" class="stroke-muted-foreground/60" />
  {#each labeledSteps as s}
    <text x={x(s.value)} y={padT + plotH + 15} text-anchor="middle" font-size="10" class="fill-muted-foreground tabular-nums">
      {s.label}
    </text>
  {/each}

  <!-- Ghost-Dots (Vorschau-Modus): die ALTEN Werte halbtransparent, UNTER den vollen
       Dots — wo alt und neu übereinstimmen, verdecken die vollen Dots den Ghost. -->
  {#if ghostPerStep}
    {#each steps as s, si (s.value)}
      {#each Array.from({ length: ghostPerStep[si] }) as _, i}
        <circle cx={x(s.value)} cy={yFor(i)} r={dotR} class="fill-muted-foreground/40" />
      {/each}
    {/each}
  {/if}

  <!-- Dots: pro Notenstufe ein Dot je Schüler, vertikal gestapelt -->
  {#each steps as s, si (s.value)}
    {#each Array.from({ length: counts[si] }) as _, i}
      <circle cx={x(s.value)} cy={yFor(i)} r={dotR} class="fill-primary" />
    {/each}
  {/each}

  <!-- Mittelwertlinie mit Label oberhalb der Diagrammfläche -->
  {#if avgX !== null && gradeAverage !== null}
    <line
      x1={avgX}
      y1={padT}
      x2={avgX}
      y2={padT + plotH}
      stroke-width="1.5"
      stroke-dasharray="5 4"
      class="stroke-primary"
    />
    <text
      x={avgAnchor === "end" ? avgX - 6 : avgX + 6}
      y={padT - 9}
      text-anchor={avgAnchor}
      font-size="11"
      class="fill-primary font-medium tabular-nums"
    >{fmtAvg(gradeAverage)}</text>
  {/if}

  <!-- Leerer Zustand: Achse bleibt vollständig schema-breit, dezenter Hinweis -->
  {#if !hasGrades}
    <text x={W / 2} y={padT + plotH / 2} text-anchor="middle" font-size="12" class="fill-muted-foreground">
      Noch keine Noten berechnet.
    </text>
  {/if}
</svg>
