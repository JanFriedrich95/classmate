/**
 * Unit-Tests für den Bulk-Parser der Aufgabenliste (exam-task-list.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import { parseExamTaskList, type ParsedExamTask } from "./exam-task-list.ts";

let failures = 0;

function check(name: string, condition: boolean, detail = ""): void {
  if (!condition) {
    failures++;
    console.error(`FAIL: ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function eqTask(name: string, actual: ParsedExamTask, expected: ParsedExamTask): void {
  const ok =
    actual.title === expected.title &&
    actual.line === expected.line &&
    actual.valid === expected.valid &&
    (expected.valid
      ? Number.isFinite(actual.maxPoints) && Math.abs(actual.maxPoints - expected.maxPoints) < 1e-9
      : Number.isNaN(actual.maxPoints));
  check(
    name,
    ok,
    `expected ${JSON.stringify(expected)}, got ${JSON.stringify({
      title: actual.title,
      maxPoints: actual.maxPoints,
      line: actual.line,
      valid: actual.valid,
    })}`,
  );
}

function parseOne(text: string): ParsedExamTask {
  const parsed = parseExamTaskList(text);
  check(`${JSON.stringify(text)} -> genau ein Eintrag`, parsed.length === 1, `got ${parsed.length}`);
  return parsed[0];
}

// --- Gültige Zeilen: Split am letzten Whitespace (kein Tab) ---
eqTask("Aufgabe 1 5", parseOne("Aufgabe 1 5"), {
  title: "Aufgabe 1",
  maxPoints: 5,
  line: "Aufgabe 1 5",
  valid: true,
});
// Kollisionsfall: Titel endet auf einer Zahl — trotzdem letzter Whitespace als Trenner.
eqTask("Aufgabe 3 10", parseOne("Aufgabe 3 10"), {
  title: "Aufgabe 3",
  maxPoints: 10,
  line: "Aufgabe 3 10",
  valid: true,
});
eqTask("1a Text 4", parseOne("1a Text 4"), {
  title: "1a Text",
  maxPoints: 4,
  line: "1a Text 4",
  valid: true,
});

// --- Zeile nur mit Zahl -> Aufgabe ohne Titel ---
eqTask("12,5 (deutsches Komma, ohne Titel)", parseOne("12,5"), {
  title: null,
  maxPoints: 12.5,
  line: "12,5",
  valid: true,
});

// --- Tab-Split: Tab gewinnt, Split am LETZTEN Tab ---
eqTask("Textaufgabe<TAB>7", parseOne("Textaufgabe\t7"), {
  title: "Textaufgabe",
  maxPoints: 7,
  line: "Textaufgabe\t7",
  valid: true,
});
eqTask("Aufgabe 3.<TAB>10", parseOne("Aufgabe 3.\t10"), {
  title: "Aufgabe 3.",
  maxPoints: 10,
  line: "Aufgabe 3.\t10",
  valid: true,
});
eqTask("A 3<TAB>8 — Tab gewinnt vor Whitespace", parseOne("A 3\t8"), {
  title: "A 3",
  maxPoints: 8,
  line: "A 3\t8",
  valid: true,
});

// --- Ungültige Zeilen: valid=false, maxPoints NaN ---
for (const bad of ["Aufgabe", "Aufgabe 0", "Aufgabe -3", "Aufgabe abc"]) {
  const parsed = parseOne(bad);
  check(`${JSON.stringify(bad)} -> ungültig`, !parsed.valid && Number.isNaN(parsed.maxPoints));
  check(`${JSON.stringify(bad)} -> Originalzeile erhalten`, parsed.line === bad);
}

// --- Leerzeilen und Whitespace-Zeilen werden ignoriert ---
check(
  "Leerzeilen werden ignoriert",
  parseExamTaskList("Aufgabe 1 5\n\n   \n\t\nAufgabe 2 10\n").length === 2,
);
check("leerer Text -> keine Einträge", parseExamTaskList("").length === 0);
check("nur Leerzeilen -> keine Einträge", parseExamTaskList("\n  \n\t\n").length === 0);

// --- Mehrzeilig: Reihenfolge bleibt erhalten ---
const multi = parseExamTaskList("Aufgabe 1 5\n12,5\nAufgabe abc\nTextaufgabe\t7");
check("Mehrzeilig: 4 Einträge", multi.length === 4);
eqTask("Mehrzeilig Eintrag 1", multi[0], {
  title: "Aufgabe 1",
  maxPoints: 5,
  line: "Aufgabe 1 5",
  valid: true,
});
eqTask("Mehrzeilig Eintrag 2", multi[1], {
  title: null,
  maxPoints: 12.5,
  line: "12,5",
  valid: true,
});
check("Mehrzeilig Eintrag 3 ungültig", !multi[2].valid);
eqTask("Mehrzeilig Eintrag 4", multi[3], {
  title: "Textaufgabe",
  maxPoints: 7,
  line: "Textaufgabe\t7",
  valid: true,
});

// --- Zeilen werden getrimmt ---
eqTask("umgebende Leerzeichen werden getrimmt", parseOne("  Aufgabe 1   5  "), {
  title: "Aufgabe 1",
  maxPoints: 5,
  line: "Aufgabe 1   5",
  valid: true,
});

if (failures > 0) {
  throw new Error(`exam-task-list: ${failures} Check(s) fehlgeschlagen`);
}
console.log("exam-task-list.test.ts: alle Checks ok");
