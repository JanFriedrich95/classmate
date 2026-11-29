# ClassMate

ClassMate ist eine Desktop-App zur **Notenverwaltung für Lehrkräfte**. Alle Daten liegen lokal in einer SQLite-Datenbank — kein Cloud-Konto, keine Datenweitergabe an Dritte.

## Funktionen

- **Dashboard** — Kennzahlen auf einen Blick: Anzahl Klassen/Schüler, kommende Klassenarbeiten, zuletzt eingetragene Noten, unvollständige Erfassungen sowie Klassen- und Fachschnitte.
- **Klassenverwaltung** — Klassen anlegen, bearbeiten, löschen und archivieren; Jahrgang hochstufen („promote"); Fächer pro Klasse zuordnen.
- **Schülerverwaltung** — Schüler:innen pro Klasse einzeln oder per Bulk-Import anlegen, bearbeiten und löschen.
- **Klassenarbeiten & Prüfungen** — Leistungen mit Datum, Fach, Aufgaben und Maximalpunkten erfassen; erreichte Punkte pro Schüler:in eintragen (Score-Ansicht).
- **Score-Seiten (Schüler & Klasse)** — Gesamtübersicht mit voraussichtlichen Endnoten je Fach, Notenmatrix bzw. Leistungs-/Einzelnoten-Detail, optional mit Kommentaren.
- **PDF-Export der Score-Seiten** — Button „PDF exportieren“ auf beiden Score-Seiten (siehe „PDF-Export / Druck“ unten).
- **Einzelnoten mit Gewichtung** — Jede Note trägt ein frei wählbares Gewicht. Der Fachschnitt ist der gewichtete Mittelwert `Σ(Notenwert × Gewichtung) / Σ(Gewichtung)`; die prozentuale Wirkung einer Note ergibt sich aus `Gewichtung / Gesamtgewicht`.
- **Notenschemata** — Eigene Schemata mit Schwellenwerten, in zwei Richtungen: `grade` (Noten 1–6, kleiner = besser) und `points` (Notenpunkte 15–0 nach KMK, größer = besser). Prozentwerte werden über die Schwellentabelle in Notenwerte umgerechnet.
- **Anpassung** — Startansicht und Akzentfarbe (Frontend-Einstellungen), persistent gespeicherte Fenstergeometrie.
- **Persistenz** — SQLite-Datei (`classmate.db`) im App-Data-Verzeichnis des Betriebssystems, mit versionierten Datenbank-Migrationen.
- **Backup, Export & Danger Zone** (Config-Bereich „Daten“) — konsistente Datenbank-Backups über die SQLite-Backup-API erstellen und wiederherstellen (Restore inkl. automatischem Sicherheits-Backup im App-Data-Dir und automatischem Nachziehen fehlender Migrationen älterer Backups), CSV-Export aller Tabellen (UTF-8 mit BOM, `;`-Trennzeichen für deutsches Excel) sowie kontrolliertes Löschen: gezielt je Klasse/Fach/Notenschema (mit Kaskade, typisierter Bestätigung und automatischem Backup) oder kompletter Reset der Datenbank.

## Tech-Stack

- **Tauri v2** — Rust-Backend, native Desktop-App (Linux/Windows)
- **SvelteKit 2 + Svelte 5 (Runes) + TypeScript** — Frontend als SPA (adapter-static), Vite als Build-Tool
- **Tailwind CSS 4** mit shadcn-svelte / bits-ui Komponenten
- **SQLite** über `rusqlite` (bundled) und `rusqlite_migration`
- **pnpm** — Version wird über das `packageManager`-Feld in `package.json` festgelegt (corepack)

## Voraussetzungen

- Node.js 22 und pnpm (über corepack, Version siehe `package.json`)
- Rust (stable)
- Unter Linux zusätzlich: `libwebkit2gtk-4.1-dev`, `libappindicator3-dev`, `librsvg2-dev`, `patchelf`

## Entwicklung

```bash
pnpm install          # Abhängigkeiten installieren
pnpm tauri dev        # Dev-App starten (Frontend auf Port 1420)
pnpm check            # Frontend-Type-Check (svelte-check)
```

Rust-Code prüfen:

```bash
cd src-tauri
cargo check
cargo clippy
```

## PDF-Export / Druck der Score-Seiten

Beide Score-Seiten (Schüler-Score, Klassen-Score) haben einen Button **„PDF exportieren“**. Das UI wählt zur Laufzeit automatisch den verfügbaren Pfad:

- **Windows (WebView2/Chromium):** `window.print()` öffnet den Druckdialog des WebView inklusive „Als PDF speichern“ (Plan A: Print-CSS in `src/app.css` — Sidebar/App-Chrome ausgeblendet, A4 über `@page`, fixe Kopf-/Fußzeile mit Schüler- bzw. Klassennamen auf jeder Seite, Tabellenkopf wiederholt sich je Seite, Zeilen brechen nicht um; die dezenten Notenfarben bleiben dank `print-color-adjust: exact` im Farbdruck erhalten und sind in Graustufen als helle Fläche mit dunklem Text lesbar). Der Kommentar-Toggle geht so in den Druck ein, wie die Ansicht gerade steht.
- **Linux (WebKitGTK via Wry):** `window.print()` ist dort ein **No-Op** — WebKitGTK koppelt den JS-Aufruf nicht an eine Druckoperation (host-seitig ginge nur `webkit_web_view_print()`/`WebKitPrintOperation`, siehe wry-PR #1317 und tauri#3066). Daher Plan B: Rust-Command `export_score_html(target_path, variant, id, …)` schreibt eine eigenständige HTML-Datei (Inline-CSS, UTF-8, keine externen Abhängigkeiten, Print-Look inkl. Farbskala) aus denselben read-only Daten wie die Score-Seiten (`class_score_overview` / `student_score_overview`); das Frontend speichert sie per Datei-Dialog (Default-Name mit Zeitstempel, z. B. `score-11a-2026-11-29.html`) und öffnet sie über `tauri-plugin-opener` im Standard-Browser — dort druckt der Nutzer als PDF. macOS (WKWebView, `window.print()` funktioniert laut wry-PR #236) ist kein Ziel-OS und landet kontrolliert bei Plan B.

Die Erkennung läuft über `window.chrome.webview` (existiert nur in WebView2) in `src/lib/score-export.ts`. Es werden bewusst **keine** PDF-Rust-Dependencies (printpdf/wkhtmltopdf o. ä.) eingeführt.

## Build & CI

- Lokaler Build: `pnpm tauri build`
- **GitHub Actions** (`.github/workflows/build.yml`): Automatischer Build bei Push auf `main`, bei Tags `v*` und manuell über `workflow_dispatch`. Matrix: `ubuntu-22.04` und `windows-latest`, mit pnpm-/Cargo-Cache und `tauri-apps/tauri-action` für die Build-Artefakte.

## AI Disclaimer

Dieses Tool wurde **mit Unterstützung von KI entwickelt** (Mistral Vibe, ein Coding-Agent von Mistral AI). Design, Code und Doku entstanden in Zusammenarbeit mit dem Autor, der den generierten Code geprüft und freigegeben hat. Trotz sorgfältiger Prüfung wird keine Gewähr für Korrektheit, Vollständigkeit und Fehlerfreiheit übernommen — insbesondere nicht für die Notenberechnung; bitte Ergebnisse vor der Verwendung im schulischen Kontext selbst verifizieren.

## Lizenz

[MIT](LICENSE)
