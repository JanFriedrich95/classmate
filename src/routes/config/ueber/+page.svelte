<script lang="ts">
  import AboutSection from "$lib/components/config/about-section.svelte";
  import UpdateSection from "$lib/components/config/update-section.svelte";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Über</title>
</svelte:head>

<div class="flex flex-col gap-4">
  <AboutSection />
  <UpdateSection />
</div>
