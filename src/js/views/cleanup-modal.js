import { icon } from '../icons.js';
import { esc, fmtBytes, fmtDate, plural, normalizeError } from '../ui.js';

const KIND_META = {
  corrupt: { label: 'Битый файл', cls: 'is-high' },
  wrong_loader: { label: 'Другой загрузчик', cls: 'is-high' },
  duplicate: { label: 'Дубликат', cls: 'is-high' },
  orphan_library: { label: 'Лишняя библиотека', cls: 'is-med' },
  not_on_server: { label: 'Нет на сервере', cls: 'is-low' },
  manual: { label: 'Отключён вручную', cls: 'is-low' },
};

function kindInfo(kind) {
  return KIND_META[kind] || { label: kind || 'Проверка', cls: 'is-low' };
}

export function openCleanupModal(ctx, instanceId, onChanged = null) {
  const inst = ctx.data?.instances?.find((i) => i.id === instanceId);
  if (!inst) return;

  let report = null;
  let activeTab = 'candidates';
  let selected = new Set();
  let busy = false;
  let closed = false;

  const modal = ctx.openModal({
    className: 'modal-wide cleanup-modal',
    labelledBy: 'cleanup-modal-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="cleanup-modal-title" class="modal-title">Очистка модов «${esc(inst.name)}»</h2>
          <p class="modal-sub">Ищем битые файлы, дубликаты, моды от другого загрузчика и неиспользуемые библиотеки. Всё безопасно переносится в отключённые — вернуть можно в один клик.</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <div class="modal-body" id="cleanup-body">
        <div class="empty-block">${icon('refresh', 17, 'spin')}<span>Анализируем папку <code>mods/</code> и зависимости…</span></div>
      </div>`,
    onClose: () => {
      closed = true;
    },
  });

  const el = modal.el;
  const body = el.querySelector('#cleanup-body');

  function selectedItems() {
    if (!report?.candidates) return [];
    return report.candidates.filter((c) => selected.has(c.filename));
  }

  function selectedBytes() {
    return selectedItems().reduce((sum, c) => sum + (Number(c.fileSize) || 0), 0);
  }

  function renderBody() {
    if (closed || !body) return;
    if (!report) return;

    const candidates = report.candidates || [];
    const disabled = report.disabledMods || [];
    const selList = selectedItems();
    const selSize = selectedBytes();

    const summary = `<div class="cleanup-metrics">
      <div class="cleanup-metric${candidates.length ? ' is-warn' : ' is-ok'}"><span>К уборке</span><strong>${candidates.length}</strong></div>
      <div class="cleanup-metric"><span>Освободится</span><strong>${selList.length ? esc(fmtBytes(selSize)) : '0 Б'}</strong></div>
      <div class="cleanup-metric"><span>Модов в сборке</span><strong>${report.totalMods}</strong></div>
      <div class="cleanup-metric"><span>В отключённых</span><strong>${disabled.length}</strong></div>
    </div>`;

    const tabs = `<div class="cleanup-tabs-row">
      <div class="subtabs" role="tablist" aria-label="Разделы очистки">
        <button type="button" class="subtab${activeTab === 'candidates' ? ' active' : ''}" role="tab" aria-selected="${activeTab === 'candidates'}" data-cl-tab="candidates">К уборке${candidates.length ? ` <span class="count">${candidates.length}</span>` : ''}</button>
        <button type="button" class="subtab${activeTab === 'disabled' ? ' active' : ''}" role="tab" aria-selected="${activeTab === 'disabled'}" data-cl-tab="disabled">Отключённые${disabled.length ? ` <span class="count">${disabled.length}</span>` : ''}</button>
      </div>
      <button type="button" class="btn btn-quiet btn-sm" data-cl-rescan ${busy ? 'disabled' : ''}>${busy ? icon('refresh', 13, 'spin') : icon('refresh', 13)} Перепроверить</button>
    </div>`;

    let content = '';
    if (activeTab === 'candidates') {
      if (!candidates.length) {
        content = `<div class="cleanup-clean">
          ${icon('check', 22)}
          <div>
            <strong>Папка модов чистая</strong>
            <p>Битых файлов, дубликатов, чужих загрузчиков и лишних библиотек не найдено.${report.usedModrinth ? ' Зависимости сверены с Modrinth.' : ' Проверка прошла локально.'}</p>
          </div>
        </div>`;
      } else {
        const allChecked = candidates.length > 0 && candidates.every((c) => selected.has(c.filename));
        content = `<div class="cleanup-list-head">
          <span>${report.usedModrinth ? 'Локальный разбор + граф зависимостей Modrinth' : 'Локальный разбор JAR (Modrinth недоступен)'}${report.serverManifestName ? ` · сервер «${esc(report.serverManifestName)}»` : ''}</span>
          <button type="button" class="link-btn" data-cl-toggle-all>${allChecked ? 'Снять все' : 'Выбрать все'}</button>
        </div>
        <div class="cleanup-list">
          ${candidates
            .map((c) => {
              const ki = kindInfo(c.kind);
              const checked = selected.has(c.filename);
              return `<label class="cleanup-row${checked ? ' is-checked' : ''}">
                <input type="checkbox" data-cl-check="${esc(c.filename)}"${checked ? ' checked' : ''}${busy ? ' disabled' : ''}>
                <div class="cleanup-row-body">
                  <div class="cleanup-row-top">
                    <strong>${esc(c.title || c.filename)}</strong>
                    <span class="cleanup-tag ${ki.cls}">${esc(ki.label)}</span>
                    <span class="cleanup-size">${esc(fmtBytes(c.fileSize))}</span>
                  </div>
                  <div class="cleanup-reason">${esc(c.reason)}</div>
                  <div class="cleanup-file">${esc(c.filename)}${c.version ? ` · v${esc(c.version)}` : ''}</div>
                </div>
              </label>`;
            })
            .join('')}
        </div>`;
      }
    } else if (!disabled.length) {
      content = `<div class="empty-block">${icon('archive', 18)}<span>Отключённых модов нет. Всё, что убирает очистка, попадает сюда для возврата в один клик.</span></div>`;
    } else {
      content = `<div class="cleanup-list-head">
        <span>Папка <code>.helios/disabled_mods/</code></span>
        <button type="button" class="link-btn" data-cl-purge-all style="color:var(--danger)"${busy ? ' disabled' : ''}>Удалить все навсегда</button>
      </div>
      <div class="cleanup-list">
        ${disabled
          .map((d) => {
            const ki = kindInfo(d.kind);
            return `<div class="cleanup-row is-disabled-item">
              <div class="cleanup-row-body">
                <div class="cleanup-row-top">
                  <strong>${esc(d.title || d.originalName)}</strong>
                  <span class="cleanup-tag ${ki.cls}">${esc(ki.label)}</span>
                  <span class="cleanup-size">${esc(fmtBytes(d.fileSize))}</span>
                </div>
                <div class="cleanup-reason">${esc(d.reason)}${d.disabledAt ? ` · ${esc(fmtDate(d.disabledAt, { time: true }))}` : ''}</div>
                <div class="cleanup-file">${esc(d.originalName)}</div>
              </div>
              <div class="cleanup-row-actions">
                <button type="button" class="btn btn-ghost btn-sm" data-cl-restore="${esc(d.storedName)}"${busy ? ' disabled' : ''}>${icon('undo', 13)} Вернуть</button>
                <button type="button" class="icon-btn" data-cl-delete="${esc(d.storedName)}" title="Удалить навсегда"${busy ? ' disabled' : ''}>${icon('trash', 13)}</button>
              </div>
            </div>`;
          })
          .join('')}
      </div>`;
    }

    const footer = activeTab === 'candidates'
      ? `<footer class="modal-foot">
          <button type="button" class="btn btn-quiet" data-close>Закрыть</button>
          <button type="button" class="btn btn-primary" data-cl-apply ${!selList.length || busy ? 'disabled' : ''}>${busy ? icon('refresh', 14, 'spin') : icon('sparkles', 14)} ${selList.length ? `Убрать выбранные (${selList.length} · ${fmtBytes(selSize)})` : 'Нечего убирать'}</button>
        </footer>`
      : `<footer class="modal-foot">
          <button type="button" class="btn btn-quiet" data-close>Закрыть</button>
        </footer>`;

    body.innerHTML = `${summary}${tabs}${content}${footer}`;
  }

  async function scan(preserveTab = false) {
    busy = true;
    if (report) renderBody();
    try {
      const next = await ctx.api.invoke('cleanup_scan_mods', { instanceId });
      if (closed) return;
      report = next;
      selected = new Set((next.candidates || []).filter((c) => c.autoSelected).map((c) => c.filename));
      if (!preserveTab) {
        activeTab = (next.candidates || []).length ? 'candidates' : (next.disabledMods || []).length ? 'disabled' : 'candidates';
      }
    } catch (err) {
      if (closed) return;
      body.innerHTML = `<div class="notice notice-error">${icon('alert', 17)}<div>${esc(normalizeError(err))}</div></div>
        <footer class="modal-foot"><button type="button" class="btn btn-quiet" data-close>Закрыть</button></footer>`;
      return;
    } finally {
      busy = false;
    }
    renderBody();
  }

  el.addEventListener('change', (event) => {
    const chk = event.target.closest('[data-cl-check]');
    if (!chk) return;
    const fname = chk.dataset.clCheck;
    if (chk.checked) selected.add(fname);
    else selected.delete(fname);
    renderBody();
  });

  el.addEventListener('click', async (event) => {
    const btn = event.target.closest('button');
    if (!btn || !report) return;

    if (btn.matches('[data-cl-tab]')) {
      activeTab = btn.dataset.clTab;
      renderBody();
      return;
    }
    if (btn.matches('[data-cl-rescan]')) {
      void scan(true);
      return;
    }
    if (btn.matches('[data-cl-toggle-all]')) {
      const cands = report.candidates || [];
      const allOn = cands.length > 0 && cands.every((c) => selected.has(c.filename));
      selected = allOn ? new Set() : new Set(cands.map((c) => c.filename));
      renderBody();
      return;
    }
    if (btn.matches('[data-cl-apply]')) {
      const items = selectedItems().map((c) => ({
        filename: c.filename,
        title: c.title,
        kind: c.kind,
        reason: c.reason,
      }));
      if (!items.length) return;
      busy = true;
      renderBody();
      try {
        const res = await ctx.api.invoke('cleanup_apply_mods', { instanceId, items });
        ctx.state.installedMods.set(instanceId, res.mods || []);
        ctx.notifyModsChanged(instanceId, res.mods || []);
        onChanged?.(res.mods || []);
        const parts = [];
        if (res.disabledCount) parts.push(`отключено: ${res.disabledCount}`);
        if (res.deletedParts) parts.push(`удалено .part: ${res.deletedParts}`);
        ctx.toast(`Очистка выполнена (${parts.join(', ') || 'готово'}, освобождено ${fmtBytes(res.freedBytes)}). Отключённые моды можно вернуть во вкладке «Отключённые».`, 'success', 5600);
        await scan(true);
      } catch (err) {
        ctx.toast(normalizeError(err), 'error', 6500);
        busy = false;
        renderBody();
      }
      return;
    }
    if (btn.matches('[data-cl-restore]')) {
      const storedName = btn.dataset.clRestore;
      busy = true;
      renderBody();
      try {
        const res = await ctx.api.invoke('cleanup_restore_mod', { instanceId, storedName });
        ctx.state.installedMods.set(instanceId, res.mods || []);
        ctx.notifyModsChanged(instanceId, res.mods || []);
        onChanged?.(res.mods || []);
        ctx.toast('Мод возвращён в сборку.', 'success', 3200);
        await scan(true);
      } catch (err) {
        ctx.toast(normalizeError(err), 'error', 6000);
        busy = false;
        renderBody();
      }
      return;
    }
    if (btn.matches('[data-cl-delete]')) {
      const storedName = btn.dataset.clDelete;
      const ok = await ctx.confirmDialog({
        title: 'Удалить отключённый мод навсегда?',
        message: `Файл «${storedName}» будет удалён без возможности восстановления.`,
        confirmText: 'Удалить навсегда',
        danger: true,
      });
      if (!ok) return;
      busy = true;
      renderBody();
      try {
        const nextDisabled = await ctx.api.invoke('cleanup_delete_disabled', { instanceId, storedNames: [storedName] });
        report.disabledMods = nextDisabled;
        ctx.toast('Файл удалён навсегда.', 'info', 2800);
      } catch (err) {
        ctx.toast(normalizeError(err), 'error');
      } finally {
        busy = false;
        renderBody();
      }
      return;
    }
    if (btn.matches('[data-cl-purge-all]')) {
      const names = (report.disabledMods || []).map((d) => d.storedName);
      if (!names.length) return;
      const ok = await ctx.confirmDialog({
        title: `Удалить ${names.length} ${plural(names.length, ['файл', 'файла', 'файлов'])} навсегда?`,
        message: 'Все отключённые моды из папки .helios/disabled_mods/ будут безвозвратно удалены.',
        confirmText: 'Очистить всё',
        danger: true,
      });
      if (!ok) return;
      busy = true;
      renderBody();
      try {
        const nextDisabled = await ctx.api.invoke('cleanup_delete_disabled', { instanceId, storedNames: names });
        report.disabledMods = nextDisabled;
        ctx.toast('Отключённые моды удалены.', 'info', 3000);
      } catch (err) {
        ctx.toast(normalizeError(err), 'error');
      } finally {
        busy = false;
        renderBody();
      }
    }
  });

  void scan(false);
}
