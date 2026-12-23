import { icon } from './icons.js';
import { esc } from './ui.js';
import { DEFAULT_AVATAR, instanceArt, normalizeAvatar } from './avatar-art.js';

const MAX_FILE_BYTES = 15 * 1024 * 1024;
const MAX_ENCODED_CHARS = 600000;
const OUTPUT_SIZE = 256;
const ACCEPTED_TYPES = ['image/png', 'image/jpeg', 'image/webp'];

function readFileAsDataUrl(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ''));
    reader.onerror = () => reject(new Error('Не удалось прочитать файл. Попробуйте выбрать его ещё раз.'));
    reader.readAsDataURL(file);
  });
}

function decodeImage(src) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Файл не похож на изображение. Подойдут PNG, JPG или WebP.'));
    img.src = src;
  });
}

async function fileToAvatar(file) {
  if (!file) throw new Error('Файл не выбран.');
  if (!ACCEPTED_TYPES.includes(file.type)) throw new Error('Подойдёт только PNG, JPG или WebP.');
  if (file.size > MAX_FILE_BYTES) throw new Error('Фото слишком большое: максимум 15 МБ.');
  const img = await decodeImage(await readFileAsDataUrl(file));
  const width = img.naturalWidth || img.width;
  const height = img.naturalHeight || img.height;
  if (!width || !height) throw new Error('Не удалось определить размер изображения.');
  const canvas = document.createElement('canvas');
  canvas.width = OUTPUT_SIZE;
  canvas.height = OUTPUT_SIZE;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Не удалось подготовить изображение.');
  const side = Math.min(width, height);
  const sx = (width - side) / 2;
  const sy = (height - side) / 2;
  ctx.fillStyle = '#050506';
  ctx.fillRect(0, 0, OUTPUT_SIZE, OUTPUT_SIZE);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.drawImage(img, sx, sy, side, side, 0, 0, OUTPUT_SIZE, OUTPUT_SIZE);
  for (const quality of [0.86, 0.72, 0.56]) {
    const encoded = canvas.toDataURL('image/jpeg', quality);
    if (encoded.length <= MAX_ENCODED_CHARS) return encoded;
  }
  throw new Error('Изображение слишком сложное для сохранения в профиле. Выберите другое фото.');
}

export function avatarFieldHtml({
  value = DEFAULT_AVATAR,
  label = 'Аватарка инстанса',
  hint = 'По умолчанию стоит знак Сатурна. Фото из ваших файлов обрежется до квадрата 256×256.',
} = {}) {
  const current = normalizeAvatar(value);
  return `<div class="field">
      <span class="field-label">${esc(label)} <span class="optional">PNG, JPG или WebP</span></span>
      <div class="avatar-field" data-avatar-field>
        <span class="avatar-preview" data-avatar-preview>${instanceArt(current, 64)}</span>
        <div class="avatar-copy">
          <div class="avatar-actions">
            <input class="avatar-file" type="file" accept="image/png,image/jpeg,image/webp" data-avatar-input hidden>
            <button type="button" class="btn btn-ghost btn-sm" data-avatar-pick>${icon('image', 15)} Выбрать фото</button>
            <button type="button" class="btn btn-quiet btn-sm" data-avatar-reset ${current === DEFAULT_AVATAR ? 'disabled' : ''}>По умолчанию</button>
          </div>
          <p class="field-hint">${esc(hint)}</p>
          <p class="field-error" data-avatar-error hidden></p>
        </div>
      </div>
    </div>`;
}

export function bindAvatarPicker(root, { initial = DEFAULT_AVATAR, onChange } = {}) {
  let value = normalizeAvatar(initial);
  let busy = false;
  const input = root.querySelector('[data-avatar-input]');
  const preview = root.querySelector('[data-avatar-preview]');
  const pick = root.querySelector('[data-avatar-pick]');
  const reset = root.querySelector('[data-avatar-reset]');
  const errorEl = root.querySelector('[data-avatar-error]');

  const setError = (message = '') => {
    if (!errorEl) return;
    errorEl.textContent = message;
    errorEl.hidden = !message;
  };

  const sync = () => {
    value = normalizeAvatar(value);
    if (preview) preview.innerHTML = instanceArt(value, 64);
    if (reset) reset.disabled = busy || value === DEFAULT_AVATAR;
    onChange?.(value);
  };

  const setBusy = (next) => {
    busy = next;
    if (pick) {
      pick.disabled = next;
      pick.innerHTML = next ? `${icon('refresh', 15, 'spin')} Обрабатываем…` : `${icon('image', 15)} Выбрать фото`;
    }
    if (reset) reset.disabled = next || value === DEFAULT_AVATAR;
    if (input) input.disabled = next;
  };

  pick?.addEventListener('click', () => {
    if (!busy) input?.click();
  });

  input?.addEventListener('change', async () => {
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    setError('');
    setBusy(true);
    try {
      value = await fileToAvatar(file);
      sync();
    } catch (error) {
      setError(error?.message || 'Не удалось обработать изображение. Попробуйте другое фото.');
    } finally {
      setBusy(false);
    }
  });

  reset?.addEventListener('click', () => {
    if (busy) return;
    setError('');
    value = DEFAULT_AVATAR;
    sync();
  });

  sync();
  return {
    getValue: () => value,
    setValue: (next) => {
      value = normalizeAvatar(next);
      setError('');
      sync();
    },
  };
}
