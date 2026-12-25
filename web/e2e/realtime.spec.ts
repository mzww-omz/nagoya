import { test, expect } from '@playwright/test';
import { gotoReady, trackPageErrors } from './helpers';

const E2E_USER = process.env.NAGOYA_E2E_USER;
const E2E_PASSWORD = process.env.NAGOYA_E2E_PASSWORD;

/**
 * v0.11.0 browser realtime verification: a real browser context
 * (ambient HttpOnly cookie + same-origin Origin header) upgrades to
 * /api/v2/realtime/ws and receives the authoritative snapshot frame.
 * The Rust integration suite (crates/nagoya-lazer-gateway/tests/
 * realtime.rs) covers the protocol edge cases; this test verifies the
 * browser-facing transport end to end.
 */
test('browser realtime socket authenticates by cookie and delivers the snapshot', async ({ page }) => {
  test.skip(!E2E_USER || !E2E_PASSWORD, 'NAGOYA_E2E_USER / NAGOYA_E2E_PASSWORD not configured');
  const errors = trackPageErrors(page);

  // Log in through the real login page so the HttpOnly session cookie
  // is set by the backend.
  await gotoReady(page, `/login?next=${encodeURIComponent('/')}`);
  await page.fill('#login-username', E2E_USER!);
  await page.fill('#login-password', E2E_PASSWORD!);
  await page.getByRole('button', { name: /^log in$/i }).click();
  await page.waitForURL((url) => !url.pathname.startsWith('/login'));

  const result = await page.evaluate(async () => {
    const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url = `${protocol}//${location.host}/api/v2/realtime/ws`;
    return await new Promise<{ ok: boolean; event?: string; unread?: number; error?: string }>(
      (resolve) => {
        const timer = setTimeout(() => resolve({ ok: false, error: 'timeout' }), 8000);
        try {
          const socket = new WebSocket(url);
          socket.onopen = () => {
            // Connection upgraded with the ambient session cookie.
          };
          socket.onmessage = (message) => {
            try {
              const parsed = JSON.parse(String(message.data)) as {
                event?: string;
                data?: { unread_count?: number };
              };
              if (parsed.event === 'snapshot') {
                clearTimeout(timer);
                const unread = parsed.data?.unread_count;
                socket.close();
                resolve({ ok: true, event: parsed.event, unread });
              }
            } catch {
              /* ignore malformed frames */
            }
          };
          socket.onerror = () => {
            clearTimeout(timer);
            resolve({ ok: false, error: 'socket error' });
          };
          socket.onclose = (close) => {
            clearTimeout(timer);
            resolve({ ok: false, error: `closed ${close.code}` });
          };
        } catch (err) {
          clearTimeout(timer);
          resolve({ ok: false, error: String(err) });
        }
      }
    );
  });

  expect(result.ok, `realtime snapshot failed: ${result.error}`).toBe(true);
  expect(result.event).toBe('snapshot');
  expect(typeof result.unread).toBe('number');
  expect(errors).toEqual([]);
});
