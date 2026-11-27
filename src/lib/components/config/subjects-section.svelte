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

  // Inline-Umbenennen eines Fachs.
  let editingId = $state<number | null>(null);
  let editName = $state("");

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
  }

  async function handleAdd(event: SubmitEvent) {
    event.preventDefault();
    const name = newName.trim();
    if (!name) {
      addError = "Bitte einen Fachnamen eingeben.";
      return;
    }
    try {
      await addSubject(name);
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
      await updateSubject(subject.id, name);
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
    <form class="flex items-center gap-1" onsubmit={handleAdd}>
      <Input
        bind:value={newName}
        placeholder="z. B. Mathematik"
        aria-label="Name des neuen Fachs"
        class="h-8"
      />
      <Button type="submit" size="icon-sm" aria-label="Fach anlegen" title="Fach anlegen">
        <PlusIcon />
      </Button>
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
          <li class="flex items-center gap-1">
            {#if editingId === subject.id}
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
            {:else}
              <span class="flex-1 truncate px-2 py-1.5 text-sm">{subject.name}</span>
              <Button
                variant="ghost"
                size="icon-sm"
                onclick={() => startEdit(subject)}
                aria-label={`Fach ${subject.name} umbenennen`}
                title="Umbenennen"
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
          Das Fach wird dauerhaft entfernt. Das ist nur möglich, solange keine Leistung
          das Fach verwendet.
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
