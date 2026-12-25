<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Room } from '$lib/api';
  import { session } from '$lib/auth';
  import { onRealtimeEvent, type RealtimeEvent } from '$lib/realtime';
  import Icon from '$lib/components/Icon.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import RoomCard from '$lib/components/RoomCard.svelte';
  import SectionTabs from '$lib/components/SectionTabs.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';
  import { formatNumber } from '$lib/format';

  const TYPE_TABS = [
    { id: 'playlists', label: 'playlists', icon: 'list' },
    { id: 'realtime', label: 'realtime', icon: 'bolt' }
  ];
  const STATUS_OPTIONS = [
    { id: '', label: 'any status' },
    { id: 'idle', label: 'idle' },
    { id: 'playing', label: 'playing' }
  ];
  const MODE_OPTIONS = [
    { id: 'active', label: 'active rooms' },
    { id: 'participated', label: 'participated' },
    { id: 'owned', label: 'hosted by me' }
  ];

  let type = $state<'playlists' | 'realtime'>('playlists');
  let status = $state('');
  let mode = $state<'active' | 'participated' | 'owned'>('active');
  let rooms = $state<Room[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let requestId = 0;

  async function load() {
    const id = ++requestId;
    loading = true;
    error = null;
    try {
      const response = await api.rooms({
        mode,
        status: (status || undefined) as 'idle' | 'playing' | undefined,
        type_group: type,
        limit: 100
      });
      if (id !== requestId) return;
      rooms = response;
    } catch (err) {
      if (id !== requestId) return;
      rooms = [];
      error = err instanceof Error ? err.message : 'failed to load rooms';
    } finally {
      if (id === requestId) loading = false;
    }
  }

  function changeType(next: string) {
    if (next === type) return;
    type = next as 'playlists' | 'realtime';
    void load();
  }

  function changeStatus(event: Event) {
    status = (event.currentTarget as HTMLSelectElement).value;
    void load();
  }

  function changeMode(event: Event) {
    mode = (event.currentTarget as HTMLSelectElement).value as 'active' | 'participated' | 'owned';
    void load();
  }

  $effect(() => {
    const signedIn = $session.loaded && $session.user;
    if (!signedIn && mode !== 'active') mode = 'active';
  });

  onMount(() => {
    void load();
    // v0.11.0: realtime room hints refresh the list (debounced);
    // the manual refresh button remains available.
    let reloadTimer: ReturnType<typeof setTimeout> | undefined;
    const unsubscribe = onRealtimeEvent((event: RealtimeEvent) => {
      if (event.event !== 'reconnected' && !event.event.startsWith('room.')) return;
      if (reloadTimer !== undefined) clearTimeout(reloadTimer);
      reloadTimer = setTimeout(() => {
        reloadTimer = undefined;
        void load();
      }, 600);
    });
    return () => {
      unsubscribe();
      if (reloadTimer !== undefined) clearTimeout(reloadTimer);
    };
  });
</script>

<svelte:head>
  <title>Multiplayer — Nagoya</title>
</svelte:head>

<PageHeader title="community" icon="community">
  {#snippet actions()}
    <button type="button" class="btn btn--secondary btn--sm" onclick={() => load()}>
      <Icon name="rotate" /> refresh
    </button>
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  <section class="page-section">
    <div class="page-section__head">
      <div class="section-head">
        <h2>multiplayer rooms</h2>
        <p>Open rooms created from osu!lazer appear here while they are active.</p>
      </div>
      {#if !loading && !error}
        <span class="surface-panel__meta">{formatNumber(rooms.length)} {rooms.length === 1 ? 'room' : 'rooms'}</span>
      {/if}
    </div>

    <div class="toolbar room-toolbar">
      <div class="toolbar__group">
        <span class="toolbar__label">room type</span>
        <SectionTabs tabs={TYPE_TABS} active={type} onchange={changeType} label="Room type" variant="pills" />
      </div>
      <div class="toolbar__divider" aria-hidden="true"></div>
      <div class="toolbar__group">
        <label class="toolbar__label" for="room-status">status</label>
        <select id="room-status" value={status} onchange={changeStatus}>
          {#each STATUS_OPTIONS as option (option.id)}
            <option value={option.id}>{option.label}</option>
          {/each}
        </select>
      </div>
      <div class="toolbar__group">
        <label class="toolbar__label" for="room-mode">discovery</label>
        <select id="room-mode" value={mode} onchange={changeMode}>
          {#each MODE_OPTIONS as option (option.id)}
            <option value={option.id} disabled={option.id !== 'active' && !$session.user}>{option.label}</option>
          {/each}
        </select>
      </div>
    </div>
  </section>

  <section class="page-section" aria-live="polite">
    {#if loading && rooms.length === 0}
      <StatePanel kind="loading" title="Loading rooms…" description="Discovering active multiplayer rooms." />
    {:else if error}
      <StatePanel
        kind="error"
        title="Rooms could not be loaded"
        description={error}
        actionLabel="Try again"
        onaction={() => load()}
      />
    {:else if loading}
      <StatePanel kind="loading" title="Updating rooms…" />
    {:else if rooms.length === 0}
      <StatePanel
        kind="empty"
        icon="community"
        title={mode === 'active' ? 'No active rooms match these filters' : 'No rooms found'}
        description={mode === 'active'
          ? 'Rooms are ephemeral and disappear when closed. Open a room from osu!lazer or adjust the filters.'
          : 'Sign in and participate in or host a room to see it here.'}
      />
    {:else}
      <div class="room-list">
        {#each rooms as room (room.id)}
          <RoomCard {room} />
        {/each}
      </div>
    {/if}
  </section>
</main>

<style>
  .room-toolbar {
    align-items: flex-end;
  }

  @media (max-width: 760px) {
    .room-toolbar .toolbar__divider {
      display: none;
    }

    .room-toolbar .toolbar__group {
      flex: 1 1 100%;
    }
  }
</style>
