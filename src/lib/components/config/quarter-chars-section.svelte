<script lang="ts">
  import { onMount } from "svelte";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import {
    loadQuarterChars,
    quarterChars,
    saveQuarterChar,
  } from "$lib/quarter-chars.svelte.js";
  import {
    QUARTER_STEPS,
    labelOf,
    type QuarterStep,
  } from "$lib/quarter-chars.js";
  import { showToast } from "$lib/toast.svelte.js";

  /**
   * Konfigurierbare Viertelschritt-Zeichen für die Punkte-/Noteneingabe (Teil B).
   * Pro Schritt genau ein Zeichen (Default # / . / ^, Migration 0016), persistiert in
   * app_settings über die generischen set_setting/get_settings-Commands. Änderung wirkt
   * sofort (derselbe reaktive Store, den die Raster-Handler lesen) — kein Neustart.
   * Validierung: genau 1 Zeichen, keine Ziffer, kein Komma, paarweise verschieden;
   * ungültige Werte werden abgelehnt und nicht gespeichert.
   */

  // Lokale Entwürfe je Feld; Basis ist der reaktive Store.
  let drafts = $state<Record<QuarterStep, string>>({
    step25: quarterChars.step25,
    step50: quarterChars.step50,
    step75: quarterChars.step75,
  });
  // Fehlermeldung je Feld (null = ok); globale Kollisionsmeldung.
  let errors = $state<Record<QuarterStep, string | null>>({
    step25: null,
    step50: null,
    step75: null,
  });

  onMount(() => {
    // Store ggf. nachladen (im Root-Layout schon geschehen) und Entwürfe synchronisieren.
    void loadQuarterChars().then(() => {
      drafts = {
        step25: quarterChars.step25,
        step50: quarterChars.step50,
        step75: quarterChars.step75,
      };
    });
  });

  /** Speichert ein Feld (onBlur/Enter): validiert und persistiert, Fehler inline. */
  async function save(step: QuarterStep) {
    const value = drafts[step];
    const error = await saveQuarterChar(step, value);
    errors[step] = error;
    if (error === null) {
      showToast(`Zeichen für ${labelOf(step)} gespeichert: „${value}“`);
    }
  }

  const helperText: Record<QuarterStep, string> = {
    step25: "Wird bei der Punkte-/Noteneingabe in 2,25 umgewandelt",
    step50: "Wird bei der Punkte-/Noteneingabe in 2,5 umgewandelt",
    step75: "Wird bei der Punkte-/Noteneingabe in 2,75 umgewandelt",
  };
</script>

<section class="rounded-md border bg-background" aria-label="Viertelschritt-Zeichen">
  <div class="border-b px-3 py-2">
    <h2 class="text-sm font-semibold">Viertelschritt-Zeichen</h2>
  </div>
  <div class="flex flex-col gap-3 p-3">
    <p class="text-xs text-muted-foreground">
      Zeichen für die Schnellerfassung in den Punkterastern und der direkten Noteneingabe:
      Tippt man einen Wert und danach das Zeichen, wird der Nachkommaanteil gesetzt
      („2“ + Zeichen für x,25 ergibt „2,25“). Das Komma bleibt für freie Dezimalwerte
      reserviert. Je Feld genau ein Zeichen — keine Ziffer und kein Komma; die drei Zeichen
      müssen verschieden sein.
    </p>
    <div class="grid gap-3 sm:grid-cols-3">
      {#each QUARTER_STEPS as step (step)}
        <div class="flex flex-col gap-1.5">
          <Label for={`quarter-char-${step}`} class="text-xs text-muted-foreground">
            Zeichen für {labelOf(step)}
          </Label>
          <Input
            id={`quarter-char-${step}`}
            bind:value={drafts[step]}
            maxlength={2}
            aria-label={`Zeichen für ${labelOf(step)}`}
            aria-describedby={`quarter-char-${step}-helper`}
            aria-invalid={errors[step] !== null}
            onblur={() => void save(step)}
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void save(step);
              }
            }}
            class="h-8 w-16 text-center text-base font-medium tabular-nums"
          />
          <p id={`quarter-char-${step}-helper`} class="text-xs text-muted-foreground">
            {helperText[step]}
          </p>
          {#if errors[step]}
            <p role="alert" class="text-xs text-destructive">{errors[step]}</p>
          {/if}
        </div>
      {/each}
    </div>
  </div>
</section>
