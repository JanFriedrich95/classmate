<script lang="ts">
  import type { Snippet } from "svelte";
  import * as Card from "$lib/components/ui/card/index.js";
  import ArrowRightIcon from "@lucide/svelte/icons/arrow-right";

  /**
   * Gemeinsame Klassenkarte (Dashboard, Klassenübersicht /classes, Archiv /classes/archive).
   *
   * Aufbau wie die Leistungs-Karten des Dashboards: Link um die ganze Card
   * (`a > Card.Root size="sm" > Card.Content`), dadurch identisches Padding.
   * Optionale `actions` (z. B. Menü-Button) liegen als Geschwister-Element außerhalb
   * des Links mit z-10 darüber und lösen daher keine Navigation aus.
   */
  let {
    name,
    href,
    studentCount,
    averageText,
    schemeText = undefined,
    schemeTitle = undefined,
    examCount = undefined,
    archived = false,
    /** Effektive Klassenfarbe (Override ?? Fachfarbe) als Farbstreifen am Kartenrand. */
    color = undefined,
    /** Fach der Klasse als Badge (Migration 0010: eine Klasse = ein Fach). */
    subjectName = undefined,
    /** Anzahl vergangener Leistungen dieser Klasse mit offenen Noten („N offen“-Badge). */
    incompleteCount = undefined,
    /** Dezenter Hinweis-Link UNTER der Karte (Empty States, z. B. „Schüler anlegen“). */
    hint = undefined,
    actions,
  }: {
    name: string;
    href: string;
    studentCount: number;
    /** Bereits schema-abhängig formatierter Klassenschnitt („–“ wenn keiner). */
    averageText: string;
    /** Notenschema-Name, z. B. „Noten (1-6)“; ohne Angabe ausgeblendet. */
    schemeText?: string;
    /** Tooltip für die Schema-Angabe, z. B. Wertebereich/Schritt des Schemas. */
    schemeTitle?: string;
    /** Leistungszahl; ohne Angabe ohne Leistungs-Teil im Untertitel. */
    examCount?: number;
    archived?: boolean;
    color?: string;
    subjectName?: string;
    incompleteCount?: number;
    hint?: { label: string; href: string };
    actions?: Snippet;
  } = $props();
</script>

<div class="relative h-full">
  <a
    {href}
    title={`Klasse ${name} öffnen`}
    class="block h-full rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
  >
    <Card.Root size="sm" class="relative h-full overflow-hidden transition-colors hover:bg-muted/50">
      {#if color}
        <!-- Farbstreifen am linken Kartenrand in der effektiven Klassenfarbe (volle Sättigung,
             kein Text darauf -> Kontrast unkritisch, funktioniert in Light/Dark) -->
        <span class="absolute inset-y-0 left-0 w-1" style:background-color={color} aria-hidden="true"></span>
      {/if}
      <!-- Unten Platz für den absolut positionierten hint-Link reservieren, damit die
           Kartenhöhe (und damit die Grid-Reihe) mit/ohne Hinweis identisch bleibt -->
      <Card.Content class="gap-2 {color ? 'pl-5' : ''} {hint ? 'pb-8' : ''}">
        <div class="flex items-center gap-1.5 pr-6">
          {#if color}
            <span
              class="size-2 shrink-0 rounded-full"
              style:background-color={color}
              aria-hidden="true"
            ></span>
          {/if}
          <p class="truncate text-sm font-semibold">{name}</p>
          {#if subjectName}
            <!-- Fach-Badge: dezente Tönung der Klassenfarbe (12 %) mit normaler Textfarbe —
                 lesbar in Light und Dark, konsistent mit dem Farbpunkt in der Sidebar -->
            <span
              class="shrink-0 rounded-md px-1.5 py-0.5 text-[10px] font-medium"
              style:background-color="color-mix(in srgb, {color ?? 'var(--muted)'} 12%, transparent)"
              style:color="var(--foreground)"
              title={`Fach: ${subjectName}`}
            >
              {subjectName}
            </span>
          {/if}
          {#if archived}
            <span
              class="shrink-0 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-400"
              title="Diese Klasse ist archiviert: Sie erscheint nicht in den Standard-Ansichten, ist hier aber voll einsehbar."
            >
              Archiviert
            </span>
          {/if}
          {#if incompleteCount !== undefined && incompleteCount > 0}
            <!-- Dezentes Warn-Badge: vergangene Leistungen dieser Klasse mit offenen Noten —
                 Amber-Tönung wie das Archiviert-Badge, lesbar in Light und Dark -->
            <span
              class="shrink-0 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-[10px] font-medium text-amber-700 dark:text-amber-400"
              title="{incompleteCount} vergangene {incompleteCount === 1 ? 'Leistung hat' : 'Leistungen haben'} noch offene Noten"
            >
              {incompleteCount} offen
            </span>
          {/if}
        </div>
        <p class="text-xs text-muted-foreground tabular-nums">{studentCount} Schüler</p>
        {#if schemeText}
          <p class="truncate text-xs text-muted-foreground" title={schemeTitle ?? schemeText}>{schemeText}</p>
        {/if}
        <p class="text-lg font-semibold leading-tight tabular-nums">{averageText}</p>
        <p class="text-xs text-muted-foreground">
          Klassenschnitt{#if examCount !== undefined}
            · {examCount} {examCount === 1 ? "Leistung" : "Leistungen"}{/if}
        </p>
      </Card.Content>
    </Card.Root>
  </a>
  {#if actions}
    <div class="absolute top-2 right-2 z-10">
      {@render actions()}
    </div>
  {/if}
  {#if hint}
    <!-- Hinweis-Link IN der Karte (absolut am unteren Rand, außerhalb des Karten-Links ->
         kein verschachteltes <a>, z-10 wie actions): ragt nicht aus der Grid-Reihe.
         Akzent nur hier als Interaktionsfarbe. -->
    <a
      href={hint.href}
      class="absolute bottom-2 left-5 z-10 flex items-center gap-1 rounded-sm text-xs font-medium text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 {color ? '' : 'left-3'}"
    >
      {hint.label}
      <ArrowRightIcon class="size-3" aria-hidden="true" />
    </a>
  {/if}
</div>
