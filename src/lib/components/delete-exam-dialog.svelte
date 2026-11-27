<script lang="ts">
  import { deleteExam, errorMessage, type Exam } from "$lib/ipc";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";

  let {
    exam = $bindable(null),
    label,
    gradeCount,
    taskPointCount = null,
    onDeleted,
  }: {
    /** Die zu löschende Leistung; null = Dialog geschlossen (bindable). */
    exam: Exam | null;
    /** Anzeige-Label der Leistung (z. B. „10.01.2024 — Klausur — Thema“). */
    label: string;
    /** Anzahl der betroffenen Noten aus den bereits geladenen Daten; null = unbekannt/wird geladen. */
    gradeCount: number | null;
    /** Anzahl der betroffenen Aufgabenpunkte, falls aus den vorhandenen Daten bekannt. */
    taskPointCount?: number | null;
    /** Callback nach erfolgreichem Löschen (z. B. Navigation oder Reload der Liste). */
    onDeleted: () => void;
  } = $props();

  let error = $state<string | null>(null);
  let deleting = $state(false);

  function handleOpenChange(open: boolean) {
    if (!open && !deleting) {
      exam = null;
      error = null;
    }
  }

  async function handleDelete() {
    const target = exam;
    if (!target || deleting) return;
    deleting = true;
    error = null;
    try {
      await deleteExam(target.id);
      exam = null;
      onDeleted();
    } catch (e) {
      // Dialog bleibt offen, damit der Fehler sichtbar ist und erneut versucht werden kann.
      error = errorMessage(e);
    } finally {
      deleting = false;
    }
  }
</script>

<AlertDialog.Root open={exam !== null} onOpenChange={handleOpenChange}>
  <AlertDialog.Content>
    <AlertDialog.Header>
      <AlertDialog.Title>Leistung löschen?</AlertDialog.Title>
      <AlertDialog.Description>
        {#if exam}
          Mit der Leistung „{label}“ werden alle zugehörigen Noten ({gradeCount ?? "…"})
          {#if taskPointCount !== null}und {taskPointCount} Aufgabenpunkte{/if}
          unwiderruflich gelöscht. Dieser Vorgang kann nicht rückgängig gemacht werden.
        {/if}
      </AlertDialog.Description>
    </AlertDialog.Header>
    {#if error}
      <p role="alert" class="text-xs text-destructive">{error}</p>
    {/if}
    <AlertDialog.Footer>
      <AlertDialog.Cancel disabled={deleting}>Abbrechen</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        disabled={deleting}
        onclick={(event) => {
          // Schließen verhindern, bis das Löschen entschieden ist (bei Fehler bleibt der Dialog offen).
          event.preventDefault();
          void handleDelete();
        }}
      >
        {deleting ? "Löschen…" : "Löschen"}
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
