<script lang="ts">
  import AppearanceSection from "$lib/components/config/appearance-section.svelte";
  import GradeColorsSection from "$lib/components/config/grade-colors-section.svelte";
  import QuarterCharsSection from "$lib/components/config/quarter-chars-section.svelte";
  import StartViewSection from "$lib/components/config/start-view-section.svelte";
  import ToastHost from "$lib/components/toast-host.svelte";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Allgemein</title>
</svelte:head>

<!-- Die Sektion-Komponenten bringen ihr Card-Layout selbst mit (section mit border/bg). -->
<div class="flex flex-col gap-4">
  <AppearanceSection />
  <StartViewSection />
  <GradeColorsSection />
  <QuarterCharsSection />
</div>
<ToastHost />
