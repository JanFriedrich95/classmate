<script lang="ts">
  import "../app.css";
  import { ModeWatcher } from "mode-watcher";
  import { page } from "$app/state";
  import * as Sidebar from "$lib/components/ui/sidebar/index.js";
  import AppSidebar from "$lib/components/app-sidebar.svelte";
  import ThemeToggle from "$lib/components/theme-toggle.svelte";
  import { sidebarState } from "$lib/sidebar-state.svelte.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { loadQuarterChars } from "$lib/quarter-chars.svelte.js";
  import { cn } from "$lib/utils.js";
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

  // Viertelschritt-Zeichen einmalig aus app_settings laden (für die Raster-Eingabe).
  $effect(() => {
    void loadQuarterChars();
  });

  // Seiten, deren Inhalt sich der Fensterbreite anpasst (kein 6xl-Cap): die Klassen-Detailseite
  // mit dem Notenraster, solange dort der Toggle „Volle Breite“ aktiv ist (appSettings).
  const fullWidthPage = $derived(
    /^\/classes\/\d+\/?$/.test(page.url.pathname) && appSettings.classPageFullWidth,
  );
  const containerClass = $derived(
    cn("mx-auto w-full px-6", fullWidthPage ? "max-w-none" : "max-w-6xl"),
  );
</script>

<ModeWatcher />
<Sidebar.Provider bind:open={sidebarState.open}>
  <AppSidebar />
  <Sidebar.Inset class="bg-muted/30">
    <!-- Sticky-Header der Content-Area: halbtransparent + backdrop-blur für Layering-Effekt beim Scrollen. -->
    <header class="sticky top-0 z-40 border-b bg-background/80 backdrop-blur">
      <div class={cn(containerClass, "flex h-12 items-center justify-between")}>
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
    <div class={cn(containerClass, "space-y-6 py-6")}>
      {@render children()}
    </div>
  </Sidebar.Inset>
</Sidebar.Provider>
