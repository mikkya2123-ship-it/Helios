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
          <p class="modal-sub">${exitCode !== null && exitCode !== undefined ? `Игра завершилась с кодом ${esc(exitCode)}. ` : ''}Проверяем свежий лог и отчёты о сбоях…</p>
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

    if (kind === 'install_mod') {
      const orig = fixBtn.innerHTML;
      fixBtn.disabled = true;
      fixBtn.innerHTML = `${icon('refresh', 13, 'spin')} Устанавливаем «${esc(payload)}»…`;
      try {
        const res = await ctx.api.invoke('auto_install_missing_mod', {
          instanceId: inst.id,
          slug: payload,
          taskId: `autofix-${Date.now()}`,
        });
        const list = Array.isArray(res?.mods) ? res.mods : [];
        ctx.state.installedMods.set(inst.id, list);
        ctx.notifyModsChanged(inst.id, list);
        const installedNames = Array.isArray(res?.installed) && res.installed.length ? res.installed.join(', ') : payload;
        const card = fixBtn.closest('.crash-issue');
        if (card) {
          card.className = 'crash-issue is-fixed';
          card.innerHTML = `<div class="crash-issue-icon">${icon('check', 18)}</div>
            <div class="crash-issue-body">
              <h3>Исправлено автоматически!</h3>
              <p class="crash-summary">Установлено: <strong>${esc(installedNames)}</strong>. Можно запускать игру снова.</p>
              <div class="crash-actions">
                <button type="button" class="btn btn-primary btn-sm" data-relaunch-after-fix>${icon('play', 13)} Запустить игру</button>
              </div>
            </div>`;
        }
        ctx.toast(`Установлено: ${installedNames}.`, 'success', 5200);
      } catch (error) {
        if (fixBtn.isConnected) {
          fixBtn.disabled = false;
          fixBtn.innerHTML = `${icon('search', 13)} Найти «${esc(payload)}» вручную`;
          fixBtn.dataset.fixKind = 'search_mod';
        }
        ctx.toast(`Не удалось поставить автоматически: ${normalizeError(error)}`, 'error', 6500);
        void orig;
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
      body.innerHTML = `<div class="empty-block">${icon('info', 18)}<span>Логов и отчётов о сбоях пока нет. Попробуйте запустить игру хотя бы один раз.</span></div>`;
      return;
    }
    const issuesHtml = (res.issues || [])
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
