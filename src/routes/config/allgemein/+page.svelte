<script lang="ts">
  import AccentSection from "$lib/components/config/accent-section.svelte";
  import GradeColorsSection from "$lib/components/config/grade-colors-section.svelte";
  import StartViewSection from "$lib/components/config/start-view-section.svelte";
  import ThemeSection from "$lib/components/config/theme-section.svelte";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Allgemein</title>
</svelte:head>

<!-- Die Sektion-Komponenten bringen ihr Card-Layout selbst mit (section mit border/bg). -->
<div class="flex flex-col gap-4">
  <ThemeSection />
  <AccentSection />
  <StartViewSection />
  <GradeColorsSection />
</div>
