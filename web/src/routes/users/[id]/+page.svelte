<script lang="ts">
  import { page } from '$app/state';
  import {
    api,
    ApiError,
    type RulesetMode,
    type Score,
    type ScoreListingType,
    type UserProfile,
    type UserStatistics
  } from '$lib/api';
  import { GRADE_META, isRulesetMode, normalizeGrade, rulesetLabel } from '$lib/domain';
  import { formatDate, formatNumber, formatPercent, formatPp } from '$lib/format';
  import Avatar from '$lib/components/Avatar.svelte';
  import CountryFlag from '$lib/components/CountryFlag.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import RulesetTabs from '$lib/components/RulesetTabs.svelte';
  import ScoreRow from '$lib/components/ScoreRow.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  const initialMode = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search).get('mode');
  let mode = $state<RulesetMode>(isRulesetMode(initialMode) ? initialMode : 'osu');
  let tab = $state<ScoreListingType>('best');
  let lookup = $derived(page.params.id ?? '');

  let profile = $state<UserProfile | null>(null);
  let profileLoading = $state(true);
  let profileError = $state<string | null>(null);
  let notFound = $state(false);

  let scores = $state<Score[]>([]);
  let scoresLoading = $state(false);
  let scoresError = $state<string | null>(null);
  let offset = $state(0);
  let hasMore = $state(false);
  const SCORE_LIMIT = 20;
  let scoreRequest = 0;
  let loadedLookup = '';
  let loadedMode: RulesetMode | null = null;

  let gradeSamples = $state<Score[]>([]);
  let gradeSampleLoaded = $state(false);
  let gradeSampleMode: RulesetMode | null = null;

  const stats = $derived<UserStatistics | undefined>(profile?.statistics);
  const counts = $derived<Record<ScoreListingType, number | undefined>>({
    best: profile?.scores_best_count,
    recent: profile?.scores_recent_count,
    firsts: profile?.scores_first_count,
    pinned: profile?.scores_pinned_count
  });
  const tabItems = $derived([
    { id: 'best', label: 'Best', count: counts.best },
    { id: 'recent', label: 'Recent', count: counts.recent },
    { id: 'firsts', label: 'Firsts', count: counts.firsts },
    { id: 'pinned', label: 'Pinned', count: counts.pinned }
  ]);

  const gradeCounts = $derived.by(() => {
    const order = ['SS', 'S', 'A', 'B', 'C', 'D', 'F'];
    const map = new Map<string, number>(order.map((grade) => [grade, 0]));
    for (const score of gradeSamples) {
      const grade = normalizeGrade(score.rank);
      map.set(grade, (map.get(grade) ?? 0) + 1);
    }
    const max = Math.max(1, ...map.values());
    return {
      total: gradeSamples.length,
      rows: order.map((grade) => ({
        grade,
        count: map.get(grade) ?? 0,
        height: Math.max(4, Math.round(((map.get(grade) ?? 0) / max) * 74)),
        color: GRADE_META[grade]?.color ?? '#95a1b5'
      }))
    };
  });

  $effect(() => {
    const key = lookup;
    if (!key) return;
    if (key !== loadedLookup || mode !== loadedMode) {
      loadedLookup = key;
      loadedMode = mode;
      void loadAll();
    }
  });

  async function loadAll() {
    profileLoading = true;
    profileError = null;
    notFound = false;
    profile = null;
    scores = [];
    offset = 0;
    hasMore = false;
    syncUrl();
    try {
      profile = await api.user(lookup, mode);
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        notFound = true;
        profileError = 'This player does not exist or their profile is not visible.';
      } else {
        profileError = err instanceof Error ? err.message : 'failed to load the profile';
      }
      profileLoading = false;
      return;
    }
    profileLoading = false;
    void loadScores(false);
    void loadGradeSamples();
  }

  async function loadScores(append: boolean) {
    const id = ++scoreRequest;
    const nextOffset = append ? offset + SCORE_LIMIT : 0;
    if (!append) {
      offset = 0;
      hasMore = false;
    }
    scoresLoading = true;
    scoresError = null;
    try {
      const fetched = await api.userScores(lookup, tab, nextOffset, SCORE_LIMIT, mode);
      if (id !== scoreRequest) return;
      scores = append ? [...scores, ...fetched] : fetched;
      offset = nextOffset;
      hasMore = fetched.length === SCORE_LIMIT;
    } catch (err) {
      if (id !== scoreRequest) return;
      scoresError = err instanceof Error ? err.message : 'failed to load scores';
    } finally {
      if (id === scoreRequest) scoresLoading = false;
    }
  }

  async function loadGradeSamples() {
    gradeSampleLoaded = false;
    gradeSampleMode = mode;
    try {
      const sample = await api.userScores(lookup, 'best', 0, 100, mode);
      if (gradeSampleMode === mode) {
        gradeSamples = sample;
        gradeSampleLoaded = true;
      }
    } catch {
      if (gradeSampleMode === mode) {
        gradeSamples = [];
        gradeSampleLoaded = true;
      }
    }
  }

  function changeMode(next: RulesetMode | 'all') {
    if (next === 'all' || next === mode) return;
    mode = next;
    tab = 'best';
  }

  function changeTab(next: string) {
    if (next === tab) return;
    tab = next as ScoreListingType;
    void loadScores(false);
  }

  function syncUrl() {
    if (typeof window === 'undefined') return;
    const url = mode === 'osu' ? `/users/${lookup}` : `/users/${lookup}?mode=${mode}`;
    window.history.replaceState(null, '', url);
  }
</script>

<svelte:head>
  <title>{profile ? `${profile.username} — Nagoya` : 'Player — Nagoya'}</title>
</svelte:head>

<PageHeader title={profile?.username ?? 'player'} icon="user">
  {#snippet actions()}
    {#if profile}
      <a class="btn btn--secondary btn--sm" href="/rankings?mode={mode}">
        <Icon name="rankings" /> rankings
      </a>
    {/if}
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  {#if profileLoading}
    <section class="page-section">
      <StatePanel kind="loading" title="Loading player profile…" />
    </section>
  {:else if profileError || !profile}
    <section class="page-section">
      <StatePanel
        kind={notFound ? 'empty' : 'error'}
        icon="user"
        title={notFound ? 'Player not found' : 'Profile could not be loaded'}
        description={profileError ?? 'No profile data returned.'}
        actionLabel="Back to rankings"
        href="/rankings"
      />
    </section>
  {:else}
    <section class="page-section" aria-label="Profile overview">
      <div class="profile-hero">
        <div class="profile-hero__cover">
          {#if profile.cover?.custom_url}
            <img src={profile.cover.custom_url} alt="" />
          {:else if profile.cover?.url}
            <img src={profile.cover.url} alt="" />
          {/if}
        </div>
        <div class="profile-hero__body">
          <div class="profile-hero__avatar">
            <Avatar user={profile} size={76} />
          </div>
          <div class="profile-hero__identity">
            <div class="profile-hero__name-row">
              <h2 class="profile-hero__name">{profile.username}</h2>
              <span class="pill {profile.is_online ? 'pill--playing' : 'pill--idle'}">
                {profile.is_online ? 'online' : 'offline'}
              </span>
              {#if profile.is_supporter}<span class="pill">supporter</span>{/if}
            </div>
            <div class="profile-hero__meta">
              <CountryFlag code={profile.country?.code} name={profile.country?.name} />
              {#if profile.country?.code}
                <a href="/rankings?mode={mode}&country={profile.country.code}">{profile.country.code} rankings</a>
                <span aria-hidden="true">·</span>
              {/if}
              <span>user #{profile.id}</span>
              {#if profile.join_date}
                <span aria-hidden="true">·</span>
                <span>joined {formatDate(profile.join_date)}</span>
              {/if}
            </div>
          </div>
          <div class="profile-hero__badges">
            <span class="pill pill--soft">{rulesetLabel(mode)}</span>
          </div>
        </div>

        <div class="profile-hero__content">
          <div class="profile-toolbar">
            <RulesetTabs value={mode} onchange={changeMode} label="Profile ruleset" />
            {#if profile.statistics_rulesets}
              <span class="surface-panel__meta">
                {Object.keys(profile.statistics_rulesets).length} ruleset{Object.keys(profile.statistics_rulesets).length === 1 ? '' : 's'} recorded
              </span>
            {/if}
          </div>

          {#if stats}
            <div class="stat-strip stat-strip--accent">
              <div class="stat-strip__item">
                <span class="stat-strip__value">{stats.global_rank ? `#${formatNumber(stats.global_rank)}` : 'unranked'}</span>
                <span class="stat-strip__label">global rank</span>
              </div>
              <div class="stat-strip__item">
                <span class="stat-strip__value">{formatPp(stats.pp)}<small>pp</small></span>
                <span class="stat-strip__label">performance</span>
              </div>
              <div class="stat-strip__item">
                <span class="stat-strip__value">{formatPercent(stats.accuracy)}</span>
                <span class="stat-strip__label">accuracy</span>
              </div>
              <div class="stat-strip__item">
                <span class="stat-strip__value">{formatNumber(stats.play_count)}</span>
                <span class="stat-strip__label">play count</span>
              </div>
            </div>
          {:else}
            <StatePanel
              kind="empty"
              title="No statistics for {rulesetLabel(mode)} yet"
              description="This player has no stored statistics for this ruleset. Try another ruleset."
            />
          {/if}
        </div>
      </div>
    </section>

    <section class="page-section">
      <div class="split-grid profile-grid">
        <div class="stack">
          <div class="page-section__head">
            <div class="section-head">
              <h2>{rulesetLabel(mode)} scores</h2>
              <p>Best, recent, first-place and pinned performances.</p>
            </div>
          </div>
          <div class="surface-panel score-panel">
            <SectionTabs tabs={tabItems} active={tab} onchange={changeTab} label="Score listings" />
            {#if scoresError}
              <StatePanel kind="error" title="Scores could not be loaded" description={scoresError} actionLabel="Try again" onaction={() => loadScores(false)} />
            {:else if scoresLoading && scores.length === 0}
              <StatePanel kind="loading" title="Loading scores…" />
            {:else if scores.length === 0}
              <StatePanel
                kind="empty"
                icon="music"
                title={tab === 'pinned' ? 'No pinned scores' : `No ${tab} scores yet`}
                description={tab === 'pinned'
                  ? 'Scores pinned from the osu!lazer client appear here.'
                  : `This player has no ${tab} scores recorded for ${rulesetLabel(mode)}.`}
              />
            {:else}
              <div class="score-list">
                {#each scores as score (score.id)}
                  <ScoreRow {score} />
                {/each}
              </div>
              {#if hasMore}
                <div class="row-actions">
                  <button
                    type="button"
                    class="btn btn--secondary"
                    disabled={scoresLoading}
                    onclick={() => loadScores(true)}
                  >
                    <Icon name="chevron-down" /> {scoresLoading ? 'loading…' : 'show more scores'}
                  </button>
                </div>
              {/if}
            {/if}
          </div>
        </div>

        <aside class="stack" aria-label="Performance details">
          {#if stats}
            <section class="surface-panel">
              <div class="surface-panel__head"><h2>performance details</h2></div>
              <div class="info-row">
                <span class="info-row__label">Global rank</span>
                <span class="info-row__value">{stats.global_rank ? `#${formatNumber(stats.global_rank)}` : 'unranked'}</span>
              </div>
              <div class="info-row">
                <span class="info-row__label">Performance</span>
                <span class="info-row__value">{formatPp(stats.pp)} pp</span>
              </div>
              <div class="info-row">
                <span class="info-row__label">Accuracy</span>
                <span class="info-row__value">{formatPercent(stats.accuracy)}</span>
              </div>
              <div class="info-row">
                <span class="info-row__label">Play count</span>
                <span class="info-row__value">{formatNumber(stats.play_count)}</span>
              </div>
              <div class="info-row">
                <span class="info-row__label">Ranked score</span>
                <span class="info-row__value">{formatNumber(stats.ranked_score)}</span>
              </div>
              <div class="info-row">
                <span class="info-row__label">Total score</span>
                <span class="info-row__value">{formatNumber(stats.total_score)}</span>
              </div>
            </section>
          {/if}

          <section class="surface-panel">
            <div class="surface-panel__head">
              <h2>grade distribution</h2>
              {#if gradeSampleLoaded}
                <span class="surface-panel__meta">{formatNumber(gradeCounts.total)} best</span>
              {/if}
            </div>
            {#if !gradeSampleLoaded}
              <StatePanel kind="loading" title="Loading grades…" />
            {:else if gradeCounts.total === 0}
              <StatePanel
                kind="empty"
                icon="medal"
                title="No grades yet"
                description="Grade mix is calculated from this player's best performances."
              />
            {:else}
              <div class="grade-dist" role="img" aria-label="Grade distribution of best performances: {gradeCounts.rows.map((row) => `${row.grade} ${row.count}`).join(', ')}">
                {#each gradeCounts.rows as row (row.grade)}
                  <div class="grade-dist__item" title="{row.grade}: {row.count}">
                    <div class="grade-dist__bar" style="height:{row.height}px;--hue:{row.color}"></div>
                    <span class="grade-dist__count">{row.count}</span>
                    <span class="grade-dist__label">{row.grade}</span>
                  </div>
                {/each}
              </div>
              <p class="field__hint grade-note">Based on up to 100 best {rulesetLabel(mode)} performances.</p>
            {/if}
          </section>

          <section class="surface-panel">
            <div class="surface-panel__head"><h2>rank history</h2></div>
            <StatePanel
              kind="unavailable"
              icon="chart-line"
              title="Rank history isn't recorded"
              description="Nagoya stores current statistics only; historical rank snapshots are not available from the API yet."
            />
          </section>
        </aside>
      </div>
    </section>
  {/if}
</main>

<style>
  .profile-grid {
    grid-template-columns: minmax(0, 1.55fr) minmax(270px, 0.8fr);
  }

  .profile-hero__meta a {
    color: var(--h1-soft);
    font-weight: 700;
  }

  .grade-note {
    margin-top: 8px;
  }

  @media (max-width: 960px) {
    .profile-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
