import {
  beatmaps,
  currentUser,
  formatNumber,
  galleryTabs,
  getBeatmap,
  rulesets,
  sectionTabs
} from './fixtures.js';

const ICONS = {
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 4.5 4.5"/>',
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  'chevron-left': '<path d="m14 6-6 6 6 6"/>',
  'chevron-right': '<path d="m10 6 6 6-6 6"/>',
  bell: '<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15Z"/><path d="M10 21h4"/>',
  gallery: '<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M8 9h8M8 12.5h8M8 16h4"/>',
  settings: '<path d="M4 8h10M18 8h2M4 16h2M10 16h10"/><circle cx="16" cy="8" r="2"/><circle cx="8" cy="16" r="2"/>',
  logout: '<path d="M10 5H5v14h5M14 8l4 4-4 4M18 12H9"/>',
  'mode-osu': '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.4"/>',
  'mode-taiko': '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.5"/><path d="M4.5 4.5 8.5 8.5M19.5 4.5l-4 4"/>',
  'mode-catch': '<path d="M12 8c3-4 7-2 7 3 0 4-3 8-5 8-1 0-1.5-.5-2-.5s-1 .5-2 .5c-2 0-5-4-5-8 0-5 4-7 7-3Z"/><path d="M12 8c0-2 1-4 3-5"/>',
  'mode-mania': '<path d="M6 5v14M10 5v14M14 5v14M18 5v14"/>'
};

export function icon(name, className = '') {
  return `<svg class="icon ${className}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] ?? ''}</svg>`;
}

export const NAGOYA_LOGO = `<svg class="nagoya-mark" viewBox="0 0 48 48" aria-hidden="true">
  <rect x="3" y="3" width="42" height="42" rx="14" fill="currentColor" fill-opacity=".14" stroke="currentColor" stroke-opacity=".72" stroke-width="2.4"/>
  <path d="M15 33V15l18 18V15" fill="none" stroke="currentColor" stroke-width="4.4" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="33" cy="33" r="3.4" fill="var(--h1)"/>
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
  return `<img class="avatar ${className}" src="assets/img/avatars/${player.avatar}.svg" alt="" width="40" height="40">`;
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
  SS: { color: '#f2c94c', text: '#1b1a14', size: 13.5, shape: 'star' },
  S: { color: '#53cfdf', text: '#102125', size: 22, shape: 'circle' },
  A: { color: '#8bd36f', text: '#122014', size: 21, shape: 'shield' },
  B: { color: '#e8c455', text: '#201b0e', size: 21, shape: 'diamond' },
  C: { color: '#ee9862', text: '#22140c', size: 21, shape: 'hex' },
  D: { color: '#e7737c', text: '#241012', size: 16, shape: 'triangle' },
  F: { color: '#8b96a8', text: '#e3e8ef', size: 21, shape: 'broken' }
};

function gradeShape(shape, color) {
  const fill = `fill="${color}" stroke="rgba(15,18,24,.28)" stroke-width="1.4"`;
  if (shape === 'star') {
    return `<path d="M24 2.5l4.7 6.2 7.4-2.1 1.6 7.5 7.3 2.8-2.7 7.2 3.8 6.7-6.3 4.3-.1 7.6-7.6.4-4.6 6.1-6.9-3.3-7.1 2.6-3.1-7-7.2-2.1 1.6-7.4L2.9 24l6.3-4.6-1.6-7.5 7.2-1.5L17 2.8l7 2.9Z" ${fill}/><circle cx="24" cy="24" r="17.6" fill="none" stroke="rgba(15,18,24,.26)" stroke-width="1.2"/>`;
  }
  if (shape === 'shield') {
    return `<path d="M24 3.5c5 2.4 10.4 3.7 17 4v12.2c0 10-6.4 17.3-17 22.8C13.4 37 7 29.7 7 19.7V7.5c6.6-.3 12-1.6 17-4Z" ${fill}/><path d="M24 9c3.4 1.4 6.9 2.4 11 2.8v7.8c0 6.8-4 11.9-11 16.1-7-4.2-11-9.3-11-16.1v-7.8c4.1-.4 7.6-1.4 11-2.8Z" fill="rgba(255,255,255,.2)"/>`;
  }
  if (shape === 'diamond') {
    return `<rect x="11.8" y="11.8" width="24.4" height="24.4" rx="5" transform="rotate(45 24 24)" ${fill}/><rect x="16.2" y="16.2" width="15.6" height="15.6" rx="3" transform="rotate(45 24 24)" fill="none" stroke="rgba(15,18,24,.2)" stroke-width="1.2"/>`;
  }
  if (shape === 'hex') {
    return `<path d="M15.2 4.8h17.6L44.5 24 32.8 43.2H15.2L3.5 24Z" ${fill}/><path d="M17.5 9h13L40 24 30.5 39h-13L8 24Z" fill="none" stroke="rgba(15,18,24,.18)" stroke-width="1.2"/>`;
  }
  if (shape === 'triangle') {
    return `<path d="M24 5 44.2 39.6a3.6 3.6 0 0 1-3.1 5.4H6.9a3.6 3.6 0 0 1-3.1-5.4Z" ${fill}/>`;
  }
  if (shape === 'broken') {
    return `<circle cx="24" cy="24" r="19.5" fill="none" stroke="${color}" stroke-width="4.6" stroke-dasharray="6 4.8" stroke-linecap="round"/><circle cx="24" cy="24" r="13.5" fill="${color}" fill-opacity=".24"/>`;
  }
  return `<circle cx="24" cy="24" r="21" ${fill}/><circle cx="24" cy="24" r="16" fill="none" stroke="rgba(15,18,24,.2)" stroke-width="1.2"/>`;
}

export function gradeMedal(grade) {
  const normalized = normalizeGrade(grade);
  const meta = GRADE_META[normalized] ?? GRADE_META.F;
  const y = meta.shape === 'triangle' ? 31 : meta.shape === 'star' ? 24.8 : 25;
  return `<svg class="grade-medal grade-medal--${normalized.toLowerCase()}${normalized === 'F' ? ' is-failed' : ''}" viewBox="0 0 48 48" role="img" aria-label="Grade ${normalized}">
    ${gradeShape(meta.shape, meta.color)}
    <text x="24" y="${y}" text-anchor="middle" dominant-baseline="central" font-size="${meta.size}" font-weight="700" fill="${meta.text}">${normalized}</text>
  </svg>`;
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
      <a class="site-brand" href="#navigation" aria-label="Nagoya">
        <span class="site-brand__mark" aria-hidden="true">${NAGOYA_LOGO}</span>
        <span class="site-brand__name">nagoya</span>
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
            <a class="user-menu__item" href="#navigation">${icon('gallery')}profile</a>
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
