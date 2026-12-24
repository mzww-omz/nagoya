<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { api } from '$lib/api';
  import { clearSession, session } from '$lib/auth';
  import Avatar from '../community/Avatar.svelte';
  import Button from '../controls/Button.svelte';
  import Dropdown from '../controls/Dropdown.svelte';
  import BrandMark from '../foundation/BrandMark.svelte';
  import CompactNav from './CompactNav.svelte';
  import SearchDialog from './SearchDialog.svelte';

  interface Props {
    onlineUsers?: number | null;
  }

  let { onlineUsers = null }: Props = $props();
  const currentUser = $derived($session.user);

  const links = [
    { href: '/', label: 'Home' },
    { href: '/rankings', label: 'Rankings' },
    { href: '/beatmaps', label: 'Beatmaps' },
    { href: '/multiplayer', label: 'Multiplayer' },
    { href: '/news', label: 'News' }
  ];

  let searchOpen = $state(false);

  function isActive(href: string): boolean {
    const path = page.url.pathname;
    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
  }

  async function logout() {
    try {
      await api.webLogout();
    } catch {
      // Local state clears even if the server is unreachable.
    }
    clearSession();
    await goto('/');
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      searchOpen = true;
    }
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<header class="site-header">
  <div class="container header-inner">
    <a class="brand" href="/" aria-label="Nagoya home">
      <BrandMark size={24} />
      <span class="brand__name">NAGOYA</span>
    </a>

    <nav class="primary-nav" aria-label="Primary navigation">
      {#each links as item (item.href)}
        <a
          href={item.href}
          class={`primary-nav__link${isActive(item.href) ? ' active' : ''}`}
          aria-current={isActive(item.href) ? 'page' : undefined}
        >
          {item.label}
        </a>
      {/each}
    </nav>

    <div class="header-actions">
      <button
        type="button"
        class="search-trigger"
        onclick={() => (searchOpen = true)}
        aria-label="Open global search"
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <circle cx="7" cy="7" r="4.75" stroke="currentColor" stroke-width="1.5" />
          <path d="M10.5 10.5L14 14" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
        </svg>
        <span class="search-trigger__label">Search</span>
        <kbd class="search-trigger__kbd">⌘K</kbd>
      </button>

      {#if onlineUsers !== null}
        <span class="online-pill" title="Players currently online">
          <span class="dot dot-online"></span>
          <span class="num">{onlineUsers.toLocaleString('en-US')}</span>
          <span class="online-pill__label">online</span>
        </span>
      {/if}

      {#if $session.loaded && currentUser}
        <Dropdown label="Account menu" align="right">
          {#snippet trigger()}
            <Avatar name={currentUser.username} id={currentUser.id} size="sm" />
            <span class="user-button__name">{currentUser.username}</span>
            <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
              <path d="M2 4L5 7L8 4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          {/snippet}
          {#snippet children({ close })}
            <div class="user-popup__identity">
              <strong>{currentUser.username}</strong>
              <span class="muted tiny">
                {#if currentUser.is_admin}Administrator{:else if currentUser.is_moderator}Moderator{:else}Player{/if}
              </span>
            </div>
            <a role="menuitem" href="/users/{currentUser.id}" onclick={close}>Profile</a>
            <a role="menuitem" href="/settings" onclick={close}>Settings</a>
            {#if currentUser.is_moderator}
              <a role="menuitem" href="/mod" onclick={close}>Moderation</a>
            {/if}
            <div class="user-popup__rule"></div>
            <button role="menuitem" type="button" onclick={() => { close(); logout(); }}>Log out</button>
          {/snippet}
        </Dropdown>
      {:else if $session.loaded}
        <Button href="/login" variant="ghost" size="sm">Log in</Button>
        <Button href="/register" variant="primary" size="sm">Register</Button>
      {/if}

      <CompactNav {links} {isActive} {onlineUsers} />
    </div>
  </div>
</header>

<SearchDialog bind:open={searchOpen} />

<style>
  .site-header {
    position: sticky;
    top: 0;
    z-index: 100;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
  }

  .header-inner {
    display: flex;
    align-items: center;
    gap: 18px;
    min-height: var(--header-height);
  }

  .brand {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    flex: none;
    color: var(--ink);
    text-decoration: none;
  }

  .brand:hover {
    color: var(--ink);
  }

  .brand__name {
    font-family: var(--font-num);
    font-size: 17px;
    font-weight: 600;
    letter-spacing: 0.12em;
  }

  .primary-nav {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .primary-nav__link {
    display: inline-flex;
    align-items: center;
    min-height: 34px;
    padding: 0 11px;
    border-radius: var(--radius);
    color: var(--ink-soft);
    font-size: 13px;
    font-weight: 500;
    text-decoration: none;
    transition:
      color var(--transition-fast),
      background-color var(--transition-fast);
  }

  .primary-nav__link:hover {
    background: var(--surface);
    color: var(--ink);
  }

  .primary-nav__link.active {
    background: var(--accent-soft);
    color: var(--accent-strong);
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }

  .search-trigger {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 34px;
    padding: 4px 8px 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--muted);
    font-size: 12px;
    transition:
      border-color var(--transition-fast),
      background-color var(--transition-fast),
      color var(--transition-fast);
  }

  .search-trigger:hover {
    border-color: var(--line-strong);
    background: var(--surface-2);
    color: var(--ink);
  }

  .search-trigger__kbd {
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-xs);
    background: var(--bg-deep);
    color: var(--muted);
    font-family: var(--font-num);
    font-size: 10px;
  }

  .online-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 3px 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--ink-soft);
    font-size: 12px;
    white-space: nowrap;
  }

  .online-pill__label {
    color: var(--muted);
  }

  .user-button__name {
    max-width: 110px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  :global(.user-popup__identity) {
    display: grid;
    gap: 1px;
    padding: 6px 10px 8px;
    margin-bottom: 4px;
    border-bottom: 1px solid var(--line-soft);
    font-size: 13px;
  }

  :global(.user-popup__rule) {
    height: 1px;
    margin: 4px 0;
    background: var(--line-soft);
  }

  @media (max-width: 900px) {
    .primary-nav,
    .online-pill,
    .header-actions > :global(.ui-dropdown),
    .header-actions > :global(.btn) {
      display: none;
    }
  }

  @media (max-width: 620px) {
    .header-inner {
      gap: 12px;
    }

    .search-trigger__label,
    .search-trigger__kbd {
      display: none;
    }

    .search-trigger {
      width: 34px;
      padding: 4px;
      justify-content: center;
    }
  }
</style>
