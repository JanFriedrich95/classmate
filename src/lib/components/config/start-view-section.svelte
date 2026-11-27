<script lang="ts">
  import { appSettings, START_VIEWS, type StartView } from "$lib/app-settings.svelte.js";
  import * as Select from "$lib/components/ui/select/index.js";

  const LABELS: Record<StartView, string> = {
    dashboard: "Dashboard",
    classes: "Klassen",
    assessments: "Leistungen",
    config: "Konfiguration",
  };

  const options = START_VIEWS.map((value) => ({ value, label: LABELS[value] }));
</script>

<section class="rounded-md border bg-background" aria-label="Startverhalten">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Startansicht</h2>
  </div>
  <div class="flex flex-col gap-1.5 p-3">
    <p class="text-xs text-muted-foreground">
      Ansicht, die beim Start der App geöffnet wird.
    </p>
    <Select.Root type="single" items={options} bind:value={appSettings.startView}>
      <Select.Trigger id="start-view" size="sm" class="h-8 w-56" aria-label="Startansicht wählen">
        <Select.Value />
      </Select.Trigger>
      <Select.Content>
        {#each options as option (option.value)}
          <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>
</section>
