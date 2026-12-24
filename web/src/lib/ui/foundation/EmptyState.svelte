<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    title: string;
    hint?: string;
    children?: Snippet;
  }

  let { title, hint, children }: Props = $props();
</script>

<div class="state-box" role="status">
  <p class="state-box__title">{title}</p>
  {#if hint}
    <p class="state-box__hint">{hint}</p>
  {/if}
  {#if children}
    {@render children()}
  {/if}
</div>
