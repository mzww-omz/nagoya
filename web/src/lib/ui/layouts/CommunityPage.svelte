<script lang="ts">
  import type { Snippet } from 'svelte';
  import PageHeader from '../navigation/PageHeader.svelte';

  interface Props {
    title: string;
    description?: string;
    actions?: Snippet;
    children: Snippet;
  }

  let { title, description, actions, children }: Props = $props();
</script>

<PageHeader {title} {description}>
  {#if actions}
    {@render actions()}
  {/if}
</PageHeader>

<div class="community-page">
  {@render children()}
</div>

<style>
  .community-page {
    min-width: 0;
  }
</style>
