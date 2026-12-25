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

/** ISO timestamp → short relative-ish date label (e.g. "2 days ago"). */
export function formatRelative(iso: string | undefined): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  const seconds = Math.round((Date.now() - date.getTime()) / 1000);
  if (seconds < 60) return 'just now';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.round(hours / 24);
  if (days < 30) return `${days}d ago`;
  return formatDate(iso);
}

/** Unix seconds → localized date + time (session listings). */
export function formatUnix(unix: number | null | undefined): string {
  if (unix === null || unix === undefined) return '—';
  const date = new Date(unix * 1000);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit'
  });
}

/** Unix seconds → YYYY-MM-DD. */
export function formatUnixDate(unix: number | null | undefined): string {
  if (unix === null || unix === undefined) return '—';
  return new Date(unix * 1000).toISOString().slice(0, 10);
}

/** Strip common markdown syntax for compact previews. */
export function plainPreview(text: string | null | undefined, max = 220): string {
  if (!text) return '';
  const plain = text
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/!\[[^\]]*\]\([^)]*\)/g, ' ')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[#>*_~-]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  return plain.length > max ? `${plain.slice(0, max - 1).trimEnd()}…` : plain;
}

/** Fixed decimals, or em dash. */
export function formatFixed(value: number | null | undefined, digits = 2): string {
  if (value === null || value === undefined || Number.isNaN(value)) return '—';
  return value.toFixed(digits);
}
