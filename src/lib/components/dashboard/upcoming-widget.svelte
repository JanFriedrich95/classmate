<script lang="ts">
  import type { DashboardUpcomingExam, ExamKind } from "$lib/ipc";
  import { dayDiff, examTitle, whenLabel } from "$lib/dashboard-utils.js";
  import { examKindIcon } from "$lib/exam-kinds.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import DashboardSection from "$lib/components/dashboard/dashboard-section.svelte";

  /**
   * Sektion „Heute“: anstehende Leistungen des aktuellen Tages als kompakte Liste in
   * einem gemeinsamen Container (Trennlinien, keine Einzelkarten). Zukünftige Leistungen
   * erscheinen darunter in der Untergruppe „Demnächst“. Empty State: kompakter Hinweis.
   */
  let {
    exams,
    today,
    examKinds,
    loading = false,
  }: {
    exams: DashboardUpcomingExam[];
    /** Heutiges Datum als ISO-String (JJJJ-MM-TT) für die Gruppierung/Labels. */
    today: string;
    /** Leistungsarten (listExamKinds) zur Icon-Auflösung je Art. */
    examKinds: ExamKind[];
    loading?: boolean;
  } = $props();

  const upcomingToday = $derived(exams.filter((e) => dayDiff(e.date, today) === 0));
  const upcomingFuture = $derived(exams.filter((e) => dayDiff(e.date, today) > 0));

  /** Badge „offen“ nur bis zu diesem Abstand (Tage); spätere Termine bleiben unverändert. */
  const OPEN_BADGE_DAYS = 14;

  /**
   * „offen“-Badge: nur für Punkte-Leistungen (input_mode != "direct") innerhalb der
   * nächsten 14 Tage, die NICHT vorbereitet sind — eine Punkte-Arbeit ist erst
   * „vorbereitet“, wenn mindestens eine Aufgabe angelegt ist (exams.max_points wird
   * nicht mehr gepflegt; die Gesamtpunktzahl ist die Summe der Aufgaben-Maxima).
   */
  function isOpen(exam: DashboardUpcomingExam): boolean {
    if (exam.input_mode === "direct") return false;
    if (dayDiff(exam.date, today) > OPEN_BADGE_DAYS) return false;
    return !exam.has_tasks;
  }
</script>

<section aria-labelledby="dashboard-heute">
  <DashboardSection
    id="dashboard-heute"
    title="Heute"
    meta={upcomingToday.length === 1 ? "1 Leistung" : `${upcomingToday.length} Leistungen`}
  >
    {#if loading}
      <Skeleton class="h-24 rounded-md" aria-label="Heute lädt" />
    {:else}
      <div class="overflow-hidden rounded-md border bg-background">
        <ul class="flex flex-col divide-y divide-border">
          {#each upcomingToday as exam (exam.exam_id)}
            {@const KindIcon = examKindIcon(exam.kind, examKinds)}
            <li>
              <a
                href={`/assessments/${exam.exam_id}`}
                class="flex items-center gap-3 px-3 py-2.5 hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring/50"
                title={`${examTitle(exam)} — öffnen`}
              >
                <KindIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                <span class="min-w-0 flex-1">
                  <span class="block truncate text-sm font-medium">{examTitle(exam)}</span>
                  <span class="block truncate text-xs text-muted-foreground">
                    {exam.class_name} · {exam.subject_name}
                  </span>
                </span>
                {#if isOpen(exam)}
                  <span
                    class="shrink-0 rounded border border-amber-500/50 bg-amber-500/10 px-1.5 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
                    title="Noch offen: max. Punktzahl oder Aufgaben fehlen"
                    >offen</span
                  >
                {/if}
                <span class="shrink-0 text-xs font-medium text-primary">Öffnen</span>
              </a>
            </li>
          {:else}
            <li class="px-3 py-2.5 text-sm text-muted-foreground">
              Heute stehen keine Leistungen an.
            </li>
          {/each}
        </ul>
        {#if upcomingFuture.length > 0}
          <div class="border-t">
            <p class="px-3 pt-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
              Demnächst
            </p>
            <ul class="flex flex-col divide-y divide-border">
              {#each upcomingFuture as exam (exam.exam_id)}
                {@const KindIcon = examKindIcon(exam.kind, examKinds)}
                <li>
                  <a
                    href={`/assessments/${exam.exam_id}`}
                    class="flex items-center gap-3 px-3 py-2 hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring/50"
                    title={`${examTitle(exam)} — öffnen`}
                  >
                    <KindIcon class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                    <span class="min-w-0 flex-1">
                      <span class="block truncate text-sm font-medium">{examTitle(exam)}</span>
                      <span class="block truncate text-xs text-muted-foreground">
                        {exam.class_name} · {exam.subject_name}
                      </span>
                    </span>
                    {#if isOpen(exam)}
                      <span
                        class="shrink-0 rounded border border-amber-500/50 bg-amber-500/10 px-1.5 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
                        title="Noch offen: max. Punktzahl oder Aufgaben fehlen"
                        >offen</span
                      >
                    {/if}
                    <span class="shrink-0 text-xs whitespace-nowrap text-muted-foreground tabular-nums">
                      {whenLabel(exam.date, today)}
                    </span>
                  </a>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    {/if}
  </DashboardSection>
</section>
