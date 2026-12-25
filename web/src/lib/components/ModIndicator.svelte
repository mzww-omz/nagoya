<script lang="ts">
  import { modInfo } from '$lib/domain';
  import Icon from './Icon.svelte';

  let {
    mods,
    compact = false
  }: { mods: (string | { acronym: string })[] | null | undefined; compact?: boolean } = $props();

  const acronyms = $derived(
    (mods ?? [])
      .map((mod) => (typeof mod === 'string' ? mod : mod.acronym))
      .filter((acronym) => acronym && !acronym.startsWith('legacy:'))
  );
  const visible = $derived(
    acronyms.slice(0, acronyms.length > 3 ? 2 : 3).map((acronym) => ({ acronym, info: modInfo(acronym) }))
  );
  const extra = $derived(acronyms.length - visible.length);
</script>

<span class="mod-group {compact ? 'mod-group--compact' : ''}">
  {#if acronyms.length === 0}
    <span class="mod-token mod-token--nm" title="No Mod" aria-label="No Mod">
      <span class="mod-token__glyph"><Icon name="minus" /></span>
      <span class="mod-token__label">NM</span>
    </span>
  {:else}
    {#each visible as mod (mod.acronym)}
      <span
        class="mod-token"
        style="--mod-color:{mod.info.color}"
        title="{mod.acronym} · {mod.info.name}"
        aria-label="{mod.acronym} {mod.info.name}"
      >
        <span class="mod-token__glyph"><Icon name={mod.info.icon} /></span>
        <span class="mod-token__label">{mod.acronym}</span>
      </span>
    {/each}
    {#if extra > 0}
      <span
        class="mod-token mod-token--more"
        title="+{extra} more mods"
        aria-label="+{extra} more mods">+{extra}</span
      >
    {/if}
  {/if}
</span>

<style>
  .mod-group {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    min-width: 0;
  }
</style>
