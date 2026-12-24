import {
  beatmaps,
  pagination,
  players,
  scores,
  themes
} from './fixtures.js';
import {
  beatmapCard,
  icon,
  modeTabsHtml,
  navHtml,
  pageHeaderHtml,
  paginationHtml,
  rankingRows,
  scoreRow,
  sectionTabsHtml
} from './components.js';

const THEME_COLORS = {
  home: '#9488e0',
  beatmaps: '#5b9fe0',
  rankings: '#5cba8a',
  community: '#d9a05b',
  help: '#d98492'
};

const state = {
  theme: 'beatmaps',
  page: pagination.currentPage,
  lastPage: pagination.lastPage
};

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
      if (event.target.closest('a')) setOpen(false);
    });
  }
}

function renderThemeSwitch() {
  const host = document.getElementById('theme-switch');
  if (!host) return;
  host.innerHTML = Object.entries(themes).map(([key, theme]) => `<button class="theme-btn${key === state.theme ? ' is-active' : ''}" type="button" aria-pressed="${key === state.theme}" data-theme-key="${key}"><span class="theme-btn__dot" style="--theme-color:${THEME_COLORS[key]}" aria-hidden="true"></span>${theme.label}</button>`).join('');
  host.addEventListener('click', (event) => {
    const button = event.target.closest('[data-theme-key]');
    if (!button) return;
    state.theme = button.dataset.themeKey;
    document.documentElement.dataset.theme = state.theme;
    renderNav();
    host.querySelectorAll('[data-theme-key]').forEach((item) => {
      const active = item === button;
      item.classList.toggle('is-active', active);
      item.setAttribute('aria-pressed', String(active));
    });
    const header = document.getElementById('page-header-specimen');
    if (header) header.innerHTML = pageHeaderHtml(state.theme);
  });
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

function renderPagination() {
  const full = document.getElementById('pagination-full');
  const compact = document.getElementById('pagination-compact');
  if (full) full.innerHTML = paginationHtml(state.page, state.lastPage, false);
  if (compact) compact.innerHTML = paginationHtml(state.page, state.lastPage, true);
}

function wirePagination() {
  const stage = document.querySelector('.pagination-stage');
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

  renderNav();

  const header = document.getElementById('page-header-specimen');
  if (header) header.innerHTML = pageHeaderHtml(state.theme);
  renderThemeSwitch();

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

  const scoreHost = document.getElementById('score-rows');
  if (scoreHost) scoreHost.innerHTML = scores.map(scoreRow).join('');

  renderPagination();
  wirePagination();
}

render();
