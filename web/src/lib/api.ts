/**
 * Typed client for the Nagoya server API (v0.9.0).
 *
 * The web platform talks to the Rust backend exclusively through this
 * module — no mock data, no duplicated business logic. In production
 * the static build is served from the same origin as the API; in dev
 * the Vite server proxies /api and /oauth to the backend
 * (NAGOYA_API_TARGET). VITE_NAGOYA_API_BASE overrides the base URL.
 *
 * Authentication (v0.9.0): HttpOnly session cookies
 * (`credentials: 'include'`). State-changing requests echo the CSRF
 * double-submit token from the `nagoya_csrf` cookie in the
 * `X-CSRF-Token` header. No tokens in localStorage.
 *
 * Response types mirror the field subsets the server actually emits
 * (unset fields are omitted server-side, never fabricated); optional
 * fields are marked optional here.
 */

import { getCsrfToken } from './auth';

const BASE: string = (import.meta.env.VITE_NAGOYA_API_BASE as string | undefined) ?? '';

/** Error raised for non-2xx API responses. */
export class ApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

/** HTTP methods that mutate state and therefore need the CSRF header. */
const CSRF_METHODS = new Set(['POST', 'PUT', 'PATCH', 'DELETE']);

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers);
  const method = (init.method ?? 'GET').toUpperCase();
  if (CSRF_METHODS.has(method)) {
    const csrf = getCsrfToken();
    if (csrf) headers.set('X-CSRF-Token', csrf);
  }
  if (init.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  const response = await fetch(`${BASE}${path}`, {
    ...init,
    headers,
    credentials: 'include'
  });
  if (!response.ok) {
    let message = `request failed with status ${response.status}`;
    try {
      const body = (await response.json()) as { error?: string; message?: string };
      message = body.error ?? body.message ?? message;
    } catch {
      // Non-JSON error body (plain-text probes); keep the status text.
    }
    throw new ApiError(response.status, message);
  }
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

function query(params: Record<string, string | number | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined) search.set(key, String(value));
  }
  const encoded = search.toString();
  return encoded ? `?${encoded}` : '';
}

// --- Response types (server-emitted subsets) -------------------------

export interface StatusResponse {
  version: string;
  online_users: number;
  uptime_seconds: number;
  time: string;
  storage?: string;
}

export interface NewsPost {
  id: number;
  author: string;
  slug: string;
  title: string;
  preview: string;
  published_at: string;
  updated_at: string;
  content_markdown?: string;
}

export interface NewsListing {
  news_posts: NewsPost[];
  news_sidebar: {
    current_year: number;
    news_posts: NewsPost[];
    years: number[];
  };
  cursor: { published_at: number; id: number } | null;
  search?: { limit: number; sort: string };
}

export interface CountryInfo {
  code: string;
  name: string;
}

export interface UserCompact {
  id: number;
  username: string;
  join_date?: string;
  is_online?: boolean;
  is_supporter?: boolean;
  country?: CountryInfo | null;
}

export interface UserStatistics {
  global_rank: number | null;
  pp: number;
  ranked_score: number;
  hit_accuracy: number;
  accuracy: number;
  play_count: number;
  total_score: number;
  is_ranked: boolean;
}

export interface UserProfile extends UserCompact {
  statistics?: UserStatistics;
  statistics_rulesets?: Record<string, UserStatistics>;
  profile_order?: string[];
  scores_best_count?: number;
  scores_first_count?: number;
  scores_recent_count?: number;
  scores_pinned_count?: number;
}

export interface RankingEntry extends UserStatistics {
  user?: UserCompact;
}

export interface RankingsResponse {
  ranking: RankingEntry[];
  total: number;
  cursor: { page: number } | null;
}

export interface Score {
  id: number;
  user_id: number;
  beatmap_id: number;
  ruleset_id: number;
  accuracy: number;
  max_combo: number;
  total_score: number;
  pp?: number;
  rank: string;
  passed: boolean;
  ranked: boolean;
  has_replay: boolean;
  started_at: string;
  mods?: { acronym: string }[];
  user?: UserCompact;
  beatmap?: Beatmap;
  beatmapset?: Beatmapset;
}

export interface Beatmap {
  id: number;
  beatmapset_id: number;
  mode: string;
  status: string;
  version: string;
  difficulty_rating: number;
  drain?: number;
  cs?: number;
  accuracy?: number;
  ar?: number;
  bpm?: number;
  hit_length?: number;
  total_length?: number;
}

export interface Beatmapset {
  id: number;
  title: string;
  artist: string;
  creator: string;
  status: string;
  bpm: number;
  source?: string;
  tags?: string;
  favourite_count?: number;
  has_favourited?: boolean;
  play_count?: number;
  beatmaps?: Beatmap[];
}

export interface BeatmapsetSearchResponse {
  beatmapsets: Beatmapset[];
  total: number;
  cursor: { offset?: number } | null;
}

export interface RegisterResponse {
  id: number;
  username: string;
}

// --- Web session types (v0.9.0) ---------------------------------------

export interface WebLoginResponse {
  id: number;
  username: string;
  csrf_token: string;
  expires_at: number;
}

export interface WebMeResponse {
  id: number;
  username: string;
  credential_kind: string;
  restricted: boolean;
  is_moderator: boolean;
  is_admin: boolean;
  is_online: boolean;
  country_code: string | null;
  created_at: number;
}

export interface SessionEntry {
  id: number;
  client: string;
  state: string;
  created_at: number;
  last_seen_at: number;
  expires_at: number;
  current: boolean;
}

export interface SessionListResponse {
  sessions: SessionEntry[];
}

// --- Moderation types (v0.9.0) ------------------------------------------

export interface ModReport {
  id: number;
  reporter_id: number;
  target_id: number;
  reason: string;
  message_id: number | null;
  status: 'open' | 'resolved' | 'dismissed';
  created_at: number;
  resolved_at: number | null;
  resolved_by: number | null;
  resolution: string | null;
}

export interface ModAction {
  id: number;
  moderator_id: number;
  target_id: number;
  kind: string;
  reason: string;
  channel_id: number | null;
  created_at: number;
  expires_at: number | null;
}

export interface ModOverview {
  open_reports: number;
  total_reports: number;
  recent_moderation_actions: number;
  online_users: number;
}

export type RulesetMode = 'osu' | 'taiko' | 'fruits' | 'mania';
export type RankingType = 'performance' | 'score';
export type ScoreListingType = 'best' | 'recent' | 'firsts' | 'pinned';

// --- Endpoint functions ----------------------------------------------

export const api = {
  /** Public server status (v0.8.0). */
  status: () => request<StatusResponse>('/api/v2/status'),

  /** News listing (limit defaults server-side to 12, max 21). */
  news: (limit = 12, year?: number) =>
    request<NewsListing>(`/api/v2/news${query({ limit, year })}`),

  /** Single news post with its markdown body. */
  newsPost: (id: number) => request<NewsPost>(`/api/v2/news/${id}`),

  /** Global rankings (performance or score) for a ruleset. */
  rankings: (mode: RulesetMode, type: RankingType, page = 1, country?: string) =>
    request<RankingsResponse>(
      `/api/v2/rankings/${mode}/${type}${query({ page, country })}`
    ),

  /** Public user profile by ID or username. */
  user: (lookup: string, mode?: RulesetMode) =>
    request<UserProfile>(`/api/v2/users/${encodeURIComponent(lookup)}${mode ? `/${mode}` : ''}`),

  /** Per-user score listing (best/recent/firsts/pinned). */
  userScores: (lookup: string, type: ScoreListingType, offset = 0, limit = 20, mode?: RulesetMode) =>
    request<Score[]>(
      `/api/v2/users/${encodeURIComponent(lookup)}/scores/${type}${query({ offset, limit, mode })}`
    ),

  /** Beatmapset search (provider-backed; 404 when unconfigured). */
  searchBeatmapsets: (q: string, offset = 0) =>
    request<BeatmapsetSearchResponse>(
      `/api/v2/beatmapsets/search${query({ q, 'cursor[offset]': offset || undefined })}`
    ),

  /** Beatmapset details. */
  beatmapset: (id: number) => request<Beatmapset>(`/api/v2/beatmapsets/${id}`),

  /** Self-service registration (v0.8.0, Nagoya-defined contract). */
  register: (username: string, password: string) =>
    request<RegisterResponse>('/api/v2/users', {
      method: 'POST',
      body: JSON.stringify({ username, password })
    }),

  // --- Web session (v0.9.0: HttpOnly cookie auth) -----------------------

  /** Web login — sets HttpOnly session + CSRF cookies. */
  webLogin: (username: string, password: string) =>
    request<WebLoginResponse>('/api/v2/auth/login', {
      method: 'POST',
      body: JSON.stringify({ username, password })
    }),

  /** Web logout — revokes the current session, clears cookies. */
  webLogout: () =>
    request<{ logged_out: boolean }>('/api/v2/auth/logout', { method: 'POST' }),

  /** Logout all — revokes every session of the current user. */
  webLogoutAll: () =>
    request<{ revoked: number }>('/api/v2/auth/logout-all', { method: 'POST' }),

  /** Current web identity (cookie or bearer). */
  webMe: () => request<WebMeResponse>('/api/v2/auth/me'),

  /** List the current user's sessions. */
  webSessions: () => request<SessionListResponse>('/api/v2/auth/sessions'),

  /** Revoke one of the current user's sessions. */
  webRevokeSession: (id: number) =>
    request<{ revoked: boolean }>(`/api/v2/auth/sessions/${id}`, { method: 'DELETE' }),

  /** Change the current user's password (revokes other sessions). */
  webChangePassword: (currentPassword: string, newPassword: string) =>
    request<{ changed: boolean }>('/api/v2/auth/password', {
      method: 'POST',
      body: JSON.stringify({
        current_password: currentPassword,
        new_password: newPassword
      })
    }),

  /** Set or clear the current user's country code (ISO 3166-1 alpha-2). */
  webSetCountry: (countryCode: string | null) =>
    request<{ country_code: string | null }>('/api/v2/auth/country', {
      method: 'PUT',
      body: JSON.stringify({ country_code: countryCode })
    }),

  // --- Moderation (v0.9.0, moderator-gated) ------------------------------

  /** List reports (moderator only). */
  modReports: (status?: string, limit = 50) =>
    request<{ reports: ModReport[] }>(`/api/v2/mod/reports${query({ status, limit })}`),

  /** Report details (moderator only). */
  modReport: (id: number) => request<ModReport>(`/api/v2/mod/reports/${id}`),

  /** Resolve or dismiss a report (moderator only). */
  modResolveReport: (id: number, status: 'resolved' | 'dismissed', note: string) =>
    request<ModReport>(`/api/v2/mod/reports/${id}/resolve`, {
      method: 'POST',
      body: JSON.stringify({ status, note })
    }),

  /** Restrict a user (moderator only). */
  modRestrict: (userId: number, reason: string) =>
    request<ModAction>(`/api/v2/mod/users/${userId}/restrict`, {
      method: 'POST',
      body: JSON.stringify({ reason })
    }),

  /** Unrestrict a user (moderator only). */
  modUnrestrict: (userId: number, reason: string) =>
    request<ModAction>(`/api/v2/mod/users/${userId}/unrestrict`, {
      method: 'POST',
      body: JSON.stringify({ reason })
    }),

  /** Silence a user (moderator only). */
  modSilence: (userId: number, durationSecs: number, reason: string) =>
    request<ModAction>(`/api/v2/mod/users/${userId}/silence`, {
      method: 'POST',
      body: JSON.stringify({ duration_secs: durationSecs, reason })
    }),

  /** Unsilence a user (moderator only). */
  modUnsilence: (userId: number, reason: string) =>
    request<ModAction>(`/api/v2/mod/users/${userId}/unsilence`, {
      method: 'POST',
      body: JSON.stringify({ reason })
    }),

  /** Revoke all sessions of a user (moderator only). */
  modRevokeSessions: (userId: number, reason: string) =>
    request<{ revoked_sessions: number }>(`/api/v2/mod/users/${userId}/sessions/revoke`, {
      method: 'POST',
      body: JSON.stringify({ reason })
    }),

  /** Grant or revoke moderator (administrator only, v0.9.1). */
  modSetModerator: (userId: number, grant: boolean, reason: string) =>
    request<ModAction>(`/api/v2/mod/users/${userId}/moderator`, {
      method: 'POST',
      body: JSON.stringify({ grant, reason })
    }),

  /** Moderation audit log (moderator only). */
  modActions: (target?: number, limit = 50) =>
    request<{ actions: ModAction[] }>(`/api/v2/mod/actions${query({ target, limit })}`),

  /** Moderation overview statistics (moderator only). */
  modOverview: () => request<ModOverview>('/api/v2/mod/overview')
};
