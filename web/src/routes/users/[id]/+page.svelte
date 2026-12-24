<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import {
    api,
    type RulesetMode,
    type Score,
    type ScoreListingType,
    type UserProfile
  } from '$lib/api';
  import { session } from '$lib/auth';
  import { formatDate, formatNumber, formatPercent, formatPp, rulesetLabel } from '$lib/format';
  import ProfileHeader from '$lib/ui/community/ProfileHeader.svelte';
  import ProfileLayout from '$lib/ui/layouts/ProfileLayout.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import ScoreTable from '$lib/ui/gameplay/ScoreTable.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  const modes: { id: RulesetMode; label: string }[] = [
    { id: 'osu', label: 'osu!' },
    { id: 'taiko', label: 'taiko' },
    { id: 'fruits', label: 'catch' },
    { id: 'mania', label: 'mania' }
  ];
  const scoreTabs: { id: ScoreListingType; label: string; countKey: keyof UserProfile }[] = [
    { id: 'best', label: 'Best', countKey: 'scores_best_count' },
    { id: 'recent', label: 'Recent', countKey: 'scores_recent_count' },
    { id: 'firsts', label: 'Firsts', countKey: 'scores_first_count' },
    { id: 'pinned', label: 'Pinned', countKey: 'scores_pinned_count' }
  ];
  const LIMIT = 20;

  let profile = $state<UserProfile | null>(null);
  let profileError = $state<string | null>(null);
  let profileLoading = $state(true);

  let mode = $state<RulesetMode>('osu');
  let tab = $state<ScoreListingType>('best');
  let scores = $state<Score[]>([]);
  let scoresError = $state<string | null>(null);
  let scoresLoading = $state(false);
  let offset = $state(0);
  let hasMore = $state(false);

  let profileSeq = 0;
  let scoresSeq = 0;
  let loadedLookup = '';
  let loadedMode: RulesetMode | null = null;
  let initialized = $state(false);

  const lookup = $derived(page.params.id ?? '');
  const currentProfile = $derived(profile);

  onMount(() => {
    const params = page.url.searchParams;
    const modeParam = params.get('mode');
    if (modeParam === 'osu' || modeParam === 'taiko' || modeParam === 'fruits' || modeParam === 'mania') {
      mode = modeParam;
    }
    const tabParam = params.get('tab');
    if (tabParam === 'best' || tabParam === 'recent' || tabParam === 'firsts' || tabParam === 'pinned') {
      tab = tabParam;
    }
    initialized = true;
  });

  $effect(() => {
    if (!initialized) return;
    const key = lookup;
    if (!key) return;
    if (key === loadedLookup && mode === loadedMode) return;
    loadedLookup = key;
    loadedMode = mode;
    loadProfile(key, mode);
  });

  function syncUrl() {
    const params = new URLSearchParams();
    if (mode !== 'osu') params.set('mode', mode);
    if (tab !== 'best') params.set('tab', tab);
    const search = params.toString();
    history.replaceState(history.state, '', `${location.pathname}${search ? `?${search}` : ''}`);
  }

  async function loadProfile(key: string, currentMode: RulesetMode) {
    const seq = ++profileSeq;
    profileLoading = true;
    profileError = null;
    try {
      const response = await api.user(key, currentMode);
      if (seq !== profileSeq) return;
      profile = response;
      offset = 0;
      await loadScores(key, currentMode, tab, 0, true);
    } catch (err) {
      if (seq !== profileSeq) return;
      profile = null;
      profileError = err instanceof Error ? err.message : 'failed to load the profile';
    } finally {
      if (seq === profileSeq) profileLoading = false;
    }
  }

  async function loadScores(
    key: string,
    currentMode: RulesetMode,
    currentTab: ScoreListingType,
    nextOffset: number,
    replace: boolean
  ) {
    const seq = ++scoresSeq;
    scoresLoading = true;
    scoresError = null;
    try {
      const fetched = await api.userScores(key, currentTab, nextOffset, LIMIT, currentMode);
      if (seq !== scoresSeq) return;
      scores = replace ? fetched : [...scores, ...fetched];
      offset = nextOffset;
      hasMore = fetched.length === LIMIT;
    } catch (err) {
      if (seq !== scoresSeq) return;
      if (replace) scores = [];
      scoresError = err instanceof Error ? err.message : 'failed to load scores';
      hasMore = false;
    } finally {
      if (seq === scoresSeq) scoresLoading = false;
    }
  }

  function selectMode(next: RulesetMode) {
    if (next === mode) return;
    mode = next;
    syncUrl();
  }

  function selectTab(next: ScoreListingType) {
    if (next === tab) return;
    tab = next;
    syncUrl();
    offset = 0;
    loadScores(lookup, mode, next, 0, true);
  }

  function showMore() {
    if (scoresLoading || !hasMore) return;
    loadScores(lookup, mode, tab, offset + LIMIT, false);
  }

  function countFor(key: keyof UserProfile): number | undefined {
    const value = profile?.[key];
    return typeof value === 'number' ? value : undefined;
  }

  const rulesetStats = $derived(
    Object.entries(profile?.statistics_rulesets ?? {}).filter(([key]) =>
      ['osu', 'taiko', 'fruits', 'mania'].includes(key)
    )
  );
</script>

<svelte:head>
  <title>{currentProfile ? `${currentProfile.username} — Nagoya` : 'Player profile — Nagoya'}</title>
</svelte:head>

{#if profileError}
  <ErrorNotice message={profileError} onretry={() => loadProfile(lookup, mode)} />
  <p><Button href="/rankings" variant="secondary" size="sm">← Rankings</Button></p>
{:else if profileLoading && !profile}
  <LoadingBlock label="Loading player profile" lines={6} />
{:else if currentProfile}
  <ProfileLayout>
    {#snippet header()}
      <ProfileHeader profile={currentProfile} {mode} />
    {/snippet}

    {#snippet navigation()}
      <SectionTabs
        label="Ruleset"
        options={modes}
        value={mode}
        onchange={(id) => selectMode(id as RulesetMode)}
      />
      {#if $session.user && $session.user.id === currentProfile.id}
        <Button href="/settings" variant="secondary" size="sm">Account settings</Button>
      {/if}
    {/snippet}

    {#snippet summary()}
      {#if currentProfile.statistics}
        <section class="profile-summary" aria-label="Player statistics">
          <dl>
            <div>
              <dt>Global rank</dt>
              <dd class="num">
                {currentProfile.statistics.global_rank !== null
                  ? `#${formatNumber(currentProfile.statistics.global_rank)}`
                  : '—'}
              </dd>
            </div>
            <div>
              <dt>Performance</dt>
              <dd class="num">{formatPp(currentProfile.statistics.pp)} pp</dd>
            </div>
            <div>
              <dt>Accuracy</dt>
              <dd class="num">{formatPercent(currentProfile.statistics.accuracy)}</dd>
            </div>
            <div>
              <dt>Play count</dt>
              <dd class="num">{formatNumber(currentProfile.statistics.play_count)}</dd>
            </div>
            <div>
              <dt>Ranked score</dt>
              <dd class="num">{formatNumber(currentProfile.statistics.ranked_score)}</dd>
            </div>
            <div>
              <dt>Total score</dt>
              <dd class="num">{formatNumber(currentProfile.statistics.total_score)}</dd>
            </div>
          </dl>
        </section>
      {:else}
        <p class="muted small">No {rulesetLabel(mode)} statistics recorded for this player yet.</p>
      {/if}
    {/snippet}

    {#snippet main()}
      <section class="section" aria-labelledby="scores-title">
        <div class="section-head">
          <h2 id="scores-title" class="section-title">Scores · {rulesetLabel(mode)}</h2>
          {#if scoresLoading && scores.length > 0}
            <span class="muted tiny">Updating…</span>
          {/if}
        </div>

        <SectionTabs
          label="Score listing"
          options={scoreTabs.map((entry) => ({
            id: entry.id,
            label: entry.label,
            count: countFor(entry.countKey)
          }))}
          value={tab}
          onchange={(id) => selectTab(id as ScoreListingType)}
        />

        {#if scoresError}
          <ErrorNotice message={scoresError} onretry={() => loadScores(lookup, mode, tab, 0, true)} />
        {:else if scoresLoading && scores.length === 0}
          <LoadingBlock label="Loading scores" lines={5} />
        {:else if scores.length === 0}
          <EmptyState
            title="No scores in this listing"
            hint={tab === 'best'
              ? 'Best performances appear after this player submits a competitive score.'
              : tab === 'recent'
                ? 'Recent accepted scores will be listed here.'
                : tab === 'firsts'
                  ? 'First-place scores on a beatmap leaderboard will appear here.'
                  : 'Pinned scores are chosen by the player.'}
          />
        {:else}
          <div class={scoresLoading ? 'scores-loading' : ''}>
            <ScoreTable {scores} emptyText="No scores in this listing yet." />
          </div>
          {#if hasMore}
            <div class="more-row">
              <Button variant="secondary" size="sm" disabled={scoresLoading} onclick={showMore}>
                {scoresLoading ? 'Loading…' : 'Show more scores'}
              </Button>
            </div>
          {/if}
        {/if}
      </section>
    {/snippet}

    {#snippet aside()}
      <section class="side-section">
        <h2 class="section-title">Details</h2>
        <dl class="kv">
          <dt>Country</dt>
          <dd>{currentProfile.country ? currentProfile.country.code : 'Not set'}</dd>
          <dt>Joined</dt>
          <dd class="num">{formatDate(currentProfile.join_date)}</dd>
          <dt>Status</dt>
          <dd>{currentProfile.is_online ? 'Online' : 'Offline'}</dd>
          <dt>User</dt>
          <dd class="num">#{currentProfile.id}</dd>
        </dl>
      </section>

      {#if rulesetStats.length > 0}
        <section class="side-section">
          <h2 class="section-title">Rulesets</h2>
          <ul class="ruleset-stats">
            {#each rulesetStats as [ruleset, stats] (ruleset)}
              <li>
                <button
                  type="button"
                  class={`ruleset-stat${ruleset === mode ? ' active' : ''}`}
                  onclick={() => selectMode(ruleset as RulesetMode)}
                >
                  <span class="ruleset-stat__mode">{rulesetLabel(ruleset)}</span>
                  <span class="ruleset-stat__pp num">{formatPp(stats.pp)} pp</span>
                  <span class="ruleset-stat__rank">
                    {stats.global_rank !== null ? `#${formatNumber(stats.global_rank)}` : 'Unranked'}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/snippet}
  </ProfileLayout>
{/if}

<style>
  .profile-summary {
    padding: 12px 0;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
  }

  .profile-summary dl {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 10px 16px;
    margin: 0;
  }

  .profile-summary dl > div {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .profile-summary dt {
    color: var(--muted);
    font-size: 12px;
  }

  .profile-summary dd {
    margin: 0;
    color: var(--ink);
    font-size: 15px;
    font-weight: 600;
    white-space: nowrap;
  }

  .side-section {
    display: grid;
    gap: 9px;
  }

  .side-section .section-title {
    margin: 0;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .ruleset-stats {
    display: grid;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .ruleset-stat {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 1px 10px;
    width: 100%;
    padding: 8px 0;
    border: 0;
    border-bottom: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink-soft);
    text-align: left;
  }

  .ruleset-stat:last-child {
    border-bottom: 0;
  }

  .ruleset-stat:hover,
  .ruleset-stat.active {
    color: var(--ink);
  }

  .ruleset-stat.active .ruleset-stat__mode {
    color: var(--accent-strong);
    font-weight: 600;
  }

  .ruleset-stat__mode {
    font-weight: 500;
  }

  .ruleset-stat__pp {
    color: var(--gold);
    font-size: 12px;
    text-align: right;
  }

  .ruleset-stat__rank {
    grid-column: 1 / -1;
    color: var(--muted);
    font-size: 11px;
  }

  .scores-loading {
    opacity: 0.55;
  }

  .more-row {
    display: flex;
    justify-content: center;
    padding-top: 12px;
  }

  @media (max-width: 920px) {
    .profile-summary dl {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }

  @media (max-width: 620px) {
    .profile-summary dl {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>
