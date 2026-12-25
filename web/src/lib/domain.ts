import type { RulesetMode, Score } from './api';

export interface RulesetInfo {
  id: RulesetMode;
  label: string;
  shortLabel: string;
  integer: number;
  icon: string;
}

export const RULESETS: RulesetInfo[] = [
  { id: 'osu', label: 'osu!', shortLabel: 'osu', integer: 0, icon: 'mode-osu' },
  { id: 'taiko', label: 'taiko', shortLabel: 'taiko', integer: 1, icon: 'mode-taiko' },
  { id: 'fruits', label: 'catch', shortLabel: 'catch', integer: 2, icon: 'mode-catch' },
  { id: 'mania', label: 'mania', shortLabel: 'mania', integer: 3, icon: 'mode-mania' }
];

export function rulesetInfo(mode: string | number | null | undefined): RulesetInfo {
  if (typeof mode === 'number') {
    return RULESETS.find((r) => r.integer === mode) ?? RULESETS[0];
  }
  if (mode === 'osu' || mode === 'taiko' || mode === 'fruits' || mode === 'mania') {
    return RULESETS.find((r) => r.id === mode) ?? RULESETS[0];
  }
  if (mode === 'catch') return RULESETS[2];
  return RULESETS[0];
}

export function rulesetLabel(mode: string | number | null | undefined): string {
  return rulesetInfo(mode).label;
}

export function rulesetIcon(mode: string | number | null | undefined): string {
  return rulesetInfo(mode).icon;
}

export function rulesetFromInteger(value: number): RulesetMode {
  return RULESETS.find((r) => r.integer === value)?.id ?? 'osu';
}

export function difficultyColor(stars: number): string {
  if (stars < 2.5) return '#4f9cf5';
  if (stars < 4) return '#4fd0ee';
  if (stars < 5.3) return '#7edc6b';
  if (stars < 6.5) return '#ecd257';
  if (stars < 7.5) return '#f79b5f';
  if (stars < 8.5) return '#ee788d';
  return '#b97fe0';
}

export function statusColor(status: string | null | undefined): string {
  const key = (status ?? '').toLowerCase();
  return (
    {
      ranked: '#a7ec5c',
      approved: '#a7ec5c',
      loved: '#ff86c8',
      qualified: '#67d5ff',
      pending: '#ffb45e',
      wip: '#b79cf2',
      graveyard: '#9aa4b5'
    }[key] ?? '#9aa4b5'
  );
}

export function statusLabel(status: string | null | undefined): string {
  const value = (status ?? 'unknown').replaceAll('_', ' ');
  return value.charAt(0).toUpperCase() + value.slice(1);
}

export type ModGroup = 'increase' | 'reduce' | 'auto' | 'other';

export const MOD_NAMES: Record<string, string> = {
  HD: 'Hidden',
  HR: 'Hard Rock',
  DT: 'Double Time',
  HT: 'Half Time',
  EZ: 'Easy',
  NF: 'No Fail',
  FL: 'Flashlight',
  AT: 'Auto',
  RX: 'Relax',
  NM: 'No Mod',
  SO: 'Spun Out',
  SD: 'Sudden Death',
  PF: 'Perfect',
  NC: 'Nightcore',
  DC: 'Daycore',
  AP: 'Autoplay',
  CL: 'Classic'
};

export const MOD_ICONS: Record<string, string> = {
  HD: 'eye-slash',
  HR: 'gem',
  DT: 'forward-fast',
  HT: 'hourglass-half',
  EZ: 'feather',
  NF: 'shield-halved',
  FL: 'lightbulb',
  AT: 'play',
  RX: 'face-smile',
  NM: 'minus',
  NC: 'forward-fast',
  DC: 'hourglass-half',
  SD: 'bolt',
  PF: 'check',
  SO: 'rotate',
  AP: 'play',
  CL: 'circle-dot'
};

export function modInfo(acronym: string): { group: ModGroup; color: string; icon: string; name: string } {
  const key = acronym.toUpperCase();
  const group: ModGroup =
    (
      {
        HD: 'increase',
        HR: 'increase',
        DT: 'increase',
        NC: 'increase',
        FL: 'increase',
        SD: 'increase',
        PF: 'increase',
        EZ: 'reduce',
        HT: 'reduce',
        DC: 'reduce',
        NF: 'reduce',
        SO: 'reduce',
        AT: 'auto',
        RX: 'auto',
        AP: 'auto'
      } as Record<string, ModGroup>
    )[key] ?? 'other';
  const color = {
    increase: '#f29a6a',
    reduce: '#8bd36f',
    auto: '#66c8ee',
    other: '#b79cf2'
  }[group];
  return {
    group,
    color,
    icon: MOD_ICONS[key] ?? 'ellipsis',
    name: MOD_NAMES[key] ?? key
  };
}

export function normalizeGrade(grade: string | null | undefined): string {
  const key = (grade ?? 'F').toUpperCase();
  if (key === 'X' || key === 'XH') return 'SS';
  if (key === 'SH') return 'S';
  return ['SS', 'S', 'A', 'B', 'C', 'D', 'F'].includes(key) ? key : 'F';
}

export const GRADE_META: Record<
  string,
  { color: string; text: string; icon: string; size: number; failed?: boolean }
> = {
  SS: { color: '#f6c84f', text: '#221a09', icon: 'crown', size: 14 },
  S: { color: '#4dd4e8', text: '#0e2226', icon: 'medal', size: 21 },
  A: { color: '#7fdd6a', text: '#112213', icon: 'shield-halved', size: 21 },
  B: { color: '#f2cf52', text: '#221c0d', icon: 'star', size: 21 },
  C: { color: '#f79a5e', text: '#24150b', icon: 'certificate', size: 20 },
  D: { color: '#f2727e', text: '#261012', icon: 'bolt', size: 20 },
  F: { color: '#95a1b5', text: '#f3f6fa', icon: 'ban', size: 21, failed: true }
};

export function scoreMods(score: Score): string[] {
  return (score.mods ?? []).map((m) => m.acronym).filter((a) => a && !a.startsWith('legacy:'));
}

export function hasLegacyMods(score: Score): boolean {
  return (score.mods ?? []).some((m) => m.acronym.startsWith('legacy:'));
}

export function isRulesetMode(value: string | null | undefined): value is RulesetMode {
  return value === 'osu' || value === 'taiko' || value === 'fruits' || value === 'mania';
}
