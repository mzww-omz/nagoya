<script lang="ts">
  import { setContext } from 'svelte';
  import type { Snippet } from 'svelte';
  import { THEME_CONTEXT, type SectionTheme } from './theme';

  interface Props {
    theme: SectionTheme;
    bare?: boolean;
    children: Snippet;
  }

  let { theme, bare = false, children }: Props = $props();
  setContext(THEME_CONTEXT, {
    get value() {
      return theme;
    }
  });
</script>

<div class={bare ? 'ui-theme-bare' : 'site'} data-section={theme}>
  {@render children()}
</div>

<style>
  .ui-theme-bare {
    background: var(--bg);
    color: var(--ink);
  }
</style>
