<script lang="ts">
  import { dbStats, errorMessage, type DbStats } from "$lib/ipc";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Table from "$lib/components/ui/table/index.js";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import FolderOpenIcon from "@lucide/svelte/icons/folder-open";
  import CheckIcon from "@lucide/svelte/icons/check";
  import DatabaseIcon from "@lucide/svelte/icons/database";

  // Von Normalnutzern abtrennbar: standardmäßig zugeklappt, Daten werden erst beim
  // Aufklappen geladen (read-only, nur db_stats + revealItemInDir).
  let open = $state(false);
  let stats = $state<DbStats | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);

  async function toggle() {
    open = !open;
    if (open && !stats && !loading) await load();
  }

  async function load() {
    loading = true;
    try {
      stats = await dbStats();
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  // Gleicher read-Zugriff wie der Danger-Zone-Bereich: nach Löschungen (Event
  // „classmate:db-changed“ aus der Danger-Zone-Sektion) frische Zahlen laden.
  $effect(() => {
    const handler = () => {
      if (open && !loading) void load();
    };
    window.addEventListener("classmate:db-changed", handler);
    return () => window.removeEventListener("classmate:db-changed", handler);
  });

  async function openDbFolder() {
    if (!stats) return;
    try {
      // Öffnet den Ordner der Datenbank mit der Datei ausgewählt (opener:default erlaubt reveal).
      await revealItemInDir(stats.db_path);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    const units = ["KiB", "MiB", "GiB"];
    let value = bytes;
    let unit = -1;
    do {
      value /= 1024;
      unit += 1;
    } while (value >= 1024 && unit < units.length - 1);
    return `${value.toFixed(value >= 100 || unit === 0 ? 0 : 1)} ${units[unit]}`;
  }
</script>

<section class="rounded-md border bg-background" aria-label="Nerd-Statistics">
  <button
    type="button"
    class="flex w-full items-center justify-between gap-2 border-b px-3 py-2 text-left"
    onclick={() => void toggle()}
    aria-expanded={open}
  >
    <h2 class="flex items-center gap-1.5 text-sm font-semibold">
      <DatabaseIcon class="size-4 text-muted-foreground" />
      Nerd-Statistics
    </h2>
    <ChevronDownIcon
      class="size-4 text-muted-foreground transition-transform {open ? 'rotate-180' : ''}"
    />
  </button>
  {#if open}
    <div class="flex flex-col gap-3 p-3">
      {#if error}
        <p role="alert" class="text-xs text-destructive">{error}</p>
      {/if}
      {#if stats}
        <dl class="flex flex-col gap-1.5 text-sm">
          <div class="flex items-center justify-between gap-2">
            <dt class="shrink-0 text-muted-foreground">Datenbank</dt>
            <dd class="flex min-w-0 items-center gap-1">
              <span class="truncate font-mono text-xs" title={stats.db_path}>{stats.db_path}</span>
              <Button
                variant="ghost"
                size="icon-sm"
                onclick={() => void openDbFolder()}
                aria-label="Ordner der Datenbank öffnen"
                title="Ordner öffnen"
              >
                <FolderOpenIcon />
              </Button>
            </dd>
          </div>
          <div class="flex items-center justify-between gap-2">
            <dt class="shrink-0 text-muted-foreground">Größe</dt>
            <dd class="tabular-nums">{formatBytes(stats.db_size_bytes)}</dd>
          </div>
          <div class="flex items-center justify-between gap-2">
            <dt class="shrink-0 text-muted-foreground">Migrationsstand</dt>
            <dd class="tabular-nums">user_version {stats.user_version}</dd>
          </div>
        </dl>

        <Table.Root>
          <Table.Header>
            <Table.Row class="hover:bg-transparent">
              <Table.Head class="h-8 px-2 text-xs">Tabelle</Table.Head>
              <Table.Head class="h-8 px-2 text-right text-xs">Datensätze</Table.Head>
            </Table.Row>
          </Table.Header>
          <Table.Body>
            {#each stats.tables as row (row.table)}
              <Table.Row>
                <Table.Cell class="px-2 py-1 font-mono text-xs">{row.table}</Table.Cell>
                <Table.Cell class="px-2 py-1 text-right text-sm tabular-nums">{row.count}</Table.Cell>
              </Table.Row>
            {/each}
          </Table.Body>
        </Table.Root>

        <div class="flex flex-col gap-0.5">
          <h3 class="text-xs font-medium text-muted-foreground">Angewandte Migrationen</h3>
          <ul class="flex flex-col gap-0.5">
            {#each stats.migrations as migration (migration.version)}
              <li class="flex items-center gap-1.5 text-sm">
                <CheckIcon
                  class="size-3.5 {migration.applied ? 'text-primary' : 'text-muted-foreground/40'}"
                />
                <span class="font-mono text-xs">{migration.version}</span>
                <span class="truncate font-mono text-xs text-muted-foreground">{migration.name}</span>
              </li>
            {/each}
          </ul>
        </div>
      {:else if loading}
        <p class="text-sm text-muted-foreground">Lädt …</p>
      {/if}
    </div>
  {/if}
</section>
