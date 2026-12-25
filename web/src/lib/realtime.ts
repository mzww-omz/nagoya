/**
 * Shared browser realtime connection manager (v0.11.0).
 *
 * Maintains a single WebSocket to the Nagoya-extension endpoint
 * `GET /api/v2/realtime/ws` (same origin; the HttpOnly session cookie
 * authenticates the upgrade — no credentials in URLs). Components
 * subscribe to domain events through `onRealtimeEvent`; the manager
 * owns reconnection with exponential backoff and jitter, and emits a
 * synthetic `reconnected` event after every successful reconnect so
 * subscribers re-fetch authoritative state over REST.
 *
 * The socket is a hint channel, never the source of truth: the REST
 * API remains authoritative, and every surface keeps its bounded
 * polling/REST refresh as a fallback when the transport is
 * unavailable (status !== 'connected').
 *
 * Close code 4001 (session revoked/expired) stops reconnection and
 * refreshes the session state; 1001 (server shutdown) reconnects
 * with backoff.
 */

import { readable } from 'svelte/store';
import { refreshSession, session } from './auth';

export interface RealtimeEvent {
  event: string;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  data: any;
}

export type RealtimeStatus = 'connected' | 'connecting' | 'disconnected';

type Handler = (event: RealtimeEvent) => void;

const BASE_DELAY_MS = 1000;
const MAX_DELAY_MS = 30_000;
/** Close code sent by the server when the session ended (realtime.rs). */
const CLOSE_SESSION_ENDED = 4001;

const handlers = new Set<Handler>();
let socket: WebSocket | null = null;
let attempt = 0;
let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
let started = false;
let wantConnection = false;
let everConnected = false;

let currentStatus: RealtimeStatus = 'disconnected';
const statusListeners = new Set<(value: RealtimeStatus) => void>();

/** Reactive realtime transport status. */
export const realtimeStatus = readable<RealtimeStatus>('disconnected', (set) => {
  statusListeners.add(set);
  set(currentStatus);
  return () => {
    statusListeners.delete(set);
  };
});

function setStatus(status: RealtimeStatus) {
  currentStatus = status;
  for (const listener of statusListeners) listener(status);
}

function emit(event: RealtimeEvent) {
  for (const handler of handlers) {
    try {
      handler(event);
    } catch (err) {
      console.warn('realtime handler failed', err);
    }
  }
}

function socketUrl(): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${protocol}//${location.host}/api/v2/realtime/ws`;
}

function clearReconnectTimer() {
  if (reconnectTimer !== undefined) {
    clearTimeout(reconnectTimer);
    reconnectTimer = undefined;
  }
}

function scheduleReconnect() {
  if (!started || !wantConnection) return;
  clearReconnectTimer();
  // Exponential backoff with ±50% jitter: 1s, 2s, 4s … capped at 30s.
  const base = Math.min(MAX_DELAY_MS, BASE_DELAY_MS * 2 ** attempt);
  const delay = base * (0.5 + Math.random());
  attempt += 1;
  setStatus('connecting');
  reconnectTimer = setTimeout(() => {
    reconnectTimer = undefined;
    connect();
  }, delay);
}

function connect() {
  if (!started || !wantConnection) return;
  if (
    socket &&
    (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)
  ) {
    return;
  }
  setStatus('connecting');
  let next: WebSocket;
  try {
    next = new WebSocket(socketUrl());
  } catch {
    scheduleReconnect();
    return;
  }
  socket = next;

  next.onopen = () => {
    if (socket !== next) return;
    attempt = 0;
    setStatus('connected');
    if (everConnected) {
      // Authoritative REST reconciliation after a reconnect.
      emit({ event: 'reconnected', data: {} });
    }
    everConnected = true;
  };

  next.onmessage = (message) => {
    if (socket !== next || typeof message.data !== 'string') return;
    try {
      const parsed = JSON.parse(message.data) as RealtimeEvent;
      if (typeof parsed?.event === 'string') emit(parsed);
    } catch {
      // Malformed frame: ignore (the REST API remains authoritative).
    }
  };

  next.onclose = (close) => {
    if (socket !== next) return;
    socket = null;
    setStatus('disconnected');
    if (!wantConnection) return;
    if (close.code === CLOSE_SESSION_ENDED) {
      // The session was revoked or expired server-side: stop
      // reconnecting and let the session store reflect reality.
      wantConnection = false;
      void refreshSession();
      return;
    }
    scheduleReconnect();
  };

  next.onerror = () => {
    // onclose follows and owns the reconnect decision.
  };
}

function closeSocket() {
  clearReconnectTimer();
  const current = socket;
  socket = null;
  if (current && current.readyState <= WebSocket.OPEN) {
    current.close();
  }
  setStatus('disconnected');
}

/**
 * Start the shared connection manager (call once from the root
 * layout). Connects while a web session exists; disconnects on
 * logout. Safe to call multiple times.
 */
export function startRealtime(): void {
  if (started) return;
  started = true;
  session.subscribe(($session) => {
    if (!started) return;
    const authenticated = $session.user !== null;
    if (authenticated === wantConnection && (socket || !authenticated)) return;
    wantConnection = authenticated;
    if (authenticated) {
      everConnected = false;
      attempt = 0;
      connect();
    } else {
      closeSocket();
      everConnected = false;
      attempt = 0;
    }
  });
  // Reconnect immediately when the browser regains network.
  if (typeof window !== 'undefined') {
    window.addEventListener('online', () => {
      if (started && wantConnection && !socket) {
        attempt = 0;
        connect();
      }
    });
  }
}

/** Stop the manager and close the socket (logout / teardown). */
export function stopRealtime(): void {
  started = false;
  wantConnection = false;
  closeSocket();
  handlers.clear();
}

/**
 * Subscribe to realtime events. Returns an unsubscribe function.
 * Events are hints: subscribers must deduplicate by entity ID and
 * reconcile over REST after `reconnected`.
 */
export function onRealtimeEvent(handler: Handler): () => void {
  handlers.add(handler);
  return () => handlers.delete(handler);
}
