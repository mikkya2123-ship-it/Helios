import { icon } from '../icons.js';
import { avatarFieldHtml, bindAvatarPicker } from '../avatar-picker.js';
import { esc, fmtNum, normalizeError, syncRangeTrack } from '../ui.js';
import { invoke } from '../api.js';

const LOADER_HINTS = {
  vanilla: 'Чистая игра без модов: базовая версия Minecraft.',
  fabric: 'Лёгкий загрузчик для модов производительности и оптимизации. Рекомендуем его.',
  quilt: 'Форк Fabric с собственными расширениями; подходит для большинства модов Fabric.',
  forge: 'Классический загрузчик крупных модовых сборок. Установка дольше остальных.',
  neoforge: 'Современный форк Forge для новых версий Minecraft и больших модпаков.',
};

export function sortVersions(versions) {
  return [...versions].sort((a, b) => (b.releaseTime || b.release_time || '').localeCompare(a.releaseTime || a.release_time || ''));
}

export function loaderHint(loader) {
  return LOADER_HINTS[loader] || '';
}

export function searchableVersions(ctx) {
  const kind = ctx.data.versionsFilter || 'release';
  const list = sortVersions(ctx.data.versions?.versions || []);
  const filtered = kind === 'all' ? list : list.filter((v) => v.kind === kind);
  const q = (ctx.data.versionsSearch || '').trim().toLowerCase();
  return q ? filtered.filter((v) => v.id.toLowerCase().includes(q)) : filtered;
}

export function refreshCombobox(ctx) {
  const root = ctx.modal?.el;
  if (!root) return;
  const input = root.querySelector('[data-version-input]');
  const menu = root.querySelector('[data-combo-menu]');
  if (!input || !menu) return;

  // While the player is typing a filter, keep the typed text and show matches.
  const q = (ctx.data.comboQuery ?? '').trim().toLowerCase();
  const list = sortVersions(ctx.data.versions?.versions || []);
  let items;
  if (q) {
    const direct = list.filter((v) => v.id.toLowerCase().includes(q));
    const releases = list.filter((v) => v.kind === 'release' && !v.id.toLowerCase().includes(q));
    items = [...direct, ...releases].slice(0, 80);
  } else {
    items = list.slice(0, 40);
  }
  const empty = !items.length;
  menu.innerHTML = empty
    ? '<div class="combo-empty">Ничего не найдено. Проверьте написание или обновите список версий.</div>'
    : items
        .map((v) => {
          const id = esc(v.id);
          const tag = v.kind === 'release' ? '' : ({ snapshot: 'снапшот', old_beta: 'бета', old_alpha: 'альфа' }[v.kind] || v.kind);
          const latest = v.id === ctx.data.versions?.latestRelease ? ' · последний релиз' : v.id === ctx.data.versions?.latestSnapshot ? ' · последний снапшот' : '';
          return `<button type="button" class="combo-option${v.id === ctx.data.form.versionId ? ' is-selected' : ''}" role="option" aria-selected="${v.id === ctx.data.form.versionId}" data-version-option="${id}">
            <span>${id}</span>
            <span class="combo-tag">${esc(tag)}${latest}</span>
          </button>`;
        })
        .join('');
}

export function refreshLoaderVersions(ctx, root) {
  const group = root?.querySelector('[data-loader-versions]');
  if (!group) return;
  const { loading, error, items } = ctx.data.loaderVersions;
  if (ctx.data.form.loader === 'vanilla') {
    group.innerHTML = `<p class="field-hint">Vanilla не требует выбора сборки: это официальный клиент Mojang.</p>`;
    const panel = root.querySelector('[data-loader-hint]');
    if (panel) panel.textContent = LOADER_HINTS.vanilla;
    return;
  }
  const hintPanel = root.querySelector('[data-loader-hint]');
  if (hintPanel) hintPanel.textContent = LOADER_HINTS[ctx.data.form.loader] || '';
  if (loading) {
    group.innerHTML = `<p class="field-hint">${icon('refresh', 13, 'spin')} Получаем список сборок…</p>`;
    return;
  }
  if (error) {
    group.innerHTML = `<div class="field-error">${escapeAttr(error)} <button type="button" class="link-btn" data-retry-loaders>Повторить</button></div>`;
    return;
  }
  if (!items.length) {
    group.innerHTML = `<p class="field-error">Для этой версии Minecraft сборок нет. Выберите другую версию или Vanilla.</p>`;
    return;
  }
  const selected = ctx.data.form.loaderVersion;
  group.innerHTML = `<div class="select-wrap">
    <select class="select" id="f-loader-version" aria-label="Версия загрузчика">
      ${items
        .map(
          (v) => `<option value="${escapeAttr(v.version)}"${v.version === selected ? ' selected' : ''}>${escapeAttr(v.version)}${v.stable ? ' · стабильная' : ' · экспериментальная'}</option>`
        )
        .join('')}
    </select>
    ${icon('chevronDown', 15)}
  </div>`;
  group.querySelector('select')?.addEventListener('change', (e) => {
    ctx.data.form.loaderVersion = e.target.value;
  });
}

function escapeAttr(value) {
  return String(value ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

export function renderVersionModal(modalEl, ctx) {
  refreshCombobox(ctx);

  const input = modalEl.querySelector('[data-version-input]');
  const menu = modalEl.querySelector('[data-combo-menu]');
  const toggle = modalEl.querySelector('[data-combo-toggle]');
  let open = false;
  const setOpen = (value) => {
    open = value;
    menu.hidden = !value;
    input.setAttribute('aria-expanded', String(value));
  };
  setOpen(false);

  let lastLoaderVersionReq = ctx.data.form.versionId || '';
  let inputDebounce = 0;

  const choose = (id) => {
    clearTimeout(inputDebounce);
    ctx.data.form.versionId = id;
    ctx.data.comboQuery = '';
    input.value = id;
    setOpen(false);
    refreshCombobox(ctx);
    lastLoaderVersionReq = id;
    void ctx.loadLoaderVersions(id, ctx.data.form.loader);
  };

  input.addEventListener('input', () => {
    const val = input.value.trim();
    ctx.data.comboQuery = input.value;
    ctx.data.form.versionId = val;
    refreshCombobox(ctx);
    setOpen(true);
    clearTimeout(inputDebounce);
    inputDebounce = setTimeout(() => {
      if (!modalEl.isConnected) return;
      if (val !== lastLoaderVersionReq) {
        lastLoaderVersionReq = val;
        void ctx.loadLoaderVersions(val, ctx.data.form.loader);
      }
    }, 350);
  });
  input.addEventListener('focus', () => {
    ctx.data.comboQuery = '';
    refreshCombobox(ctx);
    setOpen(true);
  });
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && open) {
      e.stopPropagation();
      setOpen(false);
    }
    if (e.key === 'Enter') {
      const first = menu.querySelector('[data-version-option]');
      if (open && first) {
        e.preventDefault();
        choose(first.getAttribute('data-version-option'));
      }
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setOpen(true);
      menu.querySelector('[data-version-option]')?.focus();
    }
  });
  toggle?.addEventListener('click', () => {
    setOpen(!open);
    if (open) input.focus();
  });
  menu.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-version-option]');
    if (!btn) return;
    choose(btn.getAttribute('data-version-option'));
  });
  menu.addEventListener('keydown', (e) => {
    const options = [...menu.querySelectorAll('[data-version-option]')];
    const idx = options.indexOf(document.activeElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      options[Math.min(options.length - 1, idx + 1)]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (idx <= 0) input.focus();
      else options[idx - 1].focus();
    } else if (e.key === 'Escape') {
      e.stopPropagation();
      input.focus();
      setOpen(false);
    } else if (e.key === 'Enter' && idx >= 0) {
      e.preventDefault();
      choose(options[idx].getAttribute('data-version-option'));
    }
  });
  input.addEventListener('blur', () => {
    // Allow option clicks to register before closing.
    setTimeout(() => {
      if (!menu.contains(document.activeElement) && document.activeElement !== input) {
        setOpen(false);
        const val = ctx.data.form.versionId.trim();
        if (val !== lastLoaderVersionReq && modalEl.isConnected) {
          lastLoaderVersionReq = val;
          void ctx.loadLoaderVersions(val, ctx.data.form.loader);
        }
      }
    }, 120);
  });
  modalEl.addEventListener('click', async (e) => {
    const btn = e.target.closest('[data-refresh-versions]');
    if (!btn) return;
    btn.disabled = true;
    btn.innerHTML = `${icon('refresh', 13, 'spin')} Обновляем…`;
    try {
      const catalog = await ctx.refreshVersions();
      ctx.data.comboQuery = '';
      refreshCombobox(ctx);
      ctx.toast(`Список версий обновлён: ${catalog.counts.total}`, 'success');
    } catch (error) {
      ctx.toast(String(error), 'error');
    } finally {
      btn.disabled = false;
      btn.innerHTML = 'Обновить';
    }
  });

  // Loaders
  const loaderInputs = modalEl.querySelectorAll('input[name="loader"]');
  const loaderHint = modalEl.querySelector('[data-loader-hint]');
  const presetsWrap = modalEl.querySelector('[data-presets-wrap]');
  const syncPresetsEnabled = (loader) => {
    if (!presetsWrap) return;
    const isVanilla = loader === 'vanilla';
    presetsWrap.classList.toggle('is-disabled', isVanilla);
    presetsWrap.querySelectorAll('input[type="checkbox"]').forEach((cb) => {
      cb.disabled = isVanilla;
      if (isVanilla) cb.checked = false;
    });
  };
  syncPresetsEnabled(ctx.data.form.loader);
  if (loaderHint) loaderHint.textContent = LOADER_HINTS[ctx.data.form.loader] || '';
  loaderInputs.forEach((inp) => {
    inp.addEventListener('change', () => {
      if (!inp.checked) return;
      ctx.data.form.loader = inp.value;
      if (loaderHint) loaderHint.textContent = LOADER_HINTS[inp.value] || '';
      ctx.data.form.loaderVersion = '';
      syncPresetsEnabled(inp.value);
      refreshLoaderVersions(ctx, modalEl);
      void ctx.loadLoaderVersions(ctx.data.form.versionId, inp.value);
    });
  });
  modalEl.addEventListener('click', (e) => {
    if (e.target.closest('[data-retry-loaders]')) {
      void ctx.loadLoaderVersions(ctx.data.form.versionId, ctx.data.form.loader);
    }
  });
  modalEl.querySelector('[data-loader-versions] select')?.addEventListener('change', (e) => {
    ctx.data.form.loaderVersion = e.target.value;
  });
  const avatarPicker = bindAvatarPicker(modalEl, {
    initial: ctx.data.form.avatar || 'default',
    onChange: (value) => {
      ctx.data.form.avatar = value;
    },
  });

  // Memory
  const sysMem = ctx.data.systemMemory || { totalMb: 16384, availableMb: 8192, recommendedMb: 6144, safeMaxMb: 12288 };
  const maxMem = Math.min(32768, Math.max(2048, Number(sysMem.safeMaxMb) || 12288));
  const memRange = modalEl.querySelector('[data-memory-range]');
  const memInput = modalEl.querySelector('#f-memory');
  const syncMemory = (value) => {
    const n = Math.min(maxMem, Math.max(512, Math.round(Number(value)) || sysMem.recommendedMb || 4096));
    ctx.data.form.memoryMb = n;
    if (memRange) {
      memRange.value = String(Math.min(Number(memRange.max), n));
      syncRangeTrack(memRange);
    }
    if (memInput) memInput.value = String(n);
    const readout = modalEl.querySelector('[data-memory-readout]');
    if (readout) readout.textContent = `${n} МБ`;
    modalEl.querySelectorAll('[data-mem-preset]').forEach((b) => {
      b.classList.toggle('is-active', Number(b.dataset.memPreset) === n);
    });
  };
  syncRangeTrack(memRange);
  memRange?.addEventListener('input', () => syncMemory(memRange.value));
  modalEl.addEventListener('click', (e) => {
    const p = e.target.closest('[data-mem-preset]');
    if (p) syncMemory(Number(p.dataset.memPreset));
  });
  memInput?.addEventListener('input', () => {
    const n = Number(memInput.value);
    if (Number.isFinite(n) && n > 0) {
      const clamped = Math.min(maxMem, Math.max(512, Math.round(n)));
      ctx.data.form.memoryMb = clamped;
      if (memRange) {
        memRange.value = String(Math.min(Number(memRange.max), clamped));
        syncRangeTrack(memRange);
      }
      const readout = modalEl.querySelector('[data-memory-readout]');
      if (readout) readout.textContent = `${clamped} МБ`;
    }
  });
  memInput?.addEventListener('change', () => syncMemory(memInput.value));

  // Resolution
  const resCheck = modalEl.querySelector('#f-custom-res');
  const resInputs = modalEl.querySelector('[data-res-inputs]');
  const syncResState = () => {
    if (!resInputs) return;
    const on = resCheck?.checked;
    resInputs.querySelectorAll('input').forEach((i) => (i.disabled = !on));
  };
  resCheck?.addEventListener('change', syncResState);
  syncResState();
  modalEl.querySelectorAll('[data-res-input]').forEach((inp) => {
    inp.addEventListener('input', () => {
      const width = Number(modalEl.querySelector('[data-res-w]')?.value) || 0;
      const height = Number(modalEl.querySelector('[data-res-h]')?.value) || 0;
      ctx.data.form.resolution = resCheck?.checked ? { width, height } : null;
    });
  });

  // Submit
  const form = modalEl.querySelector('form');
  const errorEl = modalEl.querySelector('[data-form-error]');
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    errorEl.textContent = '';
    errorEl.hidden = true;
    const name = modalEl.querySelector('#f-name').value.trim();
    const avatar = avatarPicker.getValue();
    const versionId = ctx.data.form.versionId.trim();
    const loader = ctx.data.form.loader;
    const loaderVersion = ctx.data.form.loaderVersion;
    if (!name) {
      errorEl.textContent = 'Дайте инстансу понятное имя: оно появится в списке слева.';
      errorEl.hidden = false;
      modalEl.querySelector('#f-name').focus();
      return;
    }
    if (!versionId) {
      errorEl.textContent = 'Выберите версию Minecraft из списка.';
      errorEl.hidden = false;
      input.focus();
      return;
    }
    if (loader !== 'vanilla' && !loaderVersion) {
      errorEl.textContent = 'Выберите версию загрузчика или переключитесь на Vanilla.';
      errorEl.hidden = false;
      return;
    }
    const resOn = modalEl.querySelector('#f-custom-res')?.checked;
    let resolution = null;
    if (resOn) {
      resolution = {
        width: Math.round(Number(modalEl.querySelector('[data-res-w]')?.value)),
        height: Math.round(Number(modalEl.querySelector('[data-res-h]')?.value)),
      };
      if (!(resolution.width >= 320 && resolution.height >= 240 && resolution.width <= 7680 && resolution.height <= 4320)) {
        errorEl.textContent = 'Разрешение должно быть в пределах 320×240 … 7680×4320.';
        errorEl.hidden = false;
        return;
      }
    }
    const presets = [...modalEl.querySelectorAll('input[name="mod-preset"]:checked')].map((el) => el.value);
    const submit = modalEl.querySelector('[data-submit]');
    submit.disabled = true;
    submit.innerHTML = `${icon('refresh', 15, 'spin')} Создаём…`;
    try {
      const data = await invokeCreate({
        name,
        avatar,
        versionId,
        loader,
        loaderVersion: loader === 'vanilla' ? null : loaderVersion,
        memoryMb: Math.min(32768, Math.max(512, Math.round(Number(ctx.data.form.memoryMb)) || 4096)),
        resolution,
      });
      const createdId = data.settings.activeInstance;
      ctx.applyBootstrap(data);
      if (loader !== 'vanilla' && presets.length && createdId) {
        submit.innerHTML = `${icon('refresh', 15, 'spin')} Ставим моды…`;
        try {
          const outcome = await invoke('install_preset_mods', {
            instanceId: createdId,
            presets,
            taskId: `preset-${Date.now()}`,
          });
          ctx.state.installedMods.delete(createdId);
          const okCount = outcome?.installed?.length || 0;
          const skipCount = outcome?.skipped?.length || 0;
          ctx.toast(
            `Инстанс «${name}» готов! Установлено модов: ${okCount}${skipCount ? ` (недоступно для ${versionId}: ${outcome.skipped.join(', ')})` : ''}.`,
            'success',
            6800
          );
        } catch (err) {
          ctx.toast(`Инстанс создан, но часть пресетов не поставилась: ${normalizeError(err)}`, 'info', 6800);
        }
      } else {
        ctx.toast(`Инстанс «${name}» создан. Нажмите «Играть», и Helios докачает нужные файлы.`, 'success', 6000);
      }
      ctx.closeModal();
      ctx.navigate('launch');
    } catch (error) {
      errorEl.textContent = normalizeError(error);
      errorEl.hidden = false;
      submit.disabled = false;
      submit.innerHTML = `${icon('plus', 15)} Создать инстанс`;
    }
  });

  modalEl.querySelector('[data-new-version]')?.addEventListener('click', () => ctx.openCreateModal());
}

async function invokeCreate(input) {
  return invoke('create_instance', { input });
}

export function createModalHtml(ctx) {
  const f = ctx.data.form;
  const loaders = [
    ['vanilla', 'Vanilla', 'Без модов, чистый клиент игры'],
    ['fabric', 'Fabric', 'Лёгкий, быстрый, для оптимизации'],
    ['quilt', 'Quilt', 'Форк Fabric с расширениями'],
    ['forge', 'Forge', 'Классика крупных сборок'],
    ['neoforge', 'NeoForge', 'Новый Forge для свежих версий'],
  ];
  return `
  <header class="modal-head">
    <div>
      <h2 id="modal-title" class="modal-title">Новый инстанс</h2>
      <p class="modal-sub">Один инстанс: свой набор модов, миров и настроек. Файлы игры скачаются при первом запуске.</p>
    </div>
    <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
  </header>
  <form class="modal-body" novalidate>
    <div class="field">
      <label class="field-label" for="f-name">Название</label>
      <input class="input" id="f-name" name="name" maxlength="60" autocomplete="off" placeholder="Например, Выживание с друзьями" value="${escapeAttr(f.name)}" data-autofocus>
    </div>
    ${avatarFieldHtml({ value: f.avatar })}
    <div class="field">
      <label class="field-label" for="f-version-input">Версия Minecraft</label>
      <div class="combo">
        <div class="combo-input-wrap">
          <input class="input combo-input" id="f-version-input" data-version-input role="combobox" aria-expanded="false" aria-controls="f-version-menu" aria-autocomplete="list" autocomplete="off" placeholder="${ctx.data.versions ? `Последний релиз: ${escapeAttr(ctx.data.versions.latestRelease)}` : 'Загрузка списка версий…'}" value="${escapeAttr(f.versionId)}">
          <button type="button" class="combo-toggle" data-combo-toggle aria-label="Открыть список версий">${icon('chevronDown', 15)}</button>
        </div>
        <div class="combo-menu" id="f-version-menu" data-combo-menu role="listbox" hidden></div>
      </div>
      <p class="field-hint">${ctx.data.versions ? `${ctx.data.versions.counts.total} версий из официального каталога Mojang: релизы, снапшоты, старые альфы и беты.` : 'Получаем официальный каталог версий Mojang…'} <button type="button" class="link-btn" data-refresh-versions>Обновить</button></p>
    </div>
    <div class="field">
      <span class="field-label">Загрузчик модов</span>
      <div class="loader-options" role="radiogroup" aria-label="Загрузчик модов">
        ${loaders
          .map(
            ([id, label, title]) => `<div class="loader-opt" title="${escapeAttr(title)}">
              <input type="radio" name="loader" id="loader-${id}" value="${id}" ${f.loader === id ? 'checked' : ''}>
              <label for="loader-${id}">${loaderGlyphFor(id)}<span>${label}</span></label>
            </div>`
          )
          .join('')}
      </div>
      <p class="field-hint" data-loader-hint></p>
    </div>
    <div class="field" data-loader-versions></div>
    <div class="field" data-presets-wrap>
      <span class="field-label">Стартовый набор модов <span class="optional">для Fabric / Quilt / Forge / NeoForge</span></span>
      <div class="preset-grid">
        <label class="preset-card"><input type="checkbox" name="mod-preset" value="fps"><span><strong>Больше FPS</strong><small>Sodium/Embeddium, Lithium, FerriteCore, EntityCulling</small></span></label>
        <label class="preset-card"><input type="checkbox" name="mod-preset" value="shaders"><span><strong>Шейдеры</strong><small>Iris Shaders или Oculus + зависимости</small></span></label>
        <label class="preset-card"><input type="checkbox" name="mod-preset" value="coop"><span><strong>Игра с друзьями</strong><small>e4mc — открыть мир по ссылке без хостинга</small></span></label>
      </div>
    </div>
    <div class="field">
      <div class="memory-head">
        <label class="field-label" for="f-memory">Оперативная память</label>
        <span class="memory-value" data-memory-readout>${ctx.data.form.memoryMb} МБ</span>
      </div>
      ${(() => {
        const sm = ctx.data.systemMemory || { totalMb: 16384, availableMb: 8192, recommendedMb: 6144, safeMaxMb: 12288 };
        const maxGb = Math.max(2, Math.round(sm.safeMaxMb / 1024));
        const presetsMb = [2048, 4096, 6144, 8192, 12288].filter((v) => v <= sm.safeMaxMb);
        return `<div class="memory-range">
          <span class="range-end">512 МБ</span>
          <input type="range" data-memory-range min="512" max="${sm.safeMaxMb}" step="256" value="${Math.min(sm.safeMaxMb, Math.max(512, f.memoryMb))}" aria-label="Ползунок памяти">
          <span class="range-end">${maxGb} ГБ</span>
          <input class="input" id="f-memory" data-memory-number type="number" min="512" max="${sm.safeMaxMb}" step="256" value="${Math.min(sm.safeMaxMb, f.memoryMb)}" style="width:104px;padding:0 8px;text-align:center">
        </div>
        <div class="mem-presets">
          ${presetsMb.map((v) => `<button type="button" class="mem-preset-btn${v === f.memoryMb ? ' is-active' : ''}${v === sm.recommendedMb ? ' is-rec' : ''}" data-mem-preset="${v}">${v / 1024} ГБ${v === sm.recommendedMb ? ' · советуем' : ''}</button>`).join('')}
        </div>
        <p class="field-hint">На ПК: ${Math.round(sm.totalMb / 1024)} ГБ ОЗУ (свободно ${(sm.availableMb / 1024).toFixed(1)} ГБ). Безопасный максимум для игры: ${maxGb} ГБ.</p>`;
      })()}
    </div>
    <div class="field">
      <span class="field-label">Окно игры <span class="optional">необязательно</span></span>
      <div class="resolution-row">
        <label class="inline-check"><input type="checkbox" id="f-custom-res" ${f.resolution ? 'checked' : ''}> Своё разрешение окна</label>
        <div class="res-inputs" data-res-inputs>
          <input class="input" data-res-w data-res-input type="number" min="320" max="7680" step="1" value="${f.resolution?.width || 1920}" aria-label="Ширина окна" disabled>
          <span>×</span>
          <input class="input" data-res-h data-res-input type="number" min="240" max="4320" step="1" value="${f.resolution?.height || 1080}" aria-label="Высота окна" disabled>
        </div>
      </div>
      <p class="field-hint">Без галочки игра откроется в полноэкранном режиме.</p>
    </div>
    <p class="field-error" data-form-error hidden></p>
    <footer class="modal-foot">
      <button type="button" class="btn btn-quiet" data-close>Отмена</button>
      <button type="submit" class="btn btn-primary" data-submit>${icon('plus', 15)} Создать инстанс</button>
    </footer>
  </form>`;
}

function loaderGlyphFor(loader) {
  const map = {
    vanilla: '<circle cx="12" cy="12" r="7.5"/><path d="M12 8.5v7"/>',
    fabric: '<path d="M5 7.5 12 4l7 3.5v9L12 20l-7-3.5v-9Z"/><path d="m5 7.5 7 3.7 7-3.7M12 11.2V20"/>',
    quilt: '<path d="M4 5.6 9.6 3.2l4.9 2.4L20 3.8v14.6l-5.5 2.4-4.9-2.4L4 20.4V5.6Z"/><path d="M9.6 3.2v14.8M14.5 5.6v14.8"/>',
    forge: '<path d="M12 3.5 4.5 8v8l7.5 4.5L19.5 16V8L12 3.5Z"/><path d="M8.5 12h7M12 8.5v7"/>',
    neoforge: '<path d="M12 3.2 19.8 8v8L12 20.8 4.2 16V8L12 3.2Z"/><path d="m8.5 15.5 7-7M8.5 8.5l7 7"/>',
  };
  return `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${map[loader]}</svg>`;
}

export function updateMemoryReadout(ctx) {
  const root = ctx.modal?.el;
  if (!root) return;
  const readout = root.querySelector('[data-memory-readout]');
  if (readout) readout.textContent = `${ctx.data.form.memoryMb} МБ`;
}

export function fmtCount(n) {
  return fmtNum(n);
}
