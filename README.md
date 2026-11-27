# ClassMate

ClassMate ist eine Desktop-App zur **Notenverwaltung für Lehrkräfte**. Alle Daten liegen lokal in einer SQLite-Datenbank — kein Cloud-Konto, keine Datenweitergabe an Dritte.

## Funktionen

- **Dashboard** — Kennzahlen auf einen Blick: Anzahl Klassen/Schüler, kommende Klassenarbeiten, zuletzt eingetragene Noten, unvollständige Erfassungen sowie Klassen- und Fachschnitte.
- **Klassenverwaltung** — Klassen anlegen, bearbeiten, löschen und archivieren; Jahrgang hochstufen („promote"); Fächer pro Klasse zuordnen.
- **Schülerverwaltung** — Schüler:innen pro Klasse einzeln oder per Bulk-Import anlegen, bearbeiten und löschen.
- **Klassenarbeiten & Prüfungen** — Leistungen mit Datum, Fach, Aufgaben und Maximalpunkten erfassen; erreichte Punkte pro Schüler:in eintragen (Score-Ansicht).
- **Einzelnoten mit Gewichtung** — Jede Note trägt ein frei wählbares Gewicht. Der Fachschnitt ist der gewichtete Mittelwert `Σ(Notenwert × Gewichtung) / Σ(Gewichtung)`; die prozentuale Wirkung einer Note ergibt sich aus `Gewichtung / Gesamtgewicht`.
- **Notenschemata** — Eigene Schemata mit Schwellenwerten, in zwei Richtungen: `grade` (Noten 1–6, kleiner = besser) und `points` (Notenpunkte 15–0 nach KMK, größer = besser). Prozentwerte werden über die Schwellentabelle in Notenwerte umgerechnet.
- **Anpassung** — Startansicht und Akzentfarbe (Frontend-Einstellungen), persistent gespeicherte Fenstergeometrie.
- **Persistenz** — SQLite-Datei (`classmate.db`) im App-Data-Verzeichnis des Betriebssystems, mit versionierten Datenbank-Migrationen.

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

## Build & CI

- Lokaler Build: `pnpm tauri build`
- **GitHub Actions** (`.github/workflows/build.yml`): Automatischer Build bei Push auf `main`, bei Tags `v*` und manuell über `workflow_dispatch`. Matrix: `ubuntu-22.04` und `windows-latest`, mit pnpm-/Cargo-Cache und `tauri-apps/tauri-action` für die Build-Artefakte.

## AI Disclaimer

Dieses Tool wurde **mit Unterstützung von KI entwickelt** (Mistral Vibe, ein Coding-Agent von Mistral AI). Design, Code und Doku entstanden in Zusammenarbeit mit dem Autor, der den generierten Code geprüft und freigegeben hat. Trotz sorgfältiger Prüfung wird keine Gewähr für Korrektheit, Vollständigkeit und Fehlerfreiheit übernommen — insbesondere nicht für die Notenberechnung; bitte Ergebnisse vor der Verwendung im schulischen Kontext selbst verifizieren.

## Lizenz

[MIT](LICENSE)
