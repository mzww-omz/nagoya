<script lang="ts">
  import { onMount } from 'svelte';
  import {
    api,
    ApiError,
    type RankingType,
    type RankingsResponse,
    type RulesetMode
  } from '$lib/api';
  import { isRulesetMode } from '$lib/domain';
  import { RANKING_TYPES } from '$lib/navigation';
  import { formatNumber } from '$lib/format';
  import CountryFlag from '$lib/components/CountryFlag.svelte';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import Pagination from '$lib/components/Pagination.svelte';
  import RankingRow from '$lib/components/RankingRow.svelte';
  import RulesetTabs from '$lib/components/RulesetTabs.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  const PAGE_SIZE = 50;
  const initial = new URLSearchParams(typeof window === 'undefined' ? '' : window.location.search);
  const initialMode = initial.get('mode');
  const initialType = initial.get('type');

  let mode = $state<RulesetMode>(isRulesetMode(initialMode) ? initialMode : 'osu');
  let type = $state<RankingType>(initialType === 'score' ? 'score' : 'performance');
  let page = $state(Math.max(1, Number(initial.get('page') ?? 1) || 1));
  const initialCountry = initial.get('country')?.trim().toUpperCase().slice(0, 2) || null;
  let country = $state<string | null>(initialCountry);
  let countryInput = $state(initialCountry ?? '');

  let result = $state<RankingsResponse | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selectedKey = $state<string | null>(null);
  let requestId = 0;
  let tableTop: HTMLElement | undefined = $state();

  const totalPages = $derived(Math.max(1, Math.ceil((result?.total ?? 0) / PAGE_SIZE)));

  function syncUrl() {
    if (typeof window === 'undefined') return;
    const params = new URLSearchParams();
    if (mode !== 'osu') params.set('mode', mode);
    if (type !== 'performance') params.set('type', type);
    if (country) params.set('country', country);
    if (page > 1) params.set('page', String(page));
    const qs = params.toString();
    window.history.replaceState(null, '', qs ? `/rankings?${qs}` : '/rankings');
  }

  async function load() {
    const id = ++requestId;
    loading = true;
    error = null;
    try {
      const response = await api.rankings(mode, type, page, country ?? undefined);
      if (id !== requestId) return;
      result = response;
      if (page > 1 && response.ranking.length === 0 && response.total > 0) {
        page = Math.max(1, Math.ceil(response.total / PAGE_SIZE));
        void load();
        return;
      }
    } catch (err) {
      if (id !== requestId) return;
      result = null;
      error =
        err instanceof ApiError
          ? err.message
          : err instanceof Error
            ? err.message
            : 'failed to load rankings';
    } finally {
      if (id === requestId) loading = false;
    }
    syncUrl();
  }

  function changeMode(next: RulesetMode | 'all') {
    if (next === 'all' || next === mode) return;
    mode = next;
    page = 1;
    void load();
  }

  function changeType(next: string) {
    if (next === type) return;
    type = next as RankingType;
    page = 1;
    void load();
  }

  function applyCountry() {
    const raw = countryInput.trim().toUpperCase();
    if (raw && !/^[A-Z]{2}$/.test(raw)) {
      error = 'Enter a two-letter ISO 3166-1 country code (for example JP).';
      return;
    }
    const next = raw || null;
    if (next === country) return;
    country = next;
    page = 1;
    void load();
  }

  function clearCountry() {
    countryInput = '';
    if (country === null) return;
    country = null;
    page = 1;
    void load();
  }

  function goToPage(next: number) {
    page = next;
    selectedKey = null;
    void load();
    tableTop?.scrollIntoView({ behavior: 'smooth', block: 'start' });
  }

  onMount(() => {
    void load();
  });
</script>

<svelte:head>
  <title>Rankings — Nagoya</title>
</svelte:head>

<PageHeader title="rankings" icon="rankings" />

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="page-section__head">
      <div class="section-head">
        <h2>player rankings</h2>
        <p>Global and country-filtered performance rankings stored by this server.</p>
      </div>
      {#if result}
        <span class="surface-panel__meta">{formatNumber(result.total)} ranked players</span>
      {/if}
    </div>

    <div class="toolbar rankings-toolbar">
      <div class="toolbar__group">
        <span class="toolbar__label">ruleset</span>
        <RulesetTabs value={mode} onchange={changeMode} label="Ruleset" />
      </div>
      <div class="toolbar__divider" aria-hidden="true"></div>
      <div class="toolbar__group">
        <span class="toolbar__label">ranking type</span>
        <SectionTabs
          tabs={RANKING_TYPES.map((item) => ({ id: item.id, label: item.label }))}
          active={type}
          onchange={changeType}
          label="Ranking type"
          variant="pills"
        />
      </div>
      <div class="toolbar__divider" aria-hidden="true"></div>
      <form
        class="toolbar__group"
        onsubmit={(event) => {
          event.preventDefault();
          applyCountry();
        }}
      >
        <label class="toolbar__label" for="country-filter">country filter</label>
        <div class="toolbar__form">
          {#if country}
            <CountryFlag code={country} />
          {/if}
          <input
            id="country-filter"
            class="country-input"
            type="text"
            bind:value={countryInput}
            maxlength="2"
            placeholder="e.g. JP"
            autocomplete="off"
            aria-label="Two-letter country code"
          />
          <button type="submit" class="btn btn--secondary btn--sm">apply</button>
          {#if country}
            <button type="button" class="btn btn--ghost btn--sm" onclick={clearCountry}>clear</button>
          {/if}
        </div>
      </form>
    </div>
  </section>

  <section class="page-section" bind:this={tableTop} aria-live="polite">
    {#if loading}
      <StatePanel kind="loading" title="Loading rankings…" description="Fetching stored player statistics." />
    {:else if error}
      <StatePanel
        kind="error"
        title="Rankings could not be loaded"
        description={error}
        actionLabel="Try again"
        onaction={() => load()}
      />
    {:else if !result || result.ranking.length === 0}
      <StatePanel
        kind="empty"
        icon="rankings"
        title={country ? `No ranked players with country ${country}` : 'No ranked players yet'}
        description={country
          ? 'Country rankings only include players who selected this country in settings.'
          : 'Players appear here once ranked scores have been submitted.'}
        actionLabel={country ? 'Show global rankings' : undefined}
        onaction={country ? clearCountry : undefined}
      />
    {:else}
      {#if country}
        <div class="surface-panel surface-panel--soft country-banner">
          <CountryFlag code={country} />
          <span>
            Country ranking for <strong>{country}</strong> — {formatNumber(result.total)} players.
            Rank numbers show country position; hover a rank to see the global position.
          </span>
        </div>
      {/if}
      <div class="ranking-wrap">
        <table class="ranking-table" aria-label={country ? `${country} player rankings` : 'Global player rankings'}>
          <caption class="sr-only">
            Player rankings for {mode}, sorted by {type === 'performance' ? 'performance pp' : 'ranked score'}.
          </caption>
          <thead>
            <tr>
              <th scope="col" class="col-rank"><span class="sr-only">{country ? 'Country rank' : 'Rank'}</span></th>
              <th scope="col"><span class="sr-only">Player</span></th>
              <th scope="col" class="is-num col-secondary col-accuracy">Accuracy</th>
              <th scope="col" class="is-num col-secondary col-plays">Play count</th>
              <th scope="col" class="is-num col-secondary col-score {type === 'score' ? 'is-sorted' : ''}">Ranked score</th>
              <th scope="col" class="is-num col-pp {type === 'performance' ? 'is-sorted' : ''}">Performance</th>
            </tr>
          </thead>
          <tbody>
            {#each result.ranking as entry, index (entry.user?.id ?? `${page}-${index}`)}
              <RankingRow
                {entry}
                rank={(page - 1) * PAGE_SIZE + index + 1}
                {type}
                countryMode={Boolean(country)}
                selected={selectedKey === String(entry.user?.id ?? `${page}-${index}`)}
                onselect={() => (selectedKey = String(entry.user?.id ?? `${page}-${index}`))}
              />
            {/each}
          </tbody>
        </table>
      </div>

      <div class="pagination-bar">
        <span class="pagination-bar__meta">
          page {page} of {totalPages} · {formatNumber(result.total)} players
        </span>
        <Pagination {page} {totalPages} onchange={goToPage} label="Ranking pages" />
        <Pagination {page} {totalPages} onchange={goToPage} variant="compact" label="Ranking pages compact" />
      </div>
    {/if}
  </section>
</main>

<style>
  .country-input {
    width: 76px;
    text-transform: uppercase;
    font-family: var(--font-display);
    font-weight: 700;
    letter-spacing: 0.04em;
  }

  .country-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
    padding: 9px 12px;
    color: var(--l2);
    font-size: 12px;
    font-weight: 600;
    line-height: 1.45;
  }

  .country-banner strong {
    color: var(--c1);
  }

  .rankings-toolbar {
    align-items: flex-end;
  }

  @media (max-width: 760px) {
    .rankings-toolbar .toolbar__divider {
      display: none;
    }

    .rankings-toolbar .toolbar__group {
      flex: 1 1 100%;
    }
  }
</style>
