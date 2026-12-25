<script lang="ts">
  import type { NotificationItem } from '$lib/api';
  import { formatRelative } from '$lib/format';
  import { notificationDetail, notificationLabel, notificationLink } from '$lib/notifications';

  let {
    item,
    onread
  }: { item: NotificationItem; onread?: (item: NotificationItem) => void } = $props();
</script>

<a
  class="notification-row {item.is_read ? 'is-read' : 'is-unread'}"
  href={notificationLink(item)}
  onclick={() => {
    if (!item.is_read) onread?.(item);
  }}
>
  <span class="notification-row__dot" aria-hidden="true"></span>
  <span class="notification-row__body">
    <span class="notification-row__top">
      <span class="notification-row__label">{notificationLabel(item)}</span>
      <time datetime={item.created_at}>{formatRelative(item.created_at)}</time>
    </span>
    {#if notificationDetail(item)}
      <span class="notification-row__detail">{notificationDetail(item)}</span>
    {/if}
  </span>
</a>

<style>
  .notification-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-md);
    color: inherit;
    text-decoration: none;
    transition: background 120ms ease;
  }

  .notification-row:hover {
    background: var(--b2);
  }

  .notification-row__dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin-top: 5px;
    border-radius: 50%;
    background: var(--h1);
    box-shadow: 0 0 0 2px hsl(var(--hue) 50% 60% / 0.2);
  }

  .notification-row.is-read .notification-row__dot {
    background: transparent;
    box-shadow: none;
  }

  .notification-row.is-read .notification-row__label {
    color: var(--l1);
    font-weight: 600;
  }

  .notification-row__body {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }

  .notification-row__top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .notification-row__label {
    color: var(--c1);
    font-family: var(--font-display);
    font-size: 12.5px;
    font-weight: 700;
    text-transform: capitalize;
    overflow-wrap: anywhere;
  }

  .notification-row__top time {
    flex: none;
    color: var(--l3);
    font-family: var(--font);
    font-size: 10.5px;
    font-weight: 600;
  }

  .notification-row__detail {
    color: var(--l2);
    font-family: var(--font);
    font-size: 11.5px;
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
</style>
