<script lang="ts">
  import Icon from './Icon.svelte';

  interface HeaderTab {
    id: string;
    label: string;
  }

  let {
    title,
    icon = 'layer-group',
    tabs,
    activeTab,
    onTabChange,
    actions
  }: {
    title: string;
    icon?: string;
    tabs?: HeaderTab[];
    activeTab?: string;
    onTabChange?: (id: string) => void;
    actions?: import('svelte').Snippet;
  } = $props();

  let tabsHost: HTMLDivElement | undefined = $state();

  function onTabKeydown(event: KeyboardEvent) {
    if (!tabs || !onTabChange) return;
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const items = [...(tabsHost?.querySelectorAll<HTMLButtonElement>('.header-tab') ?? [])];
    const current = items.indexOf(document.activeElement as HTMLButtonElement);
    if (current < 0) return;
    event.preventDefault();
    let next = current;
    if (event.key === 'ArrowLeft') next = (current - 1 + items.length) % items.length;
    if (event.key === 'ArrowRight') next = (current + 1) % items.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = items.length - 1;
    const tab = tabs[next];
    if (!tab) return;
    items[next]?.focus();
    onTabChange(tab.id);
  }
</script>

<header class="page-header">
  <div class="page-header__title-row">
    <span class="page-header__icon" aria-hidden="true"><Icon name={icon} /></span>
    <h1 class="page-header__title" title={title}>{title}</h1>
    {#if actions}
      <div class="page-header__actions">{@render actions()}</div>
    {/if}
  </div>
  {#if tabs && tabs.length > 0 && activeTab && onTabChange}
    <div class="page-header__tabs-row">
      <div class="header-tabs" role="tablist" aria-label="{title} sections" tabindex="-1" bind:this={tabsHost} onkeydown={onTabKeydown}>
        {#each tabs as tab (tab.id)}
          <button
            type="button"
            class="header-tab {tab.id === activeTab ? 'is-active' : ''}"
            role="tab"
            aria-selected={tab.id === activeTab}
            tabindex={tab.id === activeTab ? 0 : -1}
            onclick={() => onTabChange(tab.id)}
          >
            {tab.label}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</header>

<style>
  .page-header__actions {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .page-header__title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }

  @media (max-width: 760px) {
    .page-header__title {
      max-width: 100%;
    }
  }
</style>
