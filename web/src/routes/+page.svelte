<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    type Beatmapset,
    type NewsPost,
    type RankingEntry,
    type Room,
    type Score,
    type StatusResponse,
    type UserCompact
  } from '$lib/api';
  import { session } from '$lib/auth';
  import {
    formatNumber,
    formatPp,
    formatRelative
  } from '$lib/format';
  import CommunityPage from '$lib/ui/layouts/CommunityPage.svelte';
  import Avatar from '$lib/ui/community/Avatar.svelte';
  import CountryFlag from '$lib/ui/community/CountryFlag.svelte';
  import NewsPreview from '$lib/ui/community/NewsPreview.svelte';
  import PlayerIdentity from '$lib/ui/community/PlayerIdentity.svelte';
  import BeatmapCard from '$lib/ui/gameplay/BeatmapCard.svelte';
  import GradeIndicator from '$lib/ui/gameplay/GradeIndicator.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  let status = $state<StatusResponse | null>(null);
  let statusError = $state<string | null>(null);
  let statusLoading = $state(true);

  let news = $state<NewsPost[]>([]);
  let newsError = $state<string | null>(null);
  let newsLoading = $state(true);

  let topPlayers = $state<RankingEntry[]>([]);
  let rankingsError = $state<string | null>(null);
  let rankingsLoading = $state(true);

  let rooms = $state<Room[]>([]);
  let roomsError = $state<string | null>(null);
  let roomsLoading = $state(true);

  let featured = $state<Beatmapset[]>([]);
  let featuredError = $state<string | null>(null);
  let featuredLoading = $state(true);

  let activity = $state<{ score: Score; user: UserCompact }[]>([]);
  let activityError = $state<string | null>(null);
  let activityLoading = $state(true);

  onMount(() => {
    loadStatus();
    loadNews();
    loadRankings();
    loadRooms();
    loadFeatured();
  });

  async function loadStatus() {
    statusLoading = true;
    statusError = null;
    try {
      status = await api.status();
    } catch (err) {
      statusError = err instanceof Error ? err.message : 'online count unavailable';
    } finally {
      statusLoading = false;
    }
  }

  async function loadNews() {
    newsLoading = true;
    newsError = null;
    try {
      news = (await api.news(3)).news_posts;
    } catch (err) {
      newsError = err instanceof Error ? err.message : 'failed to load news';
    } finally {
      newsLoading = false;
    }
  }

  async function loadRankings() {
    rankingsLoading = true;
    rankingsError = null;
    try {
      const response = await api.rankings('osu', 'performance', 1);
      topPlayers = response.ranking.slice(0, 8);
      await loadActivity(topPlayers);
    } catch (err) {
      rankingsError = err instanceof Error ? err.message : 'failed to load rankings';
      activityLoading = false;
    } finally {
      rankingsLoading = false;
    }
  }

  async function loadActivity(players: RankingEntry[]) {
    activityLoading = true;
    activityError = null;
    try {
      const candidates = players.filter((entry) => entry.user).slice(0, 5);
      const results = await Promise.allSettled(
        candidates.map((entry) => api.userScores(String(entry.user!.id), 'recent', 0, 2, 'osu'))
      );
      const rows: { score: Score; user: UserCompact }[] = [];
      results.forEach((result, index) => {
        if (result.status !== 'fulfilled') return;
        const entryUser = candidates[index]?.user;
        for (const score of result.value) {
          const user = score.user ?? entryUser;
          if (user) rows.push({ score, user });
        }
      });
      rows.sort((a, b) => {
        const ta = new Date(a.score.started_at ?? a.score.ended_at ?? 0).getTime();
        const tb = new Date(b.score.started_at ?? b.score.ended_at ?? 0).getTime();
        return tb - ta;
      });
      activity = rows.slice(0, 5);
    } catch (err) {
      activityError = err instanceof Error ? err.message : 'failed to load recent plays';
    } finally {
      activityLoading = false;
    }
  }

  async function loadRooms() {
    roomsLoading = true;
    roomsError = null;
    try {
      const [playlists, realtime] = await Promise.allSettled([
        api.rooms({ typeGroup: 'playlists', limit: 4 }),
        api.rooms({ typeGroup: 'realtime', limit: 4 })
      ]);
      if (playlists.status === 'rejected' && realtime.status === 'rejected') {
        throw playlists.reason;
      }
      rooms = [
        ...(playlists.status === 'fulfilled' ? playlists.value : []),
        ...(realtime.status === 'fulfilled' ? realtime.value : [])
      ].slice(0, 4);
    } catch (err) {
      roomsError = err instanceof Error ? err.message : 'failed to load rooms';
    } finally {
      roomsLoading = false;
    }
  }

  async function loadFeatured() {
    featuredLoading = true;
    featuredError = null;
    try {
      let response = await api.searchBeatmapsets('', 0, { status: 'leaderboard' });
      if (response.beatmapsets.length === 0) {
        response = await api.searchBeatmapsets('', 0);
      }
      featured = response.beatmapsets.slice(0, 4);
    } catch (err) {
      featuredError = err instanceof Error ? err.message : 'failed to load beatmaps';
    } finally {
      featuredLoading = false;
    }
  }

  function roomMeta(room: Room): string {
    const type =
      room.type === 'playlists'
        ? 'Playlist'
        : room.type === 'head_to_head'
          ? 'Head to head'
          : room.type === 'team_versus'
            ? 'Team versus'
            : room.type;
    return `${room.host.username} · ${type} · ${room.participant_count}/${room.max_participants} players · ${room.playlist.length} ${room.playlist.length === 1 ? 'map' : 'maps'}`;
  }

  function scoreTitle(score: Score): string {
    const set = score.beatmapset;
    return set ? `${set.artist} – ${set.title}` : `Beatmap #${score.beatmap_id}`;
  }

  const onlineFaces = $derived(
    topPlayers.filter((entry) => entry.user?.is_online && entry.user).slice(0, 6)
  );
</script>

<svelte:head>
  <title>Home — Nagoya</title>
</svelte:head>

<CommunityPage title="Nagoya" description="News, beatmaps, rankings, rooms and recent community plays.">
  {#snippet actions()}
    {#if statusLoading && !status}
      <span class="muted small">Checking online players…</span>
    {:else if status}
      <span class="online-summary">
        <span class="dot dot-online"></span>
        <span class="num">{formatNumber(status.online_users)}</span> players online
      </span>
    {:else if statusError}
      <span class="muted small">Online count unavailable</span>
    {/if}
  {/snippet}

  <div class="home-layout">
    <div class="home-main">
      <section class="section" aria-labelledby="home-news-title">
        <div class="section-head">
          <h2 id="home-news-title" class="section-title">News</h2>
          <a class="section-link" href="/news">All news</a>
        </div>

        {#if newsLoading && news.length === 0}
          <LoadingBlock label="Loading news" lines={3} />
        {:else if newsError && news.length === 0}
          <ErrorNotice message={newsError} onretry={loadNews} />
        {:else if news.length === 0}
          <EmptyState title="No announcements yet" hint="Operator-published news will appear here." />
        {:else}
          {#each news as post (post.id)}
            <NewsPreview {post} variant="compact" showReadMore={false} />
          {/each}
        {/if}
      </section>

      <section class="section" aria-labelledby="home-beatmaps-title">
        <div class="section-head">
          <h2 id="home-beatmaps-title" class="section-title">Beatmaps</h2>
          <a class="section-link" href="/beatmaps">Browse beatmaps</a>
        </div>

        {#if featuredLoading && featured.length === 0}
          <LoadingBlock label="Loading beatmaps" lines={3} />
        {:else if featuredError && featured.length === 0}
          <ErrorNotice message={featuredError} onretry={loadFeatured} />
        {:else if featured.length === 0}
          <EmptyState title="No beatmaps available" hint="The beatmap provider returned no content." />
        {:else}
          <div class="home-beatmap-grid">
            {#each featured as set (set.id)}
              <BeatmapCard set={set} variant="compact" maxDifficulties={2} />
            {/each}
          </div>
        {/if}
      </section>

      <section class="section" aria-labelledby="home-activity-title">
        <div class="section-head">
          <h2 id="home-activity-title" class="section-title">Recent plays</h2>
          <a class="section-link" href="/rankings">Rankings</a>
        </div>

        {#if activityLoading && activity.length === 0}
          <LoadingBlock label="Loading recent plays" lines={3} />
        {:else if activityError && activity.length === 0}
          <ErrorNotice message={activityError} onretry={loadRankings} />
        {:else if activity.length === 0}
          <EmptyState title="No recent plays yet" hint="Public recent scores from ranked players appear here." />
        {:else}
          <div class="play-list">
            {#each activity as item (item.score.id)}
              <div class="play-row">
                <Avatar name={item.user.username} id={item.user.id} size="sm" online={item.user.is_online} />
                <div class="play-row__body">
                  <span class="play-row__line">
                    <a href="/users/{item.user.id}">{item.user.username}</a>
                    on
                    <a href="/beatmaps/{item.score.beatmapset?.id ?? item.score.beatmap_id}">
                      {scoreTitle(item.score)}
                    </a>
                  </span>
                  <span class="play-row__meta">
                    {#if item.score.beatmap}
                      {item.score.beatmap.version} ·
                    {/if}
                    {formatRelative(item.score.started_at ?? item.score.ended_at)}
                  </span>
                </div>
                <GradeIndicator rank={item.score.rank} />
                <span class="play-row__pp num">{formatPp(item.score.pp)} pp</span>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    </div>

    <aside class="home-side">
      <section class="side-section" aria-labelledby="home-online-title">
        <div class="section-head">
          <h2 id="home-online-title" class="section-title">Online now</h2>
          <a class="section-link" href="/rankings">Rankings</a>
        </div>
        {#if onlineFaces.length > 0}
          <div class="online-faces">
            {#each onlineFaces as entry (entry.user!.id)}
              <a href="/users/{entry.user!.id}" title={entry.user!.username}>
                <Avatar name={entry.user!.username} id={entry.user!.id} size="sm" />
              </a>
            {/each}
            <span class="online-faces__note">
              {status ? `${formatNumber(status.online_users)} online` : ''} · ranked players
            </span>
          </div>
        {:else}
          <p class="muted small side-note">No ranked players are online right now.</p>
        {/if}
      </section>

      <section class="side-section" aria-labelledby="home-rankings-title">
        <div class="section-head">
          <h2 id="home-rankings-title" class="section-title">Top players</h2>
          <a class="section-link" href="/rankings">All</a>
        </div>

        {#if rankingsLoading && topPlayers.length === 0}
          <LoadingBlock label="Loading rankings" lines={3} />
        {:else if rankingsError && topPlayers.length === 0}
          <ErrorNotice message={rankingsError} onretry={loadRankings} />
        {:else if topPlayers.length === 0}
          <p class="muted small side-note">No ranked players yet.</p>
        {:else}
          <ol class="rank-list">
            {#each topPlayers as entry, index (entry.user?.id ?? index)}
              <li class="rank-row">
                <span class="rank-row__pos num">{entry.global_rank ?? index + 1}</span>
                {#if entry.user}
                  <PlayerIdentity user={entry.user} size="xs" showMeta={false} />
                  {#if entry.user.country}
                    <CountryFlag code={entry.user.country.code} name={entry.user.country.name} />
                  {/if}
                {:else}
                  <span class="muted small">Unknown</span>
                {/if}
                <span class="rank-row__pp num">{formatPp(entry.pp)}</span>
              </li>
            {/each}
          </ol>
        {/if}
      </section>

      <section class="side-section" aria-labelledby="home-rooms-title">
        <div class="section-head">
          <h2 id="home-rooms-title" class="section-title">Multiplayer rooms</h2>
          <a class="section-link" href="/multiplayer">All</a>
        </div>

        {#if roomsLoading && rooms.length === 0}
          <LoadingBlock label="Loading rooms" lines={2} />
        {:else if roomsError && rooms.length === 0}
          <ErrorNotice message={roomsError} onretry={loadRooms} />
        {:else if rooms.length === 0}
          <p class="muted small side-note">No public rooms are open right now.</p>
        {:else}
          <div class="room-list">
            {#each rooms as room (room.id)}
              <a class="room-row" href="/multiplayer/{room.id}">
                <span class="room-row__title">
                  <span class={`dot${room.status === 'playing' ? ' dot-online' : ''}`}></span>
                  <strong class="truncate">{room.name}</strong>
                </span>
                <span class="room-row__meta">{roomMeta(room)}</span>
              </a>
            {/each}
          </div>
        {/if}
      </section>

      <section class="side-section account-section" aria-labelledby="home-account-title">
        {#if $session.loaded && $session.user}
          <div class="account-row">
            <Avatar name={$session.user.username} id={$session.user.id} size="sm" online={$session.user.is_online} />
            <div class="account-row__body">
              <span id="home-account-title" class="account-row__name">{$session.user.username}</span>
              <span class="muted tiny">
                {#if $session.user.is_admin}Administrator{:else if $session.user.is_moderator}Moderator{:else}Signed in{/if}
              </span>
            </div>
          </div>
          <div class="btn-group">
            <Button href="/users/{$session.user.id}" variant="secondary" size="sm">Profile</Button>
            <Button href="/settings" variant="secondary" size="sm">Settings</Button>
            {#if $session.user.is_moderator}
              <Button href="/mod" variant="secondary" size="sm">Moderation</Button>
            {/if}
          </div>
        {:else if $session.loaded}
          <p class="muted small side-note" id="home-account-title">
            Log in to manage your profile, country and sessions.
          </p>
          <div class="btn-group">
            <Button href="/login" variant="primary" size="sm">Log in</Button>
            <Button href="/register" variant="secondary" size="sm">Register</Button>
          </div>
        {:else}
          <LoadingBlock label="Checking session" lines={2} />
        {/if}
      </section>
    </aside>
  </div>
</CommunityPage>

<style>
  .online-summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-soft);
    font-size: 13px;
  }

  .home-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 312px;
    gap: 36px;
    align-items: start;
  }

  .home-main,
  .home-side {
    min-width: 0;
  }

  .home-side {
    display: grid;
    gap: 22px;
  }

  .side-section .section-head {
    margin-bottom: 10px;
  }

  .home-beatmap-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 24px;
  }

  .play-list {
    display: grid;
  }

  .play-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 10px;
    padding: 9px 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .play-row:last-child {
    border-bottom: 0;
  }

  .play-row__body {
    display: grid;
    gap: 1px;
    min-width: 0;
  }

  .play-row__line {
    overflow: hidden;
    color: var(--ink-soft);
    font-size: 13px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .play-row__line a {
    color: var(--ink);
    font-weight: 500;
  }

  .play-row__meta {
    color: var(--muted);
    font-size: 12px;
  }

  .play-row__pp {
    min-width: 48px;
    color: var(--gold);
    font-size: 12px;
    font-weight: 600;
    text-align: right;
  }

  .online-faces {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .online-faces__note,
  .side-note {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .online-faces__note {
    margin-left: 2px;
  }

  .rank-list {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rank-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .rank-row:last-child {
    border-bottom: 0;
  }

  .rank-row__pos {
    width: 18px;
    color: var(--muted);
    font-size: 12px;
    text-align: right;
  }

  .rank-row :global(.player-identity) {
    flex: 1;
    min-width: 0;
  }

  .rank-row__pp {
    width: 46px;
    color: var(--gold);
    font-size: 12px;
    font-weight: 600;
    text-align: right;
  }

  .room-list {
    display: grid;
  }

  .room-row {
    display: grid;
    gap: 2px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line-soft);
    color: var(--ink);
  }

  .room-row:last-child {
    border-bottom: 0;
  }

  .room-row:hover {
    color: var(--ink);
  }

  .room-row__title {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-size: 13px;
    font-weight: 500;
  }

  .room-row:hover .room-row__title strong {
    color: var(--accent-strong);
  }

  .room-row__meta {
    color: var(--muted);
    font-size: 12px;
  }

  .account-section {
    display: grid;
    gap: 9px;
  }

  .account-row {
    display: flex;
    align-items: center;
    gap: 9px;
  }

  .account-row__body {
    display: grid;
  }

  .account-row__name {
    color: var(--ink);
    font-size: 13px;
    font-weight: 600;
  }

  @media (max-width: 960px) {
    .home-layout {
      grid-template-columns: 1fr;
      gap: 28px;
    }

    .home-side {
      grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
      align-items: start;
    }
  }

  @media (max-width: 720px) {
    .home-beatmap-grid {
      grid-template-columns: 1fr;
    }
  }

  @media (max-width: 520px) {
    .play-row {
      grid-template-columns: auto minmax(0, 1fr) auto auto;
      gap: 4px 9px;
    }
  }
</style>
