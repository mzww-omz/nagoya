<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, type Relation, type UserCompact } from '$lib/api';
  import { session } from '$lib/auth';
  import { onRealtimeEvent, type RealtimeEvent } from '$lib/realtime';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import PlayerIdentity from '$lib/components/PlayerIdentity.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  type RelationKind = 'friend' | 'block' | 'mute';

  let friends = $state<Relation[]>([]);
  let blocks = $state<Relation[]>([]);
  let mutes = $state<Relation[]>([]);
  let users = $state<Record<number, UserCompact | null>>({});
  let loading = $state(true);
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let authRequired = $state(false);
  let requestedFor = $state(-1);
  let busyKey = $state<string | null>(null);

  let searchText = $state('');
  let searchResults = $state<UserCompact[]>([]);
  let searchBusy = $state(false);
  let searched = $state(false);
  let searchError = $state<string | null>(null);

  const isAuthed = $derived(Boolean($session.user));
  const currentId = $derived($session.user?.id ?? null);

  async function resolveUser(id: number): Promise<void> {
    if (id in users) return;
    users = { ...users, [id]: null };
    try {
      const profile = await api.user(String(id));
      users = { ...users, [id]: profile };
    } catch {
      users = { ...users, [id]: null };
    }
  }

  async function loadAll() {
    loading = true;
    error = null;
    try {
      const [friendList, blockList, muteList] = await Promise.all([
        api.friends(),
        api.blocks(),
        api.mutes()
      ]);
      friends = friendList;
      blocks = blockList;
      mutes = muteList;
      authRequired = false;
      const ids = [
        ...new Set([...friendList, ...blockList, ...muteList].map((relation) => relation.target_id))
      ];
      await Promise.all(ids.map((id) => resolveUser(id)));
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) {
        authRequired = true;
      } else {
        error = err instanceof ApiError ? err.message : 'failed to load your relations';
      }
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (!$session.loaded) return;
    const id = currentId;
    if (id === null) {
      requestedFor = -1;
      authRequired = true;
      loading = false;
      return;
    }
    if (requestedFor !== id) {
      requestedFor = id;
      void loadAll();
    }
  });

  /**
   * Apply realtime hints (v0.11.0): friend presence updates the
   * resolved user entries in place; friend-list changes and
   * reconnects re-fetch the authoritative REST lists (skipping
   * reloads the local action already performed).
   */
  function applyRealtime(event: RealtimeEvent) {
    switch (event.event) {
      case 'presence': {
        const id = event.data?.user_id;
        const online = event.data?.online;
        const existing = typeof id === 'number' ? users[id] : null;
        if (typeof id === 'number' && typeof online === 'boolean' && existing) {
          users = { ...users, [id]: { ...existing, is_online: online } };
        }
        break;
      }
      case 'friend.added': {
        const id = event.data?.user_id;
        if (typeof id === 'number' && !friends.some((relation) => relation.target_id === id)) {
          void loadAll();
        }
        break;
      }
      case 'friend.removed': {
        const id = event.data?.user_id;
        if (typeof id === 'number' && friends.some((relation) => relation.target_id === id)) {
          void loadAll();
        }
        break;
      }
      case 'reconnected':
        if (requestedFor >= 0) void loadAll();
        break;
      default:
        break;
    }
  }

  onMount(() => onRealtimeEvent(applyRealtime));

  function hasRelation(kind: RelationKind, id: number): boolean {
    const list = kind === 'friend' ? friends : kind === 'block' ? blocks : mutes;
    return list.some((relation) => relation.target_id === id);
  }

  async function addRelation(kind: RelationKind, targetId: number) {
    error = null;
    notice = null;
    const key = `add:${kind}:${targetId}`;
    busyKey = key;
    try {
      if (kind === 'friend') await api.addFriend(targetId);
      else if (kind === 'block') await api.addBlock(targetId);
      else await api.addMute(targetId);
      notice =
        kind === 'friend'
          ? 'Friend added.'
          : kind === 'block'
            ? 'Player blocked.'
            : 'Player muted.';
      await loadAll();
    } catch (err) {
      error = err instanceof ApiError ? err.message : `failed to add ${kind}`;
    } finally {
      busyKey = null;
    }
  }

  async function removeRelation(kind: RelationKind, targetId: number) {
    error = null;
    notice = null;
    const key = `remove:${kind}:${targetId}`;
    busyKey = key;
    try {
      if (kind === 'friend') await api.removeFriend(targetId);
      else if (kind === 'block') await api.removeBlock(targetId);
      else await api.removeMute(targetId);
      notice =
        kind === 'friend'
          ? 'Friend removed.'
          : kind === 'block'
            ? 'Player unblocked.'
            : 'Player unmuted.';
      await loadAll();
    } catch (err) {
      error = err instanceof ApiError ? err.message : `failed to remove ${kind}`;
    } finally {
      busyKey = null;
    }
  }

  async function runSearch() {
    const text = searchText.trim();
    if (!text) {
      searchResults = [];
      searched = false;
      searchError = null;
      return;
    }
    searchBusy = true;
    searchError = null;
    try {
      const response = await api.searchUsers(text);
      searchResults = response.user.data.filter((user) => user.id !== currentId);
      searched = true;
    } catch (err) {
      searchError = err instanceof ApiError ? err.message : 'player search failed';
      searchResults = [];
      searched = true;
    } finally {
      searchBusy = false;
    }
  }
</script>

<svelte:head>
  <title>Friends — Nagoya</title>
</svelte:head>

<PageHeader title="friends" icon="users" />

<main class="page-content" id="main-content">
  {#if !$session.loaded || (loading && requestedFor === -1)}
    <section class="page-section">
      <StatePanel kind="loading" title="Loading your friends…" />
    </section>
  {:else if authRequired || !isAuthed}
    <section class="page-section">
      <StatePanel
        kind="auth"
        title="Log in to manage friends"
        description="Friends, blocks and mutes are private to your account. Sign in to see and manage your relationships."
        actionLabel="Log in"
        href="/login?next=/friends"
      />
    </section>
  {:else if error && friends.length === 0 && blocks.length === 0 && mutes.length === 0}
    <section class="page-section">
      <StatePanel
        kind="error"
        title="Friends could not be loaded"
        description={error}
        actionLabel="Try again"
        onaction={loadAll}
      />
    </section>
  {:else}
    {#if error}
      <p class="notice notice--error page-notice" role="alert">{error}</p>
    {/if}
    {#if notice}
      <p class="notice notice--success page-notice" role="status">{notice}</p>
    {/if}

    <section class="page-section" aria-labelledby="find-players-heading">
      <div class="page-section__head">
        <div class="section-head">
          <h2 id="find-players-heading">find players</h2>
          <p>Search public profiles, then add a friend or apply a block / mute control.</p>
        </div>
        <span class="surface-panel__meta">{friends.length} friend{friends.length === 1 ? '' : 's'}</span>
      </div>
      <div class="surface-panel friend-search">
        <form
          class="friend-search__form"
          onsubmit={(event) => {
            event.preventDefault();
            void runSearch();
          }}
        >
          <label class="sr-only" for="friend-search-input">Search players by username</label>
          <input
            id="friend-search-input"
            type="search"
            bind:value={searchText}
            placeholder="Search by username…"
            autocomplete="off"
          />
          <button type="submit" class="btn btn--primary btn--sm" disabled={searchBusy}>
            <Icon name="search" /> {searchBusy ? 'searching…' : 'search'}
          </button>
        </form>
        {#if searchError}
          <p class="notice notice--error" role="alert">{searchError}</p>
        {:else if searchBusy}
          <StatePanel kind="loading" title="Searching players…" />
        {:else if searched && searchResults.length === 0}
          <StatePanel
            kind="empty"
            icon="search"
            title="No players matched"
            description="Try a different username or check the spelling."
          />
        {:else if searchResults.length > 0}
          <div class="relation-list">
            {#each searchResults as user (user.id)}
              <div class="relation-row">
                <PlayerIdentity {user} href="/users/{user.id}" size={28} showOnline />
                <div class="relation-row__actions">
                  {#if hasRelation('friend', user.id)}
                    <span class="pill pill--playing"><Icon name="check" /> friend</span>
                  {:else}
                    <button
                      type="button"
                      class="btn btn--secondary btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => addRelation('friend', user.id)}
                    >
                      {busyKey === `add:friend:${user.id}` ? 'adding…' : 'add friend'}
                    </button>
                  {/if}
                  {#if hasRelation('mute', user.id)}
                    <span class="pill pill--soft">muted</span>
                  {:else}
                    <button
                      type="button"
                      class="btn btn--ghost btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => addRelation('mute', user.id)}
                    >
                      mute
                    </button>
                  {/if}
                  {#if hasRelation('block', user.id)}
                    <span class="pill">blocked</span>
                  {:else}
                    <button
                      type="button"
                      class="btn btn--ghost btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => addRelation('block', user.id)}
                    >
                      block
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>

    <section class="page-section" aria-label="Your relationships">
      <div class="relation-grid">
        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>friends</h2>
            <span class="surface-panel__meta">{friends.length}</span>
          </div>
          {#if loading}
            <StatePanel kind="loading" title="Loading friends…" />
          {:else if friends.length === 0}
            <StatePanel
              kind="empty"
              icon="users"
              title="No friends yet"
              description="Search for players above to add your first friend."
            />
          {:else}
            <div class="relation-list">
              {#each friends as relation (relation.target_id)}
                <div class="relation-row">
                  {#if users[relation.target_id]}
                    <PlayerIdentity
                      user={users[relation.target_id]}
                      href="/users/{relation.target_id}"
                      size={28}
                      showOnline
                    />
                  {:else}
                    <a class="relation-row__fallback" href="/users/{relation.target_id}">player #{relation.target_id}</a>
                  {/if}
                  <div class="relation-row__actions">
                    {#if relation.mutual}<span class="pill pill--soft">mutual</span>{/if}
                    <button
                      type="button"
                      class="btn btn--ghost btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => removeRelation('friend', relation.target_id)}
                    >
                      {busyKey === `remove:friend:${relation.target_id}` ? 'removing…' : 'remove'}
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </section>

        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>blocked</h2>
            <span class="surface-panel__meta">{blocks.length}</span>
          </div>
          {#if blocks.length === 0}
            <StatePanel
              kind="empty"
              icon="ban"
              title="No blocked players"
              description="Blocked players cannot send you direct messages or friend requests."
            />
          {:else}
            <div class="relation-list">
              {#each blocks as relation (relation.target_id)}
                <div class="relation-row">
                  {#if users[relation.target_id]}
                    <PlayerIdentity user={users[relation.target_id]} href="/users/{relation.target_id}" size={28} />
                  {:else}
                    <a class="relation-row__fallback" href="/users/{relation.target_id}">player #{relation.target_id}</a>
                  {/if}
                  <div class="relation-row__actions">
                    <button
                      type="button"
                      class="btn btn--secondary btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => removeRelation('block', relation.target_id)}
                    >
                      {busyKey === `remove:block:${relation.target_id}` ? 'unblocking…' : 'unblock'}
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </section>

        <section class="surface-panel">
          <div class="surface-panel__head">
            <h2>muted</h2>
            <span class="surface-panel__meta">{mutes.length}</span>
          </div>
          {#if mutes.length === 0}
            <StatePanel
              kind="empty"
              icon="comment-dots"
              title="No muted players"
              description="Muted players' channel messages are hidden from you."
            />
          {:else}
            <div class="relation-list">
              {#each mutes as relation (relation.target_id)}
                <div class="relation-row">
                  {#if users[relation.target_id]}
                    <PlayerIdentity user={users[relation.target_id]} href="/users/{relation.target_id}" size={28} />
                  {:else}
                    <a class="relation-row__fallback" href="/users/{relation.target_id}">player #{relation.target_id}</a>
                  {/if}
                  <div class="relation-row__actions">
                    <button
                      type="button"
                      class="btn btn--secondary btn--sm"
                      disabled={busyKey !== null}
                      onclick={() => removeRelation('mute', relation.target_id)}
                    >
                      {busyKey === `remove:mute:${relation.target_id}` ? 'unmuting…' : 'unmute'}
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      </div>
    </section>

    <section class="page-section">
      <section class="surface-panel relation-privacy">
        <div class="surface-panel__head">
          <h2>privacy &amp; controls</h2>
          <Icon name="lock" />
        </div>
        <p class="field__hint">
          Your friend, block and mute lists are only visible to you and are checked server-side for
          every action. Blocks prevent direct messages and friend requests; mutes only hide that
          player's channel messages. Private rooms and restricted profiles stay hidden regardless of
          these lists. Per-user profile privacy preferences and notification preferences are not
          configurable yet in this release.
        </p>
      </section>
    </section>
  {/if}
</main>

<style>
  .page-notice {
    margin-bottom: 10px;
  }

  .friend-search {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .friend-search__form {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .friend-search__form input {
    flex: 1;
    min-width: 0;
  }

  .relation-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
    align-items: start;
  }

  .relation-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .relation-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    padding: 7px 8px;
    border-radius: var(--radius-md);
    background: var(--b3);
  }

  .relation-row :global(.player-id) {
    min-width: 0;
    flex: 1 1 130px;
  }

  .relation-row__fallback {
    flex: 1 1 130px;
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 12px;
    font-weight: 700;
  }

  .relation-row__actions {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
  }

  .relation-privacy :global(.icon) {
    width: 14px;
    height: 14px;
    color: var(--l2);
  }

  @media (max-width: 960px) {
    .relation-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
