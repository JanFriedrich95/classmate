<script lang="ts">
  import { cn } from "$lib/utils.js";
  import type { SVGAttributes } from "svelte/elements";

  // CM-Monogramm als Inline-SVG (Geometrie angelehnt an icon.svg): dunkle
  // Squircle-Fläche #18181B, weißes „CM“, Indigo-Balken #4F46E5 unten.
  let { class: className, ...restProps }: SVGAttributes<SVGSVGElement> = $props();
</script>

<svg
  viewBox="0 0 64 64"
  role="img"
  aria-label="ClassMate"
  class={cn("shrink-0", className)}
  {...restProps}
>
  <rect x="2" y="2" width="60" height="60" rx="16" fill="#18181B" />
  <text
    x="32"
    y="37"
    text-anchor="middle"
    font-family="Inter, ui-sans-serif, system-ui, sans-serif"
    font-size="24"
    font-weight="700"
    letter-spacing="0.5"
    fill="#FFFFFF"
  >CM</text>
  <rect x="16" y="45" width="32" height="5" rx="2.5" fill="#4F46E5" />
</svg>
