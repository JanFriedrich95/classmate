<script lang="ts">
  import { onMount } from "svelte";
  import { Chart, registerables, type ChartConfiguration } from "chart.js";

  Chart.register(...registerables);

  type Props = {
    /** Komplette Chart.js-Konfiguration; Änderungen aktualisieren den Chart in-place. */
    config: ChartConfiguration;
    class?: string;
  };

  let { config, class: className }: Props = $props();

  let canvas: HTMLCanvasElement | undefined = $state();
  let chart: Chart | null = null;

  // Erzeugt den Chart beim Mount und aktualisiert Daten/Optionen bei jeder
  // Konfigurationsänderung (config ist im Parent ein $derived → neues Objekt pro Recompute).
  $effect(() => {
    const cfg = config;
    if (!canvas) return;
    if (!chart) {
      chart = new Chart(canvas, cfg);
    } else {
      chart.data = cfg.data;
      chart.options = cfg.options ?? {};
      chart.update();
    }
  });

  onMount(() => {
    return () => {
      chart?.destroy();
      chart = null;
    };
  });
</script>

<!-- Parent gibt die Größe vor (z. B. relative h-64); maintainAspectRatio: false in den Optionen. -->
<div class={className}>
  <canvas bind:this={canvas} aria-label="Diagramm"></canvas>
</div>
