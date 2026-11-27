<script lang="ts">
  import { mode, setMode } from "mode-watcher";
  import Sun from "@lucide/svelte/icons/sun";
  import Moon from "@lucide/svelte/icons/moon";
  import { Switch } from "$lib/components/ui/switch/index.js";

  const dark = $derived(mode.current === "dark");
</script>

<label class="flex cursor-pointer items-center gap-2 text-muted-foreground">
  {#if dark}
    <Moon class="size-4" />
  {:else}
    <Sun class="size-4" />
  {/if}
  <Switch
    size="sm"
    checked={dark}
    onCheckedChange={(checked) => setMode(checked ? "dark" : "light")}
    aria-label="Zwischen hellem und dunklem Modus wechseln"
  />
  <span class="sr-only">Theme wechseln</span>
</label>
