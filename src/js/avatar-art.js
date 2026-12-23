export const DEFAULT_AVATAR = 'default';

const DEFAULT_AVATAR_URL = new URL('../assets/avatars/default-saturn.png', import.meta.url).href;
const DATA_URL_RE = /^data:image\/(?:jpeg|png|webp);base64,[A-Za-z0-9+/=]+$/;
const MAX_AVATAR_LENGTH = 600000;

export function normalizeAvatar(value) {
  if (value === DEFAULT_AVATAR) return DEFAULT_AVATAR;
  if (typeof value === 'string' && value.length <= MAX_AVATAR_LENGTH && DATA_URL_RE.test(value)) return value;
  return DEFAULT_AVATAR;
}

export function instanceArt(avatar = DEFAULT_AVATAR, size = 64) {
  const value = normalizeAvatar(avatar);
  const src = value === DEFAULT_AVATAR ? DEFAULT_AVATAR_URL : value;
  return `<img class="instance-art" width="${size}" height="${size}" src="${src.replace(/"/g, '&quot;')}" alt="" decoding="async">`;
}
