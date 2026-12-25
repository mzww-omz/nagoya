<script lang="ts">
  import Icon from './Icon.svelte';

  export interface TabItem {
    id: string;
    label: string;
    count?: number | null;
    icon?: string;
  }

  const propsId = $props.id();
  let {
    tabs,
    active,
    onchange,
    label = 'Tabs',
    variant = 'underline',
    id = propsId
  }: {
    tabs: TabItem[];
    active: string;
    onchange: (id: string) => void;
    label?: string;
    variant?: 'underline' | 'pills';
    id?: string;
  } = $props();

  let host: HTMLDivElement | undefined = $state();

  function activate(item: TabItem) {
    if (item.id !== active) onchange(item.id);
  }

  function onkeydown(event: KeyboardEvent) {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const items = [...(host?.querySelectorAll<HTMLButtonElement>('[role="tab"]') ?? [])];
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (current < 0) return;
    event.preventDefault();
    let next = current;
    if (event.key === 'ArrowLeft') next = (current - 1 + items.length) % items.length;
    if (event.key === 'ArrowRight') next = (current + 1) % items.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = items.length - 1;
    const target = tabs[next];
    if (!target) return;
    items[next]?.focus();
    activate(target);
  }
</script>

<div
  bind:this={host}
  class="section-tabs section-tabs--{variant}"
  role="tablist"
  aria-label={label}
  tabindex="-1"
  onkeydown={onkeydown}
>
  {#each tabs as tab (tab.id)}
    <button
      type="button"
      class="section-tab {tab.id === active ? 'is-active' : ''}"
      role="tab"
      id="{id}-tab-{tab.id}"
      aria-selected={tab.id === active}
      tabindex={tab.id === active ? 0 : -1}
      onclick={() => activate(tab)}
    >
      {#if tab.icon}
        <Icon name={tab.icon} />
      {/if}
      <span>{tab.label}</span>
      {#if tab.count !== undefined && tab.count !== null}
        <span class="section-tab__count">{tab.count.toLocaleString('en-US')}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .section-tabs {
    display: flex;
    align-items: center;
    gap: 20px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .section-tabs::-webkit-scrollbar {
    display: none;
  }

  .section-tabs--underline {
    border-bottom: 1px solid hsl(var(--hue) 18% 60% / 0.18);
  }

  .section-tabs--pills {
    gap: 4px;
    flex-wrap: wrap;
    overflow: visible;
  }

  .section-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 0 10px;
    border: 0;
    background: transparent;
    color: var(--l2);
    font-family: var(--font-display);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--dur-fast) ease;
  }

  .section-tab :global(.icon) {
    width: 15px;
    height: 15px;
  }

  .section-tab:hover {
    color: var(--c1);
  }

  .section-tab.is-active {
    color: var(--c1);
    font-weight: 700;
  }

  .section-tabs--underline .section-tab.is-active::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 4px;
    border-radius: var(--radius-pill);
    background: var(--h1);
  }

  .section-tabs--pills .section-tab {
    padding: 6px 10px;
    border-radius: var(--radius-pill);
    font-size: 12.5px;
  }

  .section-tabs--pills .section-tab:hover {
    background: hsl(var(--hue) 35% 82% / 0.1);
  }

  .section-tabs--pills .section-tab.is-active {
    background: hsl(var(--hue) 38% 86% / 0.16);
    color: var(--c1);
  }

  .section-tabs--pills .section-tab.is-active :global(.icon) {
    color: var(--h1-soft);
  }

  .section-tab__count {
    color: var(--f1);
    font-family: var(--font);
    font-size: 11.5px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .section-tab.is-active .section-tab__count {
    color: var(--l1);
  }
</style>
