# AGENTS.md — ClassMate

## Stack (verifiziert)
- Tauri v2: main.rs/lib.rs-Split, Capabilities in src-tauri/capabilities/
- SvelteKit 2, adapter-static (SPA, fallback index.html), TypeScript
- Svelte 5: Runes ($state, $derived, $props), KEINE writable()-Stores
- pnpm; Frontend läuft auf Port 1420

## Kommandos
- Dev: `pnpm tauri dev`
- Frontend Type-Check: `pnpm check`
- Rust: `cargo check` && `cargo clippy` in src-tauri/

## Konventionen
- Tauri-Commands in src-tauri/src/commands/ (mod.rs), registriert in lib.rs invoke_handler
- Frontend ruft invoke() nur über zentrales Modul src/lib/ipc.ts mit TypeScript-Typen auf
- Neue Berechtigungen immer in Tauri-v2-Syntax (capabilities/), v1-Dokumentation ist obsolet
- Framework-Behauptungen im Zweifel gegen tauri.app bzw. svelte.dev/docs prüfen, nicht aus Vorwissen
- Konsistenzregel: Jede Änderung an Aufgaben, Punkten, einer Leistung oder deren Notenschema muss den Recompute der betroffenen grades-Zeilen in derselben Transaktion nach sich ziehen.

## Qualitäts-Gate pro Aufgabe
pnpm check und cargo check müssen fehlerfrei durchlaufen, bevor die Aufgabe als abgeschlossen gilt.