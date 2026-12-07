/**
 * Unit-Tests für die Schüler-Sortierung und Namensformatierung
 * (sortStudents.ts / student-name.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts" "src/lib/utils/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import { compareStudents, sortStudents } from "./sortStudents.ts";
import { formatStudentName } from "./student-name.ts";

let failures = 0;

function eq<T>(name: string, actual: T, expected: T): void {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a !== e) {
    failures++;
    console.error(`FAIL: ${name} — expected ${e}, got ${a}`);
  }
}

const students = [
  { first_name: "Anna", last_name: "Berg" },
  { first_name: "Ömer", last_name: "Özdemir" },
  { first_name: "Bernd", last_name: "Zimmer" },
  { first_name: "Anna", last_name: "Auer" },
];

// --- Formatierung ---
eq("firstLast", formatStudentName(students[0], "firstLast"), "Anna Berg");
eq("lastFirst", formatStudentName(students[0], "lastFirst"), "Berg, Anna");

// --- Sortierung lastFirst: Nachname, dann Vorname (deutsche Collation) ---
// Özdemir wird wie „Oezdemir" einsortiert: vor Zimmer, nach Berg/Auer —
// eine binäre Codepoint-Sortierung würde Özdemir hinter Zimmer stellen.
eq(
  "lastFirst sortiert Nachname/Vorname, Ö wie O",
  sortStudents(students, "lastFirst").map((s) => `${s.last_name}, ${s.first_name}`),
  ["Auer, Anna", "Berg, Anna", "Özdemir, Ömer", "Zimmer, Bernd"],
);

// --- Sortierung firstLast: Vorname, dann Nachname ---
eq(
  "firstLast sortiert Vorname/Nachname",
  sortStudents(students, "firstLast").map((s) => `${s.first_name} ${s.last_name}`),
  ["Anna Auer", "Anna Berg", "Bernd Zimmer", "Ömer Özdemir"],
);

// --- Default-Modus ist lastFirst (bisheriges Verhalten) ---
eq(
  "Default-Modus = lastFirst",
  sortStudents(students).map((s) => s.last_name),
  sortStudents(students, "lastFirst").map((s) => s.last_name),
);

// --- Original-Array bleibt unverändert ---
eq("Original bleibt unverändert", students[0].last_name, "Berg");

// --- Vergleicher ist antisymmetrisch ---
eq(
  "compareStudents antisymmetrisch",
  Math.sign(compareStudents(students[0], students[2], "lastFirst")),
  -Math.sign(compareStudents(students[2], students[0], "lastFirst")),
);

if (failures > 0) {
  throw new Error(`sortStudents: ${failures} Check(s) fehlgeschlagen`);
}
