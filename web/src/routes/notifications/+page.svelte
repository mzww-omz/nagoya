<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, type NotificationItem, type NotificationsBundle } from '$lib/api';
  import { session } from '$lib/auth';
  import { onRealtimeEvent, type RealtimeEvent } from '$lib/realtime';
  import Icon from '$lib/components/Icon.svelte';
  import NotificationRow from '$lib/components/NotificationRow.svelte';
  import PageHeader from '$lib/components/PageHeader.svelte';
  import StatePanel from '$lib/components/StatePanel.svelte';

  let bundle = $state<NotificationsBundle | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let authRequired = $state(false);
  let requestedFor = $state(-1);

  async function load() {
    loading = true;
    error = null;
    try {
      bundle = await api.notifications();
      authRequired = false;
    } catch (err) {
      if (err instanceof ApiError && err.status === 401) {
        authRequired = true;
      } else {
        error = err instanceof Error ? err.message : 'failed to load notifications';
      }
    } finally {
      loading = false;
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

  $effect(() => {
    if (!$session.loaded) return;
    const userId = $session.user?.id ?? null;
    if (userId === null) {
      loading = false;
      authRequired = true;
      bundle = null;
      requestedFor = -1;
      return;
    }
    if (requestedFor !== userId) {
      requestedFor = userId;
      void load();
    }
  });

  /**
   * Apply a realtime hint (v0.11.0). Deduplicated by notification ID;
   * `reconnected` re-fetches the authoritative REST bundle.
   */
  function applyRealtime(event: RealtimeEvent) {
    if (event.event === 'reconnected') {
      if (requestedFor >= 0) void load();
      return;
    }
    if (!bundle) return;
    switch (event.event) {
      case 'snapshot': {
        const count = event.data?.unread_count;
        if (typeof count === 'number') bundle = { ...bundle, unread_count: count };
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
        if (typeof count === 'number') bundle = { ...bundle, unread_count: count };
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

  onMount(() => onRealtimeEvent(applyRealtime));
</script>

<svelte:head>
  <title>Notifications — Nagoya</title>
</svelte:head>

<PageHeader title="notifications" icon="bell">
  {#snippet actions()}
    {#if $session.user && bundle && bundle.unread_count > 0}
      <button type="button" class="btn btn--secondary btn--sm" onclick={markAll}>
        <Icon name="check" /> mark all read
      </button>
    {/if}
  {/snippet}
</PageHeader>

<main class="page-content" id="main-content">
  <section class="page-section">
    {#if authRequired || ($session.loaded && !$session.user)}
      <StatePanel
        kind="auth"
        title="Log in to view notifications"
        description="Notifications are private to your account. Log in to see chat mentions, direct messages, room invites and moderation updates."
        actionLabel="Log in"
        href="/login?next=/notifications"
      />
    {:else if loading}
      <StatePanel kind="loading" title="Loading notifications…" />
    {:else if error}
      <StatePanel kind="error" title="Notifications could not be loaded" description={error} actionLabel="Try again" onaction={load} />
    {:else if !bundle || bundle.notifications.length === 0}
      <StatePanel
        kind="empty"
        icon="bell"
        title="No notifications"
        description="New community activity — mentions, direct messages and room invites — will appear here."
      />
    {:else}
      <div class="surface-panel">
        <div class="surface-panel__head">
          <h2>recent activity</h2>
          <span class="surface-panel__meta">{bundle.unread_count} unread</span>
        </div>
        <div class="notification-page__list">
          {#each bundle.notifications as item (item.id)}
            <NotificationRow {item} onread={() => markOne(item)} />
          {/each}
        </div>
      </div>
    {/if}
  </section>
</main>

<style>
  .notification-page__list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
