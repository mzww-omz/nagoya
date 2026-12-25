<script lang="ts">
  import type { Score } from '$lib/api';
  import { rulesetInfo, scoreMods } from '$lib/domain';
  import { formatDate, formatNumber, formatPercent, formatPp } from '$lib/format';
  import GradeIndicator from './GradeIndicator.svelte';
  import Icon from './Icon.svelte';
  import ModIndicator from './ModIndicator.svelte';
  import PlayerIdentity from './PlayerIdentity.svelte';

  let {
    score,
    rank,
    showPlayer = false,
    showBeatmap = true
  }: {
    score: Score;
    rank?: number | null;
    showPlayer?: boolean;
    showBeatmap?: boolean;
  } = $props();

  const failed = $derived(!score.passed);
  const ruleset = $derived(rulesetInfo(score.ruleset_id));
  const mods = $derived(scoreMods(score));
  const set = $derived(score.beatmapset);
  const beatmap = $derived(score.beatmap);
  const title = $derived(set?.title ?? `Beatmap #${score.beatmap_id}`);
  const artist = $derived(set?.artist ?? '');
  const version = $derived(beatmap?.version ?? '');
  const href = $derived(set ? `/beatmaps/${set.id}` : null);
  const accuracy = $derived(formatPercent(score.accuracy));
  const ppLabel = $derived(
    failed ? 'Failed' : score.pp === undefined ? 'Unranked' : `${formatPp(score.pp)} pp`
  );
</script>

<article class="score-row {failed ? 'is-failed' : ''}" aria-label="{title} score">
  <div class="score-row__grade">
    <GradeIndicator grade={score.rank} failed={failed} />
  </div>
  <div class="score-row__main">
    {#if showPlayer && score.user}
      <div class="score-row__title score-row__title--player">
        <span class="score-row__rank">#{rank ?? score.position ?? '—'}</span>
        <PlayerIdentity user={score.user} href="/users/{score.user.id}" />
      </div>
      <div class="score-row__sub">
        <span class="score-row__ruleset" title={ruleset.label}><Icon name={ruleset.icon} /></span>
        <span>{formatDate(score.started_at)}</span>
        <span class="dot" aria-hidden="true"></span>
        <span>{formatNumber(score.total_score)}</span>
        <span class="dot" aria-hidden="true"></span>
        <span>{formatNumber(score.max_combo)}x</span>
      </div>
    {:else if showBeatmap}
      <div class="score-row__title">
        {#if href}
          <a href={href} title="{artist} – {title}">{title}</a>
        {:else}
          {title}
        {/if}
        {#if version}
          <span class="score-row__diff">[{version}]</span>
        {/if}
      </div>
      <div class="score-row__sub">
        <span class="score-row__ruleset" title={ruleset.label}><Icon name={ruleset.icon} /></span>
        {#if artist}<span>{artist}</span>{/if}
        <span class="dot" aria-hidden="true"></span>
        <span>{formatDate(score.started_at)}</span>
        <span class="dot score-row__sub-extra" aria-hidden="true"></span>
        <span class="score-row__sub-extra">{formatNumber(score.total_score)}</span>
      </div>
    {:else}
      <div class="score-row__title">{formatDate(score.started_at)}</div>
      <div class="score-row__sub">
        <span>{formatNumber(score.total_score)}</span>
        <span class="dot" aria-hidden="true"></span>
        <span>{formatNumber(score.max_combo)}x</span>
      </div>
    {/if}
  </div>
  <div class="score-row__mods">
    <ModIndicator {mods} />
    {#if mods.length === 0}
      <span class="sr-only">No mods</span>
    {/if}
  </div>
  <div class="score-row__stats">
    <span class="score-row__acc" title="Accuracy">{accuracy}</span>
    <span class="score-row__pp {failed ? 'is-failed' : ''}" title={ppLabel}>{ppLabel}</span>
  </div>
</article>

<style>
  .score-row__title a {
    color: inherit;
    text-decoration: none;
  }

  .score-row__title a:hover {
    color: var(--h1-soft);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .score-row__title--player {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .score-row__rank {
    flex: none;
    color: var(--l2);
    font-family: var(--font-display);
    font-size: 11.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .score-row__sub .score-row__ruleset {
    display: inline-flex;
    align-items: center;
    color: var(--l2);
  }

  .score-row__sub .score-row__ruleset :global(.icon) {
    width: 13px;
    height: 13px;
  }

  .score-row__pp {
    display: block;
  }

  .score-row__pp.is-failed {
    color: var(--danger);
    font-size: 13px;
    letter-spacing: 0;
  }

  .score-row__stats {
    grid-template-columns: 66px 78px;
    justify-content: end;
  }

  .score-row__acc,
  .score-row__pp {
    min-width: 0;
  }

  @media (max-width: 760px) {
    .score-row__sub-extra,
    .score-row__sub .dot:has(+ .score-row__sub-extra) {
      display: none;
    }

    .score-row__stats {
      grid-template-columns: 56px 68px;
    }
  }

  @media (max-width: 520px) {
    .score-row__stats {
      grid-template-columns: 52px 66px;
    }
  }
</style>
