/**
 * Synthetic development fixtures for the UI component gallery only.
 * These are clearly labelled placeholder records and are never used by
 * production pages or API-driven views.
 */
import type {
  Beatmap,
  Beatmapset,
  NewsPost,
  RankingEntry,
  Score,
  UserCompact,
  UserProfile
} from '$lib/api';

export const userShort: UserCompact = {
  id: 910001,
  username: 'sora',
  is_online: true,
  country: { code: 'JP', name: 'Japan' }
};

export const userLong: UserCompact = {
  id: 910002,
  username: 'very_long_sample_username_for_truncation',
  is_online: false,
  country: { code: 'CA', name: 'Canada' }
};

export const userNoCountry: UserCompact = {
  id: 910003,
  username: 'no_country_fixture',
  is_online: false,
  country: null
};

export const sampleDifficulties: Beatmap[] = [
  {
    id: 910011,
    beatmapset_id: 910001,
    mode: 'osu',
    status: 'ranked',
    version: 'Easy',
    difficulty_rating: 1.62,
    total_length: 84
  },
  {
    id: 910012,
    beatmapset_id: 910001,
    mode: 'osu',
    status: 'ranked',
    version: 'Hard',
    difficulty_rating: 3.42,
    total_length: 102
  },
  {
    id: 910013,
    beatmapset_id: 910001,
    mode: 'osu',
    status: 'ranked',
    version: 'Insane',
    difficulty_rating: 5.18,
    total_length: 119
  },
  {
    id: 910014,
    beatmapset_id: 910001,
    mode: 'osu',
    status: 'ranked',
    version: 'Expert+',
    difficulty_rating: 6.71,
    total_length: 131
  }
];

export const beatmapsetShort: Beatmapset = {
  id: 910001,
  title: 'Sample Set',
  artist: 'Fixture Artist',
  creator: 'sample_mapper',
  status: 'ranked',
  bpm: 172,
  source: 'Synthetic Fixture',
  favourite_count: 12,
  beatmaps: sampleDifficulties
};

export const beatmapsetLong: Beatmapset = {
  id: 910002,
  title: 'An Unusually Long Synthetic Beatmap Title Used To Exercise Truncation And Wrapping',
  artist: 'Fixture Artist With A Long Name',
  creator: 'another_sample_mapper',
  status: 'loved',
  bpm: 196,
  source: 'Synthetic Fixture Source Attribution',
  favourite_count: 48,
  beatmaps: [
    {
      id: 910021,
      beatmapset_id: 910002,
      mode: 'taiko',
      status: 'loved',
      version: 'Inner Oni',
      difficulty_rating: 6.95,
      total_length: 162
    },
    {
      id: 910022,
      beatmapset_id: 910002,
      mode: 'mania',
      status: 'loved',
      version: '4K Another',
      difficulty_rating: 4.31,
      total_length: 155
    }
  ]
};

export const sampleScore: Score = {
  id: 920001,
  user_id: userShort.id,
  beatmap_id: sampleDifficulties[2].id,
  accuracy: 0.9824,
  max_combo: 412,
  total_score: 984321,
  pp: 84.6,
  rank: 'S',
  passed: true,
  ranked: true,
  has_replay: false,
  started_at: '2026-12-01T12:34:56Z',
  mods: [{ acronym: 'HD' }, { acronym: 'HR' }],
  user: userShort,
  beatmap: sampleDifficulties[2],
  beatmapset: beatmapsetShort
};

export const sampleScores: Score[] = [
  sampleScore,
  {
    ...sampleScore,
    id: 920002,
    rank: 'A',
    accuracy: 0.9412,
    pp: 42.3,
    mods: [],
    user: userLong
  },
  {
    ...sampleScore,
    id: 920003,
    rank: 'X',
    accuracy: 1,
    pp: 126.8,
    mods: [{ acronym: 'DT' }],
    user: userNoCountry
  },
  {
    ...sampleScore,
    id: 920004,
    rank: 'B',
    accuracy: 0.8731,
    pp: 18.9,
    mods: [],
    beatmap_id: 910021,
    beatmap: beatmapsetLong.beatmaps![0],
    beatmapset: beatmapsetLong,
    user: userShort
  }
];

export const sampleRanking: RankingEntry[] = [
  {
    global_rank: 1,
    country_rank: 1,
    pp: 4218.3,
    ranked_score: 123456789,
    hit_accuracy: 98.73,
    accuracy: 0.9873,
    play_count: 18420,
    total_score: 234567890,
    is_ranked: true,
    user: userShort
  },
  {
    global_rank: 2,
    country_rank: 2,
    pp: 3861.9,
    ranked_score: 98765432,
    hit_accuracy: 97.12,
    accuracy: 0.9712,
    play_count: 9421,
    total_score: 154321987,
    is_ranked: true,
    user: userLong
  },
  {
    global_rank: 3,
    country_rank: 3,
    pp: 2910.4,
    ranked_score: 55443322,
    hit_accuracy: 95.08,
    accuracy: 0.9508,
    play_count: 4200,
    total_score: 66554433,
    is_ranked: true,
    user: userNoCountry
  }
];

export const newsShort: NewsPost = {
  id: 930001,
  author: 'sample_moderator',
  slug: 'short-fixture',
  title: 'Short news fixture',
  preview: 'A short synthetic announcement preview.',
  published_at: '2026-12-01T10:00:00Z',
  updated_at: '2026-12-01T10:00:00Z'
};

export const newsLong: NewsPost = {
  id: 930002,
  author: 'sample_moderator',
  slug: 'long-fixture',
  title: 'A longer synthetic announcement title that should wrap cleanly at narrow widths',
  preview:
    'This synthetic development fixture contains a longer preview so the component can be checked for two-line clamping, readable line height and sensible wrapping inside narrow sidebars.',
  published_at: '2026-11-12T08:30:00Z',
  updated_at: '2026-11-13T09:00:00Z'
};

export const sampleProfile: UserProfile = {
  ...userShort,
  join_date: '2024-03-18T00:00:00Z',
  is_supporter: true,
  statistics: {
    global_rank: 14,
    pp: 2318.7,
    ranked_score: 45678901,
    hit_accuracy: 97.42,
    accuracy: 0.9742,
    play_count: 7421,
    total_score: 59321045,
    is_ranked: true
  },
  statistics_rulesets: {
    osu: {
      global_rank: 14,
      pp: 2318.7,
      ranked_score: 45678901,
      hit_accuracy: 97.42,
      accuracy: 0.9742,
      play_count: 7421,
      total_score: 59321045,
      is_ranked: true
    }
  }
};
