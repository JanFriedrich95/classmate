<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import type { Component } from "svelte";
  import LayoutDashboardIcon from "@lucide/svelte/icons/layout-dashboard";
  import UsersIcon from "@lucide/svelte/icons/users";
  import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
  import ClockIcon from "@lucide/svelte/icons/clock";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import PinIcon from "@lucide/svelte/icons/pin";
  import PinOffIcon from "@lucide/svelte/icons/pin-off";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";
  import LayoutGridIcon from "@lucide/svelte/icons/layout-grid";
  import ArchiveIcon from "@lucide/svelte/icons/archive";
  import ListIcon from "@lucide/svelte/icons/list";
  import BookmarkIcon from "@lucide/svelte/icons/bookmark";
  import EllipsisVerticalIcon from "@lucide/svelte/icons/ellipsis-vertical";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { assessmentViews } from "$lib/assessment-views.svelte.js";
  import type { AssessmentView } from "$lib/assessment-views.js";
  import { errorMessage } from "$lib/ipc";
  import { CONFIG_NAV_ITEMS } from "$lib/config-nav.js";
  import CmMonogram from "$lib/components/cm-monogram.svelte";
  import { cn } from "$lib/utils.js";

  // Typografie-Hierarchie der Navigation: Einträge semibold (600) und eine Stufe
  // kleiner, damit Bereichs-Parent und Untermenüs klar gegeneinander abgesetzt sind.
  // Fokus-Ring in der Akzentfarbe Indigo #4F46E5 (--color-focus, siehe app.css).
  const NAV_ITEM_CLASS = "text-[13px] font-semibold data-active:font-semibold focus-visible:ring-focus/80";
  const NAV_SUB_CLASS = "text-xs font-semibold focus-visible:ring-focus/80";

  type NavItem = {
    href: string;
    label: string;
    icon: Component;
  };

  const dashboardItem: NavItem = { href: "/dashboard", label: "Dashboard", icon: LayoutDashboardIcon };
  const timeItem: NavItem = { href: "/time", label: "Zeiterfassung", icon: ClockIcon };

  const sidebar = Sidebar.useSidebar();

  /** Befindet sich die aktuelle Route im Klassen-Bereich (/classes, /classes/<id>, /classes/archive)? */
  const onClassesRoute = $derived(
    page.url.pathname === "/classes" || page.url.pathname.startsWith("/classes/"),
  );

  /** Befindet sich die aktuelle Route im Konfigurations-Bereich (/config, /config/<untereintrag>)? */
  const onConfigRoute = $derived(
    page.url.pathname === "/config" || page.url.pathname.startsWith("/config/"),
  );

  /** Befindet sich die aktuelle Route im Leistungsbereich (/assessments, /assessments/<id>)? */
  const onAssessmentsRoute = $derived(
    page.url.pathname === "/assessments" || page.url.pathname.startsWith("/assessments/"),
  );

  // Aufklapp-Zustand der Untermenüs als persistierter Sidebar-State (localStorage); initial zu.
  // Die folgenden Effekte klappen die jeweilige Gruppe auf, sobald die App auf einer Route des
  // Bereichs startet oder dorthin navigiert — offen bleibt sie auch beim Wechsel zwischen den
  // Unterrouten des Bereichs.
  const classesOpen = $derived(sidebarState.isGroupOpen("classes"));
  const configOpen = $derived(sidebarState.isGroupOpen("config"));
  const assessmentsOpen = $derived(sidebarState.isGroupOpen("assessments"));

  $effect(() => {
    if (onClassesRoute) sidebarState.setGroupOpen("classes", true);
  });

  $effect(() => {
    if (onConfigRoute) sidebarState.setGroupOpen("config", true);
  });

  $effect(() => {
    if (onAssessmentsRoute) sidebarState.setGroupOpen("assessments", true);
  });

  // Klassenbestand für das Untermenü laden (aktive Klassen).
  $effect(() => {
    void classesState.reload();
  });

  // Gespeicherte Leistungs-Views laden (gemeinsamer Singleton mit der /assessments-Seite).
  $effect(() => {
    void assessmentViews.reload();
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

  /**
   * Klick auf den Leistungen-Parent: im expandierten Zustand klappt das Untermenü auf/zu;
   * im kollabierten Zustand (Icon-Modus) navigiert der Klick direkt zu /assessments.
   */
  function toggleAssessments() {
    if (sidebar.state === "collapsed") {
      void goto("/assessments");
      return;
    }
    sidebarState.toggleGroup("assessments");
  }

  /** ArrowDown auf dem Leistungen-Parent klappt auf und fokussiert den ersten Untermenü-Eintrag. */
  function onAssessmentsKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && !assessmentsOpen && sidebar.state !== "collapsed") {
      event.preventDefault();
      sidebarState.setGroupOpen("assessments", true);
      queueMicrotask(() => {
        document.getElementById("sidebar-assessments-submenu")?.querySelector("a")?.focus();
      });
    }
  }

  /**
   * Wendet eine gespeicherte View an: setzt Filter- und Sortierzustand der Seite
   * (assessmentViews-Singleton, URL bleibt /assessments) und navigiert dorthin.
   */
  async function applyView(view: AssessmentView) {
    assessmentViews.applyView(view);
    await goto("/assessments");
  }

  /** „Alle Leistungen“: setzt den Zustand auf Default und navigiert zu /assessments. */
  function showAllAssessments() {
    assessmentViews.resetToDefault();
    void goto("/assessments");
  }

  // View verwalten: Umbenennen (Dialog) und Löschen (AlertDialog) je Sidebar-Eintrag.
  let renameTarget = $state<AssessmentView | null>(null);
  let renameName = $state("");
  let renameError = $state<string | null>(null);
  let renameBusy = $state(false);

  function openRenameDialog(view: AssessmentView) {
    renameTarget = view;
    renameName = view.name;
    renameError = null;
    renameBusy = false;
  }

  function handleRenameOpenChange(open: boolean) {
    if (!open && !renameBusy) {
      renameTarget = null;
      renameError = null;
    }
  }

  async function handleRename(event: SubmitEvent) {
    event.preventDefault();
    const target = renameTarget;
    if (!target || renameBusy) return;
    renameBusy = true;
    renameError = null;
    try {
      await assessmentViews.renameView(target.id, renameName);
      renameTarget = null;
    } catch (e) {
      // z. B. Dublette: „Eine View mit dem Namen … existiert bereits.“ — Klartext im Dialog.
      renameError = errorMessage(e);
    } finally {
      renameBusy = false;
    }
  }

  let deleteTarget = $state<AssessmentView | null>(null);
  let deleteError = $state<string | null>(null);
  let deleteBusy = $state(false);

  function openDeleteDialog(view: AssessmentView) {
    deleteTarget = view;
    deleteError = null;
    deleteBusy = false;
  }

  function handleDeleteOpenChange(open: boolean) {
    if (!open && !deleteBusy) {
      deleteTarget = null;
      deleteError = null;
    }
  }

  async function handleDeleteView() {
    const target = deleteTarget;
    if (!target || deleteBusy) return;
    deleteBusy = true;
    deleteError = null;
    try {
      await assessmentViews.removeView(target.id);
      deleteTarget = null;
    } catch (e) {
      deleteError = errorMessage(e);
    } finally {
      deleteBusy = false;
    }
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
    <Sidebar.MenuButton
      class={NAV_ITEM_CLASS}
      isActive={isItemActive(item.href)}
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
{/snippet}

<Sidebar.Root side="left" collapsible={sidebarState.pinned ? "icon" : "offcanvas"}>
  <Sidebar.Header>
    <div class="flex items-center gap-2">
      <!-- CM-Monogramm als Mark-Element (28 px); im eingeklappten Icon-Modus mittig sichtbar. -->
      <CmMonogram class="size-7 group-data-[collapsible=icon]:mx-auto" />
      <span class="px-1 text-xs font-semibold text-muted-foreground group-data-[collapsible=icon]:hidden">
        ClassMate
      </span>
      <Button
        variant="ghost"
        size="icon-sm"
        class="ml-auto focus-visible:ring-focus/80"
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
        <Sidebar.Menu class="gap-1.5">
          {@render navItem(dashboardItem)}
          {@render navItem(timeItem)}

          <!-- Klassen: aufklappbarer Parent. Klick auf Label/Icon klappt das Untermenü
               auf/zu (aria-expanded); die Übersicht /classes ist als eigener Eintrag
               „Alle Klassen“ im Untermenü erreichbar. Im kollabierten Zustand (Icon-Modus)
               navigiert der Klick direkt zur Übersicht. -->
          <Sidebar.MenuItem>
            <Sidebar.MenuButton class={NAV_ITEM_CLASS} isActive={onClassesRoute} tooltipContent="Klassen">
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
              <Sidebar.MenuSub id="sidebar-classes-submenu" role="group" aria-label="Klassen" class="mt-1.5 w-52">
                <Sidebar.MenuSubItem>
                  <Sidebar.MenuSubButton
                    class={NAV_SUB_CLASS}
                    href="/classes"
                    isActive={page.url.pathname === "/classes"}
                    title="Alle Klassen anzeigen"
                  >
                    <LayoutGridIcon />
                    <span>Alle Klassen</span>
                  </Sidebar.MenuSubButton>
                </Sidebar.MenuSubItem>
                {#each classesState.active as cls (cls.id)}
                  {@const subjectName = classesState.subjectById(cls.subject_id)?.name}
                  <Sidebar.MenuSubItem>
                    <Sidebar.MenuSubButton
                      class={NAV_SUB_CLASS}
                      href={`/classes/${cls.id}`}
                      isActive={page.url.pathname === `/classes/${cls.id}`}
                      title={`${cls.name} — ${subjectName ?? ""}`}
                    >
                      <!-- Farbpunkt in der effektiven Klassenfarbe (Override ?? Fachfarbe) -->
                      <span
                        class="size-2 shrink-0 rounded-full"
                        style:background-color={classesState.colorOf(cls)}
                        aria-hidden="true"
                      ></span>
                      <!-- Fachname immer mit anzeigen (Klassennamen sind nicht eindeutig,
                           Migration 0024): „10a · Mathematik“. -->
                      <span class="truncate"
                        >{cls.name}{#if subjectName}
                          <span class="text-muted-foreground"> · {subjectName}</span>{/if}</span
                      >
                    </Sidebar.MenuSubButton>
                  </Sidebar.MenuSubItem>
                {/each}
                <Sidebar.MenuSubItem>
                  <Sidebar.MenuSubButton
                    class={NAV_SUB_CLASS}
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

          <!-- Leistungen: aufklappbarer Parent wie die Klassen-Gruppe. Erster Untereintrag
               „Alle Leistungen“ (Default-Zustand), darunter je gespeicherter View ein Eintrag
               mit Drei-Punkte-Kontextmenü (Umbenennen/Löschen). Klick auf Label/Icon klappt
               auf/zu; im kollabierten Zustand navigiert der Klick direkt zu /assessments. -->
          <Sidebar.MenuItem>
            <Sidebar.MenuButton class={NAV_ITEM_CLASS} isActive={onAssessmentsRoute} tooltipContent="Leistungen">
              {#snippet child({ props })}
                <button
                  type="button"
                  {...props}
                  aria-expanded={assessmentsOpen}
                  aria-controls="sidebar-assessments-submenu"
                  onclick={toggleAssessments}
                  onkeydown={onAssessmentsKeydown}
                >
                  <ClipboardListIcon />
                  <span>Leistungen</span>
                  <ChevronRightIcon
                    class={cn("ml-auto size-4 shrink-0 transition-transform", assessmentsOpen && "rotate-90")}
                  />
                </button>
              {/snippet}
            </Sidebar.MenuButton>
            {#if assessmentsOpen}
              <Sidebar.MenuSub id="sidebar-assessments-submenu" role="group" aria-label="Leistungen" class="mt-1.5 w-52">
                <Sidebar.MenuSubItem>
                  <Sidebar.MenuSubButton
                    class={NAV_SUB_CLASS}
                    href="/assessments"
                    isActive={onAssessmentsRoute && assessmentViews.isDefault}
                    onclick={showAllAssessments}
                    title="Alle Leistungen anzeigen (Default-Filter)"
                  >
                    <ListIcon />
                    <span>Alle Leistungen</span>
                  </Sidebar.MenuSubButton>
                </Sidebar.MenuSubItem>
                {#each assessmentViews.views as view (view.id)}
                  <Sidebar.MenuSubItem>
                    <Sidebar.MenuSubButton
                      class={cn(NAV_SUB_CLASS, "pr-7")}
                      href="/assessments"
                      isActive={assessmentViews.activeView?.id === view.id}
                      onclick={() => void applyView(view)}
                      title={`View „${view.name}“ anwenden`}
                    >
                      <BookmarkIcon />
                      <span class="truncate">{view.name}</span>
                    </Sidebar.MenuSubButton>
                    <DropdownMenu.Root>
                      <DropdownMenu.Trigger
                        class="motion-ui absolute top-1/2 right-1 flex size-5 -translate-y-1/2 items-center justify-center rounded-md text-muted-foreground outline-hidden hover:bg-sidebar-accent hover:text-sidebar-accent-foreground focus-visible:ring-2 focus-visible:ring-focus/80 [&>svg]:size-3.5"
                        aria-label={`Aktionen für View ${view.name}`}
                        title={`Aktionen für View ${view.name}`}
                      >
                        <EllipsisVerticalIcon />
                      </DropdownMenu.Trigger>
                      <DropdownMenu.Content side="right" align="start" class="w-48">
                        <DropdownMenu.Item onclick={() => openRenameDialog(view)}>
                          <PencilIcon /> Umbenennen…
                        </DropdownMenu.Item>
                        <DropdownMenu.Item variant="destructive" onclick={() => openDeleteDialog(view)}>
                          <Trash2Icon /> Löschen…
                        </DropdownMenu.Item>
                      </DropdownMenu.Content>
                    </DropdownMenu.Root>
                  </Sidebar.MenuSubItem>
                {/each}
                {#if assessmentViews.views.length === 0}
                  <li class="px-2 py-1 text-xs text-muted-foreground">
                    Views über die Filter auf der Seite „Leistungen“ speichern.
                  </li>
                {/if}
              </Sidebar.MenuSub>
            {/if}
          </Sidebar.MenuItem>

          <!-- Konfiguration: aufklappbarer Parent wie die Klassen-Gruppe. Klick auf
               Label/Icon navigiert zu /config (Redirect auf den ersten Untereintrag);
               der Chevron klappt das Untermenü auf/zu (aria-expanded). Im kollabierten
               Zustand (Icon-Modus) ist nur der Navigations-Klick sichtbar. -->
          <Sidebar.MenuItem>
            <Sidebar.MenuButton class={NAV_ITEM_CLASS} isActive={onConfigRoute} tooltipContent="Konfiguration">
              {#snippet child({ props })}
                <div {...props}>
                  <a href="/config" class="flex min-w-0 flex-1 items-center gap-2">
                    <SettingsIcon />
                    <span class="truncate">Konfiguration</span>
                  </a>
                  <button
                    type="button"
                    class="motion-ui ml-auto shrink-0 rounded-sm outline-hidden hover:bg-sidebar-accent focus-visible:ring-2 focus-visible:ring-focus/80 group-data-[collapsible=icon]:hidden"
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
              <Sidebar.MenuSub id="sidebar-config-submenu" role="group" aria-label="Konfiguration" class="mt-1.5 w-52">
                {#each CONFIG_NAV_ITEMS as item (item.href)}
                  <Sidebar.MenuSubItem>
                    <Sidebar.MenuSubButton
                      class={NAV_SUB_CLASS}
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

<!-- View umbenennen (Kontextmenü der Sidebar-Einträge); Fehler als Klartext inline. -->
<Dialog.Root open={renameTarget !== null} onOpenChange={handleRenameOpenChange}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>View umbenennen</Dialog.Title>
      <Dialog.Description>
        {#if renameTarget}
          Neuer Name für die View „{renameTarget.name}“.
        {/if}
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleRename}>
      <div class="flex flex-col gap-1.5">
        <Label for="rename-view-name" class="text-xs text-muted-foreground">Name (Pflicht, max. 100 Zeichen)</Label>
        <Input
          id="rename-view-name"
          bind:value={renameName}
          aria-label="Neuer Name der View"
          maxlength={100}
          class="h-8"
        />
      </div>
      {#if renameError}
        <p role="alert" class="text-xs text-destructive">{renameError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" disabled={renameBusy} onclick={() => (renameTarget = null)}>Abbrechen</Button>
        <Button type="submit" disabled={renameBusy || renameName.trim() === ""}>
          {renameBusy ? "Wird umbenannt …" : "Umbenennen"}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<!-- View löschen (Bestätigung, Kontextmenü der Sidebar-Einträge); Fehler als Klartext inline. -->
<AlertDialog.Root open={deleteTarget !== null} onOpenChange={handleDeleteOpenChange}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>View löschen?</AlertDialog.Title>
      <AlertDialog.Description>
        {#if deleteTarget}
          Die View „{deleteTarget.name}“ wird gelöscht. Der aktuelle Filterzustand der Seite
          bleibt unverändert.
        {/if}
      </AlertDialog.Description>
    </AlertDialog.Header>
    {#if deleteError}
      <p role="alert" class="text-xs text-destructive">{deleteError}</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={deleteBusy}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={deleteBusy}
        onclick={(event) => {
          // Schließen verhindern, bis das Löschen entschieden ist (bei Fehler bleibt der Dialog offen).
          event.preventDefault();
          void handleDeleteView();
        }}
      >
        {deleteBusy ? "Löschen …" : "Löschen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
