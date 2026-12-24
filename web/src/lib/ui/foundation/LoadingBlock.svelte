<script lang="ts">
  interface Props {
    label?: string;
    lines?: number;
  }

  let { label = 'Loading…', lines = 3 }: Props = $props();
</script>

<div class="loading-lines" role="status" aria-live="polite">
  <span class="visually-hidden">{label}</span>
  {#each Array(lines) as _, index}
    <div
      class={`skeleton${index === 0 ? ' skeleton--lg skeleton--w-40' : index % 2 === 1 ? ' skeleton--w-80' : ' skeleton--w-60'}`}
    ></div>
  {/each}
</div>
