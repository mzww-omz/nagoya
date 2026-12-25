import type { Page } from '@playwright/test';

export const API_BASE = process.env.NAGOYA_E2E_API_BASE ?? 'http://127.0.0.1:8080';
export const WEB_BASE = process.env.NAGOYA_E2E_WEB_BASE ?? 'http://127.0.0.1:5173';

export async function apiJson<T>(path: string): Promise<T | null> {
  try {
    const response = await fetch(`${API_BASE}${path}`, { signal: AbortSignal.timeout(5000) });
    if (!response.ok) return null;
    return (await response.json()) as T;
  } catch {
    return null;
  }
}

/** Collect real JavaScript/page errors while ignoring expected HTTP 4xx resource logs. */
export function trackPageErrors(page: Page): string[] {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(`pageerror: ${error.message}`));
  page.on('console', (message) => {
    if (message.type() !== 'error') return;
    const text = message.text();
    if (text.includes('Failed to load resource: the server responded with a status of 4')) return;
    if (text.includes('SvelteKitError: Not found')) return;
    errors.push(`console: ${text}`);
  });
  return errors;
}

export async function gotoReady(page: Page, path: string): Promise<void> {
  await page.goto(path, { waitUntil: 'networkidle' });
  await page.waitForTimeout(250);
}

export function uniqueName(prefix: string): string {
  const suffix = `${Date.now().toString(36)}${Math.floor(Math.random() * 1000)}`.slice(-7);
  return `${prefix}${suffix}`.slice(0, 24);
}
