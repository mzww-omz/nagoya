import { test, expect } from '@playwright/test';
import { apiJson, gotoReady, trackPageErrors } from './helpers';

const ROUTES = ['/', '/beatmaps', '/rankings', '/multiplayer', '/news', '/status', '/login'];

test('mobile navigation opens, switches theme, closes and pins compactly on scroll', async ({ page }) => {
  const errors = trackPageErrors(page);
  const status = await apiJson('/api/v2/status');
  test.skip(!status, 'Backend API is not reachable');
  await gotoReady(page, '/');
  await expect(page.locator('h1')).toHaveText('home');

  const nav = page.locator('.site-nav');
  await expect(nav).not.toHaveClass(/is-pinned/);
  const expanded = await page.evaluate(() => ({
    height: Math.round(document.querySelector('.site-nav__inner')!.getBoundingClientRect().height),
    logo: Math.round(document.querySelector('.site-brand__mark')!.getBoundingClientRect().width)
  }));
  expect(expanded).toEqual({ height: 60, logo: 48 });

  await page.locator('[data-nav-toggle]').click();
  await expect(page.locator('#mobile-panel')).toBeVisible();
  await page.locator('#mobile-panel').getByRole('link', { name: 'rankings' }).click();
  await page.waitForURL(/\/rankings$/);
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'rankings');
  await expect(page.locator('#mobile-panel')).toHaveCount(0);

  await page.evaluate(() => window.scrollTo(0, 420));
  await page.waitForTimeout(350);
  await expect(nav).toHaveClass(/is-pinned/);
  const pinned = await page.evaluate(() => ({
    height: Math.round(document.querySelector('.site-nav__inner')!.getBoundingClientRect().height),
    logo: Math.round(document.querySelector('.site-brand__mark')!.getBoundingClientRect().width),
    bg: getComputedStyle(document.querySelector('.site-nav')!).backgroundColor
  }));
  expect(pinned.height).toBe(48);
  expect(pinned.logo).toBe(38);
  expect(pinned.bg).not.toBe('rgba(0, 0, 0, 0)');

  await page.locator('[data-nav-toggle]').click();
  await expect(page.locator('#mobile-panel')).toBeVisible();
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.waitForTimeout(350);
  await expect(nav).not.toHaveClass(/is-pinned/);
  expect(errors).toEqual([]);
});

test('all major pages fit at 390px without horizontal overflow', async ({ page }) => {
  const errors = trackPageErrors(page);
  const rankings = await apiJson<{ ranking: { user?: { id: number } }[] }>('/api/v2/rankings/osu/performance?page=1');
  const player = rankings?.ranking.find((entry) => entry.user)?.user;
  const search = await apiJson<{ beatmapsets: { id: number }[] }>('/api/v2/beatmapsets/search?q=');
  const rooms = await apiJson<{ id: number }[]>('/api/v2/rooms?type_group=playlists');
  const news = await apiJson<{ news_posts: { id: number }[] }>('/api/v2/news?limit=1');

  const routes = [...ROUTES];
  if (player) routes.push(`/users/${player.id}`);
  if (search && search.beatmapsets[0]) routes.push(`/beatmaps/${search.beatmapsets[0].id}`);
  if (rooms && rooms[0]) routes.push(`/multiplayer/${rooms[0].id}`);
  if (news && news.news_posts[0]) routes.push(`/news/${news.news_posts[0].id}`);

  for (const route of routes) {
    await gotoReady(page, route);
    const metrics = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth,
      h1: document.querySelector('h1')?.textContent?.trim()
    }));
    expect(metrics.sw, `${route} horizontal overflow`).toBeLessThanOrEqual(metrics.cw);
    expect(metrics.h1, `${route} rendered a heading`).toBeTruthy();
  }
  expect(errors).toEqual([]);
});


const E2E_USER = process.env.NAGOYA_E2E_USER;
const E2E_PASSWORD = process.env.NAGOYA_E2E_PASSWORD;
const E2E_MOD_USER = process.env.NAGOYA_E2E_MOD_USER;
const E2E_MOD_PASSWORD = process.env.NAGOYA_E2E_MOD_PASSWORD;

async function mobileLogin(page: import('@playwright/test').Page, username: string, password: string, next: string) {
  await gotoReady(page, `/login?next=${encodeURIComponent(next)}`);
  await page.fill('#login-username', username);
  await page.fill('#login-password', password);
  await page.getByRole('button', { name: /^log in$/i }).click();
  await page.waitForURL((url) => !url.pathname.startsWith('/login'));
  await page.waitForLoadState('networkidle');
}

test('authenticated v0.10 pages fit at 390px and notification panel stays in viewport', async ({ page }) => {
  test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
  const errors = trackPageErrors(page);
  await mobileLogin(page, E2E_USER!, E2E_PASSWORD!, '/settings');

  for (const route of ['/settings', '/friends', '/notifications']) {
    await gotoReady(page, route);
    const metrics = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth,
      h1: document.querySelector('h1')?.textContent?.trim()
    }));
    expect(metrics.sw, `${route} horizontal overflow at 390px`).toBeLessThanOrEqual(metrics.cw);
    expect(metrics.h1).toBeTruthy();
  }

  // Open the real notification popover and ensure it stays within the viewport.
  await gotoReady(page, '/');
  await page.locator('[data-notification-toggle]').click();
  await expect(page.locator('#notification-panel')).toBeVisible();
  const box = await page.locator('#notification-panel').boundingBox();
  expect(box).not.toBeNull();
  expect(Math.round(box!.x)).toBeGreaterThanOrEqual(0);
  expect(Math.round(box!.x + box!.width)).toBeLessThanOrEqual(390);

  if (E2E_MOD_USER && E2E_MOD_PASSWORD) {
    await page.context().clearCookies();
    await mobileLogin(page, E2E_MOD_USER!, E2E_MOD_PASSWORD!, '/mod/news');
    await expect(page.locator('h1')).toHaveText('news management');
    const metrics = await page.evaluate(() => ({
      sw: document.documentElement.scrollWidth,
      cw: document.documentElement.clientWidth
    }));
    expect(metrics.sw, '/mod/news horizontal overflow at 390px').toBeLessThanOrEqual(metrics.cw);
  }
  expect(errors).toEqual([]);
});
