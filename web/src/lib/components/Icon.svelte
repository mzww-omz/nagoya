<script lang="ts">
  import { iconData } from '$lib/icons';

  let {
    name,
    class: className = '',
    label
  }: { name: string; class?: string; label?: string } = $props();

  const data = $derived(iconData(name));
</script>

<svg
  class="icon {className}"
  viewBox={data.viewBox}
  fill="currentColor"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {#each data.paths as d (d)}
    <path d={d} />
  {/each}
</svg>
