/**
 * Session state for the web platform (v0.9.0).
 *
 * Authentication uses HttpOnly session cookies set by the backend
 * (`POST /api/v2/auth/login`) — the session token never touches
 * JavaScript-readable storage (no localStorage bearer tokens, which
 * were the v0.8.0 foundation limit). The CSRF double-submit token is
 * read from the JS-readable `nagoya_csrf` cookie and echoed in the
 * `X-CSRF-Token` header on state-changing requests.
 *
 * The reactive `session` store mirrors the authenticated user (or
 * `null`); it is refreshed from `GET /api/v2/auth/me` on load and
 * after login/logout.
 */

import { writable } from 'svelte/store';

/** The authenticated web user (subset of `GET /api/v2/auth/me`). */
export interface WebUser {
  id: number;
  username: string;
  credential_kind: string;
  restricted: boolean;
  is_moderator: boolean;
  is_admin: boolean;
  is_online: boolean;
  country_code: string | null;
  avatar_url?: string | null;
  profile_cover_url?: string | null;
  created_at: number;
}

/** Reactive session state: the current user, or `null` when anonymous. */
export const session = writable<{ user: WebUser | null; loaded: boolean }>({
  user: null,
  loaded: false
});

/** Read a cookie value by name (JS-readable cookies only). */
export function readCookie(name: string): string | null {
  if (typeof document === 'undefined') return null;
  for (const pair of document.cookie.split(';')) {
    const [k, ...rest] = pair.trim().split('=');
    if (k === name) return decodeURIComponent(rest.join('='));
  }
  return null;
}

/** The current CSRF token (from the JS-readable `nagoya_csrf` cookie). */
export function getCsrfToken(): string | null {
  return readCookie('nagoya_csrf');
}

/** Refresh the session state from the backend. */
export async function refreshSession(): Promise<WebUser | null> {
  try {
    const response = await fetch('/api/v2/auth/me', { credentials: 'include' });
    if (!response.ok) {
      session.set({ user: null, loaded: true });
      return null;
    }
    const user = (await response.json()) as WebUser;
    session.set({ user, loaded: true });
    return user;
  } catch {
    session.set({ user: null, loaded: true });
    return null;
  }
}

/** Clear the local session state (after logout). */
export function clearSession(): void {
  session.set({ user: null, loaded: true });
}
