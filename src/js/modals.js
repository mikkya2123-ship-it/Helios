import { icon } from './icons.js';
import { esc } from './ui.js';

let activeModal = null;
let activeDrawer = null;

function focusables(container) {
  return [...container.querySelectorAll('a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])')].filter(
    (el) => el.offsetParent !== null || el === document.activeElement
  );
}

function trapKeydown(container, onEscape, isTopmost) {
  return (event) => {
    if (isTopmost && !isTopmost()) return;
    if (event.key === 'Escape') {
      event.stopPropagation();
      onEscape?.();
      return;
    }
    if (event.key !== 'Tab') return;
    const nodes = focusables(container);
    if (!nodes.length) {
      event.preventDefault();
      return;
    }
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  };
}

function lockScroll(locked) {
  document.documentElement.classList.toggle('has-overlay', locked);
}

export function openModal({ html, className = '', labelledBy = 'modal-title', onClose, onMount, locked = false }) {
  if (activeModal) activeModal.close(true);
  const root = document.getElementById('modal-root');
  const previous = document.activeElement;
  const overlay = document.createElement('div');
  overlay.className = 'overlay';
  overlay.innerHTML = `<div class="modal ${esc(className)}" role="dialog" aria-modal="true" aria-labelledby="${esc(labelledBy)}">${html}</div>`;
  root.appendChild(overlay);
  const modal = overlay.firstElementChild;
  let closed = false;
  let isLocked = locked;
  const requestClose = () => {
    if (isLocked) return;
    close();
  };
  const keyHandler = trapKeydown(modal, requestClose, () => activeModal?.overlay === overlay);
  const close = (immediate = false) => {
    if (closed) return;
    closed = true;
    document.removeEventListener('keydown', keyHandler, true);
    overlay.classList.add('closing');
    const finish = () => {
      overlay.remove();
      if (activeModal?.overlay === overlay) activeModal = null;
      if (!activeDrawer) lockScroll(false);
      try {
        previous?.focus?.({ preventScroll: true });
      } catch {}
      onClose?.();
    };
    if (immediate) finish();
    else setTimeout(finish, 170);
  };
  overlay.addEventListener('mousedown', (e) => {
    if (e.target === overlay) requestClose();
  });
  modal.addEventListener('click', (e) => {
    if (e.target.closest('[data-close]')) {
      e.preventDefault();
      requestClose();
    }
  });
  document.addEventListener('keydown', keyHandler, true);
  lockScroll(true);
  const api = {
    el: modal,
    overlay,
    close,
    setLocked(value) {
      isLocked = value;
    },
  };
  activeModal = api;
  onMount?.(modal, api);
  requestAnimationFrame(() => {
    const focusTarget = modal.querySelector('[data-autofocus]') || focusables(modal)[0];
    focusTarget?.focus?.({ preventScroll: true });
  });
  return api;
}

export function closeActiveModal() {
  activeModal?.close();
}

export function openDrawer({ html, labelledBy = 'drawer-title', onClose, onMount }) {
  if (activeDrawer) activeDrawer.close(true);
  const root = document.getElementById('modal-root');
  const previous = document.activeElement;
  const overlay = document.createElement('div');
  overlay.className = 'overlay drawer-overlay';
  overlay.innerHTML = `<aside class="drawer" role="dialog" aria-modal="true" aria-labelledby="${esc(labelledBy)}">${html}</aside>`;
  root.appendChild(overlay);
  const drawer = overlay.querySelector('.drawer');
  let closed = false;
  const keyHandler = trapKeydown(drawer, () => close(), () => !activeModal && activeDrawer?.overlay === overlay);
  const close = (immediate = false) => {
    if (closed) return;
    closed = true;
    document.removeEventListener('keydown', keyHandler, true);
    overlay.classList.add('closing');
    const finish = () => {
      overlay.remove();
      if (activeDrawer?.overlay === overlay) activeDrawer = null;
      if (!activeModal) lockScroll(false);
      try {
        previous?.focus?.({ preventScroll: true });
      } catch {}
      onClose?.();
    };
    if (immediate) finish();
    else setTimeout(finish, 200);
  };
  overlay.addEventListener('mousedown', (e) => {
    if (e.target === overlay) close();
  });
  drawer.addEventListener('click', (e) => {
    if (e.target.closest('[data-close]')) {
      e.preventDefault();
      close();
    }
  });
  document.addEventListener('keydown', keyHandler, true);
  lockScroll(true);
  const api = { el: drawer, overlay, close };
  activeDrawer = api;
  onMount?.(drawer, api);
  requestAnimationFrame(() => {
    const focusTarget = drawer.querySelector('[data-autofocus]') || drawer.querySelector('[data-close]') || focusables(drawer)[0];
    focusTarget?.focus?.({ preventScroll: true });
  });
  return api;
}

export function closeActiveDrawer() {
  activeDrawer?.close();
}

export function modalHeader({ title, subtitle = '', id = 'modal-title' } = {}) {
  return `<header class="modal-head">
    <div>
      <h2 id="${esc(id)}" class="modal-title">${escapeHtml(title)}</h2>
      ${subtitle ? `<p class="modal-sub">${escapeHtml(subtitle)}</p>` : ''}
    </div>
    <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
  </header>`;
}

function escapeHtml(value) {
  return String(value ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

export function confirmDialog({
  title,
  message,
  confirmText = 'Подтвердить',
  cancelText = 'Отмена',
  danger = false,
}) {
  return new Promise((resolve) => {
    let settled = false;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      resolve(value);
    };
    const modal = openModal({
      className: 'modal-confirm',
      onClose: () => finish(false),
      onMount(el, ctl) {
        el.querySelector('[data-confirm]')?.addEventListener('click', () => {
          finish(true);
          ctl.close();
        });
        el.querySelector('[data-cancel]')?.addEventListener('click', () => {
          finish(false);
          ctl.close();
        });
      },
      html: `
        <header class="modal-head">
          <div>
            <h2 id="modal-title" class="modal-title">${escapeHtml(title)}</h2>
          </div>
          <button type="button" class="icon-btn" data-close aria-label="Закрыть">${icon('x', 17)}</button>
        </header>
        <div class="modal-body"><p class="confirm-text">${escapeHtml(message)}</p></div>
        <footer class="modal-foot">
          <button type="button" class="btn btn-ghost" data-cancel>${escapeHtml(cancelText)}</button>
          <button type="button" class="btn ${danger ? 'btn-danger' : 'btn-primary'}" data-confirm ${danger ? 'data-autofocus' : ''}>${escapeHtml(confirmText)}</button>
        </footer>`,
    });
    void modal;
  });
}
