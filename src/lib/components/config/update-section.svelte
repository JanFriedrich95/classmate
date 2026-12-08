<script lang="ts">
  import { appDataDir, join } from "@tauri-apps/api/path";
  import {
    appVersion,
    createBackup,
    errorMessage,
    restartApp,
    updateCheck,
    updateInstall,
    type Update,
    type UpdateProgress,
  } from "$lib/ipc";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import RefreshCwIcon from "@lucide/svelte/icons/refresh-cw";
  import DownloadIcon from "@lucide/svelte/icons/download";
  import RotateCcwIcon from "@lucide/svelte/icons/rotate-ccw";

  // Bewusst KEIN automatischer Check beim Start — einziger Auslöser ist der Button.
  type Status =
    | { kind: "idle" }
    | { kind: "checking" }
    | { kind: "up-to-date"; version: string }
    | { kind: "available" }
    | { kind: "downloading" }
    | { kind: "installed" }
    | { kind: "error"; text: string };

  let status = $state<Status>({ kind: "idle" });
  let update = $state<Update | null>(null);
  let currentVersion = $state<string | null>(null);
  let progress = $state<UpdateProgress | null>(null);
  let backupPath = $state<string | null>(null);
  // Bestätigungsdialog mit Backup-Hinweis vor Download/Installation.
  let confirmOpen = $state(false);
  // Neustart-Frage nach erfolgreicher Installation.
  let restartOpen = $state(false);

  $effect(() => {
    void appVersion()
      .then((v) => (currentVersion = v))
      .catch(() => (currentVersion = null));
  });

  const busy = $derived(status.kind === "checking" || status.kind === "downloading");

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  }

  function progressText(p: UpdateProgress): string {
    const percent =
      p.totalBytes && p.totalBytes > 0
        ? ` · ${Math.min(100, Math.floor((p.downloadedBytes / p.totalBytes) * 100))} %`
        : "";
    return `${formatBytes(p.downloadedBytes)}${p.totalBytes ? ` von ${formatBytes(p.totalBytes)}` : ""}${percent}`;
  }

  async function handleCheck() {
    if (busy) return;
    // Ggf. noch offenes Update-Objekt einer früheren Prüfung freigeben.
    if (update) {
      await update.close().catch(() => {});
      update = null;
    }
    status = { kind: "checking" };
    progress = null;
    backupPath = null;
    try {
      const found = await updateCheck();
      if (found) {
        update = found;
        status = { kind: "available" };
      } else {
        status = { kind: "up-to-date", version: currentVersion ?? "unbekannt" };
      }
    } catch (e) {
      status = { kind: "error", text: errorMessage(e) };
    }
  }

  /** Backup ZWINGEND zuerst anlegen, dann den Bestätigungsdialog mit Backup-Pfad öffnen. */
  async function handlePrepareInstall() {
    const u = update;
    if (!u || busy) return;
    status = { kind: "checking" };
    try {
      const dir = await appDataDir();
      const name = `classmate-backup-vor-update-${u.version}-${Date.now()}.sqlite`;
      const target = await join(dir, name);
      const res = await createBackup(target);
      backupPath = res.path;
      status = { kind: "available" };
      confirmOpen = true;
    } catch (e) {
      status = { kind: "error", text: `Backup vor dem Update fehlgeschlagen: ${errorMessage(e)}` };
    }
  }

  async function handleConfirmInstall() {
    const u = update;
    if (!u) return;
    confirmOpen = false;
    status = { kind: "downloading" };
    progress = null;
    try {
      await updateInstall(u, (p) => (progress = p));
      status = { kind: "installed" };
      restartOpen = true;
    } catch (e) {
      status = { kind: "error", text: errorMessage(e) };
    }
  }

  async function handleRestart() {
    restartOpen = false;
    try {
      await restartApp();
    } catch (e) {
      status = { kind: "error", text: `Neustart fehlgeschlagen: ${errorMessage(e)}` };
    }
  }
</script>

<Card.Root size="sm" aria-label="Update">
  <Card.Header>
    <Card.Title>Update</Card.Title>
    <Card.Description>
      In-App-Update gegen den konfigurierten Release-Endpunkt prüfen.
    </Card.Description>
  </Card.Header>
  <Card.Content>
    <div class="flex flex-col gap-2">
      <div class="flex items-center gap-2">
        {#if status.kind === "available"}
          <Button size="sm" disabled={busy} onclick={() => void handlePrepareInstall()}>
            <DownloadIcon />
            Update {update?.version} installieren
          </Button>
        {:else}
          <Button size="sm" variant="outline" disabled={busy} onclick={() => void handleCheck()}>
            <RefreshCwIcon class={status.kind === "checking" ? "animate-spin" : ""} />
            {status.kind === "checking" ? "Suche läuft …" : "Nach Updates suchen"}
          </Button>
        {/if}
      </div>

      {#if status.kind === "up-to-date"}
        <p class="text-sm text-muted-foreground">
          ClassMate ist auf dem neuesten Stand (Version {status.version}).
        </p>
      {:else if status.kind === "available" && update}
        <p class="text-sm text-muted-foreground">
          Version {update.version} ist verfügbar (installiert: {update.currentVersion}).
        </p>
      {:else if status.kind === "downloading"}
        <p class="text-sm text-muted-foreground">
          Update wird heruntergeladen: {progress ? progressText(progress) : "…"}
        </p>
      {:else if status.kind === "installed"}
        <p class="text-sm text-muted-foreground">
          Update {update?.version} wurde installiert — bitte die App neu starten.
        </p>
      {:else if status.kind === "error"}
        <p class="text-sm text-destructive">Update fehlgeschlagen: {status.text}</p>
      {/if}
    </div>
  </Card.Content>
</Card.Root>

<!-- Bestätigungsdialog vor Download/Installation mit Backup-Hinweis und Backup-Pfad. -->
<AlertDialog.Root bind:open={confirmOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Update {update?.version} installieren?</AlertDialog.Title>
      <AlertDialog.Description>
        <span class="block">
          Vor der Installation wurde ein Backup der Datenbank erstellt:
        </span>
        <span class="mt-1 block break-all font-mono text-xs">{backupPath ?? "…"}</span>
        <span class="mt-1 block">
          Download und Installation starten jetzt. Bei einem Fehler bleibt die aktuelle Version
          aktiv.
        </span>
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action onclick={() => void handleConfirmInstall()}>
        Jetzt installieren
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>

<!-- Neustart-Frage nach erfolgreicher Installation. -->
<AlertDialog.Root bind:open={restartOpen}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Update installiert — neu starten?</AlertDialog.Title>
      <AlertDialog.Description>
        Version {update?.version} ist installiert. Erst der Neustart aktiviert die neue Version.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Später</AlertDialog.Cancel>
      <AlertDialog.Action onclick={() => void handleRestart()}>
        <RotateCcwIcon />
        Jetzt neu starten
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
