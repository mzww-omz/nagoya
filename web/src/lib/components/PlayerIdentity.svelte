<script lang="ts">
  import type { UserCompact } from '$lib/api';
  import Avatar from './Avatar.svelte';
  import CountryFlag from './CountryFlag.svelte';

  let {
    user,
    href,
    size = 26,
    showOnline = false,
    showCountry = true,
    class: className = ''
  }: {
    user?: UserCompact | null;
    href?: string | null;
    size?: number;
    showOnline?: boolean;
    showCountry?: boolean;
    class?: string;
  } = $props();

  const name = $derived(user?.username ?? 'unknown');
</script>

{#snippet content()}
  {#if showCountry}
    <CountryFlag code={user?.country?.code} name={user?.country?.name} />
  {/if}
  <span class="player-id__avatar">
    <Avatar {user} {size} />
    {#if showOnline}
      <span
        class="player-id__presence {user?.is_online ? 'is-online' : ''}"
        title={user?.is_online ? 'Online' : 'Offline'}
        aria-label={user?.is_online ? 'Online' : 'Offline'}
      ></span>
    {/if}
  </span>
  <span class="player-id__name" title={name}>{name}</span>
  {#if showOnline && user?.is_online}
    <span class="player-id__online">online</span>
  {/if}
{/snippet}

{#if href}
  <a class="player-id {className}" {href}>{@render content()}</a>
{:else}
  <span class="player-id {className}">{@render content()}</span>
{/if}

<style>
  .player-id {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    max-width: 100%;
    color: inherit;
    text-decoration: none;
  }

  a.player-id:hover .player-id__name {
    color: var(--h1-soft);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .player-id__avatar {
    position: relative;
    display: inline-flex;
    flex: none;
  }

  .player-id__presence {
    position: absolute;
    right: -1px;
    bottom: -1px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--b4);
    box-shadow: 0 0 0 1.5px var(--b4);
  }

  .player-id__presence.is-online {
    background: var(--success);
  }

  .player-id__name {
    min-width: 0;
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 700;
    letter-spacing: -0.005em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .player-id__online {
    flex: none;
    padding: 1px 6px;
    border-radius: var(--radius-pill);
    background: color-mix(in srgb, var(--success) 16%, transparent);
    color: var(--success);
    font-family: var(--font-display);
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
</style>
