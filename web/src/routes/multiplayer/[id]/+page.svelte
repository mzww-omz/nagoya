<script lang="ts">
  import { page } from '$app/state';
  import { api, type Beatmap, type Room, type RoomLeaderboardResponse } from '$lib/api';
  import { formatDateTime, formatNumber } from '$lib/format';
  import Breadcrumbs from '$lib/ui/navigation/Breadcrumbs.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import Avatar from '$lib/ui/community/Avatar.svelte';
  import DifficultyIndicator from '$lib/ui/gameplay/DifficultyIndicator.svelte';
  import ModIndicator from '$lib/ui/gameplay/ModIndicator.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';

  let room = $state<Room | null>(null);
  let roomError = $state<string | null>(null);
  let loading = $state(true);
  let maps = $state<Map<number, Beatmap>>(new Map());
  let mapError = $state<string | null>(null);

  let leaderboard = $state<RoomLeaderboardResponse | null>(null);
  let leaderboardError = $state<string | null>(null);
  let leaderboardLoading = $state(false);

  let loadedId = -1;

  const roomId = $derived(Number(page.params.id));
  const playlistRows = $derived(
    room
      ? [...room.playlist].sort((a, b) => a.playlist_order - b.playlist_order).map((item) => {
          const beatmap = maps.get(item.beatmap_id);
          return { item, beatmap, set: beatmap?.beatmapset };
        })
      : []
  );

  $effect(() => {
    const id = roomId;
    if (!Number.isFinite(id) || id === loadedId) return;
    loadedId = id;
    load(id);
  });

  async function load(id: number) {
    loading = true;
    roomError = null;
    room = null;
    maps = new Map();
    mapError = null;
    leaderboard = null;
    leaderboardError = null;
    leaderboardLoading = true;
    try {
      room = await api.room(id);
    } catch (err) {
      roomError = err instanceof Error ? err.message : 'failed to load the room';
      loading = false;
      leaderboardLoading = false;
      return;
    }
    loading = false;

    const beatmapIds = [...new Set(room.playlist.map((item) => item.beatmap_id))];
    const mapsPromise = beatmapIds.length > 0
      ? api.beatmapsBatch(beatmapIds)
          .then((response) => {
            maps = new Map(response.beatmaps.map((beatmap) => [beatmap.id, beatmap]));
          })
          .catch((err) => {
            mapError = err instanceof Error ? err.message : 'failed to resolve playlist beatmaps';
          })
      : Promise.resolve();

    const leaderboardPromise = api.roomLeaderboard(id)
      .then((response) => {
        leaderboard = response;
      })
      .catch((err) => {
        leaderboardError = err instanceof Error ? err.message : 'failed to load room leaderboard';
      })
      .finally(() => {
        leaderboardLoading = false;
      });

    await Promise.all([mapsPromise, leaderboardPromise]);
  }

  function typeLabel(type: string): string {
    if (type === 'playlists') return 'Playlist room';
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

  function accuracyText(value: number): string {
    const percent = value <= 1 ? value * 100 : value;
    return `${percent.toFixed(2)}%`;
  }
</script>

<svelte:head>
  <title>{room ? `${room.name} — Multiplayer — Nagoya` : 'Multiplayer room — Nagoya'}</title>
</svelte:head>

<div class="room-breadcrumbs">
  <Breadcrumbs items={[{ label: 'Multiplayer', href: '/multiplayer' }, ...(room ? [{ label: room.name }] : [])]} />
</div>

{#if roomError}
  <ErrorNotice message={roomError} onretry={() => load(Number(page.params.id))} />
  <p><Button href="/multiplayer" variant="secondary" size="sm">Back to multiplayer</Button></p>
{:else if loading && !room}
  <LoadingBlock label="Loading room" lines={6} />
{:else if room}
  <header class="room-header">
    <div class="room-header__main">
      <h1>{room.name}</h1>
      <div class="room-header__pills">
        <Pill tone={room.status === 'playing' ? 'ok' : 'muted'}>
          <span class={`dot${room.status === 'playing' ? ' dot-online' : ''}`}></span>
          {room.status === 'playing' ? 'Playing' : 'Idle'}
        </Pill>
        <Pill>{typeLabel(room.type)}</Pill>
        {#if room.has_password}<Pill tone="warn">Password protected</Pill>{/if}
        {#if room.pinned}<Pill tone="gold">Pinned</Pill>{/if}
      </div>
      <p class="room-host">
        Hosted by <a href="/users/{room.host.id}">{room.host.username}</a> · Room #{room.id}
      </p>
    </div>
    <Button href="/multiplayer" variant="secondary" size="sm">← All rooms</Button>
  </header>

  <div class="room-grid">
    <div class="room-main">
      <section class="section" aria-labelledby="playlist-title">
        <div class="section-head">
          <h2 id="playlist-title" class="section-title">Playlist</h2>
          <span class="muted tiny">{room.playlist.length} {room.playlist.length === 1 ? 'item' : 'items'}</span>
        </div>

        {#if mapError}
          <p class="notice notice-info">Beatmap metadata unavailable: {mapError}. Showing playlist IDs.</p>
        {/if}

        {#if room.playlist.length === 0}
          <EmptyState title="Playlist is empty" hint="This room has no playlist items yet." />
        {:else}
          <ol class="playlist">
            {#each playlistRows as { item, beatmap, set }, index (item.id)}
              <li class="playlist-item">
                <span class="playlist-item__order num">{index + 1}</span>
                <div class="playlist-item__map">
                  {#if set}
                    <a class="playlist-item__title" href="/beatmaps/{set.id}?diff={beatmap?.id}">
                      {set.artist} – {set.title}
                    </a>
                    <span class="playlist-item__sub">
                      {#if beatmap}
                        <DifficultyIndicator rating={beatmap.difficulty_rating} label={beatmap.version} mode={beatmap.mode} />
                      {:else}
                        Beatmap #{item.beatmap_id}
                      {/if}
                      {#if item.freestyle} · Freestyle{/if}
                    </span>
                  {:else}
                    <span class="playlist-item__title">Beatmap #{item.beatmap_id}</span>
                  {/if}
                </div>
                <div class="playlist-item__mods">
                  {#if item.required_mods.length > 0}
                    <span class="mods-label">Required</span>
                    <ModIndicator mods={item.required_mods} />
                  {/if}
                  {#if item.allowed_mods.length > 0}
                    <span class="mods-label">Allowed</span>
                    <ModIndicator mods={item.allowed_mods} />
                  {/if}
                  {#if item.required_mods.length === 0 && item.allowed_mods.length === 0}
                    <span class="muted tiny">No mod restrictions</span>
                  {/if}
                </div>
                <div class="playlist-item__status">
                  {#if item.played_at}
                    <span class="muted tiny">Played {formatDateTime(item.played_at)}</span>
                  {:else if item.expired}
                    <Pill tone="muted">Expired</Pill>
                  {:else}
                    <Pill tone="accent">Upcoming</Pill>
                  {/if}
                </div>
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <section class="section" aria-labelledby="room-board-title">
        <div class="section-head">
          <h2 id="room-board-title" class="section-title">Room leaderboard</h2>
          {#if leaderboardLoading}<span class="muted tiny">Loading…</span>{/if}
        </div>

        {#if leaderboardError}
          <p class="notice notice-info">Room leaderboard unavailable: {leaderboardError}</p>
        {:else if leaderboardLoading && !leaderboard}
          <LoadingBlock label="Loading room leaderboard" lines={3} />
        {:else if leaderboard && leaderboard.leaderboard.length === 0}
          <EmptyState title="No completed room scores yet" hint="Player aggregates appear after scores are submitted in this room." />
        {:else if leaderboard}
          <div class="table-scroll">
            <table class="data room-board">
              <thead>
                <tr>
                  <th class="num">#</th>
                  <th>Player</th>
                  <th class="num">Accuracy</th>
                  <th class="num">Completed</th>
                  <th class="num">Attempts</th>
                  <th class="num">Total score</th>
                </tr>
              </thead>
              <tbody>
                {#each leaderboard.leaderboard as entry (entry.user_id)}
                  <tr class={leaderboard.user_score?.user_id === entry.user_id ? 'user-row' : ''}>
                    <td class="num">{entry.position}</td>
                    <td>
                      {#if entry.user}
                        <div class="board-player">
                          <Avatar name={entry.user.username} id={entry.user.id} size="xs" />
                          <a href="/users/{entry.user.id}">{entry.user.username}</a>
                        </div>
                      {:else}
                        <span class="muted">User #{entry.user_id}</span>
                      {/if}
                    </td>
                    <td class="num">{accuracyText(entry.accuracy)}</td>
                    <td class="num">{entry.completed}</td>
                    <td class="num">{entry.attempts}</td>
                    <td class="num">{formatNumber(entry.total_score)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </section>
    </div>

    <aside class="room-rail">
      <section class="rail-block">
        <h2 class="section-title">Room details</h2>
        <dl class="kv">
          <dt>Status</dt>
          <dd>{room.status === 'playing' ? 'Playing' : 'Idle'}</dd>
          <dt>Type</dt>
          <dd>{typeLabel(room.type)}</dd>
          <dt>Queue mode</dt>
          <dd>{queueLabel(room.queue_mode)}</dd>
          <dt>Players</dt>
          <dd class="num">{room.participant_count} / {room.max_participants}</dd>
          <dt>Started</dt>
          <dd class="num">{formatDateTime(room.starts_at)}</dd>
          <dt>Ends</dt>
          <dd class="num">{room.ends_at ? formatDateTime(room.ends_at) : 'Open-ended'}</dd>
          {#if room.max_attempts}
            <dt>Max attempts</dt>
            <dd class="num">{room.max_attempts}</dd>
          {/if}
          <dt>Auto-skip</dt>
          <dd>{room.auto_skip ? 'On' : 'Off'}</dd>
          {#if room.duration !== undefined}
            <dt>Duration</dt>
            <dd class="num">{room.duration} min</dd>
          {/if}
        </dl>
      </section>

      {#if room.description}
        <section class="rail-block">
          <h2 class="section-title">Description</h2>
          <p class="small muted">{room.description}</p>
        </section>
      {/if}

      <Button href="/multiplayer" variant="secondary" size="sm">← Back to rooms</Button>
    </aside>
  </div>
{/if}

<style>
  .room-breadcrumbs {
    margin-bottom: var(--space-4);
  }

  .room-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    padding-bottom: var(--space-4);
    margin-bottom: var(--space-5);
    border-bottom: 1px solid var(--line);
  }

  .room-header__main {
    min-width: 0;
  }

  .room-header h1 {
    overflow-wrap: anywhere;
  }

  .room-header__pills {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 8px;
  }

  .room-host {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: 13px;
  }

  .room-host a {
    color: var(--ink-soft);
  }

  .room-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: 32px;
    align-items: start;
  }

  .room-main {
    min-width: 0;
  }

  .room-rail {
    display: grid;
    gap: 20px;
  }

  .rail-block {
    display: grid;
    gap: 8px;
  }

  .rail-block .section-title {
    margin: 0;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .playlist {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
    overflow: hidden;
  }

  .playlist-item {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--surface);
    transition: background-color var(--transition-fast);
  }

  .playlist-item:last-child {
    border-bottom: 0;
  }

  .playlist-item:hover {
    background: var(--surface-hover);
  }

  .playlist-item__order {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--surface-3);
    color: var(--ink-soft);
    font-size: 11px;
    font-weight: 600;
  }

  .playlist-item__map {
    display: grid;
    gap: 3px;
    min-width: 0;
  }

  .playlist-item__title {
    overflow: hidden;
    color: var(--ink);
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .playlist-item__title:hover {
    color: var(--accent-strong);
  }

  .playlist-item__sub {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    color: var(--muted);
    font-size: 12px;
  }

  .playlist-item__mods {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 8px;
    justify-content: flex-end;
  }

  .mods-label {
    color: var(--muted);
    font-size: 11px;
  }

  .playlist-item__status {
    text-align: right;
  }

  .room-board {
    min-width: 560px;
  }

  .board-player {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 500;
  }

  .user-row {
    background: var(--accent-soft);
  }

  @media (max-width: 920px) {
    .room-grid {
      grid-template-columns: 1fr;
      gap: 26px;
    }

    .room-rail {
      grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
      align-items: start;
    }
  }

  @media (max-width: 640px) {
    .room-header {
      flex-direction: column;
      gap: 10px;
    }

    .playlist-item {
      grid-template-columns: 22px minmax(0, 1fr);
      gap: 7px 10px;
    }

    .playlist-item__mods,
    .playlist-item__status {
      grid-column: 2;
      justify-content: flex-start;
      text-align: left;
    }
  }
</style>
