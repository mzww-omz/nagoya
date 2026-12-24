<script lang="ts">
  import type { Beatmap } from '$lib/api';
  import { formatLength, rulesetLabel } from '$lib/format';
  import DifficultyIndicator from './DifficultyIndicator.svelte';

  interface Props {
    beatmaps: Beatmap[];
    value: number | null;
    onchange: (id: number) => void;
    label?: string;
  }

  let { beatmaps, value, onchange, label = 'Select difficulty' }: Props = $props();
</script>

<div class="difficulty-selector" role="group" aria-label={label}>
  {#each beatmaps as beatmap (beatmap.id)}
    <button
      type="button"
      class={`difficulty-selector__option${value === beatmap.id ? ' active' : ''}`}
      aria-pressed={value === beatmap.id}
      onclick={() => onchange(beatmap.id)}
    >
      <DifficultyIndicator rating={beatmap.difficulty_rating} label={beatmap.version} />
      <span class="difficulty-selector__meta">
        {rulesetLabel(beatmap.mode)} · {formatLength(beatmap.total_length)}
      </span>
    </button>
  {/each}
</div>

<style>
  .difficulty-selector {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .difficulty-selector__option {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 5px 9px 5px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--ink-soft);
    font-size: 12px;
    transition:
      border-color var(--transition-fast),
      background-color var(--transition-fast);
  }

  .difficulty-selector__option:hover {
    border-color: var(--line-strong);
    background: var(--surface-2);
  }

  .difficulty-selector__option.active {
    border-color: var(--accent-line);
    background: var(--accent-soft);
  }

  .difficulty-selector__meta {
    color: var(--muted);
    white-space: nowrap;
  }

  @media (max-width: 640px) {
    .difficulty-selector__meta {
      display: none;
    }
  }
</style>
