/**
 * Session token storage for the web platform.
 *
 * The OAuth2 access token is kept in localStorage (SPA foundation;
 * httpOnly cookie sessions are a deliberate future hardening step
 * documented in web/README.md). The token never appears in URLs or
 * logs. A Svelte store mirrors the token so navigation reacts to
 * login/logout.
 */

import { writable } from 'svelte/store';

const STORAGE_KEY = 'nagoya.access_token';

let current: string | null = null;
if (typeof localStorage !== 'undefined') {
  current = localStorage.getItem(STORAGE_KEY);
}

/** Reactive session state: `{ token }`. */
export const session = writable<{ token: string | null }>({ token: current });

/** The current access token (synchronous read for the API client). */
export function getToken(): string | null {
  return current;
}

/** Store or clear the access token. */
export function setToken(token: string | null): void {
  current = token;
  if (typeof localStorage !== 'undefined') {
    if (token) {
      localStorage.setItem(STORAGE_KEY, token);
    } else {
      localStorage.removeItem(STORAGE_KEY);
    }
  }
  session.set({ token });
}
