<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type Beatmapset } from '$lib/api';
  import { formatLength, formatNumber } from '$lib/format';

  let set = $state<Beatmapset | null>(null);
  let error = $state<string | null>(null);

  const setId = $derived(Number(page.params.id));

  onMount(load);

  async function load() {
    error = null;
    set = null;
    try {
      set = await api.beatmapset(setId);
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load the beatmapset';
    }
  }
</script>

<svelte:head>
  <title>{set ? `${set.artist} – ${set.title} — Nagoya` : 'Beatmapset — Nagoya'}</title>
</svelte:head>

{#if error}
  <p class="notice error">{error}</p>
  <p><a href="/beatmaps">← Back to beatmaps</a></p>
{:else if !set}
  <p class="muted">Loading…</p>
{:else}
  <section class="panel">
    <span class="label">Beatmapset</span>
    <h1>{set.artist} – {set.title}</h1>
    <p class="muted">
      mapped by {set.creator} · {set.status}
      {#if set.bpm}· {set.bpm} BPM{/if}
      {#if set.source}· from {set.source}{/if}
    </p>
    {#if set.tags}
      <p class="muted small">tags: {set.tags}</p>
    {/if}
    <p class="small">
      {formatNumber(set.favourite_count ?? 0)} favourites · {formatNumber(set.play_count ?? 0)} plays
    </p>
  </section>

  <div class="panel table-scroll difficulties-panel">
    <span class="label">Difficulties</span>
    <table class="data">
      <thead>
        <tr>
          <th>Version</th>
          <th class="num">Stars</th>
          <th class="num">Length</th>
          <th class="num">BPM</th>
          <th class="num">CS</th>
          <th class="num">AR</th>
          <th class="num">OD</th>
          <th class="num">HP</th>
        </tr>
      </thead>
      <tbody>
        {#each set.beatmaps ?? [] as beatmap (beatmap.id)}
          <tr>
            <td>{beatmap.version} <span class="muted small">({beatmap.mode})</span></td>
            <td class="num">{beatmap.difficulty_rating.toFixed(2)}</td>
            <td class="num">{formatLength(beatmap.total_length)}</td>
            <td class="num">{beatmap.bpm ?? '—'}</td>
            <td class="num">{beatmap.cs ?? '—'}</td>
            <td class="num">{beatmap.ar ?? '—'}</td>
            <td class="num">{beatmap.accuracy ?? '—'}</td>
            <td class="num">{beatmap.drain ?? '—'}</td>
          </tr>
        {:else}
          <tr><td colspan="8" class="muted">No difficulties listed.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p><a href="/beatmaps">← Back to beatmaps</a></p>
{/if}

<style>
  .difficulties-panel {
    margin-top: 16px;
  }
</style>
