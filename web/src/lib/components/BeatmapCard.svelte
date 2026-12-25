<script lang="ts">
  import type { Beatmapset } from '$lib/api';
  import { rulesetInfo, statusColor, statusLabel } from '$lib/domain';
  import DifficultyIndicator from './DifficultyIndicator.svelte';
  import Icon from './Icon.svelte';
  import RulesetIndicator from './RulesetIndicator.svelte';

  let { beatmapset }: { beatmapset: Beatmapset } = $props();

  const beatmaps = $derived(beatmapset.beatmaps ?? []);
  const modes = $derived([
    ...new Set(
      beatmaps.map((beatmap) => rulesetInfo(beatmap.mode ?? String(beatmap.mode_int)).id)
    )
  ]);
  const difficulties = $derived(
    beatmaps.map((beatmap) => ({
      name: beatmap.version,
      stars: beatmap.difficulty_rating
    }))
  );
  const cover = $derived(
    beatmapset.covers?.card ??
      beatmapset.covers?.['cover@2x'] ??
      beatmapset.covers?.cover ??
      beatmapset.covers?.list ??
      null
  );
  const status = $derived(beatmapset.status ?? 'unknown');
</script>

<a
  class="beatmap-card {!cover ? 'beatmap-card--no-cover' : ''}"
  href="/beatmaps/{beatmapset.id}"
  aria-label="{beatmapset.title} by {beatmapset.artist}, mapped by {beatmapset.creator}"
>
  {#if cover}
    <span class="beatmap-card__backdrop" aria-hidden="true"><img src={cover} alt="" /></span>
    <span class="beatmap-card__cover-wrap">
      <img class="beatmap-card__cover" src={cover} alt="" width="600" height="600" loading="lazy" />
    </span>
  {:else}
    <span class="beatmap-card__backdrop" aria-hidden="true"></span>
    <span class="beatmap-card__cover-wrap">
      <span class="beatmap-card__cover beatmap-card__cover--fallback" role="img" aria-label="No cover artwork">
        <Icon name="music" />
      </span>
    </span>
  {/if}
  <span class="beatmap-card__body">
    <span class="beatmap-card__head">
      <span class="beatmap-card__title" title={beatmapset.title}>{beatmapset.title}</span>
      <span
        class="status-badge"
        style="--status-color:{statusColor(status)}"
        title={statusLabel(status)}>{statusLabel(status)}</span
      >
    </span>
    <span class="beatmap-card__artist" title={beatmapset.artist}>by {beatmapset.artist}</span>
    <span class="beatmap-card__mapper" title="mapped by {beatmapset.creator}"
      >mapped by {beatmapset.creator}</span
    >
    <span class="beatmap-card__foot">
      <span class="beatmap-card__modes" aria-label="Rulesets: {modes.map((m) => rulesetInfo(m).label).join(', ')}">
        {#each modes as mode (mode)}
          <span class="beatmap-card__mode" title={rulesetInfo(mode).label}>
            <RulesetIndicator ruleset={mode} size="sm" />
          </span>
        {/each}
      </span>
      {#if difficulties.length > 0}
        <DifficultyIndicator {difficulties} />
      {/if}
    </span>
  </span>
</a>

<style>
  .beatmap-card {
    text-decoration: none;
    color: inherit;
    min-height: 108px;
  }

  .beatmap-card__body {
    justify-content: center;
  }

  .beatmap-card__title,
  .beatmap-card__artist,
  .beatmap-card__mapper,
  .beatmap-card__head,
  .beatmap-card__foot {
    display: block;
  }

  .beatmap-card__head {
    display: flex;
  }

  .beatmap-card__foot {
    display: flex;
  }

  .beatmap-card__artist,
  .beatmap-card__mapper {
    display: block;
  }

  .beatmap-card__mode :global(.ruleset-indicator) {
    color: inherit;
  }

  .beatmap-card__cover-wrap {
    display: block;
  }

  .beatmap-card__cover {
    display: block;
  }
</style>
