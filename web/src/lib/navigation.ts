import type { RulesetMode } from './api';

export type SectionTheme = 'home' | 'beatmaps' | 'rankings' | 'community' | 'help';

export const THEMES: { id: SectionTheme; label: string; hue: number }[] = [
  { id: 'home', label: 'home', hue: 262 },
  { id: 'beatmaps', label: 'beatmaps', hue: 202 },
  { id: 'rankings', label: 'rankings', hue: 140 },
  { id: 'community', label: 'community', hue: 328 },
  { id: 'help', label: 'help', hue: 38 }
];

/** Section theme is derived from the route, never chosen per component. */
export function themeForPath(pathname: string): SectionTheme {
  if (pathname === '/') return 'home';
  if (pathname.startsWith('/beatmaps')) return 'beatmaps';
  if (pathname.startsWith('/rankings') || pathname.startsWith('/users')) return 'rankings';
  if (pathname.startsWith('/multiplayer') || pathname.startsWith('/news')) return 'community';
  return 'help';
}

export interface NavLink {
  href: string;
  label: string;
  icon: string;
  match: (pathname: string) => boolean;
}

export const PRIMARY_NAV: NavLink[] = [
  { href: '/', label: 'home', icon: 'home', match: (p) => p === '/' },
  {
    href: '/beatmaps',
    label: 'beatmaps',
    icon: 'beatmaps',
    match: (p) => p.startsWith('/beatmaps')
  },
  {
    href: '/rankings',
    label: 'rankings',
    icon: 'rankings',
    match: (p) => p.startsWith('/rankings') || p.startsWith('/users')
  },
  {
    href: '/multiplayer',
    label: 'community',
    icon: 'community',
    match: (p) => p.startsWith('/multiplayer')
  },
  { href: '/news', label: 'news', icon: 'news', match: (p) => p.startsWith('/news') }
];

export const RANKING_TYPES = [
  { id: 'performance', label: 'Performance' },
  { id: 'score', label: 'Ranked score' }
] as const;

export function modeParam(mode: RulesetMode): number {
  return { osu: 0, taiko: 1, fruits: 2, mania: 3 }[mode];
}
