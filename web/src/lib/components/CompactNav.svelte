<script lang="ts">
  import type { WebUser } from '$lib/auth';
  import { PRIMARY_NAV } from '$lib/navigation';
  import Avatar from './Avatar.svelte';
  import Icon from './Icon.svelte';
import NotificationBell from './NotificationBell.svelte';

  let {
    pathname,
    user,
    pinned = false,
    onlogout
  }: {
    pathname: string;
    user: WebUser | null;
    pinned?: boolean;
    onlogout: () => void | Promise<void>;
  } = $props();

  let mobileOpen = $state(false);
  let userMenuOpen = $state(false);
  let root: HTMLElement | undefined = $state();

  $effect(() => {
    pathname;
    mobileOpen = false;
    userMenuOpen = false;
  });

  $effect(() => {
    if (!mobileOpen && !userMenuOpen) return;
    const handlePointer = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) {
        mobileOpen = false;
        userMenuOpen = false;
      }
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        mobileOpen = false;
        userMenuOpen = false;
      }
    };
    document.addEventListener('pointerdown', handlePointer);
    document.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('pointerdown', handlePointer);
      document.removeEventListener('keydown', handleKey);
    };
  });

  async function logout() {
    userMenuOpen = false;
    mobileOpen = false;
    await onlogout();
  }
</script>

<nav class="site-nav {pinned ? 'is-pinned' : ''}" aria-label="Primary" bind:this={root}>
  <div class="site-nav__inner">
    <a class="site-brand" href="/" aria-label="nagoya home">
      <span class="site-brand__mark">
        <img class="nagoya-mark" src="/assets/img/nagoya-logo.svg" alt="nagoya" width="303" height="303" />
      </span>
    </a>

    <div class="nav-links">
      {#each PRIMARY_NAV as item (item.href)}
        <a
          class="nav-link {item.match(pathname) ? 'is-active' : ''}"
          href={item.href}
          aria-current={item.match(pathname) ? 'page' : undefined}
        >
          {item.label}
        </a>
      {/each}
    </div>

    <div class="site-nav__actions">
      <a class="nav-icon-btn" href="/beatmaps" aria-label="Search beatmaps" title="Search beatmaps">
        <Icon name="search" />
      </a>
      <NotificationBell />

      {#if user}
        <div class="nav-user">
          <button
            type="button"
            class="nav-user__trigger"
            data-user-toggle
            aria-expanded={userMenuOpen}
            aria-controls="user-menu"
            aria-label="Account menu for {user.username}"
            onclick={() => {
              userMenuOpen = !userMenuOpen;
              mobileOpen = false;
            }}
          >
            <Avatar user={{ username: user.username, avatar_url: user.avatar_url ?? undefined }} size={pinned ? 30 : 38} />
          </button>
          {#if userMenuOpen}
            <div class="user-menu" id="user-menu">
              <div class="user-menu__head">
                <span class="user-menu__name">{user.username}</span>
                <span class="user-menu__meta">
                  {#if user.is_admin}administrator{:else if user.is_moderator}moderator{:else}member{/if}{#if user.country_code} · {user.country_code}{/if}
                </span>
              </div>
              <a class="user-menu__item" href="/users/{user.id}" onclick={() => (userMenuOpen = false)}>
                <Icon name="user" /> profile
              </a>
              <a class="user-menu__item" href="/friends" onclick={() => (userMenuOpen = false)}>
                <Icon name="users" /> friends
              </a>
              <a class="user-menu__item" href="/notifications" onclick={() => (userMenuOpen = false)}>
                <Icon name="comment-dots" /> notifications
              </a>
              <a class="user-menu__item" href="/settings" onclick={() => (userMenuOpen = false)}>
                <Icon name="settings" /> settings
              </a>
              <a class="user-menu__item" href="/settings#sessions" onclick={() => (userMenuOpen = false)}>
                <Icon name="list" /> sessions
              </a>
              {#if user.is_moderator}
                <a class="user-menu__item" href="/mod" onclick={() => (userMenuOpen = false)}>
                  <Icon name="shield-halved" /> moderation
                </a>
                <a class="user-menu__item" href="/mod/news" onclick={() => (userMenuOpen = false)}>
                  <Icon name="news" /> manage news
                </a>
              {/if}
              <a class="user-menu__item" href="/status" onclick={() => (userMenuOpen = false)}>
                <Icon name="status" /> server status
              </a>
              <button type="button" class="user-menu__item user-menu__logout" onclick={logout}>
                <Icon name="logout" /> log out
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="nav-auth">
          <a class="nav-auth__login" href="/login">log in</a>
          <a class="btn btn--primary btn--sm" href="/register">register</a>
        </div>
      {/if}

      <button
        type="button"
        class="nav-toggle"
        data-nav-toggle
        aria-expanded={mobileOpen}
        aria-controls="mobile-panel"
        aria-label={mobileOpen ? 'Close navigation' : 'Open navigation'}
        onclick={() => {
          mobileOpen = !mobileOpen;
          userMenuOpen = false;
        }}
      >
        <Icon name={mobileOpen ? 'close' : 'menu'} />
      </button>
    </div>
  </div>

  {#if mobileOpen}
    <div class="mobile-panel" id="mobile-panel">
      <div class="mobile-panel__inner">
        <div class="mobile-panel__links">
          {#each PRIMARY_NAV as item (item.href)}
            <a
              class="mobile-panel__link {item.match(pathname) ? 'is-active' : ''}"
              href={item.href}
              aria-current={item.match(pathname) ? 'page' : undefined}
              onclick={() => (mobileOpen = false)}
            >
              <Icon name={item.icon} /> {item.label}
            </a>
          {/each}
          {#if user}
            <a class="mobile-panel__link" href="/friends" onclick={() => (mobileOpen = false)}>
              <Icon name="users" /> friends
            </a>
            <a class="mobile-panel__link" href="/notifications" onclick={() => (mobileOpen = false)}>
              <Icon name="bell" /> notifications
            </a>
          {/if}
          <a class="mobile-panel__link" href="/status" onclick={() => (mobileOpen = false)}>
            <Icon name="status" /> server status
          </a>
        </div>
        {#if user}
          <div class="mobile-panel__user">
            <Avatar user={{ username: user.username, avatar_url: user.avatar_url ?? undefined }} size={32} />
            <a href="/users/{user.id}" onclick={() => (mobileOpen = false)}>{user.username}</a>
            <span class="mobile-panel__user-meta">{user.is_moderator ? 'moderator' : 'member'}</span>
          </div>
          <div class="mobile-panel__actions">
            <a class="btn btn--secondary btn--sm" href="/settings" onclick={() => (mobileOpen = false)}>
              settings
            </a>
            {#if user.is_moderator}
              <a class="btn btn--secondary btn--sm" href="/mod" onclick={() => (mobileOpen = false)}>
                moderation
              </a>
              <a class="btn btn--secondary btn--sm" href="/mod/news" onclick={() => (mobileOpen = false)}>
                manage news
              </a>
            {/if}
            <button type="button" class="btn btn--secondary btn--sm" onclick={logout}>log out</button>
          </div>
        {:else}
          <div class="mobile-panel__actions">
            <a class="btn btn--secondary btn--sm" href="/login" onclick={() => (mobileOpen = false)}>
              log in
            </a>
            <a class="btn btn--primary btn--sm" href="/register" onclick={() => (mobileOpen = false)}>
              register
            </a>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</nav>

<style>
  .mobile-panel__link {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .mobile-panel__link :global(.icon) {
    width: 15px;
    height: 15px;
    color: var(--l2);
  }

  .mobile-panel__link.is-active :global(.icon) {
    color: var(--h1-soft);
  }

  .mobile-panel__user a {
    color: var(--c1);
  }

  .mobile-panel__actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 4px 10px 2px;
  }

  .nav-user__trigger :global(.avatar) {
    width: 38px;
    height: 38px;
  }

  :global(.site-nav.is-pinned) .nav-user__trigger :global(.avatar) {
    width: 30px;
    height: 30px;
  }

  .nav-auth {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-left: 2px;
  }

  .nav-auth__login {
    padding: 0 8px;
    color: var(--c2);
    font-family: var(--font-display);
    font-size: 13.5px;
    font-weight: 600;
  }

  .nav-auth__login:hover {
    color: var(--c1);
    text-decoration: none;
  }

  .user-menu__item {
    width: 100%;
    border: 0;
    background: transparent;
    font-family: var(--font);
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }

  .user-menu__logout {
    color: var(--l1);
  }

  .user-menu__logout:hover {
    color: var(--danger);
  }

  @media (max-width: 960px) {
    .nav-auth {
      display: none;
    }
  }
</style>
