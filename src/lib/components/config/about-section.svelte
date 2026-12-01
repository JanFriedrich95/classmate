<script lang="ts">
  import { appVersion, errorMessage } from "$lib/ipc";
  import * as Card from "$lib/components/ui/card/index.js";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import ExternalLinkIcon from "@lucide/svelte/icons/external-link";

  // Version aus tauri.conf.json (über ipc.ts, nicht hardcoded); im reinen Browser-Dev
  // ohne Tauri-Internals schlägt der Aufruf fehl und es wird ein Platzhalter angezeigt.
  let version = $state<string | null>(null);
  let versionError = $state<string | null>(null);

  $effect(() => {
    void (async () => {
      try {
        version = await appVersion();
        versionError = null;
      } catch (e) {
        versionError = errorMessage(e);
      }
    })();
  });

  const TECH_STACK = "Tauri v2 · SvelteKit 2 / Svelte 5 · rusqlite / SQLite · Tailwind CSS v4 · shadcn-svelte";
  const LICENSE_URL = "https://opensource.org/licenses/MIT";
  const REPO_URL = "https://github.com/JanFriedrich95/classmate";
  async function openExternal(event: MouseEvent, url: string) {
    event.preventDefault();
    try {
      await openUrl(url);
    } catch {
      // Fallback außerhalb von Tauri (z. B. vite dev im Browser).
      window.open(url, "_blank", "noopener,noreferrer");
    }
  }
</script>

<Card.Root size="sm" aria-label="Über ClassMate">
  <Card.Header>
    <div class="flex items-center gap-2">
      <img src="/favicon.png" alt="" class="size-6 rounded-[4px]" />
      <Card.Title>ClassMate</Card.Title>
    </div>
    <Card.Description>
      Version {version ?? "unbekannt"}{versionError ? ` (${versionError})` : ""}
    </Card.Description>
  </Card.Header>
  <Card.Content>
    <p class="text-sm text-muted-foreground">
      Desktop-Tool für die Notenverwaltung — Klassen, Leistungen, Noten und Notenpunkte.
    </p>
    <dl class="flex flex-col gap-1.5 text-sm">
      <div class="flex items-baseline justify-between gap-2">
        <dt class="shrink-0 text-muted-foreground">Tech-Stack</dt>
        <dd class="text-right text-xs text-muted-foreground">{TECH_STACK}</dd>
      </div>
      <div class="flex items-center justify-between gap-2">
        <dt class="shrink-0 text-muted-foreground">Lizenz</dt>
        <dd>
          <a
            href={LICENSE_URL}
            target="_blank"
            rel="noopener noreferrer"
            onclick={(event) => void openExternal(event, LICENSE_URL)}
            class="inline-flex items-center gap-1 text-primary underline-offset-4 hover:underline"
          >
            MIT (Open Source)
            <ExternalLinkIcon class="size-3" />
          </a>
        </dd>
      </div>
      <div class="flex items-center justify-between gap-2">
        <dt class="shrink-0 text-muted-foreground">Repository</dt>
        <dd>
          <a
            href={REPO_URL}
            target="_blank"
            rel="noopener noreferrer"
            onclick={(event) => void openExternal(event, REPO_URL)}
            class="inline-flex items-center gap-1 text-primary underline-offset-4 hover:underline"
          >
            github.com/JanFriedrich95/classmate
            <ExternalLinkIcon class="size-3" />
          </a>
        </dd>
      </div>
    </dl>
  </Card.Content>
</Card.Root>
