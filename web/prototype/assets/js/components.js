import {
  beatmaps,
  currentUser,
  formatNumber,
  galleryTabs,
  getBeatmap,
  rulesets,
  sectionTabs
} from './fixtures.js';
import { FA_ICONS } from './icons.js';

const ICON_ALIASES = {
  search: 'magnifying-glass',
  menu: 'bars',
  close: 'xmark',
  'chevron-down': 'chevron-down',
  'chevron-left': 'chevron-left',
  'chevron-right': 'chevron-right',
  bell: 'bell',
  gallery: 'layer-group',
  user: 'user',
  settings: 'gear',
  logout: 'right-from-bracket',
  'mode-osu': 'circle-dot',
  'mode-taiko': 'drum',
  'mode-catch': 'apple-whole',
  'mode-mania': 'keyboard',
  crown: 'crown',
  medal: 'medal',
  'shield-halved': 'shield-halved',
  star: 'star',
  certificate: 'certificate',
  bolt: 'bolt',
  ban: 'ban'
};

export function icon(name, className = '') {
  const key = ICON_ALIASES[name] ?? name;
  const data = FA_ICONS[key];
  if (!data) return '';
  return `<svg class="icon ${className}" viewBox="${data.viewBox}" fill="currentColor" aria-hidden="true">${data.paths.map((d) => `<path d="${d}"/>`).join('')}</svg>`;
}

// Original Nagoya wordmark badge, styled in the circular community-site idiom.
export const NAGOYA_LOGO = `<svg class="nagoya-mark" viewBox="0 0 64 64" role="img" aria-label="nagoya">
  <circle cx="32" cy="32" r="29" fill="hsl(var(--hue) 25% 12% / .68)" stroke="currentColor" stroke-width="3.2"/>
  <text x="32" y="32.5" text-anchor="middle" dominant-baseline="central" fill="currentColor" font-family="Quicksand, ui-rounded, sans-serif" font-size="12.5" font-weight="700" letter-spacing="-0.2">nagoya</text>
</svg>`;

export function difficultyColor(stars) {
  if (stars < 2.5) return '#5a9ff0';
  if (stars < 4) return '#56c8e6';
  if (stars < 5.3) return '#7fd873';
  if (stars < 6.5) return '#e7cf62';
  if (stars < 7.5) return '#f09a67';
  if (stars < 8.5) return '#e87588';
  return '#b77dd6';
}

export function statusColor(status) {
  return {
    Ranked: '#9ee65a',
    Loved: '#ff8fc4',
    Qualified: '#66d3ff',
    Pending: '#ffb45e',
    WIP: '#b79cf2',
    Graveyard: '#9aa4b5'
  }[status] ?? '#9aa4b5';
}

export function statusBadge(status) {
  return `<span class="status-badge" style="--status-color:${statusColor(status)}">${status}</span>`;
}

export function modColor(acronym) {
  const group = {
    HD: 'increase',
    HR: 'increase',
    DT: 'increase',
    FL: 'increase',
    EZ: 'reduce',
    HT: 'reduce',
    NF: 'reduce',
    AT: 'auto',
    RX: 'auto'
  }[acronym] ?? 'other';
  const color = {
    increase: '#f29a6a',
    reduce: '#8bd36f',
    auto: '#66c8ee',
    other: '#b79cf2'
  }[group];
  return { group, color };
}

export function modChips(mods) {
  if (!mods.length) return '<span class="mod-chip mod-chip--nm" aria-label="No mods">NM</span>';
  return mods.map((mod) => {
    const { group, color } = modColor(mod);
    return `<span class="mod-chip" data-mod-group="${group}" style="--mod-color:${color}">${mod}</span>`;
  }).join('');
}

export function avatar(player, className = '') {
  return `<img class="avatar ${className}" src="assets/img/avatars/${player.avatar}.svg" alt="" width="64" height="64">`;
}

export function flag(player) {
  return `<img class="flag" src="assets/img/flags/${player.country.toLowerCase()}.svg" alt="${player.country}" title="${player.country}" width="21" height="16">`;
}

export function normalizeGrade(grade) {
  if (grade === 'X' || grade === 'XH') return 'SS';
  if (grade === 'S' || grade === 'SH') return 'S';
  return grade;
}

const GRADE_META = {
  SS: { color: '#f2c94c', text: '#201a0c', icon: 'crown', size: 14 },
  S: { color: '#53cfdf', text: '#102125', icon: 'medal', size: 21 },
  A: { color: '#8bd36f', text: '#122014', icon: 'shield-halved', size: 21 },
  B: { color: '#e8c455', text: '#201b0e', icon: 'star', size: 21 },
  C: { color: '#ee9862', text: '#22140c', icon: 'certificate', size: 20 },
  D: { color: '#e7737c', text: '#241012', icon: 'bolt', size: 20 },
  F: { color: '#8b96a8', text: '#e8edf3', icon: 'ban', size: 21, failed: true }
};

export function gradeMedal(grade) {
  const normalized = normalizeGrade(grade);
  const meta = GRADE_META[normalized] ?? GRADE_META.F;
  return `<span class="grade-medal grade-medal--${normalized.toLowerCase()}${meta.failed ? ' is-failed' : ''}" style="--grade-color:${meta.color};--grade-text:${meta.text};font-size:${meta.size}px" role="img" aria-label="Grade ${normalized}">
    <span class="grade-medal__letter">${normalized}</span>
    <span class="grade-medal__badge">${icon(meta.icon)}</span>
  </span>`;
}

export function beatmapCard(beatmap) {
  const dots = [...beatmap.difficulties]
    .sort((a, b) => a.stars - b.stars)
    .map((difficulty) => `<span class="beatmap-card__dot" style="--diff-color:${difficultyColor(difficulty.stars)}" title="${difficulty.name} · ${difficulty.stars.toFixed(2)}★"></span>`)
    .join('');
  const dotLabel = beatmap.difficulties.map((difficulty) => `${difficulty.name} ${difficulty.stars.toFixed(2)} stars`).join(', ');
  return `<article class="beatmap-card" tabindex="0" aria-label="${beatmap.title} by ${beatmap.artist}, mapped by ${beatmap.creator}">
    <div class="beatmap-card__backdrop" aria-hidden="true"><img src="assets/img/covers/${beatmap.cover}" alt=""></div>
    <div class="beatmap-card__cover-wrap">
      <img class="beatmap-card__cover" src="assets/img/covers/${beatmap.cover}" alt="${beatmap.coverAlt}" width="600" height="600">
    </div>
    <div class="beatmap-card__body">
      <div class="beatmap-card__titles">
        <h3 class="beatmap-card__title">${beatmap.title}</h3>
        <p class="beatmap-card__artist">by ${beatmap.artist}</p>
        <p class="beatmap-card__mapper">mapped by ${beatmap.creator}</p>
      </div>
      <div class="beatmap-card__meta">
        ${statusBadge(beatmap.status)}
        <span class="beatmap-card__mode" aria-label="osu!">${icon('mode-osu')}</span>
        <span class="beatmap-card__dots" role="img" aria-label="Difficulties: ${dotLabel}">${dots}</span>
      </div>
    </div>
  </article>`;
}

export function rankingRows(players) {
  return players.map((player) => `<tr class="ranking-row">
    <td class="ranking-row__rank">#${player.rank}</td>
    <td class="ranking-row__player">
      <span class="player-id">${flag(player)}${avatar(player)}<span class="player-id__name">${player.username}</span></span>
    </td>
    <td class="ranking-row__num ranking-row__num--secondary">${player.accuracy.toFixed(2)}%</td>
    <td class="ranking-row__num ranking-row__num--secondary">${formatNumber(player.playCount)}</td>
    <td class="ranking-row__num ranking-row__num--secondary">${formatNumber(player.rankedScore)}</td>
    <td class="ranking-row__num ranking-row__num--pp">${formatNumber(player.pp)}<span class="unit">pp</span></td>
  </tr>`).join('');
}

export function scoreRow(score) {
  const beatmap = getBeatmap(score.beatmapId);
  const normalized = normalizeGrade(score.grade);
  const diffColor = difficultyColor(score.stars);
  const failed = !score.passed;
  return `<article class="score-row${failed ? ' is-failed' : ''}">
    <div class="score-row__grade">${gradeMedal(normalized)}</div>
    <div class="score-row__main">
      <div class="score-row__title">${beatmap.title} <span class="score-row__diff" style="--diff-color:${diffColor}">[${score.difficulty}]</span></div>
      <div class="score-row__sub">
        ${icon(`mode-${score.mode}`)}
        <span>${beatmap.artist}</span>
        <span class="dot" aria-hidden="true"></span>
        <span>${score.date}</span>
      </div>
    </div>
    <div class="score-row__mods">${modChips(score.mods)}</div>
    <div class="score-row__stats">
      <span class="score-row__acc">${score.accuracy.toFixed(2)}%</span>
      <span class="score-row__pp">${failed ? 'Failed' : `${Math.round(score.pp)}<small>pp</small>`}</span>
    </div>
  </article>`;
}

export function galleryTabsHtml(activeId = 'navigation') {
  return galleryTabs.map((tab) => `<button class="header-tab${tab.id === activeId ? ' is-active' : ''}" type="button" role="tab" aria-selected="${tab.id === activeId}" data-gallery-tab="${tab.id}">${tab.label}</button>`).join('');
}

export function sectionTabsHtml(activeId = 'best') {
  return sectionTabs.map((tab) => `<button class="tab${tab.id === activeId ? ' is-active' : ''}" type="button" role="tab" aria-selected="${tab.id === activeId}" data-tab="${tab.id}">${tab.label}<span class="tab__count">${tab.count}</span></button>`).join('');
}

export function modeTabsHtml(activeId = 'osu') {
  return rulesets.map((ruleset) => `<button class="mode-tab${ruleset.id === activeId ? ' is-active' : ''}" type="button" role="tab" aria-selected="${ruleset.id === activeId}" data-mode="${ruleset.id}">${icon(`mode-${ruleset.id}`)}<span>${ruleset.label}</span></button>`).join('');
}

export function paginationPages(current, total) {
  const pages = [];
  if (current > 3) pages.push(1);
  if (current > 4) pages.push('ellipsis-start');
  for (let page = Math.max(current - 2, 1); page <= Math.min(current + 2, total); page += 1) pages.push(page);
  if (current + 2 < total - 1) pages.push('ellipsis-end');
  if (current + 2 < total) pages.push(total);
  return pages;
}

export function paginationHtml(current, total, compact = false) {
  const prevDisabled = current <= 1;
  const nextDisabled = current >= total;
  if (compact) {
    return `<nav class="pagination pagination--compact" aria-label="Pagination compact">
      <button class="page-btn page-btn--quick" type="button" data-page="${current - 1}"${prevDisabled ? ' disabled' : ''} aria-label="Previous page">${icon('chevron-left')}</button>
      <span class="pagination__status">page ${current} of ${total}</span>
      <button class="page-btn page-btn--quick" type="button" data-page="${current + 1}"${nextDisabled ? ' disabled' : ''} aria-label="Next page">${icon('chevron-right')}</button>
    </nav>`;
  }
  const pages = paginationPages(current, total).map((page) => {
    if (typeof page === 'string') return `<span class="pagination__ellipsis" aria-hidden="true">…</span>`;
    return `<button class="page-btn${page === current ? ' is-active' : ''}" type="button" data-page="${page}"${page === current ? ' aria-current="page"' : ''}>${page}</button>`;
  }).join('');
  return `<nav class="pagination" aria-label="Pagination">
    <button class="page-btn page-btn--quick" type="button" data-page="${current - 1}"${prevDisabled ? ' disabled' : ''}>${icon('chevron-left')}<span class="page-btn__label">prev</span></button>
    <div class="pagination__pages">${pages}</div>
    <button class="page-btn page-btn--quick" type="button" data-page="${current + 1}"${nextDisabled ? ' disabled' : ''}><span class="page-btn__label">next</span>${icon('chevron-right')}</button>
  </nav>`;
}

export function navHtml(active = 'beatmaps') {
  const links = [
    { id: 'home', label: 'home' },
    { id: 'beatmaps', label: 'beatmaps' },
    { id: 'rankings', label: 'rankings' },
    { id: 'community', label: 'community' },
    { id: 'help', label: 'help' }
  ];
  const linkHtml = links.map((link) => `<a class="nav-link${link.id === active ? ' is-active' : ''}" href="#" data-nav-theme="${link.id}"${link.id === active ? ' aria-current="page"' : ''}>${link.label}</a>`).join('');
  return `<header class="site-nav" aria-label="Global navigation">
    <div class="site-nav__inner">
      <a class="site-brand" href="#navigation" aria-label="Nagoya home">
        <span class="site-brand__mark">${NAGOYA_LOGO}</span>
      </a>
      <nav class="nav-links" aria-label="Primary">${linkHtml}</nav>
      <div class="site-nav__actions">
        <button class="nav-icon-btn nav-search-btn" type="button" aria-label="Search">${icon('search')}</button>
        <button class="nav-icon-btn nav-bell-btn" type="button" aria-label="Notifications">${icon('bell')}</button>
        <div class="nav-user">
          <button class="nav-user__trigger" type="button" data-user-toggle aria-expanded="false" aria-controls="user-menu" aria-label="Open account menu">
            ${avatar(currentUser)}
          </button>
          <div class="user-menu" id="user-menu" hidden>
            <div class="user-menu__head"><span class="user-menu__name">${currentUser.username}</span><span class="user-menu__meta">signed in · synthetic</span></div>
            <a class="user-menu__item" href="#navigation">${icon('user')}profile</a>
            <a class="user-menu__item" href="#navigation">${icon('settings')}settings</a>
            <a class="user-menu__item" href="#navigation">${icon('logout')}sign out</a>
          </div>
        </div>
        <button class="nav-toggle" type="button" data-nav-toggle aria-expanded="false" aria-controls="mobile-panel" aria-label="Open navigation">${icon('menu')}</button>
      </div>
    </div>
    <div class="mobile-panel" id="mobile-panel" hidden>
      <div class="mobile-panel__inner">
        <nav class="mobile-panel__links" aria-label="Mobile navigation">${links.map((link) => `<a class="mobile-panel__link${link.id === active ? ' is-active' : ''}" href="#" data-nav-theme="${link.id}">${link.label}</a>`).join('')}</nav>
        <div class="mobile-panel__user">${avatar(currentUser)}<span>${currentUser.username}</span><span class="mobile-panel__user-meta">${currentUser.country} · #${currentUser.rank}</span></div>
      </div>
    </div>
  </header>`;
}
