<script lang="ts">
  import {
    addSubject,
    deleteSubject,
    errorMessage,
    listSubjects,
    reorderSubjects,
    updateSubject,
    type Subject,
  } from "$lib/ipc";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import EditableList from "$lib/components/settings/EditableList.svelte";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { COLOR_PALETTE } from "$lib/class-colors";
  import { showToast } from "$lib/toast.svelte.js";

  let subjects = $state<Subject[]>([]);
  let loadError = $state<string | null>(null);

  // Farb-Popover: id des Fachs, dessen Popover offen ist (null = keiner).
  let colorPickerFor = $state<number | null>(null);

  // Start: Fächer laden.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        subjects = await listSubjects();
        loadError = null;
      } catch (e) {
        loadError = errorMessage(e);
      }
    })();
  });

  async function reload() {
    subjects = await listSubjects();
    // Fachliste neu laden, damit Sidebar/Karten die Fachfarben übernehmen.
    await classesState.reload();
  }

  // Neue Fächer bekommen als Default die erste Palette-Farbe; geändert wird die Farbe
  // danach direkt in der Zeile (kein halbfertiger Zustand ohne Farbe).
  async function createSubject(name: string) {
    await addSubject(name, COLOR_PALETTE[0]);
    await reload();
  }

  async function renameSubject(subject: Subject, name: string) {
    await updateSubject(subject.id, name, subject.color);
    await reload();
  }

  async function deleteSubjectById(subject: Subject) {
    await deleteSubject(subject.id);
    await reload();
  }

  async function reorder(orderedIds: number[]) {
    await reorderSubjects(orderedIds);
    await reload();
  }

  /** Wählt eine neue Farbe für ein Fach und speichert sofort (nur color ändert sich). */
  async function pickColor(subject: Subject, color: string) {
    colorPickerFor = null;
    if (color === subject.color) return;
    try {
      await updateSubject(subject.id, subject.name, color);
      await reload();
    } catch (e) {
      showToast(errorMessage(e));
    }
  }
</script>

{#if loadError}
  <p role="alert" class="text-xs text-destructive">{loadError}</p>
{/if}
<EditableList
  items={subjects}
  title="Fächer"
  itemLabel="Fach"
  ariaLabel="Fächer"
  ghostPlaceholder="Neues Fach…"
  emptyText="Noch keine Fächer angelegt."
  deleteHint="Das Fach wird dauerhaft entfernt. Das ist nur möglich, solange keine Klasse dieses Fach verwendet (Migration 0010: eine Klasse = ein Fach)."
  createItem={createSubject}
  renameItem={renameSubject}
  deleteItem={deleteSubjectById}
  reorderItems={reorder}
>
  {#snippet leading({ item }: { item: Subject })}
    <!-- Farbkreis in der Zeile: Klick öffnet die Palette direkt in der Zeile. -->
    <Popover.Root
      open={colorPickerFor === item.id}
      onOpenChange={(open) => (colorPickerFor = open ? item.id : null)}
    >
      <Popover.Trigger
        class="inline-flex size-6 shrink-0 items-center justify-center rounded-full outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
        aria-label={`Farbe von ${item.name} wählen`}
        title="Farbe wählen"
      >
        <span
          class="size-4 rounded-full border border-black/10 dark:border-white/10"
          style:background-color={item.color}
          aria-hidden="true"
        ></span>
      </Popover.Trigger>
      <Popover.Content class="w-auto p-2" side="bottom" align="start">
        <div class="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Fachfarbe wählen">
          {#each COLOR_PALETTE as color (color)}
            <button
              type="button"
              role="radio"
              aria-checked={item.color === color}
              title={color}
              aria-label={`Farbe ${color}`}
              class="size-5 rounded-md border-2 {item.color === color
                ? 'border-foreground'
                : 'border-transparent'}"
              style:background-color={color}
              onclick={() => void pickColor(item, color)}
            ></button>
          {/each}
        </div>
      </Popover.Content>
    </Popover.Root>
  {/snippet}
</EditableList>
