<script lang="ts">
  interface Item {
    label: string;
    href?: string;
  }

  interface Props {
    items: Item[];
  }

  let { items }: Props = $props();
</script>

<nav class="ui-breadcrumbs" aria-label="Breadcrumb">
  <ol>
    {#each items as item, index (item.label)}
      <li>
        {#if item.href && index < items.length - 1}
          <a href={item.href}>{item.label}</a>
        {:else}
          <span aria-current={index === items.length - 1 ? 'page' : undefined}>{item.label}</span>
        {/if}
      </li>
    {/each}
  </ol>
</nav>

<style>
  .ui-breadcrumbs ol {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--muted);
    font-size: 13px;
  }

  .ui-breadcrumbs li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .ui-breadcrumbs li + li::before {
    content: '›';
    color: var(--muted);
  }

  .ui-breadcrumbs a {
    color: var(--ink-soft);
  }

  .ui-breadcrumbs a:hover {
    color: var(--accent-strong);
  }

  .ui-breadcrumbs span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
