<script lang="ts" generics="T extends string | number">
  import * as Popover from "$lib/components/ui/popover/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import type { FilterMode } from "$lib/assessment-views.js";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";

  /**
   * Multiselect-Facet-Filter der /assessments-Toolbar: Popover mit Modus-Umschalter
   * („nur diese“/„ohne diese“) und Checkbox-Liste. Die Auswahl lebt als Entwurf und wird
   * erst mit Schließen des Popovers übernommen (bind:selected / bind:mode).
   */
  let {
    label,
    options,
    selected = $bindable([]),
    mode = $bindable("include"),
  }: {
    label: string;
    options: { value: T; label: string }[];
    selected: T[];
    mode: FilterMode;
  } = $props();

  let open = $state(false);
  let draftSelected = $state<T[]>([]);
  let draftMode = $state<FilterMode>("include");

  function handleOpenChange(next: boolean) {
    if (next) {
      // Entwurf mit dem aktuellen Stand initialisieren.
      draftSelected = [...selected];
      draftMode = mode;
    } else {
      // Schließen übernimmt den Entwurf.
      selected = [...draftSelected];
      mode = draftMode;
    }
    open = next;
  }

  function toggle(value: T) {
    draftSelected = draftSelected.includes(value)
      ? draftSelected.filter((v) => v !== value)
      : [...draftSelected, value];
  }

  const summary = $derived(
    selected.length === 0
      ? "Alle"
      : mode === "exclude"
        ? `ohne ${selected.length}`
        : `${selected.length} ausgewählt`,
  );
</script>

<Popover.Root {open} onOpenChange={handleOpenChange}>
  <Popover.Trigger>
    {#snippet child({ props })}
      <Button
        variant="outline"
        size="sm"
        class="h-8 w-40 justify-between font-normal"
        {...props}
      >
        <span class="truncate">{label}: {summary}</span>
        <ChevronDownIcon class="size-3.5 shrink-0 opacity-50" />
      </Button>
    {/snippet}
  </Popover.Trigger>
  <Popover.Content side="bottom" align="start" class="w-60 p-3">
    <div class="flex flex-col gap-3">
      <Select.Root
        type="single"
        items={[
          { value: "include", label: "nur diese" },
          { value: "exclude", label: "ohne diese" },
        ]}
        value={draftMode}
        onValueChange={(value) => {
          draftMode = value === "exclude" ? "exclude" : "include";
        }}
      >
        <Select.Trigger size="sm" class="w-full" aria-label="Modus des Facet-Filters">
          <Select.Value />
        </Select.Trigger>
        <Select.Content>
          <Select.Item value="include" label="nur diese">nur diese</Select.Item>
          <Select.Item value="exclude" label="ohne diese">ohne diese</Select.Item>
        </Select.Content>
      </Select.Root>
      <div class="flex max-h-56 flex-col gap-2 overflow-y-auto pr-1">
        {#each options as option (option.value)}
          {@const checkboxId = `facet-${label}-${String(option.value)}`}
          <div class="flex items-center gap-2">
            <Checkbox
              id={checkboxId}
              checked={draftSelected.includes(option.value)}
              onCheckedChange={() => toggle(option.value)}
            />
            <Label for={checkboxId} class="text-sm font-normal">{option.label}</Label>
          </div>
        {:else}
          <p class="text-xs text-muted-foreground">Keine Einträge vorhanden.</p>
        {/each}
      </div>
    </div>
  </Popover.Content>
</Popover.Root>
