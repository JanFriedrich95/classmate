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
  import { cn } from "$lib/utils.js";

  type NavItem = {
    href: string;
    label: string;
    icon: Component;
  };

  const dashboardItem: NavItem = { href: "/dashboard", label: "Dashboard", icon: LayoutDashboardIcon };
  const bottomNavItems: NavItem[] = [
    { href: "/assessments", label: "Leistungen", icon: ClipboardListIcon },
    { href: "/config", label: "Konfiguration", icon: SettingsIcon },
  ];

  const sidebar = Sidebar.useSidebar();

  /** Befindet sich die aktuelle Route im Klassen-Bereich (/classes, /classes/<id>, /classes/archive)? */
  const onClassesRoute = $derived(
    page.url.pathname === "/classes" || page.url.pathname.startsWith("/classes/"),
  );

  // Untermenü der Klassen: initial zu; das folgende Effekt klappt es auf, sobald die App
  // auf einer Klassen-Route startet oder dorthin navigiert.
  let classesOpen = $state(false);

  // Beim Navigieren innerhalb des Klassen-Bereichs das Untermenü aufklappen.
  $effect(() => {
    if (onClassesRoute) classesOpen = true;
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
    classesOpen = !classesOpen;
  }

  /** ArrowDown auf dem Parent klappt auf und fokussiert den ersten Untermenü-Eintrag. */
  function onClassesKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && !classesOpen && sidebar.state !== "collapsed") {
      event.preventDefault();
      classesOpen = true;
      queueMicrotask(() => {
        document.getElementById("sidebar-classes-submenu")?.querySelector("a")?.focus();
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
        </Sidebar.Menu>
      </Sidebar.GroupContent>
    </Sidebar.Group>
  </Sidebar.Content>
  <Sidebar.Rail />
</Sidebar.Root>
