<script lang="ts">
  import type { Snippet } from "svelte";
  import ArrowRightIcon from "@lucide/svelte/icons/arrow-right";

  /**
   * Gemeinsame Sektionsüberschrift des aufgabenorientierten Dashboards: Titel links,
   * dezente Metainfo (z. B. „1 Leistung“) und optionaler Link rechts. Die Überschrift
   * steht bewusst AUSSERHALB des jeweiligen Inhalts-Containers (Listenrahmen, Tabelle).
   */
  let {
    id,
    title,
    meta = undefined,
    link = undefined,
    children,
  }: {
    /** Eindeutige ID für aria-labelledby der umschließenden <section> im Aufrufer. */
    id: string;
    title: string;
    /** Dezente Zusatzinfo rechts neben dem Titel (Zähler, Datum etc.). */
    meta?: string;
    /** Optionaler Link rechts („Alle Klassen →“). */
    link?: { label: string; href: string };
    children: Snippet;
  } = $props();
</script>

<div class="mb-3 flex items-baseline justify-between gap-3">
  <h3 {id} class="text-base font-semibold text-foreground">{title}</h3>
  <div class="flex shrink-0 items-baseline gap-3">
    {#if meta !== undefined}
      <span class="text-xs whitespace-nowrap text-muted-foreground tabular-nums">{meta}</span>
    {/if}
    {#if link}
      <a
        href={link.href}
        class="inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 rounded-sm"
      >
        {link.label}
        <ArrowRightIcon class="size-3" aria-hidden="true" />
      </a>
    {/if}
  </div>
</div>
{@render children()}
