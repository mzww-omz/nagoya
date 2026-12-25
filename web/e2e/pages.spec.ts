import { test, expect, type Page } from '@playwright/test';
import { apiJson, gotoReady, trackPageErrors, uniqueName } from './helpers';

const E2E_USER = process.env.NAGOYA_E2E_USER;
const E2E_PASSWORD = process.env.NAGOYA_E2E_PASSWORD;
const E2E_MOD_USER = process.env.NAGOYA_E2E_MOD_USER;
const E2E_MOD_PASSWORD = process.env.NAGOYA_E2E_MOD_PASSWORD;

async function loginAs(page: Page, username: string, password: string, next = '/'): Promise<void> {
  await gotoReady(page, `/login?next=${encodeURIComponent(next)}`);
  await page.fill('#login-username', username);
  await page.fill('#login-password', password);
  await page.getByRole('button', { name: /^log in$/i }).click();
  await page.waitForURL((url) => !url.pathname.startsWith('/login'));
  await page.waitForLoadState('networkidle');
}

test.describe('Nagoya production frontend', () => {
  test('home shows community sections from live API data', async ({ page }) => {
    const errors = trackPageErrors(page);
    const [news, rooms, rankings, beatmaps, status] = await Promise.all([
      apiJson<{ news_posts: { id: number }[] }>('/api/v2/news?limit=4'),
      apiJson<unknown[]>('/api/v2/rooms?type_group=playlists'),
      apiJson<{ total: number; ranking: unknown[] }>('/api/v2/rankings/osu/performance?page=1'),
      apiJson<{ beatmapsets: { id: number }[] }>('/api/v2/beatmapsets/search?s=ranked&sort=ranked'),
      apiJson<{ online_users: number }>('/api/v2/status')
    ]);

    await gotoReady(page, '/');
    await expect(page.locator('h1')).toHaveText('home');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'home');
    await expect(page.getByRole('heading', { name: 'online community' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'news', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'recently ranked beatmaps' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'active multiplayer rooms' })).toBeVisible();
    await expect(page.getByRole('link', { name: /log in/i })).toBeVisible();

    if (news && news.news_posts.length > 0) {
      await expect(page.locator('.news-card').first()).toBeVisible();
      const href = await page.locator('.news-card').first().getAttribute('href');
      expect(href).toMatch(/^\/news\/\d+$/);
    } else {
      await expect(page.getByText(/no news published yet/i)).toBeVisible();
    }

    if (status) {
      await expect(page.locator('.stat-strip__value').first()).toBeVisible();
    }

    if (rooms && rooms.length > 0) {
      await expect(page.locator('.room-card').first()).toBeVisible();
    } else {
      await expect(page.getByText(/no active rooms right now/i)).toBeVisible();
    }

    if (rankings && rankings.total > 0) {
      await expect(page.locator('.surface-panel').filter({ hasText: 'top players' }).locator('.player-id').first()).toBeVisible();
    }

    if (beatmaps && beatmaps.beatmapsets.length > 0) {
      await expect(page.locator('.beatmap-card').first()).toBeVisible();
      await expect(page.locator('.beatmap-card').first().locator('.beatmap-card__cover').first()).toBeVisible();
    } else if (beatmaps === null) {
      await expect(page.getByText(/beatmap browsing is not configured/i)).toBeVisible();
    }

    expect(errors).toEqual([]);
  });

  test('news listing, year filter and article rendering', async ({ page }) => {
    const errors = trackPageErrors(page);
    const listing = await apiJson<{ news_posts: { id: number; title: string }[]; news_sidebar: { years: number[] } }>(
      '/api/v2/news?limit=12'
    );
    await gotoReady(page, '/news');
    await expect(page.locator('h1')).toHaveText('news');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'community');

    if (!listing || listing.news_posts.length === 0) {
      await expect(page.getByText(/no news published yet/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }

    const first = listing.news_posts[0]!;
    await expect(page.locator('.news-card').first()).toContainText(first.title);
    if (listing.news_sidebar.years.length > 0) {
      await expect(page.getByRole('tab', { name: 'all years' })).toBeVisible();
      const year = listing.news_sidebar.years[0]!;
      const response = page.waitForResponse((r) => r.url().includes(`/api/v2/news`) && r.url().includes(`year=${year}`));
      await page.getByRole('tab', { name: String(year), exact: true }).click();
      await response;
      await expect(page.locator('.news-card').first()).toBeVisible();
    }

    await page.locator('.news-card').first().click();
    await page.waitForURL(new RegExp(`/news/${first.id}$`));
    await expect(page.locator('.article__title')).toHaveText(first.title);
    await expect(page.locator('.markdown-body')).toBeVisible();
    await expect(page.locator('.markdown-body').locator('p').first()).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('beatmap browser search, status filter, ruleset, sorting and pagination wiring', async ({ page }) => {
    const errors = trackPageErrors(page);
    const initial = await apiJson<{ total: number }>('/api/v2/beatmapsets/search?q=');
    await gotoReady(page, '/beatmaps');
    await expect(page.locator('h1')).toHaveText('beatmaps');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'beatmaps');
    await expect(page.locator('#beatmap-query')).toBeVisible();
    await expect(page.locator('#beatmap-status')).toBeVisible();
    await expect(page.locator('#beatmap-sort')).toBeVisible();
    await expect(page.getByRole('tablist', { name: 'Ruleset filter' })).toBeVisible();

    if (initial === null) {
      await expect(page.getByText(/beatmap browsing is not configured/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }

    if (initial.total === 0) {
      await expect(page.getByText(/no beatmapsets matched/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }

    await expect(page.locator('.beatmap-card').first()).toBeVisible();

    await page.fill('#beatmap-query', 'neon');
    const searchWait = page.waitForResponse((r) => r.url().includes('/api/v2/beatmapsets/search') && r.url().includes('q=neon'));
    await page.getByRole('button', { name: /^search$/i }).click();
    await searchWait;
    await expect(page).toHaveURL(/[?&]q=neon/);
    await expect(page.locator('.beatmap-card')).toHaveCount(1);
    await expect(page.locator('.beatmap-card').first()).toContainText('Neon Circuit');

    const resetWait = page.waitForResponse((r) => r.url().includes('/api/v2/beatmapsets/search') && !r.url().includes('q=neon'));
    await page.getByRole('button', { name: /reset/i }).click();
    await resetWait;

    const statusWait = page.waitForResponse((r) => r.url().includes('/api/v2/beatmapsets/search') && r.url().includes('s=ranked'));
    await page.selectOption('#beatmap-status', 'ranked');
    await statusWait;
    await expect(page).toHaveURL(/status=ranked/);

    const sorted = await apiJson<{ beatmapsets: { title: string }[] }>('/api/v2/beatmapsets/search?s=ranked&sort=title');
    const sortWait = page.waitForResponse((r) => r.url().includes('/api/v2/beatmapsets/search') && r.url().includes('sort=title'));
    await page.selectOption('#beatmap-sort', 'title');
    await sortWait;
    await expect(page).toHaveURL(/sort=title/);
    if (sorted && sorted.beatmapsets.length > 0) {
      await expect(page.locator('.beatmap-card__title').first()).toHaveText(sorted.beatmapsets[0]!.title);
    }

    const rulesetWait = page.waitForResponse((r) => r.url().includes('/api/v2/beatmapsets/search') && r.url().includes('m=0'));
    await page.getByRole('tab', { name: 'osu!', exact: true }).click();
    await rulesetWait;
    await expect(page).toHaveURL(/mode=osu/);

    expect(errors).toEqual([]);
  });

  test('beatmap details show metadata, difficulty stats, download and auth-gated leaderboard', async ({ page }) => {
    const errors = trackPageErrors(page);
    const search = await apiJson<{ beatmapsets: { id: number; title: string; beatmaps: { id: number; version: string }[] }[] }>(
      '/api/v2/beatmapsets/search?q='
    );
    await gotoReady(page, '/beatmaps');
    if (!search || search.beatmapsets.length === 0) {
      await expect(page.getByText(/beatmap browsing is not configured|no beatmapsets matched/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }
    const set = search.beatmapsets[0]!;
    await gotoReady(page, `/beatmaps/${set.id}`);
    await expect(page.locator('h1')).toHaveText(set.title);
    await expect(page.locator('.beatmap-hero__title')).toHaveText(set.title);
    await expect(page.locator('.beatmap-hero__cover')).toBeVisible();
    const download = page.getByRole('link', { name: /download.*\.osz/i });
    await expect(download).toBeVisible();
    await expect(download).toHaveAttribute('href', `/api/v2/beatmapsets/${set.id}/download`);

    const buttons = page.locator('.difficulty-button');
    await expect(buttons.first()).toBeVisible();
    const count = await buttons.count();
    if (count > 1) {
      const version = await buttons.nth(1).locator('.difficulty-button__version').textContent();
      await buttons.nth(1).click();
      await expect(page.getByRole('heading', { name: new RegExp(`${version?.trim()}.*gameplay statistics`) })).toBeVisible();
    }
    await expect(page.getByText(/gameplay statistics/i).first()).toBeVisible();
    await expect(page.locator('.detail-grid')).toBeVisible();

    // Anonymous leaderboard requests are honestly rejected by the API (401).
    await expect(
      page.getByText(/sign in to view the leaderboard|this difficulty has no leaderboard|no scores yet|leaderboard is not configured/i)
    ).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('rankings support ruleset/type switching, country filter, selection and pagination state', async ({ page }) => {
    const errors = trackPageErrors(page);
    const global = await apiJson<{ total: number; ranking: { user?: { id: number; username: string } }[] }>(
      '/api/v2/rankings/osu/performance?page=1'
    );
    await gotoReady(page, '/rankings');
    await expect(page.locator('h1')).toHaveText('rankings');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'rankings');

    if (!global || global.ranking.length === 0) {
      await expect(page.getByText(/no ranked players yet/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }

    const rows = page.locator('.ranking-row');
    await expect(rows.first()).toBeVisible();
    await expect(rows.first().locator('.player-id')).toBeVisible();
    await expect(page.locator('.ranking-table thead th.is-sorted')).toContainText('Performance');

    await rows.nth(1).click();
    await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
    await rows.nth(1).press(' ');
    await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');

    const scoreWait = page.waitForResponse((r) => r.url().includes('/api/v2/rankings/osu/score'));
    await page.getByRole('tab', { name: 'Ranked score' }).click();
    await scoreWait;
    await expect(page).toHaveURL(/type=score/);
    await expect(page.locator('.ranking-table thead th.is-sorted')).toContainText('Ranked score');

    const taikoWait = page.waitForResponse((r) => r.url().includes('/api/v2/rankings/taiko/score'));
    await page.getByRole('tab', { name: 'taiko' }).click();
    await taikoWait;
    await expect(page).toHaveURL(/mode=taiko/);
    await expect(page.locator('h1')).toHaveText('rankings');

    const osuWait = page.waitForResponse((r) => r.url().includes('/api/v2/rankings/osu/score'));
    await page.getByRole('tab', { name: 'osu!', exact: true }).click();
    await osuWait;

    const countryBoard = await apiJson<{ total: number }>('/api/v2/rankings/osu/score?page=1&country=US');
    if (countryBoard && countryBoard.total > 0) {
      await page.fill('#country-filter', 'us');
      const countryWait = page.waitForResponse((r) => r.url().includes('/api/v2/rankings/osu/score') && r.url().includes('country=US'));
      await page.getByRole('button', { name: /^apply$/i }).click();
      await countryWait;
      await expect(page).toHaveURL(/country=US/);
      await expect(page.locator('.country-banner')).toContainText('Country ranking for');
      await expect(page.locator('.ranking-row').first()).toBeVisible();
      const clearWait = page.waitForResponse((r) => r.url().includes('/api/v2/rankings/osu/score') && !r.url().includes('country=US'));
      await page.getByRole('button', { name: /^clear$/i }).click();
      await clearWait;
      await expect(page.locator('.country-banner')).toHaveCount(0);
    }

    // Pagination controls reflect the live total.
    const totalPages = Math.max(1, Math.ceil(global.total / 50));
    await expect(page.locator('.pagination-bar')).toContainText(`page 1 of ${totalPages}`);
    expect(errors).toEqual([]);
  });

  test('player profile shows identity, statistics, scores, grade mix and honest rank-history state', async ({ page }) => {
    const errors = trackPageErrors(page);
    const rankings = await apiJson<{ ranking: { user?: { id: number; username: string } }[] }>(
      '/api/v2/rankings/osu/performance?page=1'
    );
    const player = rankings?.ranking.find((entry) => entry.user)?.user;
    test.skip(!player, 'No ranked player is available on this backend');

    const profile = await apiJson<{ statistics?: { pp: number }; scores_best_count?: number }>(
      `/api/v2/users/${player!.id}`
    );
    await gotoReady(page, `/users/${player!.id}`);
    await expect(page.locator('h1')).toHaveText(player!.username);
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'rankings');
    await expect(page.locator('.profile-hero')).toBeVisible();
    await expect(page.locator('.profile-hero__name')).toHaveText(player!.username);
    await expect(page.locator('.profile-hero__avatar .avatar')).toBeVisible();

    test.skip(!profile, 'Profile API response is unavailable');
    await expect(page.getByRole('tablist', { name: 'Profile ruleset' })).toBeVisible();
    await expect(page.locator('.stat-strip .stat-strip__item')).toHaveCount(5);
    await expect(page.locator('.stat-strip__label').filter({ hasText: 'country rank' })).toBeVisible();
    await expect(page.getByRole('heading', { name: /performance details/i })).toBeVisible();
    await expect(page.locator('.info-row__label').filter({ hasText: 'Country rank' })).toBeVisible();
    await expect(page.locator('.info-row__label').filter({ hasText: 'Maximum combo' })).toBeVisible();
    await expect(page.getByRole('heading', { name: /grade distribution/i })).toBeVisible();
    await expect(page.getByText(/not a best or recent sample/i)).toBeVisible();
    await expect(page.getByRole('heading', { name: 'rank history', exact: true })).toBeVisible();
    const history = await apiJson<{ points: unknown[] }>(`/api/v2/users/${player!.id}/rank-history/osu`);
    if (history && history.points.length > 0) {
      await expect(page.getByTestId('rank-history-chart')).toBeVisible();
      await expect(page.getByText(/Recorded periodically from when collection began/i)).toBeVisible();
    } else {
      await expect(page.getByText(/no rank snapshots yet/i)).toBeVisible();
    }
    await expect(page.getByText(/rank history isn't recorded/i)).toHaveCount(0);

    if ((profile!.scores_best_count ?? 0) > 0) {
      await expect(page.locator('.score-row').first()).toBeVisible();
      await expect(page.locator('.grade-medal').first()).toBeVisible();
      await expect(page.locator('.mod-token').first()).toBeVisible();
    } else {
      await expect(page.getByText(/no best scores yet/i)).toBeVisible();
    }

    const recentWait = page.waitForResponse((r) => r.url().includes(`/users/${player!.id}/scores/recent`));
    await page.getByRole('tab', { name: /^Recent/i }).click();
    await recentWait;

    const pinnedWait = page.waitForResponse((r) => r.url().includes(`/users/${player!.id}/scores/pinned`));
    await page.getByRole('tab', { name: /^Pinned/i }).click();
    await pinnedWait;
    await expect(page.getByText(/no pinned scores|no pinned scores yet/i).first()).toBeVisible();

    const taikoWait = page.waitForResponse((r) => r.url().includes(`/api/v2/users/${player!.id}/taiko`));
    await page.getByRole('tab', { name: 'taiko' }).click();
    await taikoWait;
    expect(errors).toEqual([]);
  });

  test('multiplayer discovery and room details show supported information honestly', async ({ page }) => {
    const errors = trackPageErrors(page);
    const rooms = await apiJson<{ id: number; name: string; type: string }[]>('/api/v2/rooms?type_group=playlists');
    await gotoReady(page, '/multiplayer');
    await expect(page.locator('h1')).toHaveText('community');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'community');
    await expect(page.getByRole('tablist', { name: 'Room type' })).toBeVisible();
    await expect(page.locator('#room-status')).toBeVisible();

    const realtimeResponse = page.waitForResponse((r) => r.url().includes('/api/v2/rooms') && r.url().includes('type_group=realtime'));
    await page.getByRole('tab', { name: 'realtime' }).click();
    await realtimeResponse;
    const playlistResponse = page.waitForResponse((r) => r.url().includes('/api/v2/rooms') && r.url().includes('type_group=playlists'));
    await page.getByRole('tab', { name: 'playlists' }).click();
    await playlistResponse;

    if (!rooms || rooms.length === 0) {
      await expect(page.getByText(/no active rooms match these filters/i)).toBeVisible();
      expect(errors).toEqual([]);
      return;
    }

    await expect(page.locator('.room-card').first()).toBeVisible();
    const room = rooms[0]!;
    await page.locator('.room-card').first().click();
    await page.waitForURL(new RegExp(`/multiplayer/${room.id}$`));
    await expect(page.locator('h1')).toHaveText(room.name);
    await expect(page.getByRole('heading', { name: 'room information' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'participants & results' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'playlist', exact: true })).toBeVisible();
    await expect(page.locator('.playlist-item').first()).toBeVisible();
    await expect(page.locator('.playlist-item__cover').first()).toBeVisible();
    await expect(page.getByRole('heading', { name: 'match history' })).toBeVisible();
    await expect(page.locator('.room-roster')).toBeVisible();
    await expect(page.locator('.room-roster__row').first()).toBeVisible();
    await expect(page.getByText(/no match history recorded/i)).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('server status page shows live status and operational probes', async ({ page }) => {
    const errors = trackPageErrors(page);
    await gotoReady(page, '/status');
    await expect(page.locator('h1')).toHaveText('status');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'help');
    await expect(page.getByRole('heading', { name: 'server details' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'probes & API' })).toBeVisible();
    await expect(page.locator('.probe-row').first()).toContainText('/health');
    await expect(page.locator('a[href="/api/v2/openapi.json"]')).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('login rejects invalid credentials and uses the HttpOnly cookie session', async ({ page }) => {
    const errors = trackPageErrors(page);
    await gotoReady(page, '/login');
    await expect(page.locator('h1')).toHaveText('log in');
    await page.fill('#login-username', 'no-such-user-e2e');
    await page.fill('#login-password', 'wrong-password');
    await page.getByRole('button', { name: /^log in$/i }).click();
    await expect(page.locator('.notice--error')).toBeVisible();

    test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
    await loginAs(page, E2E_USER!, E2E_PASSWORD!);
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'home');
    await expect(page.locator('[data-user-toggle]')).toBeVisible();

    const cookies = await page.context().cookies();
    const sessionCookie = cookies.find((cookie) => cookie.name === 'nagoya_session');
    expect(sessionCookie?.httpOnly).toBe(true);
    const localKeys = await page.evaluate(() => Object.keys(localStorage));
    expect(localKeys.join(',')).not.toContain('token');

    // Authenticated beatmap leaderboards load with the cookie session.
    const search = await apiJson<{ beatmapsets: { id: number }[] }>('/api/v2/beatmapsets/search?q=neon');
    if (search && search.beatmapsets.length > 0) {
      await gotoReady(page, `/beatmaps/${search.beatmapsets[0]!.id}`);
      await expect(
        page.locator('.score-row').first().or(page.getByText(/this difficulty has no leaderboard|no scores yet/i))
      ).toBeVisible();
    }

    await page.click('[data-user-toggle]');
    await expect(page.locator('#user-menu')).toBeVisible();
    await expect(page.locator('#user-menu').getByRole('link', { name: /profile/i })).toBeVisible();
    await page.locator('#user-menu').getByRole('button', { name: /log out/i }).click();
    await page.waitForLoadState('networkidle');
    await expect(page.getByRole('link', { name: /log in/i }).first()).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('settings page shows account, country, password and session controls for signed-in users', async ({ page }) => {
    test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
    const errors = trackPageErrors(page);
    await loginAs(page, E2E_USER!, E2E_PASSWORD!, '/settings');
    await expect(page.locator('h1')).toHaveText('settings');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'help');
    await expect(page.getByRole('heading', { name: 'Country', exact: true })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Change password' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'active sessions' })).toBeVisible();
    await expect(page.locator('.session-row').first()).toBeVisible();
    await expect(page.locator('.session-row.is-current')).toHaveCount(1);

    // Client-side password confirmation validation (no mutation).
    await page.fill('#current-password', 'placeholder-current');
    await page.fill('#new-password', 'long-enough-password');
    await page.fill('#confirm-password', 'different-password');
    await page.getByRole('button', { name: /change password/i }).click();
    await expect(page.getByText(/new passwords do not match/i)).toBeVisible();

    await page.getByRole('button', { name: /log out all sessions/i }).click();
    await expect(page.getByRole('button', { name: /yes, log out all sessions/i })).toBeVisible();
    await page.getByRole('button', { name: /^cancel$/i }).click();
    expect(errors).toEqual([]);
  });

  test('registration creates a raw-password web account and signs in', async ({ page }) => {
    const errors = trackPageErrors(page);
    const username = uniqueName('e2e');
    const password = `Pass-${username}-9`;
    await gotoReady(page, '/register');
    await expect(page.locator('h1')).toHaveText('register');
    await page.fill('#register-username', username);
    await page.fill('#register-password', password);
    await page.fill('#register-confirm', password);
    await page.getByRole('button', { name: /create account/i }).click();
    await page.waitForTimeout(800);
    const notice = page.locator('.notice--error');
    if (await notice.isVisible()) {
      const text = await notice.innerText();
      if (/disabled|too many registration attempts/i.test(text)) {
        test.skip(true, `Registration unavailable in this environment: ${text}`);
      }
      throw new Error(`registration failed unexpectedly: ${text}`);
    }
    await page.waitForURL(/\/settings$/);
    await expect(page.locator('h1')).toHaveText('settings');
    await expect(page.locator('.session-row.is-current')).toHaveCount(1);
    await expect(page.locator('.profile-hero__name')).toHaveText(username);
    expect(errors).toEqual([]);
  });

  test('moderation page enforces privilege and exposes the dashboard for moderators', async ({ page }) => {
    const errors = trackPageErrors(page);
    await gotoReady(page, '/mod');
    await expect(page.locator('h1')).toHaveText('moderation');
    await expect(page.getByText(/moderator sign-in required/i)).toBeVisible();

    test.skip(!E2E_MOD_USER || !E2E_MOD_PASSWORD, 'NAGOYA_E2E_MOD_USER / NAGOYA_E2E_MOD_PASSWORD not configured');
    await loginAs(page, E2E_MOD_USER!, E2E_MOD_PASSWORD!, '/mod');
    await expect(page.locator('h1')).toHaveText('moderation');
    await expect(page.locator('.stat-strip__item')).toHaveCount(4);
    await expect(page.getByRole('tab', { name: /reports/i })).toBeVisible();
    await expect(page.getByRole('tab', { name: /audit log/i })).toBeVisible();
    await expect(page.getByRole('tab', { name: /user actions/i })).toBeVisible();
    await expect(page.locator('#report-filter')).toBeVisible();

    await page.getByRole('tab', { name: /audit log/i }).click();
    await expect(
      page.locator('.audit-table').or(page.getByText(/no moderation actions recorded/i))
    ).toBeVisible();

    await page.getByRole('tab', { name: /user actions/i }).click();
    await expect(page.locator('#mod-target')).toBeVisible();
    await expect(page.locator('#mod-action')).toBeVisible();
    await expect(page.locator('#mod-reason')).toBeVisible();

    const openReports = await apiJson<{ reports: { id: number }[] }>('/api/v2/mod/reports?status=open');
    if (openReports && openReports.reports.length > 0) {
      await page.getByRole('tab', { name: /reports/i }).click();
      await expect(page.locator('.report-card').first()).toBeVisible();
      await page.locator('.report-card').first().getByRole('button', { name: /^resolve$/i }).click();
      await expect(page.locator('.action-expand')).toBeVisible();
      await page.locator('.action-expand').getByRole('button', { name: /cancel/i }).click();
      await expect(page.locator('.action-expand')).toHaveCount(0);
    }
    expect(errors).toEqual([]);
  });

  test('unknown routes render the designed error page', async ({ page }) => {
    const errors = trackPageErrors(page);
    await gotoReady(page, '/this-route-does-not-exist');
    await expect(page.locator('h1')).toHaveText('page not found');
    await expect(page.getByText(/error 404/i)).toBeVisible();
    await expect(page.getByRole('link', { name: /back to home/i })).toBeVisible();
    expect(errors).toEqual([]);
  });
});
