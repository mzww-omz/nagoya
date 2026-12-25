import {
  beatmaps,
  galleryTabs,
  pagination,
  players,
  scores,
  themes
} from './fixtures.js';
import {
  beatmapCard,
  galleryTabsHtml,
  icon,
  modeTabsHtml,
  navHtml,
  paginationHtml,
  rankingRows,
  scoreRow,
  sectionTabsHtml
} from './components.js';

const state = {
  theme: 'beatmaps',
  page: pagination.currentPage,
  lastPage: pagination.lastPage,
  galleryTab: 'navigation'
};

function applyTheme(key) {
  if (!themes[key]) return;
  state.theme = key;
  document.documentElement.dataset.theme = key;

  document.querySelectorAll('[data-theme-key]').forEach((button) => {
    const active = button.dataset.themeKey === key;
    button.classList.toggle('is-active', active);
    button.setAttribute('aria-pressed', String(active));
  });

  document.querySelectorAll('[data-nav-theme]').forEach((link) => {
    const active = link.dataset.navTheme === key;
    link.classList.toggle('is-active', active);
    if (active) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  });
}

function renderThemeSwitch() {
  const host = document.getElementById('theme-switch');
  if (!host) return;
  host.innerHTML = `<span class="theme-switch__label">theme</span>${Object.entries(themes).map(([key, theme]) => `<button class="theme-btn${key === state.theme ? ' is-active' : ''}" type="button" aria-pressed="${key === state.theme}" aria-label="${theme.label} theme" title="${theme.label} theme" data-theme-key="${key}"><span class="theme-btn__dot" style="--swatch:hsl(${theme.hue} 80% 72%)" aria-hidden="true"></span><span class="theme-btn__label">${theme.label}</span></button>`).join('')}`;
  host.addEventListener('click', (event) => {
    const button = event.target.closest('[data-theme-key]');
    if (button) applyTheme(button.dataset.themeKey);
  });
}

function renderNav() {
  const host = document.getElementById('nav-specimen');
  if (!host) return;
  host.innerHTML = navHtml(state.theme);

  const userToggle = host.querySelector('[data-user-toggle]');
  const userMenu = host.querySelector('#user-menu');
  if (userToggle && userMenu) {
    const closeMenu = () => {
      userMenu.hidden = true;
      userToggle.setAttribute('aria-expanded', 'false');
    };
    userToggle.addEventListener('click', (event) => {
      event.stopPropagation();
      const open = userMenu.hidden;
      userMenu.hidden = !open;
      userToggle.setAttribute('aria-expanded', String(open));
    });
    document.addEventListener('click', (event) => {
      if (!userMenu.hidden && !userMenu.contains(event.target) && !userToggle.contains(event.target)) closeMenu();
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeMenu();
    });
  }

  const navToggle = host.querySelector('[data-nav-toggle]');
  const mobilePanel = host.querySelector('#mobile-panel');
  if (navToggle && mobilePanel) {
    const setOpen = (open) => {
      mobilePanel.hidden = !open;
      navToggle.setAttribute('aria-expanded', String(open));
      navToggle.setAttribute('aria-label', open ? 'Close navigation' : 'Open navigation');
      navToggle.innerHTML = icon(open ? 'close' : 'menu');
    };
    navToggle.addEventListener('click', () => setOpen(mobilePanel.hidden));
    mobilePanel.addEventListener('click', (event) => {
      if (event.target.closest('[data-nav-theme]')) setOpen(false);
    });
  }

  host.querySelectorAll('[data-nav-theme]').forEach((link) => {
    link.addEventListener('click', (event) => {
      event.preventDefault();
      applyTheme(link.dataset.navTheme);
    });
  });

  const siteNav = host.querySelector('.site-nav');
  if (siteNav) siteNav.classList.toggle('is-pinned', window.scrollY > 28);
}

function initStickyHeader() {
  const siteNav = document.querySelector('.site-nav');
  if (!siteNav) return;
  let ticking = false;
  const update = () => {
    ticking = false;
    const pinned = window.scrollY > 28;
    siteNav.classList.toggle('is-pinned', pinned);
    document.documentElement.classList.toggle('is-header-pinned', pinned);
  };
  const request = () => {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(update);
  };
  window.addEventListener('scroll', request, { passive: true });
  window.addEventListener('resize', request);
  update();
}

function setGalleryTab(id) {
  if (!galleryTabs.some((tab) => tab.id === id)) return;
  state.galleryTab = id;
  document.querySelectorAll('[data-gallery-tab]').forEach((button) => {
    const active = button.dataset.galleryTab === id;
    button.classList.toggle('is-active', active);
    button.setAttribute('aria-selected', String(active));
  });
}

function renderGalleryTabs() {
  const host = document.getElementById('gallery-tabs');
  if (!host) return;
  host.innerHTML = galleryTabsHtml(state.galleryTab);

  host.addEventListener('click', (event) => {
    const button = event.target.closest('[data-gallery-tab]');
    if (!button) return;
    const id = button.dataset.galleryTab;
    setGalleryTab(id);
    const target = document.getElementById(id);
    if (target) target.scrollIntoView({ behavior: 'smooth', block: 'start' });
  });

  host.addEventListener('keydown', (event) => {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const items = [...host.querySelectorAll('[data-gallery-tab]')];
    const current = items.indexOf(document.activeElement);
    if (current < 0) return;
    event.preventDefault();
    let next = current;
    if (event.key === 'ArrowLeft') next = (current - 1 + items.length) % items.length;
    if (event.key === 'ArrowRight') next = (current + 1) % items.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = items.length - 1;
    items[next].focus();
    items[next].click();
  });

  let ticking = false;
  const updateFromScroll = () => {
    ticking = false;
    let current = 'navigation';
    for (const tab of galleryTabs) {
      const element = document.getElementById(tab.id);
      if (!element) continue;
      if (element.getBoundingClientRect().top <= 140) current = tab.id;
    }
    if (window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4) {
      current = galleryTabs[galleryTabs.length - 1].id;
    }
    if (current !== state.galleryTab) setGalleryTab(current);
  };
  window.addEventListener('scroll', () => {
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(updateFromScroll);
  }, { passive: true });
}

function wireTablist(container) {
  if (!container) return;
  const buttons = () => [...container.querySelectorAll('[role="tab"]')];
  const activate = (button) => {
    buttons().forEach((item) => {
      const active = item === button;
      item.classList.toggle('is-active', active);
      item.setAttribute('aria-selected', String(active));
    });
  };
  container.addEventListener('click', (event) => {
    const button = event.target.closest('[role="tab"]');
    if (button) activate(button);
  });
  container.addEventListener('keydown', (event) => {
    if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
    const items = buttons();
    const current = items.indexOf(document.activeElement);
    if (current < 0) return;
    event.preventDefault();
    let next = current;
    if (event.key === 'ArrowLeft') next = (current - 1 + items.length) % items.length;
    if (event.key === 'ArrowRight') next = (current + 1) % items.length;
    if (event.key === 'Home') next = 0;
    if (event.key === 'End') next = items.length - 1;
    items[next].focus();
    activate(items[next]);
  });
}

function wireRankingSelection() {
  const body = document.getElementById('ranking-rows');
  if (!body) return;
  const select = (row) => {
    body.querySelectorAll('.ranking-row').forEach((item) => {
      const active = item === row;
      item.classList.toggle('is-selected', active);
      item.setAttribute('aria-selected', String(active));
    });
  };
  body.addEventListener('click', (event) => {
    const row = event.target.closest('.ranking-row');
    if (row) select(row);
  });
  body.addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const row = event.target.closest('.ranking-row');
    if (!row) return;
    event.preventDefault();
    select(row);
  });
}

function renderPagination() {
  const full = document.getElementById('pagination-full');
  const compact = document.getElementById('pagination-compact');
  if (full) full.innerHTML = paginationHtml(state.page, state.lastPage, false);
  if (compact) compact.innerHTML = paginationHtml(state.page, state.lastPage, true);
}

function wirePagination() {
  const stage = document.querySelector('.specimen--pagination');
  if (!stage) return;
  stage.addEventListener('click', (event) => {
    const button = event.target.closest('[data-page]');
    if (!button || button.disabled) return;
    const page = Number(button.dataset.page);
    if (!Number.isFinite(page) || page < 1 || page > state.lastPage || page === state.page) return;
    state.page = page;
    renderPagination();
  });
}

function render() {
  document.documentElement.dataset.theme = state.theme;
  const headerIcon = document.getElementById('page-header-icon');
  if (headerIcon) headerIcon.innerHTML = icon('gallery');
  renderThemeSwitch();
  renderNav();
  initStickyHeader();
  renderGalleryTabs();

  const tabs = document.getElementById('section-tabs-list');
  if (tabs) tabs.innerHTML = sectionTabsHtml('best');
  wireTablist(tabs);

  const modeTabs = document.getElementById('mode-tabs');
  if (modeTabs) modeTabs.innerHTML = modeTabsHtml('osu');
  wireTablist(modeTabs);

  const beatmapHost = document.getElementById('beatmap-cards');
  if (beatmapHost) beatmapHost.innerHTML = beatmaps.map(beatmapCard).join('');

  const rankingBody = document.getElementById('ranking-rows');
  if (rankingBody) rankingBody.innerHTML = rankingRows(players);
  wireRankingSelection();

  const scoreHost = document.getElementById('score-rows');
  if (scoreHost) scoreHost.innerHTML = scores.map(scoreRow).join('');

  renderPagination();
  wirePagination();
}

render();
