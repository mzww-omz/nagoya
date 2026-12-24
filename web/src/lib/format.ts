/** Formatting helpers (tabular numbers, durations, dates, labels). */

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
  if (!Number.isFinite(totalSeconds) || totalSeconds < 0) return '—';
  if (totalSeconds < 60) return `${Math.floor(totalSeconds)}s`;
  const days = Math.floor(totalSeconds / 86400);
  const hours = Math.floor((totalSeconds % 86400) / 3600);
  const minutes = Math.floor((totalSeconds % 3600) / 60);
  if (days > 0) return `${days}d ${String(hours).padStart(2, '0')}h`;
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  return `${minutes}m ${String(Math.floor(totalSeconds % 60)).padStart(2, '0')}s`;
}

/** Seconds → "3:24" (beatmap lengths). */
export function formatLength(totalSeconds: number | undefined | null): string {
  if (totalSeconds === undefined || totalSeconds === null) return '—';
  const rounded = Math.max(0, Math.round(totalSeconds));
  const minutes = Math.floor(rounded / 60);
  const seconds = rounded % 60;
  return `${minutes}:${String(seconds).padStart(2, '0')}`;
}

/** ISO timestamp → "2026-12-24" (date only). */
export function formatDate(iso: string | undefined | null): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toISOString().slice(0, 10);
}

/** ISO timestamp → "2026-12-24 02:33 UTC". */
export function formatDateTime(iso: string | undefined | null): string {
  if (!iso) return '—';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '—';
  return `${date.toISOString().slice(0, 16).replace('T', ' ')} UTC`;
}

/** Unix seconds → "2026-12-24 02:33 UTC". */
export function formatUnixDateTime(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return '—';
  return formatDateTime(new Date(seconds * 1000).toISOString());
}

/** Unix seconds → local time string for session tables. */
export function formatUnixLocal(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return '—';
  const date = new Date(seconds * 1000);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString('en-GB', {
    year: 'numeric',
    month: 'short',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit'
  });
}

/** Human label for the configured storage backend. */
export function storageLabel(storage: string | null | undefined): string {
  switch (storage) {
    case 'postgresql':
      return 'PostgreSQL';
    case 'in-memory':
    case 'memory':
      return 'In-memory';
    default:
      return storage ? humanize(storage) : 'Unknown';
  }
}

/** ISO timestamp → short relative age ("3h ago", "in 2d"). */
export function formatRelative(iso: string | undefined | null, nowMs = Date.now()): string {
  if (!iso) return '—';
  const ms = new Date(iso).getTime();
  if (Number.isNaN(ms)) return '—';
  const diff = ms - nowMs;
  const abs = Math.abs(diff);
  const units: [number, string][] = [
    [86_400_000, 'd'],
    [3_600_000, 'h'],
    [60_000, 'm']
  ];
  for (const [size, label] of units) {
    if (abs >= size) {
      const value = Math.round(abs / size);
      return diff < 0 ? `${value}${label} ago` : `in ${value}${label}`;
    }
  }
  return diff < 0 ? 'just now' : 'soon';
}

/** pp value → "1,234" (no decimals) or "—" when absent. */
export function formatPp(pp: number | null | undefined): string {
  if (pp === null || pp === undefined) return '—';
  return Math.round(pp).toLocaleString('en-US');
}

/** Star rating → "4.27★". */
export function formatStars(value: number | null | undefined): string {
  if (value === null || value === undefined) return '—';
  return `${value.toFixed(2)}★`;
}

export function rulesetLabel(mode: string | number | null | undefined): string {
  const key = String(mode ?? '');
  switch (key) {
    case '0':
    case 'osu':
      return 'osu!';
    case '1':
    case 'taiko':
      return 'taiko';
    case '2':
    case 'fruits':
    case 'catch':
      return 'catch';
    case '3':
    case 'mania':
      return 'mania';
    default:
      return key || '—';
  }
}

/** Status label for beatmapset / beatmap statuses. */
export function statusLabel(status: string | null | undefined): string {
  switch (status) {
    case 'ranked':
      return 'Ranked';
    case 'approved':
      return 'Approved';
    case 'qualified':
      return 'Qualified';
    case 'loved':
      return 'Loved';
    case 'pending':
      return 'Pending';
    case 'wip':
      return 'WIP';
    case 'graveyard':
      return 'Graveyard';
    default:
      return status ? status.charAt(0).toUpperCase() + status.slice(1) : 'Unknown';
  }
}

/** Tone token for a beatmap status pill. */
export function statusTone(status: string | null | undefined): 'accent' | 'ok' | 'warn' | 'danger' | 'gold' | 'muted' {
  switch (status) {
    case 'ranked':
    case 'approved':
      return 'ok';
    case 'qualified':
      return 'accent';
    case 'loved':
      return 'gold';
    case 'pending':
    case 'wip':
      return 'warn';
    case 'graveyard':
      return 'muted';
    default:
      return 'muted';
  }
}

/** CSS band for star ratings in difficulty indicators. */
export function difficultyBand(
  stars: number | null | undefined
): 'low' | 'mid' | 'high' | 'extreme' | 'max' {
  const value = stars ?? 0;
  if (value >= 6.5) return 'max';
  if (value >= 5.2) return 'extreme';
  if (value >= 4.0) return 'high';
  if (value >= 2.5) return 'mid';
  return 'low';
}

/** Grade rank marker class token (e.g. "SS", "S", "A"). */
export function gradeToken(rank: string | null | undefined): string {
  const upper = (rank ?? 'F').toUpperCase();
  if (upper === 'SSH' || upper === 'XH') return 'ss';
  if (upper === 'SS' || upper === 'X') return 'ss';
  if (upper === 'SH') return 's';
  if (upper === 'S') return 's';
  if (upper === 'A') return 'a';
  if (upper === 'B') return 'b';
  if (upper === 'C') return 'c';
  return 'd';
}

/** Display a grade rank as its concise visual token. */
export function gradeLabel(rank: string | null | undefined): string {
  const upper = (rank ?? 'F').toUpperCase();
  if (upper === 'XH' || upper === 'SH') return `S${upper === 'XH' ? 'S' : ''}`;
  if (upper === 'X') return 'SS';
  if (upper === 'SSH') return 'SS';
  if (upper === 'SS') return 'SS';
  return upper;
}

/** "best" → "Best"; generic fallback for enum-like values. */
export function humanize(value: string): string {
  return value
    .replace(/[_-]+/g, ' ')
    .replace(/\b\w/g, (char) => char.toUpperCase());
}
