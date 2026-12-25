import fs from 'node:fs';
import path from 'node:path';
import { test, expect, type Page } from '@playwright/test';
import { API_BASE, apiJson, gotoReady, trackPageErrors } from './helpers';

const E2E_USER = process.env.NAGOYA_E2E_USER;
const E2E_PASSWORD = process.env.NAGOYA_E2E_PASSWORD;
const E2E_MOD_USER = process.env.NAGOYA_E2E_MOD_USER;
const E2E_MOD_PASSWORD = process.env.NAGOYA_E2E_MOD_PASSWORD;
const ASSET_DIR = process.env.NAGOYA_E2E_ASSET_DIR;

const FALLBACK_PNG =
  'iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAF0lEQVR4nGNkYNgix8CAiVhABDYwOCUAgN0CdqlGGAcAAAAASUVORK5CYII=';

function asset(name: string): Buffer {
  if (ASSET_DIR) {
    const candidate = path.join(ASSET_DIR, name);
    if (fs.existsSync(candidate)) return fs.readFileSync(candidate);
  }
  return Buffer.from(FALLBACK_PNG, 'base64');
}

async function loginAs(page: Page, username: string, password: string, next = '/'): Promise<void> {
  await gotoReady(page, `/login?next=${encodeURIComponent(next)}`);
  await page.fill('#login-username', username);
  await page.fill('#login-password', password);
  await page.getByRole('button', { name: /^log in$/i }).click();
  await page.waitForURL((url) => !url.pathname.startsWith('/login'));
  await page.waitForLoadState('networkidle');
}

async function apiLogin(username: string, password: string): Promise<{ id: number; cookie: string; csrf: string }> {
  const response = await fetch(`${API_BASE}/api/v2/auth/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username, password })
  });
  expect(response.status).toBe(200);
  const body = (await response.json()) as { csrf_token: string; id: number };
  const cookie = response.headers
    .getSetCookie()
    .map((value) => value.split(';')[0])
    .join('; ');
  return { id: body.id, cookie, csrf: body.csrf_token };
}

async function bearer(username: string, password: string): Promise<string> {
  const params = new URLSearchParams({
    grant_type: 'password',
    client_id: 'local',
    client_secret: 'local',
    scope: '*',
    username,
    password
  });
  const response = await fetch(`${API_BASE}/oauth/token`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: params
  });
  expect(response.status).toBe(200);
  const body = (await response.json()) as { access_token: string };
  return body.access_token;
}

test.describe('v0.10 media, community and profile capabilities', () => {
  test('avatar and profile cover can be uploaded, replaced, persisted and removed with crop preview', async ({ page }) => {
    test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
    const errors = trackPageErrors(page);
    await loginAs(page, E2E_USER!, E2E_PASSWORD!, '/settings');
    const player = await apiJson<{ id: number }>(`/api/v2/users/${E2E_USER}`);
    expect(player).not.toBeNull();

    const fields = page.locator('#profile-media .image-uploader');
    await expect(fields).toHaveCount(2);
    const avatar = fields.nth(0);
    const cover = fields.nth(1);

    // Unsupported file type is rejected client-side with an honest error.
    await avatar.locator('input[type=file]').setInputFiles({
      name: 'not-an-image.txt',
      mimeType: 'text/plain',
      buffer: Buffer.from('not an image')
    });
    await expect(avatar.getByText(/use a jpeg, png or webp image/i)).toBeVisible();

    // Upload avatar with crop preview controls.
    await avatar.locator('input[type=file]').setInputFiles({
      name: 'avatar.png',
      mimeType: 'image/png',
      buffer: asset('avatar.png')
    });
    await expect(avatar.locator('canvas.image-uploader__canvas')).toBeVisible();
    await expect(avatar.locator('input[type=range]').first()).toBeVisible();
    const [avatarResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/auth/avatar') && r.request().method() === 'POST'),
      avatar.getByRole('button', { name: /save image/i }).click()
    ]);
    expect(avatarResponse.status()).toBe(200);
    const firstAsset = (await avatarResponse.json()) as { avatar_url: string };
    await expect(avatar.getByText(/avatar updated/i)).toBeVisible();
    await expect(avatar.locator('img.image-uploader__current')).toHaveAttribute(
      'src',
      /^\/api\/v2\/media\/\d+\/thumb$/
    );
    await expect(page.locator('.profile-hero__avatar .avatar img')).toHaveAttribute(
      'src',
      firstAsset.avatar_url
    );

    // Reload proves the reference is persisted server-side.
    await gotoReady(page, '/settings');
    await expect(page.locator('#profile-media .image-uploader').nth(0).locator('img.image-uploader__current')).toBeVisible();

    // Replace avatar: old asset is superseded and a new immutable URL serves.
    const avatarAfterReload = page.locator('#profile-media .image-uploader').nth(0);
    const oldSrc = await avatarAfterReload.locator('img.image-uploader__current').getAttribute('src');
    await avatarAfterReload.locator('input[type=file]').setInputFiles({
      name: 'small-avatar.png',
      mimeType: 'image/png',
      buffer: asset('small-avatar.png')
    });
    await expect(avatarAfterReload.locator('canvas.image-uploader__canvas')).toBeVisible();
    const [replaceResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/auth/avatar') && r.request().method() === 'POST'),
      avatarAfterReload.getByRole('button', { name: /save image/i }).click()
    ]);
    expect(replaceResponse.status()).toBe(200);
    const replacement = (await replaceResponse.json()) as { avatar_url: string; media: { id: number } };
    expect(replacement.avatar_url).not.toBe(oldSrc);
    await expect(avatarAfterReload.getByText(/avatar updated/i)).toBeVisible();
    // Replaced asset URL is no longer served (reference cleanup).
    const oldId = /\/media\/(\d+)/.exec(oldSrc ?? '')?.[1];
    if (oldId) {
      const oldUrl = await page.evaluate(
        async (url) => (await fetch(url, { cache: 'no-store' })).status,
        `/api/v2/media/${oldId}/thumb`
      );
      expect(oldUrl).toBe(404);
    }

    // Upload profile cover and verify it renders on the public profile.
    await cover.locator('input[type=file]').setInputFiles({
      name: 'cover.png',
      mimeType: 'image/png',
      buffer: asset('cover.png')
    });
    await expect(cover.locator('canvas.image-uploader__canvas')).toBeVisible();
    const [coverResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/auth/profile-cover') && r.request().method() === 'POST'),
      cover.getByRole('button', { name: /save image/i }).click()
    ]);
    expect(coverResponse.status()).toBe(200);
    const coverAsset = (await coverResponse.json()) as { profile_cover_url: string };
    await expect(cover.getByText(/profile cover updated/i)).toBeVisible();
    await expect(cover.locator('img.image-uploader__current')).toHaveAttribute(
      'src',
      coverAsset.profile_cover_url
    );

    const profile = await apiJson<{
      avatar_url?: string;
      cover?: { url?: string | null };
    }>(`/api/v2/users/${player!.id}`);
    expect(profile?.avatar_url).toBe(replacement.avatar_url);
    expect(profile?.cover?.url).toBe(coverAsset.profile_cover_url);

    await gotoReady(page, `/users/${player!.id}`);
    await expect(page.locator('.profile-hero__cover img')).toHaveAttribute('src', coverAsset.profile_cover_url);
    await expect(page.locator('.profile-hero__avatar .avatar img')).toHaveAttribute(
      'src',
      replacement.avatar_url
    );

    // Removal restores default fallbacks and deletes unreferenced media.
    await gotoReady(page, '/settings');
    const avatarAgain = page.locator('#profile-media .image-uploader').nth(0);
    const outerCover = page.locator('#profile-media .image-uploader').nth(1);
    const [deleteAvatarResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/auth/avatar') && r.request().method() === 'DELETE'),
      avatarAgain.getByRole('button', { name: /^remove$/i }).click()
    ]);
    expect(deleteAvatarResponse.status()).toBe(200);
    await expect(avatarAgain.getByText(/avatar removed/i)).toBeVisible();
    await expect(avatarAgain.locator('img.image-uploader__current')).toHaveCount(0);
    await expect(avatarAgain.locator('.image-uploader__empty')).toBeVisible();

    const [deleteCoverResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/auth/profile-cover') && r.request().method() === 'DELETE'),
      outerCover.getByRole('button', { name: /^remove$/i }).click()
    ]);
    expect(deleteCoverResponse.status()).toBe(200);
    await expect(outerCover.getByText(/profile cover removed/i)).toBeVisible();
    await expect(outerCover.locator('.image-uploader__empty')).toBeVisible();

    await gotoReady(page, `/users/${player!.id}`);
    await expect(page.locator('.profile-hero__cover img')).toHaveCount(0);
    await expect(page.locator('.profile-hero__avatar .avatar img')).toHaveCount(0);
    expect(errors).toEqual([]);
  });

  test('profile statistics distinguish real zero/unsupported data and render collected rank history', async ({ page }) => {
    test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
    const errors = trackPageErrors(page);
    const rankings = await apiJson<{ ranking: { user?: { id: number; username: string } }[] }>(
      '/api/v2/rankings/osu/performance?page=1'
    );
    const rankedPlayer = rankings?.ranking.find((entry) => entry.user)?.user;
    expect(rankedPlayer).toBeTruthy();
    const profileApi = await apiJson<{
      statistics?: {
        grade_counts?: { ss: number; s: number; a: number; b: number; c: number; d: number; f: number };
        country_rank?: number;
        maximum_combo?: number;
      };
    }>(`/api/v2/users/${rankedPlayer!.id}`);
    expect(profileApi?.statistics?.grade_counts).toBeTruthy();

    await gotoReady(page, `/users/${rankedPlayer!.id}`);
    await expect(page.locator('.stat-strip--profile .stat-strip__item')).toHaveCount(5);
    const totalGrades = Object.values(profileApi!.statistics!.grade_counts!).reduce((a, b) => a + b, 0);
    await expect(page.locator('.surface-panel').filter({ hasText: 'grade distribution' })).toContainText(
      `${totalGrades.toLocaleString('en-US')} scores`
    );
    await expect(page.getByText(/Counts cover every eligible osu! score/i)).toBeVisible();
    await expect(page.getByText(/Based on up to 100 best/i)).toHaveCount(0);

    // Country rank and maximum combo come from the API, not client sampling.
    const details = page.locator('.surface-panel').filter({ hasText: 'performance details' });
    if (profileApi?.statistics?.country_rank !== undefined) {
      await expect(details).toContainText(`#${profileApi.statistics.country_rank.toLocaleString('en-US')}`);
    }
    const historyApi = await apiJson<{ points: { global_rank: number; recorded_at: number }[] }>(
      `/api/v2/users/${rankedPlayer!.id}/rank-history/osu`
    );
    expect(historyApi).not.toBeNull();
    if (historyApi!.points.length > 0) {
      await expect(page.getByTestId('rank-history-chart')).toBeVisible();
      const latest = historyApi!.points[historyApi!.points.length - 1]!;
      await expect(page.locator('.rank-history__meta')).toContainText(
        `latest #${latest.global_rank.toLocaleString('en-US')}`
      );
      await expect(page.getByText(/Earlier periods are not\s+reconstructed/i)).toBeVisible();
    } else {
      await expect(page.getByText(/No rank snapshots yet/i)).toBeVisible();
    }

    // A fresh account with no scores gets honest empty states, not zero-filled stats.
    const fresh = await apiJson<{ statistics?: unknown }>(`/api/v2/users/${E2E_USER}`);
    if (fresh && !fresh.statistics) {
      await gotoReady(page, `/users/${E2E_USER}`);
      await expect(page.getByText(/No statistics for osu! yet/i)).toBeVisible();
      await expect(page.getByText(/No grades yet/i)).toBeVisible();
      await expect(page.getByText(/No rank snapshots yet/i)).toBeVisible();
    }
    expect(errors).toEqual([]);
  });

  test('beatmap artwork renders on cards, detail hero and multiplayer playlist with cached media delivery', async ({ page }) => {
    const errors = trackPageErrors(page);
    const search = await apiJson<{
      beatmapsets: { id: number; title: string; covers?: Record<string, string> }[];
    }>('/api/v2/beatmapsets/search?q=Neon');
    const withCover = search?.beatmapsets.find((set) => set.covers?.card);
    test.skip(!withCover, 'No beatmapset with artwork is available (local cover import or moderator upload required)');

    await gotoReady(page, '/beatmaps');
    const card = page.locator('.beatmap-card').filter({ hasText: withCover!.title }).first();
    await expect(card).toBeVisible();
    const cardImg = card.locator('img.beatmap-card__cover');
    await expect(cardImg).toHaveAttribute('src', withCover!.covers!.card!);
    await expect
      .poll(async () => cardImg.evaluate((img: HTMLImageElement) => img.naturalWidth))
      .toBeGreaterThan(0);
    await expect(card.locator('.beatmap-card__cover--fallback')).toHaveCount(0);

    await gotoReady(page, `/beatmaps/${withCover!.id}`);
    const heroImg = page.locator('.beatmap-hero__cover img');
    await expect(heroImg).toBeVisible();
    await expect(heroImg).toHaveAttribute('src', withCover!.covers!.cover!);
    await expect
      .poll(async () => heroImg.evaluate((img: HTMLImageElement) => img.naturalWidth))
      .toBeGreaterThan(0);

    // Immutable caching headers + ETag conditional support on media delivery.
    const coverUrl = withCover!.covers!.card!;
    const response = await page.request.get(coverUrl);
    expect(response.status()).toBe(200);
    expect(response.headers()['cache-control']).toContain('immutable');
    expect(response.headers()['content-type']).toBe('image/png');
    const etag = response.headers()['etag'];
    expect(etag).toBeTruthy();
    const notModified = await page.request.get(coverUrl, { headers: { 'If-None-Match': etag } });
    expect(notModified.status()).toBe(304);

    // Multiplayer playlist includes cover thumbnails when the set has artwork.
    const rooms = await apiJson<{ id: number }[]>('/api/v2/rooms?type_group=playlists');
    const room = rooms?.[0];
    test.skip(!room, 'No playlist room is available');
    await gotoReady(page, `/multiplayer/${room!.id}`);
    const playlistImg = page.locator('.playlist-item__cover img').first();
    await expect(playlistImg).toBeVisible();
    await expect(playlistImg).toHaveAttribute('src', /^\/api\/v2\/media\/\d+\/thumb$/);
    await expect
      .poll(async () => playlistImg.evaluate((img: HTMLImageElement) => img.naturalWidth))
      .toBeGreaterThan(0);
    expect(errors).toEqual([]);
  });

  test('navigation bell opens real notifications with unread state and mark-all-read', async ({ page }) => {
    test.skip(
      !E2E_USER || !E2E_PASSWORD || !E2E_MOD_USER || !E2E_MOD_PASSWORD,
      'E2E user and moderator credentials are required'
    );
    const errors = trackPageErrors(page);
    const player = await apiLogin(E2E_USER!, E2E_PASSWORD!);
    const sender = await apiLogin(E2E_MOD_USER!, E2E_MOD_PASSWORD!);
    const playerToken = await bearer(E2E_USER!, E2E_PASSWORD!);
    const senderToken = await bearer(E2E_MOD_USER!, E2E_MOD_PASSWORD!);
    // Friendship enables the private-message flow (shared social rules).
    const friendResponse = await fetch(`${API_BASE}/api/v2/friends?target=${sender.id}`, {
      method: 'POST',
      headers: { Authorization: `Bearer ${playerToken}` }
    });
    expect([200, 422]).toContain(friendResponse.status);
    const marker = `e2e ping ${Date.now().toString().slice(-6)}`;
    const messageResponse = await fetch(`${API_BASE}/api/v2/chat/new`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${senderToken}`,
        'Content-Type': 'application/json'
      },
      body: JSON.stringify({ target_id: player.id, message: marker })
    });
    expect(messageResponse.status, await messageResponse.text()).toBe(200);

    // Wait for the persistent notification to be queryable before opening UI.
    await expect
      .poll(
        async () => {
          const res = await fetch(`${API_BASE}/api/v2/notifications`, {
            headers: { Authorization: `Bearer ${playerToken}` }
          });
          if (!res.ok) return 0;
          const bundle = (await res.json()) as { notifications: { details?: { title?: string } }[] };
          return bundle.notifications.some((item) => item.details?.title?.includes(marker)) ? 1 : 0;
        },
        { timeout: 10_000 }
      )
      .toBe(1);

    await loginAs(page, E2E_USER!, E2E_PASSWORD!);
    await expect(page.locator('[data-notification-toggle]')).toBeVisible();
    await expect(page.locator('.nav-bell__badge')).toBeVisible();
    await page.locator('[data-notification-toggle]').click();
    await expect(page.locator('#notification-panel')).toBeVisible();
    // The bell opens real notifications, not a redirect to news.
    expect(new URL(page.url()).pathname).toBe('/');
    const row = page.locator('#notification-panel .notification-row').filter({ hasText: marker });
    await expect(row).toBeVisible();
    await expect(row).toHaveClass(/is-unread/);
    await expect(row).toContainText('channel message');

    await page.locator('#notification-panel').getByRole('button', { name: /mark all read/i }).click();
    await expect(page.locator('.nav-bell__badge')).toHaveCount(0);
    await expect(row).toHaveClass(/is-read/);

    await gotoReady(page, '/notifications');
    await expect(page.locator('h1')).toHaveText('notifications');
    const pageRow = page.locator('.notification-page__list .notification-row').filter({ hasText: marker });
    await expect(pageRow).toBeVisible();
    await expect(pageRow).toHaveClass(/is-read/);
    await expect(page.locator('.surface-panel__meta').filter({ hasText: /0 unread/i })).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('friends page supports search, add/remove friend, block/mute controls and privacy explanation', async ({ page }) => {
    test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
    const errors = trackPageErrors(page);
    await loginAs(page, E2E_USER!, E2E_PASSWORD!, '/friends');
    await expect(page.locator('h1')).toHaveText('friends');
    await expect(page.getByText(/Your friend, block and mute lists are only visible to you/i)).toBeVisible();
    await expect(page.getByText(/Per-user profile privacy preferences/i)).toBeVisible();

    // Normalize the target player's relationship state so the test is
    // repeatable even if prior lab activity created relations.
    const kaito = await apiJson<{ id: number }>('/api/v2/users/kaito');
    expect(kaito).not.toBeNull();
    const csrf = await page.evaluate(
      () =>
        document.cookie
          .split('; ')
          .find((pair) => pair.startsWith('nagoya_csrf='))
          ?.split('=')[1] ?? ''
    );
    await page.evaluate(
      async ({ id, token }) => {
        for (const kind of ['friends', 'blocks', 'mutes']) {
          await fetch(`/api/v2/${kind}/${id}`, {
            method: 'DELETE',
            headers: { 'X-CSRF-Token': token }
          });
        }
      },
      { id: kaito!.id, token: csrf }
    );
    await gotoReady(page, '/friends');

    const searchInput = page.locator('#friend-search-input');
    await searchInput.fill('kaito');
    const [searchResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/search') && r.url().includes('query=kaito')),
      page.getByRole('button', { name: /^search$/i }).click()
    ]);
    expect(searchResponse.status()).toBe(200);
    const result = page.locator('.friend-search .relation-row').filter({ hasText: 'kaito' }).first();
    await expect(result).toBeVisible();

    // Add friend -> friend appears in friends panel -> remove.
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/friends') && r.request().method() === 'POST'),
      result.getByRole('button', { name: /add friend/i }).click()
    ]);
    await expect(page.getByText('Friend added.')).toBeVisible();
    const friendsPanel = page.locator('.relation-grid section').filter({
      has: page.getByRole('heading', { name: 'friends', exact: true })
    });
    await expect(friendsPanel.locator('.relation-row').filter({ hasText: 'kaito' }).first()).toBeVisible();
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/friends/') && r.request().method() === 'DELETE'),
      friendsPanel
        .locator('.relation-row')
        .filter({ hasText: 'kaito' })
        .first()
        .getByRole('button', { name: /^remove$/i })
        .click()
    ]);
    await expect(page.getByText('Friend removed.')).toBeVisible();
    await expect(friendsPanel.locator('.relation-row').filter({ hasText: 'kaito' })).toHaveCount(0);

    // Mute -> unmute.
    const resultAfterFriend = page.locator('.friend-search .relation-row').filter({ hasText: 'kaito' }).first();
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/mutes') && r.request().method() === 'POST'),
      resultAfterFriend.getByRole('button', { name: /^mute$/i }).click()
    ]);
    await expect(page.getByText('Player muted.')).toBeVisible();
    const mutesPanel = page.locator('.relation-grid section').filter({
      has: page.getByRole('heading', { name: 'muted', exact: true })
    });
    await expect(mutesPanel.locator('.relation-row').filter({ hasText: 'kaito' }).first()).toBeVisible();
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/mutes/') && r.request().method() === 'DELETE'),
      mutesPanel
        .locator('.relation-row')
        .filter({ hasText: 'kaito' })
        .first()
        .getByRole('button', { name: /^unmute$/i })
        .click()
    ]);
    await expect(page.getByText('Player unmuted.')).toBeVisible();
    await expect(mutesPanel.locator('.relation-row').filter({ hasText: 'kaito' })).toHaveCount(0);

    // Block -> unblock (privacy boundary control).
    const resultAfterMute = page.locator('.friend-search .relation-row').filter({ hasText: 'kaito' }).first();
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/blocks') && r.request().method() === 'POST'),
      resultAfterMute.getByRole('button', { name: /^block$/i }).click()
    ]);
    await expect(page.getByText('Player blocked.')).toBeVisible();
    const blocksPanel = page.locator('.relation-grid section').filter({
      has: page.getByRole('heading', { name: 'blocked', exact: true })
    });
    await expect(blocksPanel.locator('.relation-row').filter({ hasText: 'kaito' }).first()).toBeVisible();
    await Promise.all([
      page.waitForResponse((r) => r.url().includes('/api/v2/blocks/') && r.request().method() === 'DELETE'),
      blocksPanel
        .locator('.relation-row')
        .filter({ hasText: 'kaito' })
        .first()
        .getByRole('button', { name: /^unblock$/i })
        .click()
    ]);
    await expect(page.getByText('Player unblocked.')).toBeVisible();
    await expect(blocksPanel.locator('.relation-row').filter({ hasText: 'kaito' })).toHaveCount(0);

    // API access control: anonymous relation listing is rejected, and a
    // signed-in non-moderator cannot manage news (server-side privilege check).
    const anonymous = await fetch(`${API_BASE}/api/v2/friends`);
    expect(anonymous.status).toBe(401);
    const deniedStatus = await page.evaluate(async (token) => {
      const response = await fetch('/api/v2/mod/news', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-CSRF-Token': token },
        body: JSON.stringify({ title: 'Denied post', body: 'Denied', visible: true })
      });
      return response.status;
    }, csrf);
    expect(deniedStatus).toBe(403);
    await gotoReady(page, '/mod/news');
    await expect(page.getByText(/Moderator privilege required/i)).toBeVisible();
    expect(errors).toEqual([]);
  });

  test('moderator news management creates drafts, uploads safe artwork, publishes, renders safely and deletes', async ({
    page
  }) => {
    test.skip(
      !E2E_MOD_USER || !E2E_MOD_PASSWORD,
      'NAGOYA_E2E_MOD_USER / NAGOYA_E2E_MOD_PASSWORD not configured'
    );
    const errors = trackPageErrors(page);
    await loginAs(page, E2E_MOD_USER!, E2E_MOD_PASSWORD!, '/mod/news');
    await expect(page.locator('h1')).toHaveText('news management');
    await expect(page.getByRole('button', { name: /new post/i }).first()).toBeVisible();

    const suffix = Date.now().toString(36);
    const title = `E2E Milestone Notes ${suffix}`;
    const body = `# Safe Markdown ${suffix}\n\nThis is a **bold** update with <script>window.__xss=1</script> escaped.\n\n- first item\n- second item`;

    await page.getByRole('button', { name: /new post/i }).first().click();
    await page.fill('#news-title', title);
    await page.fill('#news-body', body);
    await expect(page.locator('.news-editor__preview .markdown-body')).toContainText('Safe Markdown');
    await expect(page.locator('.news-editor__preview script')).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { __xss?: number }).__xss)).toBeUndefined();

    const [createResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith('/api/v2/mod/news') && r.request().method() === 'POST'),
      page.getByRole('button', { name: /save draft/i }).click()
    ]);
    expect(createResponse.status()).toBe(201);
    const created = (await createResponse.json()) as { id: number; slug: string; visible: boolean; status: string };
    expect(created.visible).toBe(false);
    expect(created.status).toBe('draft');
    await expect(page.getByText('Draft saved.')).toBeVisible();
    await expect(page.locator('#news-slug')).toHaveValue(created.slug);

    // Artwork upload with progress + preview.
    const artworkResponsePromise = page.waitForResponse(
      (r) => r.url().endsWith(`/api/v2/mod/news/${created.id}/artwork`) && r.request().method() === 'POST'
    );
    await page.locator('#news-artwork-file').setInputFiles({
      name: 'artwork.png',
      mimeType: 'image/png',
      buffer: asset('artwork.png')
    });
    const artworkResponse = await artworkResponsePromise;
    expect(artworkResponse.status()).toBe(200);
    const artwork = (await artworkResponse.json()) as { artwork_url: string; artwork_thumb_url: string };
    expect(artwork.artwork_url).toMatch(/^\/api\/v2\/media\/\d+\/original$/);
    await expect(page.getByText('Artwork updated.')).toBeVisible();
    await expect(page.locator('.news-editor__art-preview img')).toHaveAttribute(
      'src',
      artwork.artwork_thumb_url
    );

    // Draft is still invisible publicly, but visible in admin list.
    const beforePublish = await apiJson<{ news_posts: { id: number }[] }>('/api/v2/news?limit=12');
    expect(beforePublish?.news_posts.some((post) => post.id === created.id)).toBe(false);

    // Publish from the editor.
    const [publishResponse] = await Promise.all([
      page.waitForResponse((r) => r.url().endsWith(`/api/v2/mod/news/${created.id}`) && r.request().method() === 'PUT'),
      page.getByRole('button', { name: /publish now/i }).click()
    ]);
    expect(publishResponse.status()).toBe(200);
    await expect(page.locator('.page-notice').filter({ hasText: /published\./i })).toBeVisible();

    const publicListing = await apiJson<{
      news_posts: { id: number; title: string; artwork_url?: string; artwork_thumb_url?: string }[];
    }>('/api/v2/news?limit=12');
    const listed = publicListing?.news_posts.find((post) => post.id === created.id);
    expect(listed?.title).toBe(title);
    expect(listed?.artwork_url).toBe(artwork.artwork_url);
    expect(listed?.artwork_thumb_url).toBe(artwork.artwork_thumb_url);

    // Public article renders artwork and escapes embedded HTML.
    await gotoReady(page, `/news/${created.id}`);
    await expect(page.locator('.article__title')).toHaveText(title);
    await expect(page.locator('.article__art img')).toHaveAttribute('src', artwork.artwork_url);
    await expect(page.locator('.markdown-body')).toContainText('Safe Markdown');
    await expect(page.locator('.markdown-body script')).toHaveCount(0);
    expect(await page.evaluate(() => (window as unknown as { __xss?: number }).__xss)).toBeUndefined();
    await expect(page.locator('.markdown-body')).toContainText('<script>window.__xss=1</script>');

    // Listing card shows artwork thumbnail.
    await gotoReady(page, '/news');
    const newsCard = page.locator('.news-card').filter({ hasText: title }).first();
    await expect(newsCard).toBeVisible();
    await expect(newsCard.locator('.news-card__art img')).toHaveAttribute(
      'src',
      artwork.artwork_thumb_url
    );

    // Delete in admin UI removes the post and unreferenced artwork.
    await gotoReady(page, '/mod/news');
    const row = page.locator('.news-admin-row').filter({ hasText: title }).first();
    await expect(row).toBeVisible();
    await row.getByRole('button', { name: /^delete$/i }).click();
    await Promise.all([
      page.waitForResponse((r) => r.url().endsWith(`/api/v2/mod/news/${created.id}`) && r.request().method() === 'DELETE'),
      row.getByRole('button', { name: /yes, delete/i }).click()
    ]);
    await expect(page.getByText(/deleted\.$/i)).toBeVisible();
    await expect(page.locator('.news-admin-row').filter({ hasText: title })).toHaveCount(0);
    const publicAfterDelete = await apiJson<{ news_posts: { id: number }[] }>('/api/v2/news?limit=12');
    expect(publicAfterDelete?.news_posts.some((post) => post.id === created.id)).toBe(false);
    const artworkAfterDelete = await page.request.get(artwork.artwork_url);
    expect(artworkAfterDelete.status()).toBe(404);

    expect(errors).toEqual([]);
  });
});
