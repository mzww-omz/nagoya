// Synthetic fixtures for the Nagoya UI review build.
// Cover artwork is public-domain / CC0 museum art (see assets/CREDITS.md);
// names, scores, players and beatmap metadata are invented.

export const themes = {
  home: { label: 'home', hue: 262 },
  beatmaps: { label: 'beatmaps', hue: 202 },
  rankings: { label: 'rankings', hue: 140 },
  community: { label: 'community', hue: 328 },
  help: { label: 'help', hue: 38 }
};

export const players = [
  { username: 'sora', country: 'JP', rank: 1, pp: 11284, accuracy: 99.08, playCount: 24180, rankedScore: 19420880, avatar: 'sora' },
  { username: 'kuro', country: 'KR', rank: 2, pp: 10712, accuracy: 98.84, playCount: 20310, rankedScore: 18120440, avatar: 'kuro' },
  { username: 'hana', country: 'DE', rank: 3, pp: 10155, accuracy: 98.91, playCount: 17520, rankedScore: 16880120, avatar: 'hana' },
  { username: 'tidal', country: 'US', rank: 4, pp: 9580, accuracy: 98.31, playCount: 16840, rankedScore: 15640220, avatar: 'tidal' },
  { username: 'nori', country: 'BR', rank: 5, pp: 9312, accuracy: 98.22, playCount: 15440, rankedScore: 14920110, avatar: 'nori' },
  { username: 'mizu', country: 'JP', rank: 6, pp: 8890, accuracy: 98.1, playCount: 19920, rankedScore: 13980420, avatar: 'mizu' }
];

export const currentUser = players.find((player) => player.username === 'mizu');

export const beatmaps = [
  {
    id: 4812,
    title: 'Stillwater',
    artist: 'Kite Theory',
    creator: 'hana',
    status: 'Ranked',
    mode: 'osu',
    modes: ['osu'],
    cover: 'water-lilies.jpg',
    coverAlt: 'Water Lilies by Claude Monet',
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
    title: 'Night Line',
    artist: 'Rin Aoki',
    creator: 'kuro',
    status: 'Loved',
    mode: 'osu',
    modes: ['osu'],
    cover: 'normandy-train.jpg',
    coverAlt: 'Arrival of the Normandy Train, Gare Saint-Lazare by Claude Monet',
    bpm: 162,
    length: '4:08',
    difficulties: [
      { name: 'Normal', stars: 2.83 },
      { name: 'Hard', stars: 4.21 },
      { name: 'Insane', stars: 5.42 },
      { name: 'Extra', stars: 6.38 }
    ]
  },
  {
    id: 4761,
    title: 'Blue Current',
    artist: 'Mochi Circuit',
    creator: 'mochi',
    status: 'Qualified',
    mode: 'osu',
    modes: ['osu'],
    cover: 'great-wave.jpg',
    coverAlt: 'Under the Wave off Kanagawa by Katsushika Hokusai',
    bpm: 186,
    length: '2:58',
    difficulties: [
      { name: 'Easy', stars: 1.72 },
      { name: 'Normal', stars: 2.94 },
      { name: 'Hard', stars: 4.03 },
      { name: 'Insane', stars: 5.12 }
    ]
  },
  {
    id: 4718,
    title: 'Stage Light',
    artist: 'Yuzu Static',
    creator: 'sora',
    status: 'Pending',
    mode: 'osu',
    modes: ['osu'],
    cover: 'ballet.jpg',
    coverAlt: 'Ballet at the Paris Opéra by Edgar Degas',
    bpm: 148,
    length: '3:36',
    difficulties: [
      { name: 'Easy', stars: 2.02 },
      { name: 'Normal', stars: 3.15 },
      { name: 'Hard', stars: 4.52 },
      { name: 'Insane', stars: 5.71 }
    ]
  },
  {
    id: 4744,
    title: 'The Longest Night of Our Lives (Extended Mix)',
    artist: 'A Very Long Artist Name feat. Someone',
    creator: 'mochi_circuit',
    status: 'Qualified',
    mode: 'osu',
    modes: ['osu', 'taiko', 'catch', 'mania'],
    cover: 'yellow-dancers.jpg',
    coverAlt: 'Yellow Dancers (In the Wings) by Edgar Degas',
    bpm: 172,
    length: '5:14',
    difficulties: [
      { name: 'Easy', stars: 1.9 },
      { name: 'Normal', stars: 2.8 },
      { name: 'Hard', stars: 3.9 },
      { name: 'Hard+', stars: 4.4 },
      { name: 'Insane', stars: 5.1 },
      { name: 'Insane+', stars: 5.7 },
      { name: 'Expert', stars: 6.3 },
      { name: 'Expert+', stars: 7.1 },
      { name: 'Lunatic', stars: 7.8 }
    ]
  },
  {
    id: 4820,
    title: 'Untitled Draft',
    artist: 'Unknown Artist',
    creator: 'you',
    status: 'Pending',
    mode: 'osu',
    modes: ['osu', 'catch'],
    cover: null,
    coverAlt: '',
    bpm: 128,
    length: '2:26',
    difficulties: [
      { name: 'Easy', stars: 1.86 },
      { name: 'Normal', stars: 3.02 },
      { name: 'Hard', stars: 4.18 },
      { name: 'Insane', stars: 5.33 },
      { name: 'Expert', stars: 6.47 }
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
    beatmapId: 4790,
    difficulty: 'Insane',
    stars: 5.42,
    mode: 'osu',
    grade: 'A',
    accuracy: 96.84,
    pp: 241,
    mods: ['HD', 'HR', 'DT'],
    date: '7 days ago',
    passed: true
  },
  {
    id: 4,
    beatmapId: 4761,
    difficulty: 'Hard',
    stars: 4.03,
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

export const galleryTabs = [
  { id: 'navigation', label: 'navigation' },
  { id: 'page-header', label: 'page header' },
  { id: 'section-tabs', label: 'tabs' },
  { id: 'beatmap-card', label: 'beatmap card' },
  { id: 'ranking-row', label: 'ranking row' },
  { id: 'score-row', label: 'score row' },
  { id: 'pagination', label: 'pagination' }
];

export const pagination = { currentPage: 3, lastPage: 12 };

export function getBeatmap(id) {
  return beatmaps.find((beatmap) => beatmap.id === id);
}

export function formatNumber(value) {
  return new Intl.NumberFormat('en-US').format(value);
}
