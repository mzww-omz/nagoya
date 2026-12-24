<script lang="ts">
  import { afterNavigate, goto } from '$app/navigation';
  import { api } from '$lib/api';
  import { clearSession, session } from '$lib/auth';
  import Avatar from '../community/Avatar.svelte';
  import Button from '../controls/Button.svelte';
  import IconButton from '../controls/IconButton.svelte';

  interface NavLink {
    href: string;
    label: string;
  }

  interface Props {
    links: NavLink[];
    isActive: (href: string) => boolean;
    onlineUsers?: number | null;
  }

  let { links, isActive, onlineUsers = null }: Props = $props();
  let open = $state(false);
  let root = $state<HTMLDivElement | null>(null);
  let button = $state<HTMLSpanElement | null>(null);

  afterNavigate(() => {
    open = false;
  });

  function toggle(event: MouseEvent) {
    // Stop the window outside-click listener from seeing the click after
    // the toggle icon re-renders and detaches its SVG target.
    event.stopPropagation();
    open = !open;
  }

  function onWindowClick(event: MouseEvent) {
    if (!open || !(event.target instanceof Node)) return;
    if (root?.contains(event.target)) return;
    if (button?.contains(event.target)) return;
    open = false;
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && open) open = false;
  }

  async function logout() {
    try {
      await api.webLogout();
    } catch {
      // Local state clears even if the server is unreachable.
    }
    clearSession();
    open = false;
    await goto('/');
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="compact-nav" bind:this={root}>
  <span bind:this={button}>
    <IconButton
      label={open ? 'Close navigation menu' : 'Open navigation menu'}
      onclick={toggle}
    >
      {#if open}
        <svg width="17" height="17" viewBox="0 0 18 18" fill="none" aria-hidden="true">
          <path d="M4 4L14 14M14 4L4 14" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      {:else}
        <svg width="17" height="17" viewBox="0 0 18 18" fill="none" aria-hidden="true">
          <path d="M3 5H15M3 9H15M3 13H15" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      {/if}
    </IconButton>
  </span>

  {#if open}
    <div class="compact-nav__panel">
      <nav class="compact-nav__links" aria-label="Mobile navigation">
        {#each links as item (item.href)}
          <a
            href={item.href}
            class={isActive(item.href) ? 'active' : ''}
            aria-current={isActive(item.href) ? 'page' : undefined}
            onclick={() => (open = false)}
          >
            {item.label}
          </a>
        {/each}
        <a
          href="/status"
          class={isActive('/status') ? 'active' : ''}
          aria-current={isActive('/status') ? 'page' : undefined}
          onclick={() => (open = false)}
        >
          Server status
        </a>
      </nav>

      <div class="compact-nav__meta">
        {#if onlineUsers !== null}
          <span class="online-pill">
            <span class="dot dot-online"></span>
            <span class="num">{onlineUsers.toLocaleString('en-US')}</span> online
          </span>
        {/if}
        {#if $session.loaded && $session.user}
          <div class="compact-nav__user">
            <Avatar name={$session.user.username} id={$session.user.id} size="sm" online={$session.user.is_online} />
            <div>
              <a class="compact-nav__username" href="/users/{$session.user.id}" onclick={() => (open = false)}>
                {$session.user.username}
              </a>
              <span class="muted tiny">
                {#if $session.user.is_admin}Administrator{:else if $session.user.is_moderator}Moderator{:else}Player{/if}
              </span>
            </div>
          </div>
          <div class="btn-group">
            <Button href="/users/{$session.user.id}" variant="secondary" size="sm">Profile</Button>
            <Button href="/settings" variant="secondary" size="sm">Settings</Button>
            {#if $session.user.is_moderator}
              <Button href="/mod" variant="secondary" size="sm">Moderation</Button>
            {/if}
            <Button variant="ghost" size="sm" onclick={logout}>Log out</Button>
          </div>
        {:else if $session.loaded}
          <div class="btn-group">
            <Button href="/login" variant="secondary" size="sm">Log in</Button>
            <Button href="/register" variant="primary" size="sm">Register</Button>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .compact-nav {
    display: none;
  }

  .compact-nav__panel {
    position: absolute;
    top: calc(100% + 6px);
    left: 12px;
    right: 12px;
    z-index: 110;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .compact-nav__links {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-bottom: 12px;
  }

  .compact-nav__links a {
    padding: 9px 10px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--ink-soft);
    font-size: 14px;
    font-weight: 500;
    text-decoration: none;
  }

  .compact-nav__links a:hover,
  .compact-nav__links a.active {
    border-color: var(--accent-line);
    background: var(--accent-soft);
    color: var(--accent-strong);
  }

  .compact-nav__meta {
    display: grid;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }

  .online-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-soft);
    font-size: 12px;
  }

  .compact-nav__user {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .compact-nav__username {
    display: block;
    color: var(--ink);
    font-size: 14px;
    font-weight: 600;
  }

  @media (max-width: 900px) {
    .compact-nav {
      display: block;
    }
  }
</style>
