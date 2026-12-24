<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    description?: string;
    children?: Snippet;
  }

  let { title, description, children }: Props = $props();
</script>

<header class="page-head">
  <div class="page-head__main">
    <h1>{title}</h1>
    {#if description}
      <p class="page-desc">{description}</p>
    {/if}
  </div>
  {#if children}
    <div class="page-actions">
      {@render children()}
    </div>
  {/if}
</header>
