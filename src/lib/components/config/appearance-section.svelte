<script lang="ts">
  import ThemeToggle from "$lib/components/theme-toggle.svelte";
  import { appSettings, ACCENTS, type Accent } from "$lib/app-settings.svelte.js";

  const LABELS: Record<Accent, string> = {
    indigo: "Indigo",
    blue: "Blau",
    violet: "Violett",
    rose: "Rose",
    slate: "Schiefer",
    cyan: "Cyan",
    emerald: "Smaragd",
    amber: "Bernstein",
  };

  // Vorschau-Farbe je Akzent (mittlerer Shade, unabhängig von Light/Dark).
  const SWATCH: Record<Accent, string> = {
    indigo: "var(--color-indigo-500)",
    blue: "var(--color-blue-500)",
    violet: "var(--color-violet-500)",
    rose: "var(--color-rose-500)",
    slate: "var(--color-slate-500)",
    cyan: "var(--color-cyan-500)",
    emerald: "var(--color-emerald-500)",
    amber: "var(--color-amber-500)",
  };
</script>

<section class="rounded-md border bg-background" aria-label="Darstellung">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Darstellung</h2>
  </div>
  <div class="flex flex-col gap-3 p-3">
    <div class="flex items-center gap-2">
      <ThemeToggle />
      <span class="text-sm text-muted-foreground">Dunkelmodus</span>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      {#each ACCENTS as accent (accent)}
        <button
          type="button"
          class="size-6 rounded-full ring-offset-2 ring-offset-background transition-shadow hover:scale-110 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          class:ring-2={appSettings.accent === accent}
          class:ring-ring={appSettings.accent === accent}
          style:background-color={SWATCH[accent]}
          onclick={() => (appSettings.accent = accent)}
          aria-label={`Akzentfarbe ${LABELS[accent]}`}
          title={LABELS[accent]}
          aria-pressed={appSettings.accent === accent}
        ></button>
      {/each}
    </div>
  </div>
</section>
