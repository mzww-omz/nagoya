<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import {
    api,
    ApiError,
    type Beatmap,
    type Room,
    type RoomEvents,
    type RoomLeaderboard,
    type RoomMatch
  } from '$lib/api';
  import { rulesetInfo } from '$lib/domain';
  import { formatDateTime, formatNumber, formatPercent, formatRelative } from '$lib/format';
  import { onRealtimeEvent, type RealtimeEvent } from '$lib/realtime';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import PlayerIdentity from '$lib/components/PlayerIdentity.svelte';
  import RulesetIndicator from '$lib/components/RulesetIndicator.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let room = $state<Room | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notFound = $state(false);
  let loadedId = -1;

  let beatmaps = $state<Record<number, Beatmap>>({});
  let leaderboard = $state<RoomLeaderboard | null>(null);
  let leaderboardError = $state<string | null>(null);
  let events = $state<RoomEvents | null>(null);
  let eventsUnavailable = $state(false);
  let historyNote = $state<string | null>(null);
  let matches = $state<RoomMatch[] | null>(null);
  let matchesError = $state<string | null>(null);

  const roomId = $derived(Number(page.params.id));

  $effect(() => {
    const id = roomId;
    if (!Number.isFinite(id) || id <= 0) {
      loading = false;
      notFound = true;
      error = 'This room does not exist.';
      return;
    }
    if (id === loadedId) return;
    loadedId = id;
    void load(id);
  });

  async function load(id: number) {
    loading = true;
    error = null;
    notFound = false;
    room = null;
    beatmaps = {};
    leaderboard = null;
    leaderboardError = null;
    events = null;
    eventsUnavailable = false;
    historyNote = null;
    matches = null;
    matchesError = null;
    try {
      const response = await api.room(id);
      room = response;
      const ids = [...new Set((response.playlist ?? []).map((item) => item.beatmap_id))];
      if (ids.length > 0) {
        try {
          const lookup = await api.beatmaps(ids);
          beatmaps = Object.fromEntries(lookup.beatmaps.map((item) => [item.id, item]));
        } catch {
          beatmaps = {};
        }
      }
      try {
        const result = await api.roomMatches(id);
        matches = result.matches;
      } catch (err) {
        matchesError = err instanceof Error ? err.message : 'failed to load match history';
      }
      if (response.type !== 'playlists') {
        try {
          events = await api.roomEvents(id);
        } catch {
          eventsUnavailable = true;
          historyNote = 'Room event history is not available for this room.';
        }
      }
      try {
        leaderboard = await api.roomLeaderboard(id);
      } catch (err) {
        leaderboardError = err instanceof Error ? err.message : 'failed to load room results';
      }
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        notFound = true;
        error = 'This room does not exist or is no longer open.';
      } else {
        error = err instanceof Error ? err.message : 'failed to load the room';
      }
    } finally {
      loading = false;
    }
  }

  const host = $derived(room ? { id: room.host.id, username: room.host.username } : null);

  // v0.11.0: realtime room hints reload the authoritative REST
  // state (debounced so event bursts collapse into one reload).
  let reloadTimer: ReturnType<typeof setTimeout> | undefined;
  function scheduleReload() {
    if (reloadTimer !== undefined) clearTimeout(reloadTimer);
    reloadTimer = setTimeout(() => {
      reloadTimer = undefined;
      if (loadedId > 0) void load(loadedId);
    }, 400);
  }

  function applyRealtime(event: RealtimeEvent) {
    if (event.event === 'reconnected') {
      scheduleReload();
      return;
    }
    if (!event.event.startsWith('room.')) return;
    const id = event.data?.room_id;
    if (typeof id === 'number' && id === roomId) scheduleReload();
  }

  onMount(() => {
    const unsubscribe = onRealtimeEvent(applyRealtime);
    return () => {
      unsubscribe();
      if (reloadTimer !== undefined) clearTimeout(reloadTimer);
    };
  });
  const kindLabel = $derived(
    room
      ? room.type === 'playlists'
        ? 'playlist room'
        : room.type === 'team_versus'
          ? 'team versus'
          : 'head to head'
      : ''
  );
  const userById = $derived(
    Object.fromEntries((events?.users ?? []).map((user) => [user.id, user]))
  );
  const eventItemOrder = $derived(
    Object.fromEntries((room?.playlist ?? []).map((item) => [item.id, item.playlist_order]))
  );

  function setLink(beatmap: Beatmap): string | null {
    const setId = beatmap.beatmapset?.id ?? beatmap.beatmapset_id;
    return setId ? `/beatmaps/${setId}` : null;
  }

  const playlistView = $derived(
    [...(room?.playlist ?? [])]
      .sort((a, b) => a.playlist_order - b.playlist_order)
      .map((item) => {
        const beatmap = beatmaps[item.beatmap_id];
        const covers = beatmap?.beatmapset?.covers;
        const cover = covers?.list ?? covers?.card ?? covers?.['card@2x'] ?? covers?.cover ?? null;
        return { item, beatmap, href: beatmap ? setLink(beatmap) : null, cover };
      })
  );

  const participants = $derived(room?.participants ?? []);

  const eventView = $derived(
    [...(events?.events ?? [])].reverse().map((event) => ({
      event,
      user: event.user_id ? userById[event.user_id] : undefined
    }))
  );
</script>

<svelte:head>
  <title>{room ? `${room.name} — Multiplayer — Nagoya` : 'Room — Nagoya'}</title>
</svelte:head>

<PageHeader title={room?.name ?? 'room'} icon="community">
  {#snippet actions()}
    <a class="btn btn--secondary btn--sm" href="/multiplayer"><span aria-hidden="true">←</span> rooms</a>
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  {#if loading}
    <section class="page-section">
      <StatePanel kind="loading" title="Loading room…" />
    </section>
  {:else if error || !room || !host}
    <section class="page-section">
      <StatePanel
        kind={notFound ? 'empty' : 'error'}
        icon="community"
        title={notFound ? 'Room not found' : 'Room could not be loaded'}
        description={error ?? 'No room data returned.'}
        actionLabel="Back to multiplayer"
        href="/multiplayer"
      />
    </section>
  {:else}
    <section class="page-section" aria-label="Room information">
      <div class="stat-strip stat-strip--accent">
        <div class="stat-strip__item">
          <span class="stat-strip__value">{room.status}</span>
          <span class="stat-strip__label">room status</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{kindLabel}</span>
          <span class="stat-strip__label">room type</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{room.participant_count}<small>/ {room.max_participants}</small></span>
          <span class="stat-strip__label">participants</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{formatNumber(room.playlist?.length ?? 0)}</span>
          <span class="stat-strip__label">playlist items</span>
        </div>
      </div>

      <div class="status-grid status-grid--spaced">
        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>room information</h2>
            <span class="pill pill--{room.status}">{room.status}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Host</span>
            <span class="info-row__value"><PlayerIdentity user={host} href="/users/{host.id}" size={22} /></span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Opened</span>
            <span class="info-row__value">{formatRelative(room.starts_at)}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Started at</span>
            <span class="info-row__value">{formatDateTime(room.starts_at)}</span>
          </div>
          {#if room.ends_at}
            <div class="info-row">
              <span class="info-row__label">Ends at</span>
              <span class="info-row__value">{formatDateTime(room.ends_at)}</span>
            </div>
          {:else}
            <div class="info-row">
              <span class="info-row__label">Ends at</span>
              <span class="info-row__value">open-ended</span>
            </div>
          {/if}
          {#if room.max_attempts !== undefined && room.max_attempts !== null}
            <div class="info-row">
              <span class="info-row__label">Max attempts</span>
              <span class="info-row__value">{room.max_attempts}</span>
            </div>
          {/if}
          <div class="info-row">
            <span class="info-row__label">Access</span>
            <span class="info-row__value">
              {#if room.has_password}<Icon name="lock" /> password protected{:else}public{/if}
            </span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Queue mode</span>
            <span class="info-row__value">{room.queue_mode.replaceAll('_', ' ')}</span>
          </div>
        </section>

        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>participants &amp; results</h2>
            {#if leaderboard}<span class="surface-panel__meta">{leaderboard.leaderboard.length} with results</span>{/if}
          </div>
          <div class="room-roster" aria-label="Room participants">
            {#if participants.length === 0}
              <p class="room-roster__empty">No participants are currently attached to this room.</p>
            {:else}
              {#each participants as participant (participant.user_id)}
                <div class="room-roster__row">
                  <span class="playlist-item__order">#{participant.slot + 1}</span>
                  <PlayerIdentity
                    user={participant.user}
                    href="/users/{participant.user_id}"
                    size={24}
                    showOnline
                  />
                  <span class="room-roster__meta">
                    {#if participant.team !== 'neutral'}
                      <span class="pill pill--soft">{participant.team} team</span>
                    {/if}
                    <span class="pill pill--{participant.readiness === 'ready' || participant.readiness === 'playing' ? 'playing' : 'idle'}">
                      {participant.readiness.replaceAll('-', ' ')}
                    </span>
                    {#if participant.mods.length > 0}
                      <span class="pill pill--soft">{participant.mods.join(' ')}</span>
                    {/if}
                    {#if !participant.connected}
                      <span class="pill pill--soft">disconnected</span>
                    {/if}
                  </span>
                </div>
              {/each}
            {/if}
          </div>
          {#if leaderboardError}
            <StatePanel kind="unavailable" title="Room results unavailable" description={leaderboardError} />
          {:else if !leaderboard}
            <StatePanel kind="loading" title="Loading results…" />
          {:else if leaderboard.leaderboard.length === 0}
            <StatePanel
              kind="empty"
              icon="users"
              title="No room scores yet"
              description="Submitted scores and participant results will appear here."
            />
          {:else}
            <div class="table-wrap">
              <table class="data-table room-results-table">
                <thead>
                  <tr>
                    <th style="width:40px">#</th>
                    <th>player</th>
                    <th class="is-num">score</th>
                    <th class="is-num">acc</th>
                    <th class="is-num">tries</th>
                  </tr>
                </thead>
                <tbody>
                  {#each leaderboard.leaderboard as entry (entry.user_id)}
                    <tr>
                      <td class="is-num">#{entry.position}</td>
                      <td>
                        <PlayerIdentity user={entry.user} href="/users/{entry.user.id}" size={22} showOnline />
                      </td>
                      <td class="is-num">{formatNumber(entry.total_score)}</td>
                      <td class="is-num">{formatPercent(entry.accuracy)}</td>
                      <td class="is-num">{entry.completed}/{entry.attempts}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </section>
      </div>
    </section>

    <section class="page-section" aria-labelledby="playlist-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="playlist-heading">playlist</h2>
          <p>Beatmaps queued in this room in play order.</p>
        </div>
      </div>
      {#if !room.playlist || room.playlist.length === 0}
        <StatePanel kind="empty" icon="music" title="Playlist is empty" description="No beatmaps are queued in this room." />
      {:else}
        <div class="playlist-list">
          {#each playlistView as { item, beatmap, href, cover } (item.id)}
            {#if href}
              <a class="playlist-item" {href}>
                <span class="playlist-item__cover">
                  {#if cover}
                    <img src={cover} alt="" loading="lazy" />
                  {:else}
                    <Icon name="music" />
                  {/if}
                </span>
                <span class="playlist-item__order">{item.playlist_order}</span>
                <span class="playlist-item__main">
                  <span class="playlist-item__title" title={beatmap?.version ?? `Beatmap #${item.beatmap_id}`}>
                    {beatmap ? `${beatmap.version}` : `Beatmap #${item.beatmap_id}`}
                  </span>
                  <span class="playlist-item__meta">
                    {#if beatmap?.beatmapset}
                      {beatmap.beatmapset.artist} – {beatmap.beatmapset.title}
                    {:else}
                      beatmap metadata unavailable
                    {/if}
                  </span>
                </span>
                <span class="playlist-item__side">
                  <RulesetIndicator ruleset={item.ruleset_id} />
                  {#if item.required_mods.length > 0}
                    <span class="pill pill--soft">req {item.required_mods.join(' ')}</span>
                  {/if}
                  {#if item.allowed_mods.length > 0}
                    <span class="pill pill--soft">allow {item.allowed_mods.join(' ')}</span>
                  {/if}
                  {#if item.freestyle}<span class="pill pill--soft">freestyle</span>{/if}
                  {#if item.expired}<span class="pill">expired</span>{/if}
                </span>
              </a>
            {:else}
              <div class="playlist-item">
                <span class="playlist-item__cover">
                  {#if cover}
                    <img src={cover} alt="" loading="lazy" />
                  {:else}
                    <Icon name="music" />
                  {/if}
                </span>
                <span class="playlist-item__order">{item.playlist_order}</span>
                <span class="playlist-item__main">
                  <span class="playlist-item__title">Beatmap #{item.beatmap_id}</span>
                  <span class="playlist-item__meta">beatmap metadata unavailable</span>
                </span>
                <span class="playlist-item__side">
                  <RulesetIndicator ruleset={item.ruleset_id} showLabel />
                </span>
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </section>

    <section class="page-section" aria-labelledby="history-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="history-heading">match history</h2>
          <p>Durable match results recorded by the multiplayer service, plus room events when available.</p>
        </div>
      </div>
      {#if matchesError}
        <StatePanel
          kind="unavailable"
          icon="clock-rotate-left"
          title="Match history unavailable"
          description={matchesError}
        />
      {:else if matches === null}
        <StatePanel kind="loading" title="Loading match history…" />
      {:else if matches.length === 0 && events?.events.length}
        <div class="surface-panel">
          <div class="playlist-list">
            {#each eventView as { event, user } (event.id)}
              <div class="playlist-item">
                <span class="playlist-item__order">{event.id}</span>
                <span class="playlist-item__main">
                  <span class="playlist-item__title">{event.event_type.replaceAll('_', ' ')}</span>
                  <span class="playlist-item__meta">
                    {formatDateTime(event.created_at)}
                    {#if event.playlist_item_id} · playlist item #{eventItemOrder[event.playlist_item_id] ?? event.playlist_item_id}{/if}
                  </span>
                </span>
                <span class="playlist-item__side">
                  {#if event.user_id}
                    {#if user}
                      <PlayerIdentity user={user} href="/users/{user.id}" size={20} />
                    {:else}
                      <span class="pill pill--soft">user #{event.user_id}</span>
                    {/if}
                  {/if}
                </span>
              </div>
            {/each}
          </div>
        </div>
      {:else if matches.length === 0}
        <StatePanel
          kind="unavailable"
          icon="clock-rotate-left"
          title="No match history recorded"
          description={historyNote ?? (room.type === 'playlists'
            ? 'No durable match results have been recorded for this playlist room yet.'
            : eventsUnavailable
              ? 'Room event history is not available for this room and no match results have been recorded yet.'
              : 'Matches appear here once a match has finished in this room.')}
        />
      {:else}
        <div class="match-list">
          {#each [...matches].reverse() as match (match.id)}
            <article class="surface-panel match-card">
              <div class="surface-panel__head">
                <h2>match #{match.id}</h2>
                <span class="surface-panel__meta">
                  {formatDateTime(match.started_at)}
                  {#if match.ended_at} → {formatDateTime(match.ended_at)}{/if}
                </span>
              </div>
              <div class="match-card__meta">
                <span class="pill pill--soft">{match.team_mode.replaceAll('_', ' ')}</span>
                <span class="pill pill--soft">{match.win_condition}</span>
                {#if match.beatmap_id}
                  <span class="surface-panel__meta">beatmap #{match.beatmap_id}</span>
                {/if}
                <span class="surface-panel__meta">{match.entries.length} players</span>
              </div>
              {#if match.entries.length === 0}
                <p class="field__hint">No per-player entries were recorded for this match.</p>
              {:else}
                <div class="table-wrap">
                  <table class="data-table room-results-table">
                    <thead>
                      <tr>
                        <th style="width:40px">#</th>
                        <th>player</th>
                        <th class="is-num">score</th>
                        <th class="is-num">acc</th>
                        <th class="is-num">combo</th>
                        <th class="is-num">misses</th>
                      </tr>
                    </thead>
                    <tbody>
                      {#each [...match.entries].sort((a, b) => a.placement - b.placement) as entry (entry.user_id)}
                        <tr>
                          <td class="is-num">#{entry.placement}</td>
                          <td>
                            {#if entry.user}
                              <PlayerIdentity user={entry.user} href="/users/{entry.user_id}" size={20} />
                            {:else}
                              <span class="surface-panel__meta">user #{entry.user_id}</span>
                            {/if}
                          </td>
                          <td class="is-num">{formatNumber(entry.score?.total_score)}</td>
                          <td class="is-num">{formatPercent(entry.score?.accuracy)}</td>
                          <td class="is-num">{entry.score ? `${entry.score.combo} / ${entry.score.max_combo}` : '—'}</td>
                          <td class="is-num">{entry.score?.misses ?? '—'}</td>
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              {/if}
            </article>
          {/each}
        </div>
      {/if}
    </section>
  {/if}
</main>

<style>
  .status-grid--spaced {
    margin-top: 14px;
  }

  .room-results-table td,
  .room-results-table th {
    padding: 6px 8px;
  }

  .room-roster {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 12px;
  }

  .room-roster__row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 6px 8px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .room-roster__row :global(.player-id) {
    flex: 1 1 160px;
  }

  .room-roster__meta {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .room-roster__empty {
    color: var(--l2);
    font-family: var(--font);
    font-size: 12px;
    font-weight: 600;
  }

  .playlist-item__cover {
    flex: none;
    width: 42px;
    height: 42px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--b3);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--l3);
  }

  .playlist-item__cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .playlist-item__cover :global(.icon) {
    width: 17px;
    height: 17px;
  }

  .match-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .match-card__meta {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-bottom: 8px;
  }

  .info-row__value :global(.player-id) {
    justify-content: flex-end;
  }

  .info-row__value :global(.icon) {
    display: inline-block;
    width: 11px;
    height: 11px;
    vertical-align: -1px;
  }
</style>
