import { icon } from '../icons.js';
import { esc, fmtBytes, fmtRelative, fmtDate, safeImgUrl, copyText, normalizeError } from '../ui.js';
import { openModal } from '../modals.js';

const GAME_MODE_LABELS = {
  survival: 'Выживание',
  creative: 'Творческий',
  adventure: 'Приключение',
  spectator: 'Наблюдатель',
};

const screenshotCache = new Map();

export function renderWorldsTab(inst, worldsState) {
  if (worldsState.loading) {
    return `<div class="empty-block">${icon('refresh', 17, 'spin')}<span>Читаем миры и резервные копии…</span></div>`;
  }
  const worlds = worldsState.worlds || [];
  const backups = worldsState.backups || [];

  const worldsHtml = worlds.length
    ? `<div class="worlds-list">
        ${worlds
          .map((w) => {
            const ic = w.iconDataUrl && safeImgUrl(w.iconDataUrl);
            const mode = w.hardcore ? 'Хардкор' : GAME_MODE_LABELS[w.gameMode] || 'Выживание';
            return `<article class="world-row">
              <div class="world-icon">${ic ? `<img src="${esc(ic)}" alt="">` : icon('globe', 22)}</div>
              <div class="world-body">
                <div class="world-head">
                  <strong class="world-name">${esc(w.name)}</strong>
                  <span class="tag">${esc(mode)}</span>
                  ${w.mcVersion ? `<span class="tag">${esc(w.mcVersion)}</span>` : ''}
                  ${w.backupCount ? `<span class="tag tag-strong">${w.backupCount} копий</span>` : ''}
                </div>
                <div class="world-meta">
                  <span>${esc(fmtBytes(w.sizeBytes))}</span>
                  <span>${esc(fmtRelative(w.lastPlayed))}</span>
                  ${w.seed ? `<button type="button" class="link-btn seed-btn" data-copy-seed="${esc(w.seed)}" title="Скопировать сид">сид: ${esc(w.seed)}</button>` : ''}
                </div>
              </div>
              <div class="world-actions">
                <button type="button" class="btn btn-primary btn-sm" data-play-world="${esc(w.folder)}" title="Запустить Minecraft прямо в этот мир">${icon('play', 13)} Играть</button>
                <button type="button" class="btn btn-ghost btn-sm" data-backup-world="${esc(w.folder)}" title="Сохранить точку восстановления">${icon('archive', 13)} Копия</button>
              </div>
            </article>`;
          })
          .join('')}
      </div>`
    : `<div class="empty-block">${icon('globe', 18)}<span>В этой сборке пока нет сохранённых миров. Создайте мир в игре — он появится здесь автоматически.</span></div>`;

  const backupsHtml = backups.length
    ? `<div class="backups-block">
        <h3 class="sub-head">Точки сохранения (${backups.length})</h3>
        <div class="backups-list">
          ${backups
            .map(
              (b) => `<div class="backup-row">
                <div class="backup-body">
                  <div class="backup-title">${esc(b.worldName)} <span class="tag">${b.reason === 'auto-mod-update' ? 'авто перед обновлением модов' : 'вручную'}</span></div>
                  <div class="backup-meta">${esc(fmtDate(b.createdAt, { time: true }))} · ${esc(fmtBytes(b.sizeBytes))}</div>
                </div>
                <div class="backup-actions">
                  <button type="button" class="btn btn-ghost btn-sm" data-restore-backup="${esc(b.id)}" data-backup-world-name="${esc(b.worldName)}">${icon('undo', 13)} Восстановить</button>
                  <button type="button" class="icon-btn" data-delete-backup="${esc(b.id)}" title="Удалить копию" aria-label="Удалить копию">${icon('trash', 14)}</button>
                </div>
              </div>`
            )
            .join('')}
        </div>
      </div>`
    : '';

  return `<div class="extras-wrap">
    <div class="extras-head">
      <span class="muted">Запуск прямо в мир работает на Minecraft 1.20+. Копии хранятся внутри <code>.helios/world_backups</code>.</span>
      <button type="button" class="btn btn-quiet btn-sm" data-refresh-worlds>${icon('refresh', 13)} Обновить</button>
    </div>
    ${worldsHtml}
    ${backupsHtml}
  </div>`;
}

export function renderScreenshotsTab(inst, shotsState) {
  if (shotsState.loading) {
    return `<div class="empty-block">${icon('refresh', 17, 'spin')}<span>Загружаем галерею скриншотов…</span></div>`;
  }
  const items = shotsState.items || [];
  if (!items.length) {
    return `<div class="extras-wrap">
      <div class="extras-head">
        <span class="muted">Нажмите F2 в игре, чтобы сделать скриншот.</span>
        <button type="button" class="btn btn-quiet btn-sm" data-open-shots-folder>${icon('folder', 13)} Открыть папку</button>
      </div>
      <div class="empty-block">${icon('camera', 18)}<span>Скриншотов пока нет.</span></div>
    </div>`;
  }
  return `<div class="extras-wrap">
    <div class="extras-head">
      <span class="muted">Всего скриншотов: ${items.length}. Нажмите на картинку, чтобы открыть её крупно или скопировать в буфер.</span>
      <div class="extras-head-actions">
        <button type="button" class="btn btn-quiet btn-sm" data-refresh-shots>${icon('refresh', 13)} Обновить</button>
        <button type="button" class="btn btn-quiet btn-sm" data-open-shots-folder>${icon('folder', 13)} Папка</button>
      </div>
    </div>
    <div class="shots-grid">
      ${items
        .map((s) => {
          const cacheKey = `${inst.id}:${s.filename}`;
          const cached = screenshotCache.get(cacheKey);
          return `<div class="shot-card" data-shot-card="${esc(s.filename)}">
            <button type="button" class="shot-thumb" data-open-shot="${esc(s.filename)}" title="Открыть «${esc(s.filename)}»">
              ${cached ? `<img src="${esc(cached)}" alt="${esc(s.filename)}" loading="lazy">` : `<span class="shot-placeholder">${icon('camera', 20)}</span>`}
            </button>
            <div class="shot-foot">
              <span class="shot-name" title="${esc(s.filename)}">${esc(fmtRelative(s.takenAt))} · ${esc(fmtBytes(s.sizeBytes))}</span>
              <div class="shot-actions">
                <button type="button" class="icon-btn" data-copy-shot="${esc(s.filename)}" title="Копировать картинку">${icon('copy', 13)}</button>
                <button type="button" class="icon-btn" data-delete-shot="${esc(s.filename)}" title="Удалить">${icon('trash', 13)}</button>
              </div>
            </div>
          </div>`;
        })
        .join('')}
    </div>
  </div>`;
}

export async function hydrateScreenshots(ctx, root, instanceId, items) {
  let active = 0;
  const queue = [...items].filter((s) => !screenshotCache.has(`${instanceId}:${s.filename}`));
  const pump = async () => {
    while (queue.length && root?.isConnected) {
      const s = queue.shift();
      const key = `${instanceId}:${s.filename}`;
      active++;
      try {
        const dataUrl = await ctx.api.invoke('read_screenshot_data', { instanceId, filename: s.filename });
        if (typeof dataUrl === 'string' && dataUrl.startsWith('data:image/')) {
          screenshotCache.set(key, dataUrl);
          if (screenshotCache.size > 80) {
            const first = screenshotCache.keys().next().value;
            screenshotCache.delete(first);
          }
          const card = root.querySelector(`[data-shot-card="${CSS.escape(s.filename)}"] .shot-thumb`);
          if (card) card.innerHTML = `<img src="${esc(dataUrl)}" alt="${esc(s.filename)}">`;
        }
      } catch {
        /* leave placeholder on failure */
      } finally {
        active--;
      }
    }
  };
  await Promise.all([pump(), pump(), pump()]);
  void active;
}

export async function openScreenshotLightbox(ctx, instanceId, filename) {
  const key = `${instanceId}:${filename}`;
  let dataUrl = screenshotCache.get(key) || '';
  if (!dataUrl) {
    try {
      dataUrl = await ctx.api.invoke('read_screenshot_data', { instanceId, filename });
      screenshotCache.set(key, dataUrl);
    } catch (e) {
      ctx.toast(normalizeError(e), 'error');
      return;
    }
  }
  const modal = openModal({
    className: 'modal-wide modal-lightbox',
    labelledBy: 'shot-modal-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="shot-modal-title" class="modal-title">${esc(filename)}</h2>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body lightbox-body">
        <img src="${esc(dataUrl)}" alt="${esc(filename)}" class="lightbox-img">
      </div>
      <footer class="modal-foot">
        <button type="button" class="btn btn-ghost btn-sm" data-lb-copy>${icon('copy', 14)} Копировать в буфер</button>
        <button type="button" class="btn btn-primary btn-sm" data-close>Готово</button>
      </footer>`,
  });
  modal.el.querySelector('[data-lb-copy]')?.addEventListener('click', async () => {
    try {
      await ctx.api.invoke('copy_screenshot', { instanceId, filename });
      ctx.toast('Скриншот скопирован в буфер обмена.', 'success', 2800);
    } catch (e) {
      ctx.toast(normalizeError(e), 'error');
    }
  });
}

export async function copySeedText(ctx, seed) {
  try {
    await copyText(seed);
    ctx.toast(`Сид скопирован: ${seed}`, 'success', 2500);
  } catch {
    ctx.toast('Не удалось скопировать сид.', 'error');
  }
}
