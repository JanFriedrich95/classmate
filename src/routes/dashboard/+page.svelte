<script lang="ts">
  import {
    dashboardSummary,
    errorMessage,
    listGradingSchemes,
    listTimeCategories,
    type DashboardSummary,
    type DashboardTimeWeek,
    type GradingScheme,
    type TimeCategory,
  } from "$lib/ipc";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { todayIso } from "$lib/dashboard-utils.js";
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

  // Lädt alle Dashboard-Daten beim Mount in EINEM read-only Aufruf plus die Notenschemata
  // (für die scheme-abhängige Anzeige der Schnitte/Noten) und die Widget-Registry.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSummary, loadedSchemes, loadedTimeCategories] = await Promise.all([
          dashboardSummary(today),
          listGradingSchemes(),
          listTimeCategories(),
          classesState.reload(),
          loadDashboardWidgets(),
        ]);
        summary = loadedSummary;
        schemes = loadedSchemes;
        timeCategories = loadedTimeCategories;
        error = null;
      } catch (e) {
        error = errorMessage(e);
      } finally {
        loading = false;
      }
    })();
  });

  // Frische Installation ohne Klassen: Einstiegshilfe statt leerer Widgets.
  const hasClasses = $derived((summary?.classes.length ?? 0) > 0);

  /** Unvollständige (vergangene) Leistungen gruppiert nach Klassen-ID für die Karten-Badges. */
  const incompleteByClass = $derived(
    summary
      ? summary.incomplete_exams.reduce(
          (acc, e) => acc.set(e.class_id, (acc.get(e.class_id) ?? 0) + 1),
          new Map<number, number>(),
        )
      : new Map<number, number>(),
  );

  /** Klassen-IDs mit irgendeiner Leistung (anstehend oder unvollständig) für die Karten-Hinweise. */
  const examClassIds = $derived(
    new Set(
      [...(summary?.upcoming_exams ?? []), ...(summary?.incomplete_exams ?? [])].map((e) => e.class_id),
    ),
  );

  /** Sichtbare Widgets in Registry-Reihenfolge — der Grid-Renderer iteriert darüber. */
  const visibleKeys = $derived(dashboardWidgets.visibleKeysByOrder());

  /** Alle Widgets (auch versteckte) in Registry-Reihenfolge — für das Anpassen-Menü. */
  const menuKeys = $derived(dashboardWidgets.allKeysByOrder());

  /** Rendert nach self-hiding überhaupt noch ein Widget? (nur relevant bei geladenen Daten) */
  const anyWidgetRendered = $derived(
    visibleKeys.some((key) => {
      if (!DASHBOARD_WIDGET_DEFS[key].selfHiding) return true;
      if (key === "upcoming") return (summary?.upcoming_exams.length ?? 0) > 0;
      if (key === "time-week")
        return ((summary?.time_week.current_total_minutes ?? 0) +
          (summary?.time_week.previous_total_minutes ?? 0)) > 0;
      if (key === "grade-basis")
        return (summary?.grade_basis ?? []).some(
          (g) =>
            g.exam_grade_count > 0 ||
            g.muendlich_count > 0 ||
            g.heft_count > 0 ||
            g.sonstige_count > 0,
        );
      if (key === "overdue") return (summary?.incomplete_exams.length ?? 0) > 0;
      if (key === "recent-grades") return (summary?.recent_grades.length ?? 0) > 0;
      return true;
    }),
  );

  // --- Feste KPI-Zeile (keine Widgets, nicht abschaltbar) -------------------------------

  const kpiClassCount = $derived(summary?.classes.length ?? 0);
  const kpiStudentCount = $derived(
    (summary?.classes ?? []).reduce((sum, c) => sum + c.student_count, 0),
  );
  const kpiUpcomingCount = $derived(summary?.upcoming_exams.length ?? 0);
  const kpiOpenGrades = $derived(
    (summary?.incomplete_exams ?? []).reduce((sum, e) => sum + e.missing, 0),
  );
</script>

<svelte:head>
  <title>ClassMate — Dashboard</title>
</svelte:head>

<div class="flex flex-wrap items-center gap-2">
  <p class="ml-auto text-sm text-muted-foreground tabular-nums">{formatDate(today)}</p>
  <DropdownMenu.Root>
    <DropdownMenu.Trigger
      class="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
      aria-label="Widgets anpassen"
      title="Widgets anpassen"
    >
      <Settings2Icon class="size-4" />
    </DropdownMenu.Trigger>
    <DropdownMenu.Content align="end" class="w-56">
      <!-- Group-Pflicht: bits-ui verlangt für Label (GroupHeading) einen Menu.Group-Kontext -->
      <DropdownMenu.Group>
        <DropdownMenu.Label>Widgets anpassen</DropdownMenu.Label>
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

{#if summary}
  <!-- Feste KPI-Zeile über dem Widget-Grid: kompakte Chips, keine Widgets,
       0-Werte werden bewusst angezeigt (z. B. „Offene Noten 0") -->
  <div class="flex flex-wrap items-center gap-2" aria-label="Kennzahlen">
    <span class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs">
      <span class="font-semibold tabular-nums">{kpiClassCount}</span>
      <span class="text-muted-foreground">{kpiClassCount === 1 ? "Klasse" : "Klassen"}</span>
    </span>
    <span class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs">
      <span class="font-semibold tabular-nums">{kpiStudentCount}</span>
      <span class="text-muted-foreground">Schüler</span>
    </span>
    <span class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs">
      <span class="font-semibold tabular-nums">{kpiUpcomingCount}</span>
      <span class="text-muted-foreground">Anstehend</span>
    </span>
    <span class="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs">
      <span class="font-semibold tabular-nums">{kpiOpenGrades}</span>
      <span class="text-muted-foreground">Offene Noten</span>
    </span>
  </div>
{/if}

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
{:else if loading || summary}
  {#if summary && !loading && !anyWidgetRendered}
    <!-- Self-hiding hat alle Widgets ausgeblendet: Empty-State statt leerem Grid -->
    <div class="rounded-md border border-dashed px-3 py-6 text-center text-sm text-muted-foreground">
      Keine Inhalte — Widgets über das Anpassen-Menü einblenden
    </div>
  {:else}
    <!-- Grid-Renderer: 3 Spalten auf lg, Widgets nach Registry-Reihenfolge,
         einspaltig gestapelt unter lg. Ausnahme linke Spalte: die span-1-Widgets
         (Anstehend, Zeiterfassung) stapeln untereinander, damit die linke Spalte
         Anstehend + Zeitwoche zeigt -->
    <div class="grid items-start gap-4 lg:grid-cols-3">
      <div class="flex flex-col gap-4">
        {#each visibleKeys as key (key)}
          {#if key === "upcoming"}
            <UpcomingWidget
              exams={summary?.upcoming_exams ?? []}
              incomplete={summary?.incomplete_exams ?? []}
              {today}
              {loading}
            />
          {:else if key === "time-week"}
            <TimeWeekWidget
              week={summary?.time_week ?? EMPTY_TIME_WEEK}
              categories={timeCategories}
              {loading}
            />
          {/if}
        {/each}
      </div>
      {#each visibleKeys as key (key)}
        {#if key === "classes"}
          <ClassesWidget
            classes={summary?.classes ?? []}
            {schemes}
            {incompleteByClass}
            {examClassIds}
            {loading}
          />
        {:else if key === "grade-basis"}
          <GradeBasisWidget
            basis={summary?.grade_basis ?? []}
            classes={summary?.classes ?? []}
            label={summary?.grade_basis_label ?? null}
            {loading}
          />
        {:else if key === "overdue"}
          <OverdueWidget exams={summary?.incomplete_exams ?? []} {loading} />
        {:else if key === "recent-grades"}
          <RecentGradesWidget
            grades={summary?.recent_grades ?? []}
            {schemes}
            classes={summary?.classes ?? []}
            {today}
            {loading}
          />
        {/if}
      {/each}
    </div>
  {/if}
{/if}
