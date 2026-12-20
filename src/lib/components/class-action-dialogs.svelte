<script lang="ts">
  import type { ClassActions } from "$lib/class-actions.svelte.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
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

{#if state.duplicateTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${state.duplicateTarget.name} duplizieren`}
  >
    <div class="w-full max-w-md rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{state.duplicateTarget.name}“ duplizieren</h2>
      <form class="mt-3 flex flex-col gap-3" onsubmit={actions.handleDuplicate}>
        <div class="flex flex-col gap-1.5">
          <Label for="duplicate-name" class="text-xs text-muted-foreground">Klassenname</Label>
          <Input
            id="duplicate-name"
            bind:value={state.duplicateName}
            aria-label="Klassenname"
            class="h-8"
            maxlength={100}
            required
          />
          <p class="text-xs text-muted-foreground">
            Der Name darf unverändert bleiben oder auch bei einer anderen Klasse bereits vergeben sein.
          </p>
        </div>

        <div class="flex items-start gap-2">
          <Checkbox id="duplicate-copy-comments" bind:checked={state.duplicateCopyComments} />
          <div class="flex flex-col gap-1">
            <Label for="duplicate-copy-comments" class="text-xs font-normal">
              Schülerkommentare übernehmen
            </Label>
            <p class="text-xs text-muted-foreground">
              Übernimmt ausschließlich die allgemeinen Schülerkommentare. Notizen an einzelnen Noten
              werden bei aktivierter Leistungskopie weiterhin mitkopiert.
            </p>
          </div>
        </div>

        <div class="flex items-start gap-2">
          <Checkbox id="duplicate-copy-grades" bind:checked={state.duplicateCopyGrades} />
          <div class="flex flex-col gap-1">
            <Label for="duplicate-copy-grades" class="text-xs font-normal">
              Leistungen duplizieren
            </Label>
            <p class="text-xs text-muted-foreground">
              Kopiert alle Leistungen einschließlich zugehöriger Noten, Aufgaben, Aufgabenpunkte und
              Einzelnoten. Ohne diese Option werden keine Bewertungsdaten kopiert.
            </p>
            {#if state.duplicateCopyGrades}
              <p
                role="alert"
                class="rounded-md border border-amber-500/50 bg-amber-500/10 px-2 py-1.5 text-xs text-amber-700 dark:text-amber-300"
              >
                Achtung: Alle Leistungen der Klasse einschließlich Noten, Aufgaben, Punkten und
                Einzelnoten werden dupliziert.
              </p>
            {/if}
          </div>
        </div>

        <div class="flex items-start gap-2">
          <Checkbox id="duplicate-archive-source" bind:checked={state.duplicateArchiveSource} />
          <div class="flex flex-col gap-1">
            <Label for="duplicate-archive-source" class="text-xs font-normal">
              Original archivieren
            </Label>
            <p class="text-xs text-muted-foreground">
              Alle zur Quellklasse gehörenden Leistungen und Noten bleiben dort erhalten und werden
              mit der archivierten Klasse aus den Standardansichten ausgeblendet. Leistungen und Noten
              erhalten kein eigenes Archiv-Flag. Die neue Klasse bleibt in allen Fällen aktiv.
            </p>
          </div>
        </div>

        <p class="text-xs text-muted-foreground">
          Schüler werden immer als neue Datensätze mit neuen IDs kopiert. Fach, Notenschema und Farbe
          der Quellklasse werden übernommen.
        </p>
        {#if state.duplicateError && !state.duplicateConfirmOpen}
          <p role="alert" class="text-xs text-destructive">{state.duplicateError}</p>
        {/if}
        <div class="flex justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onclick={() => (state.duplicateTarget = null)}
          >
            Abbrechen
          </Button>
          <Button
            type="submit"
            size="sm"
            disabled={state.duplicateSaving || state.duplicateCreated}
          >
            {state.duplicateSaving ? "Wird dupliziert …" : "Duplizieren"}
          </Button>
        </div>
      </form>
    </div>
  </div>

  {#if state.duplicateConfirmOpen}
    <div
      class="fixed inset-0 z-[60] flex items-center justify-center bg-black/50 p-4"
      role="dialog"
      aria-modal="true"
      aria-label="Originalarchivierung beim Duplizieren bestätigen"
    >
      <div class="w-full max-w-md rounded-md border bg-background p-4 shadow-lg">
        <h2 class="text-sm font-semibold">Original archivieren und duplizieren?</h2>
        <dl class="mt-3 flex flex-col gap-1.5 text-xs">
          <div class="flex justify-between gap-3">
            <dt class="text-muted-foreground">Quellklasse</dt>
            <dd class="text-right font-medium">{state.duplicateTarget.name}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-muted-foreground">Neuer Klassenname</dt>
            <dd class="text-right font-medium">{state.duplicateName}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-muted-foreground">Leistungen duplizieren</dt>
            <dd class="text-right font-medium">{state.duplicateCopyGrades ? "Ja" : "Nein"}</dd>
          </div>
          <div class="flex justify-between gap-3">
            <dt class="text-muted-foreground">Schülerkommentare übernehmen</dt>
            <dd class="text-right font-medium">{state.duplicateCopyComments ? "Ja" : "Nein"}</dd>
          </div>
        </dl>
        <p
          role="alert"
          class="mt-3 rounded-md border border-amber-500/50 bg-amber-500/10 px-2.5 py-2 text-xs text-amber-700 dark:text-amber-300"
        >
          Warnung: Die Originalklasse „{state.duplicateTarget.name}“ einschließlich aller zugehörigen
          Leistungen und Noten wird archiviert.
        </p>
        {#if state.duplicateError}
          <p role="alert" class="mt-2 text-xs text-destructive">{state.duplicateError}</p>
        {/if}
        <div class="mt-4 flex justify-end gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={state.duplicateSaving}
            onclick={actions.cancelDuplicateArchive}
          >
            Abbrechen
          </Button>
          <Button
            type="button"
            size="sm"
            disabled={state.duplicateSaving || state.duplicateCreated}
            onclick={() => void actions.confirmDuplicateArchive()}
          >
            {state.duplicateSaving ? "Wird dupliziert …" : "Original archivieren und duplizieren"}
          </Button>
        </div>
      </div>
    </div>
  {/if}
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
