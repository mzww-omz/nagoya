<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    tone?: 'neutral' | 'accent' | 'ok' | 'warn' | 'danger' | 'gold' | 'muted';
    title?: string;
    children: Snippet;
  }

  let { tone = 'neutral', title, children }: Props = $props();
</script>

<span class="pill tone-{tone}" {title}>
  {@render children()}
</span>
