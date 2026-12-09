<script lang="ts">
  import {
    dashboardSummary,
    errorMessage,
    listExamKinds,
    listGradingSchemes,
    listTimeCategories,
    type DashboardSummary,
    type DashboardTimeWeek,
    type ExamKind,
    type GradingScheme,
    type TimeCategory,
  } from "$lib/ipc";
  import { formatDateLongDe } from "$lib/date-format.js";
  import { dayDiff, daySummarySentence, todayIso } from "$lib/dashboard-utils.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { DASHBOARD_WIDGET_DEFS } from "$lib/dashboard-widgets.js";
  import {
    dashboardWidgets,
    loadDashboardWidgets,
    setDashboardWidgetVisible,
  } from "$lib/dashboard-widgets.svelte.js";
  import UpcomingWidget from "$lib/components/dashboard/upcoming-widget.svelte";
  import TimeWeekWidget from "$lib/components/dashboard/time-week-widget.svelte";
  import ClassesWidget from "$lib/components/dashboard/classes-widget.svelte";
  import GradeBasisWidget from "$lib/components/dashboard/grade-basis-widget.svelte";
  import OverdueWidget from "$lib/components/dashboard/overdue-widget.svelte";
  import RecentGradesWidget from "$lib/components/dashboard/recent-grades-widget.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Settings2Icon from "@lucide/svelte/icons/settings-2";

  let summary = $state<DashboardSummary | null>(null);
  let schemes = $state<GradingScheme[]>([]);
  let examKinds = $state<ExamKind[]>([]);
  /** Zeiterfassungs-Kategorien zur Farbauflösung im Wochenwidget (Name -> Farbe). */
  let timeCategories = $state<TimeCategory[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  /** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit — Arg für dashboard_summary. */
  const today = todayIso();

  /** Platzhalter für das Wochenwidget, solange die Summary noch lädt. */
  const EMPTY_TIME_WEEK: DashboardTimeWeek = {
    current: [],
    previous: [],
    current_total_minutes: 0,
    previous_total_minutes: 0,
  };

  // Lädt alle Dashboard-Daten beim Mount in EINEM read-only Aufruf plus Notenschemata,
  // Leistungsarten (Icons), Zeiterfassungs-Kategorien und die Widget-Registry.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSummary, loadedSchemes, loadedExamKinds, loadedTimeCategories] = await Promise.all([
          dashboardSummary(today),
          listGradingSchemes(),
          listExamKinds(),
          listTimeCategories(),
          classesState.reload(),
          loadDashboardWidgets(),
        ]);
        summary = loadedSummary;
        schemes = loadedSchemes;
        examKinds = loadedExamKinds;
        timeCategories = loadedTimeCategories;
        error = null;
      } catch (e) {
        error = errorMessage(e);
      } finally {
        loading = false;
      }
    })();
  });

  // Frische Installation ohne Klassen: Einstiegshilfe statt leerer Sektionen.
  const hasClasses = $derived((summary?.classes.length ?? 0) > 0);

  /** Unvollständige (vergangene) Leistungen gruppiert nach Klassen-ID für die Status-Spalte. */
  const incompleteByClass = $derived(
    summary
      ? summary.incomplete_exams.reduce(
          (acc, e) => acc.set(e.class_id, (acc.get(e.class_id) ?? 0) + 1),
          new Map<number, number>(),
        )
      : new Map<number, number>(),
  );

  // --- Kopfbereich: dynamische Tageszusammenfassung aus den tatsächlichen Daten ----------

  /** Leistungen von heute (für die Zusammenfassung und die Sektion „Heute“). */
  const upcomingTodayCount = $derived(
    (summary?.upcoming_exams ?? []).filter((e) => dayDiff(e.date, today) === 0).length,
  );
  /** Summe der fehlenden Noten über alle offenen Leistungen. */
  const missingGradesCount = $derived(
    (summary?.incomplete_exams ?? []).reduce((sum, e) => sum + e.missing, 0),
  );
  const daySummary = $derived(daySummarySentence(upcomingTodayCount, missingGradesCount));

  /** Alle Widgets (auch versteckte) in Registry-Reihenfolge — für das Anpassen-Menü. */
  const menuKeys = $derived(dashboardWidgets.allKeysByOrder());
</script>

<svelte:head>
  <title>ClassMate — Dashboard</title>
</svelte:head>

<!-- Kopfbereich: Datum, Überschrift, dynamische Tageszusammenfassung — bewusst OHNE
     KPI-Leiste und ohne Schnellaktions-Buttons. Rechts das bestehende Anpassen-Menü. -->
<div class="flex items-start justify-between gap-4">
  <div class="min-w-0">
    <p class="text-sm text-muted-foreground">{formatDateLongDe(today)}</p>
    <h2 class="mt-1 text-[27px] leading-8 font-semibold text-foreground">Dein Arbeitstag</h2>
    {#if summary}
      <p class="mt-1 text-sm text-muted-foreground">{daySummary}</p>
    {/if}
  </div>
  <DropdownMenu.Root>
    <DropdownMenu.Trigger
      class="inline-flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/80"
      aria-label="Sektionen anpassen"
      title="Sektionen anpassen"
    >
      <Settings2Icon class="size-4" />
    </DropdownMenu.Trigger>
    <DropdownMenu.Content align="end" class="w-56">
      <!-- Group-Pflicht: bits-ui verlangt für Label (GroupHeading) einen Menu.Group-Kontext -->
      <DropdownMenu.Group>
        <DropdownMenu.Label>Sektionen anpassen</DropdownMenu.Label>
        <DropdownMenu.Separator />
        {#each menuKeys as key (key)}
          {@const def = DASHBOARD_WIDGET_DEFS[key]}
          <!-- closeOnSelect=false: Menü bleibt beim Umschalten offen -->
          <DropdownMenu.Item
            closeOnSelect={false}
            onclick={() => void setDashboardWidgetVisible(key, !dashboardWidgets.isVisible(key))}
          >
            <span class="flex-1">{def.title}</span>
            <!-- rein visuell: Klick läuft auf den Menü-Eintrag durch -->
            <Switch
              checked={dashboardWidgets.isVisible(key)}
              size="sm"
              tabindex={-1}
              class="pointer-events-none"
              aria-label={`${def.title} einblenden`}
            />
          </DropdownMenu.Item>
        {/each}
      </DropdownMenu.Group>
    </DropdownMenu.Content>
  </DropdownMenu.Root>
</div>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

{#if summary && !hasClasses}
  <Card.Root class="border-dashed">
    <Card.Header>
      <Card.Title>Willkommen bei ClassMate</Card.Title>
      <Card.Description>
        Lege deine erste Klasse an, um Schüler, Leistungen und Noten zu verwalten.
      </Card.Description>
    </Card.Header>
    <Card.Content>
      <Button href="/classes">
        <PlusIcon /> Klasse anlegen
      </Button>
    </Card.Content>
  </Card.Root>
{:else if summary || loading}
  <!-- Zweispaltiger, aufgabenorientierter Arbeitsplatz: links ca. 65 % (Heute, Offene
       Aufgaben, Meine Klassen), rechts ca. 35 % (Zeiterfassung, Zuletzt erfasste Noten)
       mit dezenter vertikaler Trennlinie auf Desktop. Beide Spalten laufen unabhängig
       vertikal; auf schmalen Screens stapeln die Sektionen in der definierten Reihenfolge. -->
  <div class="grid items-start gap-8 lg:grid-cols-[minmax(0,13fr)_minmax(0,7fr)]">
    <div class="flex min-w-0 flex-col gap-7">
      {#if dashboardWidgets.isVisible("upcoming")}
        <UpcomingWidget
          exams={summary?.upcoming_exams ?? []}
          {today}
          {examKinds}
          {loading}
        />
      {/if}
      {#if dashboardWidgets.isVisible("overdue")}
        <OverdueWidget exams={summary?.incomplete_exams ?? []} {examKinds} {loading} />
      {/if}
      {#if dashboardWidgets.isVisible("classes")}
        <ClassesWidget
          classes={summary?.classes ?? []}
          {schemes}
          {incompleteByClass}
          {loading}
        />
      {/if}
      {#if dashboardWidgets.isVisible("grade-basis")}
        <GradeBasisWidget
          basis={summary?.grade_basis ?? []}
          classes={summary?.classes ?? []}
          {examKinds}
          label={summary?.grade_basis_label ?? null}
          {loading}
        />
      {/if}
    </div>
    <div class="flex min-w-0 flex-col gap-7 border-t pt-7 lg:border-t-0 lg:border-l lg:pl-8 lg:pt-0">
      {#if dashboardWidgets.isVisible("time-week")}
        <TimeWeekWidget
          week={summary?.time_week ?? EMPTY_TIME_WEEK}
          categories={timeCategories}
          {loading}
        />
      {/if}
      {#if dashboardWidgets.isVisible("recent-grades")}
        <RecentGradesWidget
          grades={summary?.recent_grades ?? []}
          {schemes}
          classes={summary?.classes ?? []}
          {today}
          {loading}
        />
      {/if}
    </div>
  </div>
{/if}
