<script lang="ts">
  interface Props {
    mods?: Array<{ acronym: string } | string> | null;
    emptyText?: string;
  }

  let { mods = [], emptyText = '—' }: Props = $props();
  const acronyms = $derived(
    (mods ?? []).map((mod) => (typeof mod === 'string' ? mod : mod.acronym)).filter(Boolean)
  );
</script>

<span class="mods">
  {#if acronyms.length > 0}
    {#each acronyms as acronym (acronym)}
      <span class="mod">{acronym}</span>
    {/each}
  {:else}
    <span class="muted">{emptyText}</span>
  {/if}
</span>
