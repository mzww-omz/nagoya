<script lang="ts">
  import type { Beatmapset } from '$lib/api';
  import { statusLabel, statusTone } from '$lib/format';
  import BeatmapCover from './BeatmapCover.svelte';
  import DifficultyIndicator from './DifficultyIndicator.svelte';
  import RulesetIndicator from './RulesetIndicator.svelte';
  import Pill from '../foundation/Pill.svelte';

  interface Props {
    set: Beatmapset;
    variant?: 'row' | 'compact' | 'search';
    maxDifficulties?: number;
    showStatus?: boolean;
    showSource?: boolean;
  }

  let {
    set,
    variant = 'row',
    maxDifficulties = 3,
    showStatus = true,
    showSource = false
  }: Props = $props();

  const firstMode = $derived(set.beatmaps?.[0]?.mode);
</script>

<article class={`beatmap-card beatmap-card--${variant}`}>
  <a class="beatmap-card__cover" href="/beatmaps/{set.id}" tabindex="-1" aria-hidden="true">
    <BeatmapCover title={set.title} artist={set.artist} id={set.id} size={variant === 'compact' ? 'sm' : 'md'} />
  </a>

  <div class="beatmap-card__body">
    <div class="beatmap-card__head">
      <h2 class="beatmap-card__title">
        <a href="/beatmaps/{set.id}">
          {set.artist} <span>– {set.title}</span>
        </a>
      </h2>
      {#if showStatus}
        <Pill tone={statusTone(set.status)}>{statusLabel(set.status)}</Pill>
      {/if}
    </div>

    <div class="beatmap-card__meta">
      <span>
        mapped by <a href="/users/{encodeURIComponent(set.creator)}">{set.creator}</a>
      </span>
      {#if set.bpm}
        <span class="num">{Math.round(set.bpm)} BPM</span>
      {/if}
      <span>
        {set.beatmaps?.length ?? 0}
        {(set.beatmaps?.length ?? 0) === 1 ? 'difficulty' : 'difficulties'}
      </span>
      {#if firstMode !== undefined}
        <RulesetIndicator mode={firstMode} />
      {/if}
      {#if showSource && set.source}
        <span class="beatmap-card__source">{set.source}</span>
      {/if}
    </div>

    {#if set.beatmaps && set.beatmaps.length > 0}
      <div class="beatmap-card__diffs" aria-label="Difficulties">
        {#each set.beatmaps.slice(0, maxDifficulties) as beatmap (beatmap.id)}
          <a class="beatmap-card__diff-link" href="/beatmaps/{set.id}?diff={beatmap.id}">
            <DifficultyIndicator
              rating={beatmap.difficulty_rating}
              label={beatmap.version}
              mode={variant === 'row' ? beatmap.mode : undefined}
            />
          </a>
        {/each}
        {#if set.beatmaps.length > maxDifficulties}
          <span class="beatmap-card__more-diffs">+{set.beatmaps.length - maxDifficulties} more</span>
        {/if}
      </div>
    {/if}
  </div>
</article>

<style>
  .beatmap-card {
    display: flex;
    gap: 14px;
    min-width: 0;
    padding: 14px 16px;
    border-bottom: 1px solid var(--line-soft);
    transition: background-color var(--transition-fast);
  }

  .beatmap-card:hover {
    background: var(--surface-hover);
  }

  .beatmap-card--compact {
    gap: 11px;
    padding: 10px 0;
  }

  .beatmap-card--search {
    gap: 12px;
    padding: 12px 14px;
  }

  .beatmap-card__cover {
    flex: none;
  }

  .beatmap-card__body {
    display: grid;
    align-content: start;
    gap: 2px;
    flex: 1;
    min-width: 0;
  }

  .beatmap-card__head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .beatmap-card__title {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    line-height: 1.35;
  }

  .beatmap-card--compact .beatmap-card__title,
  .beatmap-card--search .beatmap-card__title {
    font-size: 13px;
  }

  .beatmap-card--compact .beatmap-card__title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .beatmap-card__title a {
    color: var(--ink);
  }

  .beatmap-card__title span {
    color: var(--ink-soft);
    font-weight: 400;
  }

  .beatmap-card__title a:hover {
    color: var(--accent-strong);
  }

  .beatmap-card__meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px 10px;
    color: var(--muted);
    font-size: 12px;
  }

  .beatmap-card__meta a {
    color: var(--ink-soft);
  }

  .beatmap-card__source {
    overflow: hidden;
    max-width: 180px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .beatmap-card__diffs {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 6px;
  }

  .beatmap-card__diff-link {
    display: inline-flex;
    border-radius: var(--radius-pill);
  }

  .beatmap-card__diff-link:hover {
    filter: brightness(1.12);
  }

  .beatmap-card__more-diffs {
    color: var(--muted);
    font-size: 11px;
  }

  @media (max-width: 640px) {
    .beatmap-card {
      gap: 12px;
      padding: 12px;
    }

    .beatmap-card__cover :global(.cover) {
      width: 46px;
      height: 46px;
    }

    .beatmap-card__head {
      flex-direction: column;
      gap: 4px;
    }

    .beatmap-card__title {
      font-size: 14px;
    }

    .beatmap-card--compact .beatmap-card__title {
      font-size: 13px;
    }
  }
</style>
