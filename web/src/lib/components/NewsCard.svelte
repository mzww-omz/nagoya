<script lang="ts">
  import type { NewsPost } from '$lib/api';
  import { formatDate, plainPreview } from '$lib/format';

  let { post, feature = false }: { post: NewsPost; feature?: boolean } = $props();

  const date = $derived(new Date(post.published_at));
  const valid = $derived(!Number.isNaN(date.getTime()));
  const day = $derived(valid ? String(date.getUTCDate()).padStart(2, '0') : '--');
  const month = $derived(
    valid ? date.toLocaleString('en-US', { month: 'short', timeZone: 'UTC' }) : '???'
  );
  const previewText = $derived.by(() => {
    let text = plainPreview(post.preview);
    if (text.toLowerCase().startsWith(post.title.toLowerCase())) {
      text = text.slice(post.title.length).replace(/^[\s:–—-]+/, '');
    }
    return text || plainPreview(post.preview);
  });
</script>

<a class="news-card {feature ? 'news-card--feature' : ''} {post.artwork_thumb_url ? 'news-card--media' : ''}" href="/news/{post.id}">
  <span class="news-card__date" aria-hidden="true">
    <span class="news-card__day">{day}</span>
    <span class="news-card__month">{month}</span>
  </span>
  <span class="news-card__body">
    <span class="news-card__meta">
      <span>{post.author || 'operator'}</span>
      <span aria-hidden="true">·</span>
      <time datetime={post.published_at}>{formatDate(post.published_at)}</time>
    </span>
    <span class="news-card__title">{post.title}</span>
    <span class="news-card__preview">{previewText}</span>
    <span class="news-card__more">read announcement →</span>
  </span>
  {#if post.artwork_thumb_url || post.artwork_url}
    <span class="news-card__art" aria-hidden="true">
      <img src={post.artwork_thumb_url ?? post.artwork_url} alt="" loading="lazy" />
    </span>
  {/if}
</a>

<style>
  .news-card span {
    display: block;
  }

  .news-card .news-card__date {
    display: flex;
  }

  .news-card .news-card__meta {
    display: flex;
  }

  .news-card .news-card__body {
    display: flex;
  }

  .news-card--media {
    grid-template-columns: 54px minmax(0, 1fr) 116px;
  }

  .news-card .news-card__art {
    display: block;
    align-self: stretch;
    min-height: 76px;
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--b3);
  }

  .news-card .news-card__art img {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 76px;
    object-fit: cover;
  }

  .news-card--feature.news-card--media {
    grid-template-columns: 62px minmax(0, 1fr) 148px;
  }

  @media (max-width: 600px) {
    .news-card--media,
    .news-card--feature.news-card--media {
      grid-template-columns: 46px minmax(0, 1fr) 76px;
    }

    .news-card--media .news-card__art,
    .news-card--media .news-card__art img {
      min-height: 58px;
    }
  }
</style>
