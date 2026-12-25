<script lang="ts">
  import Icon from './Icon.svelte';

  let {
    page,
    totalPages,
    onchange,
    variant = 'full',
    label = 'Pagination'
  }: {
    page: number;
    totalPages: number;
    onchange: (page: number) => void;
    variant?: 'full' | 'compact';
    label?: string;
  } = $props();

  const safeTotal = $derived(Math.max(1, totalPages));
  const pageItems = $derived.by(() => {
    if (safeTotal <= 7) {
      return Array.from({ length: safeTotal }, (_, index) => index + 1);
    }
    const items: (number | 'ellipsis')[] = [1];
    const start = Math.max(2, page - 2);
    const end = Math.min(safeTotal - 1, page + 2);
    if (start > 2) items.push('ellipsis');
    for (let n = start; n <= end; n += 1) items.push(n);
    if (end < safeTotal - 1) items.push('ellipsis');
    items.push(safeTotal);
    return items;
  });

  function go(next: number) {
    if (next < 1 || next > safeTotal || next === page) return;
    onchange(next);
  }
</script>

<nav class="pagination pagination--{variant}" aria-label={label}>
  {#if variant === 'compact'}
    <button
      type="button"
      class="page-btn page-btn--arrow"
      disabled={page <= 1}
      aria-label="Previous page"
      onclick={() => go(page - 1)}
    >
      <Icon name="chevron-left" />
    </button>
    <span class="pagination__status">page {page} of {safeTotal}</span>
    <button
      type="button"
      class="page-btn page-btn--arrow"
      disabled={page >= safeTotal}
      aria-label="Next page"
      onclick={() => go(page + 1)}
    >
      <Icon name="chevron-right" />
    </button>
  {:else}
    <button
      type="button"
      class="page-btn page-btn--quick"
      disabled={page <= 1}
      onclick={() => go(page - 1)}
    >
      <Icon name="chevron-left" />
      <span class="page-btn__label">prev</span>
    </button>
    <span class="pagination__pages">
      {#each pageItems as item, index (item === 'ellipsis' ? `e-${index}` : item)}
        {#if item === 'ellipsis'}
          <span class="pagination__ellipsis" aria-hidden="true">…</span>
        {:else}
          <button
            type="button"
            class="page-btn page-btn--number {item === page ? 'is-active' : ''}"
            aria-current={item === page ? 'page' : undefined}
            aria-label="Page {item}"
            onclick={() => go(item)}
          >
            {item}
          </button>
        {/if}
      {/each}
    </span>
    <button
      type="button"
      class="page-btn page-btn--quick"
      disabled={page >= safeTotal}
      onclick={() => go(page + 1)}
    >
      <span class="page-btn__label">next</span>
      <Icon name="chevron-right" />
    </button>
  {/if}
</nav>
