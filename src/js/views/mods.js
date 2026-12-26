import { openCleanupModal } from './cleanup-modal.js';
import { icon } from '../icons.js';
import {
  esc,
  safeHttpsUrl,
  safeImgUrl,
  fmtNum,
  fmtFullNum,
  fmtDate,
  projectTypeLabel,
  projectTypePlural,
  formatGameVersionList,
  renderDescription,
  normalizeError,
  loaderLabel,
  plural,
  toast,
} from '../ui.js';

const LOADER_TYPES = new Set(['mod', 'modpack']);
const PROJECT_TYPES = ['mod', 'modpack', 'shader', 'resourcepack', 'datapack'];
const SEARCH_DATIVE = {
  mod: 'модам',
  modpack: 'модпакам',
  shader: 'шейдерам',
  resourcepack: 'ресурспакам',
  datapack: 'датапакам',
};

function typeLabelPlural(type) {
  return projectTypePlural(type);
}

function monogram(title) {
  return esc((title || '?').trim().slice(0, 1).toUpperCase());
}

function iconHtml(project, size = 54, url) {
  const src = safeImgUrl(url || project.iconUrl || project.icon_url);
  if (src) return `<span class="mod-icon" data-monogram="${monogram(project.title)}" style="width:${size}px;height:${size}px"><img src="${esc(src)}" alt="" loading="lazy"></span>`;
  return `<span class="mod-icon-fallback" style="width:${size}px;height:${size}px">${monogram(project.title)}</span>`;
}

function versionMatchesTarget(version, loader, gameVersion, projectType) {
  if (gameVersion && !(version.gameVersions || []).includes(gameVersion)) return false;
  if (LOADER_TYPES.has(projectType) && loader && !(version.loaders || []).includes(loader)) return false;
  return true;
}

function versionDependencies(version) {
  const deps = version.dependencies || [];
  return deps.filter((d) => d && d.project_id && d.dependency_type === 'required').map((d) => ({
    id: d.project_id,
    type: d.dependency_type,
  }));
}

function versionTypeLabel(type) {
  return ({ release: 'Релиз', beta: 'Бета', alpha: 'Альфа' }[type] || type || 'Версия');
}

function catalogErrorText(message) {
  const text = String(message || '').replace(/\s+/g, ' ').trim();
  if (/error sending request|failed to connect|timed out|время ожидания|connection refused|dns/i.test(text)) {
    return 'Не удалось связаться с каталогом Modrinth. Проверьте подключение к интернету и повторите запрос.';
  }
  return text.replace(/https?:\/\/\S+/g, 'адрес каталога').slice(0, 500);
}

export function createModsView(ctx) {
  let rootEl = null;
  let bound = false;
  let drawerCtl = null;
  let drawerProject = null;
  let drawerVersions = [];
  let drawerSelected = null;
  let drawerAvoid = [];
  let drawerShowAll = false;
  let drawerBodyExpanded = false;
  let drawerLoading = false;
  let drawerDepsToken = 0;
  let drawerInstalling = false;
  const searchListeners = {};
  const boundRoots = new WeakSet();
  const loadingIds = new Set();

  const state = ctx.state.mods;

  function syncInstalledBadge() {
    if (!rootEl?.isConnected) return;
    const btn = rootEl.querySelector('.subtab[data-type="installed"]');
    if (!btn) return;
    const t = target();
    const n = (t && ctx.state.installedMods.get(t.id)?.length) || 0;
    btn.innerHTML = `Установленные${n ? ` <span class="count">${n}</span>` : ''}`;
  }

  function target() {
    return ctx.modsTarget;
  }

  function isCompatibleTarget() {
    const t = target();
    if (!t) return false;
    if (state.projectType === 'mod' || state.projectType === 'modpack') return t.loader !== 'vanilla';
    return true;
  }

  function installedSet() {
    for (const m of state.installed) state.installed.delete(m);
    const t = target();
    const list = t ? ctx.state.installedMods.get(t.id) || [] : [];
    for (const m of list) state.installed.add(m.projectId);
    return state.installed;
  }

  function renderHeader() {
    return `<header class="view-head reveal" style="--i:0">
      <div>
        <h1>SolsticeMods</h1>
        <p>Живой каталог Modrinth: моды, модпаки, шейдеры и ресурспаки. Показываем только то, что совместимо с выбранным инстансом, и ставим файлы в его папку.</p>
      </div>
    </header>`;
  }

  function targetLabel(inst) {
    return inst ? `${inst.name} · ${loaderLabel(inst.loader)} ${inst.versionId}` : '';
  }

  function targetRefs() {
    if (!rootEl) return null;
    const picker = rootEl.querySelector('[data-target-picker]');
    const toggle = rootEl.querySelector('[data-target-toggle]');
    const drawer = rootEl.querySelector('[data-target-drawer]');
    if (!picker || !toggle || !drawer) return null;
    return { picker, toggle, drawer };
  }

  function setTargetDrawer(open) {
    const refs = targetRefs();
    if (!refs) return;
    refs.picker.classList.toggle('is-open', open);
    refs.toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
    refs.drawer.setAttribute('aria-hidden', open ? 'false' : 'true');
    if ('inert' in refs.drawer) refs.drawer.inert = !open;
    else if (open) refs.drawer.removeAttribute('inert');
    else refs.drawer.setAttribute('inert', '');
  }

  function closeTargetDrawer(focusToggle = false) {
    setTargetDrawer(false);
    if (focusToggle) targetRefs()?.toggle?.focus();
  }

  function renderControls() {
    const t = target();
    const installedCount = (t && ctx.state.installedMods.get(t.id)?.length) || 0;
    const browse = state.projectType !== 'installed';
    return `<div class="mods-controls reveal" style="--i:1">
      <div class="browse-bar" style="margin-bottom:12px">
        <div class="subtabs" role="tablist" aria-label="Тип контента">
          ${PROJECT_TYPES.map(
            (type) => `<button type="button" class="subtab${state.projectType === type ? ' active' : ''}" role="tab" aria-selected="${state.projectType === type}" data-type="${type}">${typeLabelPlural(type)}</button>`
          ).join('')}
          <button type="button" class="subtab${state.projectType === 'installed' ? ' active' : ''}" role="tab" aria-selected="${state.projectType === 'installed'}" data-type="installed">Установленные${installedCount ? ` <span class="count">${installedCount}</span>` : ''}</button>
        </div>
      </div>
      ${!browse ? '' : `
      <div class="browse-bar">
        <div class="lg search-shell" data-glass>
          <span class="lg__warp"></span><span class="lg__tint"></span>
          <span class="search-ic">${icon('search', 17)}</span>
          <input id="mods-search" type="search" placeholder="Поиск по ${esc(SEARCH_DATIVE[state.projectType] || typeLabelPlural(state.projectType).toLowerCase())}: например, Sodium или шейдеры" autocomplete="off" spellcheck="false" value="${esc(state.query)}" aria-label="Поиск в SolsticeMods">
        </div>
        <div class="filter-group">
          <label class="chip-select"><span class="sr-only">Сортировка</span>
            <select id="mods-sort" aria-label="Сортировка">
              <option value="downloads"${state.index === 'downloads' ? ' selected' : ''}>Скачиваемые</option>
              <option value="relevance"${state.index === 'relevance' ? ' selected' : ''}>По релевантности</option>
              <option value="follows"${state.index === 'follows' ? ' selected' : ''}>Отслеживаемые</option>
              <option value="newest"${state.index === 'newest' ? ' selected' : ''}>Новые</option>
              <option value="updated"${state.index === 'updated' ? ' selected' : ''}>Обновлённые</option>
            </select>
          </label>
        </div>
      </div>
      <div class="scope-line">
        <span class="scope-left">${icon('prism', 14)}
          ${
            t
              ? `Показываем: <strong>${esc(loaderLabel(t.loader))} · Minecraft ${esc(t.versionId)}</strong>${LOADER_TYPES.has(state.projectType) && t.loader === 'vanilla' ? ': ванильный инстанс не поддерживает моды, выберите другой тип или загрузчик' : ''}`
              : 'Инстанс не выбран. Создайте инстанс, чтобы устанавливать файлы.'
          }
        </span>
        ${ctx.data.instances.length ? `<div class="target-select">
          <span class="muted" id="mods-target-label">Цель установки</span>
          <div class="style-picker target-picker" data-target-picker>
            <button type="button" class="style-picker-btn" id="mods-target" data-target-toggle aria-expanded="false" aria-controls="mods-target-drawer" aria-labelledby="mods-target-label mods-target-current">
              <span class="style-picker-value" id="mods-target-current">${esc(targetLabel(t || ctx.data.instances[0]))}</span>
              ${icon('chevronDown', 14)}
            </button>
            <div class="style-drawer" id="mods-target-drawer" data-target-drawer aria-hidden="true" inert>
              <div class="style-drawer-inner">
                <div class="style-options" role="group" aria-label="Инстанс для установки">
                  ${ctx.data.instances.map((i) => `<button type="button" class="style-option" data-target-option="${esc(i.id)}" aria-pressed="${t && i.id === t.id ? 'true' : 'false'}">
                    <span class="style-option-name">${esc(targetLabel(i))}</span>
                    <span class="style-check" aria-hidden="true">${icon('check', 14)}</span>
                  </button>`).join('')}
                </div>
              </div>
            </div>
          </div>
        </div>` : ''}
      </div>
      `}
    </div>`;
  }

  function renderInstalled() {
    return `
      ${
        target()
          ? `<div class="scope-line installed-scope">
              <span class="scope-left">${icon('layers', 14)} Установлено в <strong>${esc(target().name)}</strong></span>
              <div class="installed-tools">
                <button type="button" class="btn btn-ghost btn-sm" data-open-cleanup>${icon('sparkles', 13)} Убрать ненужные</button>
                <button type="button" class="btn btn-ghost btn-sm" data-check-updates>${icon('refresh', 13)} Проверить обновления</button>
                <button type="button" class="btn btn-quiet btn-sm" data-toggle-backups>${icon('undo', 13)} Откаты</button>
              </div>
            </div>
            <div id="mod-updates-banner" hidden></div>
            <div id="mod-backups-panel" hidden></div>`
          : ''
      }
      <div class="installed-list" id="installed-list"></div>`;
  }

  function skeletonGrid(count = 6) {
    return Array.from({ length: count })
      .map(
        () => `<div class="skeleton-card" aria-hidden="true"><span class="sk sk-icon"></span><div class="sk-lines"><span class="sk" style="width:32%"></span><span class="sk" style="width:68%"></span></div></div>`
      )
      .join('');
  }

  function renderBrowseBody() {
    return `<div id="browse-results" class="mod-list">${skeletonGrid(state.limit > 12 ? 6 : 4)}</div>`;
  }

  function render() {
    const browse = state.projectType !== 'installed';
    return `<div class="view">
      ${renderHeader()}
      ${renderControls()}
      ${browse ? renderBrowseBody() : `<div id="installed-root" class="reveal" style="--i:2">${renderInstalled()}</div>`}
    </div>`;
  }

  function cardHtml(hit, installed) {
    const installedCount = installed.has(hit.projectId);
    const iconMarkup = iconHtml(hit);
    const cats = [...(hit.displayCategories || hit.display_categories || hit.categories || [])]
      .filter((c) => !['fabric', 'forge', 'neoforge', 'quilt', 'mod', 'modpack', 'shader', 'resourcepack', 'datapack'].includes(c))
      .slice(0, 3);
    const versionCount = Array.isArray(hit.versions) ? hit.versions.length : 0;
    const type = hit.projectType || hit.project_type || state.projectType;
    return `<article class="mod-row" data-project-card>
      <button type="button" class="mod-row-main" data-open-project="${esc(hit.projectId)}">
        ${iconMarkup}
        <span class="mod-info">
          <span class="mod-head">
            <span class="mod-title">${esc(hit.title)}</span>
            <span class="mod-author">${esc(hit.author || 'неизвестный автор')}</span>
            <span class="mod-tags">
              ${installedCount ? '<span class="tag tag-strong">установлен</span>' : ''}
              ${cats.map((c) => `<span class="tag">${esc(c)}</span>`).join('')}
              ${versionCount ? `<span class="tag">${versionCount} ${plural(versionCount, ['версия', 'версии', 'версий'])}</span>` : ''}
            </span>
          </span>
          <span class="mod-desc">${esc(hit.description || '')}</span>
        </span>
      </button>
      <span class="mod-stats">
        <span title="Скачивания">${icon('download', 13)} ${fmtNum(hit.downloads)}</span>
        <span title="Отслеживания">${icon('user', 13)} ${fmtNum(hit.follows)}</span>
      </span>
      <button type="button" class="icon-btn mod-add${installedCount ? ' is-on' : ''}" data-quick-install="${esc(hit.projectId)}" title="${installedCount ? 'Уже установлен: открыть карточку' : `Установить в «${esc(target()?.name || '')}»`}" aria-label="${installedCount ? 'Уже установлен' : `Установить ${esc(hit.title)}`}">
        ${installedCount ? icon('check', 15) : icon('plus', 15)}
      </button>
    </article>`;
  }

  function updateResultsDom() {
    if (!rootEl) return;
    const box = rootEl.querySelector('#browse-results');
    if (!box) return;
    box.classList.add('mod-list');
    box.setAttribute('aria-busy', state.loading ? 'true' : 'false');
    if (state.loading && !state.items.length) {
      box.innerHTML = skeletonGrid(state.limit > 12 ? 6 : 4);
      return;
    }
    if (state.error) {
      box.innerHTML = `<div class="results-empty" role="alert">
        <h3>Каталог не ответил</h3>
        <p>${esc(state.error)}</p>
        <button type="button" class="btn btn-ghost btn-sm" data-mods-retry>${icon('refresh', 14)} Повторить запрос</button>
      </div>`;
      return;
    }
    const installed = installedSet();
    const t = target();
    const needsLoader = LOADER_TYPES.has(state.projectType) && (!t || t.loader === 'vanilla');
    const emptyTitle = state.query.trim() ? `По запросу «${esc(state.query.trim())}» ничего нет` : 'Пока пусто';
    const emptyText = t
      ? `Для ${esc(loaderLabel(t.loader))} ${esc(t.versionId)} в разделе «${esc(typeLabelPlural(state.projectType))}» ничего не нашлось. Попробуйте другое название, другой тип или инстанс с другой версией.`
      : 'Создайте инстанс, и каталог предложит контент под его версию и загрузчик.';
    const incompatible = needsLoader && t?.loader === 'vanilla';
    box.innerHTML = `
      ${
        incompatible
          ? `<div class="notice notice-warn" style="margin-bottom:14px">${icon('alert', 17)}<div><strong>«${esc(t.name)}»: ванильный инстанс.</strong> Моды требуют Fabric, Quilt, Forge или NeoForge. Выберите другой инстанс в списке «Цель установки» или создайте новый с загрузчиком.</div></div>`
          : ''
      }
      ${
        state.items.length
          ? `<div class="scope-line" style="margin-bottom:12px"><span class="scope-left">Найдено <strong>${fmtFullNum(state.total)}</strong> · показаны ${state.offset + 1}–${Math.min(state.offset + state.items.length, state.total)}</span><span>${state.loading ? '<span class="muted">обновляем…</span>' : ''}</span></div>
             <div class="mod-list${state.loading ? ' is-refreshing' : ''}">${state.items.map((hit) => cardHtml(hit, installed)).join('')}</div>
             <div class="pager">
               <button type="button" class="btn btn-ghost btn-sm" data-page="-1" ${state.offset <= 0 || state.loading ? 'disabled' : ''}>${icon('arrowLeft', 14)} Назад</button>
               <span class="pager-range">стр. ${Math.floor(state.offset / state.limit) + 1} из ${Math.max(1, Math.ceil(state.total / state.limit))}</span>
               <button type="button" class="btn btn-ghost btn-sm" data-page="1" ${state.offset + state.limit >= state.total || state.loading ? 'disabled' : ''}>Вперёд ${icon('arrowRight', 14)}</button>
             </div>`
          : `<div class="results-empty"><h3>${emptyTitle}</h3><p>${emptyText}</p></div>`
      }`;
    syncBusyButtons();
    ctx.addIconGuards?.(box);
  }

  function syncBusyButtons() {
    if (!rootEl) return;
    rootEl.querySelectorAll('[data-quick-install]').forEach((btn) => {
      const id = btn.getAttribute('data-quick-install');
      const busy = state.loadingId === id;
      btn.disabled = busy;
      btn.classList.toggle('is-busy', busy);
    });
  }

  async function loadMods({ keepItems = false } = {}) {
    const requestId = ++state.requestId;
    state.loading = true;
    state.error = null;
    if (!keepItems) state.items = [];
    updateResultsDom();
    const t = target();
    try {
      const result = await ctx.api.invoke('modrinth_search', {
        query: state.query.trim(),
        projectType: state.projectType,
        loader: LOADER_TYPES.has(state.projectType) ? t?.loader || '' : '',
        gameVersion: t?.versionId || '',
        index: state.index,
        offset: state.offset,
        limit: state.limit,
      });
      if (requestId !== state.requestId) return;
      state.items = result.hits || [];
      state.total = result.totalHits ?? result.total_hits ?? state.items.length;
      state.loading = false;
      state.loadedAt = Date.now();
    } catch (error) {
      if (requestId !== state.requestId) return;
      state.loading = false;
      state.error = catalogErrorText(normalizeError(error));
    }
    updateResultsDom();
  }

  let pendingUpdates = new Map();

  async function runCheckModUpdates(btn) {
    const t = target();
    if (!t || !rootEl) return;
    const orig = btn.innerHTML;
    btn.disabled = true;
    btn.innerHTML = `${icon('refresh', 13, 'spin')} Проверяем…`;
    const banner = rootEl.querySelector('#mod-updates-banner');
    try {
      const list = await ctx.api.invoke('check_mod_updates', { instanceId: t.id });
      if (!rootEl?.isConnected || target()?.id !== t.id) return;
      pendingUpdates = new Map((list || []).map((u) => [u.projectId, u]));
      if (!list?.length) {
        if (banner) {
          banner.hidden = false;
          banner.className = 'notice notice-ok';
          banner.innerHTML = `${icon('check', 16)}<div><strong>Все моды актуальны</strong> для ${esc(loaderLabel(t.loader))} ${esc(t.versionId)}.</div>`;
        }
      } else if (banner) {
        banner.hidden = false;
        banner.className = 'notice notice-update';
        banner.innerHTML = `${icon('sparkles', 16)}
          <div class="notice-body">
            <div><strong>Найдены обновления: ${list.length}</strong> ${plural(list.length, ['мод', 'мода', 'модов'])}. Старые файлы сохранятся для отката${ctx.data.settings.autoBackupWorlds !== false ? ', миры тоже скопируются автоматически' : ''}.</div>
            <div class="notice-actions">
              <button type="button" class="btn btn-primary btn-sm" data-update-all-mods>${icon('download', 13)} Обновить всё (${list.length})</button>
            </div>
          </div>`;
      }
      void loadInstalled();
    } catch (error) {
      ctx.toast(normalizeError(error), 'error');
    } finally {
      if (btn.isConnected) {
        btn.disabled = false;
        btn.innerHTML = orig;
      }
    }
  }

  async function toggleModBackupsPanel() {
    const t = target();
    const panel = rootEl?.querySelector('#mod-backups-panel');
    if (!t || !panel) return;
    if (!panel.hidden) {
      panel.hidden = true;
      return;
    }
    panel.hidden = false;
    panel.innerHTML = `<div class="empty-block" style="padding:12px">${icon('refresh', 14, 'spin')}<span>Загружаем точки отката…</span></div>`;
    try {
      const list = await ctx.api.invoke('list_mod_backups', { instanceId: t.id });
      if (!list?.length) {
        panel.innerHTML = `<div class="empty-block" style="padding:12px"><span>Точек отката пока нет — они создаются автоматически при «Обновить всё».</span></div>`;
        return;
      }
      panel.innerHTML = `<div class="mod-backups-list">
        ${list
          .map(
            (b) => `<div class="backup-row">
              <div class="backup-body">
                <div class="backup-title">Откат от ${esc(fmtDate(b.createdAt, { time: true }))}</div>
                <div class="backup-meta">${b.count} ${plural(b.count, ['файл', 'файла', 'файлов'])} · ${esc(formatBytesShort(b.sizeBytes))}</div>
              </div>
              <button type="button" class="btn btn-ghost btn-sm" data-rollback-mods="${esc(b.id)}">${icon('undo', 13)} Откатить</button>
            </div>`
          )
          .join('')}
      </div>`;
    } catch (error) {
      panel.innerHTML = `<div class="notice notice-error">${esc(normalizeError(error))}</div>`;
    }
  }

  async function loadInstalled() {
    if (!rootEl) return;
    const t = target();
    const box = rootEl.querySelector('#installed-list');
    if (!box) return;
    if (!t) {
      box.innerHTML = `<div class="results-empty"><h3>Инстанс не выбран</h3><p>Создайте инстанс, чтобы увидеть установленные в него моды и собирать свои сборки.</p></div>`;
      return;
    }
    const targetId = t.id;
    box.innerHTML = `<div class="skeleton-card" aria-hidden="true" style="height:74px"><span class="sk sk-icon"></span><div class="sk-lines"><span class="sk" style="width:44%"></span><span class="sk" style="width:30%"></span></div></div>`;
    try {
      const mods = await ctx.api.invoke('list_instance_mods', { instanceId: targetId });
      if (!rootEl?.isConnected || currentRoute() !== 'mods' || state.projectType !== 'installed' || target()?.id !== targetId) return;
      ctx.state.installedMods.set(targetId, Array.isArray(mods) ? mods : []);
      box.innerHTML = mods.length
        ? mods
            .map((m) => {
              const safeIcon = safeImgUrl(m.iconUrl);
              const upd = m.projectId ? pendingUpdates.get(m.projectId) : null;
              return `<div class="installed-row">
                ${safeIcon ? `<span class="mod-icon" data-monogram="${monogram(m.title)}" style="width:44px;height:44px"><img src="${esc(safeIcon)}" alt="" loading="lazy"></span>` : `<span class="mod-icon-fallback" style="width:44px;height:44px;font-size:15px">${monogram(m.title)}</span>`}
                <span class="ir-info">
                  <span class="ir-title" style="display:flex;align-items:center;gap:8px;flex-wrap:wrap">${esc(m.title)}${upd ? `<span class="tag tag-update">${esc(m.versionNumber || 'старая')} → ${esc(upd.latestVersionNumber)}</span>` : ''}</span>
                  <span class="ir-sub" style="display:block">${esc(projectTypeLabel(m.projectType))}${m.versionNumber ? ` · ${esc(m.versionNumber)}` : ''} · ${esc(m.filename)}</span>
                </span>
                <button type="button" class="icon-btn" data-open-installed="${esc(m.projectId || '')}" title="Открыть карточку в каталоге" aria-label="Открыть карточку ${esc(m.title)}" ${m.projectId ? '' : 'disabled'}>${icon('arrowUpRight', 16)}</button>
                <button type="button" class="icon-btn danger" data-remove-mod data-remove-type="${esc(m.projectType)}" data-remove-file="${esc(m.filename)}" title="Удалить файл" aria-label="Удалить ${esc(m.title)}">${icon('trash', 16)}</button>
              </div>`;
            })
            .join('')
        : `<div class="results-empty"><h3>В «${esc(t.name)}» пока ничего не установлено</h3><p>Откройте любую вкладку каталога выше, найдите мод и нажмите «+». Установка идёт в изолированную папку именно этого инстанса.</p></div>`;
      ctx.addIconGuards?.(box);
    } catch (error) {
      if (!rootEl?.isConnected || currentRoute() !== 'mods' || state.projectType !== 'installed' || target()?.id !== targetId) return;
      box.innerHTML = `<div class="results-empty"><h3>Не удалось прочитать список</h3><p>${esc(normalizeError(error))}</p></div>`;
    }
  }

  function currentRoute() {
    return ctx.state.route;
  }

  function resetBrowse() {
    state.offset = 0;
    state.items = [];
    state.total = 0;
    void loadMods();
  }

  // ------------------------- Project drawer -------------------------

  function openProjectDrawer(projectId, projectType) {
    ctx.closeDrawer();
    drawerProject = null;
    drawerVersions = [];
    drawerSelected = null;
    drawerAvoid = [];
    drawerShowAll = false;
    drawerBodyExpanded = false;
    drawerLoading = true;
    drawerDepsToken++;
    drawerInstalling = false;
    const t = target();
    const ctl = ctx.openDrawer({
      labelledBy: 'drawer-title',
      html: `<button type="button" class="icon-btn drawer-close" data-close aria-label="Закрыть карточку">${icon('x', 17)}</button><div class="drawer-scroll" id="drawer-scroll"></div><div class="drawer-foot" id="drawer-foot"></div>`,
      onClose: () => {
        if (drawerCtl === ctl) {
          drawerCtl = null;
          drawerProject = null;
        }
      },
    });
    drawerCtl = ctl;
    const scroll = ctl.el.querySelector('#drawer-scroll');
    scroll.innerHTML = `<div class="drawer-hero"><span class="sk" style="width:76px;height:76px;flex:0 0 auto"></span><div style="flex:1;display:flex;flex-direction:column;gap:9px"><span class="sk" style="width:60%;height:20px"></span><span class="sk" style="width:42%;height:12px"></span><span class="sk" style="width:52%;height:12px"></span></div></div><div class="sk" style="height:64px;margin-top:14px"></div><div style="display:flex;flex-direction:column;gap:9px;margin-top:20px"><span class="sk" style="height:12px"></span><span class="sk" style="height:12px;width:92%"></span><span class="sk" style="height:12px;width:80%"></span></div>`;
    ctl.el.querySelector('#drawer-foot').innerHTML = `<span class="muted grow">Загружаем проект…</span>`;
    void loadProjectDrawer(projectId, t);
  }

  async function loadProjectDrawer(projectId, t) {
    const ctl = drawerCtl;
    if (!ctl) return;
    try {
      const project = await ctx.api.invoke('modrinth_project', { projectId });
      if (drawerCtl !== ctl) return;
      drawerProject = project;
      ctl.el.querySelector('#drawer-title')?.setAttribute('data-ready', '1');
      const versions = await ctx.api
        .invoke('modrinth_versions', {
          projectId: project.id,
          projectType: project.projectType,
          gameVersion: t && LOADER_TYPES.has(project.projectType) ? t.versionId : '',
          loader: t && LOADER_TYPES.has(project.projectType) ? t.loader : '',
        })
        .catch(() => []);
      if (drawerCtl !== ctl) return;
      drawerVersions = versions || [];
      drawerLoading = false;
      drawerSelected = pickBestVersion();
      drawerAvoid = await resolveAvoidIds(project, drawerSelected);
      if (drawerCtl !== ctl) return;
      renderDrawer();
    } catch (error) {
      if (drawerCtl !== ctl) return;
      ctl.el.querySelector('#drawer-scroll').innerHTML = `<div class="results-empty"><h3>Не удалось открыть проект</h3><p>${esc(normalizeError(error))}</p><button type="button" class="btn btn-ghost btn-sm" data-drawer-retry="${esc(projectId)}">${icon('refresh', 14)} Повторить</button></div>`;
      ctl.el.querySelector('#drawer-foot').innerHTML = '';
      drawerCtl.el.querySelector('[data-drawer-retry]')?.addEventListener('click', () => {
        const scroll = ctl.el.querySelector('#drawer-scroll');
        scroll.innerHTML = '<div style="padding:40px 0;text-align:center" class="muted">Загружаем…</div>';
        void loadProjectDrawer(projectId, t);
      });
    }
  }

  function pickBestVersion() {
    if (!drawerVersions.length) return null;
    const t = target();
    const pType = drawerProject?.projectType;
    const matching = drawerVersions.filter((v) => versionMatchesTarget(v, LOADER_TYPES.has(pType) ? t?.loader : '', t?.versionId, pType));
    const pool = matching.length ? matching : drawerVersions;
    return pool[0];
  }

  async function resolveAvoidIds(project, version) {
    const avoid = new Set();
    if (!version) return [];
    const deps = versionDependencies(version);
    if (!deps.length) return [];
    const t = target();
    const installed = t ? await ctx.getInstalledMods(t.id) : [];
    const installedIds = new Set(installed.map((m) => m.projectId).filter(Boolean));
    const results = await Promise.all(
      deps.map(async (dep) => {
        if (installedIds.has(dep.id)) return null;
        try {
          const sv = await ctx.api.invoke('modrinth_versions', {
            projectId: dep.id,
            projectType: 'mod',
            gameVersion: t?.versionId || '',
            loader: t?.loader || '',
          });
          return sv && sv.length ? dep.id : null;
        } catch {
          return null;
        }
      })
    );
    for (const id of results) if (id) avoid.add(id);
    return [...avoid];
  }

  function renderDrawer() {
    const ctl = drawerCtl;
    const project = drawerProject;
    if (!ctl || !project) return;
    const t = target();
    const scroll = ctl.el.querySelector('#drawer-scroll');
    const foot = ctl.el.querySelector('#drawer-foot');
    const installed = ctx.state.installedMods.get(t?.id) || [];
    const installedEntry = installed.find((m) => m.projectId === project.id);
    const isPack = project.projectType === 'modpack';
    const needsLoader = LOADER_TYPES.has(project.projectType);
    const vanillaTarget = needsLoader && t?.loader === 'vanilla';
    const matching = drawerVersions.filter((v) => versionMatchesTarget(v, needsLoader ? t?.loader : '', t?.versionId, project.projectType));
    const shown = drawerShowAll ? drawerVersions : matching.length ? matching : drawerVersions;
    const visibleVersions = drawerShowAll ? shown : shown.slice(0, 24);
    const license = project.license && typeof project.license === 'object' ? project.license.id || project.license.name || '' : typeof project.license === 'string' ? project.license : '';
    const bodyHtml = renderDescription(project.body || '');
    const longBody = (project.body || '').length > 620;
    const gallery = (project.gallery || []).map((g) => ({ ...g, safeUrl: safeImgUrl(g.url) })).filter((g) => g.safeUrl).slice(0, 4);
    const safeSourceUrl = safeHttpsUrl(project.sourceUrl);

    scroll.innerHTML = `
      <div class="drawer-hero">
        ${iconHtml(project, 76)}
        <div style="flex:1;min-width:0">
          <h2 id="drawer-title">${esc(project.title)}</h2>
          <div class="drawer-meta">
            <span>${esc(projectTypeLabel(project.projectType))}</span>
            <span class="dm-stat">${icon('download', 13)} ${fmtNum(project.downloads)}</span>
            <span class="dm-stat">${icon('user', 13)} ${fmtNum(project.followers)}</span>
            <span>обновлён ${esc(fmtDate(project.updated))}</span>
          </div>
        </div>
      </div>
      <p class="drawer-lead">${esc(project.description || '')}</p>
      ${gallery.length ? `<div class="drawer-gallery">${gallery.map((g) => `<img src="${esc(g.safeUrl)}" alt="${esc(g.title || 'Скриншот проекта')}" loading="lazy">`).join('')}</div>` : ''}
      <div class="drawer-section-title">Описание</div>
      <div class="body-text${longBody && !drawerBodyExpanded ? ' is-clamped' : ''}" id="drawer-body">${bodyHtml}</div>
      ${longBody ? `<button type="button" class="link-btn more-btn" data-toggle-body>${drawerBodyExpanded ? 'Свернуть описание' : 'Читать полностью'}</button>` : ''}
      <div class="drawer-section-title">Версии <span class="count">${matching.length ? `${matching.length} совместимо с вашим инстансом` : `совместимых с ${esc(t ? `${loaderLabel(t.loader)} ${t.versionId}` : 'инстансом')} нет, доступны все`}</span></div>
      <div class="version-list" id="drawer-versions">
        ${
          drawerLoading
            ? '<div class="muted" style="padding:8px 0">Загружаем версии…</div>'
            : visibleVersions.length
              ? visibleVersions
                  .map((v) => {
                    const file = (v.files || []).find((f) => f.primary) || (v.files || [])[0];
                    const on = drawerSelected && drawerSelected.id === v.id;
                    return `<div class="version-row${on ? ' is-selected' : ''}" data-version-row>
                      <label style="display:flex;align-items:center;gap:11px;flex:1;min-width:0;cursor:pointer">
                        <input type="radio" name="drawer-version" value="${esc(v.id)}" ${on ? 'checked' : ''} style="margin:0;flex:0 0 auto" aria-label="Выбрать версию ${esc(v.name || v.versionNumber)}">
                        <span class="vr-main">
                          <span class="vr-name" style="display:block">${esc(v.name || v.versionNumber)}</span>
                          <span class="vr-meta" style="display:flex">
                            <span class="vr-type-${esc(v.versionType || 'release')}">${esc(versionTypeLabel(v.versionType))}</span>
                            <span>${esc(v.versionNumber || '')}</span>
                            ${v.gameVersions && v.gameVersions.length ? `<span>MC ${esc(formatGameVersionList(v.gameVersions))}</span>` : ''}
                            ${file ? `<span>${esc(formatBytesShort(file.size))}</span>` : ''}
                            ${v.datePublished ? `<span>${esc(fmtDate(v.datePublished))}</span>` : ''}
                          </span>
                        </span>
                      </label>
                    </div>`;
                  })
                  .join('')
              : '<div class="muted" style="padding:8px 0">У этого проекта нет версий в Modrinth.</div>'
        }
      </div>
      ${
        !drawerShowAll && ((matching.length && matching.length < drawerVersions.length) || shown.length > 24)
          ? `<button type="button" class="link-btn more-btn" data-show-all>Показать все версии (${drawerVersions.length})</button>`
          : !drawerShowAll && !matching.length && drawerVersions.length
            ? `<p class="dep-note">Ни одна версия не совпадает с текущим инстансом. Ниже показаны все: установка возможна, но мод может не загрузиться.</p>`
            : ''
      }
      ${license ? `<p class="dep-note">Лицензия: ${esc(license)}${safeSourceUrl ? ` · <button type="button" class="link-btn" data-open-url="${esc(safeSourceUrl)}">Исходный код ${icon('external', 12)}</button>` : ''}</p>` : safeSourceUrl ? `<p class="dep-note"><button type="button" class="link-btn" data-open-url="${esc(safeSourceUrl)}">Исходный код ${icon('external', 12)}</button></p>` : ''}
    `;

    const disabled = drawerLoading || !drawerSelected || vanillaTarget || !t || (t && ctx.isRunning(t.id));
    let actionText;
    let actionIcon = 'plus';
    let actionKind = 'install';
    const verLabel = drawerSelected ? esc(drawerSelected.versionNumber) : '';
    if (isPack) {
      actionText = installedEntry ? `Переустановить модпак · ${verLabel}` : `Установить модпак · ${verLabel}`;
      actionKind = 'install-pack';
      actionIcon = 'download';
    } else if (vanillaTarget) {
      actionText = 'Нужен загрузчик: выберите инстанс с Fabric/Forge';
      actionKind = 'warn';
    } else if (!t) {
      actionText = 'Сначала создайте инстанс';
      actionKind = 'warn';
    } else if (ctx.isRunning(t.id)) {
      actionText = 'Закройте игру, чтобы менять моды';
      actionKind = 'warn';
    } else if (installedEntry && drawerSelected && installedEntry.versionId === drawerSelected.id) {
      actionText = `Установлено · ${verLabel}`;
      actionKind = 'installed';
      actionIcon = 'check';
    } else if (installedEntry && drawerSelected) {
      actionText = `Обновить до ${verLabel}`;
      actionKind = 'update';
      actionIcon = 'refresh';
    } else {
      actionText = `Установить · ${verLabel}`;
      actionKind = 'install';
    }
    const deps = drawerSelected ? versionDependencies(drawerSelected) : [];
    const avoid = isPack ? [] : drawerAvoid;
    foot.innerHTML = `
      <button type="button" class="btn btn-primary" data-drawer-action="${actionKind}" ${disabled || actionKind === 'installed' || actionKind === 'warn' ? 'disabled' : ''}>${icon(actionIcon, 15)} <span>${actionText}</span></button>
      <div class="grow">
        ${avoid.length ? `<div class="dep-note" style="margin:0">${icon('prism', 12)} Вместе ${plural(avoid.length, ['установится', 'установятся', 'установятся'])} ${avoid.length} ${plural(avoid.length, ['зависимость', 'зависимости', 'зависимостей'])}.</div>` : deps.length ? `<div class="dep-note" style="margin:0">${plural(deps.length, ['Требуется', 'Требуются', 'Требуются'])} ${deps.length} ${plural(deps.length, ['зависимость', 'зависимости', 'зависимостей'])}.</div>` : '<span class="muted" style="font-size:12px">Файлы скачиваются с CDN Modrinth с проверкой хешей</span>'}
      </div>`;
    ctx.addIconGuards?.(scroll);
    bindDrawerEvents(ctl);
  }

  function formatBytesShort(bytes) {
    const n = Number(bytes) || 0;
    if (n < 1024) return `${n} Б`;
    if (n < 1048576) return `${Math.round(n / 1024)} КБ`;
    if (n < 1073741824) return `${(n / 1048576).toFixed(1)} МБ`;
    return `${(n / 1073741824).toFixed(2)} ГБ`;
  }

  function bindDrawerEvents(ctl) {
    const el = ctl.el;
    el.querySelectorAll('[data-version-row] input').forEach((inp) => {
      inp.addEventListener('change', async () => {
        if (drawerInstalling) return;
        const token = ++drawerDepsToken;
        drawerSelected = drawerVersions.find((v) => v.id === inp.value) || null;
        el.querySelectorAll('.version-row').forEach((r) => r.classList.remove('is-selected'));
        inp.closest('.version-row')?.classList.add('is-selected');
        drawerAvoid = [];
        renderDrawer();
        if (drawerProject && !(drawerProject.projectType === 'modpack')) {
          const deps = await resolveAvoidIds(drawerProject, drawerSelected);
          if (token !== drawerDepsToken || drawerCtl !== ctl || drawerInstalling) return;
          drawerAvoid = deps;
          renderDrawer();
        }
      });
    });
    el.querySelector('[data-toggle-body]')?.addEventListener('click', (event) => {
      drawerBodyExpanded = !drawerBodyExpanded;
      const body = el.querySelector('#drawer-body');
      body?.classList.toggle('is-clamped', !drawerBodyExpanded);
      event.currentTarget.textContent = drawerBodyExpanded ? 'Свернуть описание' : 'Читать полностью';
    });
    el.querySelector('[data-show-all]')?.addEventListener('click', () => {
      drawerShowAll = true;
      renderDrawer();
    });
    el.querySelectorAll('[data-open-url]').forEach((btn) => {
      btn.addEventListener('click', () => void ctx.openExternal(btn.dataset.openUrl));
    });
    el.querySelector('[data-drawer-action]')?.addEventListener('click', () => void runDrawerAction(ctl));
  }

  async function runDrawerAction(ctl) {
    const project = drawerProject;
    const version = drawerSelected;
    const t = target();
    if (!project || !version || !t || drawerInstalling) return;
    drawerInstalling = true;
    drawerDepsToken++;
    const btn = ctl.el.querySelector('[data-drawer-action]');
    const original = btn.innerHTML;
    btn.disabled = true;
    btn.innerHTML = `${icon('refresh', 15, 'spin')} <span>${project.projectType === 'modpack' ? 'Собираем…' : 'Устанавливаем…'}</span>`;
    try {
      if (project.projectType === 'modpack') {
        const data = await ctx.api.invoke('install_modpack', { versionId: version.id, taskId: `pack-${version.id}-${Date.now()}` });
        ctx.applyBootstrap(data);
        ctx.state.selectedInstanceId = data.settings.activeInstance;
        drawerInstalling = false;
        ctx.closeDrawer();
        ctx.rerender({ keepScroll: false });
        ctx.toast(`Модпак «${project.title}» установлен как новый инстанс.`, 'success', 5600);
        return;
      }
      const installed = await ctx.getInstalledMods(t.id);
      const have = new Set(installed.map((m) => m.projectId).filter(Boolean));
      for (const depId of drawerAvoid) {
        if (have.has(depId)) continue;
        try {
          const deps = await ctx.api.invoke('modrinth_versions', { projectId: depId, projectType: 'mod', gameVersion: t.versionId, loader: t.loader });
          if (deps && deps.length) {
            const afterDep = await ctx.api.invoke('install_mod', { instanceId: t.id, projectId: depId, versionId: deps[0].id, taskId: `dep-${depId}-${Date.now()}` });
            have.add(depId);
            if (Array.isArray(afterDep)) {
              ctx.state.installedMods.set(t.id, afterDep);
              ctx.notifyModsChanged(t.id, afterDep);
            }
          }
        } catch {
          toast('Не удалось поставить зависимость автоматически. Проверьте её на странице мода.', 'error', 6000);
        }
      }
      const afterMain = await ctx.api.invoke('install_mod', { instanceId: t.id, projectId: project.id, versionId: version.id, taskId: `mod-${project.id}-${Date.now()}` });
      const fresh = Array.isArray(afterMain) ? afterMain : await ctx.api.invoke('list_instance_mods', { instanceId: t.id });
      const list = Array.isArray(fresh) ? fresh : [];
      ctx.state.installedMods.set(t.id, list);
      ctx.notifyModsChanged(t.id, list);
      syncInstalledBadge();
      ctx.toast(`«${project.title}» установлен в «${t.name}».${project.projectType === 'shader' ? ' Для шейдеров нужен Iris или OptiFine.' : ''}`, 'success', 5000);
      drawerInstalling = false;
      // Close drawer so the list underneath can refresh cleanly.
      if (ctx.state.route === 'mods' && state.projectType === 'installed') {
        ctx.closeDrawer();
        setTimeout(() => void loadInstalled(), 120);
      } else {
        renderDrawer();
        updateResultsDom();
      }
    } catch (error) {
      drawerInstalling = false;
      btn.disabled = false;
      btn.innerHTML = original;
      ctx.toast(normalizeError(error), 'error', 6500);
    }
  }

  // ------------------------- Events -------------------------

  function bindControls(root) {
    const search = root.querySelector('#mods-search');
    if (search) {
      search.addEventListener('input', () => {
        state.query = search.value;
        clearTimeout(searchListeners.timer);
        searchListeners.timer = setTimeout(() => {
          if (!rootEl?.isConnected || ctx.state.route !== 'mods') return;
          state.offset = 0;
          void loadMods();
        }, 320);
      });
      search.addEventListener('keydown', (event) => {
        if (event.key === 'Escape' && search.value) {
          clearTimeout(searchListeners.timer);
          search.value = '';
          state.query = '';
          state.offset = 0;
          void loadMods();
        }
        if (event.key === 'Enter') {
          clearTimeout(searchListeners.timer);
          state.offset = 0;
          state.query = search.value;
          void loadMods();
        }
      });
    }
    root.querySelector('#mods-sort')?.addEventListener('change', (event) => {
      clearTimeout(searchListeners.timer);
      state.index = event.target.value;
      state.offset = 0;
      void loadMods();
    });
  }

  function bindGlobalClick(root) {
    if (boundRoots.has(root)) return;
    boundRoots.add(root);
    root.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && targetRefs()?.picker.classList.contains('is-open')) {
        event.stopPropagation();
        closeTargetDrawer(true);
      }
    });
    root.addEventListener('click', async (event) => {
      if (!event.target.closest('[data-target-picker]') && targetRefs()?.picker.classList.contains('is-open')) {
        closeTargetDrawer();
      }
      const btn = event.target.closest('button');
      if (!btn) return;
      if (btn.matches('[data-target-toggle]')) {
        const open = targetRefs()?.picker.classList.contains('is-open');
        setTargetDrawer(!open);
        return;
      }
      if (btn.matches('[data-target-option]')) {
        const nextId = btn.dataset.targetOption;
        if (!nextId || nextId === target()?.id) {
          closeTargetDrawer(true);
          return;
        }
        clearTimeout(searchListeners.timer);
        ctx.state.modsTargetId = nextId;
        state.offset = 0;
        state.items = [];
        state.total = 0;
        ctx.rerender({ keepScroll: true });
        return;
      }
      if (btn.dataset.type) {
        clearTimeout(searchListeners.timer);
        state.projectType = btn.dataset.type;
        state.offset = 0;
        state.items = [];
        state.total = 0;
        ctx.rerender({ keepScroll: false });
        return;
      }
      if (btn.matches('[data-mods-retry]')) {
        void loadMods({ keepItems: true });
        return;
      }
      if (btn.matches('[data-page]')) {
        const delta = Number(btn.dataset.page) * state.limit;
        state.offset = Math.max(0, state.offset + delta);
        void loadMods();
        document.getElementById('main')?.scrollTo({ top: 0, behavior: 'smooth' });
        return;
      }
      if (btn.matches('[data-open-project]')) {
        const id = btn.getAttribute('data-open-project');
        const hit = state.items.find((h) => h.projectId === id);
        if (hit) openProjectDrawer(hit.projectId, hit.projectType || state.projectType);
        return;
      }
      if (btn.matches('[data-quick-install]')) {
        const id = btn.getAttribute('data-quick-install');
        const hit = state.items.find((h) => h.projectId === id);
        if (!hit) return;
        const t = target();
        if (t && (installedSet().has(id) || hit.projectType === 'modpack')) {
          openProjectDrawer(hit.projectId, hit.projectType || state.projectType);
          return;
        }
        if (loadingIds.has(id)) return;
        loadingIds.add(id);
        state.loadingId = id;
        updateResultsDom();
        await ctx.installLatestForTarget({ ...hit, projectType: hit.projectType || state.projectType });
        loadingIds.delete(id);
        state.loadingId = loadingIds.size ? [...loadingIds][0] : null;
        syncInstalledBadge();
        updateResultsDom();
        return;
      }
      if (btn.matches('[data-open-cleanup]')) {
        const t = target();
        if (t) {
          openCleanupModal(ctx, t.id, () => {
            syncInstalledBadge();
            void loadInstalled();
          });
        }
        return;
      }
      if (btn.matches('[data-check-updates]')) {
        void runCheckModUpdates(btn);
        return;
      }
      if (btn.matches('[data-toggle-backups]')) {
        void toggleModBackupsPanel();
        return;
      }
      if (btn.matches('[data-update-all-mods]')) {
        const t = target();
        if (!t) return;
        btn.disabled = true;
        btn.innerHTML = `${icon('refresh', 13, 'spin')} Обновляем…`;
        try {
          const res = await ctx.api.invoke('update_all_mods', { instanceId: t.id, taskId: `upd-${Date.now()}` });
          pendingUpdates.clear();
          const banner = rootEl?.querySelector('#mod-updates-banner');
          if (banner) {
            banner.className = 'notice notice-ok';
            banner.innerHTML = `${icon('check', 16)}<div><strong>Обновлено модов: ${res.updatedCount}.</strong>${res.worldBackupsCreated ? ` Сохранено копий миров: ${res.worldBackupsCreated}.` : ''}${res.skipped?.length ? ` Пропущено: ${esc(res.skipped.join('; '))}.` : ''}</div>`;
          }
          const fresh = await ctx.api.invoke('list_instance_mods', { instanceId: t.id });
          ctx.state.installedMods.set(t.id, fresh);
          ctx.notifyModsChanged(t.id, fresh);
          syncInstalledBadge();
          void loadInstalled();
          ctx.toast(`Обновлено модов: ${res.updatedCount}. Точка отката создана.`, 'success', 5600);
        } catch (error) {
          btn.disabled = false;
          btn.innerHTML = `${icon('download', 13)} Обновить всё`;
          ctx.toast(normalizeError(error), 'error', 6500);
        }
        return;
      }
      if (btn.matches('[data-rollback-mods]')) {
        const t = target();
        const bid = btn.dataset.rollbackMods;
        if (!t || !bid) return;
        const ok = await ctx.confirmDialog({
          title: 'Откатить обновление модов?',
          message: 'Вернём старые файлы модов и удалим новые файлы из того обновления.',
          confirmText: 'Откатить',
        });
        if (!ok) return;
        btn.disabled = true;
        try {
          const fresh = await ctx.api.invoke('rollback_mod_backup', { instanceId: t.id, backupId: bid });
          pendingUpdates.clear();
          ctx.state.installedMods.set(t.id, fresh);
          ctx.notifyModsChanged(t.id, fresh);
          syncInstalledBadge();
          void loadInstalled();
          ctx.toast('Моды возвращены к предыдущей версии.', 'success', 4800);
        } catch (error) {
          btn.disabled = false;
          ctx.toast(normalizeError(error), 'error');
        }
        return;
      }
      if (btn.matches('[data-open-installed]')) {
        const id = btn.getAttribute('data-open-installed');
        const installed = ctx.state.installedMods.get(target()?.id) || [];
        const entry = installed.find((m) => m.projectId === id);
        if (id) openProjectDrawer(id, entry?.projectType || 'mod');
        return;
      }
      if (btn.matches('[data-remove-mod]')) {
        const t = target();
        if (!t) return;
        const projectType = btn.getAttribute('data-remove-type');
        const filename = btn.getAttribute('data-remove-file');
        if (!projectType || !filename) return;
        const ok = await ctx.confirmDialog({
          title: 'Удалить файл из инстанса?',
          message: `«${filename}» будет удалён из папки ${projectType === 'mod' ? 'mods' : projectType === 'shader' ? 'shaderpacks' : projectType === 'resourcepack' ? 'resourcepacks' : 'datapacks'} инстанса «${t.name}».\nОтменить это действие нельзя.`,
          confirmText: 'Удалить файл',
          danger: true,
        });
        if (!ok) return;
        btn.disabled = true;
        try {
          const mods = await ctx.api.invoke('remove_mod', { instanceId: t.id, projectType, filename });
          const list = Array.isArray(mods) ? mods : [];
          ctx.state.installedMods.set(t.id, list);
          ctx.notifyModsChanged(t.id, list);
          syncInstalledBadge();
          ctx.toast('Файл удалён.', 'success');
          void loadInstalled();
          if (projectType === 'mod') {
            void ctx.api
              .invoke('cleanup_scan_mods', { instanceId: t.id })
              .then((rep) => {
                const orphans = (rep?.candidates || []).filter((c) => c.kind === 'orphan_library');
                if (orphans.length) {
                  const names = orphans.slice(0, 3).map((c) => c.title).join(', ');
                  ctx.toast(`Остались неиспользуемые библиотеки: ${names}${orphans.length > 3 ? '…' : ''}. Нажмите «Убрать ненужные».`, 'info', 6200);
                }
              })
              .catch(() => {});
          }
        } catch (error) {
          btn.disabled = false;
          ctx.toast(normalizeError(error), 'error');
        }
      }
    });
  }

  function mount(root) {
    rootEl = root;
    bindGlobalClick(root);
    const t = target();
    if (state.projectType === 'installed') {
      void loadInstalled();
    } else {
      bindControls(root);
      void loadMods();
    }
    if (ctx.state.pendingModOpen) {
      const pending = ctx.state.pendingModOpen;
      ctx.state.pendingModOpen = null;
      openProjectDrawer(pending.projectId, pending.projectType);
    }
    if (t && !ctx.state.installedMods.has(t.id)) {
      ctx.getInstalledMods(t.id).then(() => {
        if (!rootEl?.isConnected) return;
        if (ctx.state.route === 'mods' && target()?.id === t.id && state.projectType !== 'installed' && !state.loading) {
          state.installed = new Set((ctx.state.installedMods.get(t.id) || []).map((m) => m.projectId).filter(Boolean));
          updateResultsDom();
        }
      });
    }
  }

  return { render, mount };
}
