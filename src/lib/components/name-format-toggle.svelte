<script lang="ts">
  import { appSettings } from "$lib/app-settings.svelte.js";
  import type { NameDisplayMode } from "$lib/utils/student-name.js";
  import ArrowLeftRightIcon from "@lucide/svelte/icons/arrow-left-right";

  /** Namensformat-Umschalter (persistiert über appSettings): EIN Icon-Button mit
   *  Tausch-Pfeilen, der zwischen den beiden Reihenfolgen umschaltet. Es gibt
   *  kein universelles Icon für „Vorname/Nachname" — deshalb wird der Vorgang
   *  (Reihenfolge tauschen) statt der Namen symbolisiert. Der Tooltip und
   *  aria-label zeigen das aktive Format und die Aktion. */
  const nameMode = $derived<NameDisplayMode>(appSettings.nameDisplayMode);

  const modeLabel = $derived(
    nameMode === "firstLast" ? "Vorname Nachname" : "Nachname, Vorname",
  );
  const nextMode = $derived<NameDisplayMode>(
    nameMode === "firstLast" ? "lastFirst" : "firstLast",
  );

  function toggle() {
    appSettings.nameDisplayMode = nextMode;
  }
</script>

<button
  type="button"
  onclick={toggle}
  aria-label={`Namensanzeige: ${modeLabel} — klicken zum Wechseln`}
  title={`Namensanzeige: ${modeLabel} — klicken zum Wechseln`}
  class="inline-flex size-8 items-center justify-center rounded-md border bg-background text-muted-foreground transition-colors hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
>
  <ArrowLeftRightIcon class="size-4" />
</button>
