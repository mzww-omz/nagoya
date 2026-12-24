import {
  beatmapsets,
  countryOptions,
  currentUser,
  formatNumber,
  getPlayer,
  getScores,
  news,
  players,
  rankingsFor,
  rulesets,
  scores,
  serverStatus
} from './fixtures.js';
import {
  beatRail,
  beatmapCard,
  difficultyChip,
  difficultyIndicator,
  emblem,
  grade,
  icon,
  identity,
  modeMeta,
  pagination,
  rankingRow,
  scoreRow,
  searchIndex
} from './components.js';

const PAGE = document.body.dataset.page || 'home';

const NAV = [
  { id: 'home', label: 'Home', href: 'index.html' },
  { id: 'beatmaps', label: 'Beatmaps', href: 'beatmaps.html' },
  { id: 'rankings', label: 'Rankings', href: 'rankings.html' },
  { id: 'news', label: 'News', href: 'index.html#news' },
  { id: 'status', label: 'Status', href: 'index.html#status' },
  { id: 'gallery', label: 'Gallery', href: 'gallery.html' }
];

const BRAND_MARK = `<svg class="brand__mark" viewBox="0 0 40 40" aria-hidden="true"><rect x="2" y="2" width="36" height="36" rx="11" fill="#d9f24a"/><path d="M11.5 28V12l17 16V12" fill="none" stroke="#1b1725" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/><circle cx="29" cy="28" r="3" fill="#1b1725"/></svg>`;

function navLinks(active) {
  return NAV.map(
    (item) => `<a class="nav-link${item.id === active ? ' is-active' : ''}" href="${item.href}"${item.id === active ? ' aria-current="page"' : ''}>${item.label}</a>`
  ).join('');
}

function headerTemplate(active) {
  return `
    <div class="site-header__progress" aria-hidden="true"><span id="scroll-progress"></span></div>
    <div class="shell site-header__inner">
      <a class="brand" href="index.html" aria-label="Nagoya home">${BRAND_MARK}<span class="brand__word">NAGOYA</span></a>
      <nav class="primary-nav" aria-label="Primary">${navLinks(active)}</nav>
      <div class="site-header__actions">
        <button class="search-trigger" type="button" data-search-open aria-label="Search Nagoya">${icon('search')}<span>Search</span><kbd>/</kbd></button>
        <div class="account">
          <button class="account__trigger" type="button" data-account-toggle aria-expanded="false" aria-controls="account-menu">
            ${emblem(currentUser, 'sm')}
            <span>${currentUser.username}</span>
            ${icon('chevron-down')}
          </button>
          <div class="account__menu" id="account-menu" hidden>
            <div class="account__menu-head">
              <span class="account__menu-name">${currentUser.username}</span>
              <span class="account__menu-meta">Signed in · synthetic fixture</span>
            </div>
            <a href="player.html">${icon('user')}Profile</a>
            <button type="button" class="is-disabled" aria-disabled="true" disabled>${icon('settings')}Settings <small>(not in prototype)</small></button>
            <button type="button" class="is-disabled" aria-disabled="true" disabled>${icon('logout')}Log out <small>(prototype)</small></button>
          </div>
        </div>
        <button class="mobile-menu-btn" type="button" data-mobile-toggle aria-expanded="false" aria-controls="mobile-nav" aria-label="Open menu">${icon('menu')}</button>
      </div>
    </div>
    <nav class="mobile-nav" id="mobile-nav" aria-label="Mobile" hidden>
      ${NAV.map((item) => `<a class="mobile-nav__link${item.id === active ? ' is-active' : ''}" href="${item.href}">${item.label}${icon('arrow-right')}</a>`).join('')}
      <div class="mobile-nav__foot"><span>Synthetic design prototype</span><a href="player.html">${currentUser.username}</a></div>
    </nav>`;
}

function footerTemplate() {
  return `
    <div class="shell site-footer__grid">
      <div>
        <div class="site-footer__brand">${BRAND_MARK}<span class="brand__word">NAGOYA</span></div>
        <p>Independent, community-run osu! server. This page is a design prototype using invented fixtures; it does not read from or write to the live service.</p>
      </div>
      <div>
        <h2>Explore</h2>
        <ul>
          <li><a href="index.html">Home</a></li>
          <li><a href="beatmaps.html">Beatmaps</a></li>
          <li><a href="rankings.html">Rankings</a></li>
          <li><a href="gallery.html">Component gallery</a></li>
        </ul>
      </div>
      <div>
        <h2>Prototype</h2>
        <ul>
          <li><a href="index.html#news">News fixture</a></li>
          <li><a href="index.html#status">Server pulse</a></li>
          <li><a href="player.html">Player fixture</a></li>
        </ul>
      </div>
      <div class="site-footer__fine">
        <span>Beat Sheet direction · synthetic fixtures · AGPL-3.0-only</span>
        <span>Not affiliated with ppy or osu!</span>
      </div>
    </div>`;
}

function searchDialogTemplate() {
  return `
    <div class="search-dialog" id="search-dialog" role="dialog" aria-modal="true" aria-label="Search Nagoya" hidden>
      <div class="search-dialog__panel" role="document">
        <div class="search-dialog__top">
          ${icon('search')}
          <input class="search-dialog__input" id="search-input" type="search" placeholder="Search beatmaps, players…" autocomplete="off" aria-label="Search beatmaps, players and news">
          <button class="search-dialog__close" type="button" data-search-close aria-label="Close search">${icon('close')}</button>
        </div>
        <div class="search-dialog__body" id="search-results"></div>
        <div class="search-dialog__foot">
          <span><kbd>Esc</kbd> to close</span>
          <span>Synthetic search index</span>
        </div>
      </div>
    </div>`;
}

function fillRails() {
  document.querySelectorAll('[data-beat-rail]').forEach((element) => {
    const count = Number(element.dataset.beatRail) || 18;
    const on = Number(element.dataset.beatRailOn) || 6;
    element.innerHTML = beatRail(count, on);
  });
}

function initShell() {
  const proto = document.getElementById('proto-strip');
  if (proto) {
    proto.className = 'proto-strip';
    proto.innerHTML = `<span class="proto-strip__dot" aria-hidden="true"></span><span>Design prototype · synthetic fixtures · not connected to Nagoya</span><a class="proto-strip__link" href="gallery.html">Component gallery</a>`;
  }

  const header = document.getElementById('site-header');
  if (header) {
    header.innerHTML = headerTemplate(PAGE);
    header.insertAdjacentHTML('afterend', searchDialogTemplate());
  }

  const footer = document.getElementById('site-footer');
  if (footer) footer.innerHTML = footerTemplate();

  fillRails();
  initNavigation();
  initSearch();
  initScrollProgress();
  initPagination();
  initDemoTabs();
}

function initNavigation() {
  const mobileToggle = document.querySelector('[data-mobile-toggle]');
  const mobileNav = document.getElementById('mobile-nav');
  if (mobileToggle && mobileNav) {
    mobileToggle.addEventListener('click', () => {
      const open = mobileNav.hidden;
      mobileNav.hidden = !open;
      mobileToggle.setAttribute('aria-expanded', String(open));
      mobileToggle.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
      mobileToggle.innerHTML = icon(open ? 'close' : 'menu');
    });
    mobileNav.addEventListener('click', (event) => {
      if (event.target.closest('a')) {
        mobileNav.hidden = true;
        mobileToggle.setAttribute('aria-expanded', 'false');
        mobileToggle.innerHTML = icon('menu');
      }
    });
  }

  const accountToggle = document.querySelector('[data-account-toggle]');
  const accountMenu = document.getElementById('account-menu');
  if (accountToggle && accountMenu) {
    const closeAccount = () => {
      accountMenu.hidden = true;
      accountToggle.setAttribute('aria-expanded', 'false');
    };
    accountToggle.addEventListener('click', (event) => {
      event.stopPropagation();
      const open = accountMenu.hidden;
      accountMenu.hidden = !open;
      accountToggle.setAttribute('aria-expanded', String(open));
    });
    document.addEventListener('click', (event) => {
      if (!accountMenu.hidden && !accountMenu.contains(event.target) && !accountToggle.contains(event.target)) closeAccount();
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeAccount();
    });
  }
}

function initSearch() {
  const dialog = document.getElementById('search-dialog');
  const input = document.getElementById('search-input');
  const results = document.getElementById('search-results');
  if (!dialog || !input || !results) return;

  let lastFocus = null;

  const quickLinks = [
    { label: 'Beatmap browser', href: 'beatmaps.html', meta: 'Search the synthetic library' },
    { label: 'Rankings', href: 'rankings.html', meta: 'Performance and ranked score standings' },
    { label: 'Player profile · mizu', href: 'player.html', meta: 'Profile and score listing fixture' },
    { label: 'Component gallery', href: 'gallery.html', meta: 'Shared vocabulary and states' }
  ];

  function resultRow(href, title, metaText, visual) {
    return `<a class="search-result" href="${href}"><span class="search-result__thumb${visual.startsWith('icon:') ? ' search-result__thumb--icon' : ''}">${visual.startsWith('icon:') ? icon(visual.slice(5)) : visual}</span><span class="search-result__main"><span class="search-result__title">${title}</span><span class="search-result__meta">${metaText}</span></span>${icon('arrow-right')}</a>`;
  }

  function renderResults(rawQuery) {
    const query = rawQuery.trim().toLowerCase();
    const index = searchIndex();

    if (!query) {
      const picks = beatmapsets.slice(0, 3);
      results.innerHTML = `
        <div class="search-group">
          <p class="search-group__title">Jump to</p>
          ${quickLinks.map((item) => resultRow(item.href, item.label, item.meta, 'icon:arrow-up-right')).join('')}
        </div>
        <div class="search-group">
          <p class="search-group__title">Recently ranked</p>
          ${picks.map((set) => resultRow(`beatmaps.html?q=${encodeURIComponent(set.title)}#set-${set.id}`, set.title, `${set.artist} · ${set.creator}`, `<img src="assets/img/covers/${set.cover}.svg" alt="" class="search-result__thumb-img">`)).join('')}
        </div>`;
      return;
    }

    const setMatches = index.beatmapsets.filter((set) =>
      `${set.title} ${set.artist} ${set.creator} ${set.tags} ${set.status}`.toLowerCase().includes(query)
    );
    const playerMatches = index.players.filter((player) =>
      `${player.username} ${player.country} ${player.countryName}`.toLowerCase().includes(query)
    );
    const newsMatches = news.filter((item) => `${item.title} ${item.excerpt} ${item.tag}`.toLowerCase().includes(query));

    if (setMatches.length + playerMatches.length + newsMatches.length === 0) {
      results.innerHTML = `<div class="search-empty"><strong>No synthetic matches for “${rawQuery.trim()}”.</strong><br>Try a title, artist, mapper, username or country code.</div>`;
      return;
    }

    const groups = [];
    if (setMatches.length) {
      groups.push(`<div class="search-group"><p class="search-group__title">Beatmaps · ${setMatches.length}</p>${setMatches.slice(0, 4).map((set) => resultRow(`beatmaps.html?q=${encodeURIComponent(set.title)}#set-${set.id}`, set.title, `${set.artist} · ${set.creator} · ${set.status}`, `<img src="assets/img/covers/${set.cover}.svg" alt="" class="search-result__thumb-img">`)).join('')}</div>`);
    }
    if (playerMatches.length) {
      groups.push(`<div class="search-group"><p class="search-group__title">Players · ${playerMatches.length}</p>${playerMatches.slice(0, 4).map((player) => resultRow('player.html', player.username, `#${player.rank} · ${formatNumber(player.pp)}pp · ${player.countryName}`, emblem(player, 'sm'))).join('')}</div>`);
    }
    if (newsMatches.length) {
      groups.push(`<div class="search-group"><p class="search-group__title">News · ${newsMatches.length}</p>${newsMatches.slice(0, 3).map((item) => resultRow('index.html#news', item.title, `${item.tag} · ${item.date}`, 'icon:news')).join('')}</div>`);
    }
    results.innerHTML = groups.join('');
  }

  function openSearch() {
    lastFocus = document.activeElement;
    dialog.hidden = false;
    document.body.style.overflow = 'hidden';
    input.value = '';
    renderResults('');
    requestAnimationFrame(() => input.focus());
  }

  function closeSearch() {
    dialog.hidden = true;
    document.body.style.overflow = '';
    if (lastFocus && typeof lastFocus.focus === 'function') lastFocus.focus();
  }

  document.querySelectorAll('[data-search-open]').forEach((button) => button.addEventListener('click', openSearch));
  document.querySelectorAll('[data-search-close]').forEach((button) => button.addEventListener('click', closeSearch));
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog) closeSearch();
  });
  input.addEventListener('input', () => renderResults(input.value));
  document.addEventListener('keydown', (event) => {
    const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName || '');
    if (event.key === '/' && !typing && dialog.hidden) {
      event.preventDefault();
      openSearch();
    }
    if (event.key === 'Escape' && !dialog.hidden) closeSearch();
  });
}

function initScrollProgress() {
  const bar = document.getElementById('scroll-progress');
  if (!bar) return;
  let ticking = false;
  const update = () => {
    const max = document.documentElement.scrollHeight - window.innerHeight;
    const ratio = max > 0 ? Math.min(1, Math.max(0, window.scrollY / max)) : 0;
    bar.style.transform = `scaleX(${ratio})`;
    ticking = false;
  };
  const request = () => {
    if (!ticking) {
      ticking = true;
      requestAnimationFrame(update);
    }
  };
  window.addEventListener('scroll', request, { passive: true });
  window.addEventListener('resize', request);
  update();
}

function initPagination() {
  document.querySelectorAll('[data-pagination-demo]').forEach((paginationElement) => {
    paginationElement.addEventListener('click', (event) => {
      const button = event.target.closest('.page-btn[data-page]');
      if (!button || button.disabled) return;
      paginationElement.querySelectorAll('.page-btn').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        if (item === button) item.setAttribute('aria-current', 'page');
        else item.removeAttribute('aria-current');
      });
    });
  });

  document.querySelectorAll('[data-pagination-page]').forEach((paginationElement) => {
    paginationElement.addEventListener('click', (event) => {
      const button = event.target.closest('.page-btn[data-page]');
      if (!button || button.disabled) return;
      const note = document.querySelector('[data-fixture-note]');
      if (!note) return;
      if (button.dataset.page === '1') {
        note.hidden = true;
      } else {
        note.hidden = false;
        note.textContent = 'Synthetic fixtures: only page 1 is populated in this prototype. Pagination stays on page 1.';
      }
    });
  });
}

function initDemoTabs() {
  document.querySelectorAll('[data-demo-tabs]').forEach((group) => {
    group.addEventListener('click', (event) => {
      const button = event.target.closest('button');
      if (!button) return;
      group.querySelectorAll('button').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-selected', String(item === button));
      });
    });
  });
}

/* ------------------------------------------------------------------ */
/* Home                                                                */
/* ------------------------------------------------------------------ */

function initHome() {
  const featured = document.getElementById('featured-beatmap');
  if (featured) featured.innerHTML = beatmapCard(beatmapsets[0], { featured: true });

  const pulse = document.getElementById('pulse-panel');
  if (pulse) {
    const top = rankingsFor('osu').slice(0, 4);
    const barHeights = [8, 14, 10, 20, 16, 24, 12, 18, 26, 14, 22, 10, 20, 16, 28, 12, 18, 24, 10, 16, 22, 12];
    pulse.innerHTML = `
      <div class="pulse-panel__head">
        <h2>Server pulse</h2>
        <span class="status-inline"><span class="status-inline__dot"></span>Online</span>
      </div>
      <div class="pulse-metrics">
        <div class="pulse-metric"><span class="pulse-metric__value">${serverStatus.playersOnline}</span><span class="pulse-metric__label">In play</span></div>
        <div class="pulse-metric"><span class="pulse-metric__value">${formatNumber(serverStatus.playsToday)}</span><span class="pulse-metric__label">Plays today</span></div>
        <div class="pulse-metric"><span class="pulse-metric__value">${formatNumber(serverStatus.rankedSets)}</span><span class="pulse-metric__label">Ranked sets</span></div>
      </div>
      <div class="pulse-bars" aria-hidden="true">${barHeights.map((height) => `<span style="height:${height}px"></span>`).join('')}</div>
      <div class="pulse-list">
        ${top.map((player) => `<a class="pulse-row" href="rankings.html"><span class="pulse-row__rank">${String(player.rank).padStart(2, '0')}</span>${emblem(player, 'sm')}<span class="pulse-row__name">${player.username} <span class="pulse-row__country">${player.country}</span></span><span class="pulse-row__pp">${formatNumber(player.pp)}pp</span></a>`).join('')}
      </div>
      <div class="pulse-panel__foot"><span>v${serverStatus.version} · up ${serverStatus.uptime}</span><a href="rankings.html">Full rankings ${icon('arrow-right')}</a></div>`;
  }

  const recent = document.getElementById('home-recent-scores');
  if (recent) {
    const picks = [501, 511, 508, 503, 514].map((id) => scores.find((score) => score.id === id)).filter(Boolean);
    recent.innerHTML = picks.map((score) => scoreRow(score, { compact: true })).join('');
  }

  const newsList = document.getElementById('home-news');
  if (newsList) {
    newsList.innerHTML = news.map((item) => `
      <article class="news-item">
        <div class="news-item__meta"><span class="news-item__tag">${item.tag}</span><span>${item.date}</span></div>
        <h3 class="news-item__title">${item.title}</h3>
        <p class="news-item__excerpt">${item.excerpt}</p>
      </article>`).join('');
  }

  const deck = document.getElementById('home-deck');
  if (deck) {
    deck.innerHTML = [beatmapsets[1], beatmapsets[2], beatmapsets[3]].map((set) => beatmapCard(set, { stack: true })).join('');
  }
}

/* ------------------------------------------------------------------ */
/* Beatmap browser                                                     */
/* ------------------------------------------------------------------ */

function initBeatmaps() {
  const grid = document.getElementById('beatmap-grid');
  if (!grid) return;
  const input = document.getElementById('beatmap-search');
  const modeGroup = document.getElementById('beatmap-mode-tabs');
  const statusGroup = document.getElementById('beatmap-status-chips');
  const sortSelect = document.getElementById('beatmap-sort');
  const countEl = document.getElementById('result-count');
  const summaryEl = document.getElementById('results-summary');
  const resetButton = document.getElementById('reset-filters');
  const emptyState = document.getElementById('beatmap-empty');
  const paginationHost = document.getElementById('beatmap-pagination');

  const state = {
    query: new URLSearchParams(window.location.search).get('q') || '',
    mode: 'all',
    status: 'All',
    sort: 'default'
  };
  if (input) input.value = state.query;

  function maxStars(set) {
    return Math.max(...set.difficulties.map((difficulty) => difficulty.stars));
  }

  function render() {
    const query = state.query.trim().toLowerCase();
    let items = beatmapsets.filter((set) => {
      const matchesQuery = !query || `${set.title} ${set.artist} ${set.creator} ${set.tags} ${set.status}`.toLowerCase().includes(query);
      const matchesMode = state.mode === 'all' || set.modes.includes(state.mode);
      const matchesStatus = state.status === 'All' || set.status === state.status;
      return matchesQuery && matchesMode && matchesStatus;
    });

    if (state.sort === 'stars-desc') items = [...items].sort((a, b) => maxStars(b) - maxStars(a));
    if (state.sort === 'stars-asc') items = [...items].sort((a, b) => maxStars(a) - maxStars(b));
    if (state.sort === 'bpm-desc') items = [...items].sort((a, b) => b.bpm - a.bpm);
    if (state.sort === 'title') items = [...items].sort((a, b) => a.title.localeCompare(b.title));

    grid.innerHTML = items.map((set) => beatmapCard(set)).join('');
    grid.hidden = items.length === 0;
    if (emptyState) emptyState.hidden = items.length !== 0;
    if (countEl) countEl.textContent = String(items.length);

    const activeFilters = [];
    if (state.query.trim()) activeFilters.push(`“${state.query.trim()}”`);
    if (state.mode !== 'all') activeFilters.push(modeMeta(state.mode).label);
    if (state.status !== 'All') activeFilters.push(state.status);
    if (summaryEl) {
      summaryEl.innerHTML = activeFilters.length
        ? `Showing <strong>${items.length}</strong> synthetic sets for ${activeFilters.join(' · ')}`
        : `Showing <strong>${items.length}</strong> synthetic sets across all modes and statuses`;
    }
    if (resetButton) resetButton.hidden = activeFilters.length === 0;
    if (paginationHost) paginationHost.innerHTML = pagination({ page: 1, totalPages: 161, label: 'Beatmap results pages' });
  }

  if (input) {
    input.addEventListener('input', () => {
      state.query = input.value;
      render();
    });
  }
  if (modeGroup) {
    modeGroup.addEventListener('click', (event) => {
      const button = event.target.closest('[data-mode-filter]');
      if (!button) return;
      state.mode = button.dataset.modeFilter;
      modeGroup.querySelectorAll('[data-mode-filter]').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-selected', String(item === button));
      });
      render();
    });
  }
  if (statusGroup) {
    statusGroup.addEventListener('click', (event) => {
      const button = event.target.closest('[data-status-filter]');
      if (!button) return;
      state.status = button.dataset.statusFilter;
      statusGroup.querySelectorAll('[data-status-filter]').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-pressed', String(item === button));
      });
      render();
    });
  }
  if (sortSelect) {
    sortSelect.addEventListener('change', () => {
      state.sort = sortSelect.value;
      render();
    });
  }
  if (resetButton) {
    resetButton.addEventListener('click', () => {
      state.query = '';
      state.mode = 'all';
      state.status = 'All';
      state.sort = 'default';
      if (input) input.value = '';
      if (sortSelect) sortSelect.value = 'default';
      if (modeGroup) {
        modeGroup.querySelectorAll('[data-mode-filter]').forEach((item) => {
          const active = item.dataset.modeFilter === 'all';
          item.classList.toggle('is-active', active);
          item.setAttribute('aria-selected', String(active));
        });
      }
      if (statusGroup) {
        statusGroup.querySelectorAll('[data-status-filter]').forEach((item) => {
          const active = item.dataset.statusFilter === 'All';
          item.classList.toggle('is-active', active);
          item.setAttribute('aria-pressed', String(active));
        });
      }
      render();
    });
  }

  render();
}

/* ------------------------------------------------------------------ */
/* Player profile                                                      */
/* ------------------------------------------------------------------ */

function initPlayer() {
  const statsGrid = document.getElementById('profile-stats-grid');
  if (!statsGrid) return;
  const player = getPlayer('mizu');
  const emblemHost = document.getElementById('profile-emblem');
  const rulesetTabs = document.getElementById('profile-ruleset-tabs');
  const statsFoot = document.getElementById('profile-stats-foot');
  const tabsHost = document.getElementById('profile-tabs');
  const listHost = document.getElementById('profile-score-list');
  const listCount = document.getElementById('profile-list-count');
  const standingHost = document.getElementById('profile-standing');
  const factRuleset = document.getElementById('profile-fact-ruleset');
  const emptyTemplate = document.getElementById('profile-empty');

  const state = { ruleset: 'osu', tab: 'best' };
  const tabMeta = [
    { id: 'best', label: 'Top plays' },
    { id: 'recent', label: 'Recent' },
    { id: 'firsts', label: 'Firsts' },
    { id: 'pinned', label: 'Pinned' }
  ];
  const modeNames = { osu: 'osu!standard', taiko: 'osu!taiko', catch: 'osu!catch', mania: 'osu!mania' };

  if (emblemHost) emblemHost.innerHTML = emblem(player, 'xl');

  function renderStats() {
    const stats = player.rulesets[state.ruleset];
    statsGrid.innerHTML = `
      <div class="stat stat--primary"><span class="stat__label">Global rank</span><span class="stat__value">#${formatNumber(stats.rank)}</span></div>
      <div class="stat"><span class="stat__label">Performance</span><span class="stat__value">${formatNumber(stats.pp)} <small>pp</small></span></div>
      <div class="stat"><span class="stat__label">Accuracy</span><span class="stat__value">${stats.accuracy.toFixed(2)}%</span></div>
      <div class="stat"><span class="stat__label">Play count</span><span class="stat__value">${formatNumber(stats.playCount)}</span></div>
      <div class="stat"><span class="stat__label">Ranked score</span><span class="stat__value">${formatNumber(stats.rankedScore)}</span></div>`;
    if (statsFoot) {
      statsFoot.innerHTML = `<span>Total score <strong>${formatNumber(stats.totalScore)}</strong></span><span>Member since <strong>14 Mar 2023</strong></span><span>Country <strong>Japan (JP)</strong></span><span>User ID <strong>#201</strong></span>`;
    }
    if (factRuleset) factRuleset.textContent = modeNames[state.ruleset];
  }

  function renderTabs() {
    if (!tabsHost) return;
    tabsHost.innerHTML = tabMeta.map((tab) => {
      const count = getScores('mizu', state.ruleset, tab.id).length;
      return `<button class="underline-tab${state.tab === tab.id ? ' is-active' : ''}" type="button" role="tab" aria-selected="${state.tab === tab.id}" data-profile-tab="${tab.id}">${tab.label}<span class="underline-tab__count">${count}</span></button>`;
    }).join('');
  }

  function renderList() {
    const items = getScores('mizu', state.ruleset, state.tab);
    const label = modeNames[state.ruleset];
    if (listCount) listCount.textContent = `${items.length} score${items.length === 1 ? '' : 's'} · ${label} · synthetic fixture`;
    if (!listHost) return;
    if (items.length === 0) {
      listHost.innerHTML = `<div class="empty-state"><span class="empty-state__mark">${icon('disc')}</span><div class="empty-state__copy"><h2>Nothing here yet</h2><p>No synthetic ${state.tab} scores are populated for ${label} in this fixture set.</p></div></div>`;
    } else {
      listHost.innerHTML = items.map((score) => scoreRow(score)).join('');
    }
  }

  function renderStanding() {
    if (!standingHost) return;
    const jp = rankingsFor('osu').filter((entry) => entry.country === 'JP').slice(0, 3);
    const rows = [
      ...jp.map((entry) => ({ ...entry, isMe: false })),
      { ...player, rank: 42, pp: 7842, isMe: true }
    ].sort((a, b) => a.rank - b.rank);
    standingHost.innerHTML = rows.map((entry) => `<div class="side-standing__row${entry.isMe ? ' is-me' : ''}"><span class="side-standing__rank">#${entry.rank}</span>${emblem(entry, 'sm')}<span class="side-standing__name">${entry.username}${entry.isMe ? ' <span class="country-chip">you</span>' : ''}</span><span class="side-standing__pp">${formatNumber(entry.pp)}pp</span></div>`).join('');
  }

  if (rulesetTabs) {
    rulesetTabs.innerHTML = rulesets.map((ruleset) => `<button class="ruleset-tab${ruleset.id === state.ruleset ? ' is-active' : ''}" type="button" role="tab" aria-selected="${ruleset.id === state.ruleset}" data-profile-ruleset="${ruleset.id}">${icon(ruleset.icon)}${ruleset.label}</button>`).join('');
    rulesetTabs.addEventListener('click', (event) => {
      const button = event.target.closest('[data-profile-ruleset]');
      if (!button) return;
      state.ruleset = button.dataset.profileRuleset;
      rulesetTabs.querySelectorAll('[data-profile-ruleset]').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-selected', String(item === button));
      });
      renderStats();
      renderTabs();
      renderList();
    });
  }

  if (tabsHost) {
    tabsHost.addEventListener('click', (event) => {
      const button = event.target.closest('[data-profile-tab]');
      if (!button) return;
      state.tab = button.dataset.profileTab;
      renderTabs();
      renderList();
    });
  }

  renderStats();
  renderTabs();
  renderList();
  renderStanding();
}

/* ------------------------------------------------------------------ */
/* Rankings                                                            */
/* ------------------------------------------------------------------ */

function initRankings() {
  const body = document.getElementById('ranking-body');
  if (!body) return;
  const modeTabs = document.getElementById('ranking-mode-tabs');
  const sortGroup = document.getElementById('ranking-sort');
  const countrySelect = document.getElementById('ranking-country');
  const footNote = document.getElementById('ranking-foot-note');
  const noticeHost = document.getElementById('ranking-filter-notice');
  const paginationHost = document.getElementById('ranking-pagination');
  const modeLabel = document.getElementById('ranking-mode-label');
  const sortLabel = document.getElementById('ranking-sort-label');
  const summaryEl = document.getElementById('ranking-summary');
  const table = document.getElementById('ranking-table');

  const state = { mode: 'osu', sort: 'performance', country: 'ALL' };
  const modeNames = { osu: 'osu!standard', taiko: 'osu!taiko', catch: 'osu!catch', mania: 'osu!mania' };

  if (countrySelect) {
    countrySelect.innerHTML = countryOptions.map((country) => `<option value="${country.code}">${country.name}</option>`).join('');
  }

  function currentRows() {
    let rows = rankingsFor(state.mode);
    if (state.sort === 'score') {
      rows = [...rows].sort((a, b) => b.rankedScore - a.rankedScore).map((player, index) => ({ ...player, rank: index + 1 }));
    }
    if (state.country !== 'ALL') rows = rows.filter((player) => player.country === state.country);
    return rows;
  }

  function render() {
    const rows = currentRows();
    body.innerHTML = rows.map((player) => rankingRow(player, { sort: state.sort, country: state.country })).join('');

    const scoreHeader = document.querySelector('[data-sort-header="score"]');
    const ppHeader = document.querySelector('[data-sort-header="performance"]');
    if (table) table.classList.toggle('is-score-sort', state.sort === 'score');
    if (scoreHeader && ppHeader) {
      const scoreActive = state.sort === 'score';
      scoreHeader.classList.toggle('is-sorted', scoreActive);
      ppHeader.classList.toggle('is-sorted', !scoreActive);
      scoreHeader.setAttribute('aria-sort', scoreActive ? 'descending' : 'none');
      ppHeader.setAttribute('aria-sort', scoreActive ? 'none' : 'descending');
      scoreHeader.querySelector('.sort-mark').textContent = scoreActive ? '↓' : '';
      ppHeader.querySelector('.sort-mark').textContent = scoreActive ? '' : '↓';
    }

    if (modeLabel) modeLabel.textContent = modeNames[state.mode];
    if (sortLabel) sortLabel.textContent = state.sort === 'score' ? 'ranked score' : 'performance';
    if (summaryEl) summaryEl.textContent = `Global ${state.sort === 'score' ? 'ranked score' : 'performance'} standings for ${modeNames[state.mode]}.`;

    if (footNote) {
      const country = countryOptions.find((item) => item.code === state.country);
      footNote.textContent = `Showing ${rows.length} synthetic players${state.country !== 'ALL' ? ` from ${country?.name || state.country}` : ''} · page 1 of 12`;
    }

    if (noticeHost) {
      if (state.country === 'ALL') {
        noticeHost.innerHTML = '';
      } else {
        const country = countryOptions.find((item) => item.code === state.country);
        noticeHost.innerHTML = `<span class="filter-notice">Country filter: ${country?.name || state.country}<button type="button" data-clear-country>Clear</button></span>`;
      }
    }

    if (paginationHost) paginationHost.innerHTML = pagination({ page: 1, totalPages: 12, label: 'Ranking pages' });
  }

  if (modeTabs) {
    modeTabs.addEventListener('click', (event) => {
      const button = event.target.closest('[data-ranking-mode]');
      if (!button) return;
      state.mode = button.dataset.rankingMode;
      modeTabs.querySelectorAll('[data-ranking-mode]').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-selected', String(item === button));
      });
      render();
    });
  }
  if (sortGroup) {
    sortGroup.addEventListener('click', (event) => {
      const button = event.target.closest('[data-ranking-sort]');
      if (!button) return;
      state.sort = button.dataset.rankingSort;
      sortGroup.querySelectorAll('[data-ranking-sort]').forEach((item) => {
        item.classList.toggle('is-active', item === button);
        item.setAttribute('aria-selected', String(item === button));
      });
      render();
    });
  }
  if (countrySelect) {
    countrySelect.addEventListener('change', () => {
      state.country = countrySelect.value;
      render();
    });
  }
  if (noticeHost) {
    noticeHost.addEventListener('click', (event) => {
      if (!event.target.closest('[data-clear-country]')) return;
      state.country = 'ALL';
      if (countrySelect) countrySelect.value = 'ALL';
      render();
    });
  }

  render();
}

/* ------------------------------------------------------------------ */
/* Gallery                                                             */
/* ------------------------------------------------------------------ */

function initGallery() {
  const headers = document.getElementById('gallery-headers');
  if (headers) {
    const specs = [
      { section: 'var(--home)', title: 'Tonight on Nagoya', meta: 'Home · tangerine' },
      { section: 'var(--beatmaps)', title: 'Beatmaps', meta: 'Beatmaps · cobalt' },
      { section: 'var(--rankings)', title: 'Rankings', meta: 'Rankings · jade' },
      { section: 'var(--players)', title: 'mizu', meta: 'Player · gold' }
    ];
    headers.innerHTML = specs.map((spec) => `<div class="header-specimen" style="--section:${spec.section}"><div><div class="header-specimen__rail beat-rail-host">${beatRail(16, 6)}</div><h3>${spec.title}</h3></div><span class="header-specimen__meta">${spec.meta}</span></div>`).join('');
  }

  const cards = document.getElementById('gallery-beatmap-cards');
  if (cards) cards.innerHTML = beatmapCard(beatmapsets[0]) + beatmapCard(beatmapsets[1], { stack: true });

  const rankingBody = document.getElementById('gallery-ranking-body');
  if (rankingBody) {
    rankingBody.innerHTML = rankingsFor('osu').slice(0, 5).map((player) => rankingRow(player, { sort: 'performance' })).join('');
  }

  const scoreList = document.getElementById('gallery-score-list');
  if (scoreList) {
    const picks = [502, 501, 503, 507].map((id) => scores.find((score) => score.id === id)).filter(Boolean);
    scoreList.innerHTML = picks.map((score) => scoreRow(score)).join('');
  }

  const difficulties = document.getElementById('gallery-difficulties');
  if (difficulties) {
    const items = [
      { name: 'Easy', mode: 'osu', stars: 2.1 },
      { name: 'Futsuu', mode: 'taiko', stars: 3.4 },
      { name: 'Platter', mode: 'catch', stars: 4.5 },
      { name: 'Extra', mode: 'osu', stars: 6.4 },
      { name: 'Expert+', mode: 'osu', stars: 7.4 }
    ];
    difficulties.innerHTML = items.map((item) => `<div class="difficulty-specimen">${difficultyIndicator(item)}${difficultyChip(item)}</div>`).join('');
  }

  const grades = document.getElementById('gallery-grades');
  if (grades) {
    const items = [
      { rank: 'X', label: 'SS' },
      { rank: 'XH', label: 'SS silver' },
      { rank: 'S', label: 'S' },
      { rank: 'SH', label: 'S silver' },
      { rank: 'A', label: 'A' },
      { rank: 'B', label: 'B' },
      { rank: 'C', label: 'C' },
      { rank: 'D', label: 'D' },
      { rank: 'F', label: 'F · failed' }
    ];
    grades.innerHTML = items.map((item) => `<div class="grade-specimen">${grade(item.rank, 'lg')}<span>${item.label}</span></div>`).join('');
  }

  const identities = document.getElementById('gallery-identities');
  if (identities) {
    const picks = ['mizu', 'sora_drift', 'kuroame', 'hana.exe', 'tidal.rin', 'mochi_circuit'].map(getPlayer);
    identities.innerHTML = picks.map((player, index) => `<div class="identity-specimen">${identity(player, { size: index === 0 ? 'md' : 'sm', showCountry: true, showState: true, href: index === 0 ? 'player.html' : null })}<span class="country-chip">#${player.rank}</span></div>`).join('');
  }

  const paginationHost = document.getElementById('gallery-pagination');
  if (paginationHost) paginationHost.innerHTML = pagination({ page: 2, totalPages: 12, label: 'Full pagination specimen' });

  const compactHost = document.getElementById('gallery-pagination-compact');
  if (compactHost) compactHost.innerHTML = pagination({ page: 2, totalPages: 12, compact: true, label: 'Compact pagination specimen' });
}

/* ------------------------------------------------------------------ */
/* Boot                                                                */
/* ------------------------------------------------------------------ */

initShell();

if (PAGE === 'home') initHome();
if (PAGE === 'beatmaps') initBeatmaps();
if (PAGE === 'player') initPlayer();
if (PAGE === 'rankings') initRankings();
if (PAGE === 'gallery') initGallery();
