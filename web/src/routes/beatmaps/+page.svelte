<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Beatmapset } from '$lib/api';
  import { formatLength, formatNumber } from '$lib/format';

  let query = $state('');
  let results = $state<Beatmapset[]>([]);
  let total = $state(0);
  let searched = $state(false);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let offset = $state(0);
  let hasMore = $state(false);
  const limit = 20;

  onMount(() => load());

  async function load() {
    loading = true;
    error = null;
    try {
      const response = await api.searchBeatmapsets(query, offset);
      results = offset === 0 ? response.beatmapsets : [...results, ...response.beatmapsets];
      total = response.total;
      hasMore = results.length < total && response.beatmapsets.length > 0;
      searched = true;
    } catch (err) {
      error = err instanceof Error ? err.message : 'search failed';
    } finally {
      loading = false;
    }
  }

  function submit() {
    offset = 0;
    load();
  }

  function showMore() {
    offset += limit;
    load();
  }
</script>

<svelte:head>
  <title>Beatmaps — Nagoya</title>
</svelte:head>

<span class="label">Beatmap browser</span>
<h1>Beatmaps</h1>

<form
  class="search"
  onsubmit={(event) => {
    event.preventDefault();
    submit();
  }}
>
  <label class="label" for="beatmap-query">Search beatmapsets</label>
  <div class="search-row">
    <input
      id="beatmap-query"
      type="search"
      bind:value={query}
      placeholder="artist, title, creator or mapper"
    />
    <button type="submit" disabled={loading}>Search</button>
  </div>
</form>

{#if error}
  <p class="notice error">
    {error}
    — no beatmap content provider may be configured on this server.
  </p>
{:else if searched}
  <p class="muted small">{formatNumber(total)} beatmapsets</p>
  <div class="panel">
    <ul class="set-list">
      {#each results as set (set.id)}
        <li>
          <a class="set-title" href="/beatmaps/{set.id}">{set.artist} – {set.title}</a>
          <span class="muted small">
            mapped by {set.creator} · {set.status}
            {#if set.bpm}· {set.bpm} BPM{/if}
            {#if set.beatmaps?.length}· {set.beatmaps.length} difficulties{/if}
          </span>
          {#if set.beatmaps?.length}
            <span class="difficulties">
              {#each set.beatmaps as beatmap (beatmap.id)}
                <span class="difficulty num" title="star rating">
                  {beatmap.version} ★{beatmap.difficulty_rating.toFixed(2)}
                  {#if beatmap.total_length !== undefined}
                    · {formatLength(beatmap.total_length)}
                  {/if}
                </span>
              {/each}
            </span>
          {/if}
        </li>
      {:else}
        <li class="muted">No beatmapsets matched.</li>
      {/each}
    </ul>
  </div>
  {#if hasMore}
    <div class="pager">
      <button class="secondary" disabled={loading} onclick={showMore}>Show more</button>
    </div>
  {/if}
{:else}
  <p class="muted">Loading…</p>
{/if}

<style>
  .search {
    max-width: 560px;
    margin-bottom: 16px;
  }

  .search-row {
    display: flex;
    gap: 8px;
  }

  .search-row input {
    flex: 1;
  }

  .set-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .set-list li {
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }

  .set-list li:last-child {
    border-bottom: 0;
  }

  .set-title {
    font-weight: 700;
  }

  .difficulties {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }

  .difficulty {
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-alt);
    font-size: 12px;
  }

  .pager {
    margin-top: 12px;
  }
</style>
