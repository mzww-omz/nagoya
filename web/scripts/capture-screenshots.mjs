import { chromium } from '@playwright/test';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const API_BASE = process.env.NAGOYA_E2E_API_BASE ?? 'http://127.0.0.1:8080';
const WEB_BASE = process.env.NAGOYA_E2E_WEB_BASE ?? 'http://127.0.0.1:5173';
const OUT = path.resolve('screenshots');
const E2E_USER = process.env.NAGOYA_E2E_USER;
const E2E_PASSWORD = process.env.NAGOYA_E2E_PASSWORD;
const E2E_MOD_USER = process.env.NAGOYA_E2E_MOD_USER;
const E2E_MOD_PASSWORD = process.env.NAGOYA_E2E_MOD_PASSWORD;

async function api(pathname) {
  try {
    const response = await fetch(`${API_BASE}${pathname}`, { signal: AbortSignal.timeout(5000) });
    if (!response.ok) return null;
    return await response.json();
  } catch {
    return null;
  }
}

async function settle(page) {
  await page.waitForLoadState('networkidle');
  await page.waitForTimeout(400);
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.waitForTimeout(120);
}

async function login(page, username, password, next = '/') {
  await page.goto(`${WEB_BASE}/login?next=${encodeURIComponent(next)}`, { waitUntil: 'networkidle' });
  await page.fill('#login-username', username);
  await page.fill('#login-password', password);
  await page.getByRole('button', { name: /^log in$/i }).click();
  await page.waitForURL((url) => !url.pathname.startsWith('/login'));
  await settle(page);
}

async function logout(page) {
  await page.evaluate(async () => {
    const csrf = document.cookie.match(/nagoya_csrf=([^;]+)/)?.[1] ?? '';
    await fetch('/api/v2/auth/logout', {
      method: 'POST',
      credentials: 'include',
      headers: { 'X-CSRF-Token': decodeURIComponent(csrf) }
    });
  });
  await page.context().clearCookies();
}

async function capture(page, route, filename) {
  await page.goto(`${WEB_BASE}${route}`, { waitUntil: 'networkidle' });
  await settle(page);
  if (route.startsWith('/users/')) {
    // The profile page loads its rank-history panel asynchronously; wait
    // until it has resolved to a chart, empty or unavailable state.
    await page
      .waitForSelector('[data-testid="rank-history-panel"]:not([data-state="loading"])', {
        timeout: 8000
      })
      .catch(() => {});
    await page.waitForTimeout(200);
  }
  await page.screenshot({ path: path.join(OUT, filename), fullPage: true });
  console.log('captured', filename);
}

async function main() {
  await mkdir(path.join(OUT, 'desktop'), { recursive: true });
  await mkdir(path.join(OUT, 'mobile'), { recursive: true });

  const [rankings, search, rooms, news, countryRankings] = await Promise.all([
    api('/api/v2/rankings/osu/performance?page=1'),
    api('/api/v2/beatmapsets/search?q='),
    api('/api/v2/rooms?type_group=playlists'),
    api('/api/v2/news?limit=1'),
    api('/api/v2/rankings/osu/performance?page=1&country=US')
  ]);
  const player = rankings?.ranking?.find((entry) => entry.user)?.user;
  const set = search?.beatmapsets?.[0];
  const room = rooms?.[0];
  const post = news?.news_posts?.[0];

  const browser = await chromium.launch({ headless: true });
  const desktop = await browser.newContext({
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    reducedMotion: 'reduce'
  });
  const page = await desktop.newPage();

  // Anonymous pages first.
  await capture(page, '/', 'desktop/home.png');
  await capture(page, '/news', 'desktop/news.png');
  if (post) await capture(page, `/news/${post.id}`, 'desktop/news-article.png');
  await capture(page, '/beatmaps', 'desktop/beatmaps.png');
  if (set) await capture(page, `/beatmaps/${set.id}`, 'desktop/beatmap-details-public.png');
  await capture(page, '/rankings', 'desktop/rankings.png');
  if (countryRankings?.total > 0) await capture(page, '/rankings?country=US', 'desktop/rankings-country.png');
  if (player) await capture(page, `/users/${player.id}`, 'desktop/player-profile.png');
  await capture(page, '/multiplayer', 'desktop/multiplayer.png');
  if (room) await capture(page, `/multiplayer/${room.id}`, 'desktop/multiplayer-room.png');
  await capture(page, '/status', 'desktop/status.png');
  await capture(page, '/login', 'desktop/login.png');
  await capture(page, '/register', 'desktop/register.png');
  await capture(page, '/this-page-does-not-exist', 'desktop/error-404.png');

  // Signed-in member pages (beatmap leaderboard + settings).
  if (E2E_USER && E2E_PASSWORD) {
    await login(page, E2E_USER, E2E_PASSWORD, '/');
    if (set) await capture(page, `/beatmaps/${set.id}`, 'desktop/beatmap-details.png');
    await capture(page, '/settings', 'desktop/settings.png');
    await capture(page, '/friends', 'desktop/friends.png');
    await capture(page, '/notifications', 'desktop/notifications.png');
    await logout(page);
  }

  // Moderator dashboard.
  if (E2E_MOD_USER && E2E_MOD_PASSWORD) {
    await login(page, E2E_MOD_USER, E2E_MOD_PASSWORD, '/mod');
    await capture(page, '/mod', 'desktop/moderation.png');
    await capture(page, '/mod/news', 'desktop/mod-news.png');
    await logout(page);
  } else {
    await capture(page, '/mod', 'desktop/moderation.png');
  }
  await desktop.close();

  // Mobile captures.
  const mobile = await browser.newContext({
    viewport: { width: 390, height: 844 },
    deviceScaleFactor: 1,
    reducedMotion: 'reduce',
    isMobile: true,
    hasTouch: true
  });
  const mpage = await mobile.newPage();
  await capture(mpage, '/', 'mobile/home.png');
  await capture(mpage, '/news', 'mobile/news.png');
  if (post) await capture(mpage, `/news/${post.id}`, 'mobile/news-article.png');
  await capture(mpage, '/beatmaps', 'mobile/beatmaps.png');
  if (set) await capture(mpage, `/beatmaps/${set.id}`, 'mobile/beatmap-details.png');
  await capture(mpage, '/rankings', 'mobile/rankings.png');
  if (player) await capture(mpage, `/users/${player.id}`, 'mobile/player-profile.png');
  await capture(mpage, '/multiplayer', 'mobile/multiplayer.png');
  if (room) await capture(mpage, `/multiplayer/${room.id}`, 'mobile/multiplayer-room.png');
  await capture(mpage, '/status', 'mobile/status.png');
  await capture(mpage, '/login', 'mobile/login.png');
  if (E2E_USER && E2E_PASSWORD) {
    await login(mpage, E2E_USER, E2E_PASSWORD, '/settings');
    await capture(mpage, '/settings', 'mobile/settings.png');
    await capture(mpage, '/friends', 'mobile/friends.png');
    await capture(mpage, '/notifications', 'mobile/notifications.png');
    await logout(mpage);
  }
  if (E2E_MOD_USER && E2E_MOD_PASSWORD) {
    await login(mpage, E2E_MOD_USER, E2E_MOD_PASSWORD, '/mod/news');
    await capture(mpage, '/mod/news', 'mobile/mod-news.png');
    await logout(mpage);
  }
  await mobile.close();
  await browser.close();
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
