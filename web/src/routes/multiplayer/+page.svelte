<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type Room } from '$lib/api';
  import { formatDate, formatDateTime } from '$lib/format';
  import Button from '$lib/ui/controls/Button.svelte';
  import Select from '$lib/ui/controls/Select.svelte';
  import ListingLayout from '$lib/ui/layouts/ListingLayout.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';

  const typeOptions = [
    { id: 'playlists', label: 'Playlists' },
    { id: 'realtime', label: 'Realtime' }
  ];
  const statusOptions = [
    { value: '', label: 'Any status' },
    { value: 'playing', label: 'Playing' },
    { value: 'idle', label: 'Idle' }
  ];

  let typeGroup = $state<'playlists' | 'realtime'>('playlists');
  let status = $state<'' | 'playing' | 'idle'>('');
  let rooms = $state<Room[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let seq = 0;

  onMount(() => {
    const params = page.url.searchParams;
    const typeParam = params.get('type');
    if (typeParam === 'playlists' || typeParam === 'realtime') typeGroup = typeParam;
    const statusParam = params.get('status');
    if (statusParam === 'playing' || statusParam === 'idle') status = statusParam;
    load();
  });

  function syncUrl() {
    const params = new URLSearchParams();
    if (typeGroup !== 'playlists') params.set('type', typeGroup);
    if (status) params.set('status', status);
    const search = params.toString();
    history.replaceState(history.state, '', `${location.pathname}${search ? `?${search}` : ''}`);
  }

  async function load() {
    const requestSeq = ++seq;
    loading = true;
    error = null;
    try {
      const response = await api.rooms({
        typeGroup,
        status: status || undefined,
        limit: 200
      });
      if (requestSeq !== seq) return;
      rooms = response;
    } catch (err) {
      if (requestSeq !== seq) return;
      rooms = [];
      error = err instanceof Error ? err.message : 'failed to load multiplayer rooms';
    } finally {
      if (requestSeq === seq) loading = false;
    }
  }

  function selectType(next: string) {
    const value = next === 'realtime' ? 'realtime' : 'playlists';
    if (value === typeGroup) return;
    typeGroup = value;
    syncUrl();
    load();
  }

  function changeStatus(value: string) {
    status = value as '' | 'playing' | 'idle';
    syncUrl();
    load();
  }

  function typeLabel(type: string): string {
    if (type === 'playlists') return 'Playlist';
    if (type === 'head_to_head') return 'Head to head';
    if (type === 'team_versus') return 'Team versus';
    return type;
  }

  function queueLabel(queue: string): string {
    switch (queue) {
      case 'host_only':
        return 'Host picks';
      case 'all_players':
        return 'All players pick';
      case 'all_players_round_robin':
        return 'Round robin';
      case 'random':
        return 'Random';
      default:
        return queue.replace(/_/g, ' ');
    }
  }
</script>

<svelte:head>
  <title>Multiplayer — Nagoya</title>
</svelte:head>

<ListingLayout
  title="Multiplayer"
  description="Active public rooms created through osu!lazer. Rooms disappear when they close."
>
  {#snippet toolbar()}
    <div class="multiplayer-toolbar">
      <div class="filter-group">
        <span class="filter-label">Room type</span>
        <SectionTabs label="Room type" options={typeOptions} value={typeGroup} onchange={selectType} />
      </div>
      <div class="status-filter">
        <Select label="Status" options={statusOptions} value={status} onchange={changeStatus} />
      </div>
      {#if !loading}
        <span class="muted small result-count">
          <span class="num">{rooms.length}</span> {rooms.length === 1 ? 'room' : 'rooms'}
        </span>
      {/if}
    </div>
  {/snippet}

  {#if error}
    <ErrorNotice message={error} onretry={load} />
  {:else if loading && rooms.length === 0}
    <LoadingBlock label="Loading rooms" lines={5} />
  {:else if rooms.length === 0}
    <EmptyState
      title={typeGroup === 'realtime' ? 'No realtime rooms open' : 'No playlist rooms open'}
      hint="Rooms appear here while players are hosting in osu!lazer. Try the other room type or clear the status filter."
    />
  {:else}
    <div class={`ui-list${loading ? ' is-loading' : ''}`} aria-busy={loading}>
      {#each rooms as room (room.id)}
        <article class="room-row">
          <div class="room-row__status">
            <Pill tone={room.status === 'playing' ? 'ok' : 'muted'}>
              <span class={`dot${room.status === 'playing' ? ' dot-online' : ''}`}></span>
              {room.status === 'playing' ? 'Playing' : 'Idle'}
            </Pill>
            {#if room.has_password}
              <Pill tone="warn">Password</Pill>
            {/if}
            {#if room.pinned}
              <Pill tone="gold">Pinned</Pill>
            {/if}
          </div>

          <div class="room-row__main">
            <h2 class="room-row__name">
              <a href="/multiplayer/{room.id}">{room.name}</a>
            </h2>
            <div class="room-row__meta">
              <span>hosted by <a href="/users/{room.host.id}">{room.host.username}</a></span>
              <span>{typeLabel(room.type)}</span>
              <span>{queueLabel(room.queue_mode)}</span>
              {#if room.auto_skip}<span>auto-skip</span>{/if}
            </div>
          </div>

          <dl class="room-row__stats">
            <div>
              <dt>Players</dt>
              <dd class="num">{room.participant_count}/{room.max_participants}</dd>
            </div>
            <div>
              <dt>Maps</dt>
              <dd class="num">{room.playlist.length}</dd>
            </div>
            <div>
              <dt>Started</dt>
              <dd class="num">{formatDate(room.starts_at)}</dd>
            </div>
            <div>
              <dt>Ends</dt>
              <dd class="num" title={room.ends_at ? formatDateTime(room.ends_at) : 'Open-ended'}>
                {room.ends_at ? formatDate(room.ends_at) : 'Open'}
              </dd>
            </div>
          </dl>

          <Button href="/multiplayer/{room.id}" variant="secondary" size="sm">View room →</Button>
        </article>
      {/each}
    </div>
  {/if}
</ListingLayout>

<style>
  .multiplayer-toolbar {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 14px 22px;
  }

  .filter-group,
  .status-filter {
    display: grid;
    gap: 5px;
  }

  .filter-label {
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }

  .status-filter {
    min-width: 150px;
  }

  .result-count {
    margin-left: auto;
    padding-bottom: 7px;
  }

  .is-loading {
    opacity: 0.6;
  }

  .room-row {
    display: grid;
    grid-template-columns: 132px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 14px;
    padding: 13px 16px;
    border-bottom: 1px solid var(--line-soft);
    transition: background-color var(--transition-fast);
  }

  .room-row:hover {
    background: var(--surface-hover);
  }

  .room-row__status {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .room-row__main {
    min-width: 0;
  }

  .room-row__name {
    margin: 0;
    overflow: hidden;
    font-size: 15px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .room-row__name a {
    color: var(--ink);
  }

  .room-row__name a:hover {
    color: var(--accent-strong);
  }

  .room-row__meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    margin-top: 3px;
    color: var(--muted);
    font-size: 12px;
  }

  .room-row__meta a {
    color: var(--ink-soft);
  }

  .room-row__stats {
    display: flex;
    gap: 16px;
    margin: 0;
  }

  .room-row__stats div {
    display: grid;
    gap: 1px;
  }

  .room-row__stats dt {
    color: var(--muted);
    font-size: 11px;
  }

  .room-row__stats dd {
    margin: 0;
    color: var(--ink-soft);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
  }

  @media (max-width: 960px) {
    .room-row {
      grid-template-columns: minmax(0, 1fr) auto;
      gap: 10px 14px;
    }

    .room-row__status {
      grid-column: 1 / -1;
    }

    .room-row__stats {
      grid-column: 1 / -1;
      padding-top: 8px;
      border-top: 1px solid var(--line-soft);
    }

    .room-row > :global(.btn) {
      grid-column: 2;
      grid-row: 2;
    }
  }

  @media (max-width: 520px) {
    .room-row {
      padding: 11px 12px;
    }

    .room-row__stats {
      gap: 12px;
      flex-wrap: wrap;
    }

    .result-count {
      margin-left: 0;
    }
  }
</style>
