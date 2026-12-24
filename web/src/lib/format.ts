/** Formatting helpers (tabular numbers, durations, dates). */

/** 1234567 → "1,234,567". */
export function formatNumber(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—';
  return value.toLocaleString('en-US');
}

/** 0.9823 → "98.23%" (input is a 0–1 ratio). */
export function formatPercent(ratio: number | null | undefined, digits = 2): string {
  if (ratio === null || ratio === undefined) return '—';
  return `${(ratio * 100).toFixed(digits)}%`;
}

/** 98.23 → "98.23%" (input is already a 0–100 percentage). */
export function formatPercent100(value: number | null | undefined, digits = 2): string {
  if (value === null || value === undefined) return '—';
  return `${value.toFixed(digits)}%`;
}

/** Seconds → "2h 05m" / "45s". */
export function formatDuration(totalSeconds: number): string {
  if (totalSeconds < 60) return `${totalSeconds}s`;
  const hours = Math.floor(totalSeconds / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  return `${minutes}m ${String(totalSeconds % 60).padStart(2, '0')}s`;
}

/** Seconds → "3:24" (beatmap lengths). */
export function formatLength(totalSeconds: number | undefined): string {
  if (totalSeconds === undefined) return '—';
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = Math.round(totalSeconds % 60);
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/** ISO timestamp → "2026-12-24" (date only). */
export function formatDate(iso: string | undefined): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toISOString().slice(0, 10);
}

/** ISO timestamp → "2026-12-24 02:33 UTC". */
export function formatDateTime(iso: string | undefined): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  return `${date.toISOString().slice(0, 16).replace('T', ' ')} UTC`;
}

/** pp value → "1,234" (no decimals) or "—" when absent. */
export function formatPp(pp: number | null | undefined): string {
  if (pp === null || pp === undefined) return '—';
  return Math.round(pp).toLocaleString('en-US');
}
