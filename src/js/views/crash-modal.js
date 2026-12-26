import { icon } from '../icons.js';
import { esc, normalizeError, extractServerAddressFromText } from '../ui.js';
import { openModal } from '../modals.js';
import { openCleanupModal } from './cleanup-modal.js';

function normModKey(s) {
  return String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');
}

function findLinkedServer(ctx, instId, preferAternos = false) {
  const list = ctx.data?.settings?.servers || [];
  if (!list.length) return null;
  if (preferAternos) {
    const exact = list.find((s) => s.instanceId === instId && /aternos\.me/i.test(s.address || ''));
    if (exact) return exact;
    const anyAternos = list.find((s) => /aternos\.me/i.test(s.address || ''));
    if (anyAternos) return anyAternos;
  }
  return list.find((s) => s.instanceId === instId) || null;
}

export async function openCrashModal(ctx, instanceId, exitCode = null) {
  const inst = ctx.data.instances.find((i) => i.id === instanceId);
  if (!inst) return;

  const modal = openModal({
    className: 'modal-wide modal-crash',
    labelledBy: 'crash-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="crash-title" class="modal-title">Авторазбор «${esc(inst.name)}»</h2>
          <p class="modal-sub" data-crash-sub>${exitCode !== null && exitCode !== undefined ? `Игра завершилась с кодом ${esc(exitCode)}. ` : ''}Проверяем логи, ошибки сервера и папку mods/…</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body" data-crash-body>
        <div class="empty-block">${icon('refresh', 18, 'spin')}<span>Анализируем логи, подключения и моды…</span></div>
      </div>
      <footer class="modal-foot">
        <button type="button" class="btn btn-quiet btn-sm" data-crash-folder>${icon('folder', 14)} Папка сборки</button>
        <button type="button" class="btn btn-primary btn-sm" data-close>Закрыть</button>
      </footer>`,
  });

  const el = modal.el;
  const body = el.querySelector('[data-crash-body]');
  const subEl = el.querySelector('[data-crash-sub]');
  const exitPrefix = exitCode !== null && exitCode !== undefined ? `Игра завершилась с кодом ${exitCode}. ` : '';
  let autoCandidates = [];

  const updateModsCache = (list) => {
    const arr = Array.isArray(list) ? list : [];
    ctx.state.installedMods.set(inst.id, arr);
    ctx.notifyModsChanged(inst.id, arr);
  };

  const markCardFixed = (card, heading, htmlSummary, { showRelaunch = true } = {}) => {
    if (!card) return;
    card.className = 'crash-issue is-fixed';
    card.innerHTML = `<div class="crash-issue-icon">${icon('check', 18)}</div>
      <div class="crash-issue-body">
        <h3>${esc(heading)}</h3>
        <p class="crash-summary">${htmlSummary}</p>
        ${showRelaunch ? `<div class="crash-actions"><button type="button" class="btn btn-primary btn-sm" data-relaunch-after-fix>${icon('play', 13)} Запустить игру</button></div>` : ''}
      </div>`;
  };

  const autoFixSelector = '[data-fix-kind="install_mod"], [data-fix-kind="disable_mod"], [data-fix-kind="cleanup_auto"]';

  const refreshBatchBar = () => {
    const bar = body.querySelector('[data-crash-batch]');
    if (!bar || bar.dataset.running === '1') return;
    const remaining = body.querySelectorAll(autoFixSelector).length;
    if (remaining === 0) {
      bar.className = 'crash-batch-bar is-done';
      bar.innerHTML = `<div class="crash-batch-text">${icon('check', 16)}<div><strong>Все автоматические исправления применены</strong><span>Можно пробовать запустить сборку снова.</span></div></div>
        <button type="button" class="btn btn-primary btn-sm" data-relaunch-after-fix>${icon('play', 13)} Запустить игру</button>`;
    } else {
      const btn = bar.querySelector('[data-batch-fix]');
      if (btn) btn.innerHTML = `${icon('zap', 13)} Исправить всё автоматически (${remaining})`;
    }
  };

  const runSingleFix = async (fixBtn, { silent = false } = {}) => {
    const kind = fixBtn.dataset.fixKind;
    const payload = fixBtn.dataset.fixPayload || '';
    const card = fixBtn.closest('.crash-issue');
    const hasBatchBar = Boolean(body.querySelector('[data-crash-batch]'));

    if (kind === 'install_mod') {
      const targetVersion = fixBtn.dataset.fixVersion || '';
      fixBtn.disabled = true;
      fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} ${targetVersion ? `Ставим «${esc(payload)}» ${esc(targetVersion)}…` : `Устанавливаем «${esc(payload)}»…`}`;
      try {
        const res = await ctx.api.invoke('auto_install_missing_mod', {
          instanceId: inst.id,
          slug: payload,
          targetVersion: targetVersion || null,
          taskId: `autofix-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        });
        updateModsCache(res?.mods);
        const installedNames = Array.isArray(res?.installed) && res.installed.length ? res.installed.join(', ') : payload;
        markCardFixed(card, 'Исправлено автоматически', `Установлено: <strong>${esc(installedNames)}</strong>.${targetVersion ? ' Старая версия перенесена в отключённые.' : ' Зависимости тоже проверены.'}`, { showRelaunch: !hasBatchBar });
        if (!silent) ctx.toast(`Установлено: ${installedNames}.`, 'success', 5200);
        return { ok: true };
      } catch (error) {
        const msg = normalizeError(error);
        if (fixBtn.isConnected) {
          fixBtn.disabled = false;
          fixBtn.innerHTML = `${icon('search', 13)} Найти «${esc(payload)}» вручную`;
          fixBtn.dataset.fixKind = 'search_mod';
        }
        if (card) {
          let detailEl = card.querySelector('.crash-detail');
          if (!detailEl) {
            detailEl = document.createElement('p');
            detailEl.className = 'crash-detail';
            card.querySelector('.crash-summary')?.after(detailEl);
          }
          detailEl.textContent = `Не удалось поставить автоматически: ${msg}`;
        }
        if (!silent) ctx.toast(`Не удалось поставить автоматически: ${msg}`, 'error', 6500);
        return { ok: false, error: msg };
      }
    }

    if (kind === 'disable_mod') {
      fixBtn.disabled = true;
      fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} Отключаем «${esc(payload)}»…`;
      try {
        const res = await ctx.api.invoke('disable_mod', {
          instanceId: inst.id,
          filename: payload,
        });
        updateModsCache(res?.mods);
        const movedTo = res?.movedTo || payload;
        markCardFixed(
          card,
          'Файл безопасно отключён',
          `Мод перенесён в <code>.helios/disabled_mods/${esc(movedTo)}</code> — его можно вернуть в любой момент.`,
          { showRelaunch: !hasBatchBar }
        );
        if (!silent) ctx.toast(`Отключён файл «${payload}».`, 'success', 5200);
        return { ok: true };
      } catch (error) {
        const msg = normalizeError(error);
        if (fixBtn.isConnected) {
          fixBtn.disabled = false;
          fixBtn.innerHTML = `${icon('folder', 13)} Открыть установленные моды`;
          fixBtn.dataset.fixKind = 'open_mods';
        }
        if (card) {
          const detailEl = card.querySelector('.crash-detail');
          if (detailEl) detailEl.textContent = `Не удалось отключить автоматически: ${msg}`;
        }
        if (!silent) ctx.toast(`Не удалось отключить файл: ${msg}`, 'error', 6500);
        return { ok: false, error: msg };
      }
    }

    if (kind === 'cleanup_auto') {
      if (!autoCandidates.length) return { ok: true };
      fixBtn.disabled = true;
      fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} Убираем лишние моды…`;
      try {
        const items = autoCandidates.map((c) => ({
          filename: c.filename,
          title: c.title,
          kind: c.kind,
          reason: c.reason,
        }));
        const res = await ctx.api.invoke('cleanup_apply_mods', { instanceId: inst.id, items });
        updateModsCache(res?.mods);
        const parts = [];
        if (res?.disabledCount) parts.push(`отключено: ${res.disabledCount}`);
        if (res?.deletedParts) parts.push(`удалено .part: ${res.deletedParts}`);
        autoCandidates = [];
        markCardFixed(
          card,
          'Папка модов очищена',
          `Готово (${esc(parts.join(', ') || 'очищено')}). Отключённые файлы лежат в <code>.helios/disabled_mods/</code> — вернуть можно через «Убрать ненужные».`,
          { showRelaunch: !hasBatchBar }
        );
        if (!silent) ctx.toast(`Очистка выполнена (${parts.join(', ') || 'готово'}).`, 'success', 5200);
        return { ok: true };
      } catch (error) {
        const msg = normalizeError(error);
        if (fixBtn.isConnected) {
          fixBtn.disabled = false;
          fixBtn.innerHTML = `${icon('sparkles', 13)} Открыть очистку вручную`;
          fixBtn.dataset.fixKind = 'open_cleanup';
        }
        if (!silent) ctx.toast(`Не удалось очистить моды: ${msg}`, 'error', 6500);
        return { ok: false, error: msg };
      }
    }

    return { ok: false, error: 'unsupported' };
  };

  el.addEventListener('submit', async (event) => {
    const pasteForm = event.target.closest('[data-aternos-paste-form]');
    if (!pasteForm) return;
    event.preventDefault();
    const input = pasteForm.querySelector('[data-aternos-paste-input]');
    const addr = extractServerAddressFromText(input?.value || '');
    if (!addr) {
      ctx.toast('Не удалось найти адрес. Вставьте строку вида spookfish.aternos.host:27552 или текст с экрана игры.', 'error', 5200);
      input?.focus();
      return;
    }
    ctx.closeModal();
    await ctx.activateInstance(inst.id, false);
    ctx.toast(`Подключаемся к ${addr}…`, 'info', 3000);
    void ctx.launchInstance(inst.id, { quickPlayServer: addr });
  });

  el.addEventListener('click', async (event) => {
    const folderBtn = event.target.closest('[data-crash-folder]');
    if (folderBtn) {
      try {
        await ctx.api.invoke('open_instance_folder', { instanceId: inst.id });
      } catch (e) {
        ctx.toast(normalizeError(e), 'error');
      }
      return;
    }

    const relaunchBtn = event.target.closest('[data-relaunch-after-fix]');
    if (relaunchBtn) {
      ctx.closeModal();
      void ctx.launchInstance(inst.id);
      return;
    }

    const cleanupModalBtn = event.target.closest('[data-open-cleanup-modal]');
    if (cleanupModalBtn) {
      ctx.closeModal();
      openCleanupModal(ctx, inst.id);
      return;
    }

    const connectBtn = event.target.closest('[data-kick-connect]');
    if (connectBtn) {
      const addr = connectBtn.dataset.kickConnect || '';
      if (!addr) return;
      ctx.closeModal();
      await ctx.activateInstance(inst.id, false);
      void ctx.launchInstance(inst.id, { quickPlayServer: addr });
      return;
    }

    const saveLinkedBtn = event.target.closest('[data-kick-save-linked]');
    if (saveLinkedBtn) {
      const addr = saveLinkedBtn.dataset.kickSaveLinked || '';
      const srv = findLinkedServer(ctx, inst.id, true);
      if (!addr || !srv) return;
      saveLinkedBtn.disabled = true;
      try {
        const data = await ctx.api.invoke('save_server', {
          id: srv.id,
          name: srv.name,
          address: addr,
          instanceId: srv.instanceId || null,
          extra: null,
        });
        ctx.applyBootstrap(data);
        saveLinkedBtn.innerHTML = `${icon('check', 13)} Адрес сохранён`;
        ctx.toast(`Адрес «${srv.name}» обновлён: ${addr}`, 'success', 4200);
      } catch (error) {
        saveLinkedBtn.disabled = false;
        ctx.toast(normalizeError(error), 'error', 5500);
      }
      return;
    }

    const msBtn = event.target.closest('[data-open-ms-auth]');
    if (msBtn) {
      ctx.closeModal();
      ctx.openAccountModal({ focusMs: true });
      return;
    }

    const openSrvBtn = event.target.closest('[data-open-srv-hub]');
    if (openSrvBtn) {
      const id = openSrvBtn.dataset.openSrvHub || null;
      ctx.closeModal();
      ctx.openServerInHub(id, 'overview');
      return;
    }

    const batchBtn = event.target.closest('[data-batch-fix]');
    if (batchBtn) {
      const bar = batchBtn.closest('[data-crash-batch]');
      const targets = [...body.querySelectorAll(autoFixSelector)];
      if (!targets.length) return;
      if (bar) bar.dataset.running = '1';
      batchBtn.disabled = true;
      modal.setLocked?.(true);
      let fixed = 0;
      let failed = 0;
      try {
        for (let i = 0; i < targets.length; i++) {
          const btn = targets[i];
          if (!btn.isConnected) continue;
          batchBtn.innerHTML = `${icon('refresh', 13, 'spin')} Исправляем ${i + 1} из ${targets.length}…`;
          const outcome = await runSingleFix(btn, { silent: true });
          if (outcome.ok) fixed++;
          else failed++;
        }
      } finally {
        if (bar) bar.dataset.running = '0';
        modal.setLocked?.(false);
      }
      if (bar) {
        if (failed === 0) {
          bar.className = 'crash-batch-bar is-done';
          bar.innerHTML = `<div class="crash-batch-text">${icon('check', 16)}<div><strong>Готово: исправлено ${fixed} из ${targets.length}</strong><span>Можно запускать сборку снова.</span></div></div>
            <button type="button" class="btn btn-primary btn-sm" data-relaunch-after-fix>${icon('play', 13)} Запустить игру</button>`;
          ctx.toast(`Исправлено автоматически: ${fixed}.`, 'success', 5200);
        } else {
          bar.className = 'crash-batch-bar is-partial';
          bar.innerHTML = `<div class="crash-batch-text">${icon('alert', 16)}<div><strong>Исправлено ${fixed} из ${targets.length}</strong><span>Остальные проблемы отмечены ниже — их можно решить вручную.</span></div></div>
            ${fixed > 0 ? `<button type="button" class="btn btn-quiet btn-sm" data-relaunch-after-fix>${icon('play', 13)} Всё равно запустить</button>` : ''}`;
          ctx.toast(`Исправлено ${fixed} из ${targets.length}. Не удалось: ${failed}.`, 'info', 6200);
        }
      }
      return;
    }

    const fixBtn = event.target.closest('[data-fix-kind]');
    if (!fixBtn) return;
    const kind = fixBtn.dataset.fixKind;
    const payload = fixBtn.dataset.fixPayload || '';

    if (kind === 'bump_ram') {
      const addMb = Math.round(Number(payload)) || 2048;
      const safeMax = Number(ctx.data.systemMemory?.safeMaxMb) || 32768;
      const nextMb = Math.min(safeMax, Math.max(inst.memoryMb + 512, inst.memoryMb + addMb));
      if (nextMb <= inst.memoryMb) {
        ctx.toast('Память уже на безопасном максимуме для вашего ПК.', 'info');
        return;
      }
      fixBtn.disabled = true;
      try {
        const data = await ctx.api.invoke('update_instance', {
          instanceId: inst.id,
          input: {
            name: inst.name,
            avatar: inst.avatar,
            memoryMb: nextMb,
            resolution: inst.resolution || null,
            optimizeJvm: Boolean(inst.optimizeJvm),
            customJvmArgs: (inst.customJvmArgs || []).join(' '),
            notes: inst.notes || '',
            skinId: inst.skinId || '',
          },
        });
        ctx.applyBootstrap(data);
        ctx.closeModal();
        ctx.rerender({ keepScroll: true });
        ctx.toast(`Память «${inst.name}» увеличена до ${nextMb} МБ.`, 'success', 5000);
      } catch (error) {
        fixBtn.disabled = false;
        ctx.toast(normalizeError(error), 'error');
      }
      return;
    }

    if (kind === 'install_mod' || kind === 'disable_mod' || kind === 'cleanup_auto') {
      modal.setLocked?.(true);
      try {
        await runSingleFix(fixBtn);
      } finally {
        modal.setLocked?.(false);
        refreshBatchBar();
      }
      return;
    }

    if (kind === 'open_cleanup') {
      ctx.closeModal();
      openCleanupModal(ctx, inst.id);
      return;
    }

    if (kind === 'search_mod') {
      ctx.state.modsTargetId = inst.id;
      ctx.closeModal();
      ctx.openModsSearch(payload, 'mod');
      return;
    }

    if (kind === 'open_mods') {
      ctx.state.modsTargetId = inst.id;
      ctx.state.mods.projectType = 'installed';
      ctx.closeModal();
      ctx.navigate('mods');
      return;
    }

    if (kind === 'open_settings') {
      ctx.closeModal();
      ctx.navigate('settings');
      return;
    }

    if (kind === 'open_worlds') {
      ctx.state.selectedInstanceId = inst.id;
      ctx.state.instanceTab = 'worlds';
      ctx.closeModal();
      ctx.navigate('instances');
      return;
    }

    if (kind === 'open_folder') {
      try {
        await ctx.api.invoke('open_instance_folder', { instanceId: inst.id });
      } catch (e) {
        ctx.toast(normalizeError(e), 'error');
      }
    }
  });

  try {
    const [crashRes, kickRes, cleanRes] = await Promise.allSettled([
      ctx.api.invoke('analyze_crash', { instanceId: inst.id }),
      ctx.api.invoke('server_analyze_kick', { instanceId: inst.id }),
      ctx.api.invoke('cleanup_scan_mods', { instanceId: inst.id }),
    ]);
    if (!el.isConnected) return;

    const crash = crashRes.status === 'fulfilled' ? crashRes.value : null;
    const kick = kickRes.status === 'fulfilled' && kickRes.value?.found ? kickRes.value : null;
    const clean = cleanRes.status === 'fulfilled' ? cleanRes.value : null;
    autoCandidates = (clean?.candidates || []).filter((c) => c.autoSelected);

    const rawIssues = crash?.found ? (crash.issues || []) : [];
    const onlyUnknownCrash = rawIssues.length === 1 && rawIssues[0].id === 'unknown';
    const hasExtraFindings = Boolean(kick || autoCandidates.length);
    const crashIssues = onlyUnknownCrash && hasExtraFindings ? [] : rawIssues;

    const existingInstallKeys = new Set(
      crashIssues.filter((i) => i.fixKind === 'install_mod').map((i) => normModKey(i.fixPayload))
    );
    const exactVersionFixes = kick?.kind === 'mod_version_mismatch'
      ? (kick.versionFixes || []).filter((vf) => vf.targetVersion && !existingInstallKeys.has(normModKey(vf.slug)))
      : [];
    const unknownVersionFixes = kick?.kind === 'mod_version_mismatch'
      ? (kick.versionFixes || []).filter((vf) => !vf.targetVersion)
      : [];
    const extraKickSlugs = kick?.kind === 'mod_mismatch'
      ? (kick.missingSlugs || []).filter((s) => !existingInstallKeys.has(normModKey(s)))
      : [];
    const showKickCard = Boolean(
      kick
        && (kick.kind === 'mod_version_mismatch'
          ? exactVersionFixes.length || unknownVersionFixes.length
          : kick.kind !== 'mod_mismatch' || !existingInstallKeys.size || extraKickSlugs.length)
    );

    if (!crash?.found && !kick && !autoCandidates.length) {
      if (crashRes.status === 'rejected') {
        body.innerHTML = `<div class="notice notice-error">${icon('alert', 17)}<div>${esc(normalizeError(crashRes.reason))}</div></div>`;
        return;
      }
      if (subEl) subEl.textContent = `${exitPrefix}Проблем не обнаружено.`;
      body.innerHTML = `<div class="empty-block">${icon('check', 18)}<span>Логов ошибок нет, а папка <code>mods/</code> выглядит чистой.</span></div>`;
      return;
    }

    const kickCardCount = showKickCard
      ? kick.kind === 'mod_version_mismatch'
        ? exactVersionFixes.length + (unknownVersionFixes.length ? 1 : 0)
        : kick.kind === 'mod_mismatch'
          ? Math.max(1, extraKickSlugs.length)
          : 1
      : 0;
    const totalCards = crashIssues.length + kickCardCount + (autoCandidates.length ? 1 : 0);
    if (subEl) {
      subEl.textContent = crashIssues.length === 1 && crashIssues[0].id === 'unknown' && !kick && !autoCandidates.length
        ? `${exitPrefix}Точную причину автоматически определить не удалось.`
        : `${exitPrefix}Найдено проблем: ${totalCards}.`;
    }

    const installCount = crashIssues.filter((i) => i.fixKind === 'install_mod').length + extraKickSlugs.length + exactVersionFixes.length;
    const disableCount = crashIssues.filter((i) => i.fixKind === 'disable_mod').length;
    const cleanupStep = autoCandidates.length ? 1 : 0;
    const autoCount = installCount + disableCount + cleanupStep;

    const batchParts = [];
    if (installCount) batchParts.push(`доставит моды (${installCount})`);
    if (disableCount) batchParts.push(`отключит проблемные (${disableCount})`);
    if (autoCandidates.length) batchParts.push(`уберёт лишние (${autoCandidates.length})`);
    const batchDesc = batchParts.length
      ? `Helios ${batchParts.join(', ')} — всё обратимо.`
      : 'Применит все найденные исправления одним нажатием.';

    const batchBarHtml = autoCount >= 2
      ? `<div class="crash-batch-bar" data-crash-batch>
          <div class="crash-batch-text">${icon('zap', 16)}<div><strong>Найдено автоисправлений: ${autoCount}</strong><span>${esc(batchDesc)}</span></div></div>
          <button type="button" class="btn btn-primary btn-sm" data-batch-fix>${icon('zap', 13)} Исправить всё автоматически (${autoCount})</button>
        </div>`
      : '';

    const crashCardsHtml = crashIssues
      .map((issue) => {
        const sev = issue.severity === 'critical' ? 'is-critical' : issue.severity === 'warning' ? 'is-warning' : 'is-info';
        const ic = issue.severity === 'critical' ? 'alert' : issue.severity === 'warning' ? 'alert' : 'info';
        return `<article class="crash-issue ${sev}">
          <div class="crash-issue-icon">${icon(ic, 18)}</div>
          <div class="crash-issue-body">
            <h3>${esc(issue.title)}</h3>
            <p class="crash-summary">${esc(issue.summary)}</p>
            ${issue.detail ? `<p class="crash-detail">${esc(issue.detail)}</p>` : ''}
            ${issue.fixKind ? `<div class="crash-actions"><button type="button" class="btn btn-primary btn-sm" data-fix-kind="${esc(issue.fixKind)}" data-fix-payload="${esc(issue.fixPayload || '')}">${icon('zap', 13)} ${esc(issue.fixLabel || 'Исправить')}</button></div>` : ''}
          </div>
        </article>`;
      })
      .join('');

    let kickCardsHtml = '';
    if (showKickCard) {
      if (kick.kind === 'mod_version_mismatch') {
        const pinnedHtml = exactVersionFixes
          .map((vf) => `<article class="crash-issue is-critical">
            <div class="crash-issue-icon">${icon('alert', 18)}</div>
            <div class="crash-issue-body">
              <h3>Нужна версия ${esc(vf.targetVersion)} мода «${esc(vf.slug)}»</h3>
              <p class="crash-summary">На сервере установлена версия <strong>${esc(vf.targetVersion)}</strong> (найдено в <code>debug.log</code>), а в сборке стоит другая.</p>
              <p class="crash-detail">Helios скачает точную версию с Modrinth для ${esc(inst.loader)} ${esc(inst.versionId)} и перенесёт старый файл в отключённые.</p>
              <div class="crash-actions">
                <button type="button" class="btn btn-primary btn-sm" data-fix-kind="install_mod" data-fix-payload="${esc(vf.slug)}" data-fix-version="${esc(vf.targetVersion)}">${icon('zap', 13)} Поставить ${esc(vf.targetVersion)}</button>
                <button type="button" class="btn btn-ghost btn-sm" data-fix-kind="search_mod" data-fix-payload="${esc(vf.slug)}">${icon('search', 13)} Выбрать версию</button>
              </div>
            </div>
          </article>`)
          .join('');
        const unknownHtml = unknownVersionFixes.length
          ? `<article class="crash-issue is-warning">
            <div class="crash-issue-icon">${icon('server', 18)}</div>
            <div class="crash-issue-body">
              <h3>Не совпадают версии: ${esc(unknownVersionFixes.map((v) => v.slug).join(', '))}</h3>
              <p class="crash-summary">${esc(kick.detail || 'В latest.log не было точного номера версии.')}</p>
            </div>
          </article>`
          : '';
        kickCardsHtml = pinnedHtml + unknownHtml;
      } else if (kick.kind === 'mod_mismatch' && extraKickSlugs.length) {
        kickCardsHtml = extraKickSlugs
          .map((slug) => `<article class="crash-issue is-critical">
            <div class="crash-issue-icon">${icon('alert', 18)}</div>
            <div class="crash-issue-body">
              <h3>Сервер требует мод «${esc(slug)}»</h3>
              <p class="crash-summary">В свежем логе подключения не хватает мода <strong>${esc(slug)}</strong>.</p>
              <p class="crash-detail">Helios скачает подходящую версию для ${esc(inst.loader)} ${esc(inst.versionId)} вместе с зависимостями.</p>
              <div class="crash-actions"><button type="button" class="btn btn-primary btn-sm" data-fix-kind="install_mod" data-fix-payload="${esc(slug)}">${icon('zap', 13)} Поставить «${esc(slug)}»</button></div>
            </div>
          </article>`)
          .join('');
      } else {
        const linkedSrv = findLinkedServer(ctx, inst.id, kick.kind === 'dyn_ip' || kick.kind === 'aternos_redirect_hint');
        let extraUi = '';
        if (kick.kind === 'dyn_ip' && kick.suggestedAddress) {
          extraUi = `<div class="crash-actions">
            <button type="button" class="btn btn-primary btn-sm" data-kick-connect="${esc(kick.suggestedAddress)}">${icon('play', 13)} Войти через ${esc(kick.suggestedAddress)}</button>
            ${linkedSrv ? `<button type="button" class="btn btn-ghost btn-sm" data-kick-save-linked="${esc(kick.suggestedAddress)}">${icon('check', 13)} Запомнить адрес</button>` : ''}
          </div>`;
        } else if (kick.kind === 'aternos_redirect_hint') {
          extraUi = `<form class="aternos-paste-row" data-aternos-paste-form>
            <input class="input" data-aternos-paste-input maxlength="800" placeholder="spookfish.aternos.host:27552 или текст ошибки с экрана" autocomplete="off" spellcheck="false">
            <button type="submit" class="btn btn-primary btn-sm">${icon('play', 13)} Подключить</button>
          </form>`;
        } else if (kick.kind === 'auth') {
          extraUi = `<div class="crash-actions"><button type="button" class="btn btn-primary btn-sm" data-open-ms-auth>${icon('shield', 13)} Войти через Microsoft</button></div>`;
        } else if (kick.kind === 'offline' && linkedSrv) {
          extraUi = `<div class="crash-actions"><button type="button" class="btn btn-ghost btn-sm" data-open-srv-hub="${esc(linkedSrv.id)}">${icon('server', 13)} Открыть «${esc(linkedSrv.name)}»</button></div>`;
        }
        const sev = kick.kind === 'already_connected' ? 'is-info' : 'is-warning';
        kickCardsHtml = `<article class="crash-issue ${sev}">
          <div class="crash-issue-icon">${icon(kick.kind === 'already_connected' ? 'info' : 'server', 18)}</div>
          <div class="crash-issue-body">
            <h3>${esc(kick.title)}</h3>
            <p class="crash-summary">${esc(kick.summary)}</p>
            ${kick.detail ? `<p class="crash-detail">${esc(kick.detail)}</p>` : ''}
            ${extraUi}
          </div>
        </article>`;
      }
    }

    let cleanupCardHtml = '';
    if (autoCandidates.length) {
      const sampleNames = autoCandidates.slice(0, 4).map((c) => c.title || c.filename).join(', ');
      const more = autoCandidates.length > 4 ? ` и ещё ${autoCandidates.length - 4}` : '';
      cleanupCardHtml = `<article class="crash-issue is-warning">
        <div class="crash-issue-icon">${icon('sparkles', 18)}</div>
        <div class="crash-issue-body">
          <h3>Лишние или проблемные моды (${autoCandidates.length})</h3>
          <p class="crash-summary">Найдены битые файлы, дубликаты, чужие загрузчики или неиспользуемые библиотеки: <strong>${esc(sampleNames)}${esc(more)}</strong>.</p>
          <p class="crash-detail">Они безопасно перенесутся в <code>.helios/disabled_mods/</code> — вернуть можно в один клик.</p>
          <div class="crash-actions">
            <button type="button" class="btn btn-primary btn-sm" data-fix-kind="cleanup_auto">${icon('sparkles', 13)} Убрать автоматически (${autoCandidates.length})</button>
            <button type="button" class="btn btn-ghost btn-sm" data-open-cleanup-modal>${icon('layers', 13)} Выбрать вручную</button>
          </div>
        </div>
      </article>`;
    }

    const srcParts = [];
    if (crash?.found) srcParts.push(`${esc(crash.sourceName)} (${crash.sourceKind === 'crash-report' ? 'отчёт о вылете' : 'журнал запуска'})`);
    else if (kick) srcParts.push('latest.log (вход на сервер)');
    if (clean) srcParts.push('папка mods/');

    const excerpt = crash?.excerpt || kick?.excerpt || '';
    body.innerHTML = `
      <div class="crash-source">${icon('log', 14)} Источник: <strong>${srcParts.join(' · ')}</strong></div>
      ${batchBarHtml}
      <div class="crash-list">${crashCardsHtml}${kickCardsHtml}${cleanupCardHtml}</div>
      ${excerpt ? `<details class="crash-excerpt-wrap">
        <summary>Показать фрагмент лога</summary>
        <pre class="crash-excerpt">${esc(excerpt)}</pre>
      </details>` : ''}`;
  } catch (error) {
    if (!el.isConnected) return;
    body.innerHTML = `<div class="notice notice-error">${icon('alert', 17)}<div>${esc(normalizeError(error))}</div></div>`;
  }
}
