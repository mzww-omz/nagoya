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

<a class="news-card {feature ? 'news-card--feature' : ''}" href="/news/{post.id}">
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
</style>
