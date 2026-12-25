<script lang="ts">
  import Icon from './Icon.svelte';

  let {
    kind = 'empty',
    title,
    description,
    icon = 'circle-info',
    actionLabel,
    onaction,
    href
  }: {
    kind?: 'empty' | 'unavailable' | 'error' | 'loading' | 'auth';
    title?: string;
    description?: string;
    icon?: string;
    actionLabel?: string;
    onaction?: () => void;
    href?: string;
  } = $props();

  const defaultIcon = $derived(
    kind === 'error'
      ? 'triangle-exclamation'
      : kind === 'unavailable'
        ? 'circle-info'
        : kind === 'auth'
          ? 'lock'
          : kind === 'loading'
            ? 'spinner'
            : icon
  );
</script>

<div class="state-panel state-panel--{kind}" role={kind === 'error' ? 'alert' : 'status'}>
  <span class="state-panel__icon {kind === 'loading' ? 'is-spinning' : ''}">
    <Icon name={defaultIcon} />
  </span>
  <div class="state-panel__body">
    {#if title}<p class="state-panel__title">{title}</p>{/if}
    {#if description}<p class="state-panel__description">{description}</p>{/if}
    {#if actionLabel && href}
      <a class="btn btn--secondary btn--sm" href={href}>{actionLabel}</a>
    {:else if actionLabel && onaction}
      <button type="button" class="btn btn--secondary btn--sm" onclick={onaction}>{actionLabel}</button>
    {/if}
  </div>
</div>

<style>
  .state-panel {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 16px;
    border-radius: var(--radius-lg);
    background: var(--b4);
    color: var(--l1);
  }

  .state-panel--error {
    background: color-mix(in srgb, var(--danger) 8%, var(--b4));
  }

  .state-panel--unavailable {
    background: color-mix(in srgb, var(--b3) 70%, var(--b4));
  }

  .state-panel__icon {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: hsl(var(--hue) 26% 86% / 0.1);
    color: var(--h1-soft);
  }

  .state-panel--error .state-panel__icon {
    color: var(--danger);
  }

  .state-panel__icon :global(.icon) {
    width: 15px;
    height: 15px;
  }

  .state-panel__icon.is-spinning {
    animation: state-spin 900ms linear infinite;
  }

  .state-panel__body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }

  .state-panel__title {
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 13.5px;
    font-weight: 700;
  }

  .state-panel__description {
    max-width: 70ch;
    color: var(--l2);
    font-size: 12.5px;
    font-weight: 600;
    line-height: 1.5;
  }

  .state-panel__body :global(.btn) {
    margin-top: 6px;
  }

  @keyframes state-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .state-panel__icon.is-spinning {
      animation: none;
    }
  }
</style>
