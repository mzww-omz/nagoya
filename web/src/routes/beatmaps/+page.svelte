<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type BeatmapSearchStatus, type Beatmapset } from '$lib/api';
  import { formatNumber } from '$lib/format';
  import BeatmapCard from '$lib/ui/gameplay/BeatmapCard.svelte';
  import Button from '$lib/ui/controls/Button.svelte';
  import SearchInput from '$lib/ui/controls/SearchInput.svelte';
  import Select from '$lib/ui/controls/Select.svelte';
  import ListingLayout from '$lib/ui/layouts/ListingLayout.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  const modeOptions = [
    { value: '', label: 'All rulesets' },
    { value: '0', label: 'osu!' },
    { value: '1', label: 'taiko' },
    { value: '2', label: 'catch' },
    { value: '3', label: 'mania' }
  ];
  const statusOptions: { value: BeatmapSearchStatus; label: string }[] = [
    { value: 'any', label: 'Any status' },
    { value: 'leaderboard', label: 'Has leaderboard' },
    { value: 'ranked', label: 'Ranked' },
    { value: 'qualified', label: 'Qualified' },
    { value: 'loved', label: 'Loved' },
    { value: 'pending', label: 'Pending' },
    { value: 'wip', label: 'Work in progress' },
    { value: 'graveyard', label: 'Graveyard' }
  ];

  let query = $state('');
  let mode = $state('');
  let status = $state<BeatmapSearchStatus>('any');
  let results = $state<Beatmapset[]>([]);
  let total = $state(0);
  let nextOffset = $state<number | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let loadedOnce = $state(false);
  let loadSeq = 0;

  onMount(() => {
    const params = page.url.searchParams;
    query = params.get('q') ?? '';
    const modeParam = params.get('m');
    if (modeParam === '0' || modeParam === '1' || modeParam === '2' || modeParam === '3') {
      mode = modeParam;
    }
    const statusParam = params.get('s');
    if (statusOptions.some((option) => option.value === statusParam)) {
      status = statusParam as BeatmapSearchStatus;
    }
    load(true);
  });

  function syncUrl() {
    const params = new URLSearchParams();
    if (query.trim()) params.set('q', query.trim());
    if (mode) params.set('m', mode);
    if (status !== 'any') params.set('s', status);
    const search = params.toString();
    history.replaceState(history.state, '', `${location.pathname}${search ? `?${search}` : ''}`);
  }

  async function load(reset: boolean) {
    const seq = ++loadSeq;
    loading = true;
    error = null;
    const offset = reset ? 0 : (nextOffset ?? 0);
    try {
      const response = await api.searchBeatmapsets(query.trim(), offset, {
        mode: mode === '' ? undefined : Number(mode),
        status
      });
      if (seq !== loadSeq) return;
      results = reset ? response.beatmapsets : [...results, ...response.beatmapsets];
      total = response.total;
      nextOffset = response.cursor?.offset ?? null;
      loadedOnce = true;
    } catch (err) {
      if (seq !== loadSeq) return;
      error = err instanceof Error ? err.message : 'beatmap search failed';
      if (reset) {
        results = [];
        total = 0;
        nextOffset = null;
      }
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  function submitSearch() {
    syncUrl();
    load(true);
  }

  function clearSearch() {
    query = '';
    mode = '';
    status = 'any';
    syncUrl();
    load(true);
  }

  function changeMode(value: string) {
    mode = value;
    syncUrl();
    load(true);
  }

  function changeStatus(value: string) {
    status = value as BeatmapSearchStatus;
    syncUrl();
    load(true);
  }

  function showMore() {
    if (loading || nextOffset === null) return;
    load(false);
  }
</script>

<svelte:head>
  <title>Beatmaps — Nagoya</title>
</svelte:head>

<ListingLayout
  title="Beatmaps"
  description="Search beatmapsets from this server's configured content provider."
>
  {#snippet toolbar()}
    <div class="beatmaps-toolbar">
      <div class="beatmaps-toolbar__search">
        <SearchInput
          label="Search beatmapset"
          placeholder="Artist, title, mapper or source"
          bind:value={query}
          loading={loading}
          onsubmit={submitSearch}
        />
      </div>
      <div class="beatmaps-toolbar__filter">
        <Select label="Ruleset" options={modeOptions} value={mode} onchange={changeMode} />
      </div>
      <div class="beatmaps-toolbar__filter">
        <Select label="Status" options={statusOptions} value={status} onchange={changeStatus} />
      </div>
      {#if query || mode || status !== 'any'}
        <Button variant="ghost" size="sm" onclick={clearSearch}>Clear filters</Button>
      {/if}
    </div>
  {/snippet}

  {#if error && results.length === 0}
    <ErrorNotice message={error} onretry={() => load(true)} />
  {:else if loading && !loadedOnce}
    <LoadingBlock label="Searching beatmapsets" lines={5} />
  {:else if loadedOnce}
    <p class="result-line muted small">
      <span class="num">{formatNumber(total)}</span>
      {total === 1 ? 'beatmapset' : 'beatmapsets'}
      {#if query.trim()} for “{query.trim()}”{/if}
      {#if loading} · updating…{/if}
    </p>

    {#if error}
      <ErrorNotice message={error} onretry={() => load(false)} />
    {/if}

    {#if results.length === 0}
      <EmptyState title="No beatmapsets found" hint="Try another search or clear the ruleset and status filters.">
        <Button variant="secondary" size="sm" onclick={clearSearch}>Clear filters</Button>
      </EmptyState>
    {:else}
      <div class={`ui-list${loading ? ' is-loading' : ''}`} aria-busy={loading}>
        {#each results as set (set.id)}
          <BeatmapCard {set} variant="row" maxDifficulties={4} showSource />
        {/each}
      </div>

      {#if nextOffset !== null}
        <div class="more-row">
          <Button variant="secondary" disabled={loading} onclick={showMore}>
            {loading ? 'Loading…' : 'Show more beatmapsets'}
          </Button>
        </div>
      {/if}
    {/if}
  {/if}
</ListingLayout>

<style>
  .beatmaps-toolbar {
    display: flex;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 12px;
  }

  .beatmaps-toolbar__search {
    flex: 1 1 300px;
    min-width: 0;
  }

  .beatmaps-toolbar__filter {
    flex: 0 1 170px;
    min-width: 120px;
  }

  .result-line {
    margin: 0 0 8px;
  }

  .is-loading {
    opacity: 0.6;
  }

  .more-row {
    display: flex;
    justify-content: center;
    padding: 16px 0 4px;
  }

  @media (max-width: 640px) {
    .beatmaps-toolbar__filter {
      flex: 1 1 140px;
    }
  }
</style>
