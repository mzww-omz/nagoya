import {
  beatmapsets,
  formatAccuracy,
  formatNumber,
  formatPp,
  getBeatmap,
  getPlayer,
  rulesets
} from './fixtures.js';

export const ICON_SPRITE = 'assets/img/icons.svg';
export const EMBLEM_SPRITE = 'assets/img/emblems.svg';

export function icon(name, className = '') {
  return `<svg class="icon ${className}" aria-hidden="true"><use href="${ICON_SPRITE}#icon-${name}"></use></svg>`;
}

export function emblem(player, size = 'md') {
  const style = `--emblem-bg:${player.emblemBg};--emblem-fg:${player.emblemFg};--emblem-accent:${player.emblemAccent}`;
  return `<span class="emblem emblem--${size}" style="${style}" aria-hidden="true"><svg viewBox="0 0 64 64"><use href="${EMBLEM_SPRITE}#emblem-${player.emblem}"></use></svg></span>`;
}

export function countryChip(code, name = '') {
  return `<span class="country-chip" title="${name || code}">${code}</span>`;
}

export function identity(player, options = {}) {
  const { size = 'md', showCountry = true, showState = false, href = null } = options;
  const name = href
    ? `<a class="identity__name" href="${href}">${player.username}</a>`
    : `<span class="identity__name">${player.username}</span>`;
  const state = showState
    ? `<span class="identity__state ${player.online ? 'is-online' : 'is-offline'}" title="${player.online ? 'Online' : 'Offline'}">${player.online ? 'Online' : 'Offline'}</span>`
    : '';
  const country = showCountry ? countryChip(player.country, player.countryName) : '';
  return `<span class="identity identity--${size}">${emblem(player, size)}<span class="identity__text">${name}${state}</span>${country}</span>`;
}

export function normalizeGrade(grade) {
  const map = {
    XH: { label: 'SS', silver: true },
    X: { label: 'SS', silver: false },
    SH: { label: 'S', silver: true },
    S: { label: 'S', silver: false },
    A: { label: 'A', silver: false },
    B: { label: 'B', silver: false },
    C: { label: 'C', silver: false },
    D: { label: 'D', silver: false },
    F: { label: 'F', silver: false }
  };
  return map[grade] ?? { label: grade, silver: false };
}

export function grade(rank, size = 'md') {
  const { label, silver } = normalizeGrade(rank);
  const gradeKey = label === 'SS' ? 'ss' : label.toLowerCase();
  return `<span class="grade grade--${gradeKey} grade--${size}${silver ? ' grade--silver' : ''}" title="Grade ${label}">${label}</span>`;
}

export function mods(list) {
  if (!list || list.length === 0) return '<span class="mods mods--none">NM</span>';
  return `<span class="mods">${list.map((mod) => `<span class="mod">${mod}</span>`).join('')}</span>`;
}

export function statusStamp(status) {
  return `<span class="stamp stamp--${status.toLowerCase()}">${status}</span>`;
}

export function modeMeta(mode) {
  return rulesets.find((ruleset) => ruleset.id === mode) ?? rulesets[0];
}

export function modeBadge(mode, showLabel = false) {
  const meta = modeMeta(mode);
  return `<span class="mode-badge mode-badge--${mode}">${icon(meta.icon)}${showLabel ? `<span>${meta.label}</span>` : '<span class="sr-only">' + meta.label + '</span>'}</span>`;
}

export function difficultyBand(stars) {
  if (stars < 3) return 'easy';
  if (stars < 5) return 'normal';
  if (stars < 6.5) return 'hard';
  if (stars < 8) return 'insane';
  return 'expert';
}

export function difficultyChip(difficulty) {
  const band = difficultyBand(difficulty.stars);
  return `<span class="diff-chip diff-chip--${band}" title="${difficulty.name}, ${difficulty.stars.toFixed(1)} stars">${icon('spark')}<span class="diff-chip__name">${difficulty.name}</span><span class="diff-chip__stars">${difficulty.stars.toFixed(1)}</span></span>`;
}

export function difficultyIndicator(difficulty, showName = true) {
  const band = difficultyBand(difficulty.stars);
  const filled = Math.max(1, Math.min(5, Math.ceil(difficulty.stars / 2)));
  const ticks = Array.from({ length: 5 }, (_, index) => `<span class="${index < filled ? 'is-filled' : ''}"></span>`).join('');
  return `<span class="difficulty-indicator difficulty-indicator--${band}">
    <span class="difficulty-indicator__top">${icon('spark')}<span class="difficulty-indicator__stars">${difficulty.stars.toFixed(1)}</span>${showName ? `<span class="difficulty-indicator__name">${difficulty.name}</span>` : ''}</span>
    <span class="difficulty-indicator__ticks" aria-hidden="true">${ticks}</span>
  </span>`;
}

export function beatRail(count = 18, on = 6) {
  return `<span class="beat-rail" aria-hidden="true">${Array.from({ length: count }, (_, index) => `<span${index < on ? ' class="is-on"' : ''}></span>`).join('')}</span>`;
}

export function beatmapCard(set, options = {}) {
  const { featured = false, stack = false } = options;
  const diffs = set.difficulties.map(difficultyChip).join('');
  const modes = set.modes.map((mode) => modeBadge(mode)).join('');
  return `<article class="beatmap-card${featured ? ' beatmap-card--featured' : ''}${stack ? ' beatmap-card--stack' : ''}" id="set-${set.id}" data-set="${set.id}">
    <a class="beatmap-card__cover" href="beatmaps.html#set-${set.id}" aria-label="Open ${set.title}">
      <img src="assets/img/covers/${set.cover}.svg" alt="" loading="lazy" width="640" height="400">
      <span class="beatmap-card__index">#${String(set.id).slice(2)}</span>
      ${featured ? `<span class="beatmap-card__flag">${icon('spark')} Pick of the week</span>` : ''}
    </a>
    <div class="beatmap-card__body">
      <div class="beatmap-card__top">
        ${statusStamp(set.status)}
        <span class="beatmap-card__modes">${modes}</span>
      </div>
      <h3 class="beatmap-card__title"><a href="beatmaps.html#set-${set.id}">${set.title}</a></h3>
      <p class="beatmap-card__artist">by <strong>${set.artist}</strong> <span aria-hidden="true">·</span> mapped by <a class="inline-link" href="player.html">${set.creator}</a></p>
      <div class="beatmap-card__meta">
        <span>${icon('metronome')}${set.bpm} BPM</span>
        <span>${icon('length')}${set.length}</span>
        <span>${set.difficulties.length} difficulties</span>
      </div>
      ${featured ? `<p class="beatmap-card__note">A 174 BPM orbit of clean streams and one very rude slider. Four difficulties, one restless pulse.</p>` : ''}
      <div class="beatmap-card__diffs">${diffs}</div>
      ${featured ? `<div class="featured-grades"><span class="featured-grades__label">Top grades this week</span><span class="featured-grades__stamps">${grade('X', 'sm')}${grade('S', 'sm')}${grade('A', 'sm')}</span></div>` : ''}
      ${featured ? `<div class="feature-actions"><a class="btn btn--accent btn--lg" href="beatmaps.html#set-${set.id}">Open beatmap${icon('arrow-right')}</a><a class="btn btn--outline btn--lg" href="rankings.html">See leaderboards</a></div>` : ''}
    </div>
  </article>`;
}

export function scoreRow(score, options = {}) {
  const { showPlayer = false, compact = false } = options;
  const set = getBeatmap(score.beatmapId);
  const player = getPlayer(score.player);
  const playerBlock = showPlayer
    ? `<div class="score-row__player">${identity(player, { size: 'sm', showCountry: true })}</div>`
    : '';
  return `<article class="score-row${compact ? ' score-row--compact' : ''}${score.passed ? '' : ' score-row--failed'}${showPlayer ? ' score-row--with-player' : ''}">
    <div class="score-row__grade">${grade(score.grade)}</div>
    <div class="score-row__main">
      <a class="score-row__title" href="beatmaps.html#set-${set.id}">${set.title} <span class="score-row__diff">[${score.difficulty}]</span></a>
      <div class="score-row__sub">
        ${modeBadge(score.mode)}
        <span class="score-row__stars">${score.stars.toFixed(1)}★</span>
        ${mods(score.mods)}
        <span class="score-row__date">${score.dateLabel}</span>
      </div>
    </div>
    ${playerBlock}
    <div class="score-row__numbers">
      <div class="score-row__metric score-row__metric--acc">
        <span class="metric-label">Accuracy</span>
        <span class="metric-value">${formatAccuracy(score.accuracy)}</span>
      </div>
      <div class="score-row__metric score-row__metric--pp">
        <span class="metric-label">${score.passed ? 'PP' : 'Result'}</span>
        <span class="metric-value">${score.passed ? formatPp(score.pp) : 'Failed'}</span>
      </div>
      <div class="score-row__metric score-row__metric--score">
        <span class="metric-label">Score</span>
        <span class="metric-value">${formatNumber(score.score)}</span>
      </div>
    </div>
  </article>`;
}

export function rankingRow(player, options = {}) {
  const { sort = 'performance', country = 'ALL' } = options;
  const scoreEmphasis = sort === 'score';
  return `<tr class="ranking-row" data-player="${player.id}">
    <td class="ranking-row__rank"><span class="rank-number">${player.rank}</span></td>
    <td class="ranking-row__player">${identity(player, { size: 'sm', showCountry: false, showState: false, href: player.username === 'mizu' ? 'player.html' : null })}${countryChip(player.country, player.countryName)}</td>
    <td class="ranking-row__num ranking-row__num--dim">${formatAccuracy(player.accuracy)}</td>
    <td class="ranking-row__num ranking-row__num--dim">${formatNumber(player.playCount)}</td>
    <td class="ranking-row__num ranking-row__num--score${scoreEmphasis ? ' is-sorted' : ''}">${formatNumber(player.rankedScore)}</td>
    <td class="ranking-row__num ranking-row__num--pp${scoreEmphasis ? '' : ' is-sorted'}">${formatNumber(player.pp)}<span class="unit">pp</span></td>
  </tr>`;
}

export function pagination(options = {}) {
  const { page = 1, totalPages = 12, label = 'Pagination', compact = false } = options;
  const pages = compact ? [] : [1, 2, 3, 4, 5];
  const pageButtons = pages
    .map((number) => `<button class="page-btn${number === page ? ' is-active' : ''}" type="button" data-page="${number}"${number === page ? ' aria-current="page"' : ''}>${number}</button>`)
    .join('');
  return `<nav class="pagination" aria-label="${label}">
    <button class="page-btn page-btn--arrow" type="button" data-page="${Math.max(1, page - 1)}"${page === 1 ? ' disabled' : ''} aria-label="Previous page">${icon('chevron-left')}</button>
    ${pageButtons || `<span class="pagination__current">Page ${page}</span>`}
    ${compact ? '' : `<span class="pagination__ellipsis" aria-hidden="true">…</span><button class="page-btn" type="button" data-page="${totalPages}">${totalPages}</button>`}
    <button class="page-btn page-btn--arrow" type="button" data-page="${Math.min(totalPages, page + 1)}"${page === totalPages ? ' disabled' : ''} aria-label="Next page">${icon('chevron-right')}</button>
  </nav>`;
}

export function searchIndex() {
  return {
    beatmapsets,
    players: [
      'sora_drift', 'kuroame', 'tidal.rin', 'hana.exe', 'nori_pop',
      'velvet_tempo', 'pixel_garden', 'aoi_loop', 'mochi_circuit', 'mizu'
    ].map(getPlayer)
  };
}
