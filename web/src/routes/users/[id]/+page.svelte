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
  import {
    formatDate,
    formatNumber,
    formatPercent,
    formatPp
  } from '$lib/format';

  const tabs: { id: ScoreListingType; label: string; countKey: keyof UserProfile }[] = [
    { id: 'best', label: 'Best', countKey: 'scores_best_count' },
    { id: 'recent', label: 'Recent', countKey: 'scores_recent_count' },
    { id: 'firsts', label: 'Firsts', countKey: 'scores_first_count' },
    { id: 'pinned', label: 'Pinned', countKey: 'scores_pinned_count' }
  ];
  const modes: { id: RulesetMode; label: string }[] = [
    { id: 'osu', label: 'osu!' },
    { id: 'taiko', label: 'taiko' },
    { id: 'fruits', label: 'catch' },
    { id: 'mania', label: 'mania' }
  ];

  let profile = $state<UserProfile | null>(null);
  let profileError = $state<string | null>(null);
  let mode = $state<RulesetMode>('osu');
  let tab = $state<ScoreListingType>('best');
  let scores = $state<Score[]>([]);
  let scoresError = $state<string | null>(null);
  let loadingScores = $state(false);
  let offset = $state(0);
  let hasMore = $state(false);
  const limit = 20;

  const lookup = $derived(page.params.id ?? '');

  onMount(() => {
    loadProfile();
  });

  async function loadProfile() {
    profileError = null;
    profile = null;
    try {
      profile = await api.user(lookup, mode);
      offset = 0;
      await loadScores();
    } catch (err) {
      profileError = err instanceof Error ? err.message : 'failed to load the profile';
    }
  }

  async function loadScores() {
    loadingScores = true;
    scoresError = null;
    try {
      const fetched = await api.userScores(lookup, tab, offset, limit, mode);
      scores = offset === 0 ? fetched : [...scores, ...fetched];
      hasMore = fetched.length === limit;
    } catch (err) {
      scoresError = err instanceof Error ? err.message : 'failed to load scores';
    } finally {
      loadingScores = false;
    }
  }

  function selectMode(next: RulesetMode) {
    if (next === mode) return;
    mode = next;
    loadProfile();
  }

  function selectTab(next: ScoreListingType) {
    if (next === tab) return;
    tab = next;
    offset = 0;
    loadScores();
  }

  function showMore() {
    offset += limit;
    loadScores();
  }

  function scoreBeatmapLabel(score: Score): string {
    const set = score.beatmapset;
    const beatmap = score.beatmap;
    if (set && beatmap) return `${set.artist} – ${set.title} [${beatmap.version}]`;
    if (set) return `${set.artist} – ${set.title}`;
    return `beatmap ${score.beatmap_id}`;
  }

  function countFor(key: keyof UserProfile): number | undefined {
    const value = profile?.[key];
    return typeof value === 'number' ? value : undefined;
  }
</script>

<svelte:head>
  <title>{profile ? `${profile.username} — Nagoya` : 'User — Nagoya'}</title>
</svelte:head>

{#if profileError}
  <p class="notice error">{profileError}</p>
{:else if !profile}
  <p class="muted">Loading…</p>
{:else}
  <section class="panel profile-head">
    <div class="profile-title">
      <h1>{profile.username}</h1>
      {#if profile.is_online}
        <span class="badge online">online</span>
      {:else}
        <span class="badge offline">offline</span>
      {/if}
    </div>
    <p class="muted small">
      User #{profile.id}{profile.join_date ? ` — joined ${formatDate(profile.join_date)}` : ''}
    </p>

    <div class="tabs mode-tabs" role="tablist" aria-label="Ruleset">
      {#each modes as m (m.id)}
        <button
          role="tab"
          aria-selected={mode === m.id}
          class={mode === m.id ? 'active' : ''}
          onclick={() => selectMode(m.id)}
        >
          {m.label}
        </button>
      {/each}
    </div>

    {#if profile.statistics}
      <div class="grid cols-4 stats">
        <div class="stat">
          <span class="value num">#{formatNumber(profile.statistics.global_rank)}</span>
          <span class="caption">Global rank</span>
        </div>
        <div class="stat">
          <span class="value num">{formatPp(profile.statistics.pp)}</span>
          <span class="caption">Performance</span>
        </div>
        <div class="stat">
          <span class="value num">{formatPercent(profile.statistics.accuracy)}</span>
          <span class="caption">Accuracy</span>
        </div>
        <div class="stat">
          <span class="value num">{formatNumber(profile.statistics.play_count)}</span>
          <span class="caption">Play count</span>
        </div>
      </div>
      <p class="muted small">
        Ranked score {formatNumber(profile.statistics.ranked_score)} — total score
        {formatNumber(profile.statistics.total_score)}
      </p>
    {:else}
      <p class="muted">No statistics recorded for this ruleset yet.</p>
    {/if}
  </section>

  <div class="tabs" role="tablist" aria-label="Score listing">
    {#each tabs as t (t.id)}
      <button
        role="tab"
        aria-selected={tab === t.id}
        class={tab === t.id ? 'active' : ''}
        onclick={() => selectTab(t.id)}
      >
        {t.label}
        {#if countFor(t.countKey) !== undefined}
          <span class="count num">{formatNumber(countFor(t.countKey))}</span>
        {/if}
      </button>
    {/each}
  </div>

  {#if scoresError}
    <p class="notice error">{scoresError}</p>
  {:else}
    <div class="panel table-scroll">
      <table class="data">
        <thead>
          <tr>
            <th>Beatmap</th>
            <th class="num">Grade</th>
            <th class="num">Accuracy</th>
            <th class="num">Combo</th>
            <th class="num">pp</th>
            <th class="num">Score</th>
            <th class="num">Date</th>
          </tr>
        </thead>
        <tbody>
          {#each scores as score (score.id)}
            <tr>
              <td>{scoreBeatmapLabel(score)}</td>
              <td class="num">{score.rank}</td>
              <td class="num">{formatPercent(score.accuracy)}</td>
              <td class="num">{formatNumber(score.max_combo)}x</td>
              <td class="num">{formatPp(score.pp)}</td>
              <td class="num">{formatNumber(score.total_score)}</td>
              <td class="num">{formatDate(score.started_at)}</td>
            </tr>
          {:else}
            <tr>
              <td colspan="7" class="muted">
                {loadingScores ? 'Loading…' : 'No scores in this listing yet.'}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if hasMore}
      <div class="pager">
        <button class="secondary" disabled={loadingScores} onclick={showMore}>Show more</button>
      </div>
    {/if}
  {/if}
{/if}

<style>
  .profile-head {
    margin-bottom: 16px;
  }

  .profile-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .mode-tabs {
    margin-top: 12px;
  }

  .stats {
    margin: 12px 0 8px;
  }

  .count {
    margin-left: 6px;
    opacity: 0.7;
  }

  .pager {
    margin-top: 12px;
  }
</style>
