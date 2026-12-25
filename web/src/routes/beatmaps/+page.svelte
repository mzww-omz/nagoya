<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Beatmapset, type RulesetMode } from '$lib/api';
  import { modeParam } from '$lib/navigation';
  import BeatmapCard from '$lib/components/BeatmapCard.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import Pagination from '$lib/components/Pagination.svelte';
  import RulesetTabs from '$lib/components/RulesetTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';
  import { formatNumber } from '$lib/format';

  const PAGE_SIZE = 12;
  const STATUS_OPTIONS = [
    { id: 'any', label: 'any status', value: '' },
    { id: 'ranked', label: 'Ranked', value: 'ranked' },
    { id: 'qualified', label: 'Qualified', value: 'qualified' },
    { id: 'loved', label: 'Loved', value: 'loved' },
    { id: 'pending', label: 'Pending', value: 'pending' },
    { id: 'wip', label: 'Work in progress', value: 'wip' },
    { id: 'graveyard', label: 'Graveyard', value: 'graveyard' },
    { id: 'leaderboard', label: 'Has leaderboard', value: 'leaderboard' }
  ];
  const SORT_OPTIONS = [
    { id: 'relevance', label: 'Default order' },
    { id: 'ranked', label: 'Recently ranked' },
    { id: 'updated', label: 'Recently updated' },
    { id: 'title', label: 'Title A–Z' },
    { id: 'artist', label: 'Artist A–Z' },
    { id: 'difficulty', label: 'Highest difficulty' }
  ];

  const initialParams = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);
  let query = $state(initialParams.get('q') ?? '');
  let status = $state(initialParams.get('status') ?? 'any');
  let mode = $state<RulesetMode | 'all'>(
    (initialParams.get('mode') as RulesetMode | null) ?? 'all'
  );
  let sort = $state(initialParams.get('sort') ?? 'relevance');
  let page = $state(Math.max(1, Number(initialParams.get('page') ?? 1) || 1));

  let results = $state<Beatmapset[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let unavailable = $state(false);
  let searched = $state(false);
  let requestId = 0;
  let resultsTop: HTMLElement | undefined = $state();

  const totalPages = $derived(Math.max(1, Math.ceil(total / PAGE_SIZE)));

  function syncUrl() {
    if (typeof window === 'undefined') return;
    const params = new URLSearchParams();
    if (query.trim()) params.set('q', query.trim());
    if (status !== 'any') params.set('status', status);
    if (mode !== 'all') params.set('mode', mode);
    if (sort !== 'relevance') params.set('sort', sort);
    if (page > 1) params.set('page', String(page));
    const qs = params.toString();
    window.history.replaceState(null, '', qs ? `/beatmaps?${qs}` : '/beatmaps');
  }

  async function load() {
    const id = ++requestId;
    loading = true;
    error = null;
    unavailable = false;
    const statusValue = STATUS_OPTIONS.find((item) => item.id === status)?.value;
    try {
      const response = await api.searchBeatmapsets({
        q: query.trim(),
        status: statusValue,
        mode: mode === 'all' ? undefined : modeParam(mode),
        sort: sort === 'relevance' ? undefined : sort,
        offset: (page - 1) * PAGE_SIZE
      });
      if (id !== requestId) return;
      results = response.beatmapsets.slice(0, PAGE_SIZE);
      total = response.total;
      searched = true;
      if (page > 1 && results.length === 0 && total > 0) {
        page = Math.max(1, Math.ceil(total / PAGE_SIZE));
        void load();
        return;
      }
    } catch (err) {
      if (id !== requestId) return;
      const statusCode = (err as { status?: number })?.status;
      unavailable = statusCode === 404;
      error = err instanceof Error ? err.message : 'search failed';
      results = [];
      total = 0;
      searched = true;
    } finally {
      if (id === requestId) loading = false;
    }
    syncUrl();
  }

  function submitSearch() {
    page = 1;
    void load();
  }

  function changeStatus(next: string) {
    status = next;
    page = 1;
    void load();
  }

  function changeMode(next: RulesetMode | 'all') {
    mode = next;
    page = 1;
    void load();
  }

  function changeSort(next: string) {
    sort = next;
    page = 1;
    void load();
  }

  function resetFilters() {
    query = '';
    status = 'any';
    mode = 'all';
    sort = 'relevance';
    page = 1;
    void load();
  }

  function goToPage(next: number) {
    page = next;
    void load();
    resultsTop?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }

  function setStatus(event: Event) {
    changeStatus((event.currentTarget as HTMLSelectElement).value);
  }

  function setSort(event: Event) {
    changeSort((event.currentTarget as HTMLSelectElement).value);
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>Beatmaps — Nagoya</title>
</svelte:head>

<PageHeader title="beatmaps" icon="beatmaps" />

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="page-section__head">
      <div class="section-head">
        <h2>beatmap browser</h2>
        <p>Search beatmapsets served by this server's configured content provider.</p>
      </div>
    </div>

    <form
      class="toolbar beatmap-toolbar"
      onsubmit={(event) => {
        event.preventDefault();
        submitSearch();
      }}
    >
      <div class="toolbar__group toolbar__group--grow">
        <label class="toolbar__label" for="beatmap-query">search</label>
        <div class="input-with-icon">
          <Icon name="search" />
          <input
            id="beatmap-query"
            type="search"
            bind:value={query}
            placeholder="artist, title, creator or tag"
            autocomplete="off"
          />
        </div>
      </div>
      <div class="toolbar__group">
        <label class="toolbar__label" for="beatmap-status">status</label>
        <select id="beatmap-status" value={status} onchange={setStatus}>
          {#each STATUS_OPTIONS as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
      </div>
      <div class="toolbar__group">
        <label class="toolbar__label" for="beatmap-sort">sort</label>
        <select id="beatmap-sort" value={sort} onchange={setSort}>
          {#each SORT_OPTIONS as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
      </div>
      <div class="toolbar__group toolbar__group--ruleset">
        <span class="toolbar__label">ruleset</span>
        <RulesetTabs value={mode} onchange={changeMode} includeAll allLabel="all" label="Ruleset filter" />
      </div>
      <div class="toolbar__form">
        <button type="submit" class="btn btn--primary"><Icon name="search" /> search</button>
        <button type="button" class="btn btn--ghost btn--sm" onclick={resetFilters}>
          <Icon name="rotate" /> reset
        </button>
      </div>
    </form>
  </section>

  <section class="page-section" bind:this={resultsTop} aria-live="polite">
    {#if loading && !searched}
      <StatePanel kind="loading" title="Searching beatmapsets…" />
    {:else if unavailable}
      <StatePanel
        kind="unavailable"
        icon="map"
        title="Beatmap browsing is not configured"
        description="This server has no beatmap content provider enabled. Beatmap search and details stay unavailable until an operator configures one."
      />
    {:else if error}
      <StatePanel
        kind="error"
        title="Beatmap search failed"
        description={error}
        actionLabel="Try again"
        onaction={() => load()}
      />
    {:else if loading}
      <StatePanel kind="loading" title="Updating results…" />
    {:else if results.length === 0}
      <StatePanel
        kind="empty"
        icon="map"
        title="No beatmapsets matched"
        description="Try a different search term, status, ruleset or sort order."
        actionLabel="Clear filters"
        onaction={resetFilters}
      />
    {:else}
      <div class="page-section__head">
        <div class="section-head">
          <h2>{formatNumber(total)} {total === 1 ? 'beatmapset' : 'beatmapsets'}</h2>
          <p>
            Showing {(page - 1) * PAGE_SIZE + 1}–{Math.min(total, (page - 1) * PAGE_SIZE + results.length)}
            {#if query.trim()} for “{query.trim()}”{/if}
            {#if mode !== 'all'} · {mode}{/if}
            {#if status !== 'any'} · {STATUS_OPTIONS.find((o) => o.id === status)?.label.toLowerCase()}{/if}
          </p>
        </div>
        <div class="pagination-bar__meta">page {page} of {totalPages}</div>
      </div>

      <div class="beatmap-grid">
        {#each results as beatmapset (beatmapset.id)}
          <BeatmapCard {beatmapset} />
        {/each}
      </div>

      {#if totalPages > 1}
        <div class="pagination-bar">
          <span class="pagination-bar__meta">{formatNumber(total)} results</span>
          <Pagination {page} {totalPages} onchange={goToPage} label="Beatmap results pages" />
          <Pagination {page} {totalPages} onchange={goToPage} variant="compact" label="Beatmap results pages compact" />
        </div>
      {/if}
    {/if}
  </section>
</main>

<style>
  .beatmap-toolbar {
    align-items: flex-end;
  }

  .beatmap-toolbar .toolbar__group {
    flex: 0 1 auto;
  }

  .beatmap-toolbar .toolbar__group--grow {
    flex: 1 1 260px;
  }

  .beatmap-toolbar .toolbar__group--ruleset {
    flex: 1 1 100%;
  }

  @media (max-width: 760px) {
    .beatmap-toolbar .toolbar__group {
      flex: 1 1 100%;
    }
  }
</style>
