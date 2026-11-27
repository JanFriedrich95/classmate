<script lang="ts">
  import ThemeToggle from "$lib/components/theme-toggle.svelte";
</script>

<section class="rounded-md border bg-background" aria-label="Theme">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Theme</h2>
  </div>
  <div class="flex flex-col gap-1.5 p-3">
    <p class="text-xs text-muted-foreground">
      Hell oder dunkel — wirkt sofort in der ganzen App; ohne Auswahl folgt sie der
      Systemeinstellung.
    </p>
    <div class="flex items-center gap-2">
      <ThemeToggle />
      <span class="text-sm text-muted-foreground">Dunkelmodus</span>
    </div>
  </div>
</section>
