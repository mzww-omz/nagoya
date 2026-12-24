<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    align?: 'left' | 'right';
    forceOpen?: boolean;
    trigger: Snippet;
    children: Snippet<[{ close: () => void }]>;
  }

  let { label, align = 'right', forceOpen = false, trigger, children }: Props = $props();
  const uid = $props.id();

  let open = $state(false);
  const isOpen = $derived(forceOpen || open);
  let root = $state<HTMLDivElement | null>(null);

  function toggle(event: MouseEvent) {
    event.stopPropagation();
    open = !open;
  }

  function close() {
    open = false;
  }

  function onWindowClick(event: MouseEvent) {
    if (!open || !(event.target instanceof Node)) return;
    if (root && !root.contains(event.target)) close();
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && open) {
      close();
      root?.querySelector<HTMLButtonElement>('.ui-dropdown__trigger')?.focus();
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="ui-dropdown" bind:this={root}>
  <button
    type="button"
    class="ui-dropdown__trigger"
    aria-haspopup="menu"
    aria-expanded={isOpen}
    aria-controls={`${uid}-menu`}
    aria-label={label}
    onclick={toggle}
  >
    {@render trigger()}
  </button>

  {#if isOpen}
    <div id={`${uid}-menu`} class={`ui-dropdown__menu ui-dropdown__menu--${align}`} role="menu">
      {@render children({ close })}
    </div>
  {/if}
</div>

<style>
  .ui-dropdown {
    position: relative;
  }

  .ui-dropdown__trigger {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 34px;
    padding: 2px 8px 2px 3px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--ink-soft);
    font-size: 12px;
    font-weight: 500;
    transition:
      border-color var(--transition-fast),
      background-color var(--transition-fast);
  }

  .ui-dropdown__trigger:hover,
  .ui-dropdown__trigger[aria-expanded='true'] {
    border-color: var(--line);
    background: var(--surface);
    color: var(--ink);
  }

  .ui-dropdown__menu {
    position: absolute;
    top: calc(100% + 8px);
    z-index: 120;
    display: grid;
    min-width: 196px;
    padding: 6px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
  }

  .ui-dropdown__menu--right {
    right: 0;
  }

  .ui-dropdown__menu--left {
    left: 0;
  }

  .ui-dropdown__menu :global(a),
  .ui-dropdown__menu :global(button) {
    display: block;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-soft);
    font-size: 13px;
    text-align: left;
    text-decoration: none;
  }

  .ui-dropdown__menu :global(a:hover),
  .ui-dropdown__menu :global(button:hover) {
    background: var(--surface-3);
    color: var(--ink);
  }
</style>
