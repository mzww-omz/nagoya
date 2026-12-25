import type { NotificationItem } from './api';

/** Human-readable label derived from the server-defined notification kind. */
export function notificationLabel(item: NotificationItem): string {
  return item.name.replaceAll('_', ' ');
}

/** Safe internal link derived from the notification's associated resource. */
export function notificationLink(item: NotificationItem): string {
  const id = item.object_id;
  switch (item.object_type) {
    case 'user':
      if (id && /^\d+$/.test(id)) return `/users/${id}`;
      break;
    case 'room':
      if (id && /^\d+$/.test(id)) return `/multiplayer/${id}`;
      break;
    case 'news':
    case 'news_post':
      if (id && /^\d+$/.test(id)) return `/news/${id}`;
      break;
    case 'report':
      return '/mod';
    case 'score':
      if (id && /^\d+$/.test(id)) return '/rankings';
      break;
    default:
      break;
  }
  if (item.source_user_id) return `/users/${item.source_user_id}`;
  return '/notifications';
}

export function notificationDetail(item: NotificationItem): string {
  for (const key of ['message', 'text', 'reason', 'title']) {
    const value = item.details?.[key];
    if (typeof value === 'string' && value.trim()) {
      return value.length > 160 ? `${value.slice(0, 159)}…` : value;
    }
  }
  return '';
}
