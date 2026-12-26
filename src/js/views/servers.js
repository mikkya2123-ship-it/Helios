import { icon } from '../icons.js';
import { openServerModal } from './servers-modal.js';
import { openCleanupModal } from './cleanup-modal.js';
import { srvSelectHtml, bindSrvSelects } from './srv-select.js';
import {
  esc,
  safeImgUrl,
  loaderLabel,
  fmtDate,
  plural,
  normalizeError,
  extractServerAddressFromText,
  toast,
} from '../ui.js';

const FILTERS = [
  { id: 'all', label: 'Все' },
  { id: 'companion', label: 'Aternos / обычные' },
  { id: 'exaroton', label: 'exaroton' },
  { id: 'pterodactyl', label: 'Pterodactyl' },
  { id: 'files', label: 'SFTP / Папка' },
  { id: 'local', label: 'Локальные' },
];

const QUICK_CMDS = [
  { cmd: 'list', label: 'list' },
  { cmd: 'save-all', label: 'save-all' },
  { cmd: 'whitelist on', label: 'whitelist on' },
  { cmd: 'whitelist off', label: 'whitelist off' },
  { cmd: 'say Привет!', label: 'say Привет!' },
];

function isAternosAddress(addr) {
  return /(?:^|\.)aternos\.me(?::\d+)?$/i.test(String(addr || '').trim());
}

function kindMeta(srv) {
  const kind = srv?.kind || 'companion';
  if (kind === 'companion') {
    if (isAternosAddress(srv?.address)) return { label: 'Aternos', cls: 'is-aternos', key: 'aternos' };
    return { label: 'Обычный', cls: '', key: 'companion' };
  }
  if (kind === 'exaroton') return { label: 'exaroton', cls: 'is-exaroton', key: 'exaroton' };
  if (kind === 'pterodactyl') return { label: 'Pterodactyl', cls: 'is-pterodactyl', key: 'pterodactyl' };
  if (kind === 'sftp') return { label: 'SFTP', cls: '', key: 'sftp' };
  if (kind === 'folder') return { label: 'Папка mods', cls: '', key: 'folder' };
  if (kind === 'local') return { label: 'Локальный', cls: 'is-local', key: 'local' };
  return { label: 'Обычный', cls: '', key: 'companion' };
}

function supportsRemoteApi(kind) {
  return kind === 'exaroton' || kind === 'pterodactyl' || kind === 'local';
}

function supportsUpload(kind) {
  return kind === 'exaroton' || kind === 'pterodactyl' || kind === 'sftp' || kind === 'folder' || kind === 'local';
}

function matchesFilter(srv, filterId) {
  const kind = srv.kind || 'companion';
  if (filterId === 'all') return true;
  if (filterId === 'files') return kind === 'sftp' || kind === 'folder';
  return kind === filterId;
}

function stateRu(stateStr) {
  const map = {
    online: 'В сети',
    running: 'Работает',
    starting: 'Запускается',
    stopping: 'Останавливается',
    restarting: 'Перезапуск',
    saving: 'Сохранение',
    loading: 'Загрузка',
    preparing: 'Подготовка',
    pending: 'Ожидание',
    transferring: 'Перенос',
    crashed: 'Сбой',
    offline: 'Выключен',
    unknown: 'Неизвестно',
  };
  return map[String(stateStr || '').toLowerCase()] || stateStr || 'Неизвестно';
}

function fmtUptime(secs) {
  const n = Math.max(0, Math.floor(Number(secs) || 0));
  if (!n) return '-';
  const h = Math.floor(n / 3600);
  const m = Math.floor((n % 3600) / 60);
  const s = n % 60;
  if (h > 0) return `${h} ч ${m} мин`;
  if (m > 0) return `${m} мин`;
  return `${s} с`;
}

function modrinthUrlFor(entry) {
  if (entry?.projectId && /^[A-Za-z0-9]{6,12}$/.test(entry.projectId)) {
    return `https://modrinth.com/mod/${encodeURIComponent(entry.projectId)}`;
  }
  const q = entry?.slug || entry?.title || entry?.filename || '';
  if (!q) return 'https://modrinth.com/mods';
  return `https://modrinth.com/mods?q=${encodeURIComponent(q)}`;
}

function modInstallQuery(entry) {
  return entry?.projectId || entry?.slug || entry?.modId || entry?.title || entry?.filename || '';
}

function copyText(text, successMsg) {
  if (!navigator.clipboard?.writeText) {
    toast('Буфер обмена недоступен.', 'info');
    return;
  }
  navigator.clipboard.writeText(String(text || '')).then(
    () => toast(successMsg || 'Скопировано.', 'success', 2600),
    () => toast('Не удалось скопировать.', 'error')
  );
}

export function createServersView(ctx) {
  let rootEl = null;
  let activeFilter = 'all';
  const remoteStatuses = new Map();
  const syncCache = new Map();
  const syncInstPick = new Map();
  const localInfoCache = new Map();
  const kickCache = new Map();
  const kickFixOk = new Map();
  const kickCleanupHint = new Map();
  const preflightCache = new Map();
  const remoteLogs = new Map();
  const busy = new Set();
  const activeInstallTasks = new Map();
  const autoLoadedServers = new Set();
  let pollTimer = null;

  function allServers() {
    return ctx.data?.settings?.servers || [];
  }

  function filteredServers() {
    return allServers().filter((s) => matchesFilter(s, activeFilter));
  }

  function selectedServer() {
    const list = filteredServers();
    const selId = ctx.state.selectedServerId;
    const found = list.find((s) => s.id === selId);
    if (found) return found;
    if (list.length) {
      ctx.state.selectedServerId = list[0].id;
      return list[0];
    }
    const all = allServers();
    if (all.length && !all.some((s) => s.id === selId)) {
      ctx.state.selectedServerId = all[0].id;
    }
    return null;
  }

  function linkedInstance(srv) {
    const instances = ctx.data?.instances || [];
    if (!instances.length) return null;
    const picked = syncInstPick.get(srv.id) || srv.instanceId || ctx.activeInstance?.id;
    return instances.find((i) => i.id === picked) || instances[0];
  }

  function currentTab(srv) {
    const allowed = ['overview', 'sync', 'settings'];
    if (supportsRemoteApi(srv.kind || 'companion')) allowed.splice(2, 0, 'console');
    const t = ctx.state.serverTab || 'overview';
    return allowed.includes(t) ? t : 'overview';
  }

  function dotInfo(srv) {
    const st = remoteStatuses.get(srv.id)?.data;
    if (st && supportsRemoteApi(srv.kind || 'companion')) {
      if (st.online || st.state === 'running' || st.state === 'online') return { cls: 'is-online', text: stateRu(st.state) };
      if (['starting', 'restarting', 'loading', 'preparing', 'saving', 'stopping'].includes(st.state)) {
        return { cls: 'is-starting', text: stateRu(st.state) };
      }
      return { cls: 'is-offline', text: stateRu(st.state) };
    }
    const ping = ctx.state.serverPings.get(srv.address);
    if (!ping) return { cls: '', text: 'не проверен' };
    if (ping.online) return { cls: 'is-online', text: `${ping.playersOnline}/${ping.playersMax}${ping.latencyMs != null ? ` · ${ping.latencyMs} мс` : ''}` };
    const errLower = String(ping.error || '').toLowerCase();
    if (errLower.includes('запуска') || errLower.includes('останавлива')) {
      return { cls: 'is-starting', text: ping.error };
    }
    return { cls: 'is-offline', text: ping.error || 'выключен' };
  }

  function patchPanelOnly() {
    if (!rootEl?.isConnected || ctx.state.route !== 'servers') return;
    const panel = rootEl.querySelector('[data-srv-detail]');
    const listEl = rootEl.querySelector('[data-srv-list]');
    const srv = selectedServer();
    if (listEl) listEl.innerHTML = renderServerList(filteredServers(), srv?.id);
    if (panel) {
      if (srv) panel.innerHTML = renderDetail(srv);
      ctx.addIconGuards?.(rootEl);
    }
    const consoleBox = rootEl.querySelector('[data-srv-console]');
    if (consoleBox) consoleBox.scrollTop = consoleBox.scrollHeight;
  }

  function rerenderFull() {
    if (!rootEl?.isConnected || ctx.state.route !== 'servers') return;
    rootEl.innerHTML = render();
    ctx.addIconGuards?.(rootEl);
    const consoleBox = rootEl.querySelector('[data-srv-console]');
    if (consoleBox) consoleBox.scrollTop = consoleBox.scrollHeight;
  }

  function renderServerList(list, selectedId) {
    return list
      .map((srv) => {
        const km = kindMeta(srv);
        const ping = ctx.state.serverPings.get(srv.address);
        const fav = ping?.favicon && safeImgUrl(ping.favicon);
        const dot = dotInfo(srv);
        return `<button type="button" class="srv-item${srv.id === selectedId ? ' is-selected' : ''}" data-select-srv="${esc(srv.id)}">
          <span class="srv-item-fav">${fav ? `<img src="${esc(fav)}" alt="">` : icon('server', 18)}</span>
          <span class="srv-item-body">
            <span class="srv-item-top">
              <strong>${esc(srv.name)}</strong>
              <span class="srv-dot ${dot.cls}" aria-hidden="true"></span>
            </span>
            <span class="srv-item-addr">${esc(srv.address)}</span>
            <span class="srv-item-meta">
              <span class="srv-kind-tag ${km.cls}">${esc(km.label)}</span>
              <span>${esc(dot.text)}</span>
            </span>
          </span>
        </button>`;
      })
      .join('');
  }

  function renderEmptyState(hasAnyServers) {
    if (hasAnyServers) {
      return `<div class="srv-empty-hub">
        ${icon('server', 28)}
        <h2>В этом фильтре пока пусто</h2>
        <p>Добавьте сервер нужного типа или переключитесь на вкладку «Все».</p>
        <div class="srv-empty-actions">
          <button type="button" class="btn btn-ghost" data-filter="all">Показать все</button>
          <button type="button" class="btn btn-primary" data-add-srv>${icon('plus', 15)} Добавить сервер</button>
        </div>
      </div>`;
    }
    return `<div class="srv-empty-hub">
      ${icon('server', 32)}
      <h2>Добавьте свой первый сервер</h2>
      <p>Для Aternos доступны пинг, быстрый вход, разбор киков и умная сверка модов через <code>.mrpack</code> / JSON (без Sodium и Iris). Для exaroton, Pterodactyl, SFTP и локальных серверов работает прямое управление и загрузка модов.</p>
      <div class="srv-empty-actions">
        <button type="button" class="btn btn-primary btn-lg" data-add-srv>${icon('plus', 16)} Добавить сервер</button>
        <button type="button" class="btn btn-ghost btn-lg" data-add-local>${icon('drive', 15)} Локальный сервер</button>
      </div>
    </div>`;
  }

  function renderOverview(srv, inst) {
    const kind = srv.kind || 'companion';
    const km = kindMeta(srv);
    const ping = ctx.state.serverPings.get(srv.address);
    const stEntry = remoteStatuses.get(srv.id);
    const st = stEntry?.data;
    const lInfo = localInfoCache.get(srv.id)?.data;
    const isOnline = supportsRemoteApi(kind) && st ? Boolean(st.online || st.state === 'running') : Boolean(ping?.online);
    const pingErrLower = String(ping?.error || '').toLowerCase();
    const pingTransition = !ping?.online && (pingErrLower.includes('запуска') || pingErrLower.includes('останавлива'));
    const statusText = stEntry?.loading
      ? 'Проверяем…'
      : supportsRemoteApi(kind) && st
        ? stateRu(st.state)
        : ping
          ? ping.online
            ? 'Онлайн'
            : ping.error || 'Офлайн'
          : 'Не проверен';
    const statusCls = stEntry?.loading ? '' : isOnline ? 'is-ok' : st?.state === 'crashed' ? 'is-bad' : st?.state === 'starting' || st?.state === 'restarting' || pingTransition ? 'is-warn' : '';

    const playersVal = st && supportsRemoteApi(kind) && (st.playersMax > 0 || st.online)
      ? `${st.playersOnline}/${st.playersMax || '—'}`
      : ping?.online
        ? `${ping.playersOnline}/${ping.playersMax}`
        : '—';

    const thirdLabel = supportsRemoteApi(kind) && st?.software ? 'Ядро / версия' : 'Задержка';
    const thirdVal = supportsRemoteApi(kind) && st?.software
      ? `${st.software} ${st.version || ''}`.trim()
      : ping?.online && ping?.latencyMs != null
        ? `${ping.latencyMs} мс`
        : ping?.online && ping?.versionName
          ? ping.versionName
          : '—';

    const fourthLabel = st?.cpuPercent != null
      ? 'CPU / RAM'
      : st?.uptimeSecs
        ? 'Аптайм'
        : inst
          ? 'Сборка'
          : 'Режим';
    const fourthVal = st?.cpuPercent != null
      ? `${Math.round(st.cpuPercent)}%`
      : st?.uptimeSecs
        ? fmtUptime(st.uptimeSecs)
        : inst
          ? `${loaderLabel(inst.loader)} ${inst.versionId}`
          : km.label;
    const fourthSub = st?.cpuPercent != null
      ? `${st.memoryMb ?? 0}${st.memoryLimitMb ? ` / ${st.memoryLimitMb}` : ''} МБ`
      : '';

    const powerBusy = busy.has(`power:${srv.id}`);
    const powerHtml = supportsRemoteApi(kind)
      ? `<div class="srv-power-row">
          <button type="button" class="btn btn-primary btn-sm" data-power="start" ${powerBusy || (kind === 'local' && (!lInfo?.jarReady || !lInfo?.eulaAccepted)) ? 'disabled' : ''}>${powerBusy ? icon('refresh', 13, 'spin') : icon('play', 13)} Запустить</button>
          <button type="button" class="btn btn-ghost btn-sm" data-power="stop" ${powerBusy ? 'disabled' : ''}>${icon('stop', 12)} Стоп</button>
          <button type="button" class="btn btn-ghost btn-sm" data-power="restart" ${powerBusy ? 'disabled' : ''}>${icon('refresh', 13)} Перезапуск</button>
          ${kind === 'pterodactyl' || kind === 'local' ? `<button type="button" class="btn btn-quiet btn-sm" data-power="kill" ${powerBusy ? 'disabled' : ''} title="Принудительно завершить процесс">Завершить</button>` : ''}
          <button type="button" class="btn btn-quiet btn-sm" data-refresh-srv>${icon('refresh', 13)} Обновить статус</button>
        </div>`
      : `<div class="srv-power-row">
          <button type="button" class="btn btn-ghost btn-sm" data-refresh-srv>${icon('refresh', 13)} Обновить пинг</button>
          <button type="button" class="btn btn-ghost btn-sm" data-tab="sync">${icon('layers', 13)} Сверить моды</button>
          <button type="button" class="btn btn-quiet btn-sm" data-copy-addr>${icon('copy', 13)} Скопировать адрес</button>
        </div>`;

    const localSetupNotice = kind === 'local' && lInfo && (!lInfo.jarReady || !lInfo.eulaAccepted)
      ? `<div class="notice notice-warn" style="margin-bottom:14px">
          ${icon('alert', 17)}
          <div class="notice-body">
            <div><strong>Локальный сервер ещё не готов.</strong> ${!lInfo.jarReady ? 'Нужно скачать ядро server.jar' : 'Нужно принять Minecraft EULA'} во вкладке «Настройки».</div>
            <div class="notice-actions">
              <button type="button" class="btn btn-primary btn-sm" data-tab="settings">${icon('settings', 13)} Открыть подготовку</button>
            </div>
          </div>
        </div>`
      : '';

    const offlineNotice = kind !== 'local' && ctx.data?.account?.offline
      ? `<div class="notice notice-offline" style="margin-bottom:14px">
          ${icon('info', 16)}
          <div class="notice-body">
            <div><strong>Локальный профиль:</strong> для обычных серверов с <code>online-mode=true</code> нужен вход через Microsoft.</div>
            <div class="notice-actions">
              <button type="button" class="btn btn-ghost btn-sm" data-open-ms-auth>${icon('shield', 13)} Войти через Microsoft</button>
            </div>
          </div>
        </div>`
      : '';

    const errNotice = stEntry?.error
      ? `<div class="notice notice-error" style="margin-bottom:14px">${icon('alert', 16)}<div>${esc(stEntry.error)}</div></div>`
      : '';

    const motdText = st?.motd || ping?.motd || '';
    const diskLine = st?.diskMb != null ? `<p style="margin-top:6px">Диск: <strong>${st.diskMb} МБ</strong>${st.playerNames?.length ? ` · Игроки: ${esc(st.playerNames.join(', '))}` : ''}</p>` : '';

    const companionBox = kind === 'companion'
      ? `<div class="srv-card-box">
          <h3>${isAternosAddress(srv.address) ? 'Работа с Aternos' : 'Режим компаньона'}</h3>
          <p>${isAternosAddress(srv.address)
            ? 'У Aternos нет официального API, а правила запрещают ботов и обход защиты. Управлять модами удобно прямо отсюда: экспортируйте архив без клиентских модов (Sodium, Iris, Mod Menu) или импортируйте .mrpack / JSON для сверки и докачки недостающего.'
            : 'Поддерживаются пинг, быстрый вход, разбор ошибок подключения и двусторонняя сверка модов через манифест (.mrpack или JSON).'}</p>
          <div class="srv-quick-links">
            ${isAternosAddress(srv.address) ? `<button type="button" class="btn btn-ghost btn-sm" data-ext="https://aternos.org/server/">${icon('external', 13)} Панель Aternos</button><button type="button" class="btn btn-ghost btn-sm" data-ext="https://aternos.org/addons/">${icon('external', 13)} Моды Aternos</button>` : ''}
            <button type="button" class="btn btn-quiet btn-sm" data-tab="sync">${icon('layers', 13)} Моды и экспорт</button>
          </div>
        </div>`
      : `<div class="srv-card-box">
          <h3>Сводка подключения</h3>
          <p>${motdText ? `MOTD: ${esc(motdText)}` : 'Сервер готов к проверке статуса и синхронизации модов.'}</p>
          ${diskLine}
          ${srv.notes ? `<p style="margin-top:6px">Заметка: ${esc(srv.notes)}</p>` : ''}
          <div class="srv-quick-links">
            <button type="button" class="btn btn-ghost btn-sm" data-tab="sync">${icon('layers', 13)} Сверка и загрузка модов</button>
            ${supportsRemoteApi(kind) ? `<button type="button" class="btn btn-quiet btn-sm" data-tab="console">${icon('log', 13)} Открыть консоль</button>` : ''}
          </div>
        </div>`;

    const kickKey = `${srv.id}:${inst?.id || ''}`;
    const kick = kickCache.get(kickKey);
    const kickFixedCount = kickFixOk.get(kickKey) || 0;
    const cleanupHintCount = kickCleanupHint.get(kickKey) || 0;
    const kickBusy = busy.has(`kick:${srv.id}`);
    const kickInstallBusy = busy.has(`install:${srv.id}`);
    const installTaskId = activeInstallTasks.get(srv.id);
    const kickProgressHtml = kickInstallBusy && installTaskId
      ? `<div class="task-panel" data-progress-for="${esc(installTaskId)}" style="margin-top:10px">
          <div class="task-head"><span class="task-stage" data-p-stage>Мод</span><span class="task-percent" data-p-percent>…</span></div>
          <p class="task-label" data-p-label>Скачиваем недостающие моды…</p>
          <div class="task-bar indeterminate" data-p-bar><i data-p-fill style="width:0%"></i></div>
          <div class="task-foot"><span data-p-foot>Проверка и загрузка с Modrinth</span><span>SHA-1</span></div>
          <p class="task-error" data-p-error hidden></p>
        </div>`
      : '';
    const kickActionParts = [];
    if (kick?.kind === 'dyn_ip' && kick.suggestedAddress) {
      kickActionParts.push(`<button type="button" class="btn btn-primary btn-sm" data-kick-join-addr="${esc(kick.suggestedAddress)}" ${!inst ? 'disabled' : ''}>${icon('play', 13)} Войти через ${esc(kick.suggestedAddress)}</button>`);
      kickActionParts.push(`<button type="button" class="btn btn-ghost btn-sm" data-kick-save-addr="${esc(kick.suggestedAddress)}">${icon('check', 13)} Запомнить адрес</button>`);
    }
    if (kick?.kind === 'auth') {
      kickActionParts.push(`<button type="button" class="btn btn-primary btn-sm" data-open-ms-auth>${icon('shield', 13)} Войти через Microsoft</button>`);
    }
    const exactVersionFixes = kick?.kind === 'mod_version_mismatch'
      ? (kick.versionFixes || []).filter((vf) => vf.targetVersion)
      : [];
    if (exactVersionFixes.length && !kickFixedCount) {
      kickActionParts.push(`<button type="button" class="btn btn-primary btn-sm" data-kick-fix-versions ${kickInstallBusy ? 'disabled' : ''}>${kickInstallBusy ? icon('refresh', 13, 'spin') : icon('zap', 13)} ${kickInstallBusy ? 'Подбираем версии…' : `Исправить версии (${exactVersionFixes.length})`}</button>`);
      if (exactVersionFixes.length === 1 && /^\d+(\.\d+){0,2}$/.test(exactVersionFixes[0].targetVersion) && exactVersionFixes[0].targetVersion.length <= 5) {
        kickActionParts.push(`<button type="button" class="btn btn-ghost btn-sm" data-kick-search-mod="${esc(exactVersionFixes[0].slug)}">${icon('search', 13)} Выбрать версию</button>`);
      }
    }
    if (kick?.missingSlugs?.length && !kickFixedCount) {
      kickActionParts.push(`<button type="button" class="btn btn-primary btn-sm" data-kick-install ${kickInstallBusy ? 'disabled' : ''}>${kickInstallBusy ? icon('refresh', 13, 'spin') : icon('zap', 13)} ${kickInstallBusy ? 'Исправляем…' : `Исправить автоматически (${kick.missingSlugs.length})`}</button>`);
    }
    if (kickFixedCount > 0) {
      kickActionParts.push(`<button type="button" class="btn btn-primary btn-sm" data-join-srv ${!inst ? 'disabled' : ''}>${icon('play', 13)} Войти на сервер</button>`);
    }
    const aternosPasteHtml = kick?.kind === 'aternos_redirect_hint'
      ? `<form class="aternos-paste-row" data-aternos-paste-form>
          <input class="input" data-aternos-paste-input maxlength="800" placeholder="spookfish.aternos.host:27552" autocomplete="off" spellcheck="false">
          <button type="submit" class="btn btn-primary btn-sm" ${!inst ? 'disabled' : ''}>${icon('play', 13)} Подключить</button>
        </form>`
      : '';
    const cleanupHintHtml = cleanupHintCount > 0
      ? `<button type="button" class="btn btn-ghost btn-sm" data-open-cleanup>${icon('sparkles', 13)} Убрать лишние (${cleanupHintCount})</button>`
      : '';
    const kickBox = `<div class="srv-card-box">
      <h3>Разбор ошибки входа</h3>
      ${kick
        ? `<p><strong>${esc(kick.title)}</strong> — ${esc(kick.summary)}</p>
           ${kick.detail ? `<p style="margin-top:6px">${esc(kick.detail)}</p>` : ''}
           ${kickFixedCount > 0 ? `<p style="margin-top:6px;color:var(--ok)"><strong>Готово:</strong> установлено модов — ${kickFixedCount}. Можно снова заходить на сервер.</p>` : ''}
           ${aternosPasteHtml}
           ${kickProgressHtml}
           ${kickActionParts.length ? `<div class="srv-quick-links">${kickActionParts.join('')}</div>` : ''}`
        : `<p>Если сервер не пускает из-за нехватки модов, динамического адреса Aternos или ошибки входа, Helios сам разберёт лог и предложит решение в один клик.</p>`}
      <div class="srv-quick-links">
        <button type="button" class="btn btn-ghost btn-sm" data-analyze-kick ${!inst || kickBusy ? 'disabled' : ''}>${kickBusy ? icon('refresh', 13, 'spin') : icon('zap', 13)} ${kick ? 'Проверить снова' : 'Проверить последний лог'}</button>
        ${cleanupHintHtml}
      </div>
    </div>`;

    const pfKey = `${srv.id}:${inst?.id || ''}`;
    const pfEntry = preflightCache.get(pfKey);
    const pf = pfEntry?.data;
    const pfBusy = Boolean(pfEntry?.loading) || busy.has(`pf-fix:${srv.id}`);
    const pfFixBusy = busy.has(`pf-fix:${srv.id}`);
    const pfTaskId = activeInstallTasks.get(`pf:${srv.id}`);
    let preflightHtml = '';
    if (inst) {
      if (pfEntry?.loading && !pf) {
        preflightHtml = `<div class="srv-preflight is-loading">
          <div class="srv-pf-head">${icon('refresh', 15, 'spin')}<div><strong>Проверяем совместимость до запуска…</strong><span>Сравниваем версию Minecraft, моды и их версии с сервером.</span></div></div>
        </div>`;
      } else if (pf) {
        const missing = pf.missingMods || [];
        const mism = pf.versionMismatches || [];
        const allIssues = [...missing.map((m) => ({ ...m, kind: 'missing' })), ...mism.map((m) => ({ ...m, kind: 'mismatch' }))];
        const cls = pf.status === 'ready' ? 'is-ready' : pf.status === 'issues' ? 'is-issues' : pf.status === 'mc_mismatch' ? 'is-bad' : 'is-neutral';
        const ic = pf.status === 'ready' ? 'check' : pf.status === 'issues' || pf.status === 'mc_mismatch' ? 'alert' : 'info';
        const srcTag = pf.source === 'forge_ping'
          ? 'из пинга Forge'
          : pf.source === 'remote_mods'
            ? 'из папки mods сервера'
            : pf.source === 'manifest'
              ? 'из .mrpack / JSON'
              : '';
        const listHtml = allIssues.length
          ? `<div class="srv-pf-list">${allIssues.slice(0, 8).map((it) => `<div class="srv-pf-row">
              <span class="srv-pf-dot ${it.required ? 'is-req' : ''}" aria-hidden="true"></span>
              <strong>${esc(it.title || it.slug)}</strong>
              <span>${it.kind === 'missing'
                ? (it.targetVersion ? `нет на ПК → поставить ${esc(it.targetVersion)}` : 'нет на ПК')
                : `у вас ${esc(it.clientVersion || '?')} → сервер ${esc(it.targetVersion || '?')}`}</span>
            </div>`).join('')}${allIssues.length > 8 ? `<div class="srv-pf-more">…и ещё ${allIssues.length - 8}</div>` : ''}</div>`
          : '';
        const pfProgressHtml = pfFixBusy && pfTaskId
          ? `<div class="task-panel" data-progress-for="${esc(pfTaskId)}" style="margin-top:10px">
              <div class="task-head"><span class="task-stage" data-p-stage>Мод</span><span class="task-percent" data-p-percent>…</span></div>
              <p class="task-label" data-p-label>Подбираем и ставим нужные версии…</p>
              <div class="task-bar indeterminate" data-p-bar><i data-p-fill style="width:0%"></i></div>
              <div class="task-foot"><span data-p-foot>Modrinth</span><span>SHA-1</span></div>
              <p class="task-error" data-p-error hidden></p>
            </div>`
          : '';
        preflightHtml = `<div class="srv-preflight ${cls}">
          <div class="srv-pf-head">
            ${icon(ic, 16)}
            <div class="srv-pf-copy">
              <strong>${esc(pf.headline)}${srcTag ? ` <small>${esc(srcTag)}</small>` : ''}</strong>
              <span>${esc(pf.detail)}</span>
            </div>
            <div class="srv-pf-actions">
              ${pf.status === 'issues' && allIssues.length ? `<button type="button" class="btn btn-primary btn-sm" data-preflight-fix-all ${pfFixBusy ? 'disabled' : ''}>${pfFixBusy ? icon('refresh', 13, 'spin') : icon('zap', 13)} ${pfFixBusy ? 'Исправляем…' : `Исправить автоматически (${allIssues.length})`}</button>` : ''}
              <button type="button" class="btn btn-ghost btn-sm" data-preflight-run ${pfBusy ? 'disabled' : ''}>${pfEntry?.loading ? icon('refresh', 13, 'spin') : icon('refresh', 13)} ${pf.status === 'ready' ? 'Перепроверить' : 'Проверить'}</button>
            </div>
          </div>
          ${listHtml}
          ${pfProgressHtml}
        </div>`;
      }
    }

    return `${localSetupNotice}${offlineNotice}${errNotice}
      <div class="srv-metrics">
        <div class="srv-metric ${statusCls}"><span>Статус</span><strong>${esc(statusText)}</strong></div>
        <div class="srv-metric"><span>Игроки</span><strong>${esc(playersVal)}</strong></div>
        <div class="srv-metric"><span>${esc(thirdLabel)}</span><strong>${esc(thirdVal)}</strong></div>
        <div class="srv-metric"><span>${esc(fourthLabel)}</span><strong>${esc(fourthVal)}</strong>${fourthSub ? `<small>${esc(fourthSub)}</small>` : ''}</div>
      </div>
      ${powerHtml}
      ${preflightHtml}
      <div class="srv-info-grid">
        ${companionBox}
        ${kickBox}
      </div>
      ${kind === 'companion' && (motdText || srv.notes) ? `<div class="srv-card-box" style="margin-top:12px"><h3>Детали сервера</h3><p>${motdText ? `MOTD: ${esc(motdText)}` : ''}${motdText && srv.notes ? '<br>' : ''}${srv.notes ? `Заметка: ${esc(srv.notes)}` : ''}</p></div>` : ''}`;
  }

  function renderSync(srv, inst) {
    const instances = ctx.data?.instances || [];
    const kind = srv.kind || 'companion';
    const uploadable = supportsUpload(kind);
    const cacheKey = `${srv.id}:${inst?.id || ''}`;
    const entry = syncCache.get(cacheKey);
    const data = entry?.data;
    const diff = data?.diff;
    const manifest = data?.manifest;
    const isPaperLocal = kind === 'local' && srv.localSoftware === 'paper';
    const syncBusy = Boolean(entry?.loading);
    const uploadBusy = busy.has(`upload:${srv.id}`);
    const installBusy = busy.has(`install:${srv.id}`);
    const importBusy = busy.has(`import:${srv.id}`);
    const exportJsonBusy = busy.has(`export-json:${srv.id}`);
    const exportZipBusy = busy.has(`export-zip:${srv.id}`);
    const installTaskId = activeInstallTasks.get(srv.id);

    const toolbar = `<div class="srv-toolbar">
      <div class="srv-toolbar-group">
        ${srvSelectHtml({
          dataAttr: 'data-sync-inst',
          ariaLabel: 'Сборка для сравнения',
          compact: true,
          disabled: !instances.length,
          value: inst?.id || '',
          options: instances.map((i) => ({ value: i.id, label: `${i.name} · ${loaderLabel(i.loader)} ${i.versionId}` })),
        })}
        <button type="button" class="btn btn-primary btn-sm" data-run-sync ${!inst || syncBusy ? 'disabled' : ''}>${syncBusy ? icon('refresh', 13, 'spin') : icon('refresh', 13)} ${kind === 'companion' ? 'Обновить сверку' : 'Сверить с сервером'}</button>
      </div>
      <div class="srv-toolbar-group">
        <button type="button" class="btn btn-ghost btn-sm" data-import-manifest ${importBusy ? 'disabled' : ''}>${importBusy ? icon('refresh', 13, 'spin') : icon('download', 13)} Импорт .mrpack / JSON</button>
        <button type="button" class="btn btn-quiet btn-sm" data-export-json ${!inst || exportJsonBusy ? 'disabled' : ''}>${exportJsonBusy ? icon('refresh', 13, 'spin') : icon('upload', 13)} Экспорт JSON</button>
        <button type="button" class="btn btn-quiet btn-sm" data-export-zip ${!inst || exportZipBusy ? 'disabled' : ''}>${exportZipBusy ? icon('refresh', 13, 'spin') : icon('archive', 13)} Архив (.zip)</button>
      </div>
    </div>`;

    const paperNotice = isPaperLocal
      ? `<div class="notice" style="margin-bottom:12px">${icon('info', 16)}<div>У локального сервера <strong>Paper</strong> папка контента — <code>${esc(srv.remoteDir || 'plugins')}</code> (плагины). Обычные клиентские моды из папки <code>mods/</code> туда ставить не нужно.</div></div>`
      : '';

    const progressHtml = installTaskId
      ? `<div class="task-panel" data-progress-for="${esc(installTaskId)}" style="margin-bottom:14px">
          <div class="task-head"><span class="task-stage" data-p-stage>Мод</span><span class="task-percent" data-p-percent>…</span></div>
          <p class="task-label" data-p-label>Скачиваем недостающие моды на ПК…</p>
          <div class="task-bar indeterminate" data-p-bar><i data-p-fill style="width:0%"></i></div>
          <div class="task-foot"><span data-p-foot>Проверка и загрузка с Modrinth</span><span>SHA-1</span></div>
          <p class="task-error" data-p-error hidden></p>
        </div>`
      : '';

    if (!inst) {
      return `${toolbar}<div class="empty-block">${icon('layers', 18)}<span>Сначала создайте инстанс в разделе «Инстансы», чтобы сверять моды.</span></div>`;
    }

    const errBlock = data?.error
      ? `<div class="notice notice-error" style="margin-bottom:14px">${icon('alert', 16)}<div>${esc(data.error)}</div></div>`
      : entry?.error
        ? `<div class="notice notice-error" style="margin-bottom:14px">${icon('alert', 16)}<div>${esc(entry.error)}</div></div>`
        : '';

    if (syncBusy && !diff) {
      return `${toolbar}${paperNotice}${progressHtml}<div class="empty-block">${icon('refresh', 17, 'spin')}<span>Сравниваем моды сборки «${esc(inst.name)}» с сервером…</span></div>`;
    }

    if (!diff) {
      return `${toolbar}${paperNotice}${errBlock}${progressHtml}
        <div class="srv-card-box">
          <h3>${kind === 'companion' ? 'Импортируйте список модов сервера' : 'Сверка ещё не запускалась'}</h3>
          <p>${kind === 'companion'
            ? 'Нажмите «Импорт .mrpack / JSON» и выберите файл сборки или <code>helios-server.json</code>, чтобы увидеть, чего не хватает на вашем ПК и на сервере. Клиентские моды вроде Sodium, Iris и Mod Menu отфильтруются автоматически.'
            : 'Нажмите «Сверить с сервером» — Helios прочитает список <code>.jar</code> на сервере, отсеет клиентские моды и покажет, что скачать на ПК или загрузить на сервер.'}</p>
          ${kind === 'companion' ? `<div class="srv-quick-links">
            <button type="button" class="btn btn-primary btn-sm" data-import-manifest>${icon('download', 13)} Импорт .mrpack / JSON</button>
            <button type="button" class="btn btn-ghost btn-sm" data-export-zip>${icon('archive', 13)} Выгрузить серверные моды (.zip)</button>
          </div>` : ''}
        </div>`;
    }

    const missingClient = diff.missingOnClient || [];
    const missingServer = diff.missingOnServer || [];
    const mismatches = diff.versionMismatches || [];
    const skipped = diff.clientOnlySkipped || [];
    const serverMods = manifest?.mods || [];

    const summary = `<div class="srv-metrics">
      <div class="srv-metric is-ok"><span>Совпадают</span><strong>${diff.matchedCount || 0}</strong></div>
      <div class="srv-metric ${missingClient.length ? 'is-bad' : ''}"><span>Нужно на ПК</span><strong>${missingClient.length}</strong></div>
      <div class="srv-metric ${missingServer.length ? 'is-warn' : ''}"><span>Нужно на сервер</span><strong>${missingServer.length}</strong></div>
      <div class="srv-metric"><span>Пропущено (клиент)</span><strong>${skipped.length}</strong></div>
    </div>`;

    const manifestMeta = manifest
      ? `<p class="field-hint" style="margin:-6px 0 12px">Источник списка сервера: <strong>${esc(manifest.source || 'manifest')}</strong> · ${manifest.mcVersion ? `${esc(manifest.mcVersion)} · ` : ''}обновлён ${esc(fmtDate(manifest.createdAt, { time: true }))} · на ПК ${data.clientCount}, на сервере ${data.serverCount}</p>`
      : '';

    const clientGroup = missingClient.length
      ? `<section class="sync-group">
          <div class="sync-group-head">
            <h3>${icon('download', 15)} Не хватает на вашем ПК (${missingClient.length})</h3>
            <button type="button" class="btn btn-primary btn-sm" data-install-client-all ${installBusy ? 'disabled' : ''}>${installBusy ? icon('refresh', 13, 'spin') : icon('download', 13)} Скачать недостающие на ПК (${missingClient.length})</button>
          </div>
          <div class="sync-list">
            ${missingClient.map((m, idx) => `<div class="sync-row is-client-missing">
              <div class="sync-row-body">
                <strong>${esc(m.title || m.slug || m.filename)}</strong>
                <span>${esc(m.filename)}${m.version ? ` · v${esc(m.version)}` : ''}</span>
              </div>
              <div class="sync-row-actions">
                <button type="button" class="btn btn-ghost btn-sm" data-install-client-one="${idx}" ${installBusy ? 'disabled' : ''}>${icon('download', 12)} Скачать</button>
                <button type="button" class="icon-btn" data-ext="${esc(modrinthUrlFor(m))}" title="Открыть на Modrinth">${icon('external', 13)}</button>
              </div>
            </div>`).join('')}
          </div>
        </section>`
      : '';

    const serverGroup = missingServer.length
      ? `<section class="sync-group">
          <div class="sync-group-head">
            <h3>${icon('upload', 15)} Есть на ПК, нет на сервере (${missingServer.length})</h3>
            <div class="srv-toolbar-group">
              ${uploadable
                ? `<button type="button" class="btn btn-primary btn-sm" data-upload-server-all ${uploadBusy ? 'disabled' : ''}>${uploadBusy ? icon('refresh', 13, 'spin') : icon('upload', 13)} Установить на сервер (${missingServer.length})</button>`
                : `<button type="button" class="btn btn-ghost btn-sm" data-copy-missing-server>${icon('copy', 13)} Скопировать список</button>
                   <button type="button" class="btn btn-primary btn-sm" data-export-zip ${exportZipBusy ? 'disabled' : ''}>${icon('archive', 13)} Архив (.zip)</button>`}
            </div>
          </div>
          <div class="sync-list">
            ${missingServer.map((m, idx) => `<div class="sync-row is-server-missing">
              <div class="sync-row-body">
                <strong>${esc(m.title || m.slug || m.filename)}</strong>
                <span>${esc(m.filename)}${m.version ? ` · v${esc(m.version)}` : ''}</span>
              </div>
              <div class="sync-row-actions">
                ${uploadable
                  ? `<button type="button" class="btn btn-ghost btn-sm" data-upload-server-one="${idx}" ${uploadBusy ? 'disabled' : ''}>${icon('upload', 12)} Загрузить</button>`
                  : `<button type="button" class="btn btn-quiet btn-sm" data-ext="${esc(modrinthUrlFor(m))}">${icon('external', 12)} Modrinth</button>`}
              </div>
            </div>`).join('')}
          </div>
        </section>`
      : '';

    const mismatchGroup = mismatches.length
      ? `<section class="sync-group">
          <div class="sync-group-head">
            <h3>${icon('alert', 15)} Отличаются версии (${mismatches.length})</h3>
          </div>
          <div class="sync-list">
            ${mismatches.map((mm, idx) => `<div class="sync-row is-mismatch">
              <div class="sync-row-body">
                <strong>${esc(mm.title || mm.key)}</strong>
                <span>ПК: ${esc(mm.client?.version || mm.client?.filename)} → Сервер: ${esc(mm.server?.version || mm.server?.filename)}</span>
              </div>
              <div class="sync-row-actions">
                <button type="button" class="btn btn-ghost btn-sm" data-install-mismatch-client="${idx}" ${installBusy ? 'disabled' : ''}>На ПК</button>
                ${uploadable
                  ? `<button type="button" class="btn btn-ghost btn-sm" data-upload-mismatch-server="${idx}" ${uploadBusy ? 'disabled' : ''}>На сервер</button>`
                  : `<button type="button" class="icon-btn" data-ext="${esc(modrinthUrlFor(mm.server || mm.client))}" title="Открыть на Modrinth">${icon('external', 13)}</button>`}
              </div>
            </div>`).join('')}
          </div>
        </section>`
      : '';

    const allGood = !missingClient.length && !missingServer.length && !mismatches.length
      ? `<div class="notice" style="margin-top:12px">${icon('check', 16)}<div><strong>Сборки синхронизированы.</strong> Серверные моды совпадают — клиентские моды учтены и пропущены.</div></div>`
      : '';

    const skippedDetails = skipped.length
      ? `<details class="sync-skipped">
          <summary>Пропущено клиентских модов (${skipped.length}) — они не нужны на сервере</summary>
          <div class="sync-list" style="margin-top:8px">
            ${skipped.map((m) => `<div class="sync-row">
              <div class="sync-row-body">
                <strong>${esc(m.title || m.slug || m.filename)}</strong>
                <span>${esc(m.clientOnlyReason || 'клиентский мод')} · ${esc(m.filename)}</span>
              </div>
            </div>`).join('')}
          </div>
        </details>`
      : '';

    const remoteFilesDetails = uploadable && serverMods.length
      ? `<details class="sync-skipped">
          <summary>Файлы на сервере в папке <code>${esc(srv.remoteDir || (isPaperLocal ? 'plugins' : 'mods'))}</code> (${serverMods.length})</summary>
          <div class="sync-list" style="margin-top:8px">
            ${serverMods.map((m) => `<div class="sync-row">
              <div class="sync-row-body">
                <strong>${esc(m.filename)}</strong>
                <span>${esc(m.slug || m.title || '')}</span>
              </div>
              <div class="sync-row-actions">
                <button type="button" class="icon-btn" data-del-remote-mod="${esc(m.filename)}" title="Удалить файл с сервера">${icon('trash', 13)}</button>
              </div>
            </div>`).join('')}
          </div>
        </details>`
      : '';

    return `${toolbar}${paperNotice}${errBlock}${progressHtml}${summary}${manifestMeta}${allGood}${clientGroup}${serverGroup}${mismatchGroup}${skippedDetails}${remoteFilesDetails}`;
  }

  function renderConsole(srv) {
    const kind = srv.kind || 'companion';
    const liveLines = ctx.state.serverLogs?.get(srv.id) || [];
    const fetched = remoteLogs.get(srv.id);
    const text = kind === 'local'
      ? (liveLines.length ? liveLines.join('\n') : (fetched?.text || ''))
      : (fetched?.text || '');
    const logBusy = Boolean(fetched?.loading);
    const cmdBusy = busy.has(`cmd:${srv.id}`);

    return `<div class="srv-toolbar">
      <div class="srv-toolbar-group">
        <span class="field-hint">${kind === 'local' ? 'Поток stdout / stderr локального сервера' : 'Последний журнал сервера (latest.log)'}</span>
      </div>
      <div class="srv-toolbar-group">
        <button type="button" class="btn btn-ghost btn-sm" data-read-log ${logBusy ? 'disabled' : ''}>${logBusy ? icon('refresh', 13, 'spin') : icon('refresh', 13)} Обновить лог</button>
        <button type="button" class="btn btn-quiet btn-sm" data-copy-log ${!text ? 'disabled' : ''}>${icon('copy', 13)} Копировать</button>
      </div>
    </div>
    ${fetched?.error ? `<div class="notice notice-error" style="margin-bottom:10px">${icon('alert', 15)}<div>${esc(fetched.error)}</div></div>` : ''}
    <pre class="srv-console" data-srv-console="${esc(srv.id)}" aria-label="Консоль сервера">${text ? esc(text) : (logBusy ? 'Загружаем лог…' : 'Пока пусто. Запустите сервер или нажмите «Обновить лог».')}</pre>
    <form class="srv-cmd-row" data-cmd-form>
      <input class="input" id="srv-cmd-input" maxlength="512" placeholder="Введите команду без слеша, например: list" autocomplete="off" spellcheck="false">
      <button type="submit" class="btn btn-primary btn-sm" ${cmdBusy ? 'disabled' : ''}>${cmdBusy ? icon('refresh', 13, 'spin') : icon('arrowRight', 13)} Отправить</button>
    </form>
    <div class="srv-cmd-pills">
      ${QUICK_CMDS.map((q) => `<button type="button" class="srv-filter-pill" data-quick-cmd="${esc(q.cmd)}">${esc(q.label)}</button>`).join('')}
    </div>`;
  }

  function renderSettingsTab(srv) {
    const kind = srv.kind || 'companion';
    const km = kindMeta(srv);
    const lEntry = localInfoCache.get(srv.id);
    const lInfo = lEntry?.data;
    const prepBusy = busy.has(`prep:${srv.id}`);
    const backupBusy = busy.has(`backup:${srv.id}`);
    const savePropsBusy = busy.has(`props:${srv.id}`);

    const connCard = `<div class="srv-card-box">
      <h3>Подключение (${esc(km.label)})</h3>
      <p>Адрес: <strong>${esc(srv.address)}</strong>${srv.remoteId ? ` · ID: <code>${esc(srv.remoteId)}</code>` : ''}${srv.panelUrl ? ` · ${esc(srv.panelUrl)}` : ''}${srv.hasToken ? ' · API-ключ сохранён (DPAPI)' : ''}</p>
      ${srv.sftpHost ? `<p style="margin-top:4px">SFTP: <code>${esc(srv.sftpUser || '')}@${esc(srv.sftpHost)}:${esc(srv.sftpPort || 22)}/${esc(srv.remoteDir || 'mods')}</code></p>` : ''}
      ${srv.localModsDir ? `<p style="margin-top:4px">Папка: <code>${esc(srv.localModsDir)}</code></p>` : ''}
      <div class="srv-quick-links">
        <button type="button" class="btn btn-ghost btn-sm" data-edit-srv>${icon('edit', 13)} Изменить настройки</button>
      </div>
    </div>`;

    let localCard = '';
    if (kind === 'local') {
      if (lEntry?.loading && !lInfo) {
        localCard = `<div class="srv-card-box" style="margin-top:12px"><p>${icon('refresh', 13, 'spin')} Читаем конфигурацию локального сервера…</p></div>`;
      } else if (lInfo) {
        const p = lInfo.properties || {};
        localCard = `<div class="srv-card-box" style="margin-top:12px">
          <h3>Подготовка ядра (${esc((srv.localSoftware || 'fabric').toUpperCase())} · ${esc(srv.localMcVersion || '1.21.1')})</h3>
          <p>server.jar: <strong>${lInfo.jarReady ? 'готов' : 'не скачан'}</strong> · EULA: <strong>${lInfo.eulaAccepted ? 'принята' : 'не принята'}</strong> · Память: <strong>${esc(srv.localMemoryMb || 2048)} МБ</strong></p>
          <p class="field-hint" style="margin-top:4px">Папка: <code>${esc(lInfo.dir)}</code></p>
          <div class="srv-quick-links">
            <button type="button" class="btn btn-primary btn-sm" data-local-prepare ${prepBusy ? 'disabled' : ''}>${prepBusy ? icon('refresh', 13, 'spin') : icon('download', 13)} ${lInfo.jarReady ? 'Перекачать ядро' : 'Подготовить ядро'}</button>
            <button type="button" class="btn btn-ghost btn-sm" data-local-backup ${backupBusy ? 'disabled' : ''}>${backupBusy ? icon('refresh', 13, 'spin') : icon('archive', 13)} Бэкап мира (.zip)</button>
            <button type="button" class="btn btn-quiet btn-sm" data-local-folder>${icon('folder', 13)} Открыть папку</button>
          </div>
          <label class="checkbox-row" style="margin-top:10px"><input type="checkbox" id="local-eula-check"${lInfo.eulaAccepted ? ' checked' : ''}> Я принимаю <button type="button" class="link-btn" data-ext="https://aka.ms/MinecraftEULA">Minecraft EULA</button></label>
        </div>
        <form class="srv-card-box" style="margin-top:12px" data-props-form>
          <h3>server.properties</h3>
          <div class="srv-props-grid">
            <div class="field field-full">
              <label class="field-label" for="prop-motd">Описание сервера (MOTD)</label>
              <input class="input" id="prop-motd" maxlength="120" value="${esc(p.motd || '')}">
            </div>
            <div class="field">
              <label class="field-label" for="prop-port">Порт</label>
              <input class="input" id="prop-port" type="number" min="1" max="65535" value="${esc(p.serverPort || 25565)}">
            </div>
            <div class="field">
              <label class="field-label" for="prop-max">Максимум игроков</label>
              <input class="input" id="prop-max" type="number" min="1" max="500" value="${esc(p.maxPlayers || 10)}">
            </div>
            <div class="field">
              <label class="field-label" for="prop-diff">Сложность</label>
              ${srvSelectHtml({
                id: 'prop-diff',
                ariaLabel: 'Сложность',
                value: p.difficulty || 'normal',
                options: [['peaceful', 'Мирная'], ['easy', 'Лёгкая'], ['normal', 'Нормальная'], ['hard', 'Сложная']].map(([value, label]) => ({ value, label })),
              })}
            </div>
            <div class="field">
              <label class="field-label" for="prop-mode">Режим игры</label>
              ${srvSelectHtml({
                id: 'prop-mode',
                ariaLabel: 'Режим игры',
                value: p.gamemode || 'survival',
                options: [['survival', 'Выживание'], ['creative', 'Творчество'], ['adventure', 'Приключение'], ['spectator', 'Наблюдение']].map(([value, label]) => ({ value, label })),
              })}
            </div>
            <div class="field">
              <label class="field-label" for="prop-view">Дальность прорисовки</label>
              <input class="input" id="prop-view" type="number" min="2" max="32" value="${esc(p.viewDistance || 10)}">
            </div>
            <div class="field">
              <label class="field-label" for="prop-world">Имя папки мира</label>
              <input class="input" id="prop-world" maxlength="48" value="${esc(p.levelName || 'world')}">
            </div>
          </div>
          <div style="display:flex;gap:16px;flex-wrap:wrap;margin:12px 0">
            <label class="checkbox-row"><input type="checkbox" id="prop-online"${p.onlineMode ? ' checked' : ''}> Лицензионная проверка (online-mode)</label>
            <label class="checkbox-row"><input type="checkbox" id="prop-pvp"${p.pvp ? ' checked' : ''}> PvP</label>
            <label class="checkbox-row"><input type="checkbox" id="prop-wl"${p.whiteList ? ' checked' : ''}> Белый список</label>
          </div>
          <button type="submit" class="btn btn-primary btn-sm" ${savePropsBusy ? 'disabled' : ''}>${savePropsBusy ? icon('refresh', 13, 'spin') : icon('check', 13)} Сохранить server.properties</button>
        </form>`;
      }
    }

    const dangerCard = `<div class="srv-card-box" style="margin-top:12px">
      <h3>Удаление</h3>
      <p>Удалит карточку сервера, сохранённый DPAPI-ключ и кеш манифеста. Папки локального сервера на диске останутся нетронутыми.</p>
      <div class="srv-quick-links">
        <button type="button" class="btn btn-ghost btn-sm" data-del-srv>${icon('trash', 13)} Удалить сервер</button>
      </div>
    </div>`;

    return `${connCard}${localCard}${dangerCard}`;
  }

  function renderDetail(srv) {
    const km = kindMeta(srv);
    const inst = linkedInstance(srv);
    const ping = ctx.state.serverPings.get(srv.address);
    const fav = ping?.favicon && safeImgUrl(ping.favicon);
    const dot = dotInfo(srv);
    const tab = currentTab(srv);
    const cacheKey = `${srv.id}:${inst?.id || ''}`;
    const diff = syncCache.get(cacheKey)?.data?.diff;
    const syncAlertCount = diff ? (diff.missingOnClient?.length || 0) + (diff.missingOnServer?.length || 0) + (diff.versionMismatches?.length || 0) : 0;

    const tabs = [
      ['overview', 'Обзор', 'monitor'],
      ['sync', syncAlertCount ? `Моды (${syncAlertCount})` : 'Моды и сверка', 'layers'],
      ...(supportsRemoteApi(srv.kind || 'companion') ? [['console', 'Консоль', 'log']] : []),
      ['settings', 'Настройки', 'settings'],
    ];

    const bodyHtml = tab === 'sync'
      ? renderSync(srv, inst)
      : tab === 'console'
        ? renderConsole(srv)
        : tab === 'settings'
          ? renderSettingsTab(srv)
          : renderOverview(srv, inst);

    return `<header class="srv-hero">
        <div class="srv-hero-left">
          <span class="srv-hero-icon">${fav ? `<img src="${esc(fav)}" alt="">` : icon('server', 24)}</span>
          <div style="min-width:0">
            <h2 class="srv-hero-title">
              <span>${esc(srv.name)}</span>
              <span class="srv-kind-tag ${km.cls}">${esc(km.label)}</span>
            </h2>
            <div class="srv-hero-sub">
              <span class="srv-dot ${dot.cls}" aria-hidden="true"></span>
              <span>${esc(srv.address)}</span>
              <span>·</span>
              <span>${esc(dot.text)}</span>
              ${inst ? `<span>·</span><span>${esc(inst.name)}</span>` : ''}
            </div>
          </div>
        </div>
        <div class="srv-hero-actions">
          <button type="button" class="btn btn-primary btn-sm" data-join-srv ${!inst ? 'disabled' : ''}>${icon('play', 13)} Войти в игру</button>
          <button type="button" class="icon-btn" data-copy-addr title="Скопировать адрес">${icon('copy', 14)}</button>
          <button type="button" class="icon-btn" data-edit-srv title="Настройки подключения">${icon('edit', 14)}</button>
        </div>
      </header>
      <nav class="srv-tabs" aria-label="Разделы сервера">
        ${tabs.map(([id, label, ic]) => `<button type="button" class="srv-tab${tab === id ? ' is-active' : ''}" data-tab="${id}">${icon(ic, 14)} ${esc(label)}</button>`).join('')}
      </nav>
      <div class="srv-tab-body">${bodyHtml}</div>`;
  }

  function render() {
    const all = allServers();
    const list = filteredServers();
    const sel = selectedServer();

    return `<div class="view servers-hub">
      <header class="view-head reveal" style="--i:0">
        <div>
          <h1>Серверы</h1>
          <p>Aternos, exaroton, Pterodactyl, SFTP и локальные миры — пинг, проверка модов до входа и консоль.</p>
        </div>
        <div class="view-head-actions">
          ${all.length ? `<button type="button" class="btn btn-quiet btn-sm" data-ping-all>${icon('refresh', 13)} Проверить все</button>` : ''}
          <button type="button" class="btn btn-ghost btn-sm" data-add-local>${icon('drive', 13)} Локальный сервер</button>
          <button type="button" class="btn btn-primary btn-sm" data-add-srv>${icon('plus', 14)} Добавить сервер</button>
        </div>
      </header>
      ${all.length ? `<div class="srv-filters reveal" style="--i:1" role="tablist" aria-label="Фильтр серверов">
        ${FILTERS.map((f) => {
          const count = all.filter((s) => matchesFilter(s, f.id)).length;
          return `<button type="button" class="srv-filter-pill${activeFilter === f.id ? ' is-active' : ''}" data-filter="${f.id}">${esc(f.label)}${count ? ` · ${count}` : ''}</button>`;
        }).join('')}
      </div>` : ''}
      ${list.length && sel
        ? `<div class="srv-layout">
            <aside class="srv-list" data-srv-list aria-label="Список серверов">${renderServerList(list, sel.id)}</aside>
            <section class="srv-panel" data-srv-detail>${renderDetail(sel)}</section>
          </div>`
        : renderEmptyState(all.length > 0)}
    </div>`;
  }

  async function refreshPingAll() {
    const list = allServers();
    await Promise.all(
      list.map(async (srv) => {
        try {
          const res = await ctx.api.invoke('ping_server', { address: srv.address });
          ctx.state.serverPings.set(srv.address, res);
        } catch {
          ctx.state.serverPings.set(srv.address, { address: srv.address, online: false, error: 'ошибка опроса' });
        }
      })
    );
    patchPanelOnly();
  }

  async function refreshServerStatus(srv) {
    if (!srv) return;
    const p = ctx.api.invoke('ping_server', { address: srv.address })
      .then((res) => ctx.state.serverPings.set(srv.address, res))
      .catch(() => ctx.state.serverPings.set(srv.address, { address: srv.address, online: false, error: 'ошибка опроса' }));

    if (supportsRemoteApi(srv.kind || 'companion')) {
      remoteStatuses.set(srv.id, { ...(remoteStatuses.get(srv.id) || {}), loading: true, error: null });
      patchPanelOnly();
      try {
        const data = await ctx.api.invoke('server_remote_status', { serverId: srv.id });
        remoteStatuses.set(srv.id, { data, loading: false, error: null, at: Date.now() });
      } catch (e) {
        remoteStatuses.set(srv.id, { data: remoteStatuses.get(srv.id)?.data || null, loading: false, error: normalizeError(e), at: Date.now() });
      }
    }
    await p;
    patchPanelOnly();
  }

  async function loadLocalInfo(srv) {
    if (!srv || srv.kind !== 'local') return;
    localInfoCache.set(srv.id, { ...(localInfoCache.get(srv.id) || {}), loading: true, error: null });
    patchPanelOnly();
    try {
      const data = await ctx.api.invoke('local_server_get_info', { serverId: srv.id });
      localInfoCache.set(srv.id, { data, loading: false, error: null });
    } catch (e) {
      localInfoCache.set(srv.id, { data: null, loading: false, error: normalizeError(e) });
    }
    patchPanelOnly();
  }

  async function runSync(srv, source = 'auto') {
    const inst = linkedInstance(srv);
    if (!srv || !inst) return;
    const key = `${srv.id}:${inst.id}`;
    syncCache.set(key, { data: syncCache.get(key)?.data || null, loading: true, error: null });
    patchPanelOnly();
    try {
      const data = await ctx.api.invoke('server_sync_diff', {
        serverId: srv.id,
        instanceId: inst.id,
        source,
      });
      syncCache.set(key, { data, loading: false, error: null });
    } catch (e) {
      syncCache.set(key, { data: null, loading: false, error: normalizeError(e) });
    }
    patchPanelOnly();
  }

  async function readLog(srv) {
    if (!srv || !supportsRemoteApi(srv.kind || 'companion')) return;
    remoteLogs.set(srv.id, { text: remoteLogs.get(srv.id)?.text || '', loading: true, error: null });
    patchPanelOnly();
    try {
      const text = await ctx.api.invoke('server_read_log', { serverId: srv.id });
      remoteLogs.set(srv.id, { text: String(text || ''), loading: false, error: null });
      if (srv.kind === 'local' && ctx.state.serverLogs) {
        ctx.state.serverLogs.set(srv.id, String(text || '').split(/\r?\n/).filter(Boolean).slice(-400));
      }
    } catch (e) {
      remoteLogs.set(srv.id, { text: remoteLogs.get(srv.id)?.text || '', loading: false, error: normalizeError(e) });
    }
    patchPanelOnly();
  }

  async function runPreflight(srv, inst) {
    if (!srv || !inst) return null;
    const key = `${srv.id}:${inst.id}`;
    preflightCache.set(key, { ...(preflightCache.get(key) || {}), loading: true, error: null });
    patchPanelOnly();
    try {
      const data = await ctx.api.invoke('server_preflight_check', {
        serverId: srv.id,
        instanceId: inst.id,
      });
      preflightCache.set(key, { data, loading: false, error: null, at: Date.now() });
      patchPanelOnly();
      return data;
    } catch (e) {
      preflightCache.set(key, { data: preflightCache.get(key)?.data || null, loading: false, error: normalizeError(e), at: Date.now() });
      patchPanelOnly();
      return null;
    }
  }

  async function applyPreflightFixes(srv, inst, report) {
    const items = [
      ...(report?.missingMods || []),
      ...(report?.versionMismatches || []),
    ];
    if (!items.length) return { ok: 0, failed: [] };
    const taskId = `srv-pf-${srv.id}-${++ctx.state.taskSeq}`;
    activeInstallTasks.set(`pf:${srv.id}`, taskId);
    busy.add(`pf-fix:${srv.id}`);
    patchPanelOnly();
    let ok = 0;
    const failed = [];
    try {
      for (const it of items) {
        try {
          const res = await ctx.api.invoke('auto_install_missing_mod', {
            instanceId: inst.id,
            slug: it.slug || it.modId,
            targetVersion: it.targetVersion || null,
            taskId,
          });
          const mods = Array.isArray(res?.mods) ? res.mods : [];
          ctx.state.installedMods.set(inst.id, mods);
          ctx.notifyModsChanged(inst.id, mods);
          ok++;
        } catch (e) {
          failed.push(`${it.slug || it.modId}: ${normalizeError(e)}`);
        }
      }
    } finally {
      activeInstallTasks.delete(`pf:${srv.id}`);
      busy.delete(`pf-fix:${srv.id}`);
    }
    if (failed.length) {
      toast(`Исправлено: ${ok} из ${items.length}. Проблема: ${failed[0]}`, ok ? 'info' : 'error', 7200);
    } else {
      toast(`Готово! Все моды и версии подобраны (${ok}).`, 'success', 5200);
    }
    await runPreflight(srv, inst);
    return { ok, failed };
  }

  function openPreflightGateModal(srv, inst, report) {
    const items = [
      ...(report.missingMods || []).map((m) => ({ ...m, kind: 'missing' })),
      ...(report.versionMismatches || []).map((m) => ({ ...m, kind: 'mismatch' })),
    ];
    const modal = ctx.openModal({
      className: 'modal-wide modal-crash',
      labelledBy: 'pf-gate-title',
      html: `<header class="modal-head">
          <div>
            <h2 id="pf-gate-title" class="modal-title">${esc(report.headline)}</h2>
            <p class="modal-sub">Сервер «${esc(srv.name)}» · сборка «${esc(inst.name)}»</p>
          </div>
          <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
        </header>
        <div class="modal-body">
          <p class="crash-summary">${esc(report.detail)}</p>
          ${items.length ? `<div class="srv-pf-list is-modal">${items.map((it) => `<div class="srv-pf-row">
            <span class="srv-pf-dot ${it.required ? 'is-req' : ''}" aria-hidden="true"></span>
            <strong>${esc(it.title || it.slug)}</strong>
            <span>${it.kind === 'missing'
              ? (it.targetVersion ? `нет на ПК → ${esc(it.targetVersion)}` : 'нет на ПК')
              : `у вас ${esc(it.clientVersion || '?')} → сервер ${esc(it.targetVersion || '?')}`}</span>
          </div>`).join('')}</div>` : ''}
        </div>
        <footer class="modal-foot">
          <button type="button" class="btn btn-quiet btn-sm" data-pf-force-join>Всё равно войти</button>
          ${report.status === 'issues' && items.length
            ? `<button type="button" class="btn btn-primary btn-sm" data-pf-modal-fix>${icon('zap', 13)} Исправить автоматически (${items.length})</button>`
            : `<button type="button" class="btn btn-primary btn-sm" data-close>Понятно</button>`}
        </footer>`,
    });
    modal.el.addEventListener('click', async (event) => {
      if (event.target.closest('[data-pf-force-join]')) {
        ctx.closeModal();
        await ctx.activateInstance(inst.id, false);
        void ctx.launchInstance(inst.id, { quickPlayServer: srv.address });
        return;
      }
      const fixBtn = event.target.closest('[data-pf-modal-fix]');
      if (fixBtn) {
        fixBtn.disabled = true;
        fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} Исправляем…`;
        modal.setLocked?.(true);
        let outcome = null;
        try {
          outcome = await applyPreflightFixes(srv, inst, report);
        } finally {
          modal.setLocked?.(false);
        }
        ctx.closeModal();
        if (outcome && outcome.failed.length === 0) {
          const fresh = preflightCache.get(`${srv.id}:${inst.id}`)?.data;
          if (!fresh || fresh.status === 'ready') {
            await ctx.activateInstance(inst.id, false);
            void ctx.launchInstance(inst.id, { quickPlayServer: srv.address });
          }
        }
      }
    });
  }

  async function ensureInitialDataForSelected(srv) {
    if (!srv) return;
    const inst = linkedInstance(srv);
    if (!autoLoadedServers.has(srv.id)) {
      autoLoadedServers.add(srv.id);
      void refreshServerStatus(srv);
      if (srv.kind === 'local') void loadLocalInfo(srv);
      if (inst) void runPreflight(srv, inst);
    }
    const tab = currentTab(srv);
    if (tab === 'sync') {
      if (inst && !syncCache.has(`${srv.id}:${inst.id}`)) {
        void runSync(srv, srv.kind === 'companion' ? 'cached' : 'auto');
      }
    } else if (tab === 'console' && !remoteLogs.has(srv.id)) {
      void readLog(srv);
    } else if (tab === 'settings' && srv.kind === 'local' && !localInfoCache.has(srv.id)) {
      void loadLocalInfo(srv);
    }
  }

  async function installQueriesOnClient(srv, inst, queries, { fromKick = false } = {}) {
    const clean = [...new Set(queries.map((q) => String(q || '').trim()).filter(Boolean))];
    if (!clean.length) return;
    const taskId = `srv-install-${srv.id}-${++ctx.state.taskSeq}`;
    const kickKey = `${srv.id}:${inst.id}`;
    activeInstallTasks.set(srv.id, taskId);
    busy.add(`install:${srv.id}`);
    patchPanelOnly();
    try {
      const res = await ctx.api.invoke('server_install_missing_on_client', {
        instanceId: inst.id,
        queries: clean,
        taskId,
      });
      await ctx.getInstalledMods(inst.id, true);
      const okCount = res?.ok?.length || 0;
      const failCount = res?.failed?.length || 0;
      if (fromKick && okCount > 0 && failCount === 0) {
        kickFixOk.set(kickKey, okCount);
      }
      if (failCount) {
        toast(`Установлено: ${okCount}. Не найдено/ошибка: ${failCount} (${res.failed[0]}).`, okCount ? 'info' : 'error', 7000);
      } else {
        toast(`Установлено на ПК: ${okCount} ${plural(okCount, ['мод', 'мода', 'модов'])}.`, 'success', 4500);
      }
      if (!fromKick || srv.kind !== 'companion' || srv.cachedManifestAt) {
        await runSync(srv, srv.kind === 'companion' ? 'cached' : 'auto');
      }
      if (fromKick) {
        void ctx.api.invoke('cleanup_scan_mods', { instanceId: inst.id }).then((scan) => {
          const n = (scan?.candidates || []).filter((c) => c.autoSelected).length;
          kickCleanupHint.set(kickKey, n);
          patchPanelOnly();
        }).catch(() => {});
      }
    } catch (e) {
      toast(normalizeError(e), 'error', 6500);
    } finally {
      activeInstallTasks.delete(srv.id);
      busy.delete(`install:${srv.id}`);
      patchPanelOnly();
    }
  }

  async function uploadFilesToServer(srv, inst, filenames) {
    const clean = [...new Set(filenames.filter(Boolean))];
    if (!clean.length) return;
    busy.add(`upload:${srv.id}`);
    patchPanelOnly();
    try {
      const res = await ctx.api.invoke('server_upload_mods', {
        serverId: srv.id,
        instanceId: inst.id,
        filenames: clean,
      });
      const okCount = res?.ok?.length || 0;
      const failCount = res?.failed?.length || 0;
      if (failCount) {
        toast(`Загружено: ${okCount}. Ошибка: ${failCount} (${res.failed[0]}).`, okCount ? 'info' : 'error', 7000);
      } else {
        toast(`Загружено на сервер: ${okCount} ${plural(okCount, ['мод', 'мода', 'модов'])}.`, 'success', 4500);
      }
      await runSync(srv, 'auto');
    } catch (e) {
      toast(normalizeError(e), 'error', 6500);
    } finally {
      busy.delete(`upload:${srv.id}`);
      patchPanelOnly();
    }
  }

  function mount(root) {
    rootEl = root;
    bindSrvSelects(root);

    root.addEventListener('change', (event) => {
      if (event.target.matches('[data-sync-inst]')) {
        const srv = selectedServer();
        if (!srv) return;
        syncInstPick.set(srv.id, event.target.value);
        void runSync(srv, srv.kind === 'companion' ? 'cached' : 'auto');
      }
    });

    root.addEventListener('submit', async (event) => {
      const aternosForm = event.target.closest('[data-aternos-paste-form]');
      if (aternosForm) {
        event.preventDefault();
        const srv = selectedServer();
        const inst = srv ? linkedInstance(srv) : null;
        if (!srv || !inst) return;
        const input = aternosForm.querySelector('[data-aternos-paste-input]');
        const addr = extractServerAddressFromText(input?.value || '');
        if (!addr) {
          toast('Не удалось найти адрес сервера. Вставьте строку вида spookfish.aternos.host:27552 или весь текст с экрана.', 'error', 5200);
          input?.focus();
          return;
        }
        await ctx.activateInstance(inst.id, false);
        toast(`Подключаемся к ${addr}…`, 'info', 3000);
        void ctx.launchInstance(inst.id, { quickPlayServer: addr });
        return;
      }

      const cmdForm = event.target.closest('[data-cmd-form]');
      if (cmdForm) {
        event.preventDefault();
        const srv = selectedServer();
        const input = cmdForm.querySelector('#srv-cmd-input');
        const cmd = input?.value.trim() || '';
        if (!srv || !cmd) return;
        busy.add(`cmd:${srv.id}`);
        patchPanelOnly();
        try {
          await ctx.api.invoke('server_send_command', { serverId: srv.id, command: cmd });
          toast(`Отправлено: ${cmd}`, 'success', 2400);
          if (input) input.value = '';
          if (srv.kind === 'local' && ctx.state.serverLogs) {
            const arr = ctx.state.serverLogs.get(srv.id) || [];
            arr.push(`> ${cmd}`);
            if (arr.length > 400) arr.shift();
            ctx.state.serverLogs.set(srv.id, arr);
          } else {
            setTimeout(() => void readLog(srv), 600);
          }
        } catch (e) {
          toast(normalizeError(e), 'error');
        } finally {
          busy.delete(`cmd:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }

      const propsForm = event.target.closest('[data-props-form]');
      if (propsForm) {
        event.preventDefault();
        const srv = selectedServer();
        if (!srv) return;
        const props = {
          motd: propsForm.querySelector('#prop-motd')?.value || 'Локальный сервер Helios',
          serverPort: Math.min(65535, Math.max(1, Number(propsForm.querySelector('#prop-port')?.value) || 25565)),
          maxPlayers: Math.min(500, Math.max(1, Number(propsForm.querySelector('#prop-max')?.value) || 10)),
          difficulty: propsForm.querySelector('#prop-diff')?.value || 'normal',
          gamemode: propsForm.querySelector('#prop-mode')?.value || 'survival',
          viewDistance: Math.min(32, Math.max(2, Number(propsForm.querySelector('#prop-view')?.value) || 10)),
          levelName: propsForm.querySelector('#prop-world')?.value.trim() || 'world',
          onlineMode: Boolean(propsForm.querySelector('#prop-online')?.checked),
          pvp: Boolean(propsForm.querySelector('#prop-pvp')?.checked),
          whiteList: Boolean(propsForm.querySelector('#prop-wl')?.checked),
        };
        const acceptEula = Boolean(root.querySelector('#local-eula-check')?.checked);
        busy.add(`props:${srv.id}`);
        patchPanelOnly();
        try {
          const saved = await ctx.api.invoke('local_server_save_props', {
            serverId: srv.id,
            props,
            acceptEula,
          });
          const cur = localInfoCache.get(srv.id)?.data || {};
          localInfoCache.set(srv.id, { data: { ...cur, properties: saved, eulaAccepted: acceptEula }, loading: false, error: null });
          toast('server.properties сохранён. Если сервер запущен — перезапустите его.', 'success', 4200);
        } catch (e) {
          toast(normalizeError(e), 'error');
        } finally {
          busy.delete(`props:${srv.id}`);
          patchPanelOnly();
        }
      }
    });

    root.addEventListener('click', async (event) => {
      const target = event.target.closest('button');
      if (!target) return;

      if (target.matches('[data-ext]')) {
        void ctx.openExternal(target.dataset.ext);
        return;
      }
      if (target.matches('[data-open-ms-auth]')) {
        ctx.openAccountModal({ focusMs: true });
        return;
      }
      if (target.matches('[data-add-srv]')) {
        openServerModal(ctx, null, (_addr, data) => {
          const added = data?.settings?.servers?.slice(-1)[0];
          if (added) {
            ctx.state.selectedServerId = added.id;
            activeFilter = 'all';
            autoLoadedServers.delete(added.id);
          }
          rerenderFull();
          const cur = selectedServer();
          if (cur) void ensureInitialDataForSelected(cur);
        });
        return;
      }
      if (target.matches('[data-add-local]')) {
        openServerModal(ctx, null, (_addr, data) => {
          const added = data?.settings?.servers?.slice(-1)[0];
          if (added) {
            ctx.state.selectedServerId = added.id;
            ctx.state.serverTab = 'settings';
            activeFilter = 'all';
            autoLoadedServers.delete(added.id);
          }
          rerenderFull();
          const cur = selectedServer();
          if (cur) void ensureInitialDataForSelected(cur);
        }, 'local');
        return;
      }
      if (target.matches('[data-ping-all]')) {
        void refreshPingAll();
        return;
      }
      if (target.matches('[data-filter]')) {
        activeFilter = target.dataset.filter;
        rerenderFull();
        const cur = selectedServer();
        if (cur) void ensureInitialDataForSelected(cur);
        return;
      }
      if (target.matches('[data-select-srv]')) {
        ctx.state.selectedServerId = target.dataset.selectSrv;
        rerenderFull();
        const cur = selectedServer();
        if (cur) void ensureInitialDataForSelected(cur);
        return;
      }

      const srv = selectedServer();
      if (!srv) return;
      const inst = linkedInstance(srv);

      if (target.matches('[data-tab]')) {
        ctx.state.serverTab = target.dataset.tab;
        patchPanelOnly();
        void ensureInitialDataForSelected(srv);
        return;
      }
      if (target.matches('[data-edit-srv]')) {
        openServerModal(ctx, srv, () => {
          autoLoadedServers.delete(srv.id);
          remoteStatuses.delete(srv.id);
          localInfoCache.delete(srv.id);
          rerenderFull();
          const cur = selectedServer();
          if (cur) void ensureInitialDataForSelected(cur);
        });
        return;
      }
      if (target.matches('[data-del-srv]')) {
        const ok = await ctx.confirmDialog({
          title: `Удалить «${srv.name}»?`,
          message: 'Карточка сервера, DPAPI-ключ и кеш сверки будут удалены. Файлы локального сервера останутся на диске.',
          confirmText: 'Удалить',
          danger: true,
        });
        if (!ok) return;
        try {
          const data = await ctx.api.invoke('delete_server', { id: srv.id });
          ctx.applyBootstrap(data);
          ctx.state.selectedServerId = data.settings.servers[0]?.id || null;
          remoteStatuses.delete(srv.id);
          localInfoCache.delete(srv.id);
          rerenderFull();
          toast(`Сервер «${srv.name}» удалён.`, 'info');
        } catch (e) {
          toast(normalizeError(e), 'error');
        }
        return;
      }
      if (target.matches('[data-copy-addr]')) {
        copyText(srv.address, `Адрес ${srv.address} скопирован.`);
        return;
      }
      if (target.matches('[data-preflight-run]')) {
        if (!inst) return;
        void runPreflight(srv, inst);
        return;
      }
      if (target.matches('[data-preflight-fix-all]')) {
        if (!inst) return;
        const pf = preflightCache.get(`${srv.id}:${inst.id}`)?.data;
        if (pf) void applyPreflightFixes(srv, inst, pf);
        return;
      }
      if (target.matches('[data-join-srv]')) {
        if (!inst) return;
        const pfKey = `${srv.id}:${inst.id}`;
        const cached = preflightCache.get(pfKey);
        const fresh = cached?.data && cached.at && Date.now() - cached.at < 60_000
          ? cached.data
          : await runPreflight(srv, inst);
        if (fresh && (fresh.status === 'issues' || fresh.status === 'mc_mismatch')) {
          openPreflightGateModal(srv, inst, fresh);
          return;
        }
        await ctx.activateInstance(inst.id, false);
        void ctx.launchInstance(inst.id, { quickPlayServer: srv.address });
        return;
      }
      if (target.matches('[data-refresh-srv]')) {
        void refreshServerStatus(srv);
        return;
      }
      if (target.matches('[data-power]')) {
        const signal = target.dataset.power;
        busy.add(`power:${srv.id}`);
        patchPanelOnly();
        try {
          await ctx.api.invoke('server_power', { serverId: srv.id, signal });
          const labels = { start: 'Запуск отправлен.', stop: 'Остановка отправлена.', restart: 'Перезапуск отправлен.', kill: 'Процесс завершён.' };
          toast(labels[signal] || 'Команда выполнена.', 'success', 3200);
          setTimeout(() => void refreshServerStatus(srv), 900);
          if (srv.kind === 'local') setTimeout(() => void loadLocalInfo(srv), 900);
        } catch (e) {
          toast(normalizeError(e), 'error', 6500);
        } finally {
          busy.delete(`power:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-analyze-kick]')) {
        if (!inst) return;
        const kickKey = `${srv.id}:${inst.id}`;
        busy.add(`kick:${srv.id}`);
        kickFixOk.delete(kickKey);
        patchPanelOnly();
        try {
          const [kickRes, cleanRes] = await Promise.allSettled([
            ctx.api.invoke('server_analyze_kick', { instanceId: inst.id }),
            ctx.api.invoke('cleanup_scan_mods', { instanceId: inst.id }),
          ]);
          if (kickRes.status === 'fulfilled') {
            kickCache.set(kickKey, kickRes.value);
          } else {
            toast(normalizeError(kickRes.reason), 'error');
          }
          if (cleanRes.status === 'fulfilled') {
            const n = (cleanRes.value?.candidates || []).filter((c) => c.autoSelected).length;
            kickCleanupHint.set(kickKey, n);
          }
        } finally {
          busy.delete(`kick:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-kick-search-mod]')) {
        const slug = target.dataset.kickSearchMod || '';
        if (inst) ctx.state.modsTargetId = inst.id;
        ctx.openModsSearch(slug, 'mod');
        return;
      }
      if (target.matches('[data-kick-fix-versions]')) {
        if (!inst) return;
        const kickKey = `${srv.id}:${inst.id}`;
        const diag = kickCache.get(kickKey);
        const fixes = (diag?.versionFixes || []).filter((vf) => vf.targetVersion);
        if (!fixes.length) return;
        const taskId = `srv-verfix-${srv.id}-${++ctx.state.taskSeq}`;
        activeInstallTasks.set(srv.id, taskId);
        busy.add(`install:${srv.id}`);
        patchPanelOnly();
        let okCount = 0;
        const failed = [];
        try {
          for (const vf of fixes) {
            try {
              const res = await ctx.api.invoke('auto_install_missing_mod', {
                instanceId: inst.id,
                slug: vf.slug,
                targetVersion: vf.targetVersion,
                taskId,
              });
              ctx.state.installedMods.set(inst.id, Array.isArray(res?.mods) ? res.mods : []);
              ctx.notifyModsChanged(inst.id, Array.isArray(res?.mods) ? res.mods : []);
              okCount++;
            } catch (e) {
              failed.push(`${vf.slug}: ${normalizeError(e)}`);
            }
          }
          if (okCount > 0 && failed.length === 0) {
            kickFixOk.set(kickKey, okCount);
            toast(`Версии подобраны (${okCount}). Старые файлы перенесены в отключённые.`, 'success', 5200);
          } else if (failed.length) {
            toast(`Подобрано: ${okCount}. Ошибка: ${failed[0]}`, okCount ? 'info' : 'error', 7000);
          }
          void ctx.api.invoke('cleanup_scan_mods', { instanceId: inst.id }).then((scan) => {
            const n = (scan?.candidates || []).filter((c) => c.autoSelected).length;
            kickCleanupHint.set(kickKey, n);
            patchPanelOnly();
          }).catch(() => {});
        } finally {
          activeInstallTasks.delete(srv.id);
          busy.delete(`install:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-kick-install]')) {
        if (!inst) return;
        const diag = kickCache.get(`${srv.id}:${inst.id}`);
        if (diag?.missingSlugs?.length) {
          void installQueriesOnClient(srv, inst, diag.missingSlugs, { fromKick: true });
        }
        return;
      }
      if (target.matches('[data-kick-join-addr]')) {
        if (!inst) return;
        const addr = target.dataset.kickJoinAddr || '';
        if (!addr) return;
        await ctx.activateInstance(inst.id, false);
        void ctx.launchInstance(inst.id, { quickPlayServer: addr });
        return;
      }
      if (target.matches('[data-kick-save-addr]')) {
        const addr = target.dataset.kickSaveAddr || '';
        if (!addr) return;
        target.disabled = true;
        try {
          const data = await ctx.api.invoke('save_server', {
            id: srv.id,
            name: srv.name,
            address: addr,
            instanceId: srv.instanceId || null,
            extra: null,
          });
          ctx.applyBootstrap(data);
          autoLoadedServers.delete(srv.id);
          toast(`Адрес обновлён: ${addr}`, 'success', 4200);
          rerenderFull();
          const cur = selectedServer();
          if (cur) void ensureInitialDataForSelected(cur);
        } catch (e) {
          target.disabled = false;
          toast(normalizeError(e), 'error', 5500);
        }
        return;
      }
      if (target.matches('[data-open-cleanup]')) {
        if (!inst) return;
        openCleanupModal(ctx, inst.id, () => {
          kickCleanupHint.delete(`${srv.id}:${inst.id}`);
          patchPanelOnly();
        });
        return;
      }

      /* Sync tab actions */
      const cacheKey = `${srv.id}:${inst?.id || ''}`;
      const diff = syncCache.get(cacheKey)?.data?.diff;

      if (target.matches('[data-run-sync]')) {
        void runSync(srv, srv.kind === 'companion' ? 'cached' : 'auto');
        return;
      }
      if (target.matches('[data-import-manifest]')) {
        busy.add(`import:${srv.id}`);
        patchPanelOnly();
        try {
          const m = await ctx.api.invoke('server_import_manifest', { serverId: srv.id });
          if (m) {
            toast(`Импортировано модов: ${m.mods?.length || 0}.`, 'success', 3800);
            if (inst) await runSync(srv, 'cached');
          }
        } catch (e) {
          toast(normalizeError(e), 'error', 6000);
        } finally {
          busy.delete(`import:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-export-json]')) {
        if (!inst) return;
        busy.add(`export-json:${srv.id}`);
        patchPanelOnly();
        try {
          const p = await ctx.api.invoke('server_export_manifest', { instanceId: inst.id, serverName: srv.name });
          if (p) toast(`Манифест сохранён: ${p}`, 'success', 5000);
        } catch (e) {
          toast(normalizeError(e), 'error');
        } finally {
          busy.delete(`export-json:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-export-zip]')) {
        if (!inst) return;
        busy.add(`export-zip:${srv.id}`);
        patchPanelOnly();
        try {
          const out = await ctx.api.invoke('server_export_mods_zip', { instanceId: inst.id, serverName: srv.name });
          if (out) {
            toast(`Архив готов: ${out.included} серверных модов (пропущено клиентских: ${out.skippedClient}).`, 'success', 6000);
          }
        } catch (e) {
          toast(normalizeError(e), 'error', 6000);
        } finally {
          busy.delete(`export-zip:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-install-client-all]') && inst && diff?.missingOnClient?.length) {
        void installQueriesOnClient(srv, inst, diff.missingOnClient.map(modInstallQuery));
        return;
      }
      if (target.matches('[data-install-client-one]') && inst && diff?.missingOnClient) {
        const m = diff.missingOnClient[Number(target.dataset.installClientOne)];
        if (m) void installQueriesOnClient(srv, inst, [modInstallQuery(m)]);
        return;
      }
      if (target.matches('[data-install-mismatch-client]') && inst && diff?.versionMismatches) {
        const mm = diff.versionMismatches[Number(target.dataset.installMismatchClient)];
        if (mm?.server) void installQueriesOnClient(srv, inst, [modInstallQuery(mm.server)]);
        return;
      }
      if (target.matches('[data-upload-server-all]') && inst && diff?.missingOnServer?.length) {
        void uploadFilesToServer(srv, inst, diff.missingOnServer.map((m) => m.filename));
        return;
      }
      if (target.matches('[data-upload-server-one]') && inst && diff?.missingOnServer) {
        const m = diff.missingOnServer[Number(target.dataset.uploadServerOne)];
        if (m) void uploadFilesToServer(srv, inst, [m.filename]);
        return;
      }
      if (target.matches('[data-upload-mismatch-server]') && inst && diff?.versionMismatches) {
        const mm = diff.versionMismatches[Number(target.dataset.uploadMismatchServer)];
        if (mm?.client?.filename) void uploadFilesToServer(srv, inst, [mm.client.filename]);
        return;
      }
      if (target.matches('[data-copy-missing-server]') && diff?.missingOnServer?.length) {
        const text = diff.missingOnServer.map((m) => `- ${m.title || m.slug || m.filename} (${modrinthUrlFor(m)})`).join('\n');
        copyText(text, 'Список недостающих серверных модов скопирован.');
        return;
      }
      if (target.matches('[data-del-remote-mod]')) {
        const fname = target.dataset.delRemoteMod;
        const ok = await ctx.confirmDialog({
          title: `Удалить «${fname}» с сервера?`,
          message: srv.kind === 'folder' || srv.kind === 'local'
            ? 'Файл будет перемещён в папку .helios_disabled.'
            : 'Файл будет удалён из папки модов на удалённом сервере.',
          confirmText: 'Удалить',
          danger: true,
        });
        if (!ok) return;
        try {
          await ctx.api.invoke('server_delete_mod', { serverId: srv.id, filename: fname });
          toast(`«${fname}» убран с сервера.`, 'info');
          void runSync(srv, 'auto');
        } catch (e) {
          toast(normalizeError(e), 'error');
        }
        return;
      }

      /* Console tab actions */
      if (target.matches('[data-read-log]')) {
        void readLog(srv);
        return;
      }
      if (target.matches('[data-copy-log]')) {
        const box = root.querySelector('[data-srv-console]');
        if (box) copyText(box.textContent || '', 'Лог скопирован.');
        return;
      }
      if (target.matches('[data-quick-cmd]')) {
        const input = root.querySelector('#srv-cmd-input');
        if (input) {
          input.value = target.dataset.quickCmd;
          input.focus();
        }
        return;
      }

      /* Settings / Local actions */
      if (target.matches('[data-local-folder]')) {
        try {
          await ctx.api.invoke('local_server_open_folder', { serverId: srv.id });
        } catch (e) {
          toast(normalizeError(e), 'error');
        }
        return;
      }
      if (target.matches('[data-local-prepare]')) {
        const acceptEula = Boolean(root.querySelector('#local-eula-check')?.checked);
        busy.add(`prep:${srv.id}`);
        patchPanelOnly();
        try {
          const label = await ctx.api.invoke('local_server_prepare', {
            serverId: srv.id,
            software: srv.localSoftware || 'fabric',
            mcVersion: srv.localMcVersion || inst?.versionId || '1.21.1',
            loaderVersion: srv.localLoaderVersion || null,
            acceptEula,
          });
          toast(`Ядро готово: ${label}.`, 'success', 5000);
          await loadLocalInfo(srv);
        } catch (e) {
          toast(normalizeError(e), 'error', 6500);
        } finally {
          busy.delete(`prep:${srv.id}`);
          patchPanelOnly();
        }
        return;
      }
      if (target.matches('[data-local-backup]')) {
        busy.add(`backup:${srv.id}`);
        patchPanelOnly();
        try {
          const file = await ctx.api.invoke('local_server_backup_world', { serverId: srv.id });
          toast(`Бэкап мира сохранён: ${file}`, 'success', 5000);
        } catch (e) {
          toast(normalizeError(e), 'error', 6000);
        } finally {
          busy.delete(`backup:${srv.id}`);
          patchPanelOnly();
        }
      }
    });

    const cur = selectedServer();
    if (cur) void ensureInitialDataForSelected(cur);

    if (pollTimer) clearInterval(pollTimer);
    pollTimer = setInterval(() => {
      if (!rootEl?.isConnected || ctx.state.route !== 'servers') {
        clearInterval(pollTimer);
        pollTimer = null;
        return;
      }
      if (document.visibilityState === 'hidden') return;
      const s = selectedServer();
      if (s && !busy.size) void refreshServerStatus(s);
    }, 30_000);
  }

  return { render, mount };
}
