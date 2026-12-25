import { icon } from '../icons.js';
import { esc, normalizeError } from '../ui.js';
import { openModal } from '../modals.js';

export async function openCrashModal(ctx, instanceId, exitCode = null) {
  const inst = ctx.data.instances.find((i) => i.id === instanceId);
  if (!inst) return;

  const modal = openModal({
    className: 'modal-wide modal-crash',
    labelledBy: 'crash-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="crash-title" class="modal-title">Разбор запуска «${esc(inst.name)}»</h2>
          <p class="modal-sub" data-crash-sub>${exitCode !== null && exitCode !== undefined ? `Игра завершилась с кодом ${esc(exitCode)}. ` : ''}Проверяем свежий лог и отчёты о сбоях…</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body" data-crash-body>
        <div class="empty-block">${icon('refresh', 18, 'spin')}<span>Анализируем логи простым языком…</span></div>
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

  const refreshBatchBar = () => {
    const bar = body.querySelector('[data-crash-batch]');
    if (!bar || bar.dataset.running === '1') return;
    const remaining = body.querySelectorAll('[data-fix-kind="install_mod"], [data-fix-kind="disable_mod"]').length;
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
      fixBtn.disabled = true;
      fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} Устанавливаем «${esc(payload)}»…`;
      try {
        const res = await ctx.api.invoke('auto_install_missing_mod', {
          instanceId: inst.id,
          slug: payload,
          taskId: `autofix-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        });
        updateModsCache(res?.mods);
        const installedNames = Array.isArray(res?.installed) && res.installed.length ? res.installed.join(', ') : payload;
        markCardFixed(card, 'Исправлено автоматически', `Установлено: <strong>${esc(installedNames)}</strong>. Зависимости тоже проверены.`, { showRelaunch: !hasBatchBar });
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

    return { ok: false, error: 'unsupported' };
  };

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

    const batchBtn = event.target.closest('[data-batch-fix]');
    if (batchBtn) {
      const bar = batchBtn.closest('[data-crash-batch]');
      const targets = [...body.querySelectorAll('[data-fix-kind="install_mod"], [data-fix-kind="disable_mod"]')];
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
          bar.innerHTML = `<div class="crash-batch-text">${icon('alert', 16)}<div><strong>Исправлено ${fixed} из ${targets.length}</strong><span>Остальные проблемы отмечены ниже — их можно найти вручную.</span></div></div>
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

    if (kind === 'install_mod' || kind === 'disable_mod') {
      modal.setLocked?.(true);
      try {
        await runSingleFix(fixBtn);
      } finally {
        modal.setLocked?.(false);
        refreshBatchBar();
      }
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
    const res = await ctx.api.invoke('analyze_crash', { instanceId: inst.id });
    if (!el.isConnected) return;
    if (!res.found) {
      if (subEl) subEl.textContent = `${exitPrefix}Свежих логов пока нет.`;
      body.innerHTML = `<div class="empty-block">${icon('info', 18)}<span>Логов и отчётов о сбоях пока нет. Попробуйте запустить игру хотя бы один раз.</span></div>`;
      return;
    }
    const issues = res.issues || [];
    if (subEl) {
      subEl.textContent = issues.length === 1 && issues[0].id === 'unknown'
        ? `${exitPrefix}Точную причину автоматически определить не удалось.`
        : `${exitPrefix}Найдено проблем: ${issues.length}.`;
    }
    const autoCount = issues.filter((i) => i.fixKind === 'install_mod' || i.fixKind === 'disable_mod').length;
    const installCount = issues.filter((i) => i.fixKind === 'install_mod').length;
    const disableCount = issues.filter((i) => i.fixKind === 'disable_mod').length;
    const batchDesc = installCount && disableCount
      ? 'Доставит недостающие моды и безопасно отключит битые/дубликаты.'
      : disableCount
        ? 'Перенесёт проблемные файлы в .helios/disabled_mods (можно вернуть).'
        : 'Найдёт и поставит недостающие моды вместе с зависимостями.';

    const batchBarHtml = autoCount >= 2
      ? `<div class="crash-batch-bar" data-crash-batch>
          <div class="crash-batch-text">${icon('zap', 16)}<div><strong>Найдено автоисправлений: ${autoCount}</strong><span>${esc(batchDesc)}</span></div></div>
          <button type="button" class="btn btn-primary btn-sm" data-batch-fix>${icon('zap', 13)} Исправить всё автоматически (${autoCount})</button>
        </div>`
      : '';

    const issuesHtml = issues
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

    body.innerHTML = `
      <div class="crash-source">${icon('log', 14)} Источник: <strong>${esc(res.sourceName)}</strong> (${res.sourceKind === 'crash-report' ? 'отчёт о вылете' : 'журнал запуска'})</div>
      ${batchBarHtml}
      <div class="crash-list">${issuesHtml}</div>
      ${res.excerpt ? `<details class="crash-excerpt-wrap">
        <summary>Показать фрагмент лога</summary>
        <pre class="crash-excerpt">${esc(res.excerpt)}</pre>
      </details>` : ''}`;
  } catch (error) {
    if (!el.isConnected) return;
    body.innerHTML = `<div class="notice notice-error">${icon('alert', 17)}<div>${esc(normalizeError(error))}</div></div>`;
  }
}
