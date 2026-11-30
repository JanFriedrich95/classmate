<script module lang="ts">
  // Eindeutige Input-IDs, falls der Button mehrfach auf einer Seite landet.
  let idCounter = 0;
</script>

<script lang="ts">
  import { addSubject, errorMessage, type Subject } from "$lib/ipc";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { COLOR_PALETTE } from "$lib/class-colors";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";

  /**
   * Sekundärer Button „Fach anlegen“ mit Inline-Popover (Name + Farbe), z. B. neben dem
   * Fach-Select im Klassen-Anlege-Dialog. Nutzt den bestehenden IPC-Command add_subject
   * (kein neuer Tauri-Command). Nach erfolgreichem Anlegen wird classesState über die
   * bestehende reload()-Mechanik aktualisiert und `onCreated` mit dem neuen Fach aufgerufen
   * (z. B. um es im Select vorzuselektieren).
   */
  let { onCreated }: { onCreated?: (subject: Subject) => void } = $props();

  const inputId = `add-subject-name-${++idCounter}`;

  let open = $state(false);
  let name = $state("");
  let color = $state(COLOR_PALETTE[0]);
  let error = $state<string | null>(null);
  let saving = $state(false);

  /** Nächste freie Palette-Farbe: erste Farbe, die noch kein bestehendes Fach verwendet. */
  const nextFreeColor = $derived(
    COLOR_PALETTE.find(
      (paletteColor) =>
        !classesState.subjects.some((s) => s.color.toLowerCase() === paletteColor.toLowerCase()),
    ) ?? COLOR_PALETTE[0],
  );

  /** Popover öffnen/schließen; beim Öffnen Formular zurücksetzen und Farbe vorbelegen. */
  function handleOpenChange(next: boolean) {
    open = next;
    if (next) {
      name = "";
      color = nextFreeColor;
      error = null;
      saving = false;
    }
  }

  /** Anlegen über add_subject — gleiche Validierung wie das Backend (gefüllt, ≤ 100 Zeichen). */
  async function handleAdd(event: SubmitEvent) {
    event.preventDefault();
    const trimmed = name.trim();
    if (!trimmed) {
      error = "Fachname darf nicht leer sein.";
      return;
    }
    if (trimmed.length > 100) {
      error = "Fachname darf höchstens 100 Zeichen lang sein.";
      return;
    }
    saving = true;
    error = null;
    try {
      const subject = await addSubject(trimmed, color);
      await classesState.reload();
      open = false;
      name = "";
      onCreated?.(subject);
    } catch (e) {
      // z. B. „Ein Fach namens … existiert bereits.“ als Klartext aus dem Backend.
      error = errorMessage(e);
    } finally {
      saving = false;
    }
  }
</script>

<Popover.Root open={open} onOpenChange={handleOpenChange}>
  <Popover.Trigger>
    {#snippet child({ props })}
      <Button variant="secondary" size="sm" {...props} title="Neues Fach direkt anlegen">
        <PlusIcon /> Fach anlegen
      </Button>
    {/snippet}
  </Popover.Trigger>
  <Popover.Content side="bottom" align="end" class="w-72 p-3">
    <form class="flex flex-col gap-2" onsubmit={handleAdd}>
      <p class="text-xs font-medium text-muted-foreground">Neues Fach anlegen</p>
      <div class="flex flex-col gap-1">
        <Label for={inputId} class="text-xs text-muted-foreground">Name (Pflicht, max. 100 Zeichen)</Label>
        <Input
          id={inputId}
          bind:value={name}
          placeholder="z. B. Mathematik"
          aria-label="Name des neuen Fachs"
          maxlength={100}
          class="h-8"
        />
      </div>
      <div class="flex flex-col gap-1">
        <span class="text-xs text-muted-foreground" id="{inputId}-color-label">Farbe (Pflicht)</span>
        <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-labelledby="{inputId}-color-label">
          {#each COLOR_PALETTE as paletteColor (paletteColor)}
            <button
              type="button"
              role="radio"
              aria-checked={color === paletteColor}
              title={paletteColor}
              class="size-5 rounded-md border-2 {color === paletteColor ? 'border-foreground' : 'border-transparent'}"
              style:background-color={paletteColor}
              onclick={() => (color = paletteColor)}
            ></button>
          {/each}
        </div>
      </div>
      {#if error}
        <p role="alert" class="text-xs text-destructive">{error}</p>
      {/if}
      <div class="flex justify-end gap-2">
        <Button type="button" variant="outline" size="sm" onclick={() => (open = false)}>Abbrechen</Button>
        <Button type="submit" size="sm" disabled={saving}>
          {saving ? "Wird angelegt …" : "Anlegen"}
        </Button>
      </div>
    </form>
  </Popover.Content>
</Popover.Root>
