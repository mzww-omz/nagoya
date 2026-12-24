<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type NewsListing, type NewsPost } from '$lib/api';
  import Button from '$lib/ui/controls/Button.svelte';
  import CommunityPage from '$lib/ui/layouts/CommunityPage.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import NewsPreview from '$lib/ui/community/NewsPreview.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  let listing = $state<NewsListing | null>(null);
  let posts = $state<NewsPost[]>([]);
  let cursor = $state<{ published_at: number; id: number } | null>(null);
  let year = $state<number | null>(null);
  let loading = $state(true);
  let loadingMore = $state(false);
  let error = $state<string | null>(null);
  let seq = 0;

  onMount(() => {
    const yearParam = Number.parseInt(page.url.searchParams.get('year') ?? '', 10);
    if (Number.isFinite(yearParam) && yearParam > 0) year = yearParam;
    load(true);
  });

  function syncUrl() {
    const url = new URL(location.href);
    if (year) url.searchParams.set('year', String(year));
    else url.searchParams.delete('year');
    history.replaceState(history.state, '', `${url.pathname}${url.search}`);
  }

  async function load(reset: boolean) {
    if (reset) {
      loading = true;
      error = null;
    } else {
      loadingMore = true;
    }
    const requestSeq = ++seq;
    try {
      const response = await api.news(12, year ?? undefined, reset ? null : cursor);
      if (requestSeq !== seq) return;
      listing = response;
      posts = reset ? response.news_posts : [...posts, ...response.news_posts];
      cursor = response.cursor;
    } catch (err) {
      if (requestSeq !== seq) return;
      error = err instanceof Error ? err.message : 'failed to load news';
      if (reset) {
        listing = null;
        posts = [];
        cursor = null;
      }
    } finally {
      if (requestSeq === seq) {
        loading = false;
        loadingMore = false;
      }
    }
  }

  function selectYear(next: number | null) {
    if (next === year) return;
    year = next;
    cursor = null;
    syncUrl();
    load(true);
  }

  function loadMore() {
    if (loadingMore || !cursor) return;
    load(false);
  }

  const groupedSidebar = $derived.by(() => {
    const sidebarPosts = listing?.news_sidebar.news_posts ?? [];
    const groups = new Map<string, { label: string; posts: NewsPost[] }>();
    for (const post of sidebarPosts) {
      const date = new Date(post.published_at);
      const key = `${date.getUTCFullYear()}-${String(date.getUTCMonth() + 1).padStart(2, '0')}`;
      if (!groups.has(key)) {
        groups.set(key, {
          label: date.toLocaleDateString('en-US', {
            month: 'long',
            year: 'numeric',
            timeZone: 'UTC'
          }),
          posts: []
        });
      }
      groups.get(key)?.posts.push(post);
    }
    return [...groups.values()];
  });

  const yearOptions = $derived([
    { id: 'all', label: 'All' },
    ...(listing?.news_sidebar.years ?? []).map((value) => ({ id: String(value), label: String(value) }))
  ]);
  const selectedYear = $derived(year === null ? 'all' : String(year));
</script>

<svelte:head>
  <title>News — Nagoya</title>
</svelte:head>

<CommunityPage
  title="News"
  description="Project updates, server announcements and community notes published by the Nagoya operators."
>
  <div class="news-layout">
    <div class="news-main">
      {#if error && posts.length === 0}
        <ErrorNotice message={error} onretry={() => load(true)} />
      {:else if loading && posts.length === 0}
        <LoadingBlock label="Loading news" lines={6} />
      {:else if posts.length === 0}
        <EmptyState title={year ? `No announcements from ${year}` : 'No announcements published yet'} hint="Operator-published announcements will appear here.">
          {#if year}
            <Button variant="secondary" size="sm" onclick={() => selectYear(null)}>Show all years</Button>
          {/if}
        </EmptyState>
      {:else}
        {#if error}
          <ErrorNotice message={error} onretry={() => load(false)} />
        {/if}
        <div class="news-feed">
          {#each posts as post (post.id)}
            <NewsPreview {post} variant="full" />
          {/each}
        </div>

        {#if cursor}
          <div class="load-more">
            <Button variant="secondary" disabled={loadingMore} onclick={loadMore}>
              {loadingMore ? 'Loading…' : 'Load earlier announcements'}
            </Button>
          </div>
        {/if}
      {/if}
    </div>

    <aside class="news-sidebar" aria-label="News archive">
      <section class="archive-block">
        <h2 class="section-title">Archive</h2>
        <SectionTabs
          label="News year"
          options={yearOptions}
          value={selectedYear}
          onchange={(id) => selectYear(id === 'all' ? null : Number(id))}
        />
      </section>

      {#if groupedSidebar.length > 0}
        <section class="archive-block">
          <h2 class="section-title">In {listing?.news_sidebar.current_year ?? 'the archive'}</h2>
          <div class="month-list">
            {#each groupedSidebar as group, index (group.label)}
              <details class="month-group" open={index === 0}>
                <summary>
                  <span>{group.label}</span>
                  <span class="muted num">{group.posts.length}</span>
                </summary>
                <ul>
                  {#each group.posts as post (post.id)}
                    <li>
                      <a href="/news/{post.id}">{post.title}</a>
                      <time class="tiny muted" datetime={post.published_at}>{post.published_at.slice(0, 10)}</time>
                    </li>
                  {/each}
                </ul>
              </details>
            {/each}
          </div>
        </section>
      {/if}
    </aside>
  </div>
</CommunityPage>

<style>
  .news-layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 270px;
    gap: 32px;
    align-items: start;
  }

  .news-main {
    min-width: 0;
  }

  .news-feed {
    display: grid;
    border-top: 1px solid var(--line);
  }

  .news-feed :global(.news-preview:last-child) {
    border-bottom: 0;
  }

  .load-more {
    display: flex;
    justify-content: center;
    padding-top: 16px;
  }

  .news-sidebar {
    display: grid;
    gap: 20px;
    align-items: start;
    position: sticky;
    top: calc(var(--header-height) + 16px);
  }

  .archive-block {
    display: grid;
    align-content: start;
    gap: 10px;
  }

  .archive-block .section-title {
    margin: 0;
    padding-bottom: 7px;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .month-list {
    display: grid;
    gap: 4px;
  }

  .month-group {
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line-soft);
  }

  .month-group summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 0;
    color: var(--ink-soft);
    cursor: pointer;
    font-size: 12px;
    font-weight: 500;
    list-style: none;
  }

  .month-group summary::-webkit-details-marker {
    display: none;
  }

  .month-group summary::before {
    content: '+';
    display: inline-block;
    width: 14px;
    color: var(--muted);
    font-family: var(--font-num);
  }

  .month-group[open] summary::before {
    content: '−';
  }

  .month-group summary span:first-of-type {
    flex: 1;
  }

  .month-group ul {
    display: grid;
    gap: 6px;
    margin: 2px 0 6px;
    padding: 0 0 0 14px;
    list-style: none;
  }

  .month-group li {
    display: grid;
    gap: 1px;
  }

  .month-group li a {
    color: var(--ink-soft);
    font-size: 12px;
    line-height: 1.4;
  }

  .month-group li a:hover {
    color: var(--accent-strong);
  }

  @media (max-width: 900px) {
    .news-layout {
      grid-template-columns: 1fr;
      gap: 24px;
    }

    .news-sidebar {
      position: static;
      order: -1;
      grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    }

    .month-list {
      max-height: 240px;
      overflow-y: auto;
    }
  }
</style>
