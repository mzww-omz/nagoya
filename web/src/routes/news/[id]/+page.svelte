<script lang="ts">
  import { page } from '$app/state';
  import { api, ApiError, type NewsPost } from '$lib/api';
  import { formatDateTime } from '$lib/format';
  import { renderMarkdown } from '$lib/markdown';
  import NewsCard from '$lib/components/NewsCard.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let post = $state<NewsPost | null>(null);
  let related = $state<NewsPost[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notFound = $state(false);
  let loadedId = -1;

  const postId = $derived(Number(page.params.id));

  $effect(() => {
    const id = postId;
    if (!Number.isFinite(id) || id <= 0) {
      loading = false;
      notFound = true;
      error = 'This announcement does not exist.';
      return;
    }
    if (id === loadedId) return;
    loadedId = id;
    void load(id);
  });

  async function load(id: number) {
    loading = true;
    error = null;
    notFound = false;
    post = null;
    try {
      post = await api.newsPost(id);
      api
        .news(4)
        .then((listing) => {
          related = listing.news_posts.filter((item) => item.id !== id).slice(0, 3);
        })
        .catch(() => {
          related = [];
        });
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) {
        notFound = true;
        error = 'This announcement does not exist or is no longer available.';
      } else {
        error = err instanceof Error ? err.message : 'failed to load the announcement';
      }
    } finally {
      loading = false;
    }
  }
</script>

<svelte:head>
  <title>{post ? `${post.title} — Nagoya` : 'News — Nagoya'}</title>
</svelte:head>

<PageHeader title="news" icon="news">
  {#snippet actions()}
    <a class="btn btn--secondary btn--sm" href="/news"><span aria-hidden="true">←</span> all news</a>
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  <section class="page-section">
    {#if loading}
      <StatePanel kind="loading" title="Loading announcement…" />
    {:else if error || !post}
      <StatePanel
        kind={notFound ? 'empty' : 'error'}
        icon="news"
        title={notFound ? 'Announcement not found' : 'Announcement could not be loaded'}
        description={error ?? 'No announcement data returned.'}
        actionLabel="Back to news"
        href="/news"
      />
    {:else}
      <div class="split-grid article-layout">
        <article class="article">
          <span class="pill pill--soft">announcement</span>
          <h2 class="article__title">{post.title}</h2>
          <div class="article__meta">
            <span>by {post.author || 'operator'}</span>
            <span aria-hidden="true">·</span>
            <time datetime={post.published_at}>{formatDateTime(post.published_at)}</time>
            {#if post.updated_at && post.updated_at !== post.published_at}
              <span aria-hidden="true">·</span>
              <span>updated {formatDateTime(post.updated_at)}</span>
            {/if}
          </div>
          {#if post.artwork_url || post.artwork_thumb_url}
            <figure class="article__art">
              <img src={post.artwork_url ?? post.artwork_thumb_url} alt="Artwork for {post.title}" />
            </figure>
          {/if}
          <div class="markdown-body">{@html renderMarkdown(post.content_markdown ?? post.preview)}</div>
        </article>

        {#if related.length > 0}
          <aside class="surface-panel" aria-label="More news">
            <div class="surface-panel__head">
              <h2>more news</h2>
              <a class="page-section__link" href="/news">all →</a>
            </div>
            <div class="news-list">
              {#each related as item (item.id)}
                <NewsCard post={item} />
              {/each}
            </div>
          </aside>
        {/if}
      </div>
    {/if}
  </section>
</main>

<style>
  .article__title {
    margin-top: 8px;
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 26px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  .article {
    padding: 18px 20px;
    border-radius: var(--radius-lg);
    background: var(--b4);
  }

  .article__art {
    margin: 14px 0 0;
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--b3);
    aspect-ratio: 16 / 9;
  }

  .article__art img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .article-layout aside .news-list :global(.news-card) {
    grid-template-columns: 1fr;
    padding: 10px 12px;
  }

  .article-layout aside .news-list :global(.news-card__date) {
    display: none;
  }

  .article-layout aside .news-list :global(.news-card__preview) {
    display: none;
  }

  @media (max-width: 760px) {
    .article {
      padding: 14px;
    }

    .article__title {
      font-size: 21px;
    }
  }
</style>
