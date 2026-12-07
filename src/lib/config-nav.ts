import type { Component } from "svelte";
import SlidersHorizontalIcon from "@lucide/svelte/icons/sliders-horizontal";
import DatabaseIcon from "@lucide/svelte/icons/database";
import SchoolIcon from "@lucide/svelte/icons/school";
import ScaleIcon from "@lucide/svelte/icons/scale";
import DatabaseBackupIcon from "@lucide/svelte/icons/database-backup";
import ChartColumnIcon from "@lucide/svelte/icons/chart-column";
import InfoIcon from "@lucide/svelte/icons/info";

export type ConfigNavItem = {
  href: string;
  label: string;
  icon: Component;
};

/**
 * Untereinträge der Konfiguration — genutzt von der Sidebar-Gruppe
 * (app-sidebar.svelte) und der Sub-Navigation im /config-Layout.
 * Reihenfolge = erster Eintrag ist das Redirect-Ziel von /config.
 */
export const CONFIG_NAV_ITEMS: ConfigNavItem[] = [
  { href: "/config/allgemein", label: "Allgemein", icon: SlidersHorizontalIcon },
  { href: "/config/stammdaten", label: "Stammdaten", icon: DatabaseIcon },
  { href: "/config/unterricht", label: "Unterricht", icon: SchoolIcon },
  { href: "/config/notenschemata", label: "Notenschemata", icon: ScaleIcon },
  { href: "/config/daten", label: "Daten", icon: DatabaseBackupIcon },
  { href: "/config/statistik", label: "Statistik", icon: ChartColumnIcon },
  { href: "/config/ueber", label: "Über", icon: InfoIcon },
];

/** Seitenkopf-Titel je Unterroute (inkl. /config/daten/gefahr). */
const TITLES: Record<string, string> = {
  "/config/allgemein": "Allgemein",
  "/config/stammdaten": "Stammdaten",
  "/config/unterricht": "Unterricht",
  "/config/notenschemata": "Notenschemata",
  "/config/daten": "Daten",
  "/config/daten/gefahr": "Gefahrenzone",
  "/config/statistik": "Statistik",
  "/config/ueber": "Über",
};

export function configTitle(pathname: string): string {
  return TITLES[pathname] ?? "Konfiguration";
}

/** Ist die Route (oder eine Unterroute) des Eintrags aktiv? */
export function isConfigItemActive(pathname: string, href: string): boolean {
  return pathname === href || pathname.startsWith(`${href}/`);
}
