<script lang="ts">
  import type { Room } from '$lib/api';
  import { formatRelative } from '$lib/format';
  import Icon from './Icon.svelte';
  import PlayerIdentity from './PlayerIdentity.svelte';

  let { room }: { room: Room } = $props();

  const host = $derived({ id: room.host.id, username: room.host.username });
  const kindLabel = $derived(
    room.type === 'playlists'
      ? 'playlist'
      : room.type === 'team_versus'
        ? 'team vs'
        : 'head to head'
  );
</script>

<a class="room-card" href="/multiplayer/{room.id}">
  <span class="room-card__head">
    <span class="room-card__name" title={room.name}>{room.name}</span>
    <span class="pill pill--{room.status}">{room.status}</span>
    <span class="pill">{kindLabel}</span>
  </span>
  <span class="room-card__meta">
    <PlayerIdentity user={host} href="/users/{room.host.id}" size={20} />
    <span title="Participants"><Icon name="users" /> {room.participant_count}/{room.max_participants}</span>
    <span title="Playlist items"><Icon name="music" /> {room.playlist?.length ?? 0}</span>
    {#if room.has_password}
      <span title="Password protected"><Icon name="lock" /> private</span>
    {/if}
  </span>
  <span class="room-card__foot">
    <span>opened {formatRelative(room.starts_at)}</span>
    <span>view room →</span>
  </span>
</a>

<style>
  .room-card span {
    display: inline-flex;
  }

  .room-card .room-card__head,
  .room-card .room-card__meta,
  .room-card .room-card__foot {
    display: flex;
  }

  .room-card .room-card__name {
    display: block;
  }
</style>
