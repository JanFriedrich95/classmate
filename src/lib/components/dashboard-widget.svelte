<script lang="ts">
  import type { Component, Snippet } from "svelte";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { cn } from "$lib/utils.js";

  /**
   * Gemeinsamer Wrapper für Dashboard-Widgets: Card-Optik wie die bisherigen Blöcke
   * (border, Header-Zeile mit Icon, Titel, Zähler-Badge). Der Wrapper kennt außerdem
   * einen loading-Prop (Skeleton statt Inhalt) und den Registry-Contract selfHiding:
   * Ein self-hiding Widget mit leerem Datenbestand (count === 0) rendert NULL —
   * es verschwindet komplett, auch kein leerer Rahmen.
   */
  let {
    title,
    icon: Icon,
    count = undefined,
    span = 1,
    maxHeight = undefined,
    loading = false,
    selfHiding = false,
    children,
  }: {
    title: string;
    icon: Component;
    /** Zähler-Badge im Header; undefined = kein Badge. */
    count?: number;
    /** Grid-Spannweite auf lg (unter lg stapeln alle Widgets einspaltig). */
    span?: 1 | 2 | 3;
    /** Tailwind-Max-Höhe des Inhalts (z. B. "max-h-64") — schaltet internen Scroll ein. */
    maxHeight?: string;
    loading?: boolean;
    selfHiding?: boolean;
    children: Snippet;
  } = $props();

  const spanClass = $derived(
    span === 2 ? "lg:col-span-2" : span === 3 ? "lg:col-span-3" : "lg:col-span-1",
  );

  // Skeletons wie bisher, pro Widget: Höhen nach Spannweite der alten Blöcke.
  const skeletonClass = $derived(
    cn(span === 2 ? "h-44" : span === 3 ? "h-56" : "h-72", spanClass),
  );

  /** Leerer Datenbestand bei selfHiding -> komplett NULL rendern. */
  const hidden = $derived(selfHiding && count !== undefined && count === 0);
</script>

{#if loading}
  <Skeleton class={skeletonClass} aria-label={`${title} lädt`} />
{:else if !hidden}
  <section class={cn("rounded-md border bg-background", spanClass)} aria-label={title}>
    <div class="flex items-center justify-between border-b px-3 py-2">
      <h2 class="flex items-center gap-1.5 text-sm font-semibold">
        <Icon class="size-4 text-muted-foreground" />
        {title}
      </h2>
      {#if count !== undefined}
        <span class="text-xs text-muted-foreground tabular-nums">{count}</span>
      {/if}
    </div>
    <div class={cn(maxHeight !== undefined && `overflow-y-auto ${maxHeight}`)}>
      {@render children()}
    </div>
  </section>
{/if}
