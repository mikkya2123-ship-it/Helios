import { icon } from '../icons.js';
import {
  esc,
  javaMajorFor,
  fmtFullNum,
  fmtDate,
  fmtNum,
  versionTypeLabel,
  normalizeError,
} from '../ui.js';

const FILTERS = [
  ['release', 'Релизы'],
  ['snapshot', 'Снапшоты'],
  ['old', 'Старые', ['old_beta', 'old_alpha']],
  ['all', 'Все'],
];

const ROW_HEIGHT = 58;

export function createVersionsView(ctx) {
  let rootEl = null;
  let currentItems = [];

  function filteredItems() {
    const catalog = ctx.state.catalog;
    if (!catalog) return [];
    const filter = ctx.state.versions.filter;
    const q = ctx.state.versions.query.trim().toLowerCase();
    const list = catalog.versions;
    let result;
    if (filter === 'release') result = list.filter((v) => v.kind === 'release');
    else if (filter === 'snapshot') result = list.filter((v) => v.kind === 'snapshot');
    else if (filter === 'old') result = list.filter((v) => v.kind === 'old_beta' || v.kind === 'old_alpha');
    else result = list;
    if (q) result = result.filter((v) => v.id.toLowerCase().includes(q));
    return result;
  }

  function render() {
    const catalog = ctx.state.catalog;
    const counts = catalog?.counts;
    const filter = ctx.state.versions.filter;
    currentItems = filteredItems();
    return `<div class="view view-narrow">
      <header class="view-head reveal" style="--i:0">
        <div>
          <h1>Версии Minecraft</h1>
          <p>Полный официальный каталог Mojang. Список обновляется из манифеста с частотой раз в полчаса; всё скачивается только по требованию при первом запуске.</p>
        </div>
        <div class="view-head-actions">
          <button type="button" class="btn btn-ghost" data-refresh-catalog>${icon('refresh', 15)} Обновить каталог</button>
        </div>
      </header>
      <div class="versions-summary reveal" style="--i:1">
        <div class="sum-cell"><div class="sum-num">${counts ? fmtFullNum(counts.total) : '…'}</div><div class="sum-label">Всего версий</div></div>
        <div class="sum-cell"><div class="sum-num">${counts ? fmtFullNum(counts.release) : '…'}</div><div class="sum-label">Релизов</div></div>
        <div class="sum-cell"><div class="sum-num">${counts ? fmtFullNum(counts.snapshot) : '…'}</div><div class="sum-label">Снапшотов</div></div>
        <div class="sum-cell"><div class="sum-num">${counts ? fmtFullNum(counts.old_beta + counts.old_alpha) : '…'}</div><div class="sum-label">Бет и альф</div></div>
        <div class="sum-cell"><div class="sum-num" style="font-size:19px">${catalog ? esc(catalog.latestRelease) : '…'}</div><div class="sum-label">Последний релиз</div></div>
      </div>
      <div class="versions-toolbar reveal" style="--i:2">
        <div class="seg" role="tablist" aria-label="Фильтр версий">
          ${FILTERS.map(([id, label, kinds]) => {
            const count = !counts
              ? ''
              : id === 'release'
                ? counts.release
                : id === 'snapshot'
                  ? counts.snapshot
                  : id === 'old'
                    ? counts.old_beta + counts.old_alpha
                    : counts.total;
            void kinds;
            return `<button type="button" class="seg-btn${filter === id ? ' active' : ''}" role="tab" aria-selected="${filter === id}" data-filter="${id}">${label}${count !== '' ? ` <span class="count">${fmtNum(count)}</span>` : ''}</button>`;
          }).join('')}
        </div>
        <input class="input" id="versions-search" type="search" placeholder="Поиск версии: 1.21.1, 26.4, beta…" aria-label="Поиск версии" value="${esc(ctx.state.versions.query)}" autocomplete="off" spellcheck="false">
      </div>
      ${
        catalog
          ? `<div class="virtual-head">
              <span>Версия</span><span>Тип</span><span>Дата выхода</span><span>Java</span><span></span>
            </div>
            <div class="virtual-viewport reveal" id="versions-scroll" tabindex="0" role="list" aria-label="Список версий Minecraft" style="--i:3">
              <div class="virtual-spacer" id="versions-spacer"></div>
            </div>
            <p class="muted" style="margin:12px 2px 0;font-size:12px" id="versions-foot"></p>`
          : `<div class="results-empty reveal" style="--i:3"><h3>Загружаем каталог версий…</h3><p>${icon('refresh', 14, 'spin')} Получаем официальный манифест Mojang.</p></div>`
      }
    </div>`;
  }

  function rowHtml(v, index, total, catalog) {
    const isLatest = v.id === catalog.latestRelease;
    const isLatestSnap = v.id === catalog.latestSnapshot;
    const typ = versionTypeLabel(v.kind);
    const major = javaMajorFor(v.id);
    return `<div class="v-version-row" role="listitem" data-index="${index}" data-version-row-id="${esc(v.id)}">
      <div class="v-id">
        <span class="v-name" title="${esc(v.id)}">${esc(v.id)}</span>
        ${isLatest ? '<span class="v-latest">Релиз</span>' : isLatestSnap ? '<span class="v-latest is-snapshot">Снапшот</span>' : ''}
      </div>
      <span class="v-type">${esc(typ)}</span>
      <span class="v-date">${esc(fmtDate(v.releaseTime || v.release_time))}</span>
      <span class="v-java">${icon('cpu', 14)} Java ${major}</span>
      <span class="v-actions">
        <button type="button" class="btn btn-ghost btn-sm" data-create-version="${esc(v.id)}" title="Создать инстанс на этой версии">${icon('plus', 13)} Инстанс</button>
      </span>
    </div>`;
  }

  function renderWindow() {
    if (!rootEl) return;
    const catalog = ctx.state.catalog;
    const spacer = rootEl.querySelector('#versions-spacer');
    const viewport = rootEl.querySelector('#versions-scroll');
    if (!catalog || !spacer || !viewport) return;
    const total = currentItems.length;
    const shown = currentItems;
    const height = shown.length * ROW_HEIGHT;
    spacer.style.height = `${height}px`;
    const scrollTop = viewport.scrollTop;
    const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - 3);
    const end = Math.min(shown.length, Math.ceil((scrollTop + viewport.clientHeight) / ROW_HEIGHT) + 3);
    const existing = new Map();
    spacer.querySelectorAll('.v-version-row').forEach((row) => {
      existing.set(row.dataset.index, row);
      if (Number(row.dataset.index) < start || Number(row.dataset.index) >= end) row.remove();
    });
    for (let i = start; i < end; i++) {
      if (existing.has(String(i))) {
        existing.get(String(i)).style.transform = `translateY(${i * ROW_HEIGHT}px)`;
        continue;
      }
      const wrapper = document.createElement('div');
      wrapper.innerHTML = rowHtml(shown[i], i, shown.length, catalog);
      const row = wrapper.firstElementChild;
      row.style.transform = `translateY(${i * ROW_HEIGHT}px)`;
      spacer.appendChild(row);
    }
    const foot = rootEl.querySelector('#versions-foot');
    if (foot) {
      foot.textContent = total ? `Показано ${fmtFullNum(total)} версий.` : 'По вашему фильтру версий нет.';
    }
    ctx.state.versions.items = shown;
  }

  function updateFilterUI() {
    if (!rootEl) return;
    rootEl.querySelectorAll('[data-filter]').forEach((btn) => {
      const on = btn.dataset.filter === ctx.state.versions.filter;
      btn.classList.toggle('active', on);
      btn.setAttribute('aria-selected', String(on));
    });
  }

  async function mount(root) {
    rootEl = root;
    if (!ctx.state.catalog) {
      try {
        await ctx.ensureCatalog(false);
      } catch (error) {
        ctx.toast(normalizeError(error), 'error');
      }
      if (ctx.state.route === 'versions') ctx.rerender({ keepScroll: false });
      return;
    }
    currentItems = filteredItems();
    renderWindow();

    const viewport = root.querySelector('#versions-scroll');
    if (viewport) {
      viewport.addEventListener('scroll', () => renderWindow(), { passive: true });
    }

    root.addEventListener('click', async (event) => {
      const btn = event.target.closest('button');
      if (!btn) return;
      if (btn.matches('[data-refresh-catalog]')) {
        const original = btn.innerHTML;
        btn.disabled = true;
        btn.innerHTML = `${icon('refresh', 15, 'spin')} Обновляем…`;
        try {
          await ctx.refreshCatalog();
          if (ctx.state.route === 'versions') ctx.rerender({ keepScroll: false });
          ctx.toast('Каталог версий обновлён из манифеста Mojang.', 'success');
        } catch (error) {
          ctx.toast(normalizeError(error), 'error');
        } finally {
          btn.disabled = false;
          btn.innerHTML = original;
        }
        return;
      }
      if (btn.dataset.filter) {
        ctx.state.versions.filter = btn.dataset.filter;
        updateFilterUI();
        currentItems = filteredItems();
        const vp = root.querySelector('#versions-scroll');
        if (vp) {
          vp.scrollTop = 0;
          vp.innerHTML = '<div class="virtual-spacer" id="versions-spacer"></div>';
        }
        renderWindow();
        return;
      }
      if (btn.matches('[data-create-version]')) {
        const versionId = btn.getAttribute('data-create-version');
        await ctx.openCreateModal({ versionId, name: `Minecraft ${versionId}` });
      }
    });

    root.querySelector('#versions-search')?.addEventListener('input', (event) => {
      ctx.state.versions.query = event.target.value;
      const vp = root.querySelector('#versions-scroll');
      if (vp) vp.scrollTop = 0;
      currentItems = filteredItems();
      const spacer = root.querySelector('#versions-spacer');
      if (spacer) spacer.innerHTML = '';
      renderWindow();
    });
  }

  return { render, mount };
}
