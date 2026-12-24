<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    content: string;
    open?: boolean;
    children: Snippet;
  }

  let { content, open = false, children }: Props = $props();
  const uid = $props.id();
</script>

<span class={`ui-tooltip${open ? ' ui-tooltip--open' : ''}`}>
  <span class="ui-tooltip__trigger" aria-describedby={uid}>
    {@render children()}
  </span>
  <span class="ui-tooltip__bubble" role="tooltip" id={uid}>{content}</span>
</span>

<style>
  .ui-tooltip {
    position: relative;
    display: inline-flex;
  }

  .ui-tooltip__trigger {
    display: inline-flex;
    border-radius: var(--radius-xs);
  }

  .ui-tooltip__bubble {
    position: absolute;
    bottom: calc(100% + 7px);
    left: 50%;
    z-index: 140;
    width: max-content;
    max-width: 240px;
    padding: 5px 8px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    color: var(--ink);
    font-size: 12px;
    line-height: 1.35;
    text-align: center;
    opacity: 0;
    pointer-events: none;
    transform: translate(-50%, 3px);
    transition:
      opacity var(--transition-fast),
      transform var(--transition-fast);
  }

  .ui-tooltip:hover .ui-tooltip__bubble,
  .ui-tooltip:focus-within .ui-tooltip__bubble,
  .ui-tooltip--open .ui-tooltip__bubble {
    opacity: 1;
    transform: translate(-50%, 0);
  }
</style>
