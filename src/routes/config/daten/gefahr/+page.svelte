<script lang="ts">
  import DangerZoneSection from "$lib/components/config/danger-zone-section.svelte";
  import ArrowLeftIcon from "@lucide/svelte/icons/arrow-left";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Gefahrenzone</title>
</svelte:head>

<div class="flex flex-col gap-4">
  <DangerZoneSection />
  <a
    href="/config/daten"
    class="inline-flex w-fit items-center gap-1.5 text-sm text-muted-foreground underline-offset-4 hover:underline"
  >
    <ArrowLeftIcon class="size-4" />
    Zurück zu Backup &amp; Export
  </a>
</div>
