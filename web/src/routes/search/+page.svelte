<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { api, type Beatmapset, type UserCompact } from '$lib/api';
  import { formatNumber } from '$lib/format';
  import CommunityPage from '$lib/ui/layouts/CommunityPage.svelte';
  import SearchInput from '$lib/ui/controls/SearchInput.svelte';
  import PlayerIdentity from '$lib/ui/community/PlayerIdentity.svelte';
  import BeatmapCard from '$lib/ui/gameplay/BeatmapCard.svelte';
  import EmptyState from '$lib/ui/foundation/EmptyState.svelte';
  import ErrorNotice from '$lib/ui/foundation/ErrorNotice.svelte';
  import LoadingBlock from '$lib/ui/foundation/LoadingBlock.svelte';

  let queryDraft = $state('');
  let users = $state<UserCompact[]>([]);
  let userTotal = $state(0);
  let userError = $state<string | null>(null);
  let userLoading = $state(false);

  let sets = $state<Beatmapset[]>([]);
  let setTotal = $state(0);
  let setError = $state<string | null>(null);
  let setLoading = $state(false);

  let loadedQuery = '';
  let seq = 0;

  const query = $derived(page.url.searchParams.get('q')?.trim() ?? '');

  $effect(() => {
    queryDraft = query;
  });

  $effect(() => {
    const q = query;
    if (q === loadedQuery) return;
    loadedQuery = q;
    runSearch(q);
  });

  async function runSearch(q: string) {
    const requestSeq = ++seq;
    if (!q) {
      users = [];
      sets = [];
      userTotal = 0;
      setTotal = 0;
      userError = null;
      setError = null;
      userLoading = false;
      setLoading = false;
      return;
    }
    userLoading = true;
    setLoading = true;
    userError = null;
    setError = null;
    const [userResult, setResult] = await Promise.allSettled([
      api.searchUsers(q, 1),
      api.searchBeatmapsets(q, 0)
    ]);
    if (requestSeq !== seq) return;
    if (userResult.status === 'fulfilled') {
      users = userResult.value.user.data;
      userTotal = userResult.value.total;
    } else {
      users = [];
      userTotal = 0;
      userError = userResult.reason instanceof Error ? userResult.reason.message : 'player search failed';
    }
    userLoading = false;

    if (setResult.status === 'fulfilled') {
      sets = setResult.value.beatmapsets;
      setTotal = setResult.value.total;
    } else {
      sets = [];
      setTotal = 0;
      setError = setResult.reason instanceof Error ? setResult.reason.message : 'beatmap search failed';
    }
    setLoading = false;
  }

  function submit(q: string) {
    goto(q ? `/search?q=${encodeURIComponent(q)}` : '/search');
  }
</script>

<svelte:head>
  <title>{query ? `${query} — Search — Nagoya` : 'Search — Nagoya'}</title>
</svelte:head>

<CommunityPage title="Search" description="Find players and beatmapsets across this Nagoya server.">
  <div class="search-form-wrap">
    <SearchInput label="Search players and beatmaps" placeholder="Player name, artist, title or mapper" bind:value={queryDraft} onsubmit={submit} />
  </div>

  {#if !query}
    <EmptyState title="Enter a search term" hint="Search matches player usernames and beatmapset metadata (artist, title, mapper)." />
  {:else}
    <p class="muted small query-summary">Results for <strong class="query-term">“{query}”</strong></p>

    <div class="search-grid">
      <section class="section" aria-labelledby="search-users-title">
        <div class="section-head">
          <h2 id="search-users-title" class="section-title">
            Players
            {#if !userLoading && !userError}<span class="num muted">{formatNumber(userTotal)}</span>{/if}
          </h2>
        </div>

        {#if userLoading}
          <LoadingBlock label="Searching players" lines={3} />
        {:else if userError}
          <ErrorNotice message={userError} onretry={() => runSearch(query)} />
        {:else if users.length === 0}
          <EmptyState title="No players matched" hint="Try an exact username or a shorter prefix." />
        {:else}
          <ul class="ui-list player-list">
            {#each users as user (user.id)}
              <li>
                <PlayerIdentity user={user} size="md" meta={`User #${user.id}${user.is_supporter ? ' · supporter' : ''}`} />
              </li>
            {/each}
          </ul>
          {#if userTotal > users.length}
            <p class="muted tiny show-note">Showing the first {users.length} of {formatNumber(userTotal)} matching players.</p>
          {/if}
        {/if}
      </section>

      <section class="section" aria-labelledby="search-sets-title">
        <div class="section-head">
          <h2 id="search-sets-title" class="section-title">
            Beatmapsets
            {#if !setLoading && !setError}<span class="num muted">{formatNumber(setTotal)}</span>{/if}
          </h2>
        </div>

        {#if setLoading}
          <LoadingBlock label="Searching beatmapsets" lines={3} />
        {:else if setError}
          <p class="notice notice-info">Beatmap search is unavailable on this server: {setError}</p>
        {:else if sets.length === 0}
          <EmptyState title="No beatmapsets matched" hint="Try a different artist, title or mapper name." />
        {:else}
          <div class="ui-list">
            {#each sets as set (set.id)}
              <BeatmapCard {set} variant="search" maxDifficulties={4} />
            {/each}
          </div>
          {#if setTotal > sets.length}
            <p class="muted tiny show-note">Showing the first {sets.length} of {formatNumber(setTotal)} matching beatmapsets.</p>
          {/if}
        {/if}
      </section>
    </div>
  {/if}
</CommunityPage>

<style>
  .search-form-wrap {
    max-width: 680px;
    margin-bottom: var(--space-5);
  }

  .query-summary {
    margin: 0 0 var(--space-4);
  }

  .query-term {
    color: var(--ink);
  }

  .search-grid {
    display: grid;
    grid-template-columns: minmax(0, 0.85fr) minmax(0, 1.15fr);
    gap: var(--space-8);
    align-items: start;
  }

  .player-list {
    list-style: none;
  }

  .player-list li {
    padding: 10px 12px;
    border-bottom: 1px solid var(--line-soft);
  }

  .player-list li:last-child {
    border-bottom: 0;
  }

  .show-note {
    margin: 8px 0 0;
  }

  @media (max-width: 900px) {
    .search-grid {
      grid-template-columns: 1fr;
      gap: var(--space-6);
    }
  }
</style>
