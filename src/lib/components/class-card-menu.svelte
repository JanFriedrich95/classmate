<script lang="ts">
  import { goto } from "$app/navigation";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import type { Class } from "$lib/ipc";
  import type { ClassActions } from "$lib/class-actions.svelte.js";
  import EllipsisVerticalIcon from "@lucide/svelte/icons/ellipsis-vertical";
  import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import ArchiveIcon from "@lucide/svelte/icons/archive";
  import ArchiveRestoreIcon from "@lucide/svelte/icons/archive-restore";
  import GraduationCapIcon from "@lucide/svelte/icons/graduation-cap";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  /**
   * Menü-Zugang zu den Klassen-Aktionen auf einer ClassCard: aktiv = Bearbeiten /
   * Archivieren / Hochstufen / Löschen, archiviert = Wiederherstellen. Die Aktionen und
   * Dialoge liegen im gemeinsamen Composable (class-actions.svelte.ts).
   */
  let {
    cls,
    actions,
    archived = false,
  }: {
    cls: Class;
    actions: ClassActions;
    archived?: boolean;
  } = $props();

  let open = $state(false);

  const itemClass =
    "flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm hover:bg-muted focus-visible:bg-muted focus-visible:outline-none [&>svg]:size-4 [&>svg]:shrink-0";
</script>

<Popover.Root bind:open>
  <Popover.Trigger
    class="inline-flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
    aria-label={`Aktionen für Klasse ${cls.name}`}
    title={`Aktionen für Klasse ${cls.name}`}
  >
    <EllipsisVerticalIcon class="size-4" />
  </Popover.Trigger>
  <Popover.Content align="end" class="w-56 p-1">
    <p class="truncate px-2 pt-1.5 pb-1 text-xs font-medium text-muted-foreground" title={cls.name}>
      {cls.name}
    </p>
    <button
      type="button"
      class={itemClass}
      onclick={() => {
        open = false;
        void goto(`/classes/${cls.id}/score`);
      }}
    >
      <ClipboardListIcon /> Klassenliste (Score)
    </button>
    {#if archived}
      <button
        type="button"
        class={itemClass}
        onclick={() => {
          open = false;
          actions.openRestore(cls);
        }}
      >
        <ArchiveRestoreIcon /> Wiederherstellen…
      </button>
    {:else}
      <button
        type="button"
        class={itemClass}
        onclick={() => {
          open = false;
          void actions.openEditClass(cls);
        }}
      >
        <PencilIcon /> Bearbeiten…
      </button>
      <button
        type="button"
        class={itemClass}
        onclick={() => {
          open = false;
          actions.openArchiveConfirm(cls);
        }}
      >
        <ArchiveIcon /> Archivieren…
      </button>
      <button
        type="button"
        class={itemClass}
        onclick={() => {
          open = false;
          actions.openPromote(cls);
        }}
      >
        <GraduationCapIcon /> Hochstufen…
      </button>
      <button
        type="button"
        class={`${itemClass} text-destructive hover:bg-destructive/10 focus-visible:bg-destructive/10`}
        onclick={() => {
          open = false;
          actions.openDelete(cls);
        }}
      >
        <Trash2Icon /> Löschen…
      </button>
    {/if}
  </Popover.Content>
</Popover.Root>
