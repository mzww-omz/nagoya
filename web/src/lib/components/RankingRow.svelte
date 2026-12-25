<script lang="ts">
  import type { RankingEntry, RankingType } from '$lib/api';
  import { formatNumber, formatPercent100, formatPp } from '$lib/format';
  import PlayerIdentity from './PlayerIdentity.svelte';

  let {
    entry,
    rank,
    type = 'performance',
    countryMode = false,
    selected = false,
    onselect
  }: {
    entry: RankingEntry;
    rank: number;
    type?: RankingType;
    countryMode?: boolean;
    selected?: boolean;
    onselect?: (entry: RankingEntry, rank: number) => void;
  } = $props();

  const displayRank = $derived(countryMode ? (entry.country_rank ?? rank) : (entry.global_rank ?? rank));
  const globalRank = $derived(entry.global_rank ?? rank);

  function activate() {
    onselect?.(entry, rank);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.target !== event.currentTarget) return;
    if (event.key === ' ' || event.key === 'Enter') {
      event.preventDefault();
      activate();
    }
  }
</script>

<tr
  class="ranking-row {selected ? 'is-selected' : ''}"
  tabindex="0"
  aria-selected={selected}
  onclick={activate}
  onkeydown={onkeydown}
>
  <td class="ranking-row__rank" title={countryMode ? `Global #${formatNumber(globalRank)}` : `Rank #${formatNumber(globalRank)}`}>
    #{formatNumber(displayRank)}
  </td>
  <td class="ranking-row__player">
    <PlayerIdentity user={entry.user} href={entry.user ? `/users/${entry.user.id}` : null} showOnline />
  </td>
  <td class="ranking-row__num ranking-row__num--secondary">{formatPercent100(entry.hit_accuracy)}</td>
  <td class="ranking-row__num ranking-row__num--secondary">{formatNumber(entry.play_count)}</td>
  <td
    class="ranking-row__num ranking-row__num--secondary {type === 'score' ? 'is-primary-sort' : ''}">{formatNumber(entry.ranked_score)}</td
  >
  <td class="ranking-row__num ranking-row__num--pp {type === 'performance' ? 'is-primary-sort' : ''}">
    {formatPp(entry.pp)}<span class="unit">pp</span>
  </td>
</tr>

<style>
  .ranking-row__num.is-primary-sort {
    color: var(--c1);
    font-weight: 700;
  }

  .ranking-row__num--pp.is-primary-sort {
    font-size: 14px;
  }
</style>
