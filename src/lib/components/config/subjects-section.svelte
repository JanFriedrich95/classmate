<script lang="ts">
  import {
    addSubject,
    deleteSubject,
    errorMessage,
    listSubjects,
    updateSubject,
    type Subject,
  } from "$lib/ipc";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { COLOR_PALETTE } from "$lib/class-colors";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import CheckIcon from "@lucide/svelte/icons/check";
  import XIcon from "@lucide/svelte/icons/x";

  let subjects = $state<Subject[]>([]);
  let loadError = $state<string | null>(null);
  // Pro Bereich ein eigener Fehler-State, damit die Meldung inline am betroffenen Formular steht.
  let addError = $state<string | null>(null);
  let editError = $state<string | null>(null);
  let deleteError = $state<string | null>(null);

  let newName = $state("");
  // Fachfarbe für das neue Fach (Pflicht, feste Palette; vorbelegt erste Farbe).
  let newColor = $state<string>(COLOR_PALETTE[0]);

  // Inline-Bearbeiten eines Fachs (Name + Farbe).
  let editingId = $state<number | null>(null);
  let editName = $state("");
  let editColor = $state<string>(COLOR_PALETTE[0]);

  // Lösch-Kandidat für den Bestätigungsdialog.
  let subjectToDelete = $state<Subject | null>(null);
  let deleteOpen = $state(false);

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

  async function handleAdd(event: SubmitEvent) {
    event.preventDefault();
    const name = newName.trim();
    if (!name) {
      addError = "Bitte einen Fachnamen eingeben.";
      return;
    }
    try {
      await addSubject(name, newColor);
      newName = "";
      addError = null;
      loadError = null;
      await reload();
    } catch (e) {
      addError = errorMessage(e);
    }
  }

  function startEdit(subject: Subject) {
    editingId = subject.id;
    editName = subject.name;
    editColor = subject.color;
    editError = null;
  }

  function cancelEdit() {
    editingId = null;
    editError = null;
  }

  async function handleSave(subject: Subject) {
    const name = editName.trim();
    if (!name) {
      editError = "Der Fachname darf nicht leer sein.";
      return;
    }
    try {
      await updateSubject(subject.id, name, editColor);
      editingId = null;
      editError = null;
      loadError = null;
      await reload();
    } catch (e) {
      editError = errorMessage(e);
    }
  }

  function askDelete(subject: Subject) {
    subjectToDelete = subject;
    deleteError = null;
    deleteOpen = true;
  }

  async function handleDelete() {
    const subject = subjectToDelete;
    if (!subject) return;
    deleteError = null;
    try {
      await deleteSubject(subject.id);
      deleteOpen = false;
      subjectToDelete = null;
      if (editingId === subject.id) editingId = null;
      loadError = null;
      await reload();
    } catch (e) {
      // z. B. In-Use-Meldung mit Anzahl verwendender Leistungen.
      deleteError = errorMessage(e);
    }
  }
</script>

<section class="rounded-md border bg-background" aria-label="Fächer">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Fächer</h2>
  </div>
  <div class="flex flex-col gap-2 p-3">
    <form class="flex flex-col gap-1.5" onsubmit={handleAdd}>
      <div class="flex items-center gap-1">
        <Input
          bind:value={newName}
          placeholder="z. B. Mathematik"
          aria-label="Name des neuen Fachs"
          class="h-8"
        />
        <Button type="submit" size="icon-sm" aria-label="Fach anlegen" title="Fach anlegen">
          <PlusIcon />
        </Button>
      </div>
      <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Fachfarbe wählen">
        {#each COLOR_PALETTE as color (color)}
          <button
            type="button"
            role="radio"
            aria-checked={newColor === color}
            title={color}
            class="size-5 rounded-md border-2 {newColor === color ? 'border-foreground' : 'border-transparent'}"
            style:background-color={color}
            onclick={() => (newColor = color)}
          ></button>
        {/each}
      </div>
    </form>
    {#if addError}
      <p role="alert" class="text-xs text-destructive">{addError}</p>
    {/if}
    {#if loadError}
      <p role="alert" class="text-xs text-destructive">{loadError}</p>
    {/if}
    {#if subjects.length > 0}
      <ul class="flex flex-col gap-0.5">
        {#each subjects as subject (subject.id)}
          <li class="flex flex-col gap-1">
            {#if editingId === subject.id}
              <div class="flex items-center gap-1">
                <Input bind:value={editName} aria-label="Fachname" class="h-7 flex-1" />
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => void handleSave(subject)}
                  aria-label={`Fach ${subject.name} speichern`}
                  title="Speichern"
                >
                  <CheckIcon />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={cancelEdit}
                  aria-label="Bearbeiten abbrechen"
                  title="Abbrechen"
                >
                  <XIcon />
                </Button>
              </div>
              <div class="flex flex-wrap items-center gap-1.5 pl-1" role="radiogroup" aria-label="Fachfarbe wählen">
                {#each COLOR_PALETTE as color (color)}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={editColor === color}
                    title={color}
                    class="size-5 rounded-md border-2 {editColor === color ? 'border-foreground' : 'border-transparent'}"
                    style:background-color={color}
                    onclick={() => (editColor = color)}
                  ></button>
                {/each}
              </div>
            {:else}
              <div class="flex items-center gap-1">
                <!-- Farbpunkt in der Fachfarbe -->
                <span
                  class="ml-2 size-2.5 shrink-0 rounded-full"
                  style:background-color={subject.color}
                  title={`Fachfarbe: ${subject.color}`}
                  aria-hidden="true"
                ></span>
                <span class="flex-1 truncate px-2 py-1.5 text-sm">{subject.name}</span>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => startEdit(subject)}
                  aria-label={`Fach ${subject.name} bearbeiten`}
                  title="Name/Farbe bearbeiten"
                >
                  <PencilIcon />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => askDelete(subject)}
                  aria-label={`Fach ${subject.name} löschen`}
                  title="Löschen"
                >
                  <Trash2Icon />
                </Button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if editError}
        <p role="alert" class="text-xs text-destructive">{editError}</p>
      {/if}
    {:else if !loadError}
      <p class="text-sm text-muted-foreground">Noch keine Fächer angelegt.</p>
    {/if}
  </div>
</section>

<Dialog.Root bind:open={deleteOpen}>
  <Dialog.Content class="sm:max-w-sm">
    {#if subjectToDelete}
      <Dialog.Header>
        <Dialog.Title>Fach „{subjectToDelete.name}“ löschen?</Dialog.Title>
        <Dialog.Description>
          Das Fach wird dauerhaft entfernt. Das ist nur möglich, solange keine Klasse
          dieses Fach verwendet (Migration 0010: eine Klasse = ein Fach).
        </Dialog.Description>
      </Dialog.Header>
      {#if deleteError}
        <p role="alert" class="text-xs text-destructive">{deleteError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (deleteOpen = false)}>Abbrechen</Button>
        <Button variant="destructive" onclick={() => void handleDelete()}>Löschen</Button>
      </Dialog.Footer>
    {/if}
  </Dialog.Content>
</Dialog.Root>
