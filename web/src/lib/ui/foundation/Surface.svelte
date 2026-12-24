<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    tone?: 'base' | 'raised' | 'interactive';
    padded?: boolean;
    children: Snippet;
  }

  let { tone = 'base', padded = false, children }: Props = $props();
</script>

<div class={`ui-surface ui-surface--${tone}${padded ? ' ui-surface--padded' : ''}`}>
  {@render children()}
</div>

<style>
  .ui-surface {
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .ui-surface--raised {
    background: var(--surface-2);
  }

  .ui-surface--interactive {
    transition:
      background-color var(--transition-fast),
      border-color var(--transition-fast);
  }

  .ui-surface--interactive:hover {
    border-color: var(--line-strong);
    background: var(--surface-hover);
  }

  .ui-surface--padded {
    padding: var(--space-4);
  }
</style>
