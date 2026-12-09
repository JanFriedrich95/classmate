<script lang="ts" generics="T extends { id: number; name: string }">
  import type { Snippet } from "svelte";
  import { flip } from "svelte/animate";
  import { dragHandle, dragHandleZone, type DndEvent } from "svelte-dnd-action";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import { errorMessage } from "$lib/ipc";
  import { showToast } from "$lib/toast.svelte.js";
  import GripVerticalIcon from "@lucide/svelte/icons/grip-vertical";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import PlusIcon from "@lucide/svelte/icons/plus";

  /**
   * Gemeinsame Stammdaten-Liste (Fächer, Leistungsarten, Zeiterfassungs-Kategorien):
   * direkt editierbare Zeilen [Drag-Handle] [Icon/Farbe via Slot] [Name inline]
   * [Hoch/Runter] [Löschen], Ghost-Row zum Anlegen am Listenende. Die sichtbare
   * Reihenfolge IST die Sortierung — sie wird über reorderItems persistiert (Backend:
   * sort_order = Positionsindex, eine Transaktion). Ohne reorderItems (z. B. Kategorien
   * in ID-Reihenfolge) entfällt die Reorder-UI komplett (kein Drag-Handle, keine Pfeile).
   * Alle Mutationen laufen über die übergebenen Callbacks (bestehende Commands, kein eigener
   * IPC-Layer); Fehler werden als Toast gemeldet.
   */
  let {
    items,
    title,
    itemLabel,
    ariaLabel,
    ghostPlaceholder,
    emptyText,
    deleteHint,
    createItem,
    renameItem,
    deleteItem,
    reorderItems,
    leading,
  }: {
    /** Einträge in sichtbarer Reihenfolge (sort_order); T braucht id + name. */
    items: T[];
    /** Überschrift des Abschnitts, z. B. „Fächer“. */
    title: string;
    /** Singular-Label für aria-Labels/Dialog, z. B. „Fach“. */
    itemLabel: string;
    ariaLabel: string;
    /** Platzhalter der Ghost-Row, z. B. „Neues Fach…“. */
    ghostPlaceholder: string;
    /** Hinweis bei leerer Liste, z. B. „Noch keine Fächer angelegt.“ */
    emptyText: string;
    /** Erläuterung im Lösch-Dialog (z. B. In-Use-Schutz). */
    deleteHint: string;
    createItem: (name: string) => Promise<void>;
    renameItem: (item: T, name: string) => Promise<void>;
    deleteItem: (item: T) => Promise<void>;
    /** Optional: Persistiert eine neue Reihenfolge. Ohne Callback = keine Reorder-UI. */
    reorderItems?: (orderedIds: number[]) => Promise<void>;
    /** Slot für die feste 24px-Spalte links vom Namen (Icon-Picker, Farbkreis). */
    leading?: Snippet<[{ item: T }]>;
  } = $props();

  // Lokale DnD-Kopie des Server-Stands; wird bei jedem neuen items-Prop synchronisiert.
  let dndItems = $state<T[]>([]);
  $effect(() => {
    dndItems = items.map((item) => ({ ...item }));
  });

  // Inline-Editing: id der Zeile im Edit-Modus, plus Edit-Wert.
  let editingId = $state<number | null>(null);
  let editName = $state("");

  // Ghost-Row (Add-Flow): offen oder nicht, plus Eingabewert.
  let adding = $state(false);
  let newName = $state("");

  // Lösch-Dialog.
  let deleteTarget = $state<T | null>(null);
  let deleteOpen = $state(false);
  let deleting = $state(false);

  function startEdit(item: T) {
    editingId = item.id;
    editName = item.name;
  }

  function cancelEdit() {
    editingId = null;
  }

  /** Speichert den Inline-Edit (Enter oder Blur); Esc bricht ab. Leer = unverändert -> Abbruch. */
  async function saveEdit(item: T) {
    // Blur nach Enter/Esc ignorieren (Zeile ist dann nicht mehr im Edit-Modus).
    if (editingId !== item.id) return;
    const name = editName.trim();
    if (!name || name === item.name) {
      editingId = null;
      return;
    }
    try {
      await renameItem(item, name);
      editingId = null;
    } catch (e) {
      showToast(errorMessage(e));
      editingId = null;
    }
  }

  function onEditKeydown(event: KeyboardEvent, item: T) {
    if (event.key === "Enter") {
      event.preventDefault();
      void saveEdit(item);
    } else if (event.key === "Escape") {
      event.preventDefault();
      cancelEdit();
    }
  }

  function startAdd() {
    adding = true;
    newName = "";
  }

  function cancelAdd() {
    adding = false;
    newName = "";
  }

  /** Legt den Eintrag an (Enter oder Blur mit Text); Esc/leer+Blur bricht ab. */
  async function saveAdd() {
    if (!adding) return;
    const name = newName.trim();
    if (!name) {
      cancelAdd();
      return;
    }
    try {
      await createItem(name);
      adding = false;
      newName = "";
    } catch (e) {
      // Ghost bleibt offen, damit der Name korrigiert werden kann.
      showToast(errorMessage(e));
    }
  }

  function onAddKeydown(event: KeyboardEvent) {
    if (event.key === "Enter") {
      event.preventDefault();
      void saveAdd();
    } else if (event.key === "Escape") {
      event.preventDefault();
      cancelAdd();
    }
  }

  function askDelete(item: T) {
    deleteTarget = item;
    deleteOpen = true;
  }

  async function handleDelete() {
    const target = deleteTarget;
    if (!target || deleting) return;
    deleting = true;
    try {
      await deleteItem(target);
      deleteOpen = false;
      deleteTarget = null;
      if (editingId === target.id) editingId = null;
    } catch (e) {
      // z. B. In-Use-Meldung des Backends: als Toast, kein stiller Fehler.
      showToast(errorMessage(e));
      deleteOpen = false;
      deleteTarget = null;
    } finally {
      deleting = false;
    }
  }

  // ---------- Reihenfolge ----------

  function handleDndConsider(event: CustomEvent<DndEvent<T>>) {
    // Während des Drags lokal mitlaufen (optimistisch).
    dndItems = event.detail.items;
  }

  async function handleDndFinalize(event: CustomEvent<DndEvent<T>>) {
    if (!reorderItems) return;
    const newItems = event.detail.items;
    const newIds = newItems.map((item) => item.id);
    const oldIds = items.map((item) => item.id);
    dndItems = newItems;
    const changed =
      newIds.length === oldIds.length && newIds.some((id, i) => id !== oldIds[i]);
    if (!changed) return;
    try {
      await reorderItems(newIds);
    } catch (e) {
      // Rollback auf den letzten Server-Zustand.
      showToast(errorMessage(e));
      dndItems = items.map((item) => ({ ...item }));
    }
  }

  /** Tastatur-Alternative zum Drag&Drop: tauscht zwei Positionen (gleiches reorder-Command). */
  async function moveItem(id: number, direction: -1 | 1) {
    if (!reorderItems) return;
    const from = dndItems.findIndex((item) => item.id === id);
    const to = from + direction;
    if (from < 0 || to < 0 || to >= dndItems.length) return;
    const newItems = [...dndItems];
    const [moved] = newItems.splice(from, 1);
    newItems.splice(to, 0, moved);
    dndItems = newItems;
    try {
      await reorderItems(newItems.map((item) => item.id));
    } catch (e) {
      showToast(errorMessage(e));
      dndItems = items.map((item) => ({ ...item }));
    }
  }
</script>

<section class="rounded-md border bg-background" aria-label={ariaLabel}>
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">{title}</h2>
  </div>
  <div class="p-3">
    {#if dndItems.length > 0}
      {#if reorderItems}
        <!-- dnd-Zone: direktes <ul>, weil Svelte-Actions nicht an Komponenten hängen. -->
        <ul
          class="flex flex-col"
          use:dragHandleZone={{ items: dndItems, flipDurationMs: 150 }}
          onconsider={handleDndConsider}
          onfinalize={(e) => void handleDndFinalize(e)}
        >
          {#each dndItems as item, index (item.id)}
            <li
              animate:flip={{ duration: 150 }}
              class="flex h-10 items-center gap-1 border-b transition-colors hover:bg-muted/50"
            >
              <span
                use:dragHandle
                class="flex size-6 shrink-0 cursor-grab touch-none items-center justify-center text-muted-foreground"
                aria-label={`${itemLabel} ${item.name} verschieben`}
                title="Per Drag-and-Drop verschieben"
              >
                <GripVerticalIcon class="size-4" aria-hidden="true" />
              </span>
              <span class="flex size-6 shrink-0 items-center justify-center">
                {@render leading?.({ item })}
              </span>
              {#if editingId === item.id}
                <Input
                  bind:value={editName}
                  autofocus
                  class="h-7 flex-1"
                  aria-label={`${itemLabel} umbenennen`}
                  onkeydown={(e) => onEditKeydown(e, item)}
                  onblur={() => void saveEdit(item)}
                  onfocus={(e) => e.currentTarget.select()}
                />
              {:else}
                <button
                  type="button"
                  class="min-w-0 flex-1 truncate rounded-sm px-1 py-1 text-left text-sm outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring/50"
                  onclick={() => startEdit(item)}
                  title={`${itemLabel} ${item.name} umbenennen`}
                >
                  {item.name}
                </button>
              {/if}
              <Button
                variant="ghost"
                size="icon-xs"
                disabled={index === 0}
                onclick={() => void moveItem(item.id, -1)}
                aria-label={`${itemLabel} ${item.name} nach oben verschieben`}
                title="Nach oben"
              >
                <ArrowUpIcon />
              </Button>
              <Button
                variant="ghost"
                size="icon-xs"
                disabled={index === dndItems.length - 1}
                onclick={() => void moveItem(item.id, 1)}
                aria-label={`${itemLabel} ${item.name} nach unten verschieben`}
                title="Nach unten"
              >
                <ArrowDownIcon />
              </Button>
              <Button
                variant="ghost"
                size="icon-xs"
                onclick={() => askDelete(item)}
                aria-label={`${itemLabel} ${item.name} löschen`}
                title="Löschen"
              >
                <Trash2Icon />
              </Button>
            </li>
          {/each}
        </ul>
      {:else}
        <!-- Ohne reorderItems: feste Reihenfolge (z. B. ID-Reihenfolge), keine Reorder-UI. -->
        {#snippet row(item: T)}
          <li class="flex h-10 items-center gap-1 border-b transition-colors hover:bg-muted/50">
            <span class="size-6 shrink-0" aria-hidden="true"></span>
            <span class="flex size-6 shrink-0 items-center justify-center">
              {@render leading?.({ item })}
            </span>
            {#if editingId === item.id}
              <Input
                bind:value={editName}
                autofocus
                class="h-7 flex-1"
                aria-label={`${itemLabel} umbenennen`}
                onkeydown={(e) => onEditKeydown(e, item)}
                onblur={() => void saveEdit(item)}
                onfocus={(e) => e.currentTarget.select()}
              />
            {:else}
              <button
                type="button"
                class="min-w-0 flex-1 truncate rounded-sm px-1 py-1 text-left text-sm outline-none hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring/50"
                onclick={() => startEdit(item)}
                title={`${itemLabel} ${item.name} umbenennen`}
              >
                {item.name}
              </button>
            {/if}
            <Button
              variant="ghost"
              size="icon-xs"
              onclick={() => askDelete(item)}
              aria-label={`${itemLabel} ${item.name} löschen`}
              title="Löschen"
            >
              <Trash2Icon />
            </Button>
          </li>
        {/snippet}
        <ul class="flex flex-col">
          {#each dndItems as item (item.id)}
            {@render row(item)}
          {/each}
        </ul>
      {/if}
    {:else}
      <p class="pb-1 text-sm text-muted-foreground">{emptyText}</p>
    {/if}
    <!-- Ghost-Row: dezente Platzhalter-Zeile am Listenende statt Kopf-Formular. -->
    {#if adding}
      <div class="flex h-10 items-center gap-1 border-b">
        <span class="size-6 shrink-0" aria-hidden="true"></span>
        <span class="flex size-6 shrink-0 items-center justify-center text-muted-foreground" aria-hidden="true">
          <PlusIcon class="size-4" />
        </span>
        <Input
          bind:value={newName}
          autofocus
          class="h-7 flex-1"
          placeholder={ghostPlaceholder}
          aria-label={ghostPlaceholder}
          onkeydown={onAddKeydown}
          onblur={() => void saveAdd()}
        />
      </div>
    {:else}
      <button
        type="button"
        class="flex h-10 w-full items-center gap-1 border-b text-left text-sm text-muted-foreground transition-colors hover:bg-muted/50 hover:text-foreground"
        onclick={startAdd}
      >
        <span class="size-6 shrink-0" aria-hidden="true"></span>
        <span class="flex size-6 shrink-0 items-center justify-center" aria-hidden="true">
          <PlusIcon class="size-4" />
        </span>
        <span class="px-1">{ghostPlaceholder}</span>
      </button>
    {/if}
  </div>
</section>

<AlertDialog.Root bind:open={deleteOpen}>
  <AlertDialog.Content class="sm:max-w-sm">
    {#if deleteTarget}
      <AlertDialog.Header>
        <AlertDialog.Title>{itemLabel} „{deleteTarget.name}“ löschen?</AlertDialog.Title>
        <AlertDialog.Description>{deleteHint}</AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer>
        <AlertDialog.Cancel disabled={deleting}>Abbrechen</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          disabled={deleting}
          onclick={(event) => {
            // Schließen verhindern, bis das Löschen entschieden ist.
            event.preventDefault();
            void handleDelete();
          }}
        >
          {deleting ? "Löschen…" : "Löschen"}
        </AlertDialog.Action>
      </AlertDialog.Footer>
    {/if}
  </AlertDialog.Content>
</AlertDialog.Root>
