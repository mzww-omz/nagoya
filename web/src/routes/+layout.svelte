<script lang="ts">
  import '$lib/styles/tokens.css';
  import '../app.css';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { refreshSession } from '$lib/auth';
  import { startRealtime } from '$lib/realtime';
  import { themeForPath } from '$lib/navigation';
  import GlobalNav from '$lib/components/GlobalNav.svelte';

  let { children } = $props();

  onMount(() => {
    void refreshSession();
    // v0.11.0: shared browser realtime connection (hint channel;
    // REST remains authoritative and every surface keeps its
    // polling fallback).
    startRealtime();
  });

  $effect(() => {
    document.documentElement.dataset.theme = themeForPath(page.url.pathname);
  });
</script>

<svelte:head>
  <meta name="theme-color" content="#151b1e" />
</svelte:head>

<a class="skip-link" href="#main-content">Skip to content</a>

<GlobalNav />

<div class="page-frame">
  {@render children()}

  <footer class="site-footer">
    <span>Nagoya · open-source (AGPL-3.0-only) osu!stable / osu!lazer interoperability server</span>
    <span class="site-footer__links">
      <a href="/news">news</a>
      <a href="/friends">friends</a>
      <a href="/status">status</a>
      <a href="/settings">settings</a>
      <span>not affiliated with ppy Pty Ltd</span>
    </span>
  </footer>
</div>
