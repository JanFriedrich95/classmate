<script lang="ts">
  import type { DashboardClass, GradingScheme } from "$lib/ipc";
  import { formatGrade, schemeForClass } from "$lib/dashboard-utils.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { cn } from "$lib/utils.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import DashboardSection from "$lib/components/dashboard/dashboard-section.svelte";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";

  /**
   * Sektion „Meine Klassen“: kompakte tabellarische Liste statt Karten — Klasse mit Fach,
   * Schülerzahl, Klassendurchschnitt (Notenfarblogik dezent), Status (offene Noten) und
   * Navigationsindikator. Die gesamte Zeile ist über einen Stretched-Link auf die
   * bestehende Klassendetailansicht klickbar (ein Link pro Zeile, barrierefrei).
   */
  let {
    classes,
    schemes,
    incompleteByClass,
    loading = false,
  }: {
    classes: DashboardClass[];
    schemes: GradingScheme[];
    /** Unvollständige (vergangene) Leistungen gruppiert nach Klassen-ID. */
    incompleteByClass: Map<number, number>;
    loading?: boolean;
  } = $props();

  const studentTotal = $derived(classes.reduce((sum, c) => sum + c.student_count, 0));
  const countLabel = $derived(
    `${classes.length} ${classes.length === 1 ? "Klasse" : "Klassen"} · ${studentTotal} Schüler`,
  );

  /** Dezente Notenfarbe des Schnitts; null wenn Färbung deaktiviert oder kein Schnitt. */
  function averageColor(cls: DashboardClass): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(cls.class_average, schemeForClass(schemes, classes, cls.class_id));
  }
</script>

<section aria-labelledby="dashboard-klassen">
  <DashboardSection
    id="dashboard-klassen"
    title="Meine Klassen"
    link={{ label: "Alle Klassen", href: "/classes" }}
  >
    {#if loading}
      <Skeleton class="h-32 rounded-md" aria-label="Meine Klassen lädt" />
    {:else}
      <p class="mb-2 text-xs text-muted-foreground tabular-nums">{countLabel}</p>
      <div class="overflow-hidden rounded-md border bg-background">
        <table class="w-full border-collapse text-sm">
          <thead>
            <tr class="border-b text-left text-xs font-medium text-muted-foreground">
              <th scope="col" class="px-3 py-2">Klasse</th>
              <th scope="col" class="px-3 py-2 text-right">Schüler</th>
              <th scope="col" class="hidden px-3 py-2 text-right sm:table-cell">Ø Note</th>
              <th scope="col" class="px-3 py-2 text-right">Status</th>
              <th scope="col" class="w-8 px-2 py-2"><span class="sr-only">Öffnen</span></th>
            </tr>
          </thead>
          <tbody class="divide-y divide-border">
            {#each classes as cls (cls.class_id)}
              {@const subject = classesState.subjectById(cls.subject_id)}
              {@const scheme = schemeForClass(schemes, classes, cls.class_id)}
              {@const openCount = incompleteByClass.get(cls.class_id) ?? 0}
              <tr class="relative hover:bg-muted/50">
                <td class="max-w-0 px-3 py-2">
                  <a
                    href={`/classes/${cls.class_id}`}
                    class="after:absolute after:inset-0 after:rounded-sm after:content-[''] hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    title={`${cls.name} — Klassendetail öffnen (Schüler anlegen bei leerer Klasse)`}
                  >
                    <span class="block truncate font-medium">{cls.name}</span>
                    {#if subject}
                      <span class="block truncate text-xs font-normal text-muted-foreground">{subject.name}</span>
                    {/if}
                  </a>
                </td>
                <td class="px-3 py-2 text-right text-muted-foreground tabular-nums">{cls.student_count}</td>
                <td
                  class={cn(
                    "hidden px-3 py-2 text-right font-medium whitespace-nowrap tabular-nums sm:table-cell",
                    averageColor(cls),
                  )}
                >
                  {formatGrade(cls.class_average, scheme)}
                </td>
                <td class="px-3 py-2 text-right text-xs whitespace-nowrap text-muted-foreground">
                  {#if cls.student_count === 0}
                    Keine Schüler
                  {:else if openCount > 0}
                    {openCount} offen
                  {:else}
                    –
                  {/if}
                </td>
                <td class="px-2 py-2 text-right text-muted-foreground">
                  <ChevronRightIcon class="size-4" aria-hidden="true" />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </DashboardSection>
</section>
