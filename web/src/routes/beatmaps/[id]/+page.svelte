<script lang="ts">
  import { page } from '$app/state';
  import { api, type Beatmap, type Beatmapset, type BeatmapScoresResponse } from '$lib/api';
  import { session } from '$lib/auth';
  import {
    formatDate,
    formatLength,
    formatNumber,
    formatPercent,
    formatPp,
    formatStars,
    rulesetLabel,
    statusLabel,
    statusTone
  } from '$lib/format';
  import BeatmapCover from '$lib/ui/gameplay/BeatmapCover.svelte';
  import DifficultySelector from '$lib/ui/gameplay/DifficultySelector.svelte';
  import GradeIndicator from '$lib/ui/gameplay/GradeIndicator.svelte';
  import ModIndicator from '$lib/ui/gameplay/ModIndicator.svelte';
  import ScoreTable from '$lib/ui/gameplay/ScoreTable.svelte';
  import Breadcrumbs from '$lib/ui/navigation/Breadcrumbs.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';
  import Pill from '$lib/ui/foundation/Pill.svelte';

  let set = $state<Beatmapset | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let loadedId = -1;

  let selectedId = $state<number | null>(null);
  let boardState = $state<'idle' | 'loading' | 'ready' | 'error' | 'auth' | 'unranked'>('idle');
  let board = $state<BeatmapScoresResponse | null>(null);
  let boardError = $state<string | null>(null);
  let boardSeq = 0;

  const beatmaps = $derived(set?.beatmaps ?? []);
  const activeBeatmap = $derived<Beatmap | null>(
    beatmaps.find((beatmap) => beatmap.id === selectedId) ?? beatmaps[0] ?? null
  );
  const statusIsRankedLike = $derived(
    set ? ['ranked', 'approved', 'qualified', 'loved'].includes(set.status) : false
  );
  const tags = $derived(
    set?.tags
      ? set.tags
          .split(/\s+/)
          .map((tag) => tag.trim())
          .filter(Boolean)
      : []
  );

  $effect(() => {
    const id = Number(page.params.id);
    if (!Number.isFinite(id) || id === loadedId) return;
    loadedId = id;
    loadSet(id);
  });

  $effect(() => {
    const beatmap = activeBeatmap;
    const authLoaded = $session.loaded;
    const signedIn = Boolean($session.user);
    const currentSet = set;
    if (!currentSet || !authLoaded) return;
    if (!beatmap || !statusIsRankedLike) {
      boardState = 'unranked';
      board = null;
      boardError = null;
      return;
    }
    if (!signedIn) {
      boardState = 'auth';
      board = null;
      boardError = null;
      return;
    }
    loadLeaderboard(beatmap.id);
  });

  async function loadSet(id: number) {
    loading = true;
    error = null;
    set = null;
    board = null;
    boardState = 'idle';
    boardError = null;
    const diffParam = Number(page.url.searchParams.get('diff'));
    selectedId = Number.isFinite(diffParam) && diffParam > 0 ? diffParam : null;
    try {
      const response = await api.beatmapset(id);
      set = response;
      const valid = response.beatmaps?.some((beatmap) => beatmap.id === selectedId);
      if (!valid) {
        selectedId = response.beatmaps?.[0]?.id ?? null;
        syncDiffUrl(selectedId);
      }
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load the beatmapset';
    } finally {
      loading = false;
    }
  }

  function syncDiffUrl(id: number | null) {
    if (!id) return;
    const url = new URL(location.href);
    url.searchParams.set('diff', String(id));
    history.replaceState(history.state, '', `${url.pathname}${url.search}`);
  }

  function selectDifficulty(id: number) {
    if (id === selectedId) return;
    selectedId = id;
    syncDiffUrl(id);
  }

  async function loadLeaderboard(beatmapId: number) {
    const seq = ++boardSeq;
    boardState = 'loading';
    boardError = null;
    try {
      const response = await api.beatmapScores(
        beatmapId,
        50,
        activeBeatmap ? (activeBeatmap.mode as 'osu' | 'taiko' | 'fruits' | 'mania') : undefined
      );
      if (seq !== boardSeq) return;
      board = response;
      boardState = 'ready';
    } catch (err) {
      if (seq !== boardSeq) return;
      board = null;
      boardError = err instanceof Error ? err.message : 'failed to load leaderboard';
      boardState = 'error';
    }
  }

  function num(value: number | undefined | null, digits = 1): string {
    if (value === null || value === undefined) return '—';
    return value.toFixed(digits);
  }
</script>

<svelte:head>
  <title>{set ? `${set.artist} – ${set.title} — Nagoya` : 'Beatmapset — Nagoya'}</title>
</svelte:head>

<div class="beatmap-breadcrumbs">
  <Breadcrumbs
    items={[
      { label: 'Beatmaps', href: '/beatmaps' },
      ...(activeBeatmap ? [{ label: activeBeatmap.version }] : [])
    ]}
  />
</div>

{#if error}
  <ErrorNotice message={error} onretry={() => loadSet(Number(page.params.id))} />
  <p><Button href="/beatmaps" variant="secondary" size="sm">Back to beatmaps</Button></p>
{:else if loading && !set}
  <LoadingBlock label="Loading beatmapset" lines={6} />
{:else if set}
  <section class="set-header">
    <BeatmapCover title={set.title} artist={set.artist} id={set.id} size="lg" />

    <div class="set-header__main">
      <div class="set-header__title-row">
        <h1 class="set-title">
          <span class="set-title__artist">{set.artist}</span> – {set.title}
        </h1>
        <Pill tone={statusTone(set.status)}>{statusLabel(set.status)}</Pill>
      </div>

      <p class="set-subtitle">
        mapped by <a href="/users/{encodeURIComponent(set.creator)}">{set.creator}</a>
      </p>

      <dl class="set-meta">
        <div>
          <dt>BPM</dt>
          <dd class="num">{set.bpm ? formatNumber(Math.round(set.bpm)) : '—'}</dd>
        </div>
        <div>
          <dt>Difficulties</dt>
          <dd class="num">{beatmaps.length}</dd>
        </div>
        <div>
          <dt>Favourites</dt>
          <dd class="num">{formatNumber(set.favourite_count ?? 0)}</dd>
        </div>
        <div>
          <dt>Submitted</dt>
          <dd class="num">{formatDate(set.submitted_date)}</dd>
        </div>
        <div>
          <dt>Ranked</dt>
          <dd class="num">{formatDate(set.ranked_date)}</dd>
        </div>
        {#if set.source}
          <div>
            <dt>Source</dt>
            <dd>{set.source}</dd>
          </div>
        {/if}
      </dl>

      {#if tags.length > 0}
        <p class="set-tags">{tags.slice(0, 16).join(' · ')}</p>
      {/if}
    </div>
  </section>

  <div class="detail-grid">
    <div class="detail-main">
      <section class="section" aria-labelledby="difficulty-title">
        <div class="section-head">
          <h2 id="difficulty-title" class="section-title">Difficulties</h2>
          <span class="muted tiny">
            {beatmaps.length} {beatmaps.length === 1 ? 'difficulty' : 'difficulties'}
          </span>
        </div>

        {#if beatmaps.length === 0}
          <EmptyState title="No difficulties listed" hint="The beatmap provider returned a set without difficulty data." />
        {:else}
          <DifficultySelector
            {beatmaps}
            value={selectedId}
            onchange={selectDifficulty}
            label={`Difficulties in ${set.artist} – ${set.title}`}
          />
        {/if}
      </section>

      {#if activeBeatmap}
        <section class="section" aria-labelledby="stats-title">
          <div class="section-head">
            <h2 id="stats-title" class="section-title">Difficulty statistics</h2>
            <span class="muted tiny">{activeBeatmap.version}</span>
          </div>

          <dl class="stats-grid">
            <div><dt>Stars</dt><dd class="num">{formatStars(activeBeatmap.difficulty_rating)}</dd></div>
            <div><dt>Mode</dt><dd>{rulesetLabel(activeBeatmap.mode)}</dd></div>
            <div><dt>Length</dt><dd class="num">{formatLength(activeBeatmap.total_length)}</dd></div>
            <div><dt>Hit length</dt><dd class="num">{formatLength(activeBeatmap.hit_length)}</dd></div>
            <div><dt>BPM</dt><dd class="num">{activeBeatmap.bpm ? Math.round(activeBeatmap.bpm) : '—'}</dd></div>
            <div><dt>CS</dt><dd class="num">{num(activeBeatmap.cs)}</dd></div>
            <div><dt>AR</dt><dd class="num">{num(activeBeatmap.ar)}</dd></div>
            <div><dt>OD</dt><dd class="num">{num(activeBeatmap.accuracy)}</dd></div>
            <div><dt>HP</dt><dd class="num">{num(activeBeatmap.drain)}</dd></div>
            {#if activeBeatmap.count_circles !== undefined}
              <div><dt>Circles</dt><dd class="num">{activeBeatmap.count_circles}</dd></div>
            {/if}
            {#if activeBeatmap.count_sliders !== undefined}
              <div><dt>Sliders</dt><dd class="num">{activeBeatmap.count_sliders}</dd></div>
            {/if}
            {#if activeBeatmap.count_spinners !== undefined}
              <div><dt>Spinners</dt><dd class="num">{activeBeatmap.count_spinners}</dd></div>
            {/if}
          </dl>
        </section>

        <section class="section" aria-labelledby="leaderboard-title">
          <div class="section-head">
            <h2 id="leaderboard-title" class="section-title">Leaderboard</h2>
            {#if boardState === 'ready' && board?.score_count !== undefined}
              <span class="muted tiny num">{formatNumber(board.score_count)} scores</span>
            {/if}
          </div>

          {#if boardState === 'loading'}
            <LoadingBlock label="Loading leaderboard" lines={4} />
          {:else if boardState === 'error'}
            <ErrorNotice
              message={boardError ?? 'failed to load leaderboard'}
              onretry={() => activeBeatmap && loadLeaderboard(activeBeatmap.id)}
            />
          {:else if boardState === 'auth'}
            <EmptyState title="Sign in to view the leaderboard" hint="Beatmap leaderboards require an authenticated Nagoya session.">
              <Button href="/login" variant="primary" size="sm">Log in</Button>
            </EmptyState>
          {:else if boardState === 'unranked'}
            <EmptyState
              title="No leaderboard for this difficulty"
              hint={`${statusLabel(set.status)} beatmaps do not have ranked leaderboards on this server.`}
            />
          {:else if board?.user_score}
            <div class="personal-best">
              <div class="personal-best__main">
                <span class="meta-label">Your best</span>
                <span class="num">
                  {board.user_score.position ? `#${board.user_score.position}` : 'Unranked position'}
                </span>
              </div>
              <GradeIndicator rank={board.user_score.score.rank} />
              <span class="num">{formatPercent(board.user_score.score.accuracy)}</span>
              <span class="num personal-best__pp">{formatPp(board.user_score.score.pp)} pp</span>
              <ModIndicator mods={board.user_score.score.mods} emptyText="" />
            </div>
          {/if}

          {#if boardState === 'ready' && board}
            <ScoreTable
              scores={board.scores}
              showPosition
              showUser
              showBeatmap={false}
              contextSet={set}
              contextBeatmap={activeBeatmap}
              emptyText="No scores on this leaderboard yet."
            />
          {/if}
        </section>
      {/if}
    </div>

    <aside class="detail-rail">
      <section class="side-section">
        <h2 class="section-title">About this set</h2>
        <dl class="kv">
          <dt>Artist</dt>
          <dd>{set.artist}</dd>
          <dt>Title</dt>
          <dd>{set.title}</dd>
          <dt>Mapper</dt>
          <dd><a href="/users/{encodeURIComponent(set.creator)}">{set.creator}</a></dd>
          <dt>Status</dt>
          <dd>{statusLabel(set.status)}</dd>
          {#if set.last_updated}
            <dt>Updated</dt>
            <dd class="num">{formatDate(set.last_updated)}</dd>
          {/if}
        </dl>
      </section>

      {#if activeBeatmap}
        <section class="side-section">
          <h2 class="section-title">Selected difficulty</h2>
          <dl class="kv">
            <dt>Version</dt>
            <dd>{activeBeatmap.version}</dd>
            <dt>Status</dt>
            <dd>{statusLabel(activeBeatmap.status)}</dd>
          </dl>
        </section>

        <details class="tech-details">
          <summary>Technical details</summary>
          <dl class="kv">
            <dt>Beatmap ID</dt>
            <dd class="num">{activeBeatmap.id}</dd>
            <dt>Set ID</dt>
            <dd class="num">{set.id}</dd>
            {#if activeBeatmap.checksum}
              <dt>Checksum</dt>
              <dd class="mono checksum">{activeBeatmap.checksum}</dd>
            {/if}
          </dl>
        </details>
      {/if}

      <Button href="/beatmaps" variant="secondary" size="sm">← All beatmaps</Button>
    </aside>
  </div>
{/if}

<style>
  .beatmap-breadcrumbs {
    margin-bottom: var(--space-4);
  }

  .set-header {
    display: flex;
    gap: var(--space-5);
    padding-bottom: var(--space-5);
    margin-bottom: var(--space-5);
    border-bottom: 1px solid var(--line);
  }

  .set-header__main {
    flex: 1;
    min-width: 0;
  }

  .set-header__title-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .set-title {
    margin: 0;
    font-size: clamp(24px, 2.8vw, 30px);
    line-height: 1.2;
  }

  .set-title__artist {
    color: var(--ink-soft);
    font-weight: 400;
  }

  .set-subtitle {
    margin: 5px 0 12px;
    color: var(--muted);
    font-size: 13px;
  }

  .set-subtitle a {
    color: var(--ink-soft);
  }

  .set-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 22px;
    margin: 0 0 10px;
  }

  .set-meta div {
    display: grid;
    gap: 1px;
  }

  .set-meta dt {
    color: var(--muted);
    font-size: 12px;
  }

  .set-meta dd {
    margin: 0;
    color: var(--ink);
    font-size: 13px;
    font-weight: 500;
  }

  .set-tags {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .detail-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: 32px;
    align-items: start;
  }

  .detail-main {
    min-width: 0;
  }

  .detail-rail {
    display: grid;
    gap: 18px;
  }

  .side-section {
    display: grid;
    gap: 8px;
  }

  .side-section .section-title {
    margin: 0;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .stats-grid {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 0;
    margin: 0;
    border-top: 1px solid var(--line);
  }

  .stats-grid > div {
    display: grid;
    gap: 2px;
    padding: 10px 12px 10px 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .stats-grid > div:nth-last-child(-n + 6) {
    border-bottom: 0;
  }

  .stats-grid dt {
    color: var(--muted);
    font-size: 12px;
  }

  .stats-grid dd {
    margin: 0;
    color: var(--ink);
    font-size: 14px;
    font-weight: 600;
  }

  .personal-best {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 16px;
    margin-bottom: var(--space-3);
    padding: 10px 12px;
    border: 1px solid var(--accent-line);
    border-radius: var(--radius);
    background: var(--accent-soft);
    font-size: 13px;
  }

  .personal-best__main {
    display: grid;
    gap: 1px;
    margin-right: auto;
  }

  .personal-best__pp {
    color: var(--gold);
    font-weight: 600;
  }

  .checksum {
    overflow-wrap: anywhere;
  }

  @media (max-width: 920px) {
    .detail-grid {
      grid-template-columns: 1fr;
      gap: 26px;
    }

    .detail-rail {
      grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
      align-items: start;
    }

    .stats-grid {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }

    .stats-grid > div:nth-last-child(-n + 6) {
      border-bottom: 1px solid var(--line-soft);
    }

    .stats-grid > div:nth-last-child(-n + 4) {
      border-bottom: 0;
    }
  }

  @media (max-width: 640px) {
    .set-header {
      flex-direction: column;
      gap: 14px;
    }

    .set-header :global(.cover--lg) {
      width: 76px;
      height: 76px;
    }

    .set-header__title-row {
      flex-direction: column;
      gap: 6px;
    }

    .stats-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    .stats-grid > div:nth-last-child(-n + 4) {
      border-bottom: 1px solid var(--line-soft);
    }

    .stats-grid > div:nth-last-child(-n + 3) {
      border-bottom: 0;
    }
  }
</style>
