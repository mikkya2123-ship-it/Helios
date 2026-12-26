import { invoke, listen, isMock } from './api.js';
import { icon, navIcon, instanceArt } from './icons.js';
import { esc, fmtNum, fmtBytes, normalizeError, toast, loaderLabel, plural, fmtRelative } from './ui.js';
import { openModal, openDrawer, closeActiveModal, closeActiveDrawer, confirmDialog } from './modals.js';
import { initLiquidGlass, setGlassEnabled, setGlassMotion } from './glass.js';
import {
  createModalHtml,
  renderVersionModal,
  refreshLoaderVersions,
  refreshCombobox,
} from './views/create-instance.js';
import { createPlayView } from './views/play.js';
import { createInstancesView } from './views/instances.js';
import { createModsView } from './views/mods.js';
import { createServersView } from './views/servers.js';
import { createVersionsView } from './views/versions.js';
import { createSkinsView } from './views/skins.js';
import { createSettingsView } from './views/settings.js';
import { openAccountModal as openAccountModalView } from './views/account.js';
import { APP_DISPLAY_VERSION, openChangelogModal } from './views/update-modal.js';
import { openCrashModal } from './views/crash-modal.js';

const ROUTES = ['launch', 'instances', 'mods', 'servers', 'versions', 'skins', 'settings'];
const ROUTE_TITLES = {
  launch: 'Играть',
  instances: 'Инстансы',
  mods: 'SolsticeMods',
  servers: 'Серверы',
  versions: 'Версии',
  skins: 'Скины',
  settings: 'Настройки',
};

const state = {
  data: null,
  route: 'launch',
  running: new Map(),
  progress: new Map(),
  playTask: null,
  selectedInstanceId: null,
  modsTargetId: null,
  logs: new Map(),
  logsOpen: null,
  catalog: null,
  catalogLoadedAt: 0,
  loaderToken: 0,
  formToken: 0,
  taskSeq: 0,
  playPicks: new Map(),
  installedMods: new Map(),
  pendingModOpen: null,
  stopping: new Set(),
  modal: null,
  modsReloadToken: 0,
  instanceTab: 'overview',
  selectedServerId: null,
  serverTab: 'overview',
  serverLogs: new Map(),
  serverPings: new Map(),
  versions: { filter: 'all', query: '', items: [], total: 0, offset: 0, loading: false, error: null, loadedAt: 0 },
  mods: {
    projectType: 'mod',
    query: '',
    index: 'downloads',
    items: [],
    total: 0,
    offset: 0,
    limit: 18,
    loading: false,
    error: null,
    requestId: 0,
    installed: new Set(),
    loadingId: null,
  },
};

let currentView = null;
let currentViewName = null;
let bootstrapListenersBound = false;

function activeInstance() {
  if (!state.data) return null;
  const id = state.data.settings.activeInstance;
  return state.data.instances.find((i) => i.id === id) || state.data.instances[0] || null;
}

function modsTargetInstance() {
  if (!state.data) return null;
  if (!state.modsTargetId) return activeInstance();
  return state.data.instances.find((i) => i.id === state.modsTargetId) || activeInstance();
}

function isInstanceRunning(id) {
  return state.running.has(id) || Boolean(state.data?.running?.some((r) => r.instanceId === id));
}

const reducedMotionMedia = typeof window.matchMedia === 'function' ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;

function applySettingsToDom() {
  const s = state.data.settings;
  const theme = s.theme === 'minecraft' || s.theme === 'newyear' ? s.theme : 'observatory';
  const reduce = Boolean(s.reduceMotion);
  document.documentElement.dataset.theme = theme;
  document.body.classList.toggle('theme-minecraft', theme === 'minecraft');
  document.body.classList.toggle('theme-newyear', theme === 'newyear');
  document.body.classList.toggle('reduce-motion', reduce);
  syncNewYearOverlay(theme === 'newyear');
  setGlassEnabled(theme !== 'minecraft' && s.liquidGlass !== false);
  setGlassMotion(reduce || Boolean(reducedMotionMedia?.matches));
}

function syncNewYearOverlay(active) {
  let layer = document.getElementById('ny-decor');
  if (!active) {
    layer?.remove();
    return;
  }
  if (layer) return;
  layer = document.createElement('div');
  layer.id = 'ny-decor';
  layer.className = 'ny-decor';
  layer.setAttribute('aria-hidden', 'true');
  const flakes = Array.from({ length: 26 }, (_, i) => {
    const left = ((i * 37.3 + 9) % 100).toFixed(1);
    const size = (1.6 + (i % 4) * 0.9).toFixed(1);
    const dur = (11 + (i % 7) * 2.6).toFixed(1);
    const delay = (-(i * 1.9)).toFixed(1);
    const drift = ((i % 2 === 0 ? 1 : -1) * (12 + (i % 5) * 6)).toFixed(0);
    const op = (0.16 + (i % 4) * 0.09).toFixed(2);
    return `<span class="ny-flake-drop" style="--x:${left}%;--sz:${size}px;--dur:${dur}s;--del:${delay}s;--drift:${drift}px;--op:${op}"></span>`;
  }).join('');
  const swags = Array.from({ length: Math.max(15, Math.ceil((window.innerWidth || 1920) / 180) + 2) }, (_, s) => {
    const bulbs = [
      { x: 22.5, y: 4.2 },
      { x: 67.5, y: 6.7 },
      { x: 112.5, y: 6.7 },
      { x: 157.5, y: 4.2 },
    ]
      .map((pt, b) => {
        const idx = s * 4 + b;
        const c = ((s + b) % 4) + 1;
        const dur = (2.6 + (idx % 3) * 0.65).toFixed(2);
        const del = (-((idx * 0.73) % 3.8)).toFixed(2);
        return `<span class="ny-bulb ny-bulb-${c}" style="left:${pt.x}px;top:${pt.y}px;--dur:${dur}s;--del:${del}s"></span>`;
      })
      .join('');
    return `<div class="ny-swag">
      <svg class="ny-wire-svg" width="180" height="16" viewBox="0 0 180 16" fill="none" aria-hidden="true">
        <path d="M 0 2 Q 90 12 180 2" stroke="rgba(4, 10, 12, 0.78)" stroke-width="2.2" stroke-linecap="round"/>
        <path d="M 0 2 Q 90 12 180 2" stroke="rgba(42, 74, 70, 0.92)" stroke-width="1.2" stroke-linecap="round"/>
        <path d="M 0 1.7 Q 90 11.7 180 1.7" stroke="rgba(243, 207, 122, 0.22)" stroke-width="0.6" stroke-linecap="round"/>
      </svg>
      ${bulbs}
    </div>`;
  }).join('');
  layer.innerHTML = `<div class="ny-garland-bar">${swags}</div><div class="ny-snow-layer">${flakes}</div>`;
  document.body.appendChild(layer);
}

reducedMotionMedia?.addEventListener?.('change', () => {
  if (state.data) applySettingsToDom();
});

function addIconGuards(root = document) {
  root.querySelectorAll('img[src^="https://"]').forEach((img) => {
    if (img.dataset.guarded) return;
    img.dataset.guarded = '1';
    img.addEventListener('error', () => {
      const wrap = img.parentElement;
      img.remove();
      if (wrap && !wrap.textContent.trim()) {
        wrap.classList.add('mod-icon-fallback');
        wrap.textContent = (wrap.dataset.monogram || '?').toUpperCase();
      }
    });
    if (img.complete && img.naturalWidth === 0 && img.getAttribute('src')) img.dispatchEvent(new Event('error'));
  });
}

function renderTitlebar() {
  const brand = document.getElementById('titlebar-brand');
  if (brand && !brand.dataset.ready) {
    brand.dataset.ready = '1';
    brand.innerHTML = `<span class="wordmark">Helios</span><button type="button" class="titlebar-version" data-open-changelog title="Что нового в Helios ${APP_DISPLAY_VERSION}" aria-label="Версия ${APP_DISPLAY_VERSION} — что нового">${APP_DISPLAY_VERSION}</button>`;
    brand.addEventListener('click', (event) => {
      const btn = event.target.closest('[data-open-changelog]');
      if (!btn) return;
      openChangelogModal(ctx);
    });
  }
  const controls = document.getElementById('win-controls');
  if (controls && !controls.dataset.ready) {
    controls.dataset.ready = '1';
    controls.innerHTML = `
      <button type="button" class="win-btn minimize" data-win="minimize" aria-label="Свернуть окно">${icon('minus', 15)}</button>
      <button type="button" class="win-btn maximize" data-win="toggleMaximize" aria-label="Развернуть окно">${icon('square', 13)}</button>
      <button type="button" class="win-btn close" data-win="close" aria-label="Закрыть окно">${icon('x', 15)}</button>`;
    controls.addEventListener('click', (event) => {
      const btn = event.target.closest('[data-win]');
      if (!btn) return;
      if (btn.dataset.win === 'minimize') btn.blur();
      invoke('window_control', { action: btn.dataset.win }).catch(() => {});
    });
  }
}

const RAIL_STORAGE_KEY = 'helios.railExpanded';
let railExpanded = false;
try {
  railExpanded = localStorage.getItem(RAIL_STORAGE_KEY) === '1';
} catch {
  railExpanded = false;
}

function syncRailExpanded() {
  const shell = document.querySelector('.app-shell');
  if (shell) shell.classList.toggle('rail-expanded', railExpanded);
  const toggle = document.querySelector('[data-toggle-rail]');
  if (toggle) {
    const label = railExpanded ? 'Свернуть меню' : 'Развернуть меню';
    toggle.setAttribute('aria-expanded', railExpanded ? 'true' : 'false');
    toggle.setAttribute('aria-label', label);
    toggle.title = label;
  }
}

function renderRail() {
  const rail = document.getElementById('rail');
  if (!rail || !state.data) return;
  syncRailExpanded();
  const active = activeInstance();
  const instances = state.data.instances || [];
  const others = instances.filter((i) => i.id !== active?.id).slice(0, 3);
  const account = state.data.account;
  const serversCount = (state.data.settings?.servers || []).length;
  const navItems = [
    ['launch', 'play', 'Играть'],
    ['instances', 'layers', 'Инстансы', instances.length],
    ['mods', 'prism', 'SolsticeMods'],
    ['servers', 'server', 'Серверы', serversCount || undefined],
    ['versions', 'stack', 'Версии'],
    ['skins', 'skin', 'Скины'],
  ];
  const navHtml = navItems
    .map(
      ([route, ic, label, count]) => `<button type="button" class="nav-item${state.route === route ? ' active' : ''}" data-nav="${route}" aria-current="${state.route === route ? 'page' : 'false'}" title="${esc(count !== undefined ? `${label} (${count})` : label)}" aria-label="${esc(label)}">
        <span class="nav-ic">${navIcon(ic, 20)}</span>
        <span class="nav-label">${label}</span>
        ${count !== undefined ? `<span class="nav-count">${count}</span>` : ''}
      </button>`
    )
    .join('');

  const quickInner = active
    ? `${
        others.length
          ? `<div class="rail-quick" role="group" aria-label="Другие инстансы">
              ${others
                .map(
                  (inst) => `<button type="button" class="quick-item" data-activate="${esc(inst.id)}" title="${esc(inst.name)}: ${esc(loaderLabel(inst.loader))} ${esc(inst.versionId)}">
                    <span class="qi-name">${esc(inst.name)}</span>
                    <span class="qi-ver">${esc(inst.versionId)}</span>
                  </button>`
                )
                .join('')}
            </div>`
          : ''
      }
      ${
        instances.length > 4
          ? `<button type="button" class="quick-item" data-nav="instances"><span class="qi-name">Все инстансы</span><span class="qi-ver">${instances.length}</span></button>`
          : ''
      }`
    : '';

  const toggleLabel = railExpanded ? 'Свернуть меню' : 'Развернуть меню';
  rail.innerHTML = `
    <button type="button" class="nav-item rail-toggle" data-toggle-rail aria-expanded="${railExpanded ? 'true' : 'false'}" aria-controls="rail-nav" title="${toggleLabel}" aria-label="${toggleLabel}">
      <span class="nav-ic rail-toggle-ic">${navIcon('chevronRight', 19)}</span>
      <span class="nav-label">Свернуть</span>
    </button>
    <nav class="rail-nav" id="rail-nav" aria-label="Основная навигация">
      ${navHtml}
    </nav>
    ${
      active
        ? `<button type="button" class="active-instance" data-nav="launch" title="${esc(active.name)} · ${esc(loaderLabel(active.loader))} ${esc(active.versionId)}" aria-label="${esc(active.name)}">
            ${instanceArt(active.avatar, 38)}
            <span class="ai-body">
              <span class="ai-name">${esc(active.name)}</span>
              <span class="ai-meta">${esc(loaderLabel(active.loader))} · ${esc(active.versionId)}</span>
            </span>
          </button>
          ${quickInner ? `<div class="rail-quick-wrap"><div class="rail-quick-inner">${quickInner}</div></div>` : ''}`
        : `<button type="button" class="nav-item rail-create" data-activate="" data-open-create="1" title="Создать первый инстанс" aria-label="Создать первый инстанс">
            <span class="nav-ic">${navIcon('plus', 20)}</span>
            <span class="nav-label">Создать инстанс</span>
          </button>`
    }
    <div class="rail-spacer"></div>
    <button type="button" class="nav-item rail-settings${state.route === 'settings' ? ' active' : ''}" data-nav="settings" aria-current="${state.route === 'settings' ? 'page' : 'false'}" title="Настройки" aria-label="Настройки">
      <span class="nav-ic">${navIcon('settings', 20)}</span>
      <span class="nav-label">Настройки</span>
    </button>
    <button type="button" class="account-chip" data-open-account title="${esc(account.loggedIn ? account.name : 'Профиль и аккаунт')}" aria-label="Профиль и аккаунт">
      <span class="account-avatar" aria-hidden="true">${account.loggedIn ? esc((account.name || '?').slice(0, 1).toUpperCase()) : icon('user', 16)}</span>
      <span class="account-body">
        <span class="account-name">${account.loggedIn ? esc(account.name) : account.rememberedName ? 'Войти снова' : 'Войти в профиль'}</span>
        <span class="account-kind">${account.loggedIn ? (account.offline ? 'Локальный профиль · офлайн' : 'Microsoft · лицензия') : account.rememberedName ? `Сессия ${esc(account.rememberedName)} завершена` : 'Microsoft или локальный'}</span>
      </span>
      <span class="account-chevron">${icon('chevronRight', 15)}</span>
    </button>`;
}


function bindBootstrapListeners() {
  if (bootstrapListenersBound) return;
  bootstrapListenersBound = true;

  const rail = document.getElementById('rail');
  rail.addEventListener('click', async (event) => {
    const toggleBtn = event.target.closest('[data-toggle-rail]');
    if (toggleBtn) {
      railExpanded = !railExpanded;
      try {
        localStorage.setItem(RAIL_STORAGE_KEY, railExpanded ? '1' : '0');
      } catch {
        /* ignore storage errors */
      }
      syncRailExpanded();
      return;
    }
    const createBtn = event.target.closest('[data-open-create]');
    if (createBtn) {
      openCreateModal();
      return;
    }
    const nav = event.target.closest('[data-nav]');
    if (nav) {
      closeActiveDrawer();
      navigate(nav.dataset.nav);
      return;
    }
    const account = event.target.closest('[data-open-account]');
    if (account) {
      openAccountModal();
      return;
    }
    const quick = event.target.closest('[data-activate]');
    if (quick && quick.dataset.activate) {
      await activateInstance(quick.dataset.activate, true);
    }
  });
}

function navigate(route, { force = false } = {}) {
  if (!ROUTES.includes(route)) route = 'launch';
  const changed = state.route !== route;
  state.route = route;
  const target = `#/${route}`;
  if (location.hash !== target) history.replaceState(null, '', target);
  renderRail();
  renderView({ keepScroll: !changed && !force, resetScroll: changed || force });
}

function renderRoute() {
  renderRail();
  renderView({ resetScroll: true });
}

function renderView({ keepScroll = false } = {}) {
  const host = document.getElementById('view');
  const main = document.getElementById('main');
  if (!host || !state.data) return;
  const root = document.createElement('div');
  root.className = 'view';
  root.id = 'view';
  root.setAttribute('aria-live', 'off');
  host.replaceWith(root);
  const scroll = keepScroll ? main.scrollTop : 0;
  try {
    if (currentViewName !== state.route) {
      currentView = makeView(state.route);
      currentViewName = state.route;
    }
    root.innerHTML = currentView.render();
    currentView.mount?.(root);
    addIconGuards(root);
    initLiquidGlass(root);
    if (keepScroll) main.scrollTop = scroll;
    else main.scrollTop = 0;
  } catch (error) {
    console.error('View render failed', error);
    root.innerHTML = `<div class="view"><div class="notice notice-error">${icon('alert', 18)}<div><strong>Не удалось отрисовать раздел.</strong><br>${esc(normalizeError(error))}</div></div></div>`;
  }
}

function makeView(route) {
  switch (route) {
    case 'instances':
      return createInstancesView(ctx);
    case 'mods':
      return createModsView(ctx);
    case 'servers':
      return createServersView(ctx);
    case 'versions':
      return createVersionsView(ctx);
    case 'skins':
      return createSkinsView(ctx);
    case 'settings':
      return createSettingsView(ctx);
    default:
      return createPlayView(ctx);
  }
}

async function refreshBootstrap(showError = false) {
  try {
    const data = await invoke('bootstrap');
    applyBootstrap(data);
    return data;
  } catch (error) {
    if (showError) toast(normalizeError(error), 'error');
    return null;
  }
}

function applyBootstrap(data) {
  state.data = data;
  state.running.clear();
  for (const r of data.running || []) state.running.set(r.instanceId, { pid: r.pid, startedAt: r.startedAt });
  const ids = new Set(data.instances.map((i) => i.id));
  const activeId = data.settings.activeInstance || data.instances[0]?.id || null;
  if (!ids.has(state.selectedInstanceId)) state.selectedInstanceId = activeId;
  if (!ids.has(state.modsTargetId)) {
    const candidate = data.instances.find((i) => i.id === activeId) || data.instances[0] || null;
    state.modsTargetId = candidate ? candidate.id : null;
  }
  if (!state.data?.settings?.servers?.some((s) => s.id === state.selectedServerId)) {
    state.selectedServerId = state.data?.settings?.servers?.[0]?.id || null;
  }
  if (!state.data.versions && state.catalog) state.data.versions = state.catalog;
  applySettingsToDom();
  renderTitlebar();
  renderRail();
}

async function activateInstance(id, goLaunch = false) {
  if (!state.data.instances.some((i) => i.id === id)) return;
  if (state.data.settings.activeInstance !== id) {
    state.data.settings.activeInstance = id;
    try {
      await invoke('set_active_instance', { instanceId: id });
    } catch (error) {
      toast(normalizeError(error), 'error');
    }
    await refreshBootstrap(false);
  }
  state.selectedInstanceId = id;
  if (goLaunch) navigate('launch', { force: true });
  else if (state.route === 'launch') renderView({ keepScroll: true });
}

async function ensureCatalog(force = false) {
  if (!force && state.catalog && Date.now() - state.catalogLoadedAt < 10 * 60 * 1000) return state.catalog;
  const catalog = await invoke('get_versions', { refresh: Boolean(force) });
  state.catalog = catalog;
  state.catalogLoadedAt = Date.now();
  if (state.data) state.data.versions = catalog;
  return catalog;
}

async function refreshCatalog() {
  return ensureCatalog(true);
}

async function openCreateModal(prefill = {}) {
  if (!state.data.account.loggedIn) {
    toast('Сначала войдите в профиль или создайте локальный: Minecraft должен знать ваше имя.', 'info');
    openAccountModal();
    return;
  }
  const active = activeInstance();
  const loaderPref = prefill.loader || (active?.loader && active.loader !== 'vanilla' ? active.loader : 'fabric');
  state.data.form = {
    name: prefill.name || '',
    avatar: prefill.avatar || 'default',
    versionId: prefill.versionId || '',
    loader: loaderPref,
    loaderVersion: '',
    memoryMb: state.data.settings.defaultMemoryMb || 4096,
    resolution: null,
  };
  state.data.comboQuery = '';
  state.data.loaderVersions = { loading: false, error: null, items: [] };
  const token = ++state.formToken;
  const modal = openModal({
    className: 'modal-wide',
    labelledBy: 'modal-title',
    html: createModalHtml(ctx),
    onClose: () => {
      if (state.modal === modal) state.modal = null;
    },
    onMount: (el, ctl) => {
      state.modal = ctl;
      renderVersionModal(el, ctx);
    },
  });
  state.modal = modal;
  try {
    const catalog = await ensureCatalog();
    if (token !== state.formToken || !state.modal || !state.modal.el.isConnected) return;
    const form = state.data.form;
    if (!form.versionId) form.versionId = catalog.latestRelease;
    const input = state.modal.el.querySelector('[data-version-input]');
    if (input) input.value = form.versionId;
    const hint = state.modal.el.querySelector('.combo + .field-hint, .field .field-hint');
    const hintP = state.modal.el.querySelector('[data-version-input]')?.closest('.field')?.querySelector('.field-hint');
    if (hintP) {
      hintP.innerHTML = `${catalog.counts.total} версий из официального каталога Mojang: релизы, снапшоты, старые альфы и беты. <button type="button" class="link-btn" data-refresh-versions>Обновить</button>`;
    }
    void hint;
    refreshCombobox(ctx);
    await loadLoaderVersions(form.versionId, form.loader);
  } catch (error) {
    if (token !== state.formToken) return;
    const hintP = state.modal?.el.querySelector('[data-version-input]')?.closest('.field')?.querySelector('.field-hint');
    if (hintP) hintP.textContent = `Не удалось загрузить каталог версий: ${normalizeError(error)}`;
  }
}

async function loadLoaderVersions(versionId, loader) {
  if (!state.modal || !state.data.form) return;
  const token = ++state.loaderToken;
  state.data.form.loaderVersion = '';
  if (!versionId) {
    state.data.loaderVersions = { loading: false, error: null, items: [] };
    refreshLoaderVersions(ctx, state.modal.el);
    return;
  }
  if (loader === 'vanilla') {
    state.data.loaderVersions = { loading: false, error: null, items: [] };
    refreshLoaderVersions(ctx, state.modal.el);
    return;
  }
  state.data.loaderVersions = { loading: true, error: null, items: [] };
  refreshLoaderVersions(ctx, state.modal.el);
  try {
    const items = await invoke('get_loader_versions', { mcVersion: versionId, loader });
    if (token !== state.loaderToken || !state.modal || !state.modal.el.isConnected) return;
    state.data.loaderVersions = { loading: false, error: null, items };
    if (items.length) state.data.form.loaderVersion = (items.find((v) => v.stable) || items[0]).version;
  } catch (error) {
    if (token !== state.loaderToken || !state.modal || !state.modal.el.isConnected) return;
    state.data.loaderVersions = { loading: false, error: normalizeError(error), items: [] };
  }
  refreshLoaderVersions(ctx, state.modal.el);
}

function openAccountModal(opts) {
  openAccountModalView(ctx, opts);
}

async function launchInstance(instanceId, opts = {}) {
  if (!state.data.account.loggedIn) {
    toast('Войдите в профиль, чтобы запустить игру.', 'info');
    openAccountModal();
    return;
  }
  if (isInstanceRunning(instanceId)) {
    toast('Этот инстанс уже запущен.', 'info');
    return;
  }
  if (state.playTask && state.playTask.instanceId === instanceId && !state.playTask.failed && !state.playTask.event?.done) {
    return;
  }
  const taskId = `launch-${instanceId.slice(0, 8)}-${++state.taskSeq}`;
  const initial = {
    taskId,
    stage: 'manifest',
    label: opts.quickPlayWorld ? `Запуск в мир «${opts.quickPlayWorld}»…` : opts.quickPlayServer ? `Подключение к ${opts.quickPlayServer}…` : 'Получаем описание версии…',
    current: 0,
    total: 0,
    percent: 0,
    indeterminate: true,
    done: false,
    error: null,
  };
  state.progress.set(taskId, initial);
  state.playTask = { taskId, instanceId, event: initial, failed: false, createdAt: Date.now() };
  document.body.classList.add('is-launching');
  navigate('launch', { force: true });
  try {
    await invoke('launch_instance', {
      instanceId,
      taskId,
      quickPlayWorld: opts.quickPlayWorld || null,
      quickPlayServer: opts.quickPlayServer || null,
    });
  } catch (error) {
    const message = normalizeError(error);
    const last = state.progress.get(taskId) || initial;
    const failed = { ...last, taskId, stage: 'error', label: 'Запуск не удался', done: true, error: message };
    state.progress.set(taskId, failed);
    if (state.playTask && state.playTask.taskId === taskId) {
      state.playTask.event = failed;
      state.playTask.failed = true;
    }
    document.body.classList.remove('is-launching');
    applyProgressUI(failed);
    if (state.route === 'launch') renderView({ keepScroll: false });
    toast(message, 'error', 7000);
  }
}

async function stopInstance(instanceId) {
  const inst = state.data.instances.find((i) => i.id === instanceId);
  const ok = await confirmDialog({
    title: 'Остановить игру?',
    message: `Процесс Minecraft для «${inst?.name || 'инстанса'}» будет завершён.\nНесохранённый прогресс мира может быть потерян.`,
    confirmText: 'Остановить игру',
    danger: true,
  });
  if (!ok) return;
  state.stopping.add(instanceId);
  try {
    await invoke('stop_game', { instanceId });
    toast('Останавливаем Minecraft…', 'info');
  } catch (error) {
    state.stopping.delete(instanceId);
    toast(normalizeError(error), 'error');
  }
}

async function toggleLogs(instanceId) {
  if (state.logsOpen === instanceId) {
    state.logsOpen = null;
    renderView({ keepScroll: true });
    return;
  }
  state.logsOpen = instanceId;
  try {
    const lines = await invoke('read_game_log', { instanceId, lines: 120 });
    state.logs.set(instanceId, Array.isArray(lines) ? lines.slice(-300) : []);
  } catch (error) {
    toast(normalizeError(error), 'info');
  }
  if (state.route === 'launch') renderView({ keepScroll: true });
}

function setProgressEntry(taskId, payload) {
  state.progress.delete(taskId);
  state.progress.set(taskId, payload);
  while (state.progress.size > 40) {
    const oldest = state.progress.keys().next().value;
    if (oldest === state.playTask?.taskId) break;
    state.progress.delete(oldest);
  }
}

function applyProgressUI(ev) {
  const taskId = ev.taskId;
  const escapedTaskId = CSS.escape(String(taskId));
  const stageMap = {
    manifest: 'Версия',
    loader: 'Загрузчик',
    java: 'Java',
    client: 'Клиент',
    libraries: 'Библиотеки',
    natives: 'Нативы',
    assets: 'Ресурсы',
    mod: 'Мод',
    modpack: 'Модпак',
    launch: 'Запуск',
    done: 'Готово',
    error: 'Ошибка',
  };
  document.querySelectorAll(`[data-progress-for="${escapedTaskId}"]`).forEach((panel) => {
    const isError = Boolean(ev.error);
    panel.classList.toggle('is-error', isError);
    panel.classList.toggle('is-done', Boolean(ev.done && !isError));
    const stage = panel.querySelector('[data-p-stage]');
    const percent = panel.querySelector('[data-p-percent]');
    const label = panel.querySelector('[data-p-label]');
    const bar = panel.querySelector('[data-p-bar]');
    const fill = panel.querySelector('[data-p-fill]');
    const foot = panel.querySelector('[data-p-foot]');
    const errEl = panel.querySelector('[data-p-error]');
    const pct = Math.max(0, Math.min(100, Number(ev.percent) || 0));
    if (stage) stage.textContent = isError ? 'Ошибка' : utilStage(ev.stage, stageMap);
    if (percent) percent.textContent = isError ? '-' : ev.done ? 'Готово' : ev.indeterminate ? '…' : `${Math.round(pct)}%`;
    if (label) label.textContent = isError ? 'Не удалось выполнить запуск' : ev.label || 'Подготовка…';
    if (bar) bar.classList.toggle('indeterminate', Boolean(ev.indeterminate && !ev.done && !isError));
    if (fill) fill.style.width = ev.indeterminate && !ev.done ? '' : `${pct}%`;
    if (foot) {
      if (isError) foot.textContent = 'Проверьте подключение и попробуйте снова';
      else if (ev.total > 0) foot.textContent = `${fmtBytes(ev.current || 0)} из ${fmtBytes(ev.total)}`;
      else foot.textContent = 'Проверка и загрузка официальных файлов';
    }
    if (errEl) {
      errEl.hidden = !isError;
      errEl.textContent = isError ? ev.error : '';
    }
  });
  document.querySelectorAll(`[data-progress-caption-for="${escapedTaskId}"]`).forEach((cap) => {
    if (ev.error) cap.textContent = 'Запуск остановлен';
    else if (ev.done) cap.textContent = ev.label || 'Готово';
    else cap.textContent = ev.indeterminate ? ev.label || 'Подготовка…' : `${ev.label || 'Подготовка…'} · ${Math.round(Number(ev.percent) || 0)}%`;
  });
}

function utilStage(stage, map) {
  return map[stage] || stage || 'Подготовка';
}

function appendLogDom(instanceId, line) {
  const escapedId = CSS.escape(String(instanceId));
  document.querySelectorAll(`[data-log-box="${escapedId}"]`).forEach((box) => {
    const div = document.createElement('div');
    div.textContent = line;
    box.appendChild(div);
    while (box.children.length > 260) box.firstElementChild.remove();
    box.scrollTop = box.scrollHeight;
  });
}

async function getInstalledMods(instanceId, force = false) {
  if (!instanceId) return [];
  if (!force && state.installedMods.has(instanceId)) return state.installedMods.get(instanceId);
  try {
    const mods = await invoke('list_instance_mods', { instanceId });
    state.installedMods.set(instanceId, Array.isArray(mods) ? mods : []);
    return state.installedMods.get(instanceId);
  } catch {
    return [];
  }
}

function notifyModsChanged(instanceId, mods) {
  window.dispatchEvent(new CustomEvent('helios:mods-changed', { detail: { instanceId, mods } }));
}

async function installLatestForTarget(project, buttonEl) {
  const target = modsTargetInstance();
  if (!target) {
    toast('Сначала создайте инстанс.', 'info');
    return false;
  }
  const type = project.projectType || project.project_type || 'mod';
  if ((type === 'mod' || type === 'modpack') && target.loader === 'vanilla') {
    toast('Ванильный инстанс не поддерживает моды. Выберите Fabric, Forge, NeoForge или Quilt во вкладке «Инстансы».', 'error');
    return false;
  }
  if (isInstanceRunning(target.id)) {
    toast('Закройте игру перед установкой модов в этот инстанс.', 'error');
    return false;
  }
  const original = buttonEl ? buttonEl.innerHTML : '';
  const setBusy = (text) => {
    if (!buttonEl) return;
    buttonEl.disabled = true;
    buttonEl.classList.add('is-busy');
    buttonEl.innerHTML = `${icon('refresh', 14, 'spin')}<span>${esc(text)}</span>`;
  };
  const reset = () => {
    if (!buttonEl) return;
    buttonEl.disabled = false;
    buttonEl.classList.remove('is-busy');
    buttonEl.innerHTML = original;
  };
  setBusy(type === 'modpack' ? 'Собираем…' : 'Ставим…');
  try {
    const versions = await invoke('modrinth_versions', {
      projectId: project.projectId,
      projectType: type,
      gameVersion: target.versionId,
      loader: target.loader,
    });
    if (!versions || !versions.length) {
      reset();
      toast(`Нет совместимой версии для ${loaderLabel(target.loader)} ${target.versionId}. Откройте карточку проекта и посмотрите другие версии.`, 'info', 5600);
      return false;
    }
    const version = versions[0];
    const taskId = `install-${project.projectId}-${++state.taskSeq}`;
    if (type === 'modpack') {
      setBusy('Собираем…');
      const data = await invoke('install_modpack', { versionId: version.id, taskId });
      applyBootstrap(data);
      state.selectedInstanceId = data.settings.activeInstance;
      toast(`Модпак «${project.title}» установлен как новый инстанс.`, 'success', 5600);
      return true;
    }
    const fresh = await invoke('install_mod', {
      instanceId: target.id,
      projectId: project.projectId,
      versionId: version.id,
      taskId,
    });
    const list = Array.isArray(fresh) ? fresh : await getInstalledMods(target.id, true);
    state.installedMods.set(target.id, list);
    notifyModsChanged(target.id, list);
    reset();
    toast(`«${project.title}» установлен в «${target.name}».${type === 'shader' ? ' Для шейдеров нужен Iris или OptiFine.' : ''}`, 'success', 5000);
    return true;
  } catch (error) {
    reset();
    toast(normalizeError(error), 'error', 6500);
    return false;
  }
}

async function getPlayPicks(instance, force = false) {
  const projectType = instance.loader === 'vanilla' ? 'shader' : 'mod';
  const key = `${instance.id}:${instance.loader}:${instance.versionId}`;
  const cached = state.playPicks.get(key);
  if (!force && cached?.hits && Date.now() - cached.at < 5 * 60 * 1000) return cached;
  try {
    const result = await invoke('modrinth_search', {
      query: '',
      projectType,
      loader: instance.loader === 'vanilla' ? '' : instance.loader,
      gameVersion: instance.versionId,
      index: 'downloads',
      offset: 0,
      limit: 5,
    });
    const entry = { at: Date.now(), hits: result.hits || [], total: result.totalHits ?? result.total_hits ?? 0 };
    state.playPicks.set(key, entry);
    return entry;
  } catch (error) {
    state.playPicks.delete(key);
    throw error;
  }
}

async function openInMods(projectId, projectType = 'mod') {
  state.pendingModOpen = { projectId, projectType };
  if (state.modsTargetId == null) state.modsTargetId = activeInstance()?.id || null;
  const target = modsTargetInstance();
  if (projectType) state.mods.projectType = projectType;
  if (state.route === 'mods') {
    renderView({ keepScroll: false });
  } else {
    navigate('mods');
  }
  void target;
}

function openModsSearch(query, projectType = 'mod') {
  const q = String(query || '').trim();
  state.mods.projectType = projectType || 'mod';
  state.mods.query = q;
  state.mods.index = q ? 'relevance' : 'downloads';
  state.mods.offset = 0;
  state.mods.items = [];
  state.mods.total = 0;
  state.mods.error = null;
  if (state.modsTargetId == null) state.modsTargetId = activeInstance()?.id || null;
  closeActiveModal();
  closeActiveDrawer();
  if (state.route === 'mods') {
    renderView({ keepScroll: false });
  } else {
    navigate('mods');
  }
}

async function openExternal(url) {
  try {
    await invoke('open_external', { url });
  } catch (error) {
    toast(normalizeError(error), 'error');
  }
}

async function saveSettingsPatch(patch) {
  const data = await invoke('save_settings', { patch });
  applyBootstrap(data);
  return data;
}

function openExportMrpackModal(instanceId) {
  const inst = state.data?.instances?.find((i) => i.id === instanceId);
  if (!inst) return;
  const modal = openModal({
    className: 'modal-confirm',
    labelledBy: 'export-mrpack-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="export-mrpack-title" class="modal-title">Экспорт «${esc(inst.name)}»</h2>
          <p class="modal-sub">Упакуем моды, конфиги, ресурспаки и шейдеры в один файл <code>.mrpack</code> — можно скинуть другу.</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body">
        <label class="checkbox-row"><input type="checkbox" id="export-include-worlds"> Включить миры (папка <code>saves/</code> — файл может стать большим)</label>
      </div>
      <footer class="modal-foot">
        <button type="button" class="btn btn-quiet" data-close>Отмена</button>
        <button type="button" class="btn btn-primary" data-do-export>${icon('upload', 15)} Сохранить .mrpack</button>
      </footer>`,
  });
  const btn = modal.el.querySelector('[data-do-export]');
  btn?.addEventListener('click', async () => {
    const includeWorlds = Boolean(modal.el.querySelector('#export-include-worlds')?.checked);
    btn.disabled = true;
    btn.innerHTML = `${icon('refresh', 14, 'spin')} Упаковываем…`;
    try {
      const savedPath = await invoke('export_instance_mrpack', { instanceId, includeWorlds });
      modal.close();
      if (savedPath) toast(`Сборка сохранена: ${savedPath}`, 'success', 6000);
    } catch (error) {
      btn.disabled = false;
      btn.innerHTML = `${icon('upload', 15)} Сохранить .mrpack`;
      toast(normalizeError(error), 'error', 6500);
    }
  });
}

async function importInstanceMrpack() {
  const taskId = `import-${++state.taskSeq}`;
  toast('Выберите файл .mrpack…', 'info', 2500);
  try {
    const data = await invoke('import_instance_mrpack', { taskId });
    if (!data) return;
    applyBootstrap(data);
    state.selectedInstanceId = data.settings.activeInstance;
    renderView({ keepScroll: false });
    toast('Сборка импортирована! Нажмите «Играть», чтобы запустить.', 'success', 5600);
  } catch (error) {
    toast(normalizeError(error), 'error', 6500);
  }
}

const ctx = {
  api: { invoke, listen },
  isMock,
  state,
  toast,
  confirmDialog,
  openModal,
  openDrawer,
  closeModal: closeActiveModal,
  closeDrawer: closeActiveDrawer,
  renderRail,
  get activeInstance() {
    return activeInstance();
  },
  get data() {
    return state.data;
  },
  get modsTarget() {
    return modsTargetInstance();
  },
  get modal() {
    return state.modal;
  },
  navigate,
  renderView,
  rerender: (opts) => renderView(opts || { keepScroll: true }),
  applyBootstrap,
  refreshBootstrap,
  ensureCatalog,
  refreshCatalog,
  loadLoaderVersions,
  refreshCombobox: () => refreshCombobox(ctx),
  refreshLoaderVersions: () => refreshLoaderVersions(ctx, state.modal?.el),
  openCreateModal,
  openAccountModal,
  activateInstance,
  launchInstance,
  stopInstance,
  isRunning: isInstanceRunning,
  toggleLogs,
  installLatestForTarget,
  getInstalledMods,
  notifyModsChanged,
  addIconGuards,
  getPlayPicks,
  openInMods,
  openModsSearch,
  openServerInHub(id, tab = 'overview') {
    if (id) state.selectedServerId = id;
    if (tab) state.serverTab = tab;
    navigate('servers', { force: true });
  },
  openExternal,
  openChangelogModal: () => openChangelogModal(ctx),
  openCrashModal: (id, code) => openCrashModal(ctx, id, code),
  openExportMrpackModal,
  importInstanceMrpack,
  saveSettingsPatch,
  refreshVersions: refreshCatalog,
  toastError: (error) => toast(normalizeError(error), 'error'),
};

async function bindBackendEvents() {
  await listen('download-progress', (payload) => {
    if (!payload || !payload.taskId) return;
    setProgressEntry(payload.taskId, payload);
    if (state.playTask && state.playTask.taskId === payload.taskId) {
      state.playTask.event = payload;
      if (payload.error) {
        state.playTask.failed = true;
        document.body.classList.remove('is-launching');
      }
    }
    applyProgressUI(payload);
  });

  await listen('game-started', async (payload) => {
    if (!payload?.instanceId) return;
    state.running.set(payload.instanceId, { pid: payload.pid, startedAt: payload.startedAt });
    if (state.playTask && state.playTask.instanceId === payload.instanceId) state.playTask = null;
    state.logsOpen = state.logsOpen || null;
    document.body.classList.remove('is-launching');
    await refreshBootstrap(false);
    if (state.route === 'launch' || state.route === 'instances') renderView({ keepScroll: false });
    const inst = state.data.instances.find((i) => i.id === payload.instanceId);
    toast(`Minecraft запущен${inst ? ` · «${inst.name}»` : ''}.`, 'success', 4200);
  });

  await listen('game-exit', async (payload) => {
    if (!payload?.instanceId) return;
    const wasStopping = state.stopping.delete(payload.instanceId);
    state.running.delete(payload.instanceId);
    await refreshBootstrap(false);
    if (state.route === 'launch' || state.route === 'instances') renderView({ keepScroll: true });
    if (wasStopping) toast('Игра остановлена.', 'info');
    else if (payload.code === 0 || payload.code === null || payload.code === undefined) toast('Игра завершена.', 'info');
    else {
      toast(`Игра завершилась с кодом ${payload.code}. Открываем разбор причины…`, 'error', 5500);
      void openCrashModal(ctx, payload.instanceId, payload.code);
    }
  });

  await listen('game-log', (payload) => {
    if (!payload?.instanceId || typeof payload.line !== 'string') return;
    const lines = state.logs.get(payload.instanceId) || [];
    lines.push(payload.line);
    if (lines.length > 300) lines.shift();
    state.logs.set(payload.instanceId, lines);
    if (state.logsOpen === payload.instanceId) appendLogDom(payload.instanceId, payload.line);
  });

  await listen('server-log', (payload) => {
    if (!payload?.serverId || typeof payload.line !== 'string') return;
    const lines = state.serverLogs.get(payload.serverId) || [];
    lines.push(payload.line);
    if (lines.length > 400) lines.shift();
    state.serverLogs.set(payload.serverId, lines);
    if (state.route === 'servers') {
      const box = document.querySelector(`[data-srv-console="${CSS.escape(String(payload.serverId))}"]`);
      if (box) {
        if (box.textContent === 'Пока пусто. Запустите сервер или нажмите «Обновить лог».' || box.textContent === 'Загружаем лог…') {
          box.textContent = '';
        }
        box.textContent += (box.textContent ? '\n' : '') + payload.line;
        box.scrollTop = box.scrollHeight;
      }
    }
  });

  await listen('server-exit', (payload) => {
    if (!payload?.serverId) return;
    const code = payload.code;
    toast(`Локальный сервер остановлен${code !== null && code !== undefined ? ` (код ${code})` : ''}.`, code && code !== 0 ? 'error' : 'info', 4200);
    if (state.route === 'servers') renderView({ keepScroll: true });
  });
}

let mainScrollbarReady = false;

function initMainScrollbar() {
  if (mainScrollbarReady) return;
  const main = document.getElementById('main');
  const bar = document.getElementById('main-scrollbar');
  const thumb = document.getElementById('main-scrollbar-thumb');
  if (!main || !bar || !thumb) return;
  mainScrollbarReady = true;

  let raf = 0;
  let dragging = false;
  let dragStartY = 0;
  let dragStartScroll = 0;
  let observedView = null;

  const update = () => {
    raf = 0;
    const scrollHeight = main.scrollHeight;
    const clientHeight = main.clientHeight;
    const maxScroll = scrollHeight - clientHeight;
    const trackHeight = bar.clientHeight;
    if (maxScroll <= 1 || trackHeight <= 0) {
      bar.classList.add('is-hidden');
      thumb.style.height = '0px';
      thumb.style.transform = 'translateY(0px)';
      return;
    }
    bar.classList.remove('is-hidden');
    const thumbHeight = Math.max(36, Math.min(trackHeight, Math.round((clientHeight / scrollHeight) * trackHeight)));
    const maxTop = Math.max(0, trackHeight - thumbHeight);
    const top = maxScroll > 0 ? Math.max(0, Math.min(maxTop, (main.scrollTop / maxScroll) * maxTop)) : 0;
    thumb.style.height = `${thumbHeight}px`;
    thumb.style.transform = `translateY(${top}px)`;
  };

  const schedule = () => {
    if (!raf) raf = requestAnimationFrame(update);
  };

  main.addEventListener('scroll', schedule, { passive: true });
  window.addEventListener('resize', schedule, { passive: true });

  const ro = new ResizeObserver(schedule);
  ro.observe(main);
  ro.observe(bar);

  const watchView = () => {
    const next = main.firstElementChild;
    if (next === observedView) return;
    if (observedView) ro.unobserve(observedView);
    observedView = next;
    if (observedView) ro.observe(observedView);
    schedule();
  };

  const mo = new MutationObserver(watchView);
  mo.observe(main, { childList: true });
  watchView();

  thumb.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || bar.classList.contains('is-hidden')) return;
    event.preventDefault();
    event.stopPropagation();
    dragging = true;
    dragStartY = event.clientY;
    dragStartScroll = main.scrollTop;
    bar.classList.add('is-dragging');
    try {
      thumb.setPointerCapture(event.pointerId);
    } catch {
      /* ignore capture errors */
    }
  });

  thumb.addEventListener('pointermove', (event) => {
    if (!dragging) return;
    const trackHeight = bar.clientHeight;
    const thumbHeight = thumb.offsetHeight;
    const maxTop = Math.max(1, trackHeight - thumbHeight);
    const maxScroll = Math.max(0, main.scrollHeight - main.clientHeight);
    const delta = event.clientY - dragStartY;
    main.scrollTop = dragStartScroll + (delta / maxTop) * maxScroll;
  });

  const endDrag = (event) => {
    if (!dragging) return;
    dragging = false;
    bar.classList.remove('is-dragging');
    try {
      if (event?.pointerId !== undefined) thumb.releasePointerCapture(event.pointerId);
    } catch {
      /* ignore */
    }
  };
  thumb.addEventListener('pointerup', endDrag);
  thumb.addEventListener('pointercancel', endDrag);
  thumb.addEventListener('lostpointercapture', endDrag);

  bar.addEventListener('pointerdown', (event) => {
    if (event.target === thumb || event.button !== 0 || bar.classList.contains('is-hidden')) return;
    const rect = bar.getBoundingClientRect();
    const thumbHeight = thumb.offsetHeight;
    const maxTop = Math.max(1, rect.height - thumbHeight);
    const desiredTop = Math.max(0, Math.min(maxTop, event.clientY - rect.top - thumbHeight / 2));
    const maxScroll = Math.max(0, main.scrollHeight - main.clientHeight);
    main.scrollTo({ top: (desiredTop / maxTop) * maxScroll, behavior: 'smooth' });
  });

  schedule();
}

async function boot() {
  try {
    const data = await invoke('bootstrap');
    state.data = data;
    state.route = (() => {
      const hash = location.hash.replace(/^#\/?/, '');
      return ROUTES.includes(hash) ? hash : 'launch';
    })();
    if (location.hash !== `#/${state.route}`) history.replaceState(null, '', `#/${state.route}`);
    applyBootstrap(data);
    bindBootstrapListeners();
    await bindBackendEvents();
    renderRoute();
    initMainScrollbar();
    window.addEventListener('hashchange', () => {
      const hash = location.hash.replace(/^#\/?/, '');
      const route = ROUTES.includes(hash) ? hash : 'launch';
      if (route !== state.route) {
        closeActiveDrawer();
        state.route = route;
        renderRoute();
      }
    });
    window.addEventListener('keydown', (event) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
        if (document.documentElement.classList.contains('has-overlay')) return;
        event.preventDefault();
        navigate('mods');
        setTimeout(() => document.getElementById('mods-search')?.focus(), 80);
      }
    });
    window.addEventListener('helios:mods-changed', (event) => {
      const instanceId = event.detail?.instanceId;
      if (!instanceId) return;
      if (Array.isArray(event.detail?.mods)) {
        state.installedMods.set(instanceId, event.detail.mods);
      } else {
        state.installedMods.delete(instanceId);
      }
    });
    document.body.classList.add('ready');
  } catch (error) {
    console.error(error);
    const view = document.getElementById('view');
    if (view) {
      view.innerHTML = `<section class="view view-narrow"><div class="empty-state" style="margin-top:12vh">
        <h2>Helios не смог запуститься</h2>
        <p>${esc(normalizeError(error))}</p>
        <div class="empty-actions"><button type="button" class="btn btn-primary" id="boot-retry">Попробовать снова</button></div>
      </div></section>`;
      view.querySelector('#boot-retry')?.addEventListener('click', () => location.reload());
    }
  }
}

document.addEventListener('DOMContentLoaded', boot);

export { fmtNum, plural, fmtRelative, fmtBytes };
