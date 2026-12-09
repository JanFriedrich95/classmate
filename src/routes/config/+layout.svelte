<script lang="ts">
  import { page } from "$app/state";
  import { CONFIG_NAV_ITEMS, isConfigItemActive } from "$lib/config-nav.js";

  let { children } = $props();
</script>

<div class="flex flex-col gap-4">
  <!-- Kontext der Sektion steht in der Titelleiste; hier direkt die Sub-Navigation
       (zweite Ebene neben der Sidebar-Gruppe) und darunter die Seite. -->
  <nav aria-label="Konfigurationsbereiche" class="border-b pb-2">
    <ul class="flex flex-wrap items-center gap-1">
      {#each CONFIG_NAV_ITEMS as item (item.href)}
        {@const active = isConfigItemActive(page.url.pathname, item.href)}
        <li>
          <a
            href={item.href}
            aria-current={active ? "page" : undefined}
            class="rounded-md px-3 py-1.5 text-sm font-medium transition-colors {active
              ? 'bg-primary/10 text-primary'
              : 'text-muted-foreground hover:bg-muted hover:text-foreground'}"
          >
            {item.label}
          </a>
        </li>
      {/each}
    </ul>
  </nav>

  {@render children()}
</div>
