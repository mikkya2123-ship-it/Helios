import { icon } from '../icons.js';
import { esc, copyText, normalizeError, syncRangeTrack } from '../ui.js';

const STYLES = [
  { id: 'observatory', name: 'Обсерватория' },
  { id: 'minecraft', name: 'Minecraft' },
  { id: 'newyear', name: 'Новый год' },
];

function normalizeTheme(value) {
  return value === 'minecraft' || value === 'newyear' ? value : 'observatory';
}

function styleName(value) {
  const id = normalizeTheme(value);
  return STYLES.find((style) => style.id === id)?.name || STYLES[0].name;
}

export function createSettingsView(ctx) {
  let rootEl = null;
  let initial = null;
  let dirty = false;
  let selectedTheme = 'observatory';

  function styleRefs() {
    if (!rootEl) return null;
    return {
      picker: rootEl.querySelector('[data-style-picker]'),
      toggle: rootEl.querySelector('[data-style-toggle]'),
      drawer: rootEl.querySelector('[data-style-drawer]'),
      current: rootEl.querySelector('[data-style-current]'),
    };
  }

  function syncStyleUi() {
    const refs = styleRefs();
    if (!refs) return;
    refs.current.textContent = styleName(selectedTheme);
    rootEl.querySelectorAll('[data-style-option]').forEach((btn) => {
      btn.setAttribute('aria-pressed', btn.dataset.styleOption === selectedTheme ? 'true' : 'false');
    });
  }

  function setDrawer(open) {
    const refs = styleRefs();
    if (!refs) return;
    refs.picker.classList.toggle('is-open', open);
    refs.toggle.setAttribute('aria-expanded', open ? 'true' : 'false');
    refs.drawer.setAttribute('aria-hidden', open ? 'false' : 'true');
    if ('inert' in refs.drawer) refs.drawer.inert = !open;
    else if (open) refs.drawer.removeAttribute('inert');
    else refs.drawer.setAttribute('inert', '');
  }

  function closeDrawer(focusToggle = false) {
    setDrawer(false);
    if (focusToggle) styleRefs()?.toggle?.focus();
  }

  function collect() {
    if (!rootEl) return null;
    const s = ctx.data.settings;
    const javaPath = rootEl.querySelector('#set-java-path')?.value.trim() || '';
    return {
      defaultMemoryMb: Math.round(Number(rootEl.querySelector('#set-memory-num')?.value)) || s.defaultMemoryMb || 4096,
      javaPath: javaPath || null,
      msClientId: rootEl.querySelector('#set-client-id')?.value.trim() || '',
      optimizeJvm: Boolean(rootEl.querySelector('#set-opt-jvm')?.checked),
      liquidGlass: Boolean(rootEl.querySelector('#set-glass')?.checked),
      reduceMotion: Boolean(rootEl.querySelector('#set-motion')?.checked),
      showCosmos: s.showCosmos !== false,
      theme: selectedTheme,
      autoBackupWorlds: Boolean(rootEl.querySelector('#set-auto-backup')?.checked),
      updateRepo: rootEl.querySelector('#set-update-repo')?.value.trim() || '',
    };
  }

  function snapshotString(patch) {
    return JSON.stringify(patch);
  }

  function updateDirty() {
    if (!rootEl || !initial) return;
    const current = collect();
    dirty = snapshotString(current) !== snapshotString(initial);
    const note = rootEl.querySelector('[data-dirty]');
    if (note) note.hidden = !dirty;
    const reset = rootEl.querySelector('[data-reset]');
    if (reset) reset.disabled = !dirty;
    const save = rootEl.querySelector('[data-save]');
    if (save) save.classList.toggle('has-changes', dirty);
  }

  function render() {
    const s = ctx.data.settings;
    const acc = ctx.data.account;
    initial = {
      defaultMemoryMb: s.defaultMemoryMb || 4096,
      javaPath: s.javaPath || null,
      msClientId: s.msClientId || '',
      optimizeJvm: Boolean(s.optimizeJvm),
      liquidGlass: s.liquidGlass !== false,
      reduceMotion: Boolean(s.reduceMotion),
      showCosmos: s.showCosmos !== false,
      theme: normalizeTheme(s.theme),
      autoBackupWorlds: s.autoBackupWorlds !== false,
      updateRepo: s.updateRepo || '',
    };
    const sm = ctx.data.systemMemory || { totalMb: 16384, availableMb: 8192, recommendedMb: 6144, safeMaxMb: 12288 };
    const maxMem = Math.max(2048, Number(sm.safeMaxMb) || 12288);
    const maxGb = Math.max(2, Math.round(maxMem / 1024));
    const presetsMb = [2048, 4096, 6144, 8192, 12288].filter((v) => v <= maxMem);
    selectedTheme = initial.theme;
    dirty = false;
    return `<div class="view view-narrow settings-view">
      <div class="settings-layout">
        <section class="settings-window settings-window-main" aria-labelledby="settings-title">
          <header class="settings-window-head">
            <h1 id="settings-title">Настройки</h1>
            <p>Память, Java, профиль и интерфейс. Всё хранится локально в папке Helios и применяется после нажатия «Сохранить настройки».</p>
          </header>
          <fieldset class="settings-group">
            <legend>Java и производительность</legend>
            <div class="field">
              <div class="memory-head">
                <label class="field-label" for="set-memory-num">Память по умолчанию для новых инстансов</label>
                <span class="memory-readout" data-mem-out>${initial.defaultMemoryMb} МБ</span>
              </div>
              <div class="memory-range">
                <span class="range-end">512 МБ</span>
                <input type="range" id="set-memory" min="512" max="${maxMem}" step="256" value="${Math.min(maxMem, Math.max(512, initial.defaultMemoryMb))}" aria-label="Память по умолчанию">
                <span class="range-end">${maxGb} ГБ</span>
                <input class="input" id="set-memory-num" type="number" min="512" max="${maxMem}" step="256" value="${Math.min(maxMem, initial.defaultMemoryMb)}" style="width:104px;padding:0 8px;text-align:center">
              </div>
              <div class="mem-presets">
                ${presetsMb.map((v) => `<button type="button" class="mem-preset-btn${v === initial.defaultMemoryMb ? ' is-active' : ''}${v === sm.recommendedMb ? ' is-rec' : ''}" data-mem-preset="${v}">${v / 1024} ГБ${v === sm.recommendedMb ? ' · советуем' : ''}</button>`).join('')}
              </div>
              <p class="field-hint">На ПК: ${Math.round(sm.totalMb / 1024)} ГБ ОЗУ (свободно ${(sm.availableMb / 1024).toFixed(1)} ГБ). Используется для новых инстансов и модпаков.</p>
            </div>
            <div class="pref-row">
              <div class="pref-copy">
                <div class="pref-title">Автокопия миров перед обновлением модов</div>
                <div class="pref-desc">Перед массовым обновлением модов Helios сохраняет резервные копии миров в <code>.helios/world_backups</code>.</div>
              </div>
              <label class="switch"><input type="checkbox" id="set-auto-backup" ${initial.autoBackupWorlds ? 'checked' : ''} aria-label="Автокопия миров"><span class="switch-track"></span></label>
            </div>
            <div class="field">
              <label class="field-label" for="set-java-path">Путь к Java <span class="optional">необязательно</span></label>
              <input class="input" id="set-java-path" autocomplete="off" spellcheck="false" placeholder="Авто: Java от Mojang" value="${esc(initial.javaPath || '')}">
              <p class="field-hint">Пусто: Helios сам скачает официальный runtime Mojang под версию игры (Java 8, 17, 21 или 25). Можно указать папку JDK/JRE или путь к java.exe.</p>
            </div>
            <div class="pref-row">
              <div class="pref-copy">
                <div class="pref-title">Оптимизированные JVM-флаги</div>
                <div class="pref-desc">G1GC и параметры пауз для новых инстансов. Для старых версий на Java 8 используется щадящий набор. Отключайте, если настраиваете Java вручную.</div>
              </div>
              <label class="switch"><input type="checkbox" id="set-opt-jvm" ${initial.optimizeJvm ? 'checked' : ''} aria-label="Оптимизированные JVM-флаги"><span class="switch-track"></span></label>
            </div>
          </fieldset>

          <fieldset class="settings-group">
            <legend>Аккаунт</legend>
            <div class="account-current" style="margin-bottom:16px">
              <span class="account-avatar" aria-hidden="true">${acc.loggedIn ? esc((acc.name || '?').slice(0, 1).toUpperCase()) : icon('user', 18)}</span>
              <div class="account-current-body">
                <div class="ac-name">${acc.loggedIn ? esc(acc.name) : 'Профиль не выбран'}</div>
                <div class="ac-meta">${acc.loggedIn ? (acc.offline ? 'Локальный профиль · офлайн-режим' : 'Microsoft-аккаунт · лицензия подтверждена') : 'Войдите, чтобы запускать игру и скачивать официальные файлы'}</div>
              </div>
              <button type="button" class="btn btn-ghost btn-sm" data-open-account>${icon('user', 14)} ${acc.loggedIn ? 'Сменить' : 'Войти'}</button>
            </div>
            <div class="field">
              <label class="field-label" for="set-client-id">Azure Client ID для входа Microsoft</label>
              <input class="input" id="set-client-id" autocomplete="off" spellcheck="false" placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" value="${esc(initial.msClientId)}">
              <p class="field-hint">Публичное приложение Azure с разрешениями <code>XboxLive.signin</code> и <code>offline_access</code>. Client ID не является секретом, но нужен, чтобы Microsoft выдал одноразовый код входа. Его можно также задать переменной окружения <code>HELIOS_MS_CLIENT_ID</code>.</p>
            </div>
          </fieldset>

          <fieldset class="settings-group">
            <legend>Интерфейс</legend>
            <div class="pref-row style-row">
              <div class="pref-copy">
                <div class="pref-title">Стиль лаунчера</div>
                <div class="pref-desc">Три стиля интерфейса. Нажмите на кнопку, чтобы открыть компактную шторку.</div>
              </div>
              <div class="style-picker" data-style-picker>
                <button type="button" class="style-picker-btn" data-style-toggle aria-expanded="false" aria-controls="style-drawer">
                  <span class="style-picker-value" data-style-current>${esc(styleName(initial.theme))}</span>
                  ${icon('chevronDown', 14)}
                </button>
                <div class="style-drawer" id="style-drawer" data-style-drawer aria-hidden="true" inert>
                  <div class="style-drawer-inner">
                    <div class="style-options" role="group" aria-label="Стили лаунчера">
                      ${STYLES.map(
                        (style) => `<button type="button" class="style-option" data-style-option="${style.id}" aria-pressed="${initial.theme === style.id ? 'true' : 'false'}">
                          <span class="style-option-name">${esc(style.name)}</span>
                          <span class="style-check" aria-hidden="true">${icon('check', 14)}</span>
                        </button>`
                      ).join('')}
                    </div>
                  </div>
                </div>
              </div>
            </div>
            <div class="pref-row">
              <div class="pref-copy">
                <div class="pref-title">Liquid Glass</div>
                <div class="pref-desc">Преломление фона по краям кнопки «Играть» и поля поиска SolsticeMods. В стиле Minecraft отключено. Без него остаются матовые поверхности без SVG-фильтров: полезно на слабых GPU.</div>
              </div>
              <label class="switch"><input type="checkbox" id="set-glass" ${initial.liquidGlass ? 'checked' : ''} aria-label="Liquid Glass"><span class="switch-track"></span></label>
            </div>
            <div class="pref-row">
              <div class="pref-copy">
                <div class="pref-title">Уменьшить движение</div>
                <div class="pref-desc">Отключает плавные переходы, эффект фонаря на ANSI-арте, движение Liquid Glass и пружинное растяжение кнопки «Играть». Системная настройка Windows «Уменьшение анимации» учитывается автоматически.</div>
              </div>
              <label class="switch"><input type="checkbox" id="set-motion" ${initial.reduceMotion ? 'checked' : ''} aria-label="Уменьшить движение"><span class="switch-track"></span></label>
            </div>
          </fieldset>

          <div class="settings-foot">
            <span class="dirty-note" data-dirty hidden>Есть несохранённые изменения</span>
            <div style="display:flex;gap:8px;flex-wrap:wrap;margin-left:auto">
              <button type="button" class="btn btn-quiet" data-reset disabled>Сбросить</button>
              <button type="button" class="btn btn-primary" data-save>${icon('check', 15)} Сохранить настройки</button>
            </div>
          </div>
        </section>

        <aside class="settings-window settings-window-side" aria-labelledby="settings-system-title">
          <header class="settings-window-head">
            <h2 id="settings-system-title">Система</h2>
            <p>Хранилище, источники данных и сведения о приложении.</p>
          </header>
          <div class="storage-card">
            <h3>Хранилище Helios</h3>
            <p class="field-hint" style="margin-bottom:10px">Общие файлы игры: клиент, библиотеки, ресурсы, Java и профили загрузчиков. Каждый инстанс хранит только свои моды, миры и настройки.</p>
            <p class="path-line">${esc(ctx.data.sharedDir || '')}</p>
            <button type="button" class="btn btn-ghost btn-sm" data-copy-path>${icon('copy', 14)} Скопировать путь</button>
            <p class="about-line">Настройки и список инстансов: <span class="path-line" style="display:inline">${esc(ctx.data.baseDir || '')}</span></p>
          </div>
          <div class="storage-card">
            <h3>Источники</h3>
            <p class="field-hint" style="margin-bottom:8px"><strong style="color:var(--soft);font-weight:500">Mojang</strong>: версии, клиент, библиотеки, ресурсы и Java runtime. Все файлы проверяются по SHA-1.</p>
            <p class="field-hint" style="margin-bottom:8px"><strong style="color:var(--soft);font-weight:500">Fabric · Quilt · Forge · NeoForge</strong>: официальные метаданные и установщики загрузчиков.</p>
            <p class="field-hint"><strong style="color:var(--soft);font-weight:500">Modrinth</strong>: каталог SolsticeMods: поиск, версии, файлы и модпаки. Файлы проверяются по SHA-512.</p>
          </div>
          <div class="storage-card">
            <h3>Обновления Helios</h3>
            <label class="field-label" for="set-update-repo" style="margin-top:6px">GitHub-репозиторий релизов</label>
            <input class="input" id="set-update-repo" autocomplete="off" spellcheck="false" placeholder="mikkya2123-ship-it/Helios-Releases" value="${esc(initial.updateRepo)}">
            <p class="field-hint" style="margin-top:6px">По умолчанию используется <code>Helios-Releases</code>. Свежие версии устанавливаются прямо по кнопке «${esc(ctx.data.launcherVersion || '1.0.3')}» в шапке окна.</p>
            <button type="button" class="btn btn-ghost btn-sm" style="margin-top:8px" data-open-updater>${icon('refresh', 14)} Проверить сейчас</button>
          </div>
          <div class="storage-card">
            <h3>О приложении</h3>
            <p class="field-hint">Helios ${esc(ctx.data.launcherVersion || '1.0.3')} · платформа ${esc(ctx.data.platform || 'windows-x64')}${ctx.isMock ? ' · режим предпросмотра интерфейса' : ''}</p>
            <p class="about-line">Неофициальный лаунчер. Не связан с Mojang Studios, Microsoft, Modrinth, Fabric, Quilt, Forge или NeoForge. Minecraft является товарным знаком Mojang Synergies AB.</p>
            <p class="about-line">Приватность: Helios не собирает телеметрию. Токены Microsoft живут в памяти до закрытия окна, настройки и инстансы хранятся только на этом компьютере.</p>
          </div>
        </aside>
      </div>
    </div>`;
  }

  function restoreValues() {
    if (!rootEl || !initial) return;
    const memRange = rootEl.querySelector('#set-memory');
    memRange.value = String(Math.min(32768, Math.max(512, initial.defaultMemoryMb)));
    syncRangeTrack(memRange);
    rootEl.querySelector('#set-memory-num').value = String(initial.defaultMemoryMb);
    rootEl.querySelector('[data-mem-out]').textContent = `${initial.defaultMemoryMb} МБ`;
    rootEl.querySelector('#set-java-path').value = initial.javaPath || '';
    rootEl.querySelector('#set-client-id').value = initial.msClientId || '';
    rootEl.querySelector('#set-opt-jvm').checked = initial.optimizeJvm;
    rootEl.querySelector('#set-glass').checked = initial.liquidGlass;
    rootEl.querySelector('#set-motion').checked = initial.reduceMotion;
    const autoBk = rootEl.querySelector('#set-auto-backup');
    if (autoBk) autoBk.checked = initial.autoBackupWorlds;
    const updRepo = rootEl.querySelector('#set-update-repo');
    if (updRepo) updRepo.value = initial.updateRepo || '';
    selectedTheme = normalizeTheme(initial.theme);
    syncStyleUi();
    closeDrawer();
    updateDirty();
  }

  function mount(root) {
    rootEl = root;
    selectedTheme = normalizeTheme(initial?.theme || ctx.data.settings.theme);
    syncStyleUi();
    closeDrawer();
    root.addEventListener('keydown', (event) => {
      if (event.key === 'Escape' && styleRefs()?.picker?.classList.contains('is-open')) {
        event.stopPropagation();
        closeDrawer(true);
      }
    });
    const memRange = root.querySelector('#set-memory');
    const memNum = root.querySelector('#set-memory-num');
    const memOut = root.querySelector('[data-mem-out]');
    const syncMem = (value, updateInput = true) => {
      const sm = ctx.data.systemMemory || { safeMaxMb: 12288, recommendedMb: 6144 };
      const maxMem = Math.max(2048, Number(sm.safeMaxMb) || 12288);
      const n = Math.min(maxMem, Math.max(512, Math.round(Number(value)) || sm.recommendedMb || 4096));
      memRange.value = String(n);
      syncRangeTrack(memRange);
      if (updateInput) memNum.value = String(n);
      memOut.textContent = `${n} МБ`;
      root.querySelectorAll('[data-mem-preset]').forEach((b) => {
        b.classList.toggle('is-active', Number(b.dataset.memPreset) === n);
      });
      updateDirty();
    };
    syncRangeTrack(memRange);
    memRange.addEventListener('input', () => syncMem(memRange.value, true));
    memNum.addEventListener('input', () => {
      const n = Number(memNum.value);
      if (Number.isFinite(n) && n > 0) syncMem(n, false);
      else updateDirty();
    });
    memNum.addEventListener('change', () => syncMem(memNum.value, true));
    root.querySelectorAll('input').forEach((inp) => {
      if (inp === memRange || inp === memNum) return;
      inp.addEventListener('input', updateDirty);
      inp.addEventListener('change', updateDirty);
    });

    root.addEventListener('click', async (event) => {
      if (!event.target.closest('[data-style-picker]') && styleRefs()?.picker?.classList.contains('is-open')) {
        closeDrawer();
      }
      const btn = event.target.closest('button');
      if (!btn) return;
      if (btn.matches('[data-style-toggle]')) {
        const open = styleRefs()?.picker?.classList.contains('is-open');
        setDrawer(!open);
        return;
      }
      if (btn.matches('[data-style-option]')) {
        selectedTheme = normalizeTheme(btn.dataset.styleOption);
        syncStyleUi();
        setDrawer(false);
        updateDirty();
        return;
      }
      if (btn.matches('[data-mem-preset]')) {
        syncMem(Number(btn.dataset.memPreset), true);
        return;
      }
      if (btn.matches('[data-open-updater]')) {
        ctx.openChangelogModal?.();
        return;
      }
      if (btn.matches('[data-open-account]')) {
        ctx.openAccountModal();
        return;
      }
      if (btn.matches('[data-copy-path]')) {
        try {
          await copyText(ctx.data.sharedDir || '');
          ctx.toast('Путь скопирован в буфер обмена.', 'success', 2400);
        } catch {
          ctx.toast('Не удалось скопировать путь.', 'error');
        }
        return;
      }
      if (btn.matches('[data-reset]')) {
        restoreValues();
        return;
      }
      if (btn.matches('[data-save]')) {
        const patch = collect();
        if (!patch) return;
        if (patch.defaultMemoryMb < 512 || patch.defaultMemoryMb > 32768) {
          ctx.toast('Память должна быть в пределах 512–32768 МБ.', 'error');
          return;
        }
        btn.disabled = true;
        const original = btn.innerHTML;
        btn.innerHTML = `${icon('refresh', 15, 'spin')} Сохраняем…`;
        try {
          await ctx.saveSettingsPatch(patch);
          initial = { ...patch };
          selectedTheme = normalizeTheme(patch.theme);
          syncStyleUi();
          closeDrawer();
          dirty = false;
          btn.disabled = false;
          btn.innerHTML = original;
          updateDirty();
          ctx.toast('Настройки сохранены и применены.', 'success');
        } catch (error) {
          btn.disabled = false;
          btn.innerHTML = original;
          ctx.toast(normalizeError(error), 'error', 6500);
        }
      }
    });
    updateDirty();
  }

  return { render, mount };
}
