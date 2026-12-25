<script lang="ts">
  import { difficultyColor } from '$lib/domain';

  let {
    stars,
    difficulties,
    max = 8,
    showValue = false
  }: {
    stars?: number;
    difficulties?: { name: string; stars: number }[];
    max?: number;
    showValue?: boolean;
  } = $props();

  const sorted = $derived(
    difficulties ? [...difficulties].sort((a, b) => a.stars - b.stars) : []
  );
  const visible = $derived(sorted.slice(0, max));
  const extra = $derived(Math.max(0, sorted.length - max));
  const label = $derived(
    sorted.length
      ? sorted.map((d) => `${d.name} ${d.stars.toFixed(2)} stars`).join(', ')
      : `${(stars ?? 0).toFixed(2)} stars`
  );
</script>

{#if difficulties}
  <span class="beatmap-card__dots" role="img" aria-label="Difficulties: {label}">
    {#each visible as difficulty (difficulty.name)}
      <span
        class="beatmap-card__dot"
        style="--diff-color:{difficultyColor(difficulty.stars)}"
        title="{difficulty.name} · {difficulty.stars.toFixed(2)}★"
      ></span>
    {/each}
    {#if extra > 0}
      <span class="beatmap-card__dot-more">+{extra}</span>
    {/if}
  </span>
{:else if stars !== undefined}
  <span class="difficulty-value" title="{stars.toFixed(2)} stars">
    <span class="beatmap-card__dot" style="--diff-color:{difficultyColor(stars)}"></span>
    {#if showValue}
      <span class="difficulty-value__text">{stars.toFixed(2)}★</span>
    {/if}
  </span>
{/if}

<style>
  .difficulty-value {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }

  .difficulty-value__text {
    color: color-mix(in srgb, var(--diff-color) 45%, var(--c1));
    font-family: var(--font-display);
    font-size: 11.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .beatmap-card__dot {
    width: 6px;
    height: 12px;
    border-radius: var(--radius-pill);
    background: var(--diff-color);
    box-shadow: 0 0 0 1px hsl(var(--hue) 20% 8% / 0.25);
    display: inline-block;
  }
</style>
