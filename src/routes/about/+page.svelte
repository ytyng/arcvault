<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
  import { onMount } from "svelte";
  import { builtLine } from "$lib/built";

  interface AboutInfo {
    name: string;
    version: string;
    /** Build time in seconds since 1970 (UTC). Shown in local time. */
    built_at: number;
    /** The zone abbreviation at that time from the OS (tzdata's tm_zone). null on Windows. */
    zone: string | null;
  }

  let info = $state<AboutInfo | null>(null);
  let built = $state("");
  let error = $state("");

  onMount(async () => {
    try {
      info = await invoke<AboutInfo>("about_info");
    } catch (e) {
      error = String(e);
      return;
    }
    // Kept apart so that the version still shows if the date cannot be formatted.
    try {
      built = builtLine(new Date(info.built_at * 1000), info.zone);
    } catch (e) {
      console.error("arcvault: could not show the build time", e);
    }
  });

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      void getCurrentWebviewWindow().close();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

<main class="flex h-screen flex-col items-center justify-center gap-1 p-4 text-center select-text">
  {#if error}
    <p class="text-sm text-red-600 dark:text-red-400">Failed to load the app information: {error}</p>
  {:else if info}
    <h1 class="mb-1 text-lg font-semibold">{info.name}</h1>
    <p class="text-sm">Version {info.version}</p>
    {#if built}
      <p class="text-xs text-neutral-600 dark:text-neutral-400">{built}</p>
    {/if}
  {/if}
</main>
