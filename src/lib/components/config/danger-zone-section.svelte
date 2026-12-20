<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    createBackup,
    deleteEntity,
    deletionPreview,
    errorMessage,
    listClasses,
    listGradingSchemes,
    listSubjects,
    resetDatabase,
    type Class,
    type DeletionKind,
    type DeletionPreview,
    type GradingScheme,
    type Subject,
  } from "$lib/ipc";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import AlertTriangleIcon from "@lucide/svelte/icons/alert-triangle";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  // GitHub-Stil: klar abgesetzter, rot gerahmter Abschnitt am Ende des Daten-Bereichs.
  type Status = { kind: "success" | "error" | "info"; text: string };
  let status = $state<Status | null>(null);
  let busy = $state(false);

  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let schemes = $state<GradingScheme[]>([]);
  let loadError = $state<string | null>(null);

  // Aufklappbare Auswahl „Gezielt löschen“ (je Zeile ein Löschen-Button).
  let pickerOpen = $state(false);

  // Bestätigungsdialog mit getippter Bestätigung (Name der Einheit).
  let pending = $state<{ kind: DeletionKind; id: number; preview: DeletionPreview } | null>(null);
  let typed = $state("");

  // Bestätigungsdialog Datenbank-Reset (getippte Bestätigung „RESET“).
  let resetOpen = $state(false);
  let resetTyped = $state("");

  const RESET_CONFIRM = "RESET";
  const dbFilter = [{ name: "SQLite-Datenbank", extensions: ["sqlite", "db"] }];

  function defaultBackupName(): string {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    return `classmate-backup-${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}.sqlite`;
  }

  async function loadLists() {
    try {
      const [c, s, g] = await Promise.all([
        listClasses(true),
        listSubjects(),
        listGradingSchemes(),
      ]);
      classes = c;
      subjects = s;
      schemes = g;
      loadError = null;
    } catch (e) {
      loadError = errorMessage(e);
    }
  }

  $effect(() => {
    void loadLists();
  });

  /** Nerd-Statistics (gleicher read-Zugriff) über die Änderung informieren. */
  function notifyDbChanged() {
    window.dispatchEvent(new CustomEvent("classmate:db-changed"));
  }

  /** Zusammenfassung der betroffenen Datensätze für den Bestätigungsdialog. */
  function summaryText(p: DeletionPreview): string {
    const parts: string[] = [];
    if (p.students > 0) parts.push(`${p.students} Schüler`);
    if (p.exams > 0) parts.push(`${p.exams} Leistungen`);
    if (p.grades > 0) parts.push(`${p.grades} Noten`);
    if (p.exam_tasks > 0) parts.push(`${p.exam_tasks} Aufgaben`);
    if (p.task_points > 0) parts.push(`${p.task_points} Punkteinträge`);
    return parts.length > 0 ? parts.join(", ") : "keine abhängigen Datensätze";
  }

  /**
   * Schutzmechanismus: automatisches Backup über Datei-Dialog mit Default-Pfad.
   * Liefert den Backup-Pfad oder null, wenn der Nutzer abbricht (dann wird NICHTS gelöscht).
   */
  async function backupViaDialog(): Promise<string | null> {
    const target = await save({ defaultPath: defaultBackupName(), filters: dbFilter });
    if (!target) return null;
    await createBackup(target);
    return target;
  }

  async function openDelete(kind: DeletionKind, id: number) {
    status = null;
    try {
      const preview = await deletionPreview(kind, id);
      pending = { kind, id, preview };
      typed = "";
    } catch (e) {
      status = { kind: "error", text: errorMessage(e) };
    }
  }

  function handlePendingOpenChange(open_: boolean) {
    if (!open_ && !busy) {
      pending = null;
      typed = "";
    }
  }

  async function confirmDelete() {
    const p = pending;
    if (!p || busy || p.preview.blocked || typed !== p.preview.confirm_text) return;
    busy = true;
    status = null;
    try {
      const backupPath = await backupViaDialog();
      if (!backupPath) {
        status = { kind: "info", text: "Abgebrochen — ohne Backup wird nichts gelöscht." };
        pending = null;
        typed = "";
        return;
      }
      const result = await deleteEntity(p.kind, p.id);
      status = {
        kind: "success",
        text: `Gelöscht: „${result.label}“ (${summaryText(result)}). Backup: ${backupPath}`,
      };
      pending = null;
      typed = "";
      await loadLists();
      notifyDbChanged();
    } catch (e) {
      status = { kind: "error", text: errorMessage(e) };
    } finally {
      busy = false;
    }
  }

  function handleResetOpenChange(open_: boolean) {
    if (!open_ && !busy) {
      resetOpen = false;
      resetTyped = "";
    }
  }

  async function confirmReset() {
    if (resetTyped !== RESET_CONFIRM || busy) return;
    busy = true;
    status = null;
    try {
      const backupPath = await backupViaDialog();
      if (!backupPath) {
        status = { kind: "info", text: "Abgebrochen — ohne Backup wird nichts gelöscht." };
        resetOpen = false;
        resetTyped = "";
        return;
      }
      await resetDatabase();
      status = {
        kind: "success",
        text: `Datenbank zurückgesetzt (frisches Schema, alle Migrationen von null durchlaufen). Backup: ${backupPath}. Die App lädt in 2 s neu …`,
      };
      resetOpen = false;
      resetTyped = "";
      window.setTimeout(() => window.location.reload(), 2000);
    } catch (e) {
      status = { kind: "error", text: `Zurücksetzen fehlgeschlagen: ${errorMessage(e)}` };
      busy = false;
    }
  }

  function schemeKindLabel(s: GradingScheme): string {
    return s.kind === "points" ? "Notenpunkte" : "Noten";
  }
</script>

<section
  class="rounded-md border border-destructive/60 bg-destructive/5"
  aria-label="Gefahrenzone"
>
  <div class="border-b border-destructive/40 px-3 py-2">
    <h2 class="flex items-center gap-1.5 text-sm font-semibold text-destructive">
      <AlertTriangleIcon class="size-4" />
      Gefahrenzone
    </h2>
  </div>
  <div class="flex flex-col gap-3 p-3">
    <p class="text-xs text-muted-foreground">
      Destruktive Vorgänge — nicht rückgängig zu machen. Vor JEDEM Löschen wird automatisch ein
      Backup an einen von dir gewählten Ort geschrieben (Datei-Dialog); brichst du dort ab,
      wird nichts gelöscht. Zusätzlich musst du den Namen der Einheit bzw. „{RESET_CONFIRM}“
      tippen.
    </p>
    <div class="flex flex-wrap items-center gap-2">
      <Button
        variant="outline"
        size="sm"
        disabled={busy}
        aria-expanded={pickerOpen}
        onclick={() => (pickerOpen = !pickerOpen)}
      >
        <Trash2Icon />
        Gezielt löschen …
      </Button>
      <Button
        variant="destructive"
        size="sm"
        disabled={busy}
        onclick={() => {
          resetOpen = true;
          resetTyped = "";
        }}
      >
        <AlertTriangleIcon />
        Datenbank zurücksetzen …
      </Button>
    </div>
    {#if status}
      <p
        role={status.kind === "error" ? "alert" : "status"}
        class="break-all rounded-md border px-2 py-1.5 text-xs {status.kind === "error"
          ? 'border-destructive/50 bg-destructive/10 text-destructive'
          : status.kind === "info"
            ? 'border-border bg-muted/40 text-muted-foreground'
            : 'border-primary/30 bg-primary/5 text-foreground'}"
      >
        {status.text}
      </p>
    {/if}

    {#if pickerOpen}
      <div class="flex flex-col gap-3 rounded-md border border-destructive/30 bg-background p-2">
        {#if loadError}
          <p role="alert" class="text-xs text-destructive">{loadError}</p>
        {/if}

        <div class="flex flex-col gap-1">
          <h3 class="text-xs font-medium text-muted-foreground">Klassen (inkl. Archiv)</h3>
          {#each classes as c (c.id)}
            {@const subjectName = subjects.find((s) => s.id === c.subject_id)?.name}
            <div class="flex items-center justify-between gap-2 rounded px-1 py-0.5">
              <span class="truncate text-sm">
                {c.name}{#if subjectName}
                  <span class="text-muted-foreground"> · {subjectName}</span>{/if}{#if c.archived}<span class="text-xs text-muted-foreground"> (archiviert)</span>{/if}
              </span>
              <Button
                variant="ghost"
                size="sm"
                class="text-destructive hover:text-destructive"
                disabled={busy}
                onclick={() => void openDelete("class", c.id)}
              >
                <Trash2Icon />
                Löschen
              </Button>
            </div>
          {:else}
            <p class="px-1 text-xs text-muted-foreground">Keine Klassen vorhanden.</p>
          {/each}
        </div>

        <div class="flex flex-col gap-1">
          <h3 class="text-xs font-medium text-muted-foreground">Fächer</h3>
          {#each subjects as s (s.id)}
            <div class="flex items-center justify-between gap-2 rounded px-1 py-0.5">
              <span class="flex items-center gap-1.5 truncate text-sm">
                <span class="size-2.5 shrink-0 rounded-full" style:background-color={s.color} aria-hidden="true"></span>
                <span class="truncate">{s.name}</span>
              </span>
              <Button
                variant="ghost"
                size="sm"
                class="text-destructive hover:text-destructive"
                disabled={busy}
                onclick={() => void openDelete("subject", s.id)}
              >
                <Trash2Icon />
                Löschen
              </Button>
            </div>
          {:else}
            <p class="px-1 text-xs text-muted-foreground">Keine Fächer vorhanden.</p>
          {/each}
        </div>

        <div class="flex flex-col gap-1">
          <h3 class="text-xs font-medium text-muted-foreground">Notenschemata</h3>
          {#each schemes as g (g.id)}
            <div class="flex items-center justify-between gap-2 rounded px-1 py-0.5">
              <span class="truncate text-sm">
                {g.name}<span class="text-xs text-muted-foreground"> ({schemeKindLabel(g)})</span>
              </span>
              <Button
                variant="ghost"
                size="sm"
                class="text-destructive hover:text-destructive"
                disabled={busy}
                onclick={() => void openDelete("grading_scheme", g.id)}
              >
                <Trash2Icon />
                Löschen
              </Button>
            </div>
          {:else}
            <p class="px-1 text-xs text-muted-foreground">Keine Notenschemata vorhanden.</p>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</section>

<!-- Bestätigungsdialog gezieltes Löschen: getippte Bestätigung + Zusammenfassung. -->
<AlertDialog.Root open={pending !== null} onOpenChange={handlePendingOpenChange}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>
        {#if pending}„{pending.preview.label}“ löschen?{/if}
      </AlertDialog.Title>
      <AlertDialog.Description>
        {#if pending}
          <span class="block">
            Es werden gelöscht: <strong>{summaryText(pending.preview)}</strong>. Dieser Vorgang
            kann nicht rückgängig gemacht werden. Vor dem Löschen wird ein Backup an einen von
            dir gewählten Ort geschrieben.
          </span>
          {#if pending.preview.blocked}
            <span class="mt-1 block font-medium text-destructive">
              {pending.preview.block_reason}
            </span>
          {/if}
        {/if}
      </AlertDialog.Description>
    </AlertDialog.Header>
    {#if pending && !pending.preview.blocked}
      <div class="flex flex-col gap-1.5">
        <Label for="delete-confirm-input" class="text-xs text-muted-foreground">
          Zum Bestätigen „{pending.preview.confirm_text}“ eingeben
        </Label>
        <Input
          id="delete-confirm-input"
          bind:value={typed}
          class="h-8"
          autocomplete="off"
          aria-label="Bestätigung durch Eintippen des Namens"
        />
      </div>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={busy}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={busy ||
          !pending ||
          pending.preview.blocked ||
          typed !== pending.preview.confirm_text}
        onclick={(event) => {
          event.preventDefault();
          void confirmDelete();
        }}
      >
        {busy ? "Löschen …" : "Endgültig löschen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<!-- Bestätigungsdialog Datenbank-Reset: getippte Bestätigung „RESET“. -->
<AlertDialog.Root open={resetOpen} onOpenChange={handleResetOpenChange}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Datenbank zurücksetzen?</AlertDialog.Title>
      <AlertDialog.Description>
        <span class="block">
          ALLE Daten werden gelöscht (Klassen, Schüler, Leistungen, Noten, Fächer, Notenschemata,
          Einstellungen) und ein frisches Schema wird angelegt — alle Migrationen laufen von
          null durch. Danach lädt die App neu. Vorher wird ein Backup an einen von dir gewählten
          Ort geschrieben.
        </span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <div class="flex flex-col gap-1.5">
      <Label for="reset-confirm-input" class="text-xs text-muted-foreground">
        Zum Bestätigen „{RESET_CONFIRM}“ eingeben
      </Label>
      <Input
        id="reset-confirm-input"
        bind:value={resetTyped}
        class="h-8"
        autocomplete="off"
        aria-label="Bestätigung durch Eintippen von RESET"
      />
    </div>
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={busy}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={busy || resetTyped !== RESET_CONFIRM}
        onclick={(event) => {
          event.preventDefault();
          void confirmReset();
        }}
      >
        {busy ? "Zurücksetzen …" : "Alles löschen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
