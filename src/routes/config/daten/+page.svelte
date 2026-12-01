<script lang="ts">
  import BackupExportSection from "$lib/components/config/backup-export-section.svelte";
  import AlertTriangleIcon from "@lucide/svelte/icons/alert-triangle";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Daten</title>
</svelte:head>

<div class="flex flex-col gap-4">
  <BackupExportSection />
  <!-- Die Danger Zone ist eine eigene Unterroute (/config/daten/gefahr), aber Teil des
       Daten-Bereichs — hier als destruktiv gestylter Einstieg verlinkt. -->
  <a
    href="/config/daten/gefahr"
    class="flex items-center gap-2 rounded-md border border-destructive/60 bg-destructive/5 px-3 py-2 text-sm font-medium text-destructive transition-colors hover:bg-destructive/10"
  >
    <AlertTriangleIcon class="size-4 shrink-0" />
    <span>Gefahrenzone: Daten löschen oder Datenbank zurücksetzen</span>
  </a>
</div>
