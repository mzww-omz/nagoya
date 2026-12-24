<script lang="ts">
  interface Option {
    id: string;
    label: string;
    count?: number;
  }

  interface Props {
    options: Option[];
    value: string;
    label: string;
    onchange: (id: string) => void;
    variant?: 'line' | 'solid';
  }

  let { options, value, label, onchange, variant = 'solid' }: Props = $props();
  const uid = $props.id();

  function onKeydown(event: KeyboardEvent, index: number) {
    let next = index;
    if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
      next = (index + 1) % options.length;
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
      next = (index - 1 + options.length) % options.length;
    } else if (event.key === 'Home') {
      next = 0;
    } else if (event.key === 'End') {
      next = options.length - 1;
    } else {
      return;
    }
    event.preventDefault();
    const target = options[next];
    onchange(target.id);
    document.getElementById(`${uid}-tab-${target.id}`)?.focus();
  }
</script>

<div class={`section-tabs section-tabs--${variant}`} role="tablist" aria-label={label}>
  {#each options as option, index (option.id)}
    <button
      id={`${uid}-tab-${option.id}`}
      type="button"
      role="tab"
      class={`section-tabs__tab${value === option.id ? ' active' : ''}`}
      aria-selected={value === option.id}
      tabindex={value === option.id ? 0 : -1}
      onclick={() => onchange(option.id)}
      onkeydown={(event) => onKeydown(event, index)}
    >
      {option.label}
      {#if option.count !== undefined}
        <span class="section-tabs__count num">{option.count.toLocaleString('en-US')}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .section-tabs {
    display: flex;
    align-items: center;
    gap: 3px;
    width: fit-content;
    max-width: 100%;
    padding: 3px;
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg-deep);
    scrollbar-width: none;
  }

  .section-tabs::-webkit-scrollbar {
    display: none;
  }

  .section-tabs--solid {
    background: var(--surface);
  }

  .section-tabs__tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    padding: 6px 11px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    transition:
      color var(--transition-fast),
      background-color var(--transition-fast),
      box-shadow var(--transition-fast);
  }

  .section-tabs__tab:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .section-tabs__tab.active {
    background: var(--accent-soft);
    color: var(--accent-strong);
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }

  .section-tabs--solid .section-tabs__tab.active {
    background: var(--surface-3);
    color: var(--ink);
    box-shadow: none;
  }

  .section-tabs__count {
    color: var(--muted);
    font-size: 11px;
  }

  .section-tabs__tab.active .section-tabs__count {
    color: var(--ink-soft);
  }
</style>
