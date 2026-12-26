import { icon } from './icons.js';

export function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

export function safeHttpsUrl(value) {
  if (typeof value !== 'string') return '';
  const trimmed = value.trim();
  if (!trimmed.startsWith('https://') || trimmed.length > 2000 || /[\s\u0000-\u001f"]/.test(trimmed)) return '';
  try {
    const u = new URL(trimmed);
    return u.protocol === 'https:' ? trimmed : '';
  } catch {
    return '';
  }
}

export function safeImgUrl(value) {
  if (typeof value !== 'string') return '';
  const trimmed = value.trim();
  if (/^data:image\/(?:png|jpeg|webp);base64,[A-Za-z0-9+/=\s]+$/.test(trimmed) && trimmed.length <= 600_000) {
    return trimmed;
  }
  return safeHttpsUrl(trimmed);
}

export function javaMajorFor(versionId) {
  const id = String(versionId || '');
  if (/^26\./.test(id)) return 25;
  const m = /^1\.(\d+)(?:\.(\d+))?/.exec(id);
  if (!m) return 21;
  const minor = Number(m[1]);
  const patch = Number(m[2] || 0);
  if (minor > 20 || (minor === 20 && patch >= 5)) return 21;
  if (minor >= 17) return 17;
  return 8;
}

export function syncRangeTrack(input) {
  if (!input) return;
  const min = Number(input.min) || 0;
  const max = Number(input.max) || 100;
  const val = Math.min(max, Math.max(min, Number(input.value) || min));
  const frac = max > min ? (val - min) / (max - min) : 0;
  input.style.setProperty('--range-frac', frac.toFixed(4));
  input.style.setProperty('--range-pct', `${(frac * 100).toFixed(2)}%`);
}

export function fmtNum(n) {
  const value = Number(n) || 0;
  if (value < 1000) return String(value);
  return new Intl.NumberFormat('ru-RU', { notation: 'compact', maximumFractionDigits: 1 }).format(value);
}

export function fmtFullNum(n) {
  return new Intl.NumberFormat('ru-RU').format(Number(n) || 0);
}

const MONTHS_GEN = ['января', 'февраля', 'марта', 'апреля', 'мая', 'июня', 'июля', 'августа', 'сентября', 'октября', 'ноября', 'декабря'];

export function fmtDate(iso, opts = {}) {
  if (!iso) return '-';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '-';
  const base = `${d.getDate()} ${MONTHS_GEN[d.getMonth()]} ${d.getFullYear()}`;
  if (!opts.time) return base;
  return `${base}, ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

export function fmtShortDate(iso) {
  if (!iso) return '-';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '-';
  return `${String(d.getDate()).padStart(2, '0')}.${String(d.getMonth() + 1).padStart(2, '0')}.${d.getFullYear()}`;
}

export function fmtRelative(iso) {
  if (!iso) return 'ещё не запускался';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return 'ещё не запускался';
  const now = new Date();
  const startOfDay = (x) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diffDays = Math.round((startOfDay(now) - startOfDay(d)) / 86400000);
  if (diffDays <= 0) return `сегодня, ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  if (diffDays === 1) return `вчера, ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  if (diffDays < 7) return `${diffDays} ${plural(diffDays, ['день', 'дня', 'дней'])} назад`;
  return fmtDate(iso);
}

export function fmtPlaytime(secs) {
  const value = Number(secs) || 0;
  if (value <= 0) return '-';
  const hours = Math.floor(value / 3600);
  const minutes = Math.round((value % 3600) / 60);
  if (!hours) return `${minutes} мин`;
  return minutes ? `${hours} ч ${minutes} мин` : `${hours} ч`;
}

export function fmtBytes(bytes) {
  const value = Number(bytes) || 0;
  if (value < 1024) return `${value} Б`;
  if (value < 1024 * 1024) return `${Math.round(value / 1024)} КБ`;
  if (value < 1024 * 1024 * 1024) return `${(value / 1048576).toFixed(value < 10485760 ? 1 : 0)} МБ`;
  return `${(value / 1073741824).toFixed(1)} ГБ`;
}

export function plural(n, forms) {
  const value = Math.abs(Number(n)) % 100;
  const last = value % 10;
  if (value > 10 && value < 20) return forms[2];
  if (last > 1 && last < 5) return forms[1];
  if (last === 1) return forms[0];
  return forms[2];
}

export function loaderLabel(loader) {
  return ({ vanilla: 'Vanilla', fabric: 'Fabric', quilt: 'Quilt', forge: 'Forge', neoforge: 'NeoForge' }[loader] || 'Vanilla');
}

export function versionTypeLabel(type) {
  return ({ release: 'Релиз', snapshot: 'Снапшот', old_beta: 'Бета', old_alpha: 'Альфа' }[type] || type || 'Версия');
}

export function projectTypeLabel(type) {
  return ({ mod: 'Мод', modpack: 'Модпак', shader: 'Шейдер', resourcepack: 'Ресурспак', datapack: 'Датапак' }[type] || type);
}

export function projectTypePlural(type) {
  return ({ mod: 'Моды', modpack: 'Модпаки', shader: 'Шейдеры', resourcepack: 'Ресурспаки', datapack: 'Датапаки' }[type] || type);
}

function compareMcVersionsDesc(a, b) {
  const pa = String(a).split(/[^0-9]+/).filter(Boolean).map(Number);
  const pb = String(b).split(/[^0-9]+/).filter(Boolean).map(Number);
  const len = Math.max(pa.length, pb.length);
  for (let i = 0; i < len; i++) {
    const diff = (pb[i] || 0) - (pa[i] || 0);
    if (diff !== 0) return diff;
  }
  return String(b).localeCompare(String(a));
}

export function formatGameVersionList(versions = []) {
  if (!versions.length) return '';
  const sorted = [...versions].sort(compareMcVersionsDesc);
  return sorted.slice(0, 2).join(', ') + (sorted.length > 2 ? ` +${sorted.length - 2}` : '');
}

export function avatarLetter(name) {
  const clean = String(name || '?').trim();
  return clean ? clean[0].toUpperCase() : '?';
}

export function normalizeError(error) {
  if (!error) return 'Неизвестная ошибка';
  if (typeof error === 'string') return error;
  if (error.message) return error.message;
  return String(error);
}

export function toast(message, type = 'info', timeout = 4600) {
  const root = document.getElementById('toast-root');
  if (!root) return;
  while (root.children.length >= 4) root.firstElementChild?.remove();
  const el = document.createElement('div');
  el.className = `toast toast-${type}`;
  el.setAttribute('role', type === 'error' ? 'alert' : 'status');
  const ic = type === 'error' ? 'alert' : type === 'success' ? 'check' : 'info';
  el.innerHTML = `${icon(ic, 17)}<span>${esc(message)}</span><button class="toast-close" aria-label="Закрыть уведомление">${icon('x', 14)}</button>`;
  const remove = () => {
    el.classList.add('toast-out');
    setTimeout(() => el.remove(), 220);
  };
  el.querySelector('.toast-close').addEventListener('click', remove);
  root.appendChild(el);
  if (timeout) setTimeout(remove, timeout);
}

/**
 * Renders a Modrinth markdown/HTML body as safe, readable text blocks.
 * All source HTML is stripped, then a small whitelist of markdown constructs is rebuilt.
 */
export function renderDescription(markdown) {
  if (!markdown) return '<p class="muted">Автор не добавил описание.</p>';
  let text = String(markdown).replace(/\r\n/g, '\n');
  text = text.replace(/```[\s\S]*?```/g, '');
  text = text.replace(/<br\s*\/?>/gi, '\n');
  text = text.replace(/<\/(p|div|li|h[1-6])>/gi, '\n');
  text = text.replace(/<[^>]+>/g, '');
  text = text
    .replace(/!\[[^\]]*\]\([^)]*\)/g, '')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '$1')
    .replace(/^#{1,6}\s*/gm, '')
    .replace(/^>\s?/gm, '');
  let safe = esc(text);
  safe = safe
    .replace(/\*\*([^*\n]+)\*\*/g, '<strong>$1</strong>')
    .replace(/__([^_\n]+)__/g, '<strong>$1</strong>')
    .replace(/`([^`\n]+)`/g, '<code>$1</code>')
    .replace(/\*([^*\n]+)\*/g, '<em>$1</em>');
  const lines = safe.split('\n').map((l) => l.trim());
  const out = [];
  let list = null;
  let para = [];
  const flushPara = () => {
    if (para.length) {
      out.push(`<p>${para.join('<br>')}</p>`);
      para = [];
    }
  };
  const flushList = () => {
    if (list) {
      out.push(`<ul>${list.map((i) => `<li>${i}</li>`).join('')}</ul>`);
      list = null;
    }
  };
  for (const line of lines) {
    if (!line) {
      flushPara();
      flushList();
      continue;
    }
    const bullet = line.match(/^[-*•]\s+(.*)$/);
    const numbered = line.match(/^\d+[.)]\s+(.*)$/);
    if (bullet || numbered) {
      flushPara();
      if (!list) list = [];
      list.push((bullet || numbered)[1]);
    } else {
      flushList();
      if (line.length > 90 && !para.length) {
        para.push(line);
        flushPara();
      } else {
        para.push(line);
      }
    }
  }
  flushPara();
  flushList();
  return out.join('');
}

export function copyText(text) {
  if (navigator.clipboard?.writeText) return navigator.clipboard.writeText(text);
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.style.position = 'fixed';
  ta.style.opacity = '0';
  document.body.appendChild(ta);
  ta.select();
  try {
    document.execCommand('copy');
  } finally {
    ta.remove();
  }
  return Promise.resolve();
}

export function extractServerAddressFromText(raw) {
  const txt = String(raw || '').trim();
  if (!txt) return '';
  const validPort = (addr) => {
    const idx = addr.lastIndexOf(':');
    if (idx === -1) return true;
    const p = Number(addr.slice(idx + 1));
    return Number.isInteger(p) && p >= 1 && p <= 65535;
  };
  const aternosMatch = txt.match(/\b([a-z0-9-]+\.aternos\.host(?::\d{1,5})?)\b/i);
  if (aternosMatch && validPort(aternosMatch[1])) return aternosMatch[1];
  const hostPortMatch = txt.match(/\b([a-z0-9.-]+\.[a-z]{2,}:\d{1,5})\b/i);
  if (hostPortMatch && validPort(hostPortMatch[1])) return hostPortMatch[1];
  if (/^[a-z0-9.-]+(?::\d{1,5})?$/i.test(txt) && txt.includes('.') && validPort(txt)) return txt;
  return '';
}
