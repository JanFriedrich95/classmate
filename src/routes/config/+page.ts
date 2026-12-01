import { redirect } from "@sveltejs/kit";
import { START_VIEW_ROUTES } from "$lib/app-settings.svelte.js";

// /config ist reiner Layout-Container (eigenes +layout.svelte mit Unternavigation):
// ein direkter Aufruf leitet auf den ersten Untereintrag weiter — dasselbe Ziel,
// das die Startansicht „config" ansteuert.
export function load() {
  throw redirect(308, START_VIEW_ROUTES.config);
}
