import { icon } from '../icons.js';
import { esc, fmtFullNum, fmtNum, fmtBytes, normalizeError, plural } from '../ui.js';
import { loadSkinImageWithFallback, renderSkin2D, createSkin3DViewer } from '../skin-render.js';

const TABS = [
  ['trending7', 'Популярные'],
  ['trending30', 'Тренды 30 дн.'],
  ['all', 'Все скины'],
  ['player', 'По нику'],
  ['saved', 'Мои скины'],
];

const QUICK_CHIPS = [
  ['girl', 'Девушки', 'search'],
  ['boy', 'Парни', 'search'],
  ['knight', 'Рыцари', 'search'],
  ['anime', 'Аниме', 'search'],
  ['demon', 'Демоны', 'search'],
  ['angel', 'Ангелы', 'search'],
  ['cat', 'Котики', 'search'],
  ['dragon', 'Драконы', 'search'],
  ['frog', 'Лягушки', 'search'],
  ['hoodie', 'Худи', 'search'],
  ['cyber', 'Кибер', 'search'],
  ['christmas', 'Рождество', 'tag'],
];

function readFileAsBase64(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(new Error('Не удалось прочитать PNG-файл.'));
    reader.readAsDataURL(file);
  });
}

export function createSkinsView(ctx) {
  let rootEl = null;
  const boundRoots = new WeakSet();
  let drawerCtl = null;
  let viewer3d = null;
  let tagsLoaded = false;
  let extraTags = [];
  let searchTimer = 0;

  const state = ctx.state.skins || (ctx.state.skins = {
    tab: 'trending7',
    mode: 'trending7',
    query: '',
    activeChip: '',
    page: 1,
    perPage: 24,
    total: 0,
    lastPage: 1,
    hasMore: false,
    items: [],
    saved: [],
    loading: false,
    error: null,
    requestId: 0,
  });

  function activeSkin() {
    return ctx.data.settings.activeSkin || null;
  }

  function renderActiveBanner() {
    const act = activeSkin();
    const isMs = ctx.data.account.loggedIn && !ctx.data.account.offline;
    return `<section class="skins-active-bar reveal" style="--i:1">
      <div class="skins-active-left">
        <span class="skins-active-thumb">
          ${act ? `<canvas class="skin-canvas" data-active-skin-canvas width="40" height="40"></canvas>` : icon('user', 20)}
        </span>
        <div class="skins-active-copy">
          <div class="skins-active-title">${act ? esc(act.name) : 'Активный скин не выбран'}</div>
          <div class="skins-active-meta">${
            act
              ? `${act.variant === 'slim' ? 'Тонкие руки (Alex)' : 'Классика (Steve)'} · ${
                  act.appliedOnline
                    ? 'применён в аккаунте Microsoft'
                    : isMs
                      ? 'сохранён локально, можно загрузить в Microsoft'
                      : 'сохранён локально · подставится в одиночке'
                }`
              : isMs
                ? 'Выберите скин ниже и нажмите «Применить», чтобы загрузить его прямо в аккаунт Minecraft.'
                : 'Миллионы бесплатных скинов. На локальном профиле выбранный скин автоматически подключается в одиночном мире при запуске; для смены на серверах Mojang нужен вход через Microsoft.'
          }</div>
        </div>
      </div>
      <div class="skins-active-actions">
        <input type="file" accept="image/png" id="skin-import-input" hidden>
        <button type="button" class="btn btn-ghost btn-sm" data-import-skin>${icon('plus', 14)} Свой PNG</button>
        <button type="button" class="btn btn-quiet btn-sm" data-open-skins-dir>${icon('folder', 14)} Папка</button>
      </div>
    </section>`;
  }

  function renderControls() {
    const savedCount = state.saved.length;
    const isPlayer = state.tab === 'player';
    const isSaved = state.tab === 'saved';
    return `<div class="skins-controls reveal" style="--i:1">
      <div class="browse-bar" style="margin-bottom:12px">
        <div class="subtabs" role="tablist" aria-label="Разделы скинов">
          ${TABS.map(
            ([id, label]) => `<button type="button" class="subtab${state.tab === id ? ' active' : ''}" role="tab" aria-selected="${state.tab === id}" data-skin-tab="${id}">${label}${id === 'saved' && savedCount ? ` <span class="count">${savedCount}</span>` : ''}</button>`
          ).join('')}
        </div>
      </div>
      ${
        isSaved
          ? ''
          : `<div class="browse-bar">
              <div class="lg search-shell" data-glass>
                <span class="lg__warp"></span><span class="lg__tint"></span>
                <span class="search-ic">${icon('search', 17)}</span>
                <input id="skins-search" type="search" placeholder="${isPlayer ? 'Ник игрока Minecraft: Notch, Dream, Technoblade…' : 'Поиск скинов: knight, anime, hoodie, cat, demon…'}" autocomplete="off" spellcheck="false" value="${esc(state.query)}" aria-label="Поиск скинов">
              </div>
              <div class="filter-group">
                <button type="button" class="btn btn-ghost btn-sm" data-skin-search-btn>${icon('search', 14)} Найти</button>
                ${state.mode === 'all' ? `<button type="button" class="btn btn-quiet btn-sm" data-skin-random title="Случайная страница из 7+ млн скинов">${icon('refresh', 14)} Случайные</button>` : ''}
              </div>
            </div>
            ${
              isPlayer
                ? ''
                : `<div class="skin-chips" role="group" aria-label="Категории скинов">
                    ${QUICK_CHIPS.map(
                      ([slug, label, mode]) => `<button type="button" class="skin-chip${state.activeChip === slug ? ' is-on' : ''}" data-skin-chip="${esc(slug)}" data-chip-mode="${mode}">${esc(label)}</button>`
                    ).join('')}
                    ${extraTags
                      .filter((t) => !QUICK_CHIPS.some(([s]) => s === t.slug))
                      .slice(0, 6)
                      .map(
                        (t) => `<button type="button" class="skin-chip${state.activeChip === t.slug ? ' is-on' : ''}" data-skin-chip="${esc(t.slug)}" data-chip-mode="tag">${esc(t.name)} <span class="count">${fmtNum(t.skinsCount)}</span></button>`
                      )
                      .join('')}
                  </div>`
            }`
      }
    </div>`;
  }

  function render() {
    return `<div class="view">
      <header class="view-head reveal" style="--i:0">
        <div>
          <h1>Скины</h1>
          <p>Миллионы скинов из открытых каталогов Crafty и MineSkin. Текстуры берутся напрямую с CDN Mojang, рендерятся в 3D и применяются в Microsoft-аккаунт или сохраняются локально.</p>
        </div>
      </header>
      ${renderActiveBanner()}
      ${renderControls()}
      <div id="skins-results" class="skins-results reveal" style="--i:2"></div>
    </div>`;
  }

  function skeletonGrid(count = 12) {
    return `<div class="skins-grid">${Array.from({ length: count })
      .map(
        () => `<div class="skin-card skin-card-sk" aria-hidden="true">
          <div class="sk skin-card-preview-sk"></div>
          <div class="sk" style="height:12px;width:68%;margin-top:10px"></div>
          <div class="sk" style="height:10px;width:44%;margin-top:6px"></div>
        </div>`
      )
      .join('')}</div>`;
  }

  function cardHtml(item, idx, savedIds, activeHash) {
    const isSaved = item.saved || savedIds.has(item.hash) || savedIds.has(item.id);
    const isApplied = item.applied || (activeHash && item.hash === activeHash);
    const isSlim = Boolean(item.slim || item.variant === 'slim');
    const stats = [];
    if (item.playersCount > 0) stats.push(`${fmtNum(item.playersCount)} игр.`);
    if (item.views > 0) stats.push(`${fmtNum(item.views)} просм.`);
    return `<article class="skin-card${isApplied ? ' is-applied' : ''}">
      <button type="button" class="skin-card-open" data-skin-open="${idx}" title="Открыть 3D-просмотр: ${esc(item.name)}">
        <div class="skin-preview">
          <canvas class="skin-canvas" data-skin-canvas="${idx}" width="80" height="160"></canvas>
          ${isApplied ? '<span class="skin-badge skin-badge-ok">активен</span>' : isSaved ? '<span class="skin-badge">сохранён</span>' : ''}
          ${item.legacy ? '<span class="skin-badge skin-badge-left">64×32</span>' : ''}
        </div>
        <div class="skin-meta">
          <div class="skin-name">${esc(item.name)}</div>
          <div class="skin-sub">${isSlim ? 'Slim' : 'Classic'}${stats.length ? ` · ${esc(stats.join(' · '))}` : item.fileSize ? ` · ${esc(fmtBytes(item.fileSize))}` : ''}</div>
        </div>
      </button>
      <div class="skin-card-actions">
        <button type="button" class="btn btn-ghost btn-sm grow" data-skin-apply-quick="${idx}">${icon('check', 13)} ${isApplied ? 'Активен' : 'Применить'}</button>
        <button type="button" class="icon-btn" data-skin-download-quick="${idx}" title="Скачать PNG в Загрузки" aria-label="Скачать ${esc(item.name)}">${icon('download', 15)}</button>
      </div>
    </article>`;
  }

  function currentList() {
    return state.tab === 'saved' ? state.saved : state.items;
  }

  async function paintActiveThumb() {
    if (!rootEl?.isConnected) return;
    const act = activeSkin();
    const canvas = rootEl.querySelector('[data-active-skin-canvas]');
    if (!act || !canvas) return;
    try {
      const img = await loadSkinImageWithFallback(
        { id: act.id, hash: act.hash, source: act.source === 'local' ? 'local' : 'saved', localOnly: true },
        ctx.api.invoke
      );
      if (!canvas.isConnected) return;
      renderSkin2D(canvas, img, { slim: act.variant === 'slim', scale: 5, view: 'head' });
    } catch {}
  }

  function paintCards(list) {
    if (!rootEl?.isConnected) return;
    list.forEach((item, idx) => {
      const canvas = rootEl.querySelector(`[data-skin-canvas="${idx}"]`);
      if (!canvas) return;
      const isLocal = state.tab === 'saved' || item.source === 'local';
      loadSkinImageWithFallback(isLocal ? { ...item, localOnly: true } : item, ctx.api.invoke)
        .then((img) => {
          if (!canvas.isConnected) return;
          renderSkin2D(canvas, img, {
            slim: Boolean(item.slim || item.variant === 'slim'),
            scale: 4,
            view: 'front',
          });
        })
        .catch(() => {
          if (canvas.isConnected) canvas.classList.add('is-broken');
        });
    });
  }

  function updateResultsDom() {
    if (!rootEl?.isConnected) return;
    const box = rootEl.querySelector('#skins-results');
    if (!box) return;
    const list = currentList();
    const savedIds = new Set(state.saved.flatMap((s) => [s.id, s.hash]));
    const activeHash = activeSkin()?.hash || '';

    if (state.loading) {
      box.innerHTML = skeletonGrid(12);
      return;
    }
    if (state.error) {
      box.innerHTML = `<div class="results-empty" role="alert">
        <h3>Не удалось загрузить скины</h3>
        <p>${esc(state.error)}</p>
        <button type="button" class="btn btn-ghost btn-sm" data-skin-retry>${icon('refresh', 14)} Повторить</button>
      </div>`;
      return;
    }
    if (!list.length) {
      box.innerHTML = state.tab === 'saved'
        ? `<div class="results-empty"><h3>Пока нет сохранённых скинов</h3><p>Нажмите «Сохранить» на любом скине из каталога или загрузите свой PNG-файл кнопкой «Свой PNG».</p></div>`
        : state.tab === 'player' && !state.query.trim()
          ? `<div class="results-empty"><h3>Поиск по нику игрока</h3><p>Введите никнейм Minecraft (например, Notch, Dream или Technoblade) и нажмите Enter.</p></div>`
          : `<div class="results-empty"><h3>По этому запросу ничего не найдено</h3><p>Попробуйте английское ключевое слово (knight, cat, hoodie, demon) или переключитесь на вкладку «Все скины».</p></div>`;
      return;
    }

    const totalText = state.tab === 'saved'
      ? `Сохранено ${fmtFullNum(list.length)} ${plural(list.length, ['скин', 'скина', 'скинов'])}`
      : state.mode === 'trending7'
        ? 'Тренды за 7 дней · топ Crafty'
        : state.mode === 'trending30'
          ? 'Тренды за 30 дней · топ Crafty'
          : state.mode === 'player'
            ? `Найдено ${fmtFullNum(list.length)} ${plural(list.length, ['скин', 'скина', 'скинов'])} игрока`
            : `В каталоге ${fmtFullNum(state.total)} ${plural(state.total, ['скин', 'скина', 'скинов'])}`;

    const pager = state.tab === 'saved' || state.mode === 'player' || state.lastPage <= 1
      ? ''
      : `<div class="pager skins-pager">
          <button type="button" class="btn btn-ghost btn-sm" data-skin-page="${state.page - 1}" ${state.page <= 1 ? 'disabled' : ''}>${icon('arrowLeft', 14)} Назад</button>
          <form class="skin-page-jump" data-skin-jump-form>
            <span class="muted">стр.</span>
            <input class="input skin-page-input" type="number" min="1" max="${state.lastPage}" value="${state.page}" aria-label="Номер страницы">
            <span class="muted">из ${fmtFullNum(state.lastPage)}</span>
          </form>
          <button type="button" class="btn btn-ghost btn-sm" data-skin-page="${state.page + 1}" ${!state.hasMore ? 'disabled' : ''}>Вперёд ${icon('arrowRight', 14)}</button>
        </div>`;

    box.innerHTML = `
      <div class="scope-line" style="margin-bottom:14px">
        <span class="scope-left">${icon('image', 14)} ${esc(totalText)}</span>
        ${state.tab !== 'saved' ? `<span class="muted" style="font-size:12px">Источник: ${state.mode === 'all' || state.mode === 'search' ? 'MineSkin · 7M+' : 'Crafty · 39M+'}</span>` : ''}
      </div>
      <div class="skins-grid">${list.map((item, idx) => cardHtml(item, idx, savedIds, activeHash)).join('')}</div>
      ${pager}`;
    paintCards(list);
  }

  async function refreshSaved() {
    try {
      const saved = await ctx.api.invoke('skins_list_saved');
      state.saved = Array.isArray(saved) ? saved : [];
    } catch {
      state.saved = [];
    }
    syncSavedBadge();
  }

  function syncSavedBadge() {
    if (!rootEl?.isConnected) return;
    const btn = rootEl.querySelector('[data-skin-tab="saved"]');
    if (!btn) return;
    const n = state.saved.length;
    btn.innerHTML = `Мои скины${n ? ` <span class="count">${n}</span>` : ''}`;
  }

  async function loadSkins() {
    const reqId = ++state.requestId;
    if (state.tab === 'saved') {
      state.loading = true;
      state.error = null;
      updateResultsDom();
      await refreshSaved();
      if (reqId !== state.requestId) return;
      state.loading = false;
      updateResultsDom();
      return;
    }
    if (state.tab === 'player' && !state.query.trim()) {
      state.items = [];
      state.loading = false;
      state.error = null;
      updateResultsDom();
      return;
    }
    state.loading = true;
    state.error = null;
    updateResultsDom();
    try {
      const res = await ctx.api.invoke('skins_search', {
        mode: state.mode,
        query: state.mode === 'tag' ? state.activeChip : state.query.trim(),
        page: state.page,
        limit: state.perPage,
      });
      if (reqId !== state.requestId) return;
      state.items = Array.isArray(res?.items) ? res.items : [];
      state.page = Number(res?.page) || state.page;
      state.total = Number(res?.total) || state.items.length;
      state.lastPage = Math.max(1, Number(res?.lastPage) || 1);
      state.hasMore = Boolean(res?.hasMore);
      state.loading = false;
    } catch (error) {
      if (reqId !== state.requestId) return;
      state.loading = false;
      state.error = normalizeError(error);
    }
    updateResultsDom();
  }

  async function applySkinItem(item, variant) {
    const model = variant || (item.slim || item.variant === 'slim' ? 'slim' : 'classic');
    try {
      const outcome = await ctx.api.invoke('skins_apply', {
        hashOrId: item.hash || item.id,
        name: item.name,
        variant: model,
        source: item.source || 'crafty',
      });
      if (outcome?.activeSkin) {
        ctx.data.settings.activeSkin = outcome.activeSkin;
      }
      await refreshSaved();
      refreshActiveBanner();
      updateResultsDom();
      ctx.toast(outcome?.message || 'Скин применён.', outcome?.appliedOnline ? 'success' : 'info', 5600);
      return outcome;
    } catch (error) {
      ctx.toast(normalizeError(error), 'error', 6500);
      throw error;
    }
  }

  async function saveSkinItem(item, variant) {
    const model = variant || (item.slim || item.variant === 'slim' ? 'slim' : 'classic');
    try {
      await ctx.api.invoke('skins_save', {
        hash: item.hash || item.id,
        name: item.name,
        variant: model,
        source: item.source || 'crafty',
      });
      await refreshSaved();
      updateResultsDom();
      ctx.toast(`«${item.name}» сохранён в «Мои скины».`, 'success');
      return true;
    } catch (error) {
      ctx.toast(normalizeError(error), 'error', 6000);
      return false;
    }
  }

  async function downloadSkinItem(item) {
    try {
      const path = await ctx.api.invoke('skins_export', {
        hashOrId: item.hash || item.id,
        name: item.name,
      });
      ctx.toast(`PNG сохранён: ${path}`, 'success', 5600);
    } catch (error) {
      ctx.toast(normalizeError(error), 'error', 6000);
    }
  }

  function refreshActiveBanner() {
    if (!rootEl?.isConnected) return;
    const old = rootEl.querySelector('.skins-active-bar');
    if (!old) return;
    const wrap = document.createElement('div');
    wrap.innerHTML = renderActiveBanner();
    old.replaceWith(wrap.firstElementChild);
    void paintActiveThumb();
  }

  function openSkinDrawer(item) {
    ctx.closeDrawer();
    let variant = item.slim || item.variant === 'slim' ? 'slim' : 'classic';
    let showOverlay = true;
    let spinning = !document.body.classList.contains('reduce-motion') && !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    let loadedImg = null;
    const isSavedTab = state.tab === 'saved';
    const savedIds = new Set(state.saved.flatMap((s) => [s.id, s.hash]));
    const isSaved = isSavedTab || savedIds.has(item.hash) || savedIds.has(item.id);
    const isMs = ctx.data.account.loggedIn && !ctx.data.account.offline;

    const ctl = ctx.openDrawer({
      labelledBy: 'skin-drawer-title',
      html: `
        <button type="button" class="icon-btn drawer-close" data-close aria-label="Закрыть">${icon('x', 17)}</button>
        <div class="drawer-scroll">
          <div class="skin-drawer-head">
            <h2 id="skin-drawer-title">${esc(item.name)}</h2>
            <p class="muted" style="margin:4px 0 0;font-size:12.5px">
              ${item.legacy ? 'Формат 64×32 (классический) · ' : 'Формат 64×64 · '}
              ${item.source === 'local' ? 'Локальный файл' : item.source === 'mineskin' ? 'Каталог MineSkin' : 'Каталог Crafty'}
              ${item.playersCount > 0 ? ` · ${fmtFullNum(item.playersCount)} игроков` : ''}
            </p>
          </div>
          <div class="skin-3d-wrap">
            <div class="skin-3d-mount" id="skin-3d-mount"><span class="muted">Загружаем текстуру…</span></div>
            <p class="skin-3d-hint">Потяните мышкой, чтобы повернуть</p>
          </div>
          <div class="skin-drawer-controls">
            <div class="seg" role="group" aria-label="Модель рук">
              <button type="button" class="seg-btn${variant === 'classic' ? ' active' : ''}" data-skin-var="classic">Classic (Steve)</button>
              <button type="button" class="seg-btn${variant === 'slim' ? ' active' : ''}" data-skin-var="slim">Slim (Alex)</button>
            </div>
            <div class="skin-view-btns">
              <button type="button" class="btn btn-ghost btn-sm" data-skin-pose="front">Спереди</button>
              <button type="button" class="btn btn-ghost btn-sm" data-skin-pose="back">Сзади</button>
              <button type="button" class="btn btn-ghost btn-sm${spinning ? ' is-on' : ''}" data-skin-spin>${icon('refresh', 13)} Вращать</button>
              <button type="button" class="btn btn-ghost btn-sm is-on" data-skin-overlay>${icon('layers', 13)} Второй слой</button>
            </div>
          </div>
          <div class="skin-flat-row">
            <div class="skin-flat-card"><canvas id="skin-flat-front" width="64" height="128"></canvas><span>Спереди</span></div>
            <div class="skin-flat-card"><canvas id="skin-flat-back" width="64" height="128"></canvas><span>Сзади</span></div>
            <div class="skin-flat-card"><canvas id="skin-flat-head" width="64" height="64"></canvas><span>Голова</span></div>
          </div>
          <p class="dep-note">${
            isMs
              ? 'Кнопка «Применить» загрузит скин прямо в ваш Microsoft-аккаунт Minecraft через официальный API Mojang.'
              : 'Вы используете локальный офлайн-профиль. При запуске игры Helios автоматически подключит скин для одиночного мира (через ресурспак HeliosSkin.zip или папку CustomSkinLoader/OfflineSkins, если такой мод установлен). Для смены скина на онлайн-серверах войдите через Microsoft.'
          }</p>
          ${isSavedTab ? `<div style="margin-top:14px"><button type="button" class="btn btn-quiet btn-sm" style="color:var(--danger)" data-skin-delete>${icon('trash', 14)} Удалить из «Моих скинов»</button></div>` : ''}
        </div>
        <div class="drawer-foot">
          <button type="button" class="btn btn-primary" data-skin-apply>${icon('check', 15)} Применить</button>
          <button type="button" class="btn btn-ghost" data-skin-save>${icon('plus', 15)} ${isSaved ? 'Обновить в моих' : 'В мои скины'}</button>
          <button type="button" class="btn btn-ghost" data-skin-download>${icon('download', 15)} Скачать PNG</button>
        </div>`,
      onClose: () => {
        viewer3d?.destroy();
        viewer3d = null;
        if (drawerCtl === ctl) drawerCtl = null;
      },
    });
    drawerCtl = ctl;

    const mount3d = ctl.el.querySelector('#skin-3d-mount');
    const rebuildPreviews = () => {
      if (!loadedImg || drawerCtl !== ctl) return;
      viewer3d?.destroy();
      viewer3d = createSkin3DViewer(mount3d, loadedImg, { slim: variant === 'slim', overlay: showOverlay, spin: spinning, unit: 6.2 });
      const front = ctl.el.querySelector('#skin-flat-front');
      const back = ctl.el.querySelector('#skin-flat-back');
      const head = ctl.el.querySelector('#skin-flat-head');
      if (front) renderSkin2D(front, loadedImg, { slim: variant === 'slim', scale: 4, view: 'front', overlay: showOverlay });
      if (back) renderSkin2D(back, loadedImg, { slim: variant === 'slim', scale: 4, view: 'back', overlay: showOverlay });
      if (head) renderSkin2D(head, loadedImg, { slim: variant === 'slim', scale: 8, view: 'head', overlay: showOverlay });
    };

    const isLocal = isSavedTab || item.source === 'local';
    loadSkinImageWithFallback(isLocal ? { ...item, localOnly: true } : item, ctx.api.invoke)
      .then((img) => {
        if (drawerCtl !== ctl) return;
        loadedImg = img;
        rebuildPreviews();
      })
      .catch((error) => {
        if (drawerCtl !== ctl) return;
        mount3d.innerHTML = `<span class="field-error">${esc(normalizeError(error))}</span>`;
      });

    ctl.el.addEventListener('click', async (event) => {
      const btn = event.target.closest('button');
      if (!btn) return;
      if (btn.dataset.skinVar) {
        variant = btn.dataset.skinVar === 'slim' ? 'slim' : 'classic';
        ctl.el.querySelectorAll('[data-skin-var]').forEach((b) => b.classList.toggle('active', b.dataset.skinVar === variant));
        const applyBtn = ctl.el.querySelector('[data-skin-apply]');
        if (applyBtn) {
          applyBtn.disabled = false;
          applyBtn.innerHTML = `${icon('check', 15)} Применить`;
        }
        rebuildPreviews();
        return;
      }
      if (btn.dataset.skinPose) {
        spinning = false;
        ctl.el.querySelector('[data-skin-spin]')?.classList.remove('is-on');
        viewer3d?.setView(btn.dataset.skinPose);
        return;
      }
      if (btn.matches('[data-skin-spin]')) {
        spinning = !spinning;
        btn.classList.toggle('is-on', spinning);
        viewer3d?.setSpin(spinning);
        return;
      }
      if (btn.matches('[data-skin-overlay]')) {
        showOverlay = !showOverlay;
        btn.classList.toggle('is-on', showOverlay);
        viewer3d?.setOverlay(showOverlay);
        return;
      }
      if (btn.matches('[data-skin-apply]')) {
        const orig = btn.innerHTML;
        btn.disabled = true;
        btn.innerHTML = `${icon('refresh', 15, 'spin')} Применяем…`;
        try {
          await applySkinItem(item, variant);
          btn.innerHTML = `${icon('check', 15)} Применён`;
        } catch {
          btn.disabled = false;
          btn.innerHTML = orig;
        }
        return;
      }
      if (btn.matches('[data-skin-save]')) {
        btn.disabled = true;
        const ok = await saveSkinItem(item, variant);
        btn.disabled = false;
        if (ok) btn.innerHTML = `${icon('check', 15)} Сохранено`;
        return;
      }
      if (btn.matches('[data-skin-download]')) {
        await downloadSkinItem(item);
        return;
      }
      if (btn.matches('[data-skin-delete]')) {
        const ok = await ctx.confirmDialog({
          title: 'Удалить скин из «Моих скинов»?',
          message: `Файл «${item.name}» будет удалён из папки Helios.`,
          confirmText: 'Удалить',
          danger: true,
        });
        if (!ok) return;
        try {
          const list = await ctx.api.invoke('skins_delete', { skinId: item.id });
          state.saved = Array.isArray(list) ? list : [];
          if (ctx.data.settings.activeSkin?.id === String(item.id).toLowerCase()) {
            ctx.data.settings.activeSkin = null;
            refreshActiveBanner();
          }
          syncSavedBadge();
          ctx.closeDrawer();
          updateResultsDom();
          ctx.toast('Скин удалён.', 'success');
        } catch (error) {
          ctx.toast(normalizeError(error), 'error');
        }
      }
    });
  }

  function triggerSearch() {
    clearTimeout(searchTimer);
    const q = state.query.trim();
    state.activeChip = '';
    state.page = 1;
    if (state.tab === 'player') {
      state.mode = 'player';
    } else if (q) {
      state.mode = 'search';
    } else if (state.tab === 'all') {
      state.mode = 'all';
    } else {
      state.mode = state.tab;
    }
    void loadSkins();
  }

  function bindControls(root) {
    const search = root.querySelector('#skins-search');
    if (search) {
      search.addEventListener('input', () => {
        state.query = search.value;
        if (state.tab === 'player') return;
        clearTimeout(searchTimer);
        searchTimer = setTimeout(() => {
          if (!rootEl?.isConnected || ctx.state.route !== 'skins') return;
          triggerSearch();
        }, 420);
      });
      search.addEventListener('keydown', (event) => {
        if (event.key === 'Enter') {
          event.preventDefault();
          state.query = search.value;
          triggerSearch();
        }
        if (event.key === 'Escape' && search.value) {
          search.value = '';
          state.query = '';
          triggerSearch();
        }
      });
    }
    const importInput = root.querySelector('#skin-import-input');
    importInput?.addEventListener('change', async () => {
      const file = importInput.files?.[0];
      importInput.value = '';
      if (!file) return;
      try {
        if (file.type !== 'image/png' && !/\.png$/i.test(file.name)) {
          throw new Error('Поддерживаются только PNG-скины (64×64 или 64×32).');
        }
        const base64 = await readFileAsBase64(file);
        const name = file.name.replace(/\.png$/i, '').slice(0, 48) || 'Мой скин';
        const saved = await ctx.api.invoke('skins_import', { name, variant: 'classic', pngBase64: base64 });
        await refreshSaved();
        ctx.toast(`Скин «${saved.name}» добавлен в «Мои скины».`, 'success');
        if (state.tab === 'saved') updateResultsDom();
        openSkinDrawer({ ...saved, source: 'local', textureUrl: '', slim: saved.variant === 'slim' });
      } catch (error) {
        ctx.toast(normalizeError(error), 'error', 6000);
      }
    });
  }

  function bindGlobal(root) {
    if (boundRoots.has(root)) return;
    boundRoots.add(root);

    root.addEventListener('submit', (event) => {
      const form = event.target.closest('[data-skin-jump-form]');
      if (!form) return;
      event.preventDefault();
      const input = form.querySelector('.skin-page-input');
      const next = Math.max(1, Math.min(state.lastPage, Math.trunc(Number(input?.value)) || 1));
      if (next !== state.page) {
        state.page = next;
        void loadSkins();
        document.getElementById('main')?.scrollTo({ top: 0, behavior: 'smooth' });
      }
    });

    root.addEventListener('click', async (event) => {
      const btn = event.target.closest('button');
      if (!btn) return;
      if (btn.matches('[data-import-skin]')) {
        root.querySelector('#skin-import-input')?.click();
        return;
      }
      if (btn.matches('[data-open-skins-dir]')) {
        try {
          await ctx.api.invoke('skins_open_folder');
        } catch (error) {
          ctx.toast(normalizeError(error), 'error');
        }
        return;
      }
      if (btn.dataset.skinTab) {
        clearTimeout(searchTimer);
        state.tab = btn.dataset.skinTab;
        state.page = 1;
        state.activeChip = '';
        if (state.tab !== 'player' && state.tab !== 'saved') state.mode = state.tab;
        if (state.tab === 'player') state.mode = 'player';
        state.query = '';
        ctx.rerender({ keepScroll: false });
        return;
      }
      if (btn.dataset.skinChip) {
        clearTimeout(searchTimer);
        const slug = btn.dataset.skinChip;
        const chipMode = btn.dataset.chipMode || 'search';
        if (state.activeChip === slug) {
          state.activeChip = '';
          state.query = '';
          state.mode = state.tab === 'trending30' || state.tab === 'all' ? state.tab : 'trending7';
        } else {
          state.activeChip = slug;
          state.mode = chipMode;
          state.query = chipMode === 'search' ? slug : '';
        }
        state.page = 1;
        ctx.rerender({ keepScroll: false });
        return;
      }
      if (btn.matches('[data-skin-search-btn]')) {
        const input = root.querySelector('#skins-search');
        if (input) state.query = input.value;
        triggerSearch();
        return;
      }
      if (btn.matches('[data-skin-random]')) {
        const maxRand = Math.min(state.lastPage || 1000, 5000);
        state.page = Math.max(1, Math.floor(Math.random() * maxRand) + 1);
        void loadSkins();
        document.getElementById('main')?.scrollTo({ top: 0, behavior: 'smooth' });
        return;
      }
      if (btn.matches('[data-skin-retry]')) {
        void loadSkins();
        return;
      }
      if (btn.dataset.skinPage) {
        const next = Math.max(1, Math.min(state.lastPage, Number(btn.dataset.skinPage) || 1));
        if (next === state.page) return;
        state.page = next;
        void loadSkins();
        document.getElementById('main')?.scrollTo({ top: 0, behavior: 'smooth' });
        return;
      }
      if (btn.dataset.skinOpen !== undefined) {
        const item = currentList()[Number(btn.dataset.skinOpen)];
        if (item) openSkinDrawer(item);
        return;
      }
      if (btn.dataset.skinApplyQuick !== undefined) {
        const item = currentList()[Number(btn.dataset.skinApplyQuick)];
        if (!item) return;
        btn.disabled = true;
        try {
          await applySkinItem(item);
        } catch {
          btn.disabled = false;
        }
        return;
      }
      if (btn.dataset.skinDownloadQuick !== undefined) {
        const item = currentList()[Number(btn.dataset.skinDownloadQuick)];
        if (item) await downloadSkinItem(item);
      }
    });
  }

  function mount(root) {
    rootEl = root;
    bindGlobal(root);
    bindControls(root);
    void paintActiveThumb();
    void refreshSaved().then(() => {
      if (rootEl?.isConnected && state.tab !== 'saved' && !state.loading) updateResultsDom();
    });
    if (!tagsLoaded) {
      ctx.api.invoke('skins_tags').then((tags) => {
        if (Array.isArray(tags) && tags.length) {
          tagsLoaded = true;
          extraTags = tags;
          const chipsEl = rootEl?.isConnected ? rootEl.querySelector('.skin-chips') : null;
          if (chipsEl && ctx.state.route === 'skins') {
            const extraHtml = extraTags
              .filter((t) => !QUICK_CHIPS.some(([s]) => s === t.slug))
              .slice(0, 6)
              .map(
                (t) => `<button type="button" class="skin-chip${state.activeChip === t.slug ? ' is-on' : ''}" data-skin-chip="${esc(t.slug)}" data-chip-mode="tag">${esc(t.name)} <span class="count">${fmtNum(t.skinsCount)}</span></button>`
              )
              .join('');
            if (extraHtml) chipsEl.insertAdjacentHTML('beforeend', extraHtml);
          }
        }
      }).catch(() => {});
    }
    void loadSkins();
  }

  return { render, mount };
}
