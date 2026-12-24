export type SectionTheme =
  | 'home'
  | 'beatmaps'
  | 'users'
  | 'rankings'
  | 'multiplayer'
  | 'news'
  | 'settings'
  | 'status';

export const SECTION_THEMES: readonly SectionTheme[] = [
  'home',
  'beatmaps',
  'users',
  'rankings',
  'multiplayer',
  'news',
  'settings',
  'status'
];

export const THEME_CONTEXT = Symbol('nagoya-ui-theme');

export function sectionForPath(pathname: string): SectionTheme {
  if (pathname === '/') return 'home';
  if (pathname === '/beatmaps' || pathname.startsWith('/beatmaps/')) return 'beatmaps';
  if (pathname === '/users' || pathname.startsWith('/users/')) return 'users';
  if (pathname === '/rankings' || pathname.startsWith('/rankings/')) return 'rankings';
  if (pathname === '/multiplayer' || pathname.startsWith('/multiplayer/')) return 'multiplayer';
  if (pathname === '/news' || pathname.startsWith('/news/')) return 'news';
  if (pathname === '/settings' || pathname === '/mod' || pathname === '/login' || pathname === '/register') {
    return 'settings';
  }
  if (pathname === '/status') return 'status';
  return 'home';
}
