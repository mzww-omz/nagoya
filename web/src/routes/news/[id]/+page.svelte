<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type NewsPost } from '$lib/api';
  import { formatDateTime } from '$lib/format';

  let post = $state<NewsPost | null>(null);
  let error = $state<string | null>(null);

  const postId = $derived(Number(page.params.id));

  onMount(load);

  async function load() {
    error = null;
    post = null;
    try {
      post = await api.newsPost(postId);
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load the post';
    }
  }
</script>

<svelte:head>
  <title>{post ? `${post.title} — Nagoya` : 'News — Nagoya'}</title>
</svelte:head>

{#if error}
  <p class="notice error">{error}</p>
  <p><a href="/">← Back to home</a></p>
{:else if post}
  <article class="panel post">
    <span class="label">Announcement</span>
    <h1>{post.title}</h1>
    <p class="muted small">
      {post.author} — published {formatDateTime(post.published_at)}
    </p>
    <hr class="rule" />
    <!-- The body is operator-published markdown served verbatim as
         content_markdown; rendered as preformatted text (no HTML
         pipeline exists server-side). -->
    <div class="body">{post.content_markdown ?? post.preview}</div>
  </article>
  <p><a href="/">← Back to home</a></p>
{:else}
  <p class="muted">Loading…</p>
{/if}

<style>
  .post {
    max-width: 760px;
  }

  .body {
    white-space: pre-wrap;
    line-height: 1.6;
  }
</style>
