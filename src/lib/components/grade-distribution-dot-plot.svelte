<script lang="ts">
  import type { SchemeKind } from "$lib/ipc";

  interface Bucket {
    grade: number;
    label: string;
    count: number;
  }

  let {
    buckets,
    gradeAverage,
    passGrade,
    schemeKind = "grade",
  }: {
    /** Zähler je Notenstufe — dieselbe Datenquelle wie die Balkenansicht (gradeBuckets der Route). */
    buckets: Bucket[];
    /** Notendurchschnitt aus getExamStatistics (grade_average); null ohne erfasste Note. */
    gradeAverage: number | null;
    /** Bestehensgrenze des aktiven Schemas (Schema-Wert bei 40 %) — identisch zur Bestehensquote-Karte. */
    passGrade: number | null;
    schemeKind?: SchemeKind;
  } = $props();

  // Feste X-Achse: Notenstufen 1,0 bis 6,0 in 0,25-Schritten.
  const MIN = 1;
  const MAX = 6;
  const STEP = 0.25;
  const steps = $derived(
    Array.from({ length: Math.round((MAX - MIN) / STEP) + 1 }, (_, i) => MIN + i * STEP),
  );
  // Zählung je Stufe aus den bestehenden Buckets (identische Zuordnung wie die Balkenansicht).
  const counts = $derived(
    steps.map((s) => buckets.find((b) => Math.abs(b.grade - s) < 1e-9)?.count ?? 0),
  );
  const maxCount = $derived(Math.max(1, ...counts));
  const hasGrades = $derived(counts.some((c) => c > 0));

  // Geometrie in ViewBox-Einheiten; die Breite skaliert responsiv über class="w-full".
  const W = 720;
  const H = 240;
  const padL = 10;
  const padR = 10;
  const padT = 26;
  const padB = 26;
  const plotW = W - padL - padR;
  const plotH = H - padT - padB;
  const x = (g: number) => padL + ((g - MIN) / (MAX - MIN)) * plotW;

  // Dot-Radius und vertikaler Abstand: die maximale Stapelhöhe skaliert auf die höchste Anzahl.
  const dotR = $derived(maxCount > 24 ? 3 : 4);
  const spacing = $derived(
    maxCount > 1 ? Math.min(dotR * 2 + 3, (plotH - 2 * dotR) / (maxCount - 1)) : dotR * 2 + 3,
  );
  /** Y-Position des i-ten Dots einer Stufe (i = 0 unten). */
  const yFor = (i: number) => padT + plotH - dotR - i * spacing;

  /** Achsenlabel mit Komma: 1,0 / 1,25 / 1,5 … */
  function fmtStep(s: number): string {
    return s.toFixed(2).replace(".", ",").replace(/0$/, "");
  }

  /** Ø-Label mit zwei Dezimalstellen und Komma (z. B. „Ø 3,17“). */
  function fmtAvg(n: number): string {
    return `Ø ${n.toLocaleString("de-DE", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  }

  // „Nicht bestanden“: Notenstufen, die an der Bestehensgrenze nicht bestehen
  // (grade: oberhalb der Grenze; points: unterhalb — identisch zu is_passing/pass_rate).
  const isFailing = (s: number) =>
    passGrade === null
      ? false
      : schemeKind === "points"
        ? s < passGrade - 1e-9
        : s > passGrade + 1e-9;
  const failSteps = $derived(steps.filter(isFailing));
  const halfSlot = $derived(plotW / (steps.length - 1) / 2);
  const failRect = $derived(
    failSteps.length === 0
      ? null
      : {
          x: x(failSteps[0]) - halfSlot,
          width: x(MAX) + halfSlot - (x(failSteps[0]) - halfSlot),
        },
  );

  // Mittelwertlinie (Position auf den Achsenbereich 1,0..6,0 begrenzt).
  const avgX = $derived(
    gradeAverage === null ? null : x(Math.min(MAX, Math.max(MIN, gradeAverage))),
  );
  // Label-Anker: rechts der Mitte „end“, damit das Label nicht über die Dots läuft.
  const avgAnchor = $derived(avgX !== null && avgX > x((MIN + MAX) / 2) ? "end" : "start");

  // Achsenbeschriftung je halber Note (Zwischenlabels reduziert; 1,0 und 6,0 immer sichtbar).
  const labeledSteps = $derived(steps.filter((s) => Math.abs((s - MIN) / 0.5 - Math.round((s - MIN) / 0.5)) < 1e-9));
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

  <!-- dezente vertikale Hilfslinien je halber Note -->
  {#each labeledSteps as s}
    <line x1={x(s)} y1={padT} x2={x(s)} y2={padT + plotH} stroke-width="1" class="stroke-muted-foreground/20" />
  {/each}

  <!-- X-Achse mit Notenstufen-Labels -->
  <line x1={padL} y1={padT + plotH} x2={W - padR} y2={padT + plotH} stroke-width="1" class="stroke-muted-foreground/60" />
  {#each labeledSteps as s}
    <text x={x(s)} y={padT + plotH + 15} text-anchor="middle" font-size="10" class="fill-muted-foreground tabular-nums">
      {fmtStep(s)}
    </text>
  {/each}

  <!-- Dots: pro Notenstufe ein Dot je Schüler, vertikal gestapelt -->
  {#each steps as s, si}
    {#each Array.from({ length: counts[si] }) as _, i}
      <circle cx={x(s)} cy={yFor(i)} r={dotR} class="fill-primary" />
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

  <!-- Leerer Zustand: Achse bleibt vollständig 1,0 bis 6,0, dezentrer Hinweis -->
  {#if !hasGrades}
    <text x={W / 2} y={padT + plotH / 2} text-anchor="middle" font-size="12" class="fill-muted-foreground">
      Noch keine Noten berechnet.
    </text>
  {/if}
</svg>
