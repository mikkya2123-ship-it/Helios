import { icon } from '../icons.js';
import { esc, normalizeError } from '../ui.js';
import { openModal } from '../modals.js';

export function openServerModal(ctx, existing = null, onSaved = null) {
  const instances = ctx.data.instances || [];
  const modal = openModal({
    className: 'modal-sm',
    labelledBy: 'server-modal-title',
    html: `<header class="modal-head">
        <div>
          <h2 id="server-modal-title" class="modal-title">${existing ? 'Редактировать сервер' : 'Добавить сервер'}</h2>
          <p class="modal-sub">Helios проверит онлайн и пинг, а по клику сразу подключит игру.</p>
        </div>
        <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
      </header>
      <form class="modal-body" novalidate>
        <div class="field">
          <label class="field-label" for="srv-name">Название</label>
          <input class="input" id="srv-name" maxlength="48" placeholder="Например, Наш SMP" value="${esc(existing?.name || '')}" data-autofocus>
        </div>
        <div class="field">
          <label class="field-label" for="srv-addr">Адрес сервера</label>
          <input class="input" id="srv-addr" maxlength="253" placeholder="play.example.com или 127.0.0.1:25565" value="${esc(existing?.address || '')}" spellcheck="false" autocomplete="off">
          <p class="field-hint">Порт 25565 можно не указывать.</p>
        </div>
        <div class="field">
          <label class="field-label" for="srv-inst">Сборка для входа <span class="optional">необязательно</span></label>
          <div class="select-wrap">
            <select class="select" id="srv-inst">
              <option value="">Активная сборка</option>
              ${instances.map((i) => `<option value="${esc(i.id)}"${existing?.instanceId === i.id ? ' selected' : ''}>${esc(i.name)} · ${esc(i.versionId)}</option>`).join('')}
            </select>
            ${icon('chevronDown', 15)}
          </div>
        </div>
        <p class="field-error" data-form-error hidden></p>
        <footer class="modal-foot">
          <button type="button" class="btn btn-quiet" data-close>Отмена</button>
          <button type="submit" class="btn btn-primary" data-submit>${icon('check', 15)} ${existing ? 'Сохранить' : 'Добавить'}</button>
        </footer>
      </form>`,
  });

  const el = modal.el;
  el.querySelector('form').addEventListener('submit', async (event) => {
    event.preventDefault();
    const errEl = el.querySelector('[data-form-error]');
    errEl.hidden = true;
    const name = el.querySelector('#srv-name').value.trim();
    const address = el.querySelector('#srv-addr').value.trim();
    const instanceId = el.querySelector('#srv-inst').value || null;
    if (!name) {
      errEl.textContent = 'Введите название сервера.';
      errEl.hidden = false;
      return;
    }
    if (!address) {
      errEl.textContent = 'Введите адрес сервера.';
      errEl.hidden = false;
      return;
    }
    const submit = el.querySelector('[data-submit]');
    submit.disabled = true;
    try {
      const data = await ctx.api.invoke('save_server', {
        id: existing?.id || null,
        name,
        address,
        instanceId,
      });
      ctx.applyBootstrap(data);
      ctx.closeModal();
      ctx.toast(existing ? 'Сервер обновлён.' : `Сервер «${name}» добавлен.`, 'success', 3000);
      onSaved?.(address);
    } catch (error) {
      errEl.textContent = normalizeError(error);
      errEl.hidden = false;
      submit.disabled = false;
    }
  });
}
