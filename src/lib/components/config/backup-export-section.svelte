<script lang="ts">
  import { open, save } from "@tauri-apps/plugin-dialog";
  import {
    createBackup,
    errorMessage,
    exportCsv,
    restoreBackup,
    type RestoreResult,
  } from "$lib/ipc";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import DatabaseBackupIcon from "@lucide/svelte/icons/database-backup";
  import UploadIcon from "@lucide/svelte/icons/upload";
  import FileSpreadsheetIcon from "@lucide/svelte/icons/file-spreadsheet";

  // Inline-Statusmeldungen (keine Alerts): Erfolg mit Zielpfad, Fehler mit Ursache.
  type Status = { kind: "success" | "error"; text: string };
  let status = $state<Status | null>(null);
  let busy = $state(false);
  // Vom Nutzer gewählte Restore-Quelle, wartet auf den Warn-Dialog.
  let pendingRestore = $state<string | null>(null);
  let restoreResult = $state<RestoreResult | null>(null);

  const dbFilter = [{ name: "SQLite-Datenbank", extensions: ["sqlite", "db"] }];

  /** Default-Dateiname für Backups mit lokalem Datum, z. B. classmate-backup-2026-11-29.sqlite. */
  function defaultBackupName(): string {
    const d = new Date();
    const p = (n: number) => String(n).padStart(2, "0");
    return `classmate-backup-${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}.sqlite`;
  }

  async function handleCreateBackup() {
    const target = await save({ defaultPath: defaultBackupName(), filters: dbFilter });
    if (!target) return; // Dialog abgebrochen
    busy = true;
    status = null;
    try {
      const res = await createBackup(target);
      status = { kind: "success", text: `Backup erstellt: ${res.path}` };
    } catch (e) {
      status = { kind: "error", text: `Backup fehlgeschlagen: ${errorMessage(e)}` };
    } finally {
      busy = false;
    }
  }

  async function handlePickRestore() {
    const source = await open({ multiple: false, filters: dbFilter });
    if (!source || typeof source !== "string") return;
    restoreResult = null;
    pendingRestore = source;
  }

  function handleRestoreOpenChange(open_: boolean) {
    if (!open_ && !busy) {
      pendingRestore = null;
    }
  }

  async function handleRestoreConfirm() {
    const source = pendingRestore;
    if (!source || busy) return;
    busy = true;
    status = null;
    try {
      // Das Backend legt zwingend ein Sicherheits-Backup im App-Data-Dir an und
      // ersetzt die aktive DB; danach laden wir die App neu.
      const res = await restoreBackup(source);
      restoreResult = res;
      pendingRestore = null;
      status = {
        kind: "success",
        text: `Wiederhergestellt aus ${res.source_path} (Schema v${res.backup_user_version} → v${res.user_version}). Sicherheitskopie der alten DB: ${res.safety_backup_path}. Die App lädt in 2 s neu …`,
      };
      window.setTimeout(() => window.location.reload(), 2000);
    } catch (e) {
      status = { kind: "error", text: `Restore fehlgeschlagen — die aktuelle Datenbank ist unversehrt: ${errorMessage(e)}` };
      pendingRestore = null;
      busy = false;
    }
  }

  async function handleExportCsv() {
    const dir = await open({ directory: true, multiple: false });
    if (!dir || typeof dir !== "string") return;
    busy = true;
    status = null;
    try {
      const res = await exportCsv(dir);
      const names = res.files.map((f) => f.split(/[\\/]/).pop() ?? f).join(", ");
      status = {
        kind: "success",
        text: `CSV-Export: ${res.files.length} Dateien in ${res.dir} (${names}) — UTF-8 mit BOM, Trennzeichen „;“.`,
      };
    } catch (e) {
      status = { kind: "error", text: `CSV-Export fehlgeschlagen: ${errorMessage(e)}` };
    } finally {
      busy = false;
    }
  }
</script>

<section class="rounded-md border bg-background" aria-label="Backup und Export">
  <div class="border-b px-3 py-2">
    <h2 class="flex items-center gap-1.5 text-sm font-semibold">
      <DatabaseBackupIcon class="size-4 text-muted-foreground" />
      Backup &amp; Export
    </h2>
  </div>
  <div class="flex flex-col gap-3 p-3">
    <p class="text-xs text-muted-foreground">
      Die Datenbank wird konsistent über die SQLite-Backup-API gesichert (kein Kopieren der
      Live-Datei). Beim Wiederherstellen wird automatisch eine Sicherheitskopie der aktuellen
      Datenbank im App-Datenverzeichnis angelegt.
    </p>
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="outline" size="sm" disabled={busy} onclick={() => void handleCreateBackup()}>
        <DatabaseBackupIcon />
        Backup erstellen …
      </Button>
      <Button variant="outline" size="sm" disabled={busy} onclick={() => void handlePickRestore()}>
        <UploadIcon />
        Backup wiederherstellen …
      </Button>
      <Button variant="outline" size="sm" disabled={busy} onclick={() => void handleExportCsv()}>
        <FileSpreadsheetIcon />
        CSV-Export …
      </Button>
    </div>
    {#if status}
      <p
        role={status.kind === "error" ? "alert" : "status"}
        class="break-all rounded-md border px-2 py-1.5 text-xs {status.kind === "error"
          ? 'border-destructive/50 bg-destructive/10 text-destructive'
          : 'border-primary/30 bg-primary/5 text-foreground'}"
      >
        {status.text}
      </p>
    {/if}
  </div>
</section>

<!-- Warn-Dialog vor dem Restore: ersetzt die aktuelle Datenbank. -->
<AlertDialog.Root open={pendingRestore !== null} onOpenChange={handleRestoreOpenChange}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Backup wiederherstellen?</AlertDialog.Title>
      <AlertDialog.Description>
        {#if pendingRestore}
          Die aktuelle Datenbank wird durch den Inhalt von
          <span class="break-all font-mono text-xs">{pendingRestore}</span>
          <strong>ersetzt</strong>. Vorher wird automatisch eine Sicherheitskopie der aktuellen
          Datenbank im App-Datenverzeichnis angelegt (der Pfad wird nach dem Restore angezeigt).
          Fehlende Migrationen einer älteren Backup-Datei werden automatisch nachgezogen.
          {#if restoreResult}
            <span class="mt-1 block text-foreground">
              Sicherheitskopie: <span class="break-all font-mono text-xs">{restoreResult.safety_backup_path}</span>
            </span>
          {/if}
        {/if}
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={busy}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={busy}
        onclick={(event) => {
          event.preventDefault();
          void handleRestoreConfirm();
        }}
      >
        {busy ? "Wiederherstellen …" : "Datenbank ersetzen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
