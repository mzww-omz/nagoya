<script lang="ts">
  import '../app.css';
  import { page } from '$app/state';
  import { session, refreshSession, clearSession } from '$lib/auth';
  import { api } from '$lib/api';
  import { onMount } from 'svelte';

  let { children } = $props();

  let onlineUsers = $state<number | null>(null);

  onMount(async () => {
    try {
      const status = await api.status();
      onlineUsers = status.online_users;
    } catch {
      onlineUsers = null;
    }
    // Restore the session from the HttpOnly cookie.
    await refreshSession();
  });

  async function logout() {
    try {
      await api.webLogout();
    } catch {
      // Even if the request fails, clear local state.
    }
    clearSession();
  }

  const nav = [
    { href: '/', label: 'Home' },
    { href: '/rankings', label: 'Rankings' },
    { href: '/beatmaps', label: 'Beatmaps' },
    { href: '/news', label: 'News' },
    { href: '/status', label: 'Status' }
  ];

  function isActive(href: string): boolean {
    return href === '/'
      ? page.url.pathname === '/'
      : page.url.pathname.startsWith(href);
  }
</script>

<svelte:head>
  <title>Nagoya</title>
</svelte:head>

<header class="bar">
  <div class="wrap bar-inner">
    <a class="wordmark" href="/">NAGOYA</a>
    <nav aria-label="Primary">
      {#each nav as item (item.href)}
        <a href={item.href} class={isActive(item.href) ? 'active' : ''}>
          {item.label}
        </a>
      {/each}
    </nav>
    <div class="bar-right">
      {#if onlineUsers !== null}
        <span class="online-count num" title="Players online">{onlineUsers} online</span>
      {/if}
      {#if $session.loaded && $session.user}
        {#if $session.user.is_moderator}
          <a href="/mod">Mod</a>
        {/if}
        <a href="/settings">{$session.user.username}</a>
        <button class="link-button" onclick={logout}>Log out</button>
      {:else if $session.loaded}
        <a href="/login">Log in</a>
        <a href="/register" class="register-link">Register</a>
      {/if}
    </div>
  </div>
</header>

<main class="wrap">
  {@render children()}
</main>

<footer class="wrap footer">
  <span class="muted small">
    Nagoya — open-source (AGPL-3.0-only) osu!stable / osu!lazer interoperability server.
    Not affiliated with ppy Pty Ltd.
  </span>
</footer>

<style>
  .bar {
    background: var(--bar);
    color: var(--bar-ink);
    margin-bottom: 24px;
  }

  .bar-inner {
    display: flex;
    align-items: center;
    gap: 24px;
    min-height: 52px;
    flex-wrap: wrap;
  }

  .wordmark {
    color: var(--bar-ink);
    font-size: 18px;
    font-weight: 700;
    letter-spacing: 0.22em;
  }

  .wordmark:hover {
    color: #ffffff;
    text-decoration: none;
  }

  nav {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  nav a {
    padding: 6px 10px;
    color: #c7cdd6;
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }

  nav a:hover {
    color: #ffffff;
    text-decoration: none;
    background: #232830;
  }

  nav a.active {
    color: #ffffff;
    box-shadow: inset 0 -2px 0 var(--accent);
  }

  .bar-right {
    display: flex;
    align-items: center;
    gap: 14px;
    margin-left: auto;
    font-size: 13px;
  }

  .bar-right a {
    color: #c7cdd6;
    font-weight: 700;
  }

  .bar-right a:hover {
    color: #ffffff;
  }

  .register-link {
    border: 1px solid #4a5261;
    padding: 4px 10px;
  }

  .online-count {
    color: #9fd8b4;
    font-size: 12px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .link-button {
    padding: 0;
    border: 0;
    background: none;
    color: #c7cdd6;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
  }

  .link-button:hover {
    background: none;
    color: #ffffff;
  }

  main {
    min-height: 60vh;
    padding-bottom: 32px;
  }

  .footer {
    padding-top: 16px;
    padding-bottom: 24px;
    border-top: 1px solid var(--line);
  }
</style>
