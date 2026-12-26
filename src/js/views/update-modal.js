import { icon } from '../icons.js';
import { esc, normalizeError, fmtDate, fmtBytes } from '../ui.js';
import { openModal } from '../modals.js';

export const APP_DISPLAY_VERSION = '1.0.4';
const DEFAULT_UPDATE_REPO = 'mikkya2123-ship-it/Helios-Releases';

export const CHANGELOG = [
  {
    version: '1.0.4',
    tag: 'Текущая версия',
    title: 'Серверы, проверка модов до входа, автоочистка и вкладка модов',
    sections: [
      {
        heading: 'Серверы и совместимость',
        items: [
          'Новый раздел «Серверы»: Aternos, exaroton, Pterodactyl, SFTP/папка и локальные серверы с живым пингом, консолью, двусторонней сверкой модов, экспортом архивов и хранением ключей через DPAPI.',
          'Проверка модов до входа: читает список модов и точные версии прямо из пинга Forge (FML3/FML2/FML1) и предлагает исправить всё одной кнопкой ещё до запуска игры.',
          'Единый авторазбор вылетов и киков: читает latest.log и debug.log, распознаёт отказ модов на стороне сервера, редирект динамического адреса Aternos и точные версии каналов.',
          'При запуске под локальным профилем Helios один раз добавляет 29 проверенных серверов без лицензии (online-mode=false) прямо в servers.dat игры — без перезаписи ваших серверов, иконок и удалений.',
        ],
      },
      {
        heading: 'Моды и интерфейс',
        items: [
          'Умная очистка модов: находит битые архивы, дубликаты, моды от другого загрузчика и лишние библиотеки, безопасно переносит их в .helios/disabled_mods с возможностью отката.',
          'Вкладка «Моды» в строке «Обзор | Моды | Миры и копии | Скриншоты» каждого инстанса: поиск, фильтры по типу, очистка и удаление любых установленных файлов (включая добавленные вручную .jar).',
          'Единый скруглённый стиль панелей вкладок, исправленный статус оффлайн/онлайн Aternos и аккуратные правки для тем Minecraft и «Новый год».',
        ],
      },
    ],
  },
  {
    version: '1.0.3',
    title: 'Расширенный разбор вылетов и автопочинка модов',
    sections: [
      {
        heading: 'Новое и исправленное',
        items: [
          'Анализ сразу объединяет свежие crash-reports, helios-*.log, latest.log и debug.log — ошибки больше не теряются между логами.',
          'Находит все недостающие и устаревшие моды за раз (до 12) для Fabric, Quilt, Forge 1.7.10–1.20.4 и NeoForge, включая подмодули Fabric API, языковой провайдер kotlinforforge и блок предложений Fabric.',
          'Пакетное исправление в окне вылета: кнопка «Исправить всё автоматически» по очереди ставит нужные моды, безопасно отключает битые файлы/дубликаты в .helios/disabled_mods и позволяет сразу перезапустить игру.',
          'Сканирование папки mods/ на повреждённые JAR, моды от другого загрузчика и дубликаты Fabric/Quilt.',
          'Точный подбор в SolsticeMods (не ставит случайный мод, если нет хорошего совпадения), автопереключение Quilt → Fabric при отсутствии сборки и безопасная замена старых неотслеживаемых дубликатов.',
        ],
      },
    ],
  },
  {
    version: '1.0.2',
    title: 'Новая минималистичная иконка приложения',
    sections: [
      {
        heading: 'Обновлено',
        items: [
          'Новая векторная иконка Helios — изометрический куб с затмением — во всех размерах для Windows (панель задач, окно, ярлык и установщик).',
        ],
      },
    ],
  },
  {
    version: '1.0.1',
    title: 'Исправления Forge 1.12.2, зависимостей и автопочинки',
    sections: [
      {
        heading: 'Исправления',
        items: [
          'Предзагрузка библиотек Forge/NeoForge до запуска установщика — Forge 1.12.2 больше не падает по таймауту TLS на Java 8.',
          'Исправлен запуск старых версий Minecraft (≤ 1.12.2): добавлен отсутствовавший -cp ${classpath} для launchwrapper.',
          'Установка модов, пресетов и автопочинка теперь рекурсивно доустанавливают все обязательные зависимости.',
          'Разбор вылетов определяет отсутствие главного класса и популярные библиотеки (MixinBooter, Fabric API, Cloth Config, Architectury API, GeckoLib, Curios, Fabric Language Kotlin) с кнопкой автоматической установки.',
          'Убран остаточный фокус на кнопке сворачивания окна.',
        ],
      },
    ],
  },
  {
    version: '1.0',
    title: 'Крупный релиз Helios',
    sections: [
      {
        heading: 'Новое',
        items: [
          'Автоматическая проверка и установка обновлений прямо внутри лаунчера (из Helios-Releases).',
          'Умный разбор вылетов Minecraft простым русским языком с кнопками быстрого исправления.',
          'Обновление всех модов в 1 клик с автоматической точкой отката и автокопией миров.',
          'Вкладки «Миры и копии» и «Скриншоты» в карточке каждого инстанса, запуск прямо в мир (Quick Play) и копирование скринов в буфер обмена.',
          'Избранные серверы на главном экране с живым пингом, онлайном и быстрым входом.',
          'Умный подбор оперативной памяти под ваш ПК, пресеты модов при создании сборки и свой скин под каждый инстанс.',
          'Экспорт и импорт сборок в формате .mrpack одним файлом и расширенная статистика времени в игре.',
        ],
      },
      {
        heading: 'База лаунчера',
        items: [
          'Сворачиваемое боковое меню, каталог скинов с 3D-просмотром, тема «Новый год» с ANSI-ёлкой и гирляндой.',
          'Кастомная полоса прокрутки, обновлённый ползунок памяти и подсказки для локального профиля.',
        ],
      },
    ],
  },
];

export function openChangelogModal(ctx) {
  const releasesHtml = CHANGELOG.map(
    (rel) => `<article class="changelog-release">
      <div class="changelog-release-head">
        <span class="changelog-ver">Helios ${esc(rel.version)}</span>
        ${rel.tag ? `<span class="changelog-tag">${esc(rel.tag)}</span>` : ''}
      </div>
      <h3 class="changelog-title">${esc(rel.title)}</h3>
      ${rel.sections
        .map(
          (sec) => `<div class="changelog-section">
            <div class="changelog-section-head">${esc(sec.heading)}</div>
            <ul class="changelog-list">
              ${sec.items.map((item) => `<li>${esc(item)}</li>`).join('')}
            </ul>
          </div>`
        )
        .join('')}
    </article>`
  ).join('');

  const customRepo = ctx.data?.settings?.updateRepo || '';
  const activeRepo = customRepo || DEFAULT_UPDATE_REPO;
  let unlistenProgress = null;
  let updating = false;

  const modal = openModal({
    className: 'modal-changelog',
    labelledBy: 'changelog-title',
    onClose: () => {
      try {
        unlistenProgress?.();
      } catch {}
      unlistenProgress = null;
    },
    html: `<header class="modal-head">
        <div>
          <h2 id="changelog-title" class="modal-title changelog-modal-title">Что нового в Helios <span class="changelog-modal-ver">${esc(APP_DISPLAY_VERSION)}</span></h2>
          <p class="modal-sub">Список изменений и установка свежих версий прямо внутри Helios.</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body changelog-body">
        <div class="update-box" data-update-box hidden></div>
        ${releasesHtml}
        <details class="update-repo-details" style="margin-top:14px">
          <summary>${icon('sliders', 13)} Другой источник обновлений (сейчас: ${esc(activeRepo)})</summary>
          <div class="update-repo-row">
            <input class="input" id="upd-repo-input" placeholder="${esc(DEFAULT_UPDATE_REPO)}" value="${esc(customRepo)}" spellcheck="false" autocomplete="off">
            <button type="button" class="btn btn-ghost btn-sm" data-save-repo>${icon('check', 14)} Сохранить</button>
          </div>
          <p class="field-hint">Оставьте поле пустым, чтобы использовать официальный репозиторий релизов <code>${esc(DEFAULT_UPDATE_REPO)}</code>.</p>
        </details>
      </div>
      <footer class="modal-foot changelog-foot">
        <span class="changelog-status muted" data-update-status>Источник: ${esc(activeRepo)}</span>
        <div class="changelog-foot-actions">
          <button type="button" class="btn btn-ghost btn-sm" data-check-updates>${icon('refresh', 14)} Проверить обновления</button>
          <button type="button" class="btn btn-primary btn-sm" data-close>Готово</button>
        </div>
      </footer>`,
  });

  const el = modal.el;
  const box = el.querySelector('[data-update-box]');
  const statusEl = el.querySelector('[data-update-status]');
  const repoInput = el.querySelector('#upd-repo-input');
  const checkBtnEl = el.querySelector('[data-check-updates]');

  const renderResult = (res) => {
    box.hidden = false;
    if (res.hasUpdate) {
      const canInstallInApp = Boolean(res.assetUrl && res.assetName);
      box.className = 'update-box is-new';
      box.innerHTML = `${icon('sparkles', 17)}
        <div class="update-box-body">
          <strong>Доступна версия ${esc(res.latestVersion)}${res.releaseName ? ` · ${esc(res.releaseName)}` : ''}</strong>
          <p class="muted">Текущая: ${esc(res.currentVersion)}${res.publishedAt ? ` · ${esc(fmtDate(res.publishedAt))}` : ''}${res.assetSize ? ` · ${esc(fmtBytes(res.assetSize))}` : ''}</p>
          ${res.releaseNotes ? `<pre class="update-notes">${esc(res.releaseNotes)}</pre>` : ''}
          <div class="update-progress" data-upd-prog hidden>
            <div class="task-bar"><i data-upd-fill style="width:0%"></i></div>
            <span class="muted" data-upd-label>Подготовка…</span>
          </div>
          <div class="update-box-actions">
            ${canInstallInApp ? `<button type="button" class="btn btn-primary btn-sm" data-install-update>${icon('download', 14)} Скачать и установить</button>` : ''}
            ${res.htmlUrl ? `<button type="button" class="btn btn-ghost btn-sm" data-open-release="${esc(res.htmlUrl)}">${icon('external', 14)} Страница релиза</button>` : ''}
          </div>
        </div>`;
      statusEl.textContent = `Найдено обновление: ${res.latestVersion}`;
      return;
    }
    box.className = 'update-box is-ok';
    box.innerHTML = `${icon('check', 17)}<div><strong>У вас актуальная версия (${esc(res.currentVersion)}).</strong> Последний релиз в <code>${esc(res.repo)}</code>: ${esc(res.latestVersion || res.currentVersion)}.</div>`;
    statusEl.textContent = 'Обновлений нет';
  };

  const runCheck = async (btn, silentError = false) => {
    if (updating) return;
    const orig = btn.innerHTML;
    btn.disabled = true;
    btn.innerHTML = `${icon('refresh', 14, 'spin')} Проверяем…`;
    statusEl.textContent = 'Проверяем релизы…';
    try {
      const res = await ctx.api.invoke('check_updates');
      if (!el.isConnected) return;
      renderResult(res);
    } catch (error) {
      if (!el.isConnected) return;
      const msg = normalizeError(error);
      if (!silentError) {
        box.hidden = false;
        box.className = 'update-box is-error';
        box.innerHTML = `${icon('alert', 17)}<div><strong>Не удалось проверить обновления.</strong> ${esc(msg)}</div>`;
      } else {
        box.hidden = false;
        box.className = 'update-box is-info';
        box.innerHTML = `${icon('info', 17)}<div>${esc(msg)}</div>`;
      }
      statusEl.textContent = 'Релизов пока нет';
    } finally {
      if (btn.isConnected) {
        btn.disabled = false;
        btn.innerHTML = orig;
      }
    }
  };

  const startInAppUpdate = async (btn) => {
    if (updating) return;
    updating = true;
    btn.disabled = true;
    if (checkBtnEl) checkBtnEl.disabled = true;
    modal.setLocked?.(true);
    const taskId = `update-${Date.now()}`;
    const progWrap = el.querySelector('[data-upd-prog]');
    const fillEl = el.querySelector('[data-upd-fill]');
    const labelEl = el.querySelector('[data-upd-label]');
    if (progWrap) progWrap.hidden = false;
    btn.innerHTML = `${icon('refresh', 14, 'spin')} Скачиваем…`;
    statusEl.textContent = 'Загрузка обновления…';

    try {
      unlistenProgress = await ctx.api.listen('download-progress', (ev) => {
        if (!ev || ev.taskId !== taskId || !el.isConnected) return;
        const pct = Math.max(0, Math.min(100, Number(ev.percent) || 0));
        if (fillEl) fillEl.style.width = `${pct}%`;
        if (labelEl) {
          labelEl.textContent = ev.total > 0
            ? `${ev.label || 'Скачиваем…'} (${fmtBytes(ev.current || 0)} из ${fmtBytes(ev.total)})`
            : ev.label || 'Скачиваем…';
        }
      });
      await ctx.api.invoke('download_and_run_update', { taskId });
      ctx.toast('Запускаем установщик обновления… Helios закроется.', 'success', 5000);
      statusEl.textContent = 'Запускаем установщик…';
    } catch (error) {
      updating = false;
      modal.setLocked?.(false);
      if (checkBtnEl) checkBtnEl.disabled = false;
      btn.disabled = false;
      btn.innerHTML = `${icon('download', 14)} Повторить загрузку`;
      const msg = normalizeError(error);
      if (labelEl) labelEl.textContent = msg;
      statusEl.textContent = 'Ошибка загрузки';
      ctx.toast(msg, 'error', 7000);
    } finally {
      try {
        unlistenProgress?.();
      } catch {}
      unlistenProgress = null;
    }
  };

  el.addEventListener('click', async (event) => {
    const saveBtn = event.target.closest('[data-save-repo]');
    if (saveBtn) {
      saveBtn.disabled = true;
      try {
        const data = await ctx.api.invoke('save_update_repo', { repo: repoInput.value.trim() });
        ctx.applyBootstrap(data);
        const saved = data.settings.updateRepo;
        repoInput.value = saved;
        statusEl.textContent = `Источник: ${saved || DEFAULT_UPDATE_REPO}`;
        ctx.toast(saved ? 'Источник обновлений сохранён.' : 'Восстановлен официальный Helios-Releases.', 'success', 2600);
      } catch (error) {
        ctx.toast(normalizeError(error), 'error');
      } finally {
        saveBtn.disabled = false;
      }
      return;
    }
    const checkBtn = event.target.closest('[data-check-updates]');
    if (checkBtn) {
      await runCheck(checkBtn, false);
      return;
    }
    const installBtn = event.target.closest('[data-install-update]');
    if (installBtn) {
      await startInAppUpdate(installBtn);
      return;
    }
    const openBtn = event.target.closest('[data-open-release]');
    if (openBtn) {
      void ctx.openExternal(openBtn.dataset.openRelease);
    }
  });

  // Automatically check Helios-Releases when opening the version window.
  if (checkBtnEl) void runCheck(checkBtnEl, true);
}
