<script lang="ts">
  import { page } from '$app/state';
  import { api, type NewsPost } from '$lib/api';
  import { formatDate, formatDateTime } from '$lib/format';
  import { stripTitleHeading } from '$lib/markdown';
  import ArticleLayout from '$lib/ui/layouts/ArticleLayout.svelte';
  import Breadcrumbs from '$lib/ui/navigation/Breadcrumbs.svelte';
  import Markdown from '$lib/ui/community/Markdown.svelte';
  import NewsPreview from '$lib/ui/community/NewsPreview.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  let post = $state<NewsPost | null>(null);
  let recent = $state<NewsPost[]>([]);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let loadedId = -1;

  const postId = $derived(Number(page.params.id));

  $effect(() => {
    const id = postId;
    if (!Number.isFinite(id) || id === loadedId) return;
    loadedId = id;
    load(id);
  });

  async function load(id: number) {
    loading = true;
    error = null;
    post = null;
    try {
      const [postResponse, recentResponse] = await Promise.all([
        api.newsPost(id),
        api.news(6).catch(() => null)
      ]);
      post = postResponse;
      recent = (recentResponse?.news_posts ?? []).filter((item) => item.id !== id).slice(0, 4);
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load the post';
    } finally {
      loading = false;
    }
  }
</script>

<svelte:head>
  <title>{post ? `${post.title} — Nagoya` : 'News — Nagoya'}</title>
</svelte:head>

<div class="news-breadcrumbs">
  <Breadcrumbs items={[{ label: 'News', href: '/news' }, ...(post ? [{ label: post.title }] : [])]} />
</div>

{#if error}
  <ErrorNotice message={error} onretry={() => load(Number(page.params.id))} />
  <p><Button href="/news" variant="secondary" size="sm">Back to news</Button></p>
{:else if loading && !post}
  <LoadingBlock label="Loading announcement" lines={6} />
{:else if post}
  <ArticleLayout>
    {#snippet sidebar()}
      <section class="article-rail">
        <h2 class="section-title">More announcements</h2>
        {#if recent.length === 0}
          <p class="muted small">No other announcements published yet.</p>
        {:else}
          {#each recent as item (item.id)}
            <NewsPreview post={item} variant="compact" showReadMore={false} />
          {/each}
        {/if}
        <Button href="/news" variant="secondary" size="sm">All announcements</Button>
      </section>
    {/snippet}

    <article class="article">
      <header class="article__header">
        <h1>{post.title}</h1>
        <div class="article__meta">
          <span>By <strong>{post.author}</strong></span>
          <time datetime={post.published_at}>Published {formatDateTime(post.published_at)}</time>
          {#if post.updated_at && formatDate(post.updated_at) !== formatDate(post.published_at)}
            <span class="muted">Updated {formatDate(post.updated_at)}</span>
          {/if}
        </div>
      </header>

      <div class="article__body">
        {#if post.content_markdown}
          <Markdown markdown={stripTitleHeading(post.content_markdown, post.title)} />
        {:else}
          <p>{post.preview}</p>
        {/if}
      </div>

      <footer class="article__footer">
        <Button href="/news" variant="secondary" size="sm">← All news</Button>
        <Button href="/" variant="ghost" size="sm">Back to home</Button>
      </footer>
    </article>
  </ArticleLayout>
{:else}
  <EmptyState title="Announcement not found" hint="The post may have been removed or the ID is incorrect.">
    <Button href="/news" variant="secondary" size="sm">Back to news</Button>
  </EmptyState>
{/if}

<style>
  .news-breadcrumbs {
    margin-bottom: var(--space-4);
  }

  .article__header {
    padding-bottom: var(--space-4);
    margin-bottom: var(--space-5);
    border-bottom: 1px solid var(--line);
  }

  .article__header h1 {
    max-width: 30ch;
    margin-bottom: 10px;
    overflow-wrap: anywhere;
  }

  .article__meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    color: var(--muted);
    font-size: 12px;
  }

  .article__meta strong {
    color: var(--ink-soft);
  }

  .article__body {
    min-height: 120px;
  }

  .article__footer {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: var(--space-6);
    padding-top: var(--space-4);
    border-top: 1px solid var(--line-soft);
  }

  .article-rail {
    display: grid;
    gap: 10px;
    position: sticky;
    top: calc(var(--header-height) + 16px);
  }

  .article-rail .section-title {
    margin: 0;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .article-rail :global(.news-preview:last-of-type) {
    border-bottom: 0;
  }
</style>
