import { browser } from "$app/environment";

const STORAGE_KEY = "classmate-sidebar";

type PersistedSidebarState = {
  open: boolean;
  pinned: boolean;
};

const DEFAULT_STATE: PersistedSidebarState = { open: true, pinned: true };

function loadState(): PersistedSidebarState {
  if (!browser) return DEFAULT_STATE;
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return DEFAULT_STATE;
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return DEFAULT_STATE;
    const { open, pinned } = parsed as Record<string, unknown>;
    return {
      open: typeof open === "boolean" ? open : DEFAULT_STATE.open,
      pinned: typeof pinned === "boolean" ? pinned : DEFAULT_STATE.pinned,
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
 */
function createSidebarState() {
  const initial = loadState();
  let open = $state(initial.open);
  let pinned = $state(initial.pinned);

  function persist() {
    if (!browser) return;
    try {
      const state: PersistedSidebarState = { open, pinned };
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
  };
}

export const sidebarState = createSidebarState();
