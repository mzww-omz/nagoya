<script lang="ts">
  import type { Beatmap, Beatmapset, Score } from '$lib/api';
  import ScoreRow from './ScoreRow.svelte';

  interface Props {
    scores: Score[];
    showPosition?: boolean;
    showUser?: boolean;
    showBeatmap?: boolean;
    contextSet?: Beatmapset | null;
    contextBeatmap?: Beatmap | null;
    emptyText?: string;
    rankOffset?: number;
  }

  let {
    scores,
    showPosition = false,
    showUser = false,
    showBeatmap = true,
    contextSet = null,
    contextBeatmap = null,
    emptyText = 'No scores recorded yet.',
    rankOffset = 0
  }: Props = $props();

  const columns = $derived(
    7 + (showBeatmap ? 1 : 0) + (showPosition ? 1 : 0) + (showUser ? 1 : 0)
  );
</script>

<div class="table-scroll">
  <table class="data score-table">
    <thead>
      <tr>
        {#if showPosition}
          <th class="num">#</th>
        {/if}
        <th>Grade</th>
        {#if showBeatmap}
          <th>Beatmap</th>
        {/if}
        {#if showUser}
          <th>Player</th>
        {/if}
        <th class="num">Accuracy</th>
        <th class="score-table__hide-sm">Mods</th>
        <th class="num score-table__hide-sm">Combo</th>
        <th class="num">pp</th>
        <th class="num score-table__hide-md">Score</th>
        <th class="num score-table__hide-sm">Date</th>
      </tr>
    </thead>
    <tbody>
      {#each scores as score, index (score.id)}
        <ScoreRow
          {score}
          {index}
          {showPosition}
          {showUser}
          {showBeatmap}
          {contextSet}
          {contextBeatmap}
          {rankOffset}
        />
      {:else}
        <tr>
          <td colspan={columns} class="score-table__empty">{emptyText}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .score-table {
    min-width: 680px;
  }

  .score-table__empty {
    padding: var(--space-5) !important;
    color: var(--muted);
    text-align: center;
  }

  @media (max-width: 760px) {
    .score-table__hide-md {
      display: none;
    }
  }

  @media (max-width: 640px) {
    .score-table {
      min-width: 0;
    }

    .score-table__hide-sm {
      display: none;
    }

    .score-table th,
    .score-table td {
      padding: 8px 7px;
    }
  }
</style>
