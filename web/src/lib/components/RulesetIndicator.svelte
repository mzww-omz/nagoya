<script lang="ts">
  import { rulesetInfo } from '$lib/domain';
  import Icon from './Icon.svelte';

  let {
    ruleset,
    showLabel = false,
    pill = false,
    size = 'md'
  }: {
    ruleset: string | number | null | undefined;
    showLabel?: boolean;
    pill?: boolean;
    size?: 'sm' | 'md';
  } = $props();

  const info = $derived(rulesetInfo(ruleset));
</script>

<span
  class="ruleset-indicator ruleset-indicator--{size} {pill ? 'ruleset-indicator--pill' : ''}"
  title={info.label}
  aria-label={info.label}
>
  <Icon name={info.icon} />
  {#if showLabel}
    <span class="ruleset-indicator__label">{info.label}</span>
  {/if}
</span>

<style>
  .ruleset-indicator {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    color: var(--c2);
    line-height: 1;
    white-space: nowrap;
  }

  .ruleset-indicator :global(.icon) {
    width: 14px;
    height: 14px;
  }

  .ruleset-indicator--sm :global(.icon) {
    width: 12px;
    height: 12px;
  }

  .ruleset-indicator--pill {
    padding: 5px 9px;
    border-radius: var(--radius-pill);
    background: hsl(var(--hue) 28% 92% / 0.1);
  }

  .ruleset-indicator__label {
    font-family: var(--font-display);
    font-size: 12px;
    font-weight: 600;
  }
</style>
