<script lang="ts">
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import InfoIcon from "@lucide/svelte/icons/info";
  import { WEIGHTING_TOOLTIP_TEXT } from "$lib/weighting-model.js";
</script>

<!-- Info-Tooltip zum Gewichtsmodell; Text zentral in weighting-model.ts gepflegt. -->
<Tooltip.Root>
  <Tooltip.Trigger
    type="button"
    aria-label="Erklärung zum Gewichtungssystem"
    class="inline-flex cursor-help items-center text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 rounded-sm"
  >
    <InfoIcon class="size-3.5" />
  </Tooltip.Trigger>
  <Tooltip.Content side="top" class="max-w-xs whitespace-pre-line text-left">
    {WEIGHTING_TOOLTIP_TEXT}
  </Tooltip.Content>
</Tooltip.Root>
