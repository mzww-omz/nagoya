<script lang="ts">
  interface Props {
    code?: string | null;
    name?: string | null;
  }

  let { code, name }: Props = $props();
</script>

<span class="country-flag num" title={name ?? code ?? 'Country not set'}>
  {code ?? '—'}
</span>

<style>
  .country-flag {
    display: inline-grid;
    place-items: center;
    min-width: 26px;
    height: 18px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-xs);
    background: var(--surface-2);
    color: var(--ink-soft);
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.04em;
    line-height: 1;
  }
</style>
