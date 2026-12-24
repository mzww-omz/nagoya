<script lang="ts">
  import Avatar from './Avatar.svelte';
  import CountryFlag from './CountryFlag.svelte';

  interface PlayerLike {
    id: number;
    username: string;
    is_online?: boolean;
    country?: { code: string; name: string } | null;
  }

  interface Props {
    user: PlayerLike;
    size?: 'xs' | 'sm' | 'md' | 'lg';
    showMeta?: boolean;
    meta?: string;
  }

  let { user, size = 'sm', showMeta = true, meta }: Props = $props();
</script>

<a class="player-identity" href="/users/{user.id}">
  <Avatar name={user.username} id={user.id} {size} online={user.is_online} />
  <span class="player-identity__body">
    <span class="player-identity__name">{user.username}</span>
    {#if showMeta}
      <span class="player-identity__meta">
        {#if user.country}
          <CountryFlag code={user.country.code} name={user.country.name} />
        {/if}
        {#if user.is_online}
          <span class="player-identity__online">online</span>
        {/if}
        {#if meta}
          <span class="player-identity__extra">{meta}</span>
        {/if}
      </span>
    {/if}
  </span>
</a>

<style>
  .player-identity {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
    color: var(--ink);
    text-decoration: none;
  }

  .player-identity:hover {
    color: var(--accent-strong);
  }

  .player-identity__body {
    display: grid;
    min-width: 0;
    gap: 1px;
  }

  .player-identity__name {
    overflow: hidden;
    color: inherit;
    font-size: 13px;
    font-weight: 500;
    line-height: 1.35;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .player-identity__meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    color: var(--muted);
    font-size: 11px;
    line-height: 1.3;
  }

  .player-identity__online {
    color: var(--ok);
  }

  .player-identity__extra {
    display: none;
  }

  @media (max-width: 700px) {
    .player-identity__extra {
      display: inline;
    }
  }
</style>
