<script lang="ts">
  import { page } from '$app/state';
  import { api, ApiError, type Beatmap, type BeatmapScoresResponse, type Beatmapset } from '$lib/api';
  import { difficultyColor, rulesetInfo, statusColor, statusLabel } from '$lib/domain';
  import { formatFixed, formatLength, formatNumber } from '$lib/format';
  import DifficultyIndicator from '$lib/components/DifficultyIndicator.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import RulesetIndicator from '$lib/components/RulesetIndicator.svelte';
  import ScoreRow from '$lib/components/ScoreRow.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let set = $state<Beatmapset | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notFound = $state(false);
  let loadedId = -1;

  let selectedId = $state<number | null>(null);
  let board = $state<BeatmapScoresResponse | null>(null);
  let boardLoading = $state(false);
  let boardError = $state<string | null>(null);
  let boardUnavailable = $state(false);
  let boardAuthRequired = $state(false);
  let boardRequest = 0;

  const setId = $derived(Number(page.params.id));
  const beatmaps = $derived(set?.beatmaps ?? []);
  const selected = $derived(beatmaps.find((item) => item.id === selectedId) ?? beatmaps[0] ?? null);

  $effect(() => {
    const id = setId;
    if (!Number.isFinite(id) || id <= 0) {
      loading = false;
      notFound = true;
      error = 'This beatmapset does not exist.';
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
    set = null;
    board = null;
    try {
      const response = await api.beatmapset(id);
      set = response;
      const first = response.beatmaps?.[0];
      selectedId = first?.id ?? null;
      if (first) await loadBoard(first.id);
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        notFound = true;
        error = 'This beatmapset does not exist or beatmap discovery is not configured on this server.';
      } else {
        error = err instanceof Error ? err.message : 'failed to load the beatmapset';
      }
    } finally {
      loading = false;
    }
  }

  async function loadBoard(beatmapId: number) {
    const id = ++boardRequest;
    boardLoading = true;
    boardError = null;
    boardUnavailable = false;
    boardAuthRequired = false;
    try {
      const response = await api.beatmapScores(beatmapId);
      if (id !== boardRequest) return;
      board = response;
    } catch (err) {
      if (id !== boardRequest) return;
      board = null;
      const status = (err as { status?: number })?.status;
      boardUnavailable = status === 404;
      boardAuthRequired = status === 401;
      boardError = status === 401 ? null : err instanceof Error ? err.message : 'failed to load leaderboard';
    } finally {
      if (id === boardRequest) boardLoading = false;
    }
  }

  function selectDifficulty(beatmap: Beatmap) {
    if (beatmap.id === selectedId) return;
    selectedId = beatmap.id;
    void loadBoard(beatmap.id);
  }

  const cover = $derived(
    set?.covers?.cover ?? set?.covers?.['cover@2x'] ?? set?.covers?.card ?? null
  );
  const downloadDisabled = $derived(Boolean(set?.availability?.download_disabled));
</script>

<svelte:head>
  <title>{set ? `${set.artist} – ${set.title} — Nagoya` : 'Beatmap — Nagoya'}</title>
</svelte:head>

<PageHeader title={set ? set.title : 'beatmap'} icon="beatmaps">
  {#snippet actions()}
    <a class="btn btn--secondary btn--sm" href="/beatmaps"><span aria-hidden="true">←</span> beatmaps</a>
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  {#if loading}
    <section class="page-section">
      <StatePanel kind="loading" title="Loading beatmapset…" />
    </section>
  {:else if error || !set}
    <section class="page-section">
      <StatePanel
        kind={notFound ? 'empty' : 'error'}
        icon="beatmaps"
        title={notFound ? 'Beatmapset not found' : 'Beatmapset could not be loaded'}
        description={error ?? 'No beatmapset data returned.'}
        actionLabel="Back to beatmaps"
        href="/beatmaps"
      />
    </section>
  {:else}
    <section class="page-section" aria-label="Beatmapset overview">
      <div class="beatmap-hero">
        <div class="beatmap-hero__cover">
          {#if cover}
            <img src={cover} alt="" width="600" height="600" />
          {:else}
            <Icon name="music" />
          {/if}
        </div>
        <div class="beatmap-hero__body">
          <div class="room-card__meta">
            <span class="status-badge" style="--status-color:{statusColor(set.status)}">{statusLabel(set.status)}</span>
            <span class="pill pill--soft">mapped by {set.creator}</span>
          </div>
          <h2 class="beatmap-hero__title">{set.title}</h2>
          <p class="beatmap-hero__artist">by {set.artist}</p>
          <div class="beatmap-hero__meta">
            {#if set.bpm}<span><Icon name="chart-line" /> {Math.round(set.bpm)} BPM</span>{/if}
            {#if selected?.total_length !== undefined}
              <span><Icon name="clock" /> {formatLength(selected.total_length)}</span>
            {/if}
            {#if set.source}<span><Icon name="link" /> {set.source}</span>{/if}
            <span><Icon name="star" /> {formatNumber(set.favourite_count ?? 0)} favourites</span>
            <span><Icon name="play" /> {formatNumber(set.play_count ?? 0)} plays</span>
          </div>
          {#if set.tags}
            <div class="beatmap-hero__tags">
              {#each set.tags.split(/\s+/).filter(Boolean).slice(0, 12) as tag (tag)}
                <a class="pill pill--soft" href="/beatmaps?q={encodeURIComponent(tag)}">{tag}</a>
              {/each}
            </div>
          {/if}
          <div class="beatmap-hero__actions">
            {#if !downloadDisabled}
              <a
                class="btn btn--primary"
                href={api.beatmapsetDownloadUrl(set.id)}
                download="{set.id}.osz"
                aria-label="Download {set.title} .osz archive"
              >
                <Icon name="download" /> download .osz
              </a>
            {:else}
              <button type="button" class="btn btn--secondary" disabled>
                <Icon name="download" /> download disabled
              </button>
            {/if}
            <a class="btn btn--secondary" href="/beatmaps?q={encodeURIComponent(set.creator)}">
              more by {set.creator}
            </a>
          </div>
        </div>
      </div>
    </section>

    <section class="page-section" aria-labelledby="difficulty-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="difficulty-heading">difficulties</h2>
          <p>Select a difficulty to view its gameplay statistics and leaderboard.</p>
        </div>
        <span class="surface-panel__meta">{beatmaps.length} {beatmaps.length === 1 ? 'difficulty' : 'difficulties'}</span>
      </div>
      {#if beatmaps.length === 0}
        <StatePanel kind="empty" icon="map" title="No difficulties listed" description="The content provider did not return difficulties for this beatmapset." />
      {:else}
        <div class="difficulty-list" role="group" aria-label="Difficulty selection">
          {#each beatmaps as beatmap (beatmap.id)}
            <button
              type="button"
              class="difficulty-button {selected?.id === beatmap.id ? 'is-active' : ''}"
              aria-pressed={selected?.id === beatmap.id}
              onclick={() => selectDifficulty(beatmap)}
            >
              <span class="difficulty-button__main">
                <span class="difficulty-button__version">{beatmap.version}</span>
                <span class="difficulty-button__sub">
                  <RulesetIndicator ruleset={beatmap.mode ?? beatmap.mode_int} size="sm" />
                  <span>{rulesetInfo(beatmap.mode ?? beatmap.mode_int).label}</span>
                  {#if beatmap.total_length !== undefined}
                    <span>· {formatLength(beatmap.total_length)}</span>
                  {/if}
                </span>
              </span>
              <DifficultyIndicator stars={beatmap.difficulty_rating} showValue />
            </button>
          {/each}
        </div>
      {/if}
    </section>

    {#if selected}
      <section class="page-section" aria-labelledby="stats-heading">
        <div class="page-section__head">
          <div class="section-head">
            <h2 id="stats-heading">{selected.version} · gameplay statistics</h2>
            <p>{rulesetInfo(selected.mode ?? selected.mode_int).label} ruleset · {formatFixed(selected.difficulty_rating)} stars</p>
          </div>
        </div>
        <div class="detail-grid">
          <div class="detail-tile">
            <span class="detail-tile__label">star rating</span>
            <span class="detail-tile__value" style="color:{difficultyColor(selected.difficulty_rating)}">
              {formatFixed(selected.difficulty_rating)}★
            </span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">total length</span>
            <span class="detail-tile__value">{formatLength(selected.total_length)}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">BPM</span>
            <span class="detail-tile__value">{selected.bpm ? Math.round(selected.bpm) : '—'}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">circle size</span>
            <span class="detail-tile__value">{formatFixed(selected.cs, 1)}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">approach rate</span>
            <span class="detail-tile__value">{formatFixed(selected.ar, 1)}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">overall difficulty</span>
            <span class="detail-tile__value">{formatFixed(selected.accuracy, 1)}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">HP drain</span>
            <span class="detail-tile__value">{formatFixed(selected.drain, 1)}</span>
          </div>
          <div class="detail-tile">
            <span class="detail-tile__label">objects</span>
            <span class="detail-tile__value">
              {formatNumber(selected.count_circles ?? 0)} / {formatNumber(selected.count_sliders ?? 0)} / {formatNumber(selected.count_spinners ?? 0)}
            </span>
          </div>
        </div>
      </section>

      <section class="page-section" aria-labelledby="leaderboard-heading">
        <div class="page-section__head">
          <div class="section-head">
            <h2 id="leaderboard-heading">leaderboard · {selected.version}</h2>
            <p>
              {#if board?.score_count !== undefined}
                {formatNumber(board.score_count)} {board.score_count === 1 ? 'score' : 'scores'} on this leaderboard.
              {:else}
                Global leaderboard for this difficulty.
              {/if}
            </p>
          </div>
        </div>

        {#if boardLoading}
          <StatePanel kind="loading" title="Loading leaderboard…" />
        {:else if boardAuthRequired}
          <StatePanel
            kind="auth"
            title="Sign in to view the leaderboard"
            description="The Nagoya API requires an authenticated session for beatmap leaderboards. Log in to view global scores and your personal best."
            actionLabel="Log in"
            href="/login?next=/beatmaps/{set.id}"
          />
        {:else if boardUnavailable}
          <StatePanel
            kind="unavailable"
            title="Leaderboard is not configured"
            description={boardError ?? 'Score services are not enabled on this server.'}
          />
        {:else if boardError}
          <StatePanel kind="error" title="Leaderboard could not be loaded" description={boardError} actionLabel="Try again" onaction={() => loadBoard(selected.id)} />
        {:else if !board || board.scores.length === 0}
          <StatePanel
            kind="empty"
            icon="trophy"
            title={board?.score_count === undefined ? 'This difficulty has no leaderboard' : 'No scores yet'}
            description={board?.score_count === undefined
              ? 'Only ranked-like beatmaps have a global leaderboard.'
              : 'Be the first player to set a score on this difficulty.'}
          />
        {:else}
          {#if board.user_score?.score}
            <div class="surface-panel surface-panel--soft your-best">
              <div class="surface-panel__head">
                <h3>your personal best</h3>
                <span class="surface-panel__meta">#{board.user_score.position ?? '—'}</span>
              </div>
              <div class="score-list">
                <ScoreRow
                  score={board.user_score.score}
                  rank={board.user_score.position}
                  showPlayer
                  showBeatmap={false}
                />
              </div>
            </div>
          {/if}
          <div class="surface-panel leaderboard-panel">
            <div class="score-list">
              {#each board.scores as score, index (score.id)}
                <ScoreRow score={score} rank={score.position ?? index + 1} showPlayer showBeatmap={false} />
              {/each}
            </div>
          </div>
        {/if}
      </section>
    {/if}
  {/if}
</main>

<style>
  .beatmap-hero__tags a.pill:hover {
    background: hsl(var(--hue) 30% 88% / 0.2);
    text-decoration: none;
  }

  .your-best {
    margin-bottom: 10px;
  }

  .leaderboard-panel {
    padding: 10px;
  }

  .leaderboard-panel :global(.score-row) {
    background: var(--b3);
  }

  .your-best :global(.score-row) {
    background: var(--b3);
  }

  @media (max-width: 760px) {
    .beatmap-hero__actions .btn {
      flex: 1 1 auto;
    }
  }
</style>
