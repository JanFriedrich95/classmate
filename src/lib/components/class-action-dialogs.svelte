<script lang="ts">
  import type { ClassActions } from "$lib/class-actions.svelte.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { COLOR_PALETTE } from "$lib/class-colors";

  let { actions }: { actions: ClassActions } = $props();

  const state = $derived(actions.state);
</script>

{#if state.classToEdit}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Klasse bearbeiten"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.classToEdit.name}“ bearbeiten</h2>
      <form class="mt-3 flex flex-col gap-3" onsubmit={actions.handleUpdateClass}>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class-name" class="text-xs text-muted-foreground">Klassenname</Label>
          <Input
            id="edit-class-name"
            bind:value={state.editClassName}
            aria-label="Klassenname"
            class="h-8"
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class-subject" class="text-xs text-muted-foreground">Fach (Pflicht)</Label>
          <Select.Root
            type="single"
            items={classesState.subjects.map((s) => ({ value: String(s.id), label: s.name }))}
            value={actions.idToValue(state.editClassSubjectId)}
            onValueChange={(value) => {
              state.editClassSubjectId = actions.valueToId(value);
            }}
          >
            <Select.Trigger id="edit-class-subject" size="sm" class="w-full" aria-label="Fach der Klasse">
              <Select.Value placeholder="Fach wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each classesState.subjects as subject (subject.id)}
                <Select.Item value={String(subject.id)} label={subject.name}>
                  <span class="mr-1.5 inline-block size-2 rounded-full" style:background-color={subject.color} aria-hidden="true"></span>
                  {subject.name}
                </Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label class="text-xs text-muted-foreground">Farbe</Label>
          <div class="flex items-center gap-2">
            <!-- Vorschau der effektiven Farbe (Override ?? Fachfarbe des gewählten Fachs) -->
            <span
              class="size-6 shrink-0 rounded-md border border-border"
              style:background-color={actions.editEffectiveColor()}
              title={`Effektive Farbe: ${actions.editEffectiveColor()}`}
            ></span>
            <span class="text-xs text-muted-foreground">
              {state.editClassColor === null ? "Fachfarbe (Default)" : "Eigene Farbe"}
            </span>
          </div>
          <div class="flex flex-wrap items-center gap-1.5" role="radiogroup" aria-label="Eigene Farbe wählen">
            {#each COLOR_PALETTE as color (color)}
              <button
                type="button"
                role="radio"
                aria-checked={state.editClassColor === color}
                title={color}
                class="size-6 rounded-md border-2 {state.editClassColor === color ? 'border-foreground' : 'border-transparent'}"
                style:background-color={color}
                onclick={() => (state.editClassColor = color)}
              ></button>
            {/each}
            <Button
              type="button"
              variant={state.editClassColor === null ? "default" : "outline"}
              size="sm"
              class="h-6 px-2 text-xs"
              onclick={() => (state.editClassColor = null)}
              title="Zurück auf die Fachfarbe des Fachs"
            >
              Fachfarbe
            </Button>
          </div>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class-scheme" class="text-xs text-muted-foreground">Notenschema</Label>
          <Select.Root
            type="single"
            items={state.schemes.map((s) => ({ value: String(s.id), label: s.name }))}
            value={actions.idToValue(state.editClassSchemeId)}
            onValueChange={(value) => {
              state.editClassSchemeId = actions.valueToId(value);
              void actions.checkSchemeImpact();
            }}
          >
            <Select.Trigger id="edit-class-scheme" size="sm" class="w-full" aria-label="Notenschema der Klasse">
              <Select.Value placeholder="Notenschema wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each state.schemes as scheme (scheme.id)}
                <Select.Item value={String(scheme.id)} label={scheme.name}>{scheme.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        {#if state.editSchemeImpact && state.editSchemeImpact.out_of_range > 0}
          <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-2 py-1.5 text-xs text-destructive">
            Achtung: {state.editSchemeImpact.out_of_range} von {state.editSchemeImpact.total_grades} bestehenden Noten
            liegen außerhalb des Wertebereichs des neuen Schemas. Der Wechsel ist möglich, die betroffenen
            Noten bleiben gespeichert, sind aber ggf. nicht mehr gültig.
          </p>
        {/if}
        {#if state.editClassError}
          <p role="alert" class="text-xs text-destructive">{state.editClassError}</p>
        {/if}
        <div class="flex justify-end gap-2">
          <Button type="button" variant="outline" size="sm" onclick={() => (state.classToEdit = null)}>Abbrechen</Button>
          <Button type="submit" size="sm">Speichern</Button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if state.classToDelete}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Klasse löschen bestätigen"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.classToDelete.name}“ löschen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Alle Schüler, Leistungen und Noten dieser Klasse werden mitgelöscht.
      </p>
      {#if state.dialogError}
        <p role="alert" class="mt-2 text-xs text-destructive">{state.dialogError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (state.classToDelete = null)}>Abbrechen</Button>
        <Button variant="destructive" size="sm" onclick={() => void actions.handleDeleteClass()}>
          Löschen
        </Button>
      </div>
    </div>
  </div>
{/if}

{#if state.archiveTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${state.archiveTarget.name} archivieren bestätigen`}
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.archiveTarget.name}“ archivieren?</h2>
      <div class="mt-1 text-sm text-muted-foreground">
        <p>Folgen:</p>
        <ul class="mt-1 list-disc pl-5">
          <li>Die Klasse verschwindet aus allen Standard-Ansichten (Dashboard, Klassenübersicht, Dropdowns).</li>
          <li>Im Archiv (/classes/archive) bleibt sie mit allen Schülern, Leistungen und Noten voll einsehbar.</li>
          <li>Die Daten bleiben unverändert erhalten und können weiterhin bearbeitet werden.</li>
        </ul>
      </div>
      {#if state.archiveError}
        <p role="alert" class="mt-2 text-xs text-destructive">{state.archiveError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (state.archiveTarget = null)}>Abbrechen</Button>
        <Button size="sm" onclick={() => void actions.handleArchive()}>Archivieren</Button>
      </div>
    </div>
  </div>
{/if}

{#if state.promoteTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${state.promoteTarget.name} hochstufen`}
  >
    <div class="w-full max-w-md rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.promoteTarget.name}“ hochstufen</h2>
      <form class="mt-3 flex flex-col gap-3" onsubmit={actions.handlePromote}>
        <div class="flex flex-col gap-1.5">
          <Label for="promote-name" class="text-xs text-muted-foreground">
            Name der neuen Klasse (muss sich von „{state.promoteTarget.name}“ unterscheiden)
          </Label>
          <Input
            id="promote-name"
            bind:value={state.promoteName}
            aria-label="Name der neuen Klasse"
            class="h-8"
          />
        </div>
        <div class="rounded-md border bg-muted/40 px-2.5 py-2 text-xs text-muted-foreground">
          <p class="font-medium text-foreground">Konsequenzen:</p>
          <ul class="mt-1 list-disc pl-4">
            <li>Alle Schüler werden als <strong>neue Datensätze</strong> in die neue Klasse übernommen.</li>
            <li>Noten und Leistungen bleiben vollständig an der alten Klasse — die neue Klasse startet <strong>ohne Bewertungen</strong>.</li>
            <li>Das Notenschema wird übernommen.</li>
            <li>Die alte Klasse „{state.promoteTarget.name}“ wird <strong>archiviert</strong> (nur noch im Archiv sichtbar).</li>
          </ul>
        </div>
        {#if state.promoteError}
          <p role="alert" class="text-xs text-destructive">{state.promoteError}</p>
        {/if}
        <div class="flex justify-end gap-2">
          <Button type="button" variant="outline" size="sm" onclick={() => (state.promoteTarget = null)}>
            Abbrechen
          </Button>
          <Button type="submit" size="sm" disabled={state.promoteSaving}>
            {state.promoteSaving ? "Wird hochgestuft …" : "Hochstufen"}
          </Button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if state.restoreTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${state.restoreTarget.name} wiederherstellen bestätigen`}
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.restoreTarget.name}“ wiederherstellen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Die Klasse wird wieder in allen Standard-Ansichten (Dashboard, Klassenübersicht, Dropdowns)
        angezeigt. Alle Daten bleiben erhalten.
      </p>
      {#if state.restoreError}
        <p role="alert" class="mt-2 text-xs text-destructive">{state.restoreError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (state.restoreTarget = null)}>Abbrechen</Button>
        <Button size="sm" disabled={state.restoreSaving} onclick={() => void actions.handleRestore()}>
          {state.restoreSaving ? "Wird wiederhergestellt …" : "Wiederherstellen"}
        </Button>
      </div>
    </div>
  </div>
{/if}
