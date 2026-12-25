import { test, expect } from '@playwright/test';
import { apiJson, gotoReady, trackPageErrors } from './helpers';

test('frozen design tokens and typography match the approved component gallery', async ({ page }) => {
  await gotoReady(page, '/');
  const tokens = await page.evaluate(() => {
    const root = getComputedStyle(document.documentElement);
    const body = getComputedStyle(document.body);
    const heading = getComputedStyle(document.querySelector('h1')!);
    return {
      fontBody: body.fontFamily,
      fontHeading: heading.fontFamily,
      radiusLg: root.getPropertyValue('--radius-lg').trim(),
      radiusMd: root.getPropertyValue('--radius-md').trim(),
      ease: root.getPropertyValue('--ease').trim(),
      dur: root.getPropertyValue('--dur').trim(),
      frame: root.getPropertyValue('--frame-width').trim(),
      headerRadius: getComputedStyle(document.querySelector('.page-header')!).borderRadius,
      fontsLoaded: [...document.fonts].filter((font) => font.status === 'loaded').map((font) => font.family),
      logo: document.querySelector<HTMLImageElement>('.site-brand__mark img')?.getAttribute('src')
    };
  });

  expect(tokens.fontBody).toContain('Nunito');
  expect(tokens.fontHeading).toContain('Quicksand');
  expect(tokens.fontsLoaded.some((font) => font.includes('Quicksand'))).toBe(true);
  expect(tokens.fontsLoaded.some((font) => font.includes('Nunito'))).toBe(true);
  expect(tokens.radiusLg).toBe('10px');
  expect(tokens.radiusMd).toBe('8px');
  expect(tokens.ease).toBe('cubic-bezier(0.22, 0.7, 0.25, 1)');
  expect(tokens.dur).toBe('220ms');
  expect(tokens.frame).toBe('1160px');
  expect(tokens.headerRadius).toBe('10px');
  expect(tokens.logo).toBe('/assets/img/nagoya-logo.svg');
});

test('section themes retint surfaces while gameplay colors stay fixed', async ({ page }) => {
  const surfaces: string[] = [];
  const accents: string[] = [];
  let rankedColor = '';
  const expectations: Record<string, string> = {
    '/': 'home',
    '/beatmaps': 'beatmaps',
    '/rankings': 'rankings',
    '/multiplayer': 'community',
    '/status': 'help'
  };
  for (const [route, theme] of Object.entries(expectations)) {
    await gotoReady(page, route);
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
    const sample = await page.evaluate(() => {
      const root = getComputedStyle(document.documentElement);
      return {
        panel: getComputedStyle(document.querySelector('.page-content')!).backgroundColor,
        header: getComputedStyle(document.querySelector('.page-header')!).backgroundColor,
        accent: root.getPropertyValue('--h1').trim(),
        statusRanked: root.getPropertyValue('--status-ranked').trim()
      };
    });
    surfaces.push(`${sample.panel}|${sample.header}`);
    accents.push(sample.accent);
    if (!rankedColor) rankedColor = sample.statusRanked;
    expect(sample.statusRanked).toBe(rankedColor);
  }
  expect(new Set(surfaces).size).toBe(5);
  expect(new Set(accents).size).toBe(5);
});

test('approved component geometry is preserved in production', async ({ page }) => {
  const errors = trackPageErrors(page);
  const search = await apiJson<{ beatmapsets: { id: number; title: string }[] }>('/api/v2/beatmapsets/search?q=');
  const rankings = await apiJson<{ total: number; ranking: { user?: { id: number } }[] }>('/api/v2/rankings/osu/performance?page=1');
  const player = rankings?.ranking.find((entry) => entry.user)?.user;

  await gotoReady(page, '/beatmaps');
  if (search && search.beatmapsets.length > 0) {
    const card = await page.locator('.beatmap-card').first().evaluate((element) => {
      const style = getComputedStyle(element);
      const grid = getComputedStyle(document.querySelector('.beatmap-grid')!);
      return {
        height: Math.round(element.getBoundingClientRect().height),
        radius: style.borderRadius,
        columns: grid.gridTemplateColumns.split(' ').length,
        titleOverflow: getComputedStyle(element.querySelector('.beatmap-card__title')!).textOverflow
      };
    });
    expect(card.height).toBe(108);
    expect(card.radius).toBe('10px');
    expect(card.columns).toBe(2);
    expect(card.titleOverflow).toBe('ellipsis');
  }

  await gotoReady(page, '/rankings');
  if (rankings && rankings.ranking.length > 0) {
    const ranking = await page.evaluate(() => {
      const table = document.querySelector('.ranking-table')!;
      const wrap = document.querySelector('.ranking-wrap')!;
      const cell = document.querySelector('.ranking-row td:nth-child(2)')!;
      const style = getComputedStyle(table);
      return {
        layout: style.tableLayout,
        spacing: style.borderSpacing,
        wrapOverflow: getComputedStyle(wrap).overflowX,
        nestedScroll: wrap.scrollWidth > wrap.clientWidth + 1,
        padding: getComputedStyle(cell).padding
      };
    });
    expect(ranking.layout).toBe('fixed');
    expect(ranking.spacing).toBe('0px 3px');
    expect(ranking.wrapOverflow).toBe('visible');
    expect(ranking.nestedScroll).toBe(false);
    expect(ranking.padding).toBe('6px 10px');
  }

  if (player) {
    await gotoReady(page, `/users/${player.id}`);
    const score = await page.evaluate(() => {
      const row = document.querySelector('.score-row');
      if (!row) return null;
      const style = getComputedStyle(row);
      const medal = row.querySelector('.grade-medal')!.getBoundingClientRect();
      const token = row.querySelector('.mod-token')!.getBoundingClientRect();
      const stats = row.querySelector('.score-row__stats')!.getBoundingClientRect();
      return {
        height: Math.round(row.getBoundingClientRect().height),
        radius: style.borderRadius,
        columns: style.gridTemplateColumns,
        medal: [Math.round(medal.width), Math.round(medal.height)],
        token: [Math.round(token.width), Math.round(token.height)],
        statsWidth: Math.round(stats.width)
      };
    });
    if (score) {
      expect(score.height).toBeGreaterThanOrEqual(58);
      expect(score.radius).toBe('10px');
      expect(score.columns).toMatch(/^56px [\d.]+px 132px 184px$/);
      expect(score.medal).toEqual([44, 44]);
      expect(score.statsWidth).toBe(184);
      expect(score.token).toEqual([38, 24]);
    }
  }

  expect(errors).toEqual([]);
});

test('desktop navigation pins on scroll and restores without layout obstruction', async ({ page }) => {
  await gotoReady(page, '/rankings');
  const nav = page.locator('.site-nav');
  await expect(nav).not.toHaveClass(/is-pinned/);
  const expanded = await page.evaluate(() => ({
    height: Math.round(document.querySelector('.site-nav__inner')!.getBoundingClientRect().height),
    logo: Math.round(document.querySelector('.site-brand__mark')!.getBoundingClientRect().width)
  }));
  expect(expanded).toEqual({ height: 68, logo: 60 });

  await page.evaluate(() => window.scrollTo(0, 420));
  await page.waitForTimeout(350);
  await expect(nav).toHaveClass(/is-pinned/);
  const pinned = await page.evaluate(() => ({
    height: Math.round(document.querySelector('.site-nav__inner')!.getBoundingClientRect().height),
    logo: Math.round(document.querySelector('.site-brand__mark')!.getBoundingClientRect().width),
    top: Math.round(document.querySelector('.site-nav')!.getBoundingClientRect().top),
    bg: getComputedStyle(document.querySelector('.site-nav')!).backgroundColor
  }));
  expect(pinned.height).toBe(50);
  expect(pinned.logo).toBe(40);
  expect(pinned.top).toBe(0);
  expect(pinned.bg).not.toBe('rgba(0, 0, 0, 0)');

  // In-page anchor targets clear the pinned header.
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.waitForTimeout(350);
  await expect(nav).not.toHaveClass(/is-pinned/);
});

test('layouts do not overflow at 1440, 1280, 1024 and 768 widths', async ({ page }) => {
  const rankings = await apiJson<{ ranking: { user?: { id: number } }[] }>('/api/v2/rankings/osu/performance?page=1');
  const player = rankings?.ranking.find((entry) => entry.user)?.user;
  const routes = ['/', '/beatmaps', '/rankings', '/multiplayer'];
  if (player) routes.push(`/users/${player.id}`);
  for (const width of [1440, 1280, 1024, 768]) {
    await page.setViewportSize({ width, height: 900 });
    for (const route of routes) {
      await gotoReady(page, route);
      const metrics = await page.evaluate(() => ({
        sw: document.documentElement.scrollWidth,
        cw: document.documentElement.clientWidth
      }));
      expect(metrics.sw, `${route} @ ${width}px`).toBeLessThanOrEqual(metrics.cw);
    }
  }
});
