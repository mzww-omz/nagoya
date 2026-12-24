import {
  beatmaps,
  currentUser,
  formatNumber,
  getBeatmap,
  rulesets,
  sectionTabs,
  themes
} from './fixtures.js';

const ICONS = {
  search: '<circle cx="10.5" cy="10.5" r="6.5"/><path d="m15.5 15.5 4.5 4.5"/>',
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
  'chevron-down': '<path d="m6 9 6 6 6-6"/>',
  'chevron-left': '<path d="m14 6-6 6 6 6"/>',
  'chevron-right': '<path d="m10 6 6 6-6 6"/>',
  bell: '<path d="M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15Z"/><path d="M10 21h4"/>',
  home: '<path d="m4 11 8-7 8 7v9H4Z"/><path d="M9.5 20v-6h5v6"/>',
  beatmaps: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M8 9h8M8 13h8M8 17h4"/>',
  rankings: '<path d="M5 19v-6M12 19V5M19 19V11"/>',
  community: '<circle cx="9" cy="9" r="3"/><path d="M3.5 20c.6-3.2 2.4-5 5.5-5s4.9 1.8 5.5 5"/><circle cx="16.5" cy="8" r="2.5"/><path d="M15.5 14.5c2.6.2 4.2 1.8 4.8 4.5"/>',
  help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.2a2.7 2.7 0 1 1 4.4 2.1c-.9.7-1.6 1.2-1.6 2.2"/><circle cx="12.3" cy="16.8" r=".9" fill="currentColor" stroke="none"/>',
  'mode-osu': '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.4"/>',
  'mode-taiko': '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.5"/><path d="M4.5 4.5 8.5 8.5M19.5 4.5l-4 4"/>',
  'mode-catch': '<path d="M12 8c3-4 7-2 7 3 0 4-3 8-5 8-1 0-1.5-.5-2-.5s-1 .5-2 .5c-2 0-5-4-5-8 0-5 4-7 7-3Z"/><path d="M12 8c0-2 1-4 3-5"/>',
  'mode-mania': '<path d="M6 5v14M10 5v14M14 5v14M18 5v14"/>',
  settings: '<path d="M4 8h10M18 8h2M4 16h2M10 16h10"/><circle cx="16" cy="8" r="2"/><circle cx="8" cy="16" r="2"/>',
  logout: '<path d="M10 5H5v14h5M14 8l4 4-4 4M18 12H9"/>'
};

export function icon(name, className = '') {
  return `<svg class="icon ${className}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] ?? ''}</svg>`;
}

export function difficultyColor(stars) {
  if (stars < 2.5) return '#6ba7e8';
  if (stars < 4) return '#62c1c9';
  if (stars < 5.3) return '#7fca86';
  if (stars < 6.5) return '#dfc35f';
  if (stars < 7.5) return '#e38a62';
  if (stars < 8.5) return '#de7784';
  return '#ad86dd';
}

export function normalizeGrade(grade) {
  if (grade === 'X' || grade === 'XH') return 'SS';
  if (grade === 'S' || grade === 'SH') return 'S';
  return grade;
}

export function gradeColor(grade) {
  const normalized = normalizeGrade(grade);
  return {
    SS: '#e9c46a',
    S: '#5ec8d8',
    A: '#7ac77a',
    B: '#e6c15a',
    C: '#e08b5a',
    D: '#d96b6b',
    F: '#9aa4b5'
  }[normalized] ?? '#9aa4b5';
}

export function statusColor(status) {
  return {
    Ranked: '#7fca86',
    Loved: '#d98492',
    Qualified: '#6ba7e8',
    Pending: '#d9a05b',
    WIP: '#ad86dd',
    Graveyard: '#8b96a8'
  }[status] ?? '#8b96a8';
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
    increase: '#e38a62',
    reduce: '#7fca86',
    auto: '#6ba7e8',
    other: '#ad86dd'
  }[group];
  return { group, color };
}

const AVATAR_PATTERNS = {
  dot: '<circle cx="12" cy="12" r="4" fill="currentColor"/>',
  half: '<path d="M4 20a8 8 0 0 1 16 0Z" fill="currentColor"/>',
  arc: '<path d="M5 16a8 8 0 0 1 14-5" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"/><circle cx="7" cy="17" r="2.5" fill="currentColor"/>',
  ring: '<circle cx="12" cy="12" r="6" fill="none" stroke="currentColor" stroke-width="3"/><circle cx="12" cy="12" r="2" fill="currentColor"/>',
  bars: '<path d="M7 8v8M12 6v12M17 9v6" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"/>',
  diamond: '<path d="M12 5l7 7-7 7-7-7Z" fill="currentColor"/>'
};

export function avatar(player, className = '') {
  return `<span class="avatar ${className}" style="--avatar-color:${player.color}" aria-hidden="true"><svg viewBox="0 0 24 24">${AVATAR_PATTERNS[player.avatar] ?? AVATAR_PATTERNS.dot}</svg></span>`;
}

export function statusLabel(status) {
  return `<span class="status" style="--status-color:${statusColor(status)}"><span class="status__dot" aria-hidden="true"></span>${status}</span>`;
}

export function modChips(mods) {
  if (!mods.length) return '';
  return mods.map((mod) => {
    const { group, color } = modColor(mod);
    return `<span class="mod-chip" data-mod-group="${group}" style="--mod-color:${color}">${mod}</span>`;
  }).join('');
}

export function difficultyBadge(difficulty) {
  return `<span class="diff-badge" style="--diff-color:${difficultyColor(difficulty.stars)}"><span class="diff-badge__stars">${difficulty.stars.toFixed(2)}★</span><span class="diff-badge__name">${difficulty.name}</span></span>`;
}

export function beatmapCard(beatmap) {
  const stars = beatmap.difficulties.map((difficulty) => difficulty.stars);
  const minStars = Math.min(...stars);
  const maxStars = Math.max(...stars);
  const dots = [...beatmap.difficulties]
    .sort((a, b) => a.stars - b.stars)
    .map((difficulty) => `<span class="beatmap-card__dot" style="--diff-color:${difficultyColor(difficulty.stars)}" title="${difficulty.name} · ${difficulty.stars.toFixed(2)}★"></span>`)
    .join('');
  return `<article class="beatmap-card" tabindex="0" aria-label="${beatmap.title} by ${beatmap.artist}, mapped by ${beatmap.creator}">
    <div class="beatmap-card__preview" aria-hidden="true">
      <div class="beatmap-card__mode">${icon(`mode-${beatmap.mode}`)}<span>osu!</span></div>
      <div class="beatmap-card__dots">${dots}</div>
      <div class="beatmap-card__range">${minStars.toFixed(1)}–${maxStars.toFixed(1)}★</div>
    </div>
    <div class="beatmap-card__body">
      <div class="beatmap-card__top">
        ${statusLabel(beatmap.status)}
        <span class="beatmap-card__tempo">${beatmap.bpm} BPM <span aria-hidden="true">·</span> ${beatmap.length}</span>
      </div>
      <h3 class="beatmap-card__title">${beatmap.title}</h3>
      <p class="beatmap-card__artist">${beatmap.artist} <span aria-hidden="true">·</span> mapped by <strong>${beatmap.creator}</strong></p>
      <div class="beatmap-card__diffs">${beatmap.difficulties.map(difficultyBadge).join('')}</div>
    </div>
  </article>`;
}

export function rankingRows(players) {
  return players.map((player) => `<tr class="ranking-row">
    <td class="ranking-row__rank">${player.rank}</td>
    <td class="ranking-row__player">
      <span class="player-id">${avatar(player)}<span class="player-id__name">${player.username}</span><span class="player-id__country">${player.country}</span></span>
    </td>
    <td class="ranking-row__num col-secondary">${player.accuracy.toFixed(2)}%</td>
    <td class="ranking-row__num col-secondary">${formatNumber(player.playCount)}</td>
    <td class="ranking-row__num col-score">${formatNumber(player.rankedScore)}</td>
    <td class="ranking-row__num ranking-row__num--sorted">${formatNumber(player.pp)}<span class="unit">pp</span></td>
  </tr>`).join('');
}

export function scoreRow(score) {
  const beatmap = getBeatmap(score.beatmapId);
  const grade = normalizeGrade(score.grade);
  const color = gradeColor(score.grade);
  const diffColor = difficultyColor(score.stars);
  const failed = !score.passed;
  return `<article class="score-row${failed ? ' is-failed' : ''}">
    <span class="grade${failed ? ' grade--failed' : ''}" style="--grade-color:${color}" aria-label="Grade ${grade}">${grade}</span>
    <div class="score-row__main">
      <h3 class="score-row__title">${beatmap.title} <span class="score-row__diff" style="--diff-color:${diffColor}">[${score.difficulty}]</span></h3>
      <div class="score-row__sub">
        ${icon(`mode-${score.mode}`)}
        <span>${score.stars.toFixed(2)}★</span>
        ${modChips(score.mods)}
        <span class="score-row__date">${score.date}</span>
      </div>
    </div>
    <div class="score-row__metrics">
      <div class="metric">
        <span class="metric__value">${score.accuracy.toFixed(2)}%</span>
        <span class="metric__label">Accuracy</span>
      </div>
      <div class="metric metric--pp">
        <span class="metric__value">${failed ? 'Failed' : `${Math.round(score.pp)}pp`}</span>
        <span class="metric__label">${failed ? 'Result' : 'Performance'}</span>
      </div>
    </div>
  </article>`;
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
      <button class="page-btn page-btn--arrow" type="button" data-page="${current - 1}"${prevDisabled ? ' disabled' : ''} aria-label="Previous page">${icon('chevron-left')}</button>
      <span class="pagination__status">Page ${current} of ${total}</span>
      <button class="page-btn page-btn--arrow" type="button" data-page="${current + 1}"${nextDisabled ? ' disabled' : ''} aria-label="Next page">${icon('chevron-right')}</button>
    </nav>`;
  }
  const pages = paginationPages(current, total).map((page) => {
    if (typeof page === 'string') return `<span class="pagination__ellipsis" aria-hidden="true">…</span>`;
    return `<button class="page-btn${page === current ? ' is-active' : ''}" type="button" data-page="${page}"${page === current ? ' aria-current="page"' : ''}>${page}</button>`;
  }).join('');
  return `<nav class="pagination" aria-label="Pagination">
    <button class="page-btn page-btn--quick" type="button" data-page="${current - 1}"${prevDisabled ? ' disabled' : ''}>${icon('chevron-left')}<span class="page-btn__label">Previous</span></button>
    <div class="pagination__pages">${pages}</div>
    <button class="page-btn page-btn--quick" type="button" data-page="${current + 1}"${nextDisabled ? ' disabled' : ''}><span class="page-btn__label">Next</span>${icon('chevron-right')}</button>
  </nav>`;
}

export function pageHeaderHtml(themeKey) {
  const theme = themes[themeKey];
  return `<div class="page-header" data-theme="${themeKey}">
    <div class="page-header__main">
      <span class="page-header__icon">${icon(theme.icon)}</span>
      <div class="page-header__text">
        <h1 class="page-header__title">${theme.title}</h1>
        <p class="page-header__subtitle">${theme.subtitle}</p>
      </div>
      <span class="page-header__meta">${theme.meta}</span>
    </div>
  </div>`;
}

export function navHtml(active = 'beatmaps') {
  const links = [
    { id: 'home', label: 'Home' },
    { id: 'beatmaps', label: 'Beatmaps' },
    { id: 'rankings', label: 'Rankings' },
    { id: 'community', label: 'Community' },
    { id: 'help', label: 'Help' }
  ];
  const linkHtml = links.map((link) => `<a class="nav-link${link.id === active ? ' is-active' : ''}" href="#"${link.id === active ? ' aria-current="page"' : ''}>${link.label}</a>`).join('');
  return `<header class="site-nav" aria-label="Global navigation specimen">
    <div class="site-nav__inner">
      <a class="site-brand" href="#" aria-label="Nagoya home">
        <span class="site-brand__mark" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none"><path d="M6 18V6l12 12V6" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg></span>
        <span class="site-brand__name">NAGOYA</span>
      </a>
      <nav class="nav-links" aria-label="Primary">${linkHtml}</nav>
      <div class="site-nav__actions">
        <button class="nav-search" type="button" aria-label="Search">${icon('search')}<span>Search</span><kbd>/</kbd></button>
        <button class="nav-icon-btn" type="button" aria-label="Notifications">${icon('bell')}</button>
        <div class="nav-user">
          <button class="nav-user__trigger" type="button" data-user-toggle aria-expanded="false" aria-controls="user-menu">
            ${avatar(currentUser)}
            <span class="nav-user__name">${currentUser.username}</span>
            ${icon('chevron-down', 'nav-user__chevron')}
          </button>
          <div class="user-menu" id="user-menu" hidden>
            <div class="user-menu__head"><span class="user-menu__name">${currentUser.username}</span><span class="user-menu__meta">Signed in · synthetic</span></div>
            <a class="user-menu__item" href="#">${icon('community')}Profile</a>
            <a class="user-menu__item" href="#">${icon('settings')}Settings</a>
            <a class="user-menu__item" href="#">${icon('logout')}Sign out</a>
          </div>
        </div>
        <button class="nav-toggle" type="button" data-nav-toggle aria-expanded="false" aria-controls="mobile-panel" aria-label="Open navigation">${icon('menu')}</button>
      </div>
    </div>
    <div class="mobile-panel" id="mobile-panel" hidden>
      <div class="mobile-panel__inner">
        <nav class="mobile-panel__links" aria-label="Mobile navigation">${links.map((link) => `<a class="mobile-panel__link${link.id === active ? ' is-active' : ''}" href="#">${link.label}</a>`).join('')}</nav>
        <div class="mobile-panel__search">${icon('search')}<span>Search beatmaps, players and news</span></div>
        <div class="mobile-panel__user">${avatar(currentUser)}<span>${currentUser.username}</span><span class="mobile-panel__user-meta">${currentUser.country} · #${currentUser.rank}</span></div>
      </div>
    </div>
  </header>`;
}
