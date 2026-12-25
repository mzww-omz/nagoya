<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type NewsListing, type NewsPost } from '$lib/api';
  import { formatNumber } from '$lib/format';
  import Icon from '$lib/components/Icon.svelte';
  import NewsCard from '$lib/components/NewsCard.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let year = $state<number | null>(null);
  let years = $state<number[]>([]);
  let posts = $state<NewsPost[]>([]);
  let cursor = $state<NewsListing['cursor']>(null);
  let loading = $state(true);
  let loadingMore = $state(false);
  let error = $state<string | null>(null);
  let requestId = 0;

  async function load(reset = true) {
    const id = ++requestId;
    if (reset) {
      loading = true;
      error = null;
      posts = [];
      cursor = null;
    } else {
      loadingMore = true;
    }
    try {
      const response = await api.news(12, year ?? undefined, reset ? undefined : (cursor ?? undefined));
      if (id !== requestId) return;
      years = response.news_sidebar.years;
      const incoming = response.news_posts;
      if (reset) {
        posts = incoming;
      } else {
        const seen = new Set(posts.map((post) => post.id));
        posts = [...posts, ...incoming.filter((post) => !seen.has(post.id))];
      }
      cursor = response.cursor;
    } catch (err) {
      if (id !== requestId) return;
      error = err instanceof Error ? err.message : 'failed to load news';
    } finally {
      if (id === requestId) {
        loading = false;
        loadingMore = false;
      }
    }
  }

  onMount(() => {
    void load(true);
  });

  const tabs = $derived([
    { id: 'all', label: 'all years' },
    ...years.map((value) => ({ id: String(value), label: String(value) }))
  ]);

  function selectYear(id: string) {
    const next = id === 'all' ? null : Number(id);
    if (next === year) return;
    year = next;
    void load(true);
  }
</script>

<svelte:head>
  <title>News — Nagoya</title>
</svelte:head>

<PageHeader title="news" icon="news" />

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="page-section__head">
      <div class="section-head">
        <h2>announcements</h2>
        <p>Updates, maintenance notes and community news from the Nagoya team.</p>
      </div>
      {#if years.length > 0}
        <span class="surface-panel__meta">{posts.length} shown</span>
      {/if}
    </div>

    {#if years.length > 0}
      <div class="toolbar news-toolbar">
        <SectionTabs
          {tabs}
          active={year === null ? 'all' : String(year)}
          onchange={selectYear}
          label="News year"
          variant="pills"
        />
      </div>
    {/if}

    <div class="news-page-list">
      {#if error}
        <StatePanel
          kind="error"
          title="News could not be loaded"
          description={error}
          actionLabel="Try again"
          onaction={() => load(true)}
        />
      {:else if loading}
        <StatePanel kind="loading" title="Loading news…" description="Fetching published announcements." />
      {:else if posts.length === 0}
        <StatePanel
          kind="empty"
          icon="news"
          title={year ? `No news from ${year}` : 'No news published yet'}
          description="Operator announcements will appear here once published."
        />
      {:else}
        <div class="news-list">
          {#each posts as post, index (post.id)}
            <NewsCard {post} feature={index === 0 && year === null} />
          {/each}
        </div>
        {#if cursor}
          <div class="row-actions">
            <button
              type="button"
              class="btn btn--secondary"
              disabled={loadingMore}
              onclick={() => load(false)}
            >
              <Icon name="chevron-down" /> {loadingMore ? 'loading…' : 'load older posts'}
            </button>
          </div>
        {/if}
      {/if}
    </div>
  </section>
</main>

<style>
  .news-toolbar {
    margin-bottom: 12px;
    padding: 8px 12px;
  }

  .news-page-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  @media (min-width: 760px) {
    .news-page-list :global(.news-card) {
      grid-template-columns: 62px minmax(0, 1fr);
      padding: 14px 16px;
    }

    .news-page-list :global(.news-card--media) {
      grid-template-columns: 62px minmax(0, 1fr) 132px;
    }

    .news-page-list :global(.news-card--feature.news-card--media) {
      grid-template-columns: 62px minmax(0, 1fr) 160px;
    }

    .news-page-list :global(.news-card__title) {
      font-size: 16px;
    }

    .news-page-list :global(.news-card__date) {
      width: 62px;
      height: 62px;
    }
  }
</style>
