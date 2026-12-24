<script lang="ts">
  import type { RankingEntry, RankingType } from '$lib/api';
  import { formatNumber, formatPercent100, formatPp } from '$lib/format';
  import PlayerIdentity from './PlayerIdentity.svelte';

  interface Props {
    entry: RankingEntry;
    index: number;
    pageNumber: number;
    pageSize?: number;
    type: RankingType;
    countryFilter?: boolean;
  }

  let { entry, index, pageNumber, pageSize = 50, type, countryFilter = false }: Props = $props();

  const rankValue = $derived(
    countryFilter
      ? (entry.country_rank ?? (pageNumber - 1) * pageSize + index + 1)
      : (entry.global_rank ?? (pageNumber - 1) * pageSize + index + 1)
  );
  const mobileMeta = $derived(
    `${formatPercent100(entry.hit_accuracy)} acc · ${formatNumber(entry.play_count)} plays`
  );
</script>

<tr class="ranking-row">
  <td class="num ranking-row__rank">
    <span class="ranking-row__rank-main">{rankValue}</span>
    {#if countryFilter && entry.global_rank !== null}
      <span class="ranking-row__rank-sub">global #{entry.global_rank}</span>
    {/if}
  </td>
  <td class="ranking-row__player">
    {#if entry.user}
      <PlayerIdentity user={entry.user} size="sm" meta={mobileMeta} />
    {:else}
      <span class="muted">Unknown player</span>
    {/if}
  </td>
  <td class={`num ranking-row__cell${type === 'performance' ? ' ranking-row__cell--focus' : ''}`}>
    {formatPp(entry.pp)}
  </td>
  <td class={`num ranking-row__cell${type === 'score' ? ' ranking-row__cell--focus' : ''}`}>
    {formatNumber(entry.ranked_score)}
  </td>
  <td class="num ranking-row__cell ranking-row__cell--secondary">{formatPercent100(entry.hit_accuracy)}</td>
  <td class="num ranking-row__cell ranking-row__cell--tertiary">{formatNumber(entry.play_count)}</td>
</tr>

<style>
  .ranking-row__rank {
    width: 78px;
    font-weight: 600;
    color: var(--ink);
  }

  .ranking-row__rank-main {
    display: block;
  }

  .ranking-row__rank-sub {
    display: block;
    color: var(--muted);
    font-size: 10px;
    font-weight: 400;
  }

  .ranking-row__player {
    min-width: 220px;
  }

  .ranking-row__cell {
    color: var(--ink-soft);
    font-size: 13px;
  }

  .ranking-row__cell--focus {
    color: var(--gold);
    font-weight: 600;
  }

  @media (max-width: 700px) {
    .ranking-row__cell--secondary,
    .ranking-row__cell--tertiary {
      display: none;
    }

    .ranking-row__rank {
      width: 52px;
    }

    .ranking-row__player {
      min-width: 0;
    }

    .ranking-row__rank-sub {
      font-size: 9px;
    }
  }
</style>
