<script lang="ts">
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
</script>

<section class="rounded-md border bg-background" aria-label="Notenfarben">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Notenfarben</h2>
  </div>
  <div class="flex flex-col gap-1.5 p-3">
    <p class="text-xs text-muted-foreground">
      Notenwerte in der Klassenübersicht und in den Leistungsdetails farblich kennzeichnen
      (grün = gut bis rot = schlecht, passend zum Notenschema der Klasse: bei Noten ist die 1
      grün, bei Notenpunkten die 15).
    </p>
    <div class="flex items-center gap-2">
      <Switch id="color-grades" bind:checked={appSettings.colorGrades} size="sm" />
      <Label for="color-grades" class="text-sm font-normal text-muted-foreground">
        Noten farblich kennzeichnen
      </Label>
    </div>
  </div>
</section>
