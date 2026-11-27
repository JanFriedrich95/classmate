<script lang="ts">
  import "../app.css";
  import { ModeWatcher } from "mode-watcher";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import AppSidebar from "$lib/components/app-sidebar.svelte";
  import ThemeToggle from "$lib/components/theme-toggle.svelte";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";
  import { appSettings } from "$lib/app-settings.svelte.js";

  let { children } = $props();

  // Akzentfarbe als data-Attribut auf <html> setzen (CSS-Overrides in app.css);
  // beim initialen Paint übernimmt das Inline-Script in app.html.
  $effect(() => {
    document.documentElement.dataset.accent = appSettings.accent;
  });
</script>

<ModeWatcher />
<Sidebar.Provider bind:open={sidebarState.open}>
  <AppSidebar />
  <Sidebar.Inset class="bg-muted/30">
    <header class="sticky top-0 z-40 border-b bg-background">
      <div class="mx-auto flex h-12 w-full max-w-6xl items-center justify-between px-4">
        <span class="flex items-center gap-2 text-sm font-semibold tracking-tight">
          <span class="inline-block size-3 rounded-[3px] bg-primary"></span>
          ClassMate
        </span>
        <div class="flex items-center gap-2">
          <Sidebar.Trigger
            aria-label="Sidebar ein- oder ausklappen"
            title="Sidebar umschalten"
          />
          <ThemeToggle />
        </div>
      </div>
    </header>
    <div class="mx-auto w-full max-w-6xl space-y-4 px-4 py-4">
      {@render children()}
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
