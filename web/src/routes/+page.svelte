<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type NewsPost, type StatusResponse } from '$lib/api';
  import { formatDate, formatDuration, formatNumber } from '$lib/format';

  let status = $state<StatusResponse | null>(null);
  let news = $state<NewsPost[]>([]);
  let error = $state<string | null>(null);

  onMount(async () => {
    try {
      const [statusResponse, newsResponse] = await Promise.all([
        api.status(),
        api.news(5).catch(() => null)
      ]);
      status = statusResponse;
      news = newsResponse?.news_posts ?? [];
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to load server status';
    }
  });
</script>

<svelte:head>
  <title>Nagoya — Home</title>
</svelte:head>

<section class="hero">
  <p class="label">Open-source game server</p>
  <h1>Nagoya</h1>
  <p class="tagline">
    An independent, fully open-source interoperability server for osu!stable and osu!lazer.
  </p>
  {#if error}
    <p class="notice error">{error}</p>
  {/if}
</section>

{#if status}
  <section class="panel status-panel" aria-label="Server status">
    <div class="grid cols-4">
      <div class="stat">
        <span class="value num">{formatNumber(status.online_users)}</span>
        <span class="caption">Players online</span>
      </div>
      <div class="stat">
        <span class="value num">{status.version}</span>
        <span class="caption">Server version</span>
      </div>
      <div class="stat">
        <span class="value num">{formatDuration(status.uptime_seconds)}</span>
        <span class="caption">Uptime</span>
      </div>
      <div class="stat">
        <span class="value num">{status.storage ?? '—'}</span>
        <span class="caption">Storage</span>
      </div>
    </div>
    <p class="muted small status-link"><a href="/status">Full server status →</a></p>
  </section>
{/if}

<div class="grid cols-2 home-grid">
  <section class="panel" aria-label="Latest news">
    <span class="label">Latest news</span>
    {#if news.length === 0}
      <p class="muted">No announcements published yet.</p>
    {:else}
      <ul class="news-list">
        {#each news as post (post.id)}
          <li>
            <a href="/news/{post.id}">{post.title}</a>
            <span class="muted small">
              — {post.author}, {formatDate(post.published_at)}
            </span>
            <p class="small muted preview">{post.preview}</p>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <section class="panel" aria-label="Explore">
    <span class="label">Explore</span>
    <ul class="link-list">
      <li><a href="/rankings">Global rankings</a><span class="muted small"> — top players per ruleset</span></li>
      <li><a href="/beatmaps">Beatmap browser</a><span class="muted small"> — search available beatmapsets</span></li>
      <li><a href="/status">Server status</a><span class="muted small"> — version, uptime, health probes</span></li>
      <li><a href="/register">Create an account</a><span class="muted small"> — play on this server</span></li>
    </ul>
  </section>
</div>

<style>
  .hero {
    margin-bottom: 20px;
  }

  .hero h1 {
    font-size: 40px;
    letter-spacing: 0.04em;
  }

  .tagline {
    max-width: 640px;
    color: var(--ink-soft);
    font-size: 16px;
  }

  .status-panel {
    margin-bottom: 16px;
  }

  .status-link {
    margin: 12px 0 0;
  }

  .home-grid {
    align-items: start;
  }

  .news-list,
  .link-list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .news-list li,
  .link-list li {
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
  }

  .news-list li:last-child,
  .link-list li:last-child {
    border-bottom: 0;
  }

  .preview {
    margin: 4px 0 0;
  }
</style>
