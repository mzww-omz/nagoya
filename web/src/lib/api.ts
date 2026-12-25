/**
 * Typed client for the Nagoya server API.
 *
 * The web platform talks to the Rust backend exclusively through this
 * module — no mock data, no duplicated business logic. In production the
 * static build is served from the same origin as the API; in development
 * the Vite server proxies /api, /oauth, /health and /ready to the backend
 * (NAGOYA_API_TARGET). VITE_NAGOYA_API_BASE overrides the base URL.
 *
 * Authentication: HttpOnly session cookies (`credentials: 'include'`).
 * State-changing requests echo the CSRF double-submit token from the
 * `nagoya_csrf` cookie in the `X-CSRF-Token` header. No tokens are kept
 * in localStorage.
 *
 * Response types mirror the fields the server actually emits; fields the
 * server omits stay optional here and are never fabricated.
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
  if (init.body && !(init.body instanceof FormData) && !headers.has('Content-Type')) {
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

type QueryValue = string | number | boolean | null | undefined;

function query(params: Record<string, QueryValue>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') search.set(key, String(value));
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

export interface MediaAsset {
  id: number;
  kind: 'avatar' | 'profile_cover' | 'beatmap_cover' | 'news_artwork';
  format: 'jpeg' | 'png';
  width: number;
  height: number;
  byte_size: number;
  url: string;
  thumb_url: string;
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
  artwork_url?: string;
  artwork_thumb_url?: string;
  visible?: boolean;
  author_id?: number;
  status?: 'draft' | 'published';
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

export interface UserCover {
  url?: string | null;
  custom_url?: string | null;
  id?: number | string | null;
}

export interface UserCompact {
  id: number;
  username: string;
  avatar_url?: string;
  join_date?: string;
  is_online?: boolean;
  is_supporter?: boolean;
  country?: CountryInfo | null;
  cover?: UserCover | null;
}

export interface GradeCounts {
  ss: number;
  s: number;
  a: number;
  b: number;
  c: number;
  d: number;
  f: number;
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
  country_rank?: number;
  maximum_combo?: number;
  grade_counts?: GradeCounts;
}

export interface RankHistoryPoint {
  recorded_at: number;
  global_rank: number;
  pp: number;
  ranked_score: number;
  accuracy: number;
}

export interface RankHistoryResponse {
  user_id: number;
  ruleset: RulesetMode;
  category: string;
  partition: string;
  points: RankHistoryPoint[];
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
  country_rank?: number;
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
  position?: number | null;
  current_user_attributes?: { pin: boolean | null };
}

export interface Beatmap {
  id: number;
  beatmapset_id: number;
  mode: string;
  mode_int?: number;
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
  checksum?: string;
  count_circles?: number;
  count_sliders?: number;
  count_spinners?: number;
  is_scoreable?: boolean;
  url?: string;
  beatmapset?: Beatmapset;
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
  submitted_date?: string;
  ranked_date?: string | null;
  last_updated?: string | null;
  availability?: { download_disabled?: boolean; more_information?: string | null };
  covers?: Record<string, string>;
}

export interface BeatmapsetSearchResponse {
  beatmapsets: Beatmapset[];
  total: number;
  cursor: { offset?: number } | null;
}

export interface BeatmapScoresResponse {
  scores: Score[];
  score_count?: number;
  user_score?: { position: number | null; score: Score };
}

export interface BeatmapSearchParams {
  q?: string;
  status?: string;
  mode?: number;
  sort?: string;
  offset?: number;
}

export interface RoomParticipant {
  user_id: number;
  username: string;
  user: UserCompact;
  slot: number;
  readiness: string;
  team: string;
  mods: string[];
  connected: boolean;
}

export interface RoomMatchEntry {
  user_id: number;
  user: UserCompact | null;
  slot: number;
  team: string;
  placement: number;
  readiness: string;
  mods: string[];
  score: {
    total_score: number;
    accuracy: number;
    max_combo: number;
    combo: number;
    misses: number;
  } | null;
}

export interface RoomMatch {
  id: number;
  room_id: number;
  room_name: string;
  ruleset: RulesetMode;
  beatmap_id: number | null;
  team_mode: string;
  win_condition: string;
  started_at: string;
  ended_at: string;
  entries: RoomMatchEntry[];
}

export interface RoomPlaylistItem {
  id: number;
  room_id: number;
  beatmap_id: number;
  ruleset_id: number;
  allowed_mods: string[];
  required_mods: string[];
  freestyle: boolean;
  expired: boolean;
  owner_id: number;
  owner_name?: string;
  playlist_order: number;
  played_at?: string | null;
}

export interface Room {
  id: number;
  name: string;
  description?: string;
  has_password: boolean;
  host: { id: number; username: string };
  category: string;
  duration?: number;
  starts_at: string;
  ends_at?: string | null;
  max_attempts?: number | null;
  max_participants: number;
  participant_count: number;
  type: string;
  queue_mode: string;
  status: 'idle' | 'playing';
  active: boolean;
  channel_id?: number | null;
  playlist: RoomPlaylistItem[];
  pinned?: boolean;
  auto_skip?: boolean;
  participants?: RoomParticipant[];
}

export interface RoomLeaderboardEntry {
  accuracy: number;
  attempts: number;
  completed: number;
  pp: number;
  room_id: number;
  total_score: number;
  user_id: number;
  position: number;
  user: UserCompact;
}

export interface RoomLeaderboard {
  leaderboard: RoomLeaderboardEntry[];
  user_score: RoomLeaderboardEntry | null;
}

export interface RoomEvent {
  id: number;
  created_at: string;
  event_type: string;
  playlist_item_id: number | null;
  user_id: number | null;
}

export interface RoomEvents {
  events: RoomEvent[];
  users: UserCompact[];
  current_playlist_item_id: number | null;
}

export interface RoomQuery {
  mode?: 'active' | 'all' | 'ended' | 'participated' | 'owned';
  status?: 'idle' | 'playing';
  category?: string;
  type_group?: 'playlists' | 'realtime';
  limit?: number;
}

export interface RegisterResponse {
  id: number;
  username: string;
}

// --- Web session types ------------------------------------------------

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
  avatar_url?: string | null;
  profile_cover_url?: string | null;
  created_at: number;
}

export interface Relation {
  target_id: number;
  relation_type: 'friend' | 'block' | 'mute';
  mutual: boolean;
}

export interface NotificationItem {
  id: number;
  name: string;
  created_at: string;
  object_type?: string;
  object_id?: string;
  source_user_id?: number;
  is_read: boolean;
  details: Record<string, unknown>;
}

export interface NotificationsBundle {
  has_more: boolean;
  notifications: NotificationItem[];
  unread_count: number;
  notification_endpoint?: string;
}

/** Per-user notification & privacy preferences (v0.11.0, Nagoya extension). */
export interface UserPreferences {
  notify_private_messages: boolean;
  notify_mentions: boolean;
  notify_social: boolean;
  profile_visibility: 'public' | 'friends' | 'private';
  presence_visibility: 'public' | 'friends' | 'hidden';
  pm_permissions: 'everyone' | 'friends' | 'none';
  invite_permissions: 'everyone' | 'friends' | 'none';
}

export interface NewsAdminPost extends NewsPost {
  author_id: number;
  visible: boolean;
  status: 'draft' | 'published';
  body?: string;
}

export interface ModNewsListing {
  posts: NewsAdminPost[];
}

export interface SearchUsersResponse {
  total: number;
  user: { data: UserCompact[]; total: number };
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

// --- Moderation types --------------------------------------------------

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

// --- Endpoint functions ------------------------------------------------


/** Multipart upload with real XHR upload progress + cookie/CSRF auth. */
function uploadWithProgress<T>(
  path: string,
  field: string,
  file: Blob,
  onProgress?: (percent: number) => void,
  filename = 'upload.png'
): Promise<T> {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open('POST', `${BASE}${path}`);
    xhr.withCredentials = true;
    const csrf = getCsrfToken();
    if (csrf) xhr.setRequestHeader('X-CSRF-Token', csrf);
    xhr.upload.onprogress = (event) => {
      if (event.lengthComputable && onProgress) {
        onProgress(Math.round((event.loaded / event.total) * 100));
      }
    };
    xhr.onerror = () => reject(new ApiError(0, 'network error during upload'));
    xhr.onload = () => {
      if (xhr.status >= 200 && xhr.status < 300) {
        try {
          resolve(JSON.parse(xhr.responseText) as T);
        } catch {
          resolve(undefined as T);
        }
      } else {
        let message = `upload failed with status ${xhr.status}`;
        try {
          const body = JSON.parse(xhr.responseText) as { error?: string; message?: string };
          message = body.error ?? body.message ?? message;
        } catch {
          // keep status text
        }
        reject(new ApiError(xhr.status, message));
      }
    };
    const form = new FormData();
    form.append(field, file, filename);
    xhr.send(form);
  });
}

export const api = {

  /** Upload/replace own avatar with progress (multipart). */
  uploadAvatar: (file: Blob, onProgress?: (percent: number) => void) =>
    uploadWithProgress<{ avatar_url: string; media: MediaAsset }>(
      '/api/v2/auth/avatar',
      'file',
      file,
      onProgress
    ),

  deleteAvatar: () =>
    request<{ avatar_url: null }>('/api/v2/auth/avatar', { method: 'DELETE' }),

  uploadProfileCover: (file: Blob, onProgress?: (percent: number) => void) =>
    uploadWithProgress<{ profile_cover_url: string; media: MediaAsset }>(
      '/api/v2/auth/profile-cover',
      'file',
      file,
      onProgress
    ),

  deleteProfileCover: () =>
    request<{ profile_cover_url: null }>('/api/v2/auth/profile-cover', { method: 'DELETE' }),

  /** Persistent ranking history for one player/ruleset (oldest -> newest). */
  rankHistory: (lookup: string, mode: RulesetMode, limit = 365) =>
    request<RankHistoryResponse>(
      `/api/v2/users/${encodeURIComponent(lookup)}/rank-history/${mode}${query({ limit })}`
    ),

  /** Web notifications bundle (cookie or bearer). */
  notifications: () => request<NotificationsBundle>('/api/v2/notifications'),

  /** Mark specific notifications read, or all when ids is omitted. */
  markNotificationsRead: (ids?: number[]) =>
    request<void>('/api/v2/notifications/mark-read', {
      method: 'POST',
      body: JSON.stringify(ids && ids.length > 0 ? { ids } : {})
    }),

  /** Notification & privacy preferences (v0.11.0, cookie or bearer). */
  preferences: () => request<UserPreferences>('/api/v2/auth/preferences'),

  /** Partial preferences update; omitted fields keep their values. */
  updatePreferences: (patch: Partial<UserPreferences>) =>
    request<UserPreferences>('/api/v2/auth/preferences', {
      method: 'PUT',
      body: JSON.stringify(patch)
    }),

  /** Friends / blocks / mutes relations (cookie or bearer). */
  friends: () => request<Relation[]>('/api/v2/friends'),
  addFriend: (targetId: number) =>
    request<{ user_relation: Relation }>(`/api/v2/friends${query({ target: targetId })}`, {
      method: 'POST',
      body: '{}'
    }),
  removeFriend: (targetId: number) =>
    request<void>(`/api/v2/friends/${targetId}`, { method: 'DELETE' }),
  blocks: () => request<Relation[]>('/api/v2/blocks'),
  addBlock: (targetId: number) =>
    request<{ user_relation: Relation }>(`/api/v2/blocks${query({ target: targetId })}`, {
      method: 'POST',
      body: '{}'
    }),
  removeBlock: (targetId: number) =>
    request<void>(`/api/v2/blocks/${targetId}`, { method: 'DELETE' }),
  mutes: () => request<Relation[]>('/api/v2/mutes'),
  addMute: (targetId: number) =>
    request<{ user_relation: Relation }>(`/api/v2/mutes${query({ target: targetId })}`, {
      method: 'POST',
      body: '{}'
    }),
  removeMute: (targetId: number) =>
    request<void>(`/api/v2/mutes/${targetId}`, { method: 'DELETE' }),

  /** Public user search (for friend/block/mute management). */
  searchUsers: (queryText: string, page = 1) =>
    request<SearchUsersResponse>(
      `/api/v2/search${query({ mode: 'user', query: queryText, page })}`
    ),

  /** Durable match results for a room (v0.10.0). */
  roomMatches: (id: number) =>
    request<{ matches: RoomMatch[] }>(`/api/v2/rooms/${id}/matches?limit=20`),

  /** Moderator news management (v0.10.0). */
  modNews: (limit = 50) => request<ModNewsListing>(`/api/v2/mod/news${query({ limit })}`),
  createNews: (input: { title: string; slug?: string; body: string; visible: boolean }) =>
    request<NewsAdminPost>('/api/v2/mod/news', {
      method: 'POST',
      body: JSON.stringify(input)
    }),
  updateNews: (
    id: number,
    input: { title: string; slug: string; body: string; visible: boolean }
  ) =>
    request<NewsAdminPost>(`/api/v2/mod/news/${id}`, {
      method: 'PUT',
      body: JSON.stringify(input)
    }),
  deleteNews: (id: number) => request<void>(`/api/v2/mod/news/${id}`, { method: 'DELETE' }),
  uploadNewsArtwork: (id: number, file: Blob, onProgress?: (percent: number) => void) =>
    uploadWithProgress<{ artwork_url: string; artwork_thumb_url: string; media: MediaAsset }>(
      `/api/v2/mod/news/${id}/artwork`,
      'file',
      file,
      onProgress
    ),
  deleteNewsArtwork: (id: number) =>
    request<{ artwork_url: null; artwork_thumb_url: null }>(`/api/v2/mod/news/${id}/artwork`, {
      method: 'DELETE'
    }),

  /** Public server status. */
  status: () => request<StatusResponse>('/api/v2/status'),

  /** News listing (limit defaults server-side to 12, max 21). */
  news: (limit = 12, year?: number, cursor?: { published_at: number; id: number }) =>
    request<NewsListing>(
      `/api/v2/news${query({
        limit,
        year,
        'cursor[published_at]': cursor?.published_at,
        'cursor[id]': cursor?.id
      })}`
    ),

  /** Single news post with its markdown body. */
  newsPost: (id: number) => request<NewsPost>(`/api/v2/news/${id}`),

  /** Global rankings (performance or score) for a ruleset, optional country filter. */
  rankings: (mode: RulesetMode, type: RankingType, page = 1, country?: string) =>
    request<RankingsResponse>(`/api/v2/rankings/${mode}/${type}${query({ page, country })}`),

  /** Public user profile by ID or username. */
  user: (lookup: string, mode?: RulesetMode) =>
    request<UserProfile>(`/api/v2/users/${encodeURIComponent(lookup)}${mode ? `/${mode}` : ''}`),

  /** Per-user score listing (best/recent/firsts/pinned). */
  userScores: (
    lookup: string,
    type: ScoreListingType,
    offset = 0,
    limit = 20,
    mode?: RulesetMode
  ) =>
    request<Score[]>(
      `/api/v2/users/${encodeURIComponent(lookup)}/scores/${type}${query({ offset, limit, mode })}`
    ),

  /** Beatmapset search (provider-backed; 404 when unconfigured). */
  searchBeatmapsets: (params: BeatmapSearchParams = {}) =>
    request<BeatmapsetSearchResponse>(
      `/api/v2/beatmapsets/search${query({
        q: params.q,
        s: params.status,
        m: params.mode,
        sort: params.sort,
        'cursor[offset]': params.offset
      })}`
    ),

  /** Beatmapset details. */
  beatmapset: (id: number) => request<Beatmapset>(`/api/v2/beatmapsets/${id}`),

  /** Batch beatmap lookup (up to 50 IDs), with nested beatmapset. */
  beatmaps: (ids: number[]) => {
    const params = new URLSearchParams();
    for (const id of ids.slice(0, 50)) params.append('ids[]', String(id));
    return request<{ beatmaps: Beatmap[] }>(`/api/v2/beatmaps?${params.toString()}`);
  },

  /** Beatmap leaderboard (current score format; requires x-api-version header). */
  beatmapScores: (beatmapId: number, limit = 50) =>
    request<BeatmapScoresResponse>(`/api/v2/beatmaps/${beatmapId}/scores${query({ limit })}`, {
      headers: { 'x-api-version': '20250912' }
    }),

  /** Same-origin .osz download URL for a beatmapset. */
  beatmapsetDownloadUrl: (setId: number) => `${BASE}/api/v2/beatmapsets/${setId}/download`,

  /** Public multiplayer room discovery. */
  rooms: (params: RoomQuery = {}) =>
    request<Room[]>(
      `/api/v2/rooms${query({
        mode: params.mode,
        status: params.status,
        category: params.category,
        type_group: params.type_group,
        limit: params.limit
      })}`
    ),

  /** Room details with playlist. */
  room: (id: number) => request<Room>(`/api/v2/rooms/${id}`),

  /** Room aggregate leaderboard/results. */
  roomLeaderboard: (id: number) => request<RoomLeaderboard>(`/api/v2/rooms/${id}/leaderboard`),

  /** Room event log (realtime rooms only; playlist rooms answer 422). */
  roomEvents: (id: number) => request<RoomEvents>(`/api/v2/rooms/${id}/events?limit=100`),

  /** Self-service registration. */
  register: (username: string, password: string) =>
    request<RegisterResponse>('/api/v2/users', {
      method: 'POST',
      body: JSON.stringify({ username, password })
    }),

  // --- Web session (HttpOnly cookie auth) -------------------------------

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

  // --- Moderation (moderator-gated) --------------------------------------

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

  /** Grant or revoke moderator (administrator only). */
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
