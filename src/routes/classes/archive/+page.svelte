<script lang="ts">
  import { goto } from "$app/navigation";
  import {
    classOverview,
    errorMessage,
    listGradingSchemes,
    type Class,
    type GradingScheme,
  } from "$lib/ipc";
  import { formatSchemeValue, schemeScaleLabel } from "$lib/grading-model.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { createClassActions } from "$lib/class-actions.svelte.js";
  import ClassCard from "$lib/components/class-card.svelte";
  import ClassCardMenu from "$lib/components/class-card-menu.svelte";
  import ClassActionDialogs from "$lib/components/class-action-dialogs.svelte";
  import ArchiveIcon from "@lucide/svelte/icons/archive";

  /** Statistik je archivierter Klasse (Schüler/Leistungen/Schnitt), Schlüssel class.id. */
  interface ArchiveStat {
    students: number;
    exams: number;
    average: number | null;
  }

  let schemes = $state<GradingScheme[]>([]);
  let stats = $state<Record<number, ArchiveStat>>({});
  let statsSeq = 0;
  let error = $state<string | null>(null);

  // Archiv-Aktionen: Wiederherstellen navigiert anschließend zur Detailansicht der Klasse.
  const classActions = createClassActions({
    onNavigate: (id) => void goto(`/classes/${id}`),
  });

  const archivedClasses = $derived(classesState.archived);

  // Start: Klassenbestand (für Sidebar/Karten) + Notenschemata laden.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSchemes] = await Promise.all([listGradingSchemes(), classesState.reload()]);
        schemes = loadedSchemes;
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Statistik der archivierten Klassen nachladen (Schüler/Leistungen/Schnitt je Klasse).
  $effect(() => {
    const ids = archivedClasses.map((c) => c.id);
    const seq = ++statsSeq;
    void (async () => {
      const entries = await Promise.all(
        ids.map(async (id) => {
          try {
            const overview = await classOverview(id);
            return [
              id,
              { students: overview.rows.length, exams: overview.columns.length, average: overview.class_average },
            ] as const;
          } catch {
            return [id, null] as const;
          }
        }),
      );
      if (seq !== statsSeq) return;
      const next: Record<number, ArchiveStat> = {};
      for (const [id, stat] of entries) if (stat) next[id] = stat;
      stats = next;
    })();
  });

  /** Notenschema einer Klasse über ihre ID. */
  function schemeOf(cls: Class): GradingScheme | null {
    return schemes.find((s) => s.id === cls.grading_scheme_id) ?? null;
  }

  /** Klassenschnitt schema-abhängig formatiert („–“ wenn keine Noten vorliegen). */
  function averageText(cls: Class): string {
    return formatSchemeValue(schemeOf(cls)?.kind ?? "grade", stats[cls.id]?.average ?? null);
  }
</script>

<svelte:head>
  <title>ClassMate — Archiv</title>
</svelte:head>

<div class="flex flex-col gap-6">

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="flex items-center gap-1.5 text-lg font-semibold tracking-tight">
    <ArchiveIcon class="size-5 text-muted-foreground" />
    Archiv
    {#if archivedClasses.length > 0}
      <span class="text-sm font-normal text-muted-foreground tabular-nums">{archivedClasses.length}</span>
    {/if}
  </h1>
</div>

{#if error ?? classesState.error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error ?? classesState.error}
  </p>
{/if}

{#if archivedClasses.length > 0}
  <div class="grid grid-cols-2 items-stretch gap-4 sm:grid-cols-3 xl:grid-cols-5">
    {#each archivedClasses as cls (cls.id)}
      {@const scheme = schemeOf(cls)}
      <ClassCard
        name={cls.name}
        href={`/classes/${cls.id}`}
        archived
        studentCount={stats[cls.id]?.students ?? 0}
        examCount={stats[cls.id]?.exams ?? 0}
        averageText={averageText(cls)}
        schemeText={scheme?.name}
        schemeTitle={scheme ? schemeScaleLabel(scheme) : undefined}
        color={classesState.colorOf(cls)}
        subjectName={classesState.subjectById(cls.subject_id)?.name}
      >
        {#snippet actions()}
          <ClassCardMenu {cls} actions={classActions} archived />
        {/snippet}
      </ClassCard>
    {/each}
  </div>
{:else}
  <section class="rounded-md border border-dashed bg-background px-3 py-6 text-center text-sm text-muted-foreground">
    Keine archivierten Klassen. Archivierte Klassen verschwinden aus allen Standard-Ansichten
    und sind hier voll einsehbar.
  </section>
{/if}

<ClassActionDialogs actions={classActions} />
</div>
