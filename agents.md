# AGENTS.md — ClassMate

## Stack (verifiziert)
- Tauri v2: main.rs/lib.rs-Split, Capabilities in src-tauri/capabilities/
- SvelteKit 2, adapter-static (SPA, fallback index.html), TypeScript
- Svelte 5: Runes ($state, $derived, $props), KEINE writable()-Stores
- pnpm; Frontend läuft auf Port 1420
- Tailwind CSS v4 + shadcn-svelte; Inter via @fontsource (kein CDN, offline-fähig); Light/Dark-Mode

## Kommandos
- Dev: `pnpm tauri dev`
- Frontend Type-Check: `pnpm check`
- Rust: `cargo check` && `cargo clippy` in src-tauri/

## Git-Hygiene (verbindlich)
- Nach jeder abgeschlossenen Aufgabe sofort committen, nicht auf später vertagen. Uncommittete Änderungen sind bei destruktiven Git-Operationen (filter-repo, reset --hard, Checkout) verloren.
- Vor jeder destruktiven Git-Operation: Working Tree muss sauber sein. Ist er es nicht, Stash anlegen und im Abschlussbericht nennen, oder nachfragen.
- Commits nur mit der noreply-Adresse (git config user.email bereits gesetzt; bei neuen Umgebungen prüfen).
- Keine Datenbank- oder Export-Dateien committen (*.db, *.sqlite, *backup*, PDFs aus App-Exporten); die .gitignore deckt die Muster ab, aber der Agent prüft vor dem git add, was er stage.
- Force-Push nur nach expliziter Freigabe des Nutzers.

## Konventionen
- Tauri-Commands in src-tauri/src/commands/ (mod.rs), registriert in lib.rs invoke_handler
- Frontend ruft invoke() nur über zentrales Modul src/lib/ipc.ts mit TypeScript-Typen auf
- Neue Berechtigungen immer in Tauri-v2-Syntax (capabilities/), v1-Dokumentation ist obsolet
- Framework-Behauptungen im Zweifel gegen tauri.app bzw. svelte.dev/docs prüfen, nicht aus Vorwissen
- Konsistenzregel: Jede Änderung an Aufgaben, Punkten, einer Leistung oder deren Notenschema muss den Recompute der betroffenen grades-Zeilen in derselben Transaktion nach sich ziehen.
- Schema-Änderungen ausschließlich über nummerierte Migrationen (src-tauri/migrations/); keine Ad-hoc-ALTERs am Laufzeit-Schema. Migrationen sind additiv/idempotent zu schreiben, nie bestehende Migrationen nachträglich ändern.

## Design-Konventionen ( Sessions seit der Design-Session)
- Stilvorbild Jira/Confluence/Solidtime: neutrale Grauflächen, genau eine Akzentfarbe (Indigo), kompakte Dichte, klare Borders statt Schatten
- UI-Bausteine aus shadcn-svelte verwenden, keine handgebauten Modal/Dialog/Button-Duplikate daneben
- Präsentations-Änderungen berühren ipc.ts und Command-Logik nicht

## Release-Prozess (Agent-Teil)
- Version steht an vier Stellen synchron: `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (Root-`version`) und der `[[package]]`-Eintrag mit `name = "classmate"` in `src-tauri/Cargo.lock`; alle vier zusammen ändern. `pnpm-lock.yaml` enthält keine eigene Projektversion.
- Releases entstehen ausschließlich über GitHub Actions bei Tag-Push (v*); Signing-Geheimnisse liegen als Repository-Secrets, niemals in Dateien, die ins Repo gelangen könnten.
- Release-Assets nach Workflow-Lauf prüfen: latest.json (beide Plattformen, Signaturen), AppImage/NSIS je mit .sig.
- Updater-Regeln: kein automatischer Check beim Start, keine Hintergrund-Checks; vor jedem Update zwingend create_backup, Backup-Pfad im Bestätigungsdialog zeigen.

## Qualitäts-Gate pro Aufgabe
pnpm check und cargo check müssen fehlerfrei durchlaufen, bevor die Aufgabe als abgeschlossen gilt.