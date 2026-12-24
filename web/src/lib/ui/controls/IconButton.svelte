<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    disabled?: boolean;
    onclick?: (event: MouseEvent) => void;
    children: Snippet;
  }

  let { label, disabled = false, onclick, children }: Props = $props();
</script>

<button
  type="button"
  class="btn btn-ghost btn-icon"
  aria-label={label}
  title={label}
  {disabled}
  {onclick}
>
  {@render children()}
</button>
