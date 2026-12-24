// Synthetic fixtures for the Nagoya component library review build.
// No data here is fetched from or sent to a backend.

export const themes = {
  home: {
    label: 'Home',
    title: 'Home',
    subtitle: 'News and activity from the Nagoya community.',
    meta: 'Server online',
    icon: 'home'
  },
  beatmaps: {
    label: 'Beatmaps',
    title: 'Beatmaps',
    subtitle: 'Browse ranked, loved and pending beatmapsets.',
    meta: '1,284 ranked sets',
    icon: 'beatmaps'
  },
  rankings: {
    label: 'Rankings',
    title: 'Rankings',
    subtitle: 'Global performance standings for osu!standard.',
    meta: 'Updated just now',
    icon: 'rankings'
  },
  community: {
    label: 'Community',
    title: 'Community',
    subtitle: 'Players, scores and activity across the server.',
    meta: '184 players online',
    icon: 'community'
  },
  help: {
    label: 'Help',
    title: 'Help',
    subtitle: 'Rules, account guidance and server information.',
    meta: 'Support',
    icon: 'help'
  }
};

export const players = [
  { username: 'sora', country: 'JP', rank: 1, pp: 11284, accuracy: 99.08, playCount: 24180, rankedScore: 19420880, avatar: 'dot', color: '#5b9fe0' },
  { username: 'kuro', country: 'KR', rank: 2, pp: 10712, accuracy: 98.84, playCount: 20310, rankedScore: 18120440, avatar: 'half', color: '#5cba8a' },
  { username: 'hana', country: 'DE', rank: 3, pp: 10155, accuracy: 98.91, playCount: 17520, rankedScore: 16880120, avatar: 'arc', color: '#d9a05b' },
  { username: 'tidal', country: 'US', rank: 4, pp: 9580, accuracy: 98.31, playCount: 16840, rankedScore: 15640220, avatar: 'ring', color: '#9488e0' },
  { username: 'nori', country: 'BR', rank: 5, pp: 9312, accuracy: 98.22, playCount: 15440, rankedScore: 14920110, avatar: 'bars', color: '#d98492' },
  { username: 'mizu', country: 'JP', rank: 6, pp: 8890, accuracy: 98.1, playCount: 19920, rankedScore: 13980420, avatar: 'diamond', color: '#5bc4c9' }
];

export const currentUser = players.find((player) => player.username === 'mizu');

export const beatmaps = [
  {
    id: 4812,
    title: 'Signal Bloom',
    artist: 'Kite Theory',
    creator: 'hana',
    status: 'Ranked',
    mode: 'osu',
    bpm: 174,
    length: '3:42',
    difficulties: [
      { name: 'Easy', stars: 2.14 },
      { name: 'Hard', stars: 4.82 },
      { name: 'Insane', stars: 5.61 },
      { name: 'Expert', stars: 6.93 }
    ]
  },
  {
    id: 4790,
    title: 'Midnight Line',
    artist: 'Rin Aoki',
    creator: 'kuro',
    status: 'Loved',
    mode: 'osu',
    bpm: 162,
    length: '4:08',
    difficulties: [
      { name: 'Normal', stars: 2.83 },
      { name: 'Hard', stars: 4.21 },
      { name: 'Insane', stars: 5.42 },
      { name: 'Extra', stars: 6.38 }
    ]
  }
];

export const scores = [
  {
    id: 1,
    beatmapId: 4812,
    difficulty: 'Expert',
    stars: 6.93,
    mode: 'osu',
    grade: 'S',
    accuracy: 98.71,
    pp: 312,
    mods: ['HD', 'HR'],
    date: '2 days ago',
    passed: true
  },
  {
    id: 2,
    beatmapId: 4790,
    difficulty: 'Extra',
    stars: 6.38,
    mode: 'osu',
    grade: 'SS',
    accuracy: 100,
    pp: 286,
    mods: ['HD'],
    date: '5 days ago',
    passed: true
  },
  {
    id: 3,
    beatmapId: 4812,
    difficulty: 'Insane',
    stars: 5.61,
    mode: 'osu',
    grade: 'A',
    accuracy: 96.84,
    pp: 241,
    mods: ['HR'],
    date: '7 days ago',
    passed: true
  },
  {
    id: 4,
    beatmapId: 4790,
    difficulty: 'Hard',
    stars: 4.21,
    mode: 'osu',
    grade: 'F',
    accuracy: 82.14,
    pp: null,
    mods: [],
    date: '13 days ago',
    passed: false
  }
];

export const sectionTabs = [
  { id: 'best', label: 'Top plays', count: 100 },
  { id: 'recent', label: 'Recent', count: 50 },
  { id: 'firsts', label: 'Firsts', count: 12 },
  { id: 'pinned', label: 'Pinned', count: 3 }
];

export const rulesets = [
  { id: 'osu', label: 'osu!' },
  { id: 'taiko', label: 'taiko' },
  { id: 'catch', label: 'catch' },
  { id: 'mania', label: 'mania' }
];

export const pagination = { currentPage: 3, lastPage: 12 };

export function getBeatmap(id) {
  return beatmaps.find((beatmap) => beatmap.id === id);
}

export function formatNumber(value) {
  return new Intl.NumberFormat('en-US').format(value);
}
