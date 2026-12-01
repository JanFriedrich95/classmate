import { browser } from "$app/environment";

const STORAGE_KEY = "classmate-sidebar";

type PersistedSidebarState = {
  open: boolean;
  pinned: boolean;
  /** Aufgeklappte Untermenü-Gruppen (Schlüssel = Gruppenname, z. B. "classes", "config"). */
  groups: Record<string, boolean>;
};

const DEFAULT_STATE: PersistedSidebarState = { open: true, pinned: true, groups: {} };

function loadGroups(value: unknown): Record<string, boolean> {
  const groups: Record<string, boolean> = {};
  if (typeof value === "object" && value !== null) {
    for (const [key, entry] of Object.entries(value)) {
      if (typeof entry === "boolean") groups[key] = entry;
    }
  }
  return groups;
}

function loadState(): PersistedSidebarState {
  if (!browser) return DEFAULT_STATE;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return DEFAULT_STATE;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return DEFAULT_STATE;
    const { open, pinned, groups } = parsed as Record<string, unknown>;
    return {
      open: typeof open === "boolean" ? open : DEFAULT_STATE.open,
      pinned: typeof pinned === "boolean" ? pinned : DEFAULT_STATE.pinned,
      groups: loadGroups(groups),
    };
  } catch {
    return DEFAULT_STATE;
  }
}

/**
 * Sidebar-Zustand als Runes-State, in localStorage persistiert.
 *
 * - open: ob die Sidebar aktuell geöffnet (eingeblendet) ist.
 * - pinned: ob die Sidebar "angepinnt" ist. Angepinnt kollabiert sie nur
 *   zur schmalen Symbolleiste (collapsible="icon"), gelöst wird sie im
 *   eingeklappten Zustand komplett ausgeblendet (collapsible="offcanvas").
 * - groups: aufgeklappte Untermenü-Gruppen (z. B. "classes", "config"), Schlüssel
 *   ist der Gruppenname. So bleibt eine offene Gruppe auch beim Navigieren zwischen
 *   ihren Unterrouten (und über Reloads hinweg) offen.
 */
function createSidebarState() {
  const initial = loadState();
  let open = $state(initial.open);
  let pinned = $state(initial.pinned);
  let groups = $state<Record<string, boolean>>(initial.groups);

  function persist() {
    if (!browser) return;
    try {
      const state: PersistedSidebarState = { open, pinned, groups };
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // localStorage nicht verfügbar: Zustand nur im Speicher halten.
    }
  }

  return {
    get open() {
      return open;
    },
    set open(value: boolean) {
      open = value;
      persist();
    },
    get pinned() {
      return pinned;
    },
    set pinned(value: boolean) {
      pinned = value;
      persist();
    },
    toggle() {
      open = !open;
      persist();
    },
    togglePinned() {
      pinned = !pinned;
      persist();
    },
    isGroupOpen(name: string): boolean {
      return groups[name] === true;
    },
    setGroupOpen(name: string, value: boolean) {
      groups[name] = value;
      persist();
    },
    toggleGroup(name: string) {
      groups[name] = !groups[name];
      persist();
    },
  };
}

export const sidebarState = createSidebarState();
