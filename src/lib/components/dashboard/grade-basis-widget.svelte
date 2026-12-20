<script lang="ts">
  import type { DashboardClass, ExamKind, GradeBasis } from "$lib/ipc";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { classesState } from "$lib/classes-state.svelte.js";

  /**
   * Kompakte sekundäre Darstellung der Notenbasis je Klasse als horizontaler
   * Zusammensetzungs-Balken im Zeitfenster des Halbjahres: ein Segment je
   * Leistungsart (Stammdaten exam_kinds, Reihenfolge der Liste), Breite proportional
   * zum Anteil an der Gesamtnotenzahl der Klasse. Keine eigene Sektionskarte mehr:
   * ein schlichter Streifen unterhalb der Klassenliste. Der Klassenname ist ein Link
   * zur Klassendetailseite. Rendert NULL, wenn keine Klasse irgendeine Note im Fenster
   * hat. Über das Anpassen-Menü (Key „grade-basis") weiterhin ein-/ausblendbar.
   */
  let {
    basis,
    classes,
    examKinds,
    label,
    loading = false,
  }: {
    basis: GradeBasis[];
    /** Klassenliste nur für die Namensauflösung (gleiche Reihenfolge wie basis). */
    classes: DashboardClass[];
    /** Stammdaten-Leistungsarten (listExamKinds, sortiert nach sort_order) für Reihenfolge/Label. */
    examKinds: ExamKind[];
    /** „Halbjahr 1“/„Halbjahr 2“ aus today abgeleitet, null = gesamter Bestand. */
    label: string | null;
    loading?: boolean;
  } = $props();

  /**
   * Segmentfarben: Palette bestehender Token, zyklisch je Leistungsart in
   * Stammdaten-Reihenfolge; erste Art ist der umschaltbare App-Akzent (--primary,
   * Default indigo — NICHT --accent, das ist im Light-Mode eine helle Hover-Fläche).
   * Ab der 7. Art dezentes Grau.
   */
  const KIND_PALETTE = [
    "bg-primary",
    "bg-amber-500 dark:bg-amber-400",
    "bg-emerald-500 dark:bg-emerald-400",
    "bg-sky-500 dark:bg-sky-400",
    "bg-violet-500 dark:bg-violet-400",
    "bg-rose-500 dark:bg-rose-400",
  ] as const;
  const KIND_FALLBACK = "bg-muted-foreground";

  /** Anzeige-Label für Legacy-Notentypen von Einzelnoten ohne Leistung (grade_type). */
  const GRADE_TYPE_LABELS: Record<string, string> = {
    muendlich: "Mündlich",
    heft: "Heft",
    sonstige: "Sonstige",
  };

  interface KindInfo {
    /** Rohwert aus der DB (exams.kind bzw. grades.grade_type), Kleinschreibung als Key. */
    key: string;
    label: string;
    className: string;
  }

  function kindLabel(name: string): string {
    const known = examKinds.find((k) => k.name.toLowerCase() === name.toLowerCase());
    return known?.name ?? GRADE_TYPE_LABELS[name] ?? name;
  }

  /**
   * Alle im Bestand vorkommenden Leistungsarten, in Stammdaten-Reihenfolge
   * (examKinds ist bereits nach sort_order sortiert; Unbekannte hinten, alphabetisch).
   * Jedem Eintrag wird hier einmalig seine Farbe zugewiesen — Legende und Balken
   * bleiben dadurch konsistent.
   */
  const kindInfos = $derived.by((): KindInfo[] => {
    const present = new Map<string, string>();
    for (const b of basis) {
      for (const k of b.kinds) present.set(k.name.toLowerCase(), k.name);
    }
    const names = [...present.values()].sort((a, b) => {
      const rank = (n: string) => {
        const i = examKinds.findIndex((k) => k.name.toLowerCase() === n.toLowerCase());
        return i === -1 ? examKinds.length : i;
      };
      const ra = rank(a);
      const rb = rank(b);
      return ra !== rb ? ra - rb : kindLabel(a).localeCompare(kindLabel(b));
    });
    return names.map((name, i) => ({
      key: name.toLowerCase(),
      label: kindLabel(name),
      className: i < KIND_PALETTE.length ? KIND_PALETTE[i] : KIND_FALLBACK,
    }));
  });

  interface RowSegment {
    /** Kleingeschriebener Leistungsart-Key (Lookup in kindInfos für Reihenfolge/Farbe). */
    key: string;
    label: string;
    count: number;
    /** Breite in Prozent am Balken (0-Segmente werden gar nicht erst erzeugt). */
    percent: number;
    className: string;
  }

  interface Row {
    class_id: number;
    name: string;
    /** Fachname der Klasse (Klassennamen sind nicht eindeutig, Migration 0024). */
    subjectName?: string;
    total: number;
    segments: RowSegment[];
    /** title-Tooltip mit absoluten Zahlen je Leistungsart. */
    tooltip: string;
    /** aria-label der Zeile: Zusammensetzung als Text. */
    ariaLabel: string;
  }

  const rows = $derived(
    basis.map((b): Row => {
      const total = b.kinds.reduce((sum, k) => sum + k.count, 0);
      const byKey = new Map(kindInfos.map((info) => [info.key, info]));
      const segments: RowSegment[] = b.kinds
        .filter((k) => k.count > 0)
        .map((k) => {
          const info = byKey.get(k.name.toLowerCase());
          return {
            key: k.name.toLowerCase(),
            label: info?.label ?? k.name,
            count: k.count,
            percent: total > 0 ? (k.count / total) * 100 : 0,
            className: info?.className ?? KIND_FALLBACK,
          };
        })
        // Gleiche Reihenfolge wie die Legende (Stammdaten-Reihenfolge).
        .sort(
          (a, b) =>
            kindInfos.findIndex((i) => i.key === a.key) -
            kindInfos.findIndex((i) => i.key === b.key),
        );
      const cls = classes.find((c) => c.class_id === b.class_id);
      const name = cls?.name ?? `Klasse ${b.class_id}`;
      // Fachname über die vorhandene subject_id auflösen (classesState ist auf dem
      // Dashboard geladen) — keine zusätzliche Abfrage pro Zeile.
      const subjectName = cls ? classesState.subjectById(cls.subject_id)?.name : undefined;
      return {
        class_id: b.class_id,
        name,
        subjectName,
        total,
        segments,
        tooltip: segments.map((s) => `${s.count} ${s.label}`).join(" · "),
        ariaLabel: `${name}${subjectName ? ` (${subjectName})` : ""}: ${segments.map((s) => `${s.count} ${s.label}`).join(", ")}`,
      };
    }),
  );

  /** Leerer Bestand ODER alle Klassen ohne jede Note im Fenster -> NULL. */
  const hidden = $derived(rows.length === 0 || rows.every((r) => r.total === 0));

  const windowLabel = $derived(label ?? "gesamten Bestand");
</script>

{#if loading}
  <Skeleton class="h-10" aria-label="Notenbasis lädt" />
{:else if !hidden}
  <div class="rounded-md border bg-background px-3 py-2" aria-label="Notenbasis je Klasse">
    <p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
      Notenbasis · {windowLabel}
    </p>
    {#if kindInfos.length > 0}
      <ul
        class="mb-1.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs lowercase text-muted-foreground"
      >
        {#each kindInfos as kind (kind.key)}
          <li class="flex items-center gap-1">
            <span class="size-2 shrink-0 rounded-full {kind.className}" aria-hidden="true"></span>
            {kind.label}
          </li>
        {/each}
      </ul>
    {/if}
    <ul class="flex flex-col gap-0.5">
      {#each rows as row (row.class_id)}
        <li class="flex items-center gap-2 rounded-sm px-1.5 py-0.5 text-xs" title={row.tooltip}>
          <a
            href={`/classes/${row.class_id}`}
            class="w-24 shrink-0 rounded-sm hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
            title={`${row.name}${row.subjectName ? ` · ${row.subjectName}` : ""} öffnen`}
          >
            <span class="block truncate font-medium">{row.name}</span>
            {#if row.subjectName}
              <span class="block truncate text-[10px] font-normal text-muted-foreground">{row.subjectName}</span>
            {/if}
          </a>
          {#if row.total > 0}
            <span
              class="flex h-2.5 min-w-0 flex-1 overflow-hidden rounded-full"
              role="img"
              aria-label={row.ariaLabel}
            >
              {#each row.segments as seg (seg.label)}
                <span class="h-full {seg.className}" style:width={`${seg.percent}%`}></span>
              {/each}
            </span>
            <!-- Fixe Breite, damit die Balken aller Zeilen exakt gleich lang sind. -->
            <span class="w-8 shrink-0 text-right text-muted-foreground tabular-nums">{row.total}</span>
          {:else}
            <span class="min-w-0 flex-1 text-muted-foreground">keine Noten</span>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}
