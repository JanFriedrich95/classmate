<script lang="ts">
  import { errorMessage, getTermSettings, setTermSettings } from "$lib/ipc";
  import { DEFAULT_TERM_BOUNDARY, formatBoundaryLabel } from "$lib/terms.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import CheckIcon from "@lucide/svelte/icons/check";

  // Halbjahres-Einstellungen (Backend app_settings): Switch + Grenze, gespeichert über
  // set_term_settings. Lokaler Entwurf, bis „Speichern“ erfolgreich war.
  // Die Grenze hat kein Jahr: das Datum wird über einen festen Schaltjahr-Stellvertreter
  // (2000) gewählt, damit auch der 29. Februar selektierbar ist; „MM-TT“ fürs Backend.
  const LEAP_YEAR = "2000";
  let enabled = $state(false);
  let boundaryDate = $state(`${LEAP_YEAR}-${DEFAULT_TERM_BOUNDARY}`);

  function toDateValue(boundary: string): string {
    return /^\d{2}-\d{2}$/.test(boundary) ? `${LEAP_YEAR}-${boundary}` : `${LEAP_YEAR}-${DEFAULT_TERM_BOUNDARY}`;
  }

  function toBoundary(dateValue: string): string {
    return dateValue.slice(5);
  }
  let loaded = $state(false);
  let busy = $state(false);
  // Kurzbestätigung nach erfolgreichem Speichern bzw. Fehlermeldung (inline, wie in den
  // anderen Sektionen — kein Alert).
  let saved = $state(false);
  let error = $state<string | null>(null);

  // Start: aktuelle Einstellungen laden (einmalig).
  $effect(() => {
    void (async () => {
      try {
        const s = await getTermSettings();
        enabled = s.enabled;
        boundaryDate = toDateValue(s.boundary);
        loaded = true;
      } catch (e) {
        error = `Einstellungen konnten nicht geladen werden: ${errorMessage(e)}`;
      }
    })();
  });

  async function handleSave() {
    if (busy) return;
    busy = true;
    saved = false;
    error = null;
    try {
      const boundary = toBoundary(boundaryDate);
      if (!boundary) {
        error = "Bitte ein Datum für die Halbjahresgrenze wählen.";
        return;
      }
      const s = await setTermSettings(enabled, boundary);
      enabled = s.enabled;
      boundaryDate = toDateValue(s.boundary);
      saved = true;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<section class="rounded-md border bg-background" aria-label="Halbjahre">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Halbjahre</h2>
  </div>
  <div class="flex flex-col gap-3 p-3">
    <p class="text-xs text-muted-foreground">
      Das Schuljahr läuft von August bis Juli: Leistungen mit Datum von August bis zur
      Grenze zählen zu Halbjahr 1, danach (bis Juli) zu Halbjahr 2 — z. B. bei Grenze
      „31. Januar“ ist der November im Halbjahr 1. Die Grenze hat kein Jahr und gilt
      dauerhaft. Ist die Funktion aktiviert, bieten die Klassen- und Score-Ansichten einen
      Halbjahr-Filter („Alle | HJ1 | HJ2“); deaktiviert verhält sich die App wie bisher
      ohne Halbjahre.
    </p>
    <div class="flex items-center gap-2">
      <Switch id="term-feature-enabled" bind:checked={enabled} size="sm" />
      <Label for="term-feature-enabled" class="text-sm font-normal text-muted-foreground">
        Halbjahres-Ansichten aktivieren
      </Label>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <Label for="term-boundary" class="text-xs text-muted-foreground">
        Grenze (Ende von Halbjahr 1)
      </Label>
      <Input
        id="term-boundary"
        type="date"
        bind:value={boundaryDate}
        disabled={!enabled}
        class="h-8 w-44"
        aria-label={`Halbjahresgrenze wählen, aktuell ${formatBoundaryLabel(toBoundary(boundaryDate))}`}
      />
      <Button variant="outline" size="sm" disabled={busy || !loaded} onclick={() => void handleSave()}>
        Speichern
      </Button>
      {#if saved}
        <span role="status" class="inline-flex items-center gap-1 text-xs text-primary">
          <CheckIcon class="size-3.5" />
          Gespeichert.
        </span>
      {/if}
    </div>
    {#if error}
      <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-2 py-1.5 text-xs text-destructive">
        {error}
      </p>
    {/if}
  </div>
</section>
