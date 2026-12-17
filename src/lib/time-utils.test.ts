/**
 * Unit-Tests für die Zeiterfassungs-Helfer (time-utils.ts).
 * Laufen mit dem Node-Built-in-Testrunner: pnpm test (node --test "src/lib/*.test.ts").
 */
import {
  addDaysIso,
  addMinutesHhmm,
  blockGeometry,
  clickToTimeWindow,
  DAY_END_HOUR,
  DAY_SPAN_MINUTES,
  DAY_START_HOUR,
  firstOfMonth,
  formatDuration,
  hhmmToMinutes,
  isValidHhmm,
  lastOfMonth,
  minutesToHhmm,
  mondayOfWeek,
  monthGridDays,
  monthOfIso,
  resizeEdgeMinutes,
  roundToQuarterHour,
  shiftMonth,
  moveTargetStart,
  windowsOverlap,
  timeWindowMinutes,
  weekDays,
} from "./time-utils.ts";

let failures = 0;

function ok(name: string, cond: boolean): void {
  if (!cond) {
    failures++;
    console.error(`FAIL: ${name}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// --- Datum ---
eq("addDaysIso über Monatsgrenze", addDaysIso("2026-01-31", 1), "2026-02-01");
eq("addDaysIso rückwärts über Jahresgrenze", addDaysIso("2026-01-01", -1), "2025-12-31");
eq("mondayOfWeek eines Montags", mondayOfWeek("2026-03-02"), "2026-03-02");
eq("mondayOfWeek eines Sonntags", mondayOfWeek("2026-03-08"), "2026-03-02");
eq("mondayOfWeek eines Mittwochs", mondayOfWeek("2026-03-04"), "2026-03-02");
eq("weekDays Länge", weekDays("2026-03-04").length, 7);
eq("weekDays startet Montag", weekDays("2026-03-04")[0], "2026-03-02");
eq("weekDays endet Sonntag", weekDays("2026-03-04")[6], "2026-03-08");
eq("firstOfMonth", firstOfMonth("2026-02"), "2026-02-01");
eq("lastOfMonth Februar (kein Schaltjahr)", lastOfMonth("2026-02"), "2026-02-28");
eq("lastOfMonth Februar (Schaltjahr)", lastOfMonth("2028-02"), "2028-02-29");
eq("lastOfMonth April", lastOfMonth("2026-04"), "2026-04-30");
eq("monthOfIso", monthOfIso("2026-11-30"), "2026-11");
eq("shiftMonth +1", shiftMonth("2026-12", 1), "2027-01");
eq("shiftMonth -1 über Jahresgrenze", shiftMonth("2026-01", -1), "2025-12");
eq("monthGridDays Länge", monthGridDays("2026-03").length, 42);
ok("monthGridDays startet Montag", mondayOfWeek(monthGridDays("2026-03")[0]) === monthGridDays("2026-03")[0]);
ok("monthGridDays enthält den 1.", monthGridDays("2026-03").includes("2026-03-01"));
ok("monthGridDays enthält den letzten", monthGridDays("2026-03").includes("2026-03-31"));

// --- Uhrzeit ---
ok("isValidHhmm 00:00", isValidHhmm("00:00"));
ok("isValidHhmm 23:59", isValidHhmm("23:59"));
ok("!isValidHhmm 24:00", !isValidHhmm("24:00"));
ok("!isValidHhmm 12:60", !isValidHhmm("12:60"));
ok("!isValidHhmm 7:30 (fehlende führende Null)", !isValidHhmm("7:30"));
eq("hhmmToMinutes 08:30", hhmmToMinutes("08:30"), 510);
eq("minutesToHhmm 510", minutesToHhmm(510), "08:30");
eq("timeWindowMinutes normal", timeWindowMinutes("08:00", "09:30"), 90);
eq("timeWindowMinutes Mitternacht +24h", timeWindowMinutes("22:00", "02:00"), 240);
eq("timeWindowMinutes gleich", timeWindowMinutes("08:00", "08:00"), 0);
eq("roundToQuarterHour 7 -> 0", roundToQuarterHour(7), 0);
eq("roundToQuarterHour 8 -> 15", roundToQuarterHour(8), 15);
eq("roundToQuarterHour 52 -> 45", roundToQuarterHour(52), 45);
eq("roundToQuarterHour 53 -> 60", roundToQuarterHour(53), 60);

// --- Formatierung ---
eq("formatDuration 45", formatDuration(45), "45 Min");
eq("formatDuration 60", formatDuration(60), "1 h");
eq("formatDuration 90", formatDuration(90), "1:30 h");
eq("formatDuration 1440", formatDuration(1440), "24 h");

// --- Grid-Geometrie ---
eq("DAY_SPAN_MINUTES", DAY_SPAN_MINUTES, (DAY_END_HOUR - DAY_START_HOUR) * 60);
const geo = blockGeometry("08:00", "09:30");
eq("blockGeometry top 08:00", geo.top, ((60 / DAY_SPAN_MINUTES) * 100));
eq("blockGeometry height 90 Min", geo.height, (90 / DAY_SPAN_MINUTES) * 100);
const geoNight = blockGeometry("18:00", "20:00");
eq("blockGeometry top 18:00", geoNight.top, (11 * 60 / DAY_SPAN_MINUTES) * 100);
eq("blockGeometry height über 19:00 hinaus", geoNight.height, (120 / DAY_SPAN_MINUTES) * 100);

// --- Klickposition ---
const colH = DAY_SPAN_MINUTES; // 1 px = 1 Minute für einfache Rechnung
const win = clickToTimeWindow(90, colH); // 90 Min nach 07:00 = 08:30
eq("clickToTimeWindow Mitte", win.start, "08:30");
eq("clickToTimeWindow Ende +60", win.end, "09:30");
const winRounded = clickToTimeWindow(97, colH); // 97 Min -> 08:37 -> gerundet 08:30
eq("clickToTimeWindow rundet auf 15 Min (ab)", winRounded.start, "08:30");
const winRoundedUp = clickToTimeWindow(98, colH); // 98 Min -> 08:38 -> gerundet 08:45
eq("clickToTimeWindow rundet auf 15 Min (auf)", winRoundedUp.start, "08:45");
const winTop = clickToTimeWindow(-50, colH);
eq("clickToTimeWindow klemmt oben", winTop.start, "07:00");
const winBottom = clickToTimeWindow(99999, colH);
eq("clickToTimeWindow klemmt unten (Start max 18:00)", winBottom.start, "18:00");
eq("clickToTimeWindow klemmt unten (Ende 19:00)", winBottom.end, "19:00");

// --- Drag-Geometrie ---
// Move: 08:10 (490 Min) mit Dauer 60 -> Snap 08:15 (495)
eq("moveTargetStart snap auf 15 Min", moveTargetStart(490, 60), 495);
// Move: 08:07 (487) -> Snap 08:00 (480)
eq("moveTargetStart snap ab", moveTargetStart(487, 60), 480);
// Move: clamp oben an 07:00 (420)
eq("moveTargetStart klemmt oben", moveTargetStart(100, 60), 420);
// Move: Dauer 60 -> spätester Start 18:00 (1080); 19:30 (1170) klemmt auf 1080
eq("moveTargetStart klemmt unten", moveTargetStart(1170, 60), 1080);
// Move: Snap darf nicht über den unteren Rand hinaus (Dauer 90 -> max 17:30 = 1050)
eq("moveTargetStart snap bleibt im Rahmen", moveTargetStart(1055, 90), 1050);
// Resize oben: Pointer 09:50 (590) gegen fixiertes Ende 11:00 (660) -> 09:45 (585)
eq("resizeEdgeMinutes top snap", resizeEdgeMinutes(590, 660, "top"), 585);
// Resize oben: Mindestdauer 15 Min -> nie über 10:45 (645) hinaus (Pointer 10:59 -> Snap 11:00 -> geklemmt)
eq("resizeEdgeMinutes top min 15 Min", resizeEdgeMinutes(659, 660, "top"), 645);
// Resize unten: Pointer 12:10 (730) ab Start 10:00 (600) -> 12:15 (735)
eq("resizeEdgeMinutes bottom snap", resizeEdgeMinutes(730, 600, "bottom"), 735);
// Resize unten: Mindestdauer 15 Min -> nie unter 10:15 (615)
eq("resizeEdgeMinutes bottom min 15 Min", resizeEdgeMinutes(100, 600, "bottom"), 615);
// Resize unten: klemmt an 19:00 (1140)
eq("resizeEdgeMinutes bottom klemmt unten", resizeEdgeMinutes(1300, 600, "bottom"), 1140);
// Resize oben: klemmt an 07:00 (420)
eq("resizeEdgeMinutes top klemmt oben", resizeEdgeMinutes(100, 600, "top"), 420);
// Überlappung: [8,9) vs [8:30,10) -> true; [8,9) vs [9,10) -> false (berühren ok)
eq("windowsOverlap true", windowsOverlap(480, 540, 510, 600), true);
eq("windowsOverlap false (Berührung)", windowsOverlap(480, 540, 540, 600), false);
eq("windowsOverlap false (davor)", windowsOverlap(480, 540, 420, 480), false);

// addMinutesHhmm: Endzeit = Start + Dauer (mod 24 h)
eq("addMinutesHhmm normal", addMinutesHhmm("10:00", 90), "11:30");
eq("addMinutesHhmm Mitternachtüberschreitung", addMinutesHhmm("23:30", 60), "00:30");
eq("addMinutesHhmm Mitternacht genau", addMinutesHhmm("23:00", 60), "00:00");
eq("addMinutesHhmm Fenster konsistent zur Dauer", timeWindowMinutes("23:30", addMinutesHhmm("23:30", 60)), 60);
eq("addMinutesHhmm Fenster konsistent (grosses Fenster)", timeWindowMinutes("22:00", addMinutesHhmm("22:00", 300)), 300);
eq("addMinutesHhmm null Minuten", addMinutesHhmm("08:15", 0), "08:15");

if (failures > 0) {
  throw new Error(`time-utils: ${failures} Check(s) fehlgeschlagen`);
}
console.log("time-utils.test.ts: alle Checks ok");
