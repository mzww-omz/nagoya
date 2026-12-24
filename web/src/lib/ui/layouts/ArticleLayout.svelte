<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    children: Snippet;
    sidebar?: Snippet;
  }

  let { children, sidebar }: Props = $props();
</script>

<div class="ui-article-layout">
  <div class="ui-article-layout__main">
    {@render children()}
  </div>
  {#if sidebar}
    <aside class="ui-article-layout__aside">
      {@render sidebar()}
    </aside>
  {/if}
</div>

<style>
  .ui-article-layout {
    display: grid;
    grid-template-columns: minmax(0, 760px) 260px;
    justify-content: space-between;
    gap: var(--space-8);
    align-items: start;
  }

  .ui-article-layout__main {
    min-width: 0;
  }

  .ui-article-layout__aside {
    min-width: 0;
  }

  @media (max-width: 900px) {
    .ui-article-layout {
      grid-template-columns: 1fr;
      gap: var(--space-6);
    }
  }
</style>
