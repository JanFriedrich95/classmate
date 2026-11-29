<script lang="ts">
  import { page } from "$app/state";
  import AccentSection from "$lib/components/config/accent-section.svelte";
  import AboutSection from "$lib/components/config/about-section.svelte";
  import BackupExportSection from "$lib/components/config/backup-export-section.svelte";
  import DangerZoneSection from "$lib/components/config/danger-zone-section.svelte";
  import GradeColorsSection from "$lib/components/config/grade-colors-section.svelte";
  import GradingSchemesSection from "$lib/components/config/grading-schemes-section.svelte";
  import NerdStatsSection from "$lib/components/config/nerd-stats-section.svelte";
  import StartViewSection from "$lib/components/config/start-view-section.svelte";
  import SubjectsSection from "$lib/components/config/subjects-section.svelte";
  import ThemeSection from "$lib/components/config/theme-section.svelte";

  // Vier Bereiche der Seite; die Sub-Navigation verlinkt per Hash-Anker direkt auf
  // die Abschnitte (z. B. /config#daten) — SvelteKit scrollt beim Hash-Wechsel zum Anker.
  const bereiche = [
    { id: "allgemein", label: "Allgemein" },
    { id: "unterricht", label: "Unterricht" },
    { id: "daten", label: "Daten" },
    { id: "ueber", label: "Über" },
  ] as const;

  function isActive(id: string): boolean {
    return page.url.hash === `#${id}`;
  }
</script>

<svelte:head>
  <title>ClassMate — Konfiguration</title>
</svelte:head>

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="text-lg font-semibold tracking-tight">Konfiguration</h1>
</div>

<!-- Sub-Navigation: horizontale Anchor-Leiste unter dem App-Header (ergänzt die bestehende
     Sidebar als zweite Ebene; Hash-Anker ermöglichen direkte Sprünge auf die Abschnitte). -->
<nav
  aria-label="Konfigurationsbereiche"
  class="sticky top-12 z-30 -mx-4 border-b bg-background/95 px-4 py-2 backdrop-blur supports-[backdrop-filter]:bg-background/80"
>
  <ul class="flex flex-wrap items-center gap-1">
    {#each bereiche as bereich (bereich.id)}
      {@const active = isActive(bereich.id)}
      <li>
        <a
          href="#{bereich.id}"
          aria-current={active ? "location" : undefined}
          class="rounded-md px-3 py-1.5 text-sm font-medium transition-colors {active
            ? 'bg-primary/10 text-primary'
            : 'text-muted-foreground hover:bg-muted hover:text-foreground'}"
        >
          {bereich.label}
        </a>
      </li>
    {/each}
  </ul>
</nav>

<!-- Jeder Bereich ist ein Abschnitt (Anchor-Ziel) mit den bestehenden Komponenten als Karten. -->
<div class="flex flex-col gap-8">
  <section id="allgemein" aria-label="Allgemein" class="flex scroll-mt-24 flex-col gap-4">
    <h2 class="text-base font-semibold tracking-tight">Allgemein</h2>
    <ThemeSection />
    <AccentSection />
    <StartViewSection />
  </section>

  <section id="unterricht" aria-label="Unterricht" class="flex scroll-mt-24 flex-col gap-4">
    <h2 class="text-base font-semibold tracking-tight">Unterricht</h2>
    <SubjectsSection />
    <GradingSchemesSection />
    <GradeColorsSection />
  </section>

  <section id="daten" aria-label="Daten" class="flex scroll-mt-24 flex-col gap-4">
    <h2 class="text-base font-semibold tracking-tight">Daten</h2>
    <NerdStatsSection />
    <BackupExportSection />
    <DangerZoneSection />
  </section>

  <section id="ueber" aria-label="Über" class="flex scroll-mt-24 flex-col gap-4">
    <h2 class="text-base font-semibold tracking-tight">Über</h2>
    <AboutSection />
  </section>
</div>
