<script lang="ts">
  import { page } from "$app/state";
  import type { Component } from "svelte";
  import LayoutDashboardIcon from "@lucide/svelte/icons/layout-dashboard";
  import UsersIcon from "@lucide/svelte/icons/users";
  import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import PinIcon from "@lucide/svelte/icons/pin";
  import PinOffIcon from "@lucide/svelte/icons/pin-off";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";

  type NavItem = {
    href: string;
    label: string;
    icon: Component;
  };

  const navItems: NavItem[] = [
    { href: "/dashboard", label: "Dashboard", icon: LayoutDashboardIcon },
    { href: "/classes", label: "Klassen", icon: UsersIcon },
    { href: "/assessments", label: "Leistungen", icon: ClipboardListIcon },
    { href: "/config", label: "Konfiguration", icon: SettingsIcon },
  ];
</script>

<Sidebar.Root side="left" collapsible={sidebarState.pinned ? "icon" : "offcanvas"}>
  <Sidebar.Header>
    <div class="flex items-center justify-between gap-1">
      <span class="px-2 text-xs font-medium text-muted-foreground group-data-[collapsible=icon]:hidden">
        Navigation
      </span>
      <Button
        variant="ghost"
        size="icon-sm"
        onclick={() => sidebarState.togglePinned()}
        aria-label={sidebarState.pinned ? "Sidebar lösen" : "Sidebar anpinnen"}
        title={sidebarState.pinned
          ? "Sidebar lösen: im eingeklappten Zustand vollständig ausblenden"
          : "Sidebar anpinnen: im eingeklappten Zustand als Symbolleiste stehen lassen"}
      >
        {#if sidebarState.pinned}
          <PinOffIcon />
        {:else}
          <PinIcon />
        {/if}
      </Button>
    </div>
  </Sidebar.Header>
  <Sidebar.Content>
    <Sidebar.Group>
      <Sidebar.GroupContent>
        <Sidebar.Menu>
          {#each navItems as item (item.href)}
            <Sidebar.MenuItem>
              <Sidebar.MenuButton
                isActive={page.url.pathname === item.href ||
                  page.url.pathname.startsWith(`${item.href}/`)}
                tooltipContent={item.label}
              >
                {#snippet child({ props })}
                  <a href={item.href} {...props}>
                    <item.icon />
                    <span>{item.label}</span>
                  </a>
                {/snippet}
              </Sidebar.MenuButton>
            </Sidebar.MenuItem>
          {/each}
        </Sidebar.Menu>
      </Sidebar.GroupContent>
    </Sidebar.Group>
  </Sidebar.Content>
  <Sidebar.Rail />
</Sidebar.Root>
