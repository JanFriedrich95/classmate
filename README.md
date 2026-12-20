# ClassMate

ClassMate ist eine Desktop-App zur **Notenverwaltung für Lehrkräfte**. Alle Daten liegen lokal in einer SQLite-Datenbank — kein Cloud-Konto, keine Datenweitergabe an Dritte.

## Funktionen

- **Dashboard** — Kennzahlen auf einen Blick: Anzahl Klassen/Schüler, kommende Klassenarbeiten, zuletzt eingetragene Noten, unvollständige Erfassungen sowie Klassen- und Fachschnitte.
- **Klassenverwaltung** — Klassen anlegen, bearbeiten, löschen, archivieren und duplizieren (optional mit Leistungskopie und Archivierung der Quelle); Fächer pro Klasse zuordnen.
- **Schülerverwaltung** — Schüler:innen pro Klasse einzeln oder per Bulk-Import anlegen, bearbeiten und löschen.
- **Klassenarbeiten & Prüfungen** — Leistungen mit Datum, Fach, Aufgaben und Maximalpunkten erfassen; erreichte Punkte pro Schüler:in eintragen (Score-Ansicht).
- **Score-Seiten (Schüler & Klasse)** — Gesamtübersicht mit voraussichtlichen Endnoten je Fach, Notenmatrix bzw. Leistungs-/Einzelnoten-Detail, optional mit Kommentaren.
- **Notenraster mit Szenario-Ansicht** — Leistungen gezielt deaktivieren und Gewichtungen inline anpassen, um die Auswirkung auf den Schnitt zu simulieren; dazu Halbjahresfilter und gespeicherte Views pro Klasse.
- **PDF-Export der Score-Seiten** — Button „PDF exportieren“ auf beiden Score-Seiten; Rust-seitig via Typst direkt zu PDF (siehe „PDF-Export der Score-Seiten“ unten).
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
pnpm test             # Frontend-Unit-Tests (node --test)
```

Rust-Code prüfen:

```bash
cd src-tauri
cargo check
cargo clippy
cargo test
```

## PDF-Export der Score-Seiten

Beide Score-Seiten (Schüler-Score, Klassen-Score) haben einen Button **„PDF exportieren“**. Der Export läuft vollständig **Rust-seitig in-process via [Typst](https://typst.app)**: Das Frontend ruft nach einem `save()`-Dialog (Default-Name `score-<slug>-<datum>.pdf`) den Command `export_score_pdf` auf; dieser baut die Daten über dieselben read-only Impls wie die Score-Seiten auf (`class_score_overview` / `student_score_overview`), generiert eine Typst-Quelle (lokal kompiliert — keine Pakete, kein Netzwerk), kompiliert sie mit `typst::compile` und exportiert per `typst-pdf` direkt eine PDF-Datei. Danach öffnet das Frontend die Datei über `tauri-plugin-opener`. Die Ausgabe ist damit auf allen Plattformen identisch und unabhängig vom App-Theme (Dark Mode) — der bisherige `window.print()`-Pfad (Print-CSS) und der HTML-Datei-Export entfielen.

Gestaltung (am bisherigen HTML-Export orientiert): Kopf mit Klasse/Schüler, Fach mit Farbpunkt, Notenschema und Stichtag; Notenliste bzw. Notenmatrix mit Farbstufen der Noten (g0–g5, gespiegelt zu `SCORE_COLOR_LEVELS`), Aufgaben-Breakdown, Einzelnoten-Tabelle, optional Kommentare (Kommentar-Toggle der Ansicht); A4, mehrseitig mit wiederholten Tabellenkopfzeilen und Seitenzahlen, deutsche Zahlen- und Datumsformatierung. Font: Inter (TTF, via `include_bytes!` eingebettet, siehe `src-tauri/assets/fonts/`).

## Build & CI

- Lokaler Build: `pnpm tauri build` — Windows-Installer als **NSIS**-Paket (siehe `bundle.targets` in `src-tauri/tauri.conf.json`)
- **GitHub Actions** (`.github/workflows/build.yml`): Automatischer Build bei Push auf `main`, bei Tags `v*` und manuell über `workflow_dispatch`. Matrix: `ubuntu-22.04` und `windows-latest`, mit pnpm-/Cargo-Cache und `tauri-apps/tauri-action` für die Build-Artefakte.

## AI Disclaimer

Dieses Tool wurde **mit Unterstützung von KI entwickelt** (Mistral Vibe, ein Coding-Agent von Mistral AI). Design, Code und Doku entstanden in Zusammenarbeit mit dem Autor, der den generierten Code geprüft und freigegeben hat. Trotz sorgfältiger Prüfung wird keine Gewähr für Korrektheit, Vollständigkeit und Fehlerfreiheit übernommen — insbesondere nicht für die Notenberechnung; bitte Ergebnisse vor der Verwendung im schulischen Kontext selbst verifizieren.

## Lizenz

[MIT](LICENSE)

**Schriftart Inter** (Regular/Bold, `src-tauri/assets/fonts/`): © 2016 The Inter Project Authors (https://github.com/rsms/inter), lizenziert unter der [SIL Open Font License 1.1](src-tauri/assets/fonts/Inter-OFL-LICENSE.txt).
