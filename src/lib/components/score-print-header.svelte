<script lang="ts">
  /**
   * Druck-only Kopf- und Fußzeile für die Score-Seiten (auf dem Bildschirm ausgeblendet
   * via `hidden`, im Print via CSS in app.css eingeblendet). Chromium/WebKit unterstützen
   * keine @page-Margin-Boxes, aber position:fixed-Elemente wiederholen sich auf jeder
   * gedruckten Seite — damit steht auf jeder Seite der Schüler-/Klassenname.
   */
  let { text }: { text: string } = $props();
</script>

<div class="print-header hidden print:block" aria-hidden="true">{text}</div>
<div class="print-footer hidden print:block" aria-hidden="true">
  <span>ClassMate</span>
  <span>Seite <span class="print-page-num"></span> von <span class="print-pages-num"></span></span>
</div>
