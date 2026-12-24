<script lang="ts">
  import Button from '../controls/Button.svelte';

  interface Props {
    page: number;
    totalPages: number;
    hasNext: boolean;
    onchange: (page: number) => void;
    label?: string;
  }

  let { page, totalPages, hasNext, onchange, label = 'Pagination' }: Props = $props();
</script>

<nav class="ui-pagination" aria-label={label}>
  <Button
    variant="secondary"
    size="sm"
    disabled={page <= 1}
    onclick={() => onchange(page - 1)}
    ariaLabel="Previous page"
  >
    ← Previous
  </Button>
  <span class="ui-pagination__status num">Page {page} / {totalPages}</span>
  <Button
    variant="secondary"
    size="sm"
    disabled={!hasNext}
    onclick={() => onchange(page + 1)}
    ariaLabel="Next page"
  >
    Next →
  </Button>
</nav>

<style>
  .ui-pagination {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .ui-pagination__status {
    color: var(--muted);
    font-size: 12px;
    white-space: nowrap;
  }
</style>
