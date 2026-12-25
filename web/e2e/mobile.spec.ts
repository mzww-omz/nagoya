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
