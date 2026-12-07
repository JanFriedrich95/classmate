<script lang="ts">
  import {
    createExamKind,
    deleteExamKind,
    errorMessage,
    listExamKinds,
    reorderExamKinds,
    updateExamKind,
    type ExamKind,
  } from "$lib/ipc";
  import { Input } from "$lib/components/ui/input/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import EditableList from "$lib/components/settings/EditableList.svelte";
  import {
    EXAM_KIND_ICON_OPTIONS,
    examKindIconComponent,
  } from "$lib/exam-kinds.js";
  import { showToast } from "$lib/toast.svelte.js";

  let examKinds = $state<ExamKind[]>([]);
  let loadError = $state<string | null>(null);

  // Icon-Picker: id der Art, deren Popover offen ist (null = keiner); plus Suchtext.
  let iconPickerFor = $state<number | null>(null);
  let iconSearch = $state("");
  const filteredIconOptions = $derived(
    EXAM_KIND_ICON_OPTIONS.filter((o) => {
      const q = iconSearch.trim().toLowerCase();
      return q === "" || `${o.label} ${o.key}`.toLowerCase().includes(q);
    }),
  );

  // Start: Leistungsarten laden.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        examKinds = await listExamKinds();
        loadError = null;
      } catch (e) {
        loadError = errorMessage(e);
      }
    })();
  });

  async function reload() {
    examKinds = await listExamKinds();
  }

  async function createKind(name: string) {
    // Neue Art landet automatisch hinten (sort_order = MAX + 1, Backend).
    await createExamKind(name);
    await reload();
  }

  async function renameKind(kind: ExamKind, name: string) {
    // Umbenennen zieht bestehende Leistungen mit (exams.kind ist String-Referenz);
    // sort_order und icon bleiben unverändert.
    await updateExamKind(kind.id, name, kind.sort_order, kind.icon);
    await reload();
  }

  async function deleteKindById(kind: ExamKind) {
    await deleteExamKind(kind.id);
    await reload();
  }

  async function reorder(orderedIds: number[]) {
    await reorderExamKinds(orderedIds);
    await reload();
  }

  /** Wählt ein Icon für eine Art und speichert sofort (nur icon ändert sich). */
  async function pickIcon(kind: ExamKind, key: string) {
    iconPickerFor = null;
    if (key === kind.icon) return;
    try {
      await updateExamKind(kind.id, kind.name, kind.sort_order, key);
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
  items={examKinds}
  title="Leistungsarten"
  itemLabel="Leistungsart"
  ariaLabel="Leistungsarten"
  ghostPlaceholder="Neue Leistungsart…"
  emptyText="Noch keine Leistungsarten angelegt."
  deleteHint="Die Art wird dauerhaft entfernt. Das ist nur möglich, solange keine Leistung diese Art verwendet; beim Umbenennen hingegen werden bestehende Leistungen automatisch mitgenommen."
  createItem={createKind}
  renameItem={renameKind}
  deleteItem={deleteKindById}
  reorderItems={reorder}
>
  {#snippet leading({ item }: { item: ExamKind })}
    <!-- Icon-Picker in der Zeile: zeigt das aktuelle Icon, Klick öffnet die kuratierte Liste -->
    <Popover.Root
      open={iconPickerFor === item.id}
      onOpenChange={(open) => {
        iconPickerFor = open ? item.id : null;
        if (open) iconSearch = "";
      }}
    >
      <Popover.Trigger
        class="inline-flex size-6 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none transition-colors hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/50"
        aria-label={`Icon für ${item.name} wählen`}
        title="Icon wählen"
      >
        {@const KindIcon = examKindIconComponent(item.icon)}
        <KindIcon class="size-4" />
      </Popover.Trigger>
      <Popover.Content class="w-72" side="bottom" align="start">
        <div class="flex flex-col gap-2">
          <Input
            bind:value={iconSearch}
            placeholder="Icon suchen…"
            aria-label="Icon suchen"
            class="h-8"
          />
          <div class="grid max-h-56 grid-cols-8 gap-1 overflow-y-auto pr-1">
            {#each filteredIconOptions as option (option.key)}
              <button
                type="button"
                class="inline-flex size-8 items-center justify-center rounded-md border transition-colors {item.icon ===
                option.key
                  ? 'border-primary bg-primary/10 text-primary'
                  : 'border-transparent text-muted-foreground hover:bg-muted hover:text-foreground'}"
                title={option.label}
                aria-label={`Icon ${option.label}`}
                aria-pressed={item.icon === option.key}
                onclick={() => void pickIcon(item, option.key)}
              >
                <option.icon class="size-4" />
              </button>
            {:else}
              <p class="col-span-8 text-xs text-muted-foreground">Kein Icon gefunden.</p>
            {/each}
          </div>
        </div>
      </Popover.Content>
    </Popover.Root>
  {/snippet}
</EditableList>
