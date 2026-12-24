/**
 * Typed client for the Nagoya server API.
 *
 * The web platform talks to the Rust backend exclusively through this
 * module — no mock data, no duplicated business logic. In production
 * the static build is served from the same origin as the API; in dev
 * the Vite server proxies /api and /oauth to the backend
 * (NAGOYA_API_TARGET). VITE_NAGOYA_API_BASE overrides the base URL.
 *
 * Response types mirror the field subsets the server actually emits
 * (unset fields are omitted server-side, never fabricated); optional
 * fields are marked optional here.
 */

import { getToken } from './auth';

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

async function request<T>(path: string, init: RequestInit & { auth?: boolean } = {}): Promise<T> {
  const headers = new Headers(init.headers);
  if (init.auth) {
    const token = getToken();
    if (token) headers.set('Authorization', `Bearer ${token}`);
  }
  if (init.body && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  const response = await fetch(`${BASE}${path}`, { ...init, headers });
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

export interface UserCompact {
  id: number;
  username: string;
  join_date?: string;
  is_online?: boolean;
  is_supporter?: boolean;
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

export interface TokenResponse {
  access_token: string;
  token_type: string;
  expires_in: number;
  refresh_token?: string;
}

export interface RegisterResponse {
  id: number;
  username: string;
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
  rankings: (mode: RulesetMode, type: RankingType, page = 1) =>
    request<RankingsResponse>(`/api/v2/rankings/${mode}/${type}${query({ page })}`),

  /** Public user profile by ID or username. */
  user: (lookup: string, mode?: RulesetMode) =>
    request<UserProfile>(`/api/v2/users/${encodeURIComponent(lookup)}${mode ? `/${mode}` : ''}`),

  /** Per-user score listing (best/recent/firsts/pinned). */
  userScores: (lookup: string, type: ScoreListingType, offset = 0, limit = 20, mode?: RulesetMode) =>
    request<Score[]>(
      `/api/v2/users/${encodeURIComponent(lookup)}/scores/${type}${query({ offset, limit, mode })}`,
      { auth: true }
    ),

  /** Beatmapset search (provider-backed; 404 when unconfigured). */
  searchBeatmapsets: (q: string, offset = 0) =>
    request<BeatmapsetSearchResponse>(
      `/api/v2/beatmapsets/search${query({ q, 'cursor[offset]': offset || undefined })}`
    ),

  /** Beatmapset details. */
  beatmapset: (id: number) => request<Beatmapset>(`/api/v2/beatmapsets/${id}`),

  /** OAuth2 password grant (form-encoded per the client contract). */
  async login(username: string, password: string): Promise<TokenResponse> {
    const clientId = (import.meta.env.VITE_NAGOYA_OAUTH_CLIENT_ID as string | undefined) ?? '5';
    const clientSecret =
      (import.meta.env.VITE_NAGOYA_OAUTH_CLIENT_SECRET as string | undefined) ?? '';
    const body = new URLSearchParams({
      grant_type: 'password',
      client_id: clientId,
      client_secret: clientSecret,
      username,
      password,
      scope: '*'
    });
    const response = await fetch(`${BASE}/oauth/token`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: body.toString()
    });
    const json = (await response.json()) as TokenResponse & { error?: string; message?: string };
    if (!response.ok) {
      throw new ApiError(response.status, json.message ?? json.error ?? 'login failed');
    }
    return json;
  },

  /** Self-service registration (v0.8.0, Nagoya-defined contract). */
  register: (username: string, password: string) =>
    request<RegisterResponse>('/api/v2/users', {
      method: 'POST',
      body: JSON.stringify({ username, password })
    }),

  /** Current identity (bearer). */
  me: () => request<UserProfile>('/api/v2/me', { auth: true })
};
