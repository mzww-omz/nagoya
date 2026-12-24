<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    header: Snippet;
    navigation?: Snippet;
    summary?: Snippet;
    main: Snippet;
    aside?: Snippet;
  }

  let { header, navigation, summary, main, aside }: Props = $props();
</script>

<div class="ui-profile-layout">
  {@render header()}
  {#if navigation}
    <div class="ui-profile-layout__nav">
      {@render navigation()}
    </div>
  {/if}
  {#if summary}
    <div class="ui-profile-layout__summary">
      {@render summary()}
    </div>
  {/if}
  <div class="ui-profile-layout__grid">
    <div class="ui-profile-layout__main">
      {@render main()}
    </div>
    {#if aside}
      <aside class="ui-profile-layout__aside">
        {@render aside()}
      </aside>
    {/if}
  </div>
</div>

<style>
  .ui-profile-layout {
    min-width: 0;
  }

  .ui-profile-layout__nav {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: var(--space-4);
  }

  .ui-profile-layout__summary {
    margin-bottom: var(--space-6);
  }

  .ui-profile-layout__grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    gap: 32px;
    align-items: start;
  }

  .ui-profile-layout__main,
  .ui-profile-layout__aside {
    min-width: 0;
  }

  .ui-profile-layout__aside {
    display: grid;
    gap: 20px;
  }

  @media (max-width: 920px) {
    .ui-profile-layout__grid {
      grid-template-columns: 1fr;
      gap: 24px;
    }

    .ui-profile-layout__aside {
      grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    }
  }
</style>
