<script lang="ts">
  import type { Beatmap, Beatmapset, Score } from '$lib/api';
  import { formatDate, formatNumber, formatPercent, formatPp, rulesetLabel } from '$lib/format';
  import GradeIndicator from './GradeIndicator.svelte';
  import ModIndicator from './ModIndicator.svelte';
  import PlayerIdentity from '../community/PlayerIdentity.svelte';

  interface Props {
    score: Score;
    index: number;
    showPosition?: boolean;
    showUser?: boolean;
    showBeatmap?: boolean;
    contextSet?: Beatmapset | null;
    contextBeatmap?: Beatmap | null;
    rankOffset?: number;
  }

  let {
    score,
    index,
    showPosition = false,
    showUser = false,
    showBeatmap = true,
    contextSet = null,
    contextBeatmap = null,
    rankOffset = 0
  }: Props = $props();

  const set = $derived(score.beatmapset ?? contextSet);
  const beatmap = $derived(score.beatmap ?? contextBeatmap);
</script>

<tr class="score-row">
  {#if showPosition}
    <td class="num score-row__rank">{score.position ?? rankOffset + index + 1}</td>
  {/if}
  <td class="score-row__grade">
    <GradeIndicator rank={score.rank} />
  </td>
  {#if showBeatmap}
    <td class="score-row__beatmap">
      {#if set}
        <a class="score-row__title" href="/beatmaps/{set.id}">{set.artist} – {set.title}</a>
        {#if beatmap}
          <span class="score-row__sub">
            {beatmap.version}
            {#if beatmap.mode}· {rulesetLabel(beatmap.mode)}{/if}
          </span>
        {/if}
      {:else}
        <span class="score-row__title">Beatmap #{score.beatmap_id}</span>
        {#if beatmap}
          <span class="score-row__sub">{beatmap.version}</span>
        {/if}
      {/if}
    </td>
  {/if}
  {#if showUser}
    <td class="score-row__player">
      {#if score.user}
        <PlayerIdentity user={score.user} size="xs" showMeta={false} />
      {:else}
        <span class="muted">User #{score.user_id ?? '?'}</span>
      {/if}
    </td>
  {/if}
  <td class="num score-row__accuracy">{formatPercent(score.accuracy)}</td>
  <td class="score-row__mods">
    <ModIndicator mods={score.mods} />
  </td>
  <td class="num score-row__combo">{formatNumber(score.max_combo)}x</td>
  <td class="num score-row__pp">{score.pp !== undefined ? formatPp(score.pp) : '—'}</td>
  <td class="num score-row__score">{formatNumber(score.total_score)}</td>
  <td class="num score-row__date">{formatDate(score.started_at ?? score.ended_at)}</td>
</tr>

<style>
  .score-row__rank {
    width: 48px;
    color: var(--muted-strong);
    font-weight: 600;
  }

  .score-row__beatmap {
    max-width: 380px;
    min-width: 210px;
  }

  .score-row__title {
    display: block;
    overflow: hidden;
    color: var(--ink);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .score-row__title:hover {
    color: var(--accent-strong);
  }

  .score-row__sub {
    display: block;
    margin-top: 1px;
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .score-row__player {
    max-width: 180px;
  }

  .score-row__accuracy {
    color: var(--ink-soft);
  }

  .score-row__pp {
    color: var(--gold);
    font-weight: 600;
  }

  @media (max-width: 760px) {
    .score-row__score {
      display: none;
    }
  }

  @media (max-width: 640px) {
    .score-row__mods,
    .score-row__combo,
    .score-row__date {
      display: none;
    }

    .score-row__beatmap {
      min-width: 0;
      max-width: none;
    }
  }
</style>
