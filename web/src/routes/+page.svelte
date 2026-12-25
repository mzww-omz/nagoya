<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Beatmapset, type NewsPost, type RankingsResponse, type Room, type StatusResponse } from '$lib/api';
  import { formatNumber, formatPp } from '$lib/format';
  import BeatmapCard from '$lib/components/BeatmapCard.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import NewsCard from '$lib/components/NewsCard.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import PlayerIdentity from '$lib/components/PlayerIdentity.svelte';
  import RoomCard from '$lib/components/RoomCard.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let status = $state<StatusResponse | null>(null);
  let statusError = $state<string | null>(null);
  let news = $state<NewsPost[]>([]);
  let newsError = $state<string | null>(null);
  let rooms = $state<Room[]>([]);
  let roomsError = $state<string | null>(null);
  let rankings = $state<RankingsResponse | null>(null);
  let rankingsError = $state<string | null>(null);
  let beatmaps = $state<Beatmapset[]>([]);
  let beatmapsError = $state<string | null>(null);
  let beatmapsUnavailable = $state(false);
  let loading = $state(true);

  onMount(async () => {
    const [statusResult, newsResult, roomsResult, rankingsResult, beatmapsResult] =
      await Promise.allSettled([
        api.status(),
        api.news(4),
        api.rooms({ mode: 'active', type_group: 'playlists', limit: 20 }),
        api.rankings('osu', 'performance', 1),
        api.searchBeatmapsets({ status: 'ranked', sort: 'ranked' })
      ]);

    if (statusResult.status === 'fulfilled') status = statusResult.value;
    else statusError = statusResult.reason instanceof Error ? statusResult.reason.message : 'status unavailable';

    if (newsResult.status === 'fulfilled') news = newsResult.value.news_posts;
    else newsError = newsResult.reason instanceof Error ? newsResult.reason.message : 'news unavailable';

    if (roomsResult.status === 'fulfilled') rooms = roomsResult.value;
    else roomsError = roomsResult.reason instanceof Error ? roomsResult.reason.message : 'rooms unavailable';

    if (rankingsResult.status === 'fulfilled') rankings = rankingsResult.value;
    else rankingsError = rankingsResult.reason instanceof Error ? rankingsResult.reason.message : 'rankings unavailable';

    if (beatmapsResult.status === 'fulfilled') {
      beatmaps = [...beatmapsResult.value.beatmapsets]
        .sort((a, b) => {
          const at = a.ranked_date ? Date.parse(a.ranked_date) : 0;
          const bt = b.ranked_date ? Date.parse(b.ranked_date) : 0;
          return bt - at || a.id - b.id;
        })
        .slice(0, 6);
    } else {
      const reason = beatmapsResult.reason;
      beatmapsUnavailable = (reason as { status?: number })?.status === 404;
      beatmapsError = reason instanceof Error ? reason.message : 'beatmaps unavailable';
    }
    loading = false;
  });

  const topPlayers = $derived(rankings?.ranking.slice(0, 5) ?? []);
  const onlineTop = $derived(topPlayers.filter((entry) => entry.user?.is_online).length);
  const activeRooms = $derived(rooms.slice(0, 4));
  const roomPlayers = $derived(rooms.reduce((sum, room) => sum + room.participant_count, 0));
</script>

<svelte:head>
  <title>Nagoya — Home</title>
</svelte:head>

<PageHeader title="home" icon="home">
  {#snippet actions()}
    <a class="btn btn--secondary btn--sm" href="/status"><Icon name="status" /> status</a>
    {#if status}
      <span class="pill pill--soft">{formatNumber(status.online_users)} online</span>
    {/if}
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  <section class="page-section" aria-labelledby="pulse-heading">
    <div class="page-section__head">
      <div class="section-head">
        <h2 id="pulse-heading">online community</h2>
        <p>Live server presence, open rooms and ranked players.</p>
      </div>
    </div>
    {#if statusError && roomsError && rankingsError}
      <StatePanel kind="unavailable" title="Community data is unavailable" description={statusError} />
    {:else}
      <div class="stat-strip stat-strip--accent">
        <div class="stat-strip__item">
          <span class="stat-strip__value">{status ? formatNumber(status.online_users) : '—'}</span>
          <span class="stat-strip__label">players online now</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{loading ? '—' : formatNumber(rooms.length)}</span>
          <span class="stat-strip__label">active rooms</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{rankings ? formatNumber(rankings.total) : '—'}</span>
          <span class="stat-strip__label">ranked players</span>
        </div>
        <div class="stat-strip__item">
          <span class="stat-strip__value">{loading ? '—' : formatNumber(roomPlayers)}</span>
          <span class="stat-strip__label">players in rooms</span>
        </div>
      </div>
    {/if}
  </section>

  <section class="page-section">
    <div class="home-grid">
      <div class="stack">
        <div class="page-section__head">
          <div class="section-head">
            <h2>news</h2>
            <p>Announcements published by the Nagoya team.</p>
          </div>
          <a class="page-section__link" href="/news">all news →</a>
        </div>
        {#if newsError}
          <StatePanel kind="error" title="News could not be loaded" description={newsError} />
        {:else if loading}
          <StatePanel kind="loading" title="Loading news…" description="Fetching the latest announcements." />
        {:else if news.length === 0}
          <StatePanel
            kind="empty"
            icon="news"
            title="No news published yet"
            description="Operator announcements will appear here once published."
          />
        {:else}
          <div class="news-list">
            {#each news as post, index (post.id)}
              <NewsCard {post} feature={index === 0} />
            {/each}
          </div>
        {/if}
      </div>

      <aside class="stack" aria-label="Community activity">
        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>community activity</h2>
            <span class="surface-panel__meta">{status ? `${formatNumber(status.online_users)} online` : 'live'}</span>
          </div>
          {#if status}
            <div class="info-row">
              <span class="info-row__label">Players online</span>
              <span class="info-row__value">{formatNumber(status.online_users)}</span>
            </div>
          {/if}
          <div class="info-row">
            <span class="info-row__label">Top players online</span>
            <span class="info-row__value">{rankings ? `${onlineTop} of ${topPlayers.length}` : '—'}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Active rooms</span>
            <span class="info-row__value">{loading ? '—' : formatNumber(rooms.length)}</span>
          </div>
          <div class="info-row">
            <span class="info-row__label">Latest announcements</span>
            <span class="info-row__value">{loading ? '—' : formatNumber(news.length)}</span>
          </div>
          <div class="row-actions">
            <a class="btn btn--secondary btn--sm" href="/multiplayer"><Icon name="community" /> rooms</a>
            <a class="btn btn--secondary btn--sm" href="/news"><Icon name="news" /> news</a>
          </div>
        </section>

        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>top players</h2>
            <a class="page-section__link" href="/rankings">rankings →</a>
          </div>
          {#if rankingsError}
            <StatePanel kind="unavailable" title="Rankings unavailable" description={rankingsError} />
          {:else if loading}
            <StatePanel kind="loading" title="Loading rankings…" />
          {:else if topPlayers.length === 0}
            <StatePanel kind="empty" title="No ranked players yet" description="Players appear once ranked scores are submitted." />
          {:else}
            <div class="stack stack--sm">
              {#each topPlayers as entry, index (entry.user?.id ?? index)}
                <div class="info-row">
                  <span class="player-rank-line">
                    <span class="player-rank-line__rank">#{formatNumber(entry.global_rank ?? index + 1)}</span>
                    <PlayerIdentity user={entry.user} href={entry.user ? `/users/${entry.user.id}` : null} size={22} showOnline />
                  </span>
                  <span class="info-row__value">{formatPp(entry.pp)} <small>pp</small></span>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      </aside>
    </div>
  </section>

  <section class="page-section" aria-labelledby="beatmaps-heading">
    <div class="page-section__head">
      <div class="section-head">
        <h2 id="beatmaps-heading">recently ranked beatmaps</h2>
        <p>Ranked beatmapsets available from the configured content provider.</p>
      </div>
      <a class="page-section__link" href="/beatmaps">browse beatmaps →</a>
    </div>
    {#if beatmapsError}
      <StatePanel
        kind={beatmapsUnavailable ? 'unavailable' : 'error'}
        icon="map"
        title={beatmapsUnavailable ? 'Beatmap browsing is not configured' : 'Beatmaps could not be loaded'}
        description={beatmapsUnavailable
          ? 'This server has no beatmap content provider enabled. Beatmap search and details will stay unavailable until an operator configures one.'
          : beatmapsError}
      />
    {:else if loading}
      <div class="card-grid">
        {#each Array(4) as _, index (index)}
          <div class="surface-panel surface-panel--soft" aria-hidden="true">&nbsp;</div>
        {/each}
      </div>
    {:else if beatmaps.length === 0}
      <StatePanel
        kind="empty"
        icon="map"
        title="No ranked beatmapsets yet"
        description="Beatmapsets will appear here once the content provider serves ranked sets."
        actionLabel="Open beatmap browser"
        href="/beatmaps"
      />
    {:else}
      <div class="beatmap-grid">
        {#each beatmaps as beatmapset (beatmapset.id)}
          <BeatmapCard {beatmapset} />
        {/each}
      </div>
    {/if}
  </section>

  <section class="page-section" aria-labelledby="rooms-heading">
    <div class="page-section__head">
      <div class="section-head">
        <h2 id="rooms-heading">active multiplayer rooms</h2>
        <p>Open playlist rooms created from osu!lazer.</p>
      </div>
      <a class="page-section__link" href="/multiplayer">all rooms →</a>
    </div>
    {#if roomsError}
      <StatePanel kind="error" title="Rooms could not be loaded" description={roomsError} />
    {:else if loading}
      <StatePanel kind="loading" title="Loading active rooms…" />
    {:else if activeRooms.length === 0}
      <StatePanel
        kind="empty"
        icon="community"
        title="No active rooms right now"
        description="Rooms created in osu!lazer appear here while they are open."
        actionLabel="Browse room discovery"
        href="/multiplayer"
      />
    {:else}
      <div class="room-list">
        {#each activeRooms as room (room.id)}
          <RoomCard {room} />
        {/each}
      </div>
    {/if}
  </section>
</main>

<style>
  .player-rank-line {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .player-rank-line__rank {
    flex: none;
    width: 26px;
    color: var(--l2);
    font-family: var(--font-display);
    font-size: 11.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .info-row__value small {
    margin-left: 1px;
    color: var(--l1);
    font-family: var(--font);
    font-size: 10.5px;
    font-weight: 700;
  }
</style>
