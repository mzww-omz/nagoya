<script lang="ts">
  import type { Snippet } from 'svelte';
  import CommunityPage from './CommunityPage.svelte';

  interface Props {
    title: string;
    description?: string;
    actions?: Snippet;
    toolbar?: Snippet;
    children: Snippet;
    footer?: Snippet;
  }

  let { title, description, actions, toolbar, children, footer }: Props = $props();
</script>

<CommunityPage {title} {description} {actions}>
  {#if toolbar}
    <div class="listing-layout__toolbar">
      {@render toolbar()}
    </div>
  {/if}
  {@render children()}
  {#if footer}
    <div class="listing-layout__footer">
      {@render footer()}
    </div>
  {/if}
</CommunityPage>

<style>
  .listing-layout__toolbar {
    margin-bottom: var(--space-4);
    padding-bottom: 14px;
    border-bottom: 1px solid var(--line);
  }

  .listing-layout__footer {
    margin-top: var(--space-4);
  }
</style>
