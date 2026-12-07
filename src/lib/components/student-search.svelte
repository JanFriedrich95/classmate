<script lang="ts">
  import { Input } from "$lib/components/ui/input/index.js";
  import { cn } from "$lib/utils.js";
  import { formatStudentName, type NameDisplayMode, type StudentName } from "$lib/utils/student-name.js";

  /**
   * Erfassungs-Suchfeld („Pipeline“) über dem Punkteraster / Notenraster.
   *
   * Substring-Match case-insensitiv über Vor- UND Nachname (auch gemischt, z. B. „fri“
   * matcht „Jan Friedrich“ und „Anna Fries“). Die Trefferliste (max. 8) behält die
   * übergebene Reihenfolge bei — die Seite liefert die Schüler bereits im aktiven
   * Namensmodus mit deutscher Collation sortiert. Enter wählt den ersten (bzw. den
   * hervorgehobenen) Treffer, Pfeiltasten/Ziffern (1-8) wählen in der Liste, Escape
   * schließt die Liste. Kein Treffer -> dezenter Hinweis, Fokus bleibt im Feld.
   *
   * Nach der Auswahl übergibt das Feld per onSelect an die Seite, leert sich und schließt
   * die Liste; wohin der Fokus danach springt (erste leere Zelle der Zeile bzw. Verbleib
   * im Feld bei gesperrten Zeilen mit Badge), entscheidet die Seite. Der Hotkey „/“ zum
   * Fokussieren liegt ebenfalls bei der Seite (globaler Keydown-Handler).
   */

  export interface SearchableStudent extends StudentName {
    student_id: number;
  }

  let {
    students,
    nameMode,
    onSelect,
    notice = $bindable<string | null>(null),
    placeholder = "Schüler suchen…",
  }: {
    students: SearchableStudent[];
    nameMode: NameDisplayMode;
    onSelect: (studentId: number) => void;
    /** Externer Hinweis im Suchfeld-Kontext, z. B. „gesperrt“ bei gesperrten Zeilen. */
    notice?: string | null;
    placeholder?: string;
  } = $props();

  const MAX_MATCHES = 8;

  let query = $state("");
  let open = $state(false);
  let highlight = $state(0);
  let inputRef = $state<HTMLInputElement | null>(null);

  /** Case-insensitiver Substring-Match über Vorname, Nachname und beide Kombinationen. */
  function matchesFor(q: string): SearchableStudent[] {
    const needle = q.trim().toLowerCase();
    if (needle === "") return [];
    return students.filter((s) => {
      const first = s.first_name.toLowerCase();
      const last = s.last_name.toLowerCase();
      return (
        first.includes(needle) ||
        last.includes(needle) ||
        `${first} ${last}`.includes(needle) ||
        `${last} ${first}`.includes(needle)
      );
    });
  }

  const matches = $derived(open ? matchesFor(query).slice(0, MAX_MATCHES) : []);
  const noMatch = $derived(open && query.trim() !== "" && matches.length === 0);

  function select(student: SearchableStudent) {
    onSelect(student.student_id);
    query = "";
    open = false;
    highlight = 0;
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && matches.length > 0) {
      event.preventDefault();
      highlight = (highlight + 1) % matches.length;
    } else if (event.key === "ArrowUp" && matches.length > 0) {
      event.preventDefault();
      highlight = (highlight - 1 + matches.length) % matches.length;
    } else if (event.key === "Enter") {
      event.preventDefault();
      const target = matches[highlight] ?? matches[0];
      if (target) select(target);
      // Kein Treffer: nichts auswählen, Fokus bleibt im Feld (Hinweis siehe noMatch).
    } else if (event.key === "Escape") {
      open = false;
    } else if (/^[1-8]$/.test(event.key) && matches.length > 0) {
      const index = Number(event.key) - 1;
      if (index < matches.length) {
        event.preventDefault();
        select(matches[index]);
      }
    }
  }

  /** Fokussiert das Suchfeld (Hotkey „/“ der Seite) und selektiert den Text. */
  export function focus() {
    inputRef?.focus();
    inputRef?.select();
  }

  /** Leert das Suchfeld (Rückkehr-Pipeline nach Zeilenende). */
  export function clear() {
    query = "";
    open = false;
    highlight = 0;
    notice = null;
  }
</script>

<div class="relative w-full max-w-xs">
  <Input
    bind:ref={inputRef}
    type="text"
    role="combobox"
    aria-expanded={open && (matches.length > 0 || noMatch)}
    aria-controls="student-search-listbox"
    aria-label="Schüler suchen"
    {placeholder}
    bind:value={query}
    oninput={() => {
      open = true;
      highlight = 0;
      notice = null;
    }}
    onfocus={() => {
      open = true;
    }}
    onblur={() => {
      // Kurze Verzögerung, damit ein Klick auf einen Treffer noch ankommt.
      setTimeout(() => (open = false), 120);
    }}
    onkeydown={handleKeydown}
    class="h-8 pr-8 text-sm"
  />
  <kbd
    class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 rounded border bg-muted px-1 text-[10px] font-medium text-muted-foreground"
    title="Taste / fokussiert das Suchfeld von überall auf der Seite"
  >/</kbd>
  {#if open && (matches.length > 0 || noMatch)}
    <ul
      id="student-search-listbox"
      role="listbox"
      class="absolute z-30 mt-1 max-h-64 w-full overflow-y-auto rounded-md border bg-popover p-1 shadow-md"
    >
      {#each matches as student, i (student.student_id)}
        <li role="option" aria-selected={i === highlight}>
          <button
            type="button"
            class={cn(
              "flex w-full items-center justify-between gap-2 rounded-sm px-2 py-1.5 text-left text-sm",
              i === highlight ? "bg-accent text-accent-foreground" : "",
            )}
            onmousedown={(e) => {
              e.preventDefault();
              select(student);
            }}
          >
            <span class="truncate">{formatStudentName(student, nameMode)}</span>
            {#if i < 9}
              <span class="text-[10px] text-muted-foreground tabular-nums">{i + 1}</span>
            {/if}
          </button>
        </li>
      {/each}
      {#if noMatch}
        <li class="px-2 py-1.5 text-sm text-muted-foreground select-none">Kein Schüler gefunden</li>
      {/if}
    </ul>
  {/if}
  {#if notice}
    <span
      class="mt-1 inline-flex items-center rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
    >
      {notice}
    </span>
  {/if}
</div>
