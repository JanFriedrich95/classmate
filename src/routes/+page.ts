import { redirect } from "@sveltejs/kit";
import { browser } from "$app/environment";
import { appSettings, START_VIEW_ROUTES } from "$lib/app-settings.svelte.js";

// Clientseitige Weiterleitung (SPA): / -> konfigurierte Startansicht (Default /dashboard).
export function load() {
  const target = browser ? START_VIEW_ROUTES[appSettings.startView] : "/dashboard";
  throw redirect(308, target);
}
