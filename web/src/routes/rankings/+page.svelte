<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { api, type RankingType, type RankingsResponse, type RulesetMode } from '$lib/api';
  import { formatNumber } from '$lib/format';
  import Button from '$lib/ui/controls/Button.svelte';
  import ListingLayout from '$lib/ui/layouts/ListingLayout.svelte';
  import SectionTabs from '$lib/ui/navigation/SectionTabs.svelte';
  import Pagination from '$lib/ui/navigation/Pagination.svelte';
  import RankingRow from '$lib/ui/community/RankingRow.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  const modes: { id: RulesetMode; label: string }[] = [
    { id: 'osu', label: 'osu!' },
    { id: 'taiko', label: 'taiko' },
    { id: 'fruits', label: 'catch' },
    { id: 'mania', label: 'mania' }
  ];
  const types: { id: RankingType; label: string }[] = [
    { id: 'performance', label: 'Performance' },
    { id: 'score', label: 'Ranked score' }
  ];
  const PAGE_SIZE = 50;

  let mode = $state<RulesetMode>('osu');
  let type = $state<RankingType>('performance');
  let pageNumber = $state(1);
  let country = $state('');
  let countryDraft = $state('');
  let countryError = $state<string | null>(null);

  let result = $state<RankingsResponse | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(true);
  let loadSeq = 0;
  let resultsTop = $state<HTMLDivElement | null>(null);

  const totalPages = $derived(result ? Math.max(1, Math.ceil(result.total / PAGE_SIZE)) : 1);

  onMount(() => {
    const params = page.url.searchParams;
    const modeParam = params.get('mode');
    if (modeParam === 'osu' || modeParam === 'taiko' || modeParam === 'fruits' || modeParam === 'mania') {
      mode = modeParam;
    }
    const typeParam = params.get('type');
    if (typeParam === 'performance' || typeParam === 'score') {
      type = typeParam;
    }
    const pageParam = Number.parseInt(params.get('page') ?? '1', 10);
    if (Number.isFinite(pageParam) && pageParam > 0) pageNumber = pageParam;
    const countryParam = (params.get('country') ?? '').toUpperCase();
    if (/^[A-Z]{2}$/.test(countryParam)) {
      country = countryParam;
      countryDraft = countryParam;
    }
    load();
  });

  function syncUrl() {
    const params = new URLSearchParams();
    if (mode !== 'osu') params.set('mode', mode);
    if (type !== 'performance') params.set('type', type);
    if (pageNumber > 1) params.set('page', String(pageNumber));
    if (country) params.set('country', country);
    const search = params.toString();
    history.replaceState(history.state, '', `${location.pathname}${search ? `?${search}` : ''}`);
  }

  async function load() {
    const seq = ++loadSeq;
    loading = true;
    error = null;
    try {
      const response = await api.rankings(mode, type, pageNumber, country || undefined);
      if (seq !== loadSeq) return;
      result = response;
    } catch (err) {
      if (seq !== loadSeq) return;
      result = null;
      error = err instanceof Error ? err.message : 'failed to load rankings';
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  function selectMode(next: RulesetMode) {
    if (next === mode) return;
    mode = next;
    pageNumber = 1;
    syncUrl();
    load();
  }

  function selectType(next: RankingType) {
    if (next === type) return;
    type = next;
    pageNumber = 1;
    syncUrl();
    load();
  }

  function applyCountry(event: SubmitEvent) {
    event.preventDefault();
    const raw = countryDraft.trim().toUpperCase();
    if (raw === '') {
      country = '';
      countryError = null;
    } else if (!/^[A-Z]{2}$/.test(raw)) {
      countryError = 'Enter a two-letter ISO country code (for example JP or US).';
      return;
    } else {
      country = raw;
      countryDraft = raw;
      countryError = null;
    }
    pageNumber = 1;
    syncUrl();
    load();
  }

  function clearCountry() {
    country = '';
    countryDraft = '';
    countryError = null;
    pageNumber = 1;
    syncUrl();
    load();
  }

  function goToPage(next: number) {
    if (next < 1 || loading) return;
    pageNumber = next;
    syncUrl();
    load();
    resultsTop?.scrollIntoView({ block: 'start' });
  }
</script>

<svelte:head>
  <title>Rankings — Nagoya</title>
</svelte:head>

<ListingLayout
  title="Rankings"
  description="Global rankings by performance points or ranked score, from competitive scores stored on this server."
>
  {#snippet toolbar()}
    <div class="rankings-toolbar">
      <div class="filter-group">
        <span class="filter-label">Ruleset</span>
        <SectionTabs
          label="Ruleset"
          options={modes}
          value={mode}
          onchange={(id) => selectMode(id as RulesetMode)}
        />
      </div>

      <div class="filter-group">
        <span class="filter-label">Ranking</span>
        <SectionTabs
          label="Ranking type"
          options={types}
          value={type}
          onchange={(id) => selectType(id as RankingType)}
        />
      </div>

      <form class="country-filter" onsubmit={applyCountry}>
        <label class="field-label" for="rankings-country">Country filter</label>
        <div class="country-filter__controls">
          <input
            id="rankings-country"
            class="input input-sm country-filter__input"
            type="text"
            bind:value={countryDraft}
            maxlength="2"
            placeholder="JP"
            autocomplete="off"
            aria-invalid={countryError ? 'true' : undefined}
            aria-describedby={countryError ? 'rankings-country-error' : undefined}
          />
          <Button type="submit" variant="secondary" size="sm">Apply</Button>
          {#if country}
            <Button variant="ghost" size="sm" onclick={clearCountry}>Clear</Button>
          {/if}
        </div>
        {#if countryError}
          <p id="rankings-country-error" class="field-hint country-error" role="alert">{countryError}</p>
        {/if}
      </form>
    </div>
  {/snippet}

  <div bind:this={resultsTop} class="results-anchor"></div>

  {#if error}
    <ErrorNotice message={error} onretry={load} />
  {:else if loading && !result}
    <LoadingBlock label="Loading rankings" lines={6} />
  {:else if result}
    <div class="result-meta">
      <p class="muted small">
        <span class="num">{formatNumber(result.total)}</span>
        ranked {result.total === 1 ? 'player' : 'players'}
        {#if country}
          in <span class="pill pill-accent">{country}</span>
        {/if}
        {#if loading} · updating…{/if}
      </p>
      <Pagination
        page={pageNumber}
        {totalPages}
        hasNext={Boolean(result.cursor)}
        onchange={goToPage}
      />
    </div>

    {#if result.ranking.length === 0}
      <EmptyState
        title="No ranked players match this view"
        hint={country
          ? `No players with country ${country} have a ranking in this ruleset yet.`
          : 'Rankings populate once players submit competitive scores.'}
      />
    {:else}
      <div class={`table-scroll${loading ? ' is-loading' : ''}`} aria-busy={loading}>
        <table class="data ranking-table">
          <thead>
            <tr>
              <th class="num">Rank</th>
              <th>Player</th>
              <th class="num">pp</th>
              <th class="num">Ranked score</th>
              <th class="num rankings-col-secondary">Accuracy</th>
              <th class="num rankings-col-tertiary">Plays</th>
            </tr>
          </thead>
          <tbody>
            {#each result.ranking as entry, index (entry.user?.id ?? `${pageNumber}-${index}`)}
              <RankingRow
                {entry}
                {index}
                pageNumber={pageNumber}
                pageSize={PAGE_SIZE}
                {type}
                countryFilter={Boolean(country)}
              />
            {/each}
          </tbody>
        </table>
      </div>

      <div class="result-footer">
        <Pagination
          page={pageNumber}
          {totalPages}
          hasNext={Boolean(result.cursor)}
          onchange={goToPage}
        />
      </div>
    {/if}
  {/if}
</ListingLayout>

<style>
  .rankings-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 14px 24px;
  }

  .filter-group {
    display: grid;
    gap: 5px;
    min-width: 0;
  }

  .filter-label {
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }

  .country-filter {
    display: grid;
    gap: 5px;
    margin-left: auto;
    min-width: 190px;
  }

  .country-filter__controls {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .country-filter__input {
    width: 60px;
    text-align: center;
    font-family: var(--font-num);
    font-weight: 600;
  }

  .country-error {
    color: var(--danger);
  }

  .results-anchor {
    scroll-margin-top: calc(var(--header-height) + 12px);
  }

  .result-meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 10px;
  }

  .result-meta p {
    margin: 0;
  }

  .result-meta :global(.pill) {
    margin-left: 2px;
  }

  .is-loading {
    opacity: 0.55;
  }

  .ranking-table {
    min-width: 640px;
  }

  .result-footer {
    display: flex;
    justify-content: flex-end;
    margin-top: 12px;
  }

  @media (max-width: 800px) {
    .country-filter {
      margin-left: 0;
      width: 100%;
    }
  }

  @media (max-width: 700px) {
    .rankings-col-secondary,
    .rankings-col-tertiary {
      display: none;
    }

    .ranking-table {
      min-width: 0;
    }

    .result-meta :global(.ui-pagination) {
      width: 100%;
      justify-content: space-between;
    }

    .result-footer {
      display: none;
    }
  }
</style>
