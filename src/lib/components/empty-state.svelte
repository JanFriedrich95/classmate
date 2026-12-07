<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import { cn, type WithElementRef } from "$lib/utils.js";
  import type { HTMLAttributes } from "svelte/elements";

  // Wiederverwendbarer Empty State für Listen: zentrierte Kurzansicht mit Lucide-Icon,
  // einladendem Text und Call-to-Action (children). Funktioniert in Light und Dark Mode
  // (gedämpfte Flächen über Tokens, kein reines Schwarz).
  let {
    ref = $bindable(null),
    icon: Icon,
    title,
    description = null,
    class: className,
    children,
    ...restProps
  }: WithElementRef<HTMLAttributes<HTMLDivElement>> & {
    icon: Component;
    title: string;
    description?: string | null;
    children?: Snippet;
  } = $props();
</script>

<div
  bind:this={ref}
  class={cn(
    "flex flex-col items-center justify-center gap-2 rounded-md border border-dashed bg-muted/30 px-4 py-10 text-center",
    className,
  )}
  {...restProps}
>
  <span
    class="flex size-10 items-center justify-center rounded-full bg-background text-muted-foreground ring-1 ring-border"
    aria-hidden="true"
  >
    <Icon class="size-5" />
  </span>
  <p class="text-sm font-semibold">{title}</p>
  {#if description}
    <p class="max-w-sm text-xs text-muted-foreground">{description}</p>
  {/if}
  {#if children}
    <div class="mt-2 flex flex-wrap items-center justify-center gap-2">
      {@render children()}
    </div>
  {/if}
</div>
