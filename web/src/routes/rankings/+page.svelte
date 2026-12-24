<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    type RankingType,
    type RankingsResponse,
    type RulesetMode
  } from '$lib/api';
  import { formatNumber, formatPercent100, formatPp } from '$lib/format';

  const modes: { id: RulesetMode; label: string }[] = [
    { id: 'osu', label: 'osu!' },
    { id: 'taiko', label: 'taiko' },
    { id: 'fruits', label: 'catch' },
    { id: 'mania', label: 'mania' }
  ];
  const types: { id: RankingType; label: string }[] = [
    { id: 'performance', label: 'Performance' },
    { id: 'score', label: 'Ranked score' }
  ];

  let mode = $state<RulesetMode>('osu');
  let type = $state<RankingType>('performance');
  let page = $state(1);
  let result = $state<RankingsResponse | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);

  onMount(() => load());

  async function load() {
    loading = true;
    error = null;
    try {
      result = await api.rankings(mode, type, page);
    } catch (err) {
      result = null;
      error = err instanceof Error ? err.message : 'failed to load rankings';
    } finally {
      loading = false;
    }
  }

  function selectMode(next: RulesetMode) {
    if (next === mode) return;
    mode = next;
    page = 1;
    load();
  }

  function selectType(next: RankingType) {
    if (next === type) return;
    type = next;
    page = 1;
    load();
  }

  function goToPage(next: number) {
    page = next;
    load();
  }
</script>

<svelte:head>
  <title>Rankings — Nagoya</title>
</svelte:head>

<span class="label">Global rankings</span>
<h1>Rankings</h1>

<div class="tabs" role="tablist" aria-label="Ruleset">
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

<div class="tabs" role="tablist" aria-label="Ranking type">
  {#each types as t (t.id)}
    <button
      role="tab"
      aria-selected={type === t.id}
      class={type === t.id ? 'active' : ''}
      onclick={() => selectType(t.id)}
    >
      {t.label}
    </button>
  {/each}
</div>

{#if error}
  <p class="notice error">{error}</p>
{:else if loading && !result}
  <p class="muted">Loading…</p>
{:else if result}
  <p class="muted small">
    {formatNumber(result.total)} ranked players — page {page}
  </p>
  <div class="panel table-scroll">
    <table class="data">
      <thead>
        <tr>
          <th class="num">#</th>
          <th>Player</th>
          {#if type === 'performance'}
            <th class="num">pp</th>
            <th class="num">Ranked score</th>
          {:else}
            <th class="num">Ranked score</th>
            <th class="num">pp</th>
          {/if}
          <th class="num">Accuracy</th>
          <th class="num">Plays</th>
        </tr>
      </thead>
      <tbody>
        {#each result.ranking as entry, i (entry.user?.id ?? i)}
          <tr>
            <td class="num">{entry.global_rank ?? '—'}</td>
            <td>
              {#if entry.user}
                <a href="/users/{entry.user.id}">{entry.user.username}</a>
                {#if entry.user.is_online}
                  <span class="badge online">online</span>
                {/if}
              {:else}
                <span class="muted">unknown</span>
              {/if}
            </td>
            {#if type === 'performance'}
              <td class="num">{formatPp(entry.pp)}</td>
              <td class="num">{formatNumber(entry.ranked_score)}</td>
            {:else}
              <td class="num">{formatNumber(entry.ranked_score)}</td>
              <td class="num">{formatPp(entry.pp)}</td>
            {/if}
            <td class="num">{formatPercent100(entry.hit_accuracy)}</td>
            <td class="num">{formatNumber(entry.play_count)}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="5" class="muted">No ranked players yet.</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <div class="pager">
    <button class="secondary" disabled={page <= 1 || loading} onclick={() => goToPage(page - 1)}>
      ← Previous
    </button>
    <button
      class="secondary"
      disabled={!result.cursor || loading}
      onclick={() => goToPage(page + 1)}
    >
      Next →
    </button>
  </div>
{/if}

<style>
  .pager {
    display: flex;
    gap: 8px;
    margin-top: 12px;
  }
</style>
