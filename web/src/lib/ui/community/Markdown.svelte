<script lang="ts">
  import { parseMarkdown, type InlineNode } from '$lib/markdown';

  interface Props {
    markdown: string;
  }

  let { markdown }: Props = $props();
  const blocks = $derived(parseMarkdown(markdown));

  function quoteInlines(line: string): InlineNode[] {
    const parsed = parseMarkdown(line)[0];
    if (parsed && (parsed.type === 'paragraph' || parsed.type === 'heading')) {
      return parsed.children;
    }
    return [{ type: 'text', text: line }];
  }
</script>

{#snippet inline(nodes: InlineNode[])}
  {#each nodes as node}
    {#if node.type === 'text'}
      {node.text}
    {:else if node.type === 'strong'}
      <strong>{@render inline(node.children)}</strong>
    {:else if node.type === 'em'}
      <em>{@render inline(node.children)}</em>
    {:else if node.type === 'code'}
      <code>{node.text}</code>
    {:else if node.type === 'link'}
      <a href={node.href} rel="noopener noreferrer">{@render inline(node.children)}</a>
    {/if}
  {/each}
{/snippet}

<div class="markdown">
  {#each blocks as block}
    {#if block.type === 'heading'}
      <svelte:element this={`h${Math.min(4, block.level + 1)}`}>
        {@render inline(block.children)}
      </svelte:element>
    {:else if block.type === 'paragraph'}
      <p>{@render inline(block.children)}</p>
    {:else if block.type === 'list'}
      {#if block.ordered}
        <ol>
          {#each block.items as item}
            <li>{@render inline(item)}</li>
          {/each}
        </ol>
      {:else}
        <ul>
          {#each block.items as item}
            <li>{@render inline(item)}</li>
          {/each}
        </ul>
      {/if}
    {:else if block.type === 'blockquote'}
      <blockquote>
        {#each block.lines as line}
          <p>{@render inline(quoteInlines(line))}</p>
        {/each}
      </blockquote>
    {:else if block.type === 'code'}
      <pre><code>{block.text}</code></pre>
    {:else if block.type === 'hr'}
      <hr />
    {/if}
  {/each}
</div>

<style>
  .markdown {
    color: var(--ink-soft);
    font-size: 15px;
    line-height: 1.72;
  }

  .markdown :global(h2),
  .markdown :global(h3),
  .markdown :global(h4) {
    margin: 1.6em 0 0.45em;
    color: var(--ink);
    line-height: 1.25;
  }

  .markdown :global(h2) {
    font-size: 22px;
  }

  .markdown :global(h3) {
    font-size: 18px;
  }

  .markdown :global(h4) {
    font-size: 15px;
    letter-spacing: 0.02em;
  }

  .markdown :global(p) {
    margin: 0 0 1em;
  }

  .markdown :global(a) {
    text-decoration: underline;
    text-underline-offset: 2px;
    text-decoration-color: var(--accent-line);
  }

  .markdown :global(ul),
  .markdown :global(ol) {
    margin: 0 0 1em;
    padding-left: 1.4em;
  }

  .markdown :global(li) {
    margin: 0.25em 0;
  }

  .markdown :global(blockquote) {
    margin: 1em 0;
    padding: 2px 0 2px 14px;
    border-left: 2px solid var(--accent-line);
    color: var(--muted-strong);
  }

  .markdown :global(blockquote p:last-child) {
    margin-bottom: 0;
  }

  .markdown :global(pre) {
    margin: 1em 0;
    padding: 12px 14px;
    overflow-x: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg-deep);
  }

  .markdown :global(pre code) {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--ink-soft);
    font-size: 12px;
    line-height: 1.6;
  }

  .markdown :global(strong) {
    color: var(--ink);
    font-weight: 700;
  }
</style>
