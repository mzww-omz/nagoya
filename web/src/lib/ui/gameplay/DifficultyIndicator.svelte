<script lang="ts">
  import { difficultyBand, formatStars } from '$lib/format';

  interface Props {
    rating: number;
    label?: string;
    mode?: string | number;
    title?: string;
  }

  let { rating, label, mode, title }: Props = $props();
  const band = $derived(difficultyBand(rating));
</script>

<span
  class={`diff-pill diff-pill--${band}`}
  title={title ?? (label ? `${label} · ${formatStars(rating)}` : formatStars(rating))}
>
  <span class="num diff-indicator__rating">{formatStars(rating)}</span>
  {#if label}
    <span class="diff-indicator__label">{label}</span>
  {/if}
  {#if mode}
    <span class="ruleset-indicator-dot" data-mode={String(mode)} aria-hidden="true"></span>
  {/if}
</span>

<style>
  .diff-indicator__rating {
    font-weight: 600;
  }

  .diff-indicator__label {
    max-width: 16ch;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .ruleset-indicator-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--muted);
    opacity: 0.9;
  }

  .ruleset-indicator-dot[data-mode='0'],
  .ruleset-indicator-dot[data-mode='osu'] { background: var(--mode-osu); }
  .ruleset-indicator-dot[data-mode='1'],
  .ruleset-indicator-dot[data-mode='taiko'] { background: var(--mode-taiko); }
  .ruleset-indicator-dot[data-mode='2'],
  .ruleset-indicator-dot[data-mode='fruits'],
  .ruleset-indicator-dot[data-mode='catch'] { background: var(--mode-fruits); }
  .ruleset-indicator-dot[data-mode='3'],
  .ruleset-indicator-dot[data-mode='mania'] { background: var(--mode-mania); }
</style>
