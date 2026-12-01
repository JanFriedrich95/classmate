<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import type { Component } from "svelte";
  import LayoutDashboardIcon from "@lucide/svelte/icons/layout-dashboard";
  import UsersIcon from "@lucide/svelte/icons/users";
  import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import PinIcon from "@lucide/svelte/icons/pin";
  import PinOffIcon from "@lucide/svelte/icons/pin-off";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";
  import LayoutGridIcon from "@lucide/svelte/icons/layout-grid";
  import ArchiveIcon from "@lucide/svelte/icons/archive";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { CONFIG_NAV_ITEMS } from "$lib/config-nav.js";
  import { cn } from "$lib/utils.js";

  type NavItem = {
    href: string;
    label: string;
    icon: Component;
  };

  const dashboardItem: NavItem = { href: "/dashboard", label: "Dashboard", icon: LayoutDashboardIcon };
  const bottomNavItems: NavItem[] = [
    { href: "/assessments", label: "Leistungen", icon: ClipboardListIcon },
  ];

  const sidebar = Sidebar.useSidebar();

  /** Befindet sich die aktuelle Route im Klassen-Bereich (/classes, /classes/<id>, /classes/archive)? */
  const onClassesRoute = $derived(
    page.url.pathname === "/classes" || page.url.pathname.startsWith("/classes/"),
  );

  /** Befindet sich die aktuelle Route im Konfigurations-Bereich (/config, /config/<untereintrag>)? */
  const onConfigRoute = $derived(
    page.url.pathname === "/config" || page.url.pathname.startsWith("/config/"),
  );

  // Aufklapp-Zustand der Untermenüs als persistierter Sidebar-State (localStorage); initial zu.
  // Die folgenden Effekte klappen die jeweilige Gruppe auf, sobald die App auf einer Route des
  // Bereichs startet oder dorthin navigiert — offen bleibt sie auch beim Wechsel zwischen den
  // Unterrouten des Bereichs.
  const classesOpen = $derived(sidebarState.isGroupOpen("classes"));
  const configOpen = $derived(sidebarState.isGroupOpen("config"));

  $effect(() => {
    if (onClassesRoute) sidebarState.setGroupOpen("classes", true);
  });

  $effect(() => {
    if (onConfigRoute) sidebarState.setGroupOpen("config", true);
  });

  // Klassenbestand für das Untermenü laden (aktive Klassen).
  $effect(() => {
    void classesState.reload();
  });

  /**
   * Klick auf den Klassen-Parent: im expandierten Zustand klappt das Untermenü auf/zu;
   * im kollabierten Zustand (Icon-Modus, Untermenü dort nicht sichtbar) navigiert der
   * Klick stattdessen zur Klassenübersicht /classes.
   */
  function toggleClasses() {
    if (sidebar.state === "collapsed") {
      void goto("/classes");
      return;
    }
    sidebarState.toggleGroup("classes");
  }

  /** Klick auf den Chevron des Konfigurations-Parents klappt das Untermenü auf/zu. */
  function toggleConfig() {
    sidebarState.toggleGroup("config");
  }

  /** ArrowDown auf dem Parent klappt auf und fokussiert den ersten Untermenü-Eintrag. */
  function onClassesKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && !classesOpen && sidebar.state !== "collapsed") {
      event.preventDefault();
      sidebarState.setGroupOpen("classes", true);
      queueMicrotask(() => {
        document.getElementById("sidebar-classes-submenu")?.querySelector("a")?.focus();
      });
    }
  }

  /** ArrowDown auf dem Konfigurations-Chevron klappt auf und fokussiert den ersten Untermenü-Eintrag. */
  function onConfigKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && !configOpen && sidebar.state !== "collapsed") {
      event.preventDefault();
      sidebarState.setGroupOpen("config", true);
      queueMicrotask(() => {
        document.getElementById("sidebar-config-submenu")?.querySelector("a")?.focus();
      });
    }
  }

  function isItemActive(href: string): boolean {
    return page.url.pathname === href || page.url.pathname.startsWith(`${href}/`);
  }
</script>

{#snippet navItem(item: NavItem)}
  <Sidebar.MenuItem>
    <Sidebar.MenuButton isActive={isItemActive(item.href)} tooltipContent={item.label}>
      {#snippet child({ props })}
        <a href={item.href} {...props}>
          <item.icon />
          <span>{item.label}</span>
        </a>
      {/snippet}
    </Sidebar.MenuButton>
  </Sidebar.MenuItem>
{/snippet}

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
          {@render navItem(dashboardItem)}

          <!-- Klassen: aufklappbarer Parent. Klick auf Label/Icon klappt das Untermenü
               auf/zu (aria-expanded); die Übersicht /classes ist als eigener Eintrag
               „Alle Klassen“ im Untermenü erreichbar. Im kollabierten Zustand (Icon-Modus)
               navigiert der Klick direkt zur Übersicht. -->
          <Sidebar.MenuItem>
            <Sidebar.MenuButton isActive={onClassesRoute} tooltipContent="Klassen">
              {#snippet child({ props })}
                <button
                  type="button"
                  {...props}
                  aria-expanded={classesOpen}
                  aria-controls="sidebar-classes-submenu"
                  onclick={toggleClasses}
                  onkeydown={onClassesKeydown}
                >
                  <UsersIcon />
                  <span>Klassen</span>
                  <ChevronRightIcon
                    class={cn("ml-auto size-4 shrink-0 transition-transform", classesOpen && "rotate-90")}
                  />
                </button>
              {/snippet}
            </Sidebar.MenuButton>
            {#if classesOpen}
              <Sidebar.MenuSub id="sidebar-classes-submenu" role="group" aria-label="Klassen" class="w-52">
                <Sidebar.MenuSubItem>
                  <Sidebar.MenuSubButton
                    href="/classes"
                    isActive={page.url.pathname === "/classes"}
                    title="Alle Klassen anzeigen"
                  >
                    <LayoutGridIcon />
                    <span>Alle Klassen</span>
                  </Sidebar.MenuSubButton>
                </Sidebar.MenuSubItem>
                {#each classesState.active as cls (cls.id)}
                  <Sidebar.MenuSubItem>
                    <Sidebar.MenuSubButton
                      href={`/classes/${cls.id}`}
                      isActive={page.url.pathname === `/classes/${cls.id}`}
                      title={`${cls.name} — ${classesState.subjectById(cls.subject_id)?.name ?? ""}`}
                    >
                      <!-- Farbpunkt in der effektiven Klassenfarbe (Override ?? Fachfarbe) -->
                      <span
                        class="size-2 shrink-0 rounded-full"
                        style:background-color={classesState.colorOf(cls)}
                        aria-hidden="true"
                      ></span>
                      <span class="truncate">{cls.name}</span>
                    </Sidebar.MenuSubButton>
                  </Sidebar.MenuSubItem>
                {/each}
                <Sidebar.MenuSubItem>
                  <Sidebar.MenuSubButton
                    href="/classes/archive"
                    isActive={page.url.pathname === "/classes/archive"}
                    title="Archivierte Klassen anzeigen"
                  >
                    <ArchiveIcon />
                    <span>Archiv</span>
                  </Sidebar.MenuSubButton>
                </Sidebar.MenuSubItem>
              </Sidebar.MenuSub>
            {/if}
          </Sidebar.MenuItem>

          {#each bottomNavItems as item (item.href)}
            {@render navItem(item)}
          {/each}

          <!-- Konfiguration: aufklappbarer Parent wie die Klassen-Gruppe. Klick auf
               Label/Icon navigiert zu /config (Redirect auf den ersten Untereintrag);
               der Chevron klappt das Untermenü auf/zu (aria-expanded). Im kollabierten
               Zustand (Icon-Modus) ist nur der Navigations-Klick sichtbar. -->
          <Sidebar.MenuItem>
            <Sidebar.MenuButton isActive={onConfigRoute} tooltipContent="Konfiguration">
              {#snippet child({ props })}
                <div {...props}>
                  <a href="/config" class="flex min-w-0 flex-1 items-center gap-2">
                    <SettingsIcon />
                    <span class="truncate">Konfiguration</span>
                  </a>
                  <button
                    type="button"
                    class="ml-auto shrink-0 rounded-sm outline-hidden hover:bg-sidebar-accent focus-visible:ring-2 focus-visible:ring-sidebar-ring group-data-[collapsible=icon]:hidden"
                    aria-expanded={configOpen}
                    aria-controls="sidebar-config-submenu"
                    aria-label={configOpen
                      ? "Konfigurations-Untermenü einklappen"
                      : "Konfigurations-Untermenü aufklappen"}
                    title={configOpen ? "Untermenü einklappen" : "Untermenü aufklappen"}
                    onclick={toggleConfig}
                    onkeydown={onConfigKeydown}
                  >
                    <ChevronRightIcon
                      class={cn("size-4 shrink-0 transition-transform", configOpen && "rotate-90")}
                    />
                  </button>
                </div>
              {/snippet}
            </Sidebar.MenuButton>
            {#if configOpen}
              <Sidebar.MenuSub id="sidebar-config-submenu" role="group" aria-label="Konfiguration" class="w-52">
                {#each CONFIG_NAV_ITEMS as item (item.href)}
                  <Sidebar.MenuSubItem>
                    <Sidebar.MenuSubButton
                      href={item.href}
                      isActive={isItemActive(item.href)}
                      title={item.label}
                    >
                      <item.icon />
                      <span>{item.label}</span>
                    </Sidebar.MenuSubButton>
                  </Sidebar.MenuSubItem>
                {/each}
              </Sidebar.MenuSub>
            {/if}
          </Sidebar.MenuItem>
        </Sidebar.Menu>
      </Sidebar.GroupContent>
    </Sidebar.Group>
  </Sidebar.Content>
  <Sidebar.Rail />
</Sidebar.Root>
