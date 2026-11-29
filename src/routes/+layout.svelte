<script lang="ts">
  import "../app.css";
  import { ModeWatcher } from "mode-watcher";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import AppSidebar from "$lib/components/app-sidebar.svelte";
  import ThemeToggle from "$lib/components/theme-toggle.svelte";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  // App-Logo als Inline-SVG (fill="currentColor" im Asset): ?raw liefert den rohen
  // SVG-Quelltext (?inline würde eine Data-URI liefern, die als Text rendern würde).
  // Über text-primary erbt das SVG currentColor und folgt damit Light/Dark-Mode und
  // Akzentfarbenwechsel.
  import logoSvg from "$lib/assets/logo.svg?raw";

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
      <div class="mx-auto flex h-12 w-full max-w-6xl items-center justify-between px-6">
        <span class="flex items-center gap-2 text-sm font-semibold tracking-tight">
          <span
            class="inline-block size-6 shrink-0 text-primary [&>svg]:block [&>svg]:size-full"
            aria-hidden="true"
          >{@html logoSvg}</span>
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
    <div class="mx-auto w-full max-w-6xl space-y-6 px-6 py-6">
      {@render children()}
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
