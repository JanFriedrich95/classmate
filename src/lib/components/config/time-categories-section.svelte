<script lang="ts">
  import {
    createTimeCategory,
    deleteTimeCategory,
    errorMessage,
    listTimeCategories,
    updateTimeCategory,
    type TimeCategory,
  } from "$lib/ipc";
  import EditableList from "$lib/components/settings/EditableList.svelte";
  import { categoryChartColor } from "$lib/time-categories.js";

  let categories = $state<TimeCategory[]>([]);
  let loadError = $state<string | null>(null);

  // Start: Kategorien laden (ID-Reihenfolge, Migration 0019).
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        categories = await listTimeCategories();
        loadError = null;
      } catch (e) {
        loadError = errorMessage(e);
      }
    })();
  });

  async function reload() {
    categories = await listTimeCategories();
  }

  async function createCategory(name: string) {
    await createTimeCategory({ name });
    await reload();
  }

  async function renameCategory(category: TimeCategory, name: string) {
    // Umbenennen ist auch bei verwendeten Kategorien erlaubt (time_entries verweisen
    // per ID, der Name ist reine Anzeige).
    await updateTimeCategory(category.id, { name });
    await reload();
  }

  async function deleteCategoryById(category: TimeCategory) {
    // In-Use-Schutz und Last-Kategorie-Sperre kommen als Klartext-Fehler aus dem Backend
    // und werden im Lösch-Dialog bzw. als Toast angezeigt (EditableList).
    await deleteTimeCategory(category.id);
    await reload();
  }
</script>

{#if loadError}
  <p role="alert" class="text-xs text-destructive">{loadError}</p>
{/if}
<EditableList
  items={categories}
  title="Kategorien (Zeiterfassung)"
  itemLabel="Kategorie"
  ariaLabel="Zeiterfassungs-Kategorien"
  ghostPlaceholder="Neue Kategorie…"
  emptyText="Noch keine Kategorien angelegt."
  deleteHint="Die Kategorie wird dauerhaft entfernt. Das ist nur möglich, solange kein Zeiteintrag diese Kategorie verwendet und solange es nicht die letzte verbleibende Kategorie ist."
  createItem={createCategory}
  renameItem={renameCategory}
  deleteItem={deleteCategoryById}
>
  {#snippet leading({ item }: { item: TimeCategory })}
    <!-- Farbpunkt der Kategorie (Palette nach ID-Position, siehe time-categories.ts) -->
    <span
      class="size-4 rounded-full border border-black/10 dark:border-white/10"
      style:background-color={categoryChartColor(categories, item.id)}
      aria-hidden="true"
    ></span>
  {/snippet}
</EditableList>
