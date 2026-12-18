<script lang="ts">
  import SubjectsSection from "$lib/components/config/subjects-section.svelte";
  import ExamKindsSection from "$lib/components/config/exam-kinds-section.svelte";
  import TimeCategoriesSection from "$lib/components/config/time-categories-section.svelte";
</script>

<svelte:head>
  <title>ClassMate — Konfiguration: Stammdaten</title>
</svelte:head>

<div class="flex flex-col gap-4">
  <SubjectsSection />
  <ExamKindsSection />
  <TimeCategoriesSection />
</div>
