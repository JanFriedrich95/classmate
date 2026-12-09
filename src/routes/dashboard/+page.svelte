<script lang="ts">
  import {
    dashboardSummary,
    errorMessage,
    listGradingSchemes,
    type DashboardSummary,
    type GradingScheme,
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
  import ClassesWidget from "$lib/components/dashboard/classes-widget.svelte";
  import RecentGradesWidget from "$lib/components/dashboard/recent-grades-widget.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Settings2Icon from "@lucide/svelte/icons/settings-2";

  let summary = $state<DashboardSummary | null>(null);
  let schemes = $state<GradingScheme[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  /** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit — Arg für dashboard_summary. */
  const today = todayIso();

  // Lädt alle Dashboard-Daten beim Mount in EINEM read-only Aufruf plus die Notenschemata
  // (für die scheme-abhängige Anzeige der Schnitte/Noten) und die Widget-Registry.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSummary, loadedSchemes] = await Promise.all([
          dashboardSummary(today),
          listGradingSchemes(),
          classesState.reload(),
          loadDashboardWidgets(),
        ]);
        summary = loadedSummary;
        schemes = loadedSchemes;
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
      if (key === "recent-grades") return (summary?.recent_grades.length ?? 0) > 0;
      return true;
    }),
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
{:else if loading || summary}
  {#if summary && !loading && !anyWidgetRendered}
    <!-- Self-hiding hat alle Widgets ausgeblendet: Empty-State statt leerem Grid -->
    <div class="rounded-md border border-dashed px-3 py-6 text-center text-sm text-muted-foreground">
      Keine Inhalte — Widgets über das Anpassen-Menü einblenden
    </div>
  {:else}
    <!-- Grid-Renderer: 3 Spalten auf lg, Widgets nach Registry-Reihenfolge,
         einspaltig gestapelt unter lg -->
    <div class="grid items-start gap-4 lg:grid-cols-3">
      {#each visibleKeys as key (key)}
        {#if key === "upcoming"}
          <UpcomingWidget
            exams={summary?.upcoming_exams ?? []}
            incomplete={summary?.incomplete_exams ?? []}
            {today}
            {loading}
          />
        {:else if key === "classes"}
          <ClassesWidget
            classes={summary?.classes ?? []}
            {schemes}
            {incompleteByClass}
            {examClassIds}
            {loading}
          />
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
