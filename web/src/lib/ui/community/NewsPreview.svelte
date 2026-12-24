<script lang="ts">
  import type { NewsPost } from '$lib/api';
  import { formatDate } from '$lib/format';
  import { plainTextPreview } from '$lib/markdown';

  interface Props {
    post: NewsPost;
    variant?: 'compact' | 'full';
    showReadMore?: boolean;
  }

  let { post, variant = 'full', showReadMore = true }: Props = $props();
  const showUpdated = $derived(
    Boolean(post.updated_at) && formatDate(post.updated_at) !== formatDate(post.published_at)
  );
</script>

<article class={`news-preview news-preview--${variant}`}>
  <div class="news-preview__meta">
    <time datetime={post.published_at}>{formatDate(post.published_at)}</time>
    <span>by {post.author}</span>
    {#if showUpdated}
      <span>updated {formatDate(post.updated_at)}</span>
    {/if}
  </div>
  <h3 class="news-preview__title">
    <a href="/news/{post.id}">{post.title}</a>
  </h3>
  <p class="news-preview__body">{plainTextPreview(post.preview, post.title)}</p>
  {#if showReadMore}
    <a class="news-preview__more" href="/news/{post.id}">Read announcement →</a>
  {/if}
</article>

<style>
  .news-preview {
    padding: 14px 0;
    border-bottom: 1px solid var(--line-soft);
  }

  .news-preview--compact {
    padding: 11px 0;
  }

  .news-preview__meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    margin-bottom: 4px;
    color: var(--muted);
    font-size: 12px;
  }

  .news-preview__meta time {
    font-family: var(--font-num);
    font-variant-numeric: tabular-nums;
  }

  .news-preview__title {
    margin: 0 0 4px;
    font-size: 16px;
    font-weight: 600;
    line-height: 1.3;
  }

  .news-preview__title a {
    color: var(--ink);
  }

  .news-preview__title a:hover {
    color: var(--accent-strong);
  }

  .news-preview__body {
    display: -webkit-box;
    margin: 0 0 5px;
    overflow: hidden;
    color: var(--ink-soft);
    font-size: 13px;
    line-height: 1.5;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .news-preview--full .news-preview__title {
    font-size: 19px;
  }

  .news-preview--full .news-preview__body {
    max-width: 76ch;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .news-preview__more {
    font-size: 13px;
    font-weight: 500;
  }
</style>
