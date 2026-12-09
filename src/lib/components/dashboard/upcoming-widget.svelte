<script lang="ts">
  import type { DashboardIncompleteExam, DashboardUpcomingExam } from "$lib/ipc";
  import { dayDiff, examTitle, whenLabel } from "$lib/dashboard-utils.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import DashboardWidget from "$lib/components/dashboard-widget.svelte";
  import CalendarClockIcon from "@lucide/svelte/icons/calendar-clock";
  import ListChecksIcon from "@lucide/svelte/icons/list-checks";

  /**
   * Widget „Anstehend“ (span 1, self-hiding): anstehende Leistungen gruppiert nach
   * heute / diese Woche / später, darunter der Hinweis auf unvollständige Leistungen
   * mit offenen Noten (kein eigenes Widget).
   */
  let {
    exams,
    incomplete,
    today,
    loading = false,
  }: {
    exams: DashboardUpcomingExam[];
    incomplete: DashboardIncompleteExam[];
    /** Heutiges Datum als ISO-String (JJJJ-MM-TT) für die Datum-Labels. */
    today: string;
    loading?: boolean;
  } = $props();

  // --- Gruppierung der Anstehend-Liste: heute / diese Woche / später -------------------

  const upcomingToday = $derived(exams.filter((e) => dayDiff(e.date, today) === 0));
  const upcomingWeek = $derived(
    exams.filter((e) => {
      const d = dayDiff(e.date, today);
      return d >= 1 && d <= 7;
    }),
  );
  const upcomingLater = $derived(exams.filter((e) => dayDiff(e.date, today) > 7));

  // --- Readiness-Badges: nur Leistungen der nächsten 14 Tage ---------------------------

  /** Badge „offen“ nur bis zu diesem Abstand (Tage); spätere Termine bleiben unverändert. */
  const OPEN_BADGE_DAYS = 14;

  /**
   * „offen“-Badge: nur für Punkte-Leistungen (input_mode != "direct") innerhalb der
   * nächsten 14 Tage, die NICHT vorbereitet sind — eine Punkte-Arbeit ist erst
   * „vorbereitet“, wenn sie max_points hat UND mindestens eine Aufgabe angelegt ist.
   * Direkt-Noten-Erfassung braucht nie ein Badge; „vorbereitet“ wird nicht als eigenes
   * Badge angezeigt (nur der problemsche Fall bekommt eines).
   */
  function isOpen(exam: DashboardUpcomingExam): boolean {
    if (exam.input_mode === "direct") return false;
    if (dayDiff(exam.date, today) > OPEN_BADGE_DAYS) return false;
    return exam.max_points === null || !exam.has_tasks;
  }
</script>

<DashboardWidget
  title="Anstehend"
  icon={CalendarClockIcon}
  count={exams.length}
  span={1}
  {loading}
  selfHiding
>
  {#if exams.length > 0}
    <ul class="flex max-h-[34rem] flex-col gap-2 overflow-y-auto p-3">
      {#if upcomingToday.length > 0}
        <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-indigo-600 dark:text-indigo-400">
          Heute
        </li>
        {#each upcomingToday as exam (exam.exam_id)}
          <li>
            <a
              href={`/assessments/${exam.exam_id}`}
              class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              title={`${examTitle(exam)} — Details öffnen`}
            >
              <!-- Heute-Termin: Indigo-Border + dezente Indigo-Tönung als einzige Akzentfläche -->
              <Card.Root
                size="sm"
                class="border-indigo-500/60 bg-indigo-500/[0.07] transition-colors hover:bg-indigo-500/10 dark:border-indigo-400/50 dark:bg-indigo-400/10 dark:hover:bg-indigo-400/15"
              >
                <Card.Content class="gap-1">
                  <div class="flex items-baseline justify-between gap-2">
                    <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                    <span class="flex shrink-0 items-center gap-1.5">
                      {#if isOpen(exam)}
                        <span
                          class="rounded border border-amber-500/50 bg-amber-500/10 px-1 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
                          title="Noch offen: max. Punktzahl oder Aufgaben fehlen"
                          >offen</span
                        >
                      {/if}
                      <span class="text-xs font-semibold whitespace-nowrap tabular-nums text-indigo-600 dark:text-indigo-400">
                        {whenLabel(exam.date, today)}
                      </span>
                    </span>
                  </div>
                  <p class="text-xs text-muted-foreground">
                    {exam.class_name} · {exam.subject_name}
                  </p>
                </Card.Content>
              </Card.Root>
            </a>
          </li>
        {/each}
      {/if}
      {#if upcomingWeek.length > 0}
        <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
          Diese Woche
        </li>
        {#each upcomingWeek as exam (exam.exam_id)}
          <li>
            <a
              href={`/assessments/${exam.exam_id}`}
              class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              title={`${examTitle(exam)} — Details öffnen`}
            >
              <Card.Root size="sm" class="transition-colors hover:bg-muted/50">
                <Card.Content class="gap-1">
                  <div class="flex items-baseline justify-between gap-2">
                    <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                    <span class="flex shrink-0 items-center gap-1.5">
                      {#if isOpen(exam)}
                        <span
                          class="rounded border border-amber-500/50 bg-amber-500/10 px-1 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
                          title="Noch offen: max. Punktzahl oder Aufgaben fehlen"
                          >offen</span
                        >
                      {/if}
                      <span class="text-xs whitespace-nowrap tabular-nums text-muted-foreground">
                        {whenLabel(exam.date, today)}
                      </span>
                    </span>
                  </div>
                  <p class="text-xs text-muted-foreground">
                    {exam.class_name} · {exam.subject_name}
                  </p>
                </Card.Content>
              </Card.Root>
            </a>
          </li>
        {/each}
      {/if}
      {#if upcomingLater.length > 0}
        <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
          Später
        </li>
        {#each upcomingLater as exam (exam.exam_id)}
          <li>
            <a
              href={`/assessments/${exam.exam_id}`}
              class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              title={`${examTitle(exam)} — Details öffnen`}
            >
              <Card.Root size="sm" class="transition-colors hover:bg-muted/50">
                <Card.Content class="gap-1">
                  <div class="flex items-baseline justify-between gap-2">
                    <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                    <span class="flex shrink-0 items-center gap-1.5">
                      {#if isOpen(exam)}
                        <span
                          class="rounded border border-amber-500/50 bg-amber-500/10 px-1 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
                          title="Noch offen: max. Punktzahl oder Aufgaben fehlen"
                          >offen</span
                        >
                      {/if}
                      <span class="text-xs whitespace-nowrap tabular-nums text-muted-foreground">
                        {whenLabel(exam.date, today)}
                      </span>
                    </span>
                  </div>
                  <p class="text-xs text-muted-foreground">
                    {exam.class_name} · {exam.subject_name}
                  </p>
                </Card.Content>
              </Card.Root>
            </a>
          </li>
        {/each}
      {/if}
    </ul>
  {:else}
    <p class="p-3 text-sm text-muted-foreground">Keine anstehenden Leistungen.</p>
  {/if}
  {#if incomplete.length > 0}
    <!-- Hinweis-Zeile statt eigenem Widget: unvollständige Leistungen mit Link zum
         Erfassen (bestehendes Ziel /assessments/[id]) -->
    <div class="border-t px-3 py-2">
      <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
        <ListChecksIcon class="size-3.5 shrink-0" />
        {incomplete.length}
        {incomplete.length === 1 ? "vergangene Leistung hat" : "vergangene Leistungen haben"} noch offene Noten:
      </p>
      <ul class="mt-1 flex flex-col gap-0.5">
        {#each incomplete as exam (exam.exam_id)}
          <li>
            <a
              href={`/assessments/${exam.exam_id}`}
              class="block truncate rounded-sm text-xs text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              title={`${examTitle(exam)} — Noten erfassen`}
            >
              {examTitle(exam)} · {exam.class_name} ({exam.entered}/{exam.total})
            </a>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</DashboardWidget>
