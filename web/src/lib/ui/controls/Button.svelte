<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    href?: string;
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger';
    size?: 'sm' | 'md';
    type?: 'button' | 'submit';
    disabled?: boolean;
    onclick?: (event: MouseEvent) => void;
    ariaLabel?: string;
    children: Snippet;
  }

  let {
    href,
    variant = 'secondary',
    size = 'md',
    type = 'button',
    disabled = false,
    onclick,
    ariaLabel,
    children
  }: Props = $props();

  const classes = $derived(`btn btn-${variant}${size === 'sm' ? ' btn-sm' : ''}`);
</script>

{#if href && !disabled}
  <a class={classes} {href} {onclick} aria-label={ariaLabel}>
    {@render children()}
  </a>
{:else if href}
  <span class={classes} aria-disabled="true" aria-label={ariaLabel}>
    {@render children()}
  </span>
{:else}
  <button class={classes} {type} {disabled} {onclick} aria-label={ariaLabel}>
    {@render children()}
  </button>
{/if}
