<script lang="ts">
  import type { DashboardIncompleteExam, ExamKind } from "$lib/ipc";
  import { examTitle, sinceLabel } from "$lib/dashboard-utils.js";
  import { examKindIcon } from "$lib/exam-kinds.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import DashboardSection from "$lib/components/dashboard/dashboard-section.svelte";
  import CircleCheckIcon from "@lucide/svelte/icons/circle-check";

  /**
   * Sektion „Offene Aufgaben“: vergangene Leistungen mit fehlenden Noten (Backend-Sortierung
   * bleibt erhalten: am längsten offen zuerst). Pro Eintrag Fortschrittsbalken (erfasst von
   * gesamt), „seit N Tagen“ und Aktion „Erfassen“/„Fortsetzen“ zur bestehenden Notenerfassung.
   */
  let {
    exams,
    examKinds,
    loading = false,
  }: {
    exams: DashboardIncompleteExam[];
    /** Leistungsarten (listExamKinds) zur Icon-Auflösung je Art. */
    examKinds: ExamKind[];
    loading?: boolean;
  } = $props();

  /** Gesamtzahl der fehlenden Noten über alle offenen Leistungen. */
  const missingTotal = $derived(exams.reduce((sum, e) => sum + e.missing, 0));

  const meta = $derived(
    missingTotal === 1 ? "1 fehlende Note" : `${missingTotal} fehlende Noten`,
  );
</script>

<section aria-labelledby="dashboard-offen">
  <DashboardSection id="dashboard-offen" title="Offene Aufgaben" {meta}>
    {#if loading}
      <Skeleton class="h-24 rounded-md" aria-label="Offene Aufgaben lädt" />
    {:else if exams.length === 0}
      <p class="flex items-center gap-2 px-1 py-1 text-sm text-muted-foreground">
        <CircleCheckIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        Alle Noten sind erfasst.
      </p>
    {:else}
      <div class="overflow-hidden rounded-md border bg-background">
        <ul class="flex flex-col divide-y divide-border">
          {#each exams as exam (exam.exam_id)}
            {@const KindIcon = examKindIcon(exam.kind, examKinds)}
            {@const percent = exam.total > 0 ? Math.round((exam.entered / exam.total) * 100) : 0}
            <li>
              <a
                href={`/assessments/${exam.exam_id}`}
                class="flex items-center gap-3 px-3 py-2.5 hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring/50"
                title={`${examTitle(exam)} — Notenerfassung fortsetzen`}
              >
                <KindIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="min-w-0 flex-1">
                  <span class="block truncate text-sm font-medium">{examTitle(exam)}</span>
                  <span class="block truncate text-xs text-muted-foreground">
                    {exam.class_name} · {sinceLabel(exam.days_since)}
                  </span>
                </span>
                <span class="hidden w-24 shrink-0 sm:block" title={`${exam.entered} von ${exam.total} Noten erfasst`}>
                  <span class="block h-1 overflow-hidden rounded-full bg-muted">
                    <span
                      class="block h-full rounded-full bg-primary/70"
                      style:width={`${percent}%`}
                      aria-hidden="true"
                    ></span>
                  </span>
                </span>
                <span
                  class="shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums"
                  title={`${exam.entered} von ${exam.total} Noten erfasst`}
                >
                  {exam.entered}/{exam.total}
                </span>
                <span class="shrink-0 text-xs font-medium text-primary">
                  {exam.entered === 0 ? "Erfassen" : "Fortsetzen"}
                </span>
              </a>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  </DashboardSection>
</section>
