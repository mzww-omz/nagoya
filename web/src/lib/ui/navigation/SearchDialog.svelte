<script lang="ts">
  import { goto } from '$app/navigation';
  import { api, type Beatmapset, type UserCompact } from '$lib/api';
  import Avatar from '../community/Avatar.svelte';
  import BeatmapCover from '../gameplay/BeatmapCover.svelte';
  import Button from '../controls/Button.svelte';
  import EmptyState from '../foundation/EmptyState.svelte';
  import LoadingBlock from '../foundation/LoadingBlock.svelte';

  interface Props {
    open: boolean;
  }

  let { open = $bindable() }: Props = $props();

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);

  let query = $state('');
  let users = $state<UserCompact[]>([]);
  let userTotal = $state(0);
  let userError = $state<string | null>(null);
  let sets = $state<Beatmapset[]>([]);
  let setTotal = $state(0);
  let setError = $state<string | null>(null);
  let searching = $state(false);
  let searchedQuery = $state('');

  const trimmed = $derived(query.trim());

  $effect(() => {
    const el = dialogEl;
    if (!el) return;
    if (open && !el.open) {
      el.showModal();
      queueMicrotask(() => inputEl?.focus());
    } else if (!open && el.open) {
      el.close();
    }
  });

  $effect(() => {
    if (!open) return;
    const q = trimmed;
    if (q.length < 2) {
      users = [];
      sets = [];
      userTotal = 0;
      setTotal = 0;
      userError = null;
      setError = null;
      searching = false;
      searchedQuery = '';
      return;
    }

    let cancelled = false;
    searching = true;
    const handle = setTimeout(async () => {
      const [userResult, setResult] = await Promise.allSettled([
        api.searchUsers(q, 1),
        api.searchBeatmapsets(q, 0)
      ]);
      if (cancelled) return;
      searching = false;
      searchedQuery = q;
      if (userResult.status === 'fulfilled') {
        users = userResult.value.user.data.slice(0, 6);
        userTotal = userResult.value.total;
        userError = null;
      } else {
        users = [];
        userTotal = 0;
        userError = userResult.reason instanceof Error ? userResult.reason.message : 'player search failed';
      }
      if (setResult.status === 'fulfilled') {
        sets = setResult.value.beatmapsets.slice(0, 6);
        setTotal = setResult.value.total;
        setError = null;
      } else {
        sets = [];
        setTotal = 0;
        setError = setResult.reason instanceof Error ? setResult.reason.message : 'beatmap search failed';
      }
    }, 220);

    return () => {
      cancelled = true;
      clearTimeout(handle);
    };
  });

  function close() {
    open = false;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const q = trimmed;
    if (!q) return;
    close();
    goto(`/search?q=${encodeURIComponent(q)}`);
  }

  function onDialogClick(event: MouseEvent) {
    if (event.target === dialogEl) close();
  }
</script>

<dialog
  bind:this={dialogEl}
  class="search-dialog"
  aria-labelledby="global-search-title"
  onclose={() => (open = false)}
  onclick={onDialogClick}
>
  <div class="search-shell">
    <h2 id="global-search-title" class="visually-hidden">Global search</h2>
    <form class="search-bar" onsubmit={submit}>
      <svg class="search-bar__icon" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <circle cx="7" cy="7" r="4.75" stroke="currentColor" stroke-width="1.5" />
        <path d="M10.5 10.5L14 14" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
      <label class="visually-hidden" for="global-search-input">Search players and beatmaps</label>
      <input
        bind:this={inputEl}
        id="global-search-input"
        class="search-bar__input"
        type="search"
        bind:value={query}
        placeholder="Search players, beatmaps, artists…"
        autocomplete="off"
        spellcheck="false"
      />
      <Button variant="secondary" size="sm" onclick={close} ariaLabel="Close search">Esc</Button>
    </form>

    <div class="search-body" aria-live="polite">
      {#if trimmed.length < 2}
        <EmptyState
          title="Search the community"
          hint="Type at least two characters to find players and beatmapsets. Press Enter for the full results page."
        />
      {:else if searching && searchedQuery === ''}
        <LoadingBlock label="Searching" lines={4} />
      {:else}
        <div class={`search-results${searching ? ' search-results--busy' : ''}`}>
          <section class="search-section">
            <div class="search-section__head">
              <h3>Players</h3>
              {#if userTotal > 0}<span class="num muted small">{userTotal}</span>{/if}
            </div>
            {#if userError}
              <p class="muted small">Player search is unavailable ({userError}).</p>
            {:else if users.length === 0}
              <p class="muted small">No players matched “{searchedQuery}”.</p>
            {:else}
              <ul class="search-list">
                {#each users as user (user.id)}
                  <li>
                    <a class="search-result" href="/users/{user.id}" onclick={close}>
                      <Avatar name={user.username} id={user.id} size="sm" online={user.is_online} />
                      <span class="search-result__title">{user.username}</span>
                      {#if user.country}
                        <span class="pill pill-muted">{user.country.code}</span>
                      {/if}
                    </a>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>

          <section class="search-section">
            <div class="search-section__head">
              <h3>Beatmapsets</h3>
              {#if setTotal > 0}<span class="num muted small">{setTotal}</span>{/if}
            </div>
            {#if setError}
              <p class="muted small">Beatmap search is unavailable ({setError}).</p>
            {:else if sets.length === 0}
              <p class="muted small">No beatmapsets matched “{searchedQuery}”.</p>
            {:else}
              <ul class="search-list">
                {#each sets as set (set.id)}
                  <li>
                    <a class="search-result" href="/beatmaps/{set.id}" onclick={close}>
                      <BeatmapCover title={set.title} artist={set.artist} id={set.id} size="sm" />
                      <span class="search-result__text">
                        <span class="search-result__title">{set.artist} – {set.title}</span>
                        <span class="search-result__sub">mapped by {set.creator}</span>
                      </span>
                    </a>
                  </li>
                {/each}
              </ul>
            {/if}
          </section>
        </div>

        {#if trimmed.length >= 2}
          <div class="search-footer">
            <Button href="/search?q={encodeURIComponent(trimmed)}" variant="secondary" size="sm" onclick={close}>
              View all results for “{trimmed}”
            </Button>
          </div>
        {/if}
      {/if}
    </div>
  </div>
</dialog>

<style>
  .search-dialog {
    width: min(680px, calc(100vw - 32px));
    max-height: min(680px, calc(100dvh - 80px));
    margin: 9vh auto auto;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--ink);
  }

  .search-dialog::backdrop {
    background: hsl(var(--h) var(--bg-s) 4% / 0.72);
  }

  .search-shell {
    display: flex;
    flex-direction: column;
    max-height: inherit;
  }

  .search-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--line);
  }

  .search-bar__icon {
    flex: none;
    color: var(--muted);
  }

  .search-bar__input {
    flex: 1;
    min-width: 0;
    min-height: 30px;
    padding: 2px 0;
    border: 0;
    background: transparent;
    font-size: 16px;
  }

  .search-bar__input:focus-visible {
    outline: none;
  }

  .search-bar:focus-within {
    box-shadow: inset 0 -1px 0 var(--accent);
  }

  .search-body {
    overflow-y: auto;
    padding: 14px;
  }

  .search-results {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 18px;
  }

  .search-results--busy {
    opacity: 0.62;
  }

  .search-section__head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--line-soft);
  }

  .search-section h3 {
    margin: 0;
    color: var(--muted-strong);
    font-size: 12px;
    font-weight: 600;
  }

  .search-list {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .search-result {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 42px;
    padding: 6px 7px;
    border-radius: var(--radius-sm);
    color: var(--ink);
    text-decoration: none;
  }

  .search-result:hover {
    background: var(--surface-2);
    color: var(--ink);
  }

  .search-result__text {
    display: grid;
    min-width: 0;
  }

  .search-result__title {
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .search-result__sub {
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .search-footer {
    display: flex;
    justify-content: flex-end;
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }

  @media (max-width: 620px) {
    .search-results {
      grid-template-columns: 1fr;
    }
  }
</style>
