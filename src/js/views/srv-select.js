import { icon } from '../icons.js';
import { esc } from '../ui.js';

export function srvSelectHtml({
  id = '',
  name = '',
  options = [],
  value = '',
  placeholder = 'Выберите…',
  ariaLabel = '',
  compact = false,
  disabled = false,
  dataAttr = '',
}) {
  const strVal = String(value ?? '');
  const active = options.find((o) => String(o.value) === strVal) || options[0] || null;
  const display = active ? active.label : placeholder;
  const effectiveVal = active ? String(active.value) : strVal;
  const drawerId = `${id || name || 'srv-sel'}-drawer-${Math.random().toString(36).slice(2, 7)}`;

  return `<div class="style-picker srv-picker${compact ? ' is-compact' : ''}" data-srv-picker${disabled ? ' data-disabled="1"' : ''}>
    <input type="hidden"${id ? ` id="${esc(id)}"` : ''}${name ? ` name="${esc(name)}"` : ''}${dataAttr ? ` ${dataAttr}` : ''} value="${esc(effectiveVal)}">
    <button type="button" class="style-picker-btn" data-srv-picker-btn aria-expanded="false" aria-controls="${esc(drawerId)}"${ariaLabel ? ` aria-label="${esc(ariaLabel)}"` : ''}${disabled ? ' disabled' : ''}>
      <span class="style-picker-value" data-srv-picker-val>${esc(display)}</span>
      ${icon('chevronDown', 14)}
    </button>
    <div class="style-drawer" id="${esc(drawerId)}" data-srv-picker-drawer aria-hidden="true" inert>
      <div class="style-drawer-inner">
        <div class="style-options" role="listbox"${ariaLabel ? ` aria-label="${esc(ariaLabel)}"` : ''}>
          ${options
            .map((o) => {
              const ov = String(o.value);
              const isSel = ov === effectiveVal;
              return `<button type="button" class="style-option" data-srv-picker-opt="${esc(ov)}" data-srv-picker-label="${esc(o.label)}" role="option" aria-selected="${isSel ? 'true' : 'false'}" aria-pressed="${isSel ? 'true' : 'false'}">
                <span class="style-option-name">${esc(o.label)}</span>
                <span class="style-check" aria-hidden="true">${icon('check', 14)}</span>
              </button>`;
            })
            .join('')}
        </div>
      </div>
    </div>
  </div>`;
}

export function closeAllSrvPickers(scope = document, except = null) {
  scope.querySelectorAll('[data-srv-picker].is-open').forEach((p) => {
    if (p === except) return;
    p.classList.remove('is-open');
    const btn = p.querySelector('[data-srv-picker-btn]');
    const drawer = p.querySelector('[data-srv-picker-drawer]');
    btn?.setAttribute('aria-expanded', 'false');
    if (drawer) {
      drawer.setAttribute('aria-hidden', 'true');
      drawer.setAttribute('inert', '');
    }
  });
}

export function bindSrvSelects(root, onChange = null) {
  if (!root || root.dataset.srvPickerBound) return;
  root.dataset.srvPickerBound = '1';

  root.addEventListener('click', (event) => {
    const toggle = event.target.closest('[data-srv-picker-btn]');
    if (toggle) {
      event.preventDefault();
      event.stopPropagation();
      const picker = toggle.closest('[data-srv-picker]');
      if (!picker || picker.dataset.disabled === '1') return;
      const willOpen = !picker.classList.contains('is-open');
      closeAllSrvPickers(root, willOpen ? picker : null);
      picker.classList.toggle('is-open', willOpen);
      toggle.setAttribute('aria-expanded', willOpen ? 'true' : 'false');
      const drawer = picker.querySelector('[data-srv-picker-drawer]');
      if (drawer) {
        drawer.setAttribute('aria-hidden', willOpen ? 'false' : 'true');
        if (willOpen) drawer.removeAttribute('inert');
        else drawer.setAttribute('inert', '');
      }
      return;
    }

    const opt = event.target.closest('[data-srv-picker-opt]');
    if (opt) {
      event.preventDefault();
      event.stopPropagation();
      const picker = opt.closest('[data-srv-picker]');
      if (!picker) return;
      const val = opt.dataset.srvPickerOpt ?? '';
      const label = opt.dataset.srvPickerLabel ?? '';
      const input = picker.querySelector('input[type="hidden"]');
      const labelEl = picker.querySelector('[data-srv-picker-val]');
      const prev = input?.value ?? '';
      if (input) input.value = val;
      if (labelEl) labelEl.textContent = label;
      picker.querySelectorAll('[data-srv-picker-opt]').forEach((b) => {
        const active = b === opt;
        b.setAttribute('aria-selected', active ? 'true' : 'false');
        b.setAttribute('aria-pressed', active ? 'true' : 'false');
      });
      closeAllSrvPickers(root);
      if (input && val !== prev) {
        input.dispatchEvent(new Event('change', { bubbles: true }));
        onChange?.(input, val, label);
      }
      return;
    }

    if (!event.target.closest('[data-srv-picker]')) {
      closeAllSrvPickers(root);
    }
  });

  root.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && root.querySelector('[data-srv-picker].is-open')) {
      event.stopPropagation();
      closeAllSrvPickers(root);
    }
  });
}
