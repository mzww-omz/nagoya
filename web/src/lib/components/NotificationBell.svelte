<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, type NotificationItem, type NotificationsBundle } from '$lib/api';
  import { session } from '$lib/auth';
  import { onRealtimeEvent, realtimeStatus, type RealtimeEvent } from '$lib/realtime';
  import Icon from './Icon.svelte';
  import NotificationRow from './NotificationRow.svelte';

  let root: HTMLDivElement | undefined = $state();
  let open = $state(false);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let bundle = $state<NotificationsBundle | null>(null);
  let requestId = 0;
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let loadedFor = $state<number | null>(null);

  const userId = $derived($session.user?.id ?? null);
  const unread = $derived(bundle?.unread_count ?? 0);

  async function load(showLoading = false) {
    if (!userId) {
      bundle = null;
      loadedFor = null;
      return;
    }
    const id = ++requestId;
    if (showLoading && !bundle) loading = true;
    error = null;
    try {
      const response = await api.notifications();
      if (id !== requestId) return;
      bundle = response;
      loadedFor = userId;
    } catch (err) {
      if (id !== requestId) return;
      if (err instanceof ApiError && err.status === 401) {
        bundle = null;
      } else {
        error = err instanceof Error ? err.message : 'notifications unavailable';
      }
    } finally {
      if (id === requestId) loading = false;
    }
  }

  async function markOne(item: NotificationsBundle['notifications'][number]) {
    if (!bundle || item.is_read) return;
    try {
      await api.markNotificationsRead([item.id]);
      if (!bundle) return;
      bundle = {
        ...bundle,
        unread_count: Math.max(0, bundle.unread_count - 1),
        notifications: bundle.notifications.map((entry) =>
          entry.id === item.id ? { ...entry, is_read: true } : entry
        )
      };
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to mark notification read';
    }
  }

  async function markAll() {
    if (!bundle || bundle.unread_count === 0) return;
    try {
      await api.markNotificationsRead();
      bundle = {
        ...bundle,
        unread_count: 0,
        notifications: bundle.notifications.map((entry) => ({ ...entry, is_read: true }))
      };
    } catch (err) {
      error = err instanceof Error ? err.message : 'failed to mark notifications read';
    }
  }

  /**
   * Apply a realtime hint to the loaded bundle (v0.11.0). Events are
   * deduplicated by notification ID; the REST bundle remains
   * authoritative and `reconnected` triggers a full reconciliation.
   */
  function applyRealtime(event: RealtimeEvent) {
    const id = userId;
    if (!id) return;
    if (event.event === 'reconnected') {
      void load(false);
      return;
    }
    if (loadedFor !== id || !bundle) return;
    switch (event.event) {
      case 'snapshot': {
        const count = event.data?.unread_count;
        if (typeof count === 'number') {
          bundle = { ...bundle, unread_count: count };
        }
        break;
      }
      case 'notification.new': {
        const data = event.data;
        if (typeof data?.id !== 'number') break;
        if (bundle.notifications.some((entry) => entry.id === data.id)) break;
        const item: NotificationItem = {
          id: data.id,
          name: String(data.name ?? ''),
          created_at: String(data.created_at ?? ''),
          object_type: data.object_type ?? undefined,
          object_id: data.object_id != null ? String(data.object_id) : undefined,
          source_user_id: typeof data.source_user_id === 'number' ? data.source_user_id : undefined,
          is_read: false,
          details: data.details ?? {}
        };
        bundle = {
          ...bundle,
          notifications: [item, ...bundle.notifications].slice(0, 100),
          unread_count: bundle.unread_count + 1
        };
        break;
      }
      case 'notifications.count': {
        const count = event.data?.unread_count;
        if (typeof count === 'number') {
          bundle = { ...bundle, unread_count: count };
        }
        break;
      }
      case 'notifications.read': {
        const ids: number[] = Array.isArray(event.data?.ids) ? event.data.ids : [];
        const count = event.data?.unread_count;
        bundle = {
          ...bundle,
          unread_count: typeof count === 'number' ? count : bundle.unread_count,
          notifications: bundle.notifications.map((entry) =>
            ids.length === 0 || ids.includes(entry.id) ? { ...entry, is_read: true } : entry
          )
        };
        break;
      }
      default:
        break;
    }
  }

  $effect(() => {
    const id = userId;
    if (id !== loadedFor) {
      bundle = null;
      error = null;
      if (id) void load(false);
      else loadedFor = null;
    }
    return () => {};
  });

  $effect(() => {
    if (!open && !$session.loaded) return;
    const handlePointer = (event: PointerEvent) => {
      if (root && !root.contains(event.target as Node)) open = false;
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') open = false;
    };
    document.addEventListener('pointerdown', handlePointer);
    document.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('pointerdown', handlePointer);
      document.removeEventListener('keydown', handleKey);
    };
  });

  onMount(() => {
    // v0.11.0: realtime hints; the 30s poll below remains the
    // fallback while the transport is unavailable.
    const unsubscribe = onRealtimeEvent(applyRealtime);
    pollTimer = setInterval(() => {
      if (userId && !loading && $realtimeStatus !== 'connected') void load(false);
    }, 30_000);
    const onFocus = () => {
      if (userId) void load(false);
    };
    window.addEventListener('focus', onFocus);
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible' && userId) void load(false);
    });
    return () => {
      unsubscribe();
      if (pollTimer) clearInterval(pollTimer);
      window.removeEventListener('focus', onFocus);
    };
  });
</script>

<div class="nav-bell" bind:this={root}>
  <button
    type="button"
    class="nav-icon-btn nav-bell__trigger"
    aria-label={unread > 0 ? `Notifications, ${unread} unread` : 'Notifications'}
    aria-expanded={open}
    aria-controls="notification-panel"
    data-notification-toggle
    onclick={() => {
      open = !open;
      if (open) void load(true);
    }}
  >
    <Icon name="bell" />
    {#if unread > 0}
      <span class="nav-bell__badge" aria-hidden="true">{unread > 99 ? '99+' : unread}</span>
    {/if}
  </button>
  {#if open}
    <div class="notification-panel" id="notification-panel">
      <div class="notification-panel__head">
        <span class="notification-panel__title">notifications</span>
        {#if $session.user && unread > 0}
          <button type="button" class="btn btn--ghost btn--sm" onclick={markAll}>
            mark all read
          </button>
        {/if}
      </div>
      {#if !$session.loaded}
        <p class="notification-panel__empty">checking session…</p>
      {:else if !$session.user}
        <div class="notification-panel__empty">
          <p>Log in to see your notifications.</p>
          <a class="btn btn--secondary btn--sm" href="/login?next=/notifications">log in</a>
        </div>
      {:else if loading && !bundle}
        <p class="notification-panel__empty">loading notifications…</p>
      {:else if error}
        <div class="notification-panel__empty">
          <p>{error}</p>
          <button type="button" class="btn btn--secondary btn--sm" onclick={() => load(true)}>try again</button>
        </div>
      {:else if !bundle || bundle.notifications.length === 0}
        <p class="notification-panel__empty">You're all caught up. New activity will appear here.</p>
      {:else}
        <div class="notification-panel__list">
          {#each bundle.notifications.slice(0, 8) as item (item.id)}
            <NotificationRow {item} onread={() => markOne(item)} />
          {/each}
        </div>
        <div class="notification-panel__foot">
          <a href="/notifications" onclick={() => (open = false)}>view all notifications →</a>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .nav-bell {
    position: relative;
    display: inline-flex;
  }

  .nav-bell__trigger {
    position: relative;
  }

  .nav-bell__badge {
    position: absolute;
    top: -1px;
    right: -1px;
    min-width: 15px;
    height: 15px;
    padding: 0 3px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--radius-pill);
    background: var(--h1);
    color: var(--d6);
    font-family: var(--font-display);
    font-size: 8.5px;
    font-weight: 700;
    line-height: 1;
    box-shadow: 0 0 0 2px var(--d4);
  }

  .notification-panel {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    z-index: var(--z-dropdown);
    width: min(360px, calc(100vw - 28px));
    max-height: min(520px, calc(100vh - 100px));
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-lg);
    background: var(--b3);
    box-shadow: var(--shadow-menu);
    overflow: hidden;
  }

  .notification-panel__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 12px 6px;
    border-bottom: 1px solid hsl(var(--hue) 20% 60% / 0.14);
  }

  .notification-panel__title {
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }

  .notification-panel__list {
    overflow-y: auto;
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .notification-panel__empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 22px 18px;
    color: var(--l2);
    font-size: 12px;
    font-weight: 600;
    text-align: center;
    line-height: 1.5;
  }

  .notification-panel__foot {
    padding: 8px 12px 10px;
    border-top: 1px solid hsl(var(--hue) 20% 60% / 0.14);
    text-align: right;
  }

  .notification-panel__foot a {
    color: var(--h1-soft);
    font-family: var(--font-display);
    font-size: 11.5px;
    font-weight: 700;
  }

  @media (max-width: 520px) {
    .notification-panel {
      position: fixed;
      left: 10px;
      right: 10px;
      top: 56px;
      width: auto;
    }
  }
</style>
