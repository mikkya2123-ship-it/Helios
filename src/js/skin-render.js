const imageCache = new Map();
const MAX_CACHE = 160;

function trimCache() {
  while (imageCache.size > MAX_CACHE) {
    imageCache.delete(imageCache.keys().next().value);
  }
}

export function loadSkinImage(src, { crossOrigin = true } = {}) {
  const key = String(src || '');
  if (!key) return Promise.reject(new Error('Пустой адрес скина'));
  const cached = imageCache.get(key);
  if (cached) {
    imageCache.delete(key);
    imageCache.set(key, cached);
    return cached;
  }
  const promise = new Promise((resolve, reject) => {
    const img = new Image();
    if (crossOrigin && !key.startsWith('data:')) {
      img.crossOrigin = 'anonymous';
    }
    img.decoding = 'async';
    img.onload = () => resolve(img);
    img.onerror = () => {
      imageCache.delete(key);
      reject(new Error('Не удалось загрузить текстуру скина'));
    };
    img.src = key;
  });
  imageCache.set(key, promise);
  trimCache();
  return promise;
}

import { safeHttpsUrl } from './ui.js';

export async function loadSkinImageWithFallback(item, invoke) {
  const hash = item?.hash || item?.id || '';
  if (item?.source === 'local' || item?.localOnly) {
    const dataUrl = await invoke('skins_read_data', { idOrHash: hash });
    return loadSkinImage(dataUrl, { crossOrigin: false });
  }
  if (typeof item?.dataUrl === 'string' && /^data:image\/png;base64,[A-Za-z0-9+/=\s]+$/.test(item.dataUrl)) {
    return loadSkinImage(item.dataUrl, { crossOrigin: false });
  }
  const url = safeHttpsUrl(item?.textureUrl || '') || (hash ? `https://textures.minecraft.net/texture/${encodeURIComponent(hash)}` : '');
  if (url) {
    try {
      return await loadSkinImage(url, { crossOrigin: true });
    } catch {
      // Fallback to Rust cache/download if WebView2 blocks or times out.
    }
  }
  const dataUrl = await invoke('skins_read_data', { idOrHash: hash });
  return loadSkinImage(dataUrl, { crossOrigin: false });
}

function drawFlipped(ctx, img, sx, sy, sw, sh, dx, dy, dw, dh) {
  ctx.save();
  ctx.translate(dx + dw, dy);
  ctx.scale(-1, 1);
  ctx.drawImage(img, sx, sy, sw, sh, 0, 0, dw, dh);
  ctx.restore();
}

function hasOpaquePixels(ctx, w, h) {
  const d = ctx.getImageData(0, 0, w, h).data;
  for (let i = 3; i < d.length; i += 4) {
    if (d[i] > 10) return true;
  }
  return false;
}

function sliceFaceDataUrl(img, sx, sy, sw, sh, flipX = false) {
  const c = document.createElement('canvas');
  c.width = sw;
  c.height = sh;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  if (flipX) drawFlipped(ctx, img, sx, sy, sw, sh, 0, 0, sw, sh);
  else ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
  if (!hasOpaquePixels(ctx, sw, sh)) return '';
  return c.toDataURL('image/png');
}

function faceUrlAlways(img, sx, sy, sw, sh, flipX = false) {
  const c = document.createElement('canvas');
  c.width = sw;
  c.height = sh;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  if (flipX) drawFlipped(ctx, img, sx, sy, sw, sh, 0, 0, sw, sh);
  else ctx.drawImage(img, sx, sy, sw, sh, 0, 0, sw, sh);
  return c.toDataURL('image/png');
}

export function renderSkin2D(canvas, img, { slim = false, scale = 5, view = 'front', overlay = true } = {}) {
  const legacy = img.naturalHeight === 32 || img.height === 32;
  const aw = slim ? 3 : 4;
  const unitW = view === 'head' ? 8 : 8 + aw * 2;
  const unitH = view === 'head' ? 8 : 32;
  canvas.width = unitW * scale;
  canvas.height = unitH * scale;
  const ctx = canvas.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, canvas.width, canvas.height);

  const d = (sx, sy, sw, sh, dx, dy, flipX = false) => {
    if (flipX) drawFlipped(ctx, img, sx, sy, sw, sh, dx * scale, dy * scale, sw * scale, sh * scale);
    else ctx.drawImage(img, sx, sy, sw, sh, dx * scale, dy * scale, sw * scale, sh * scale);
  };

  if (view === 'head') {
    d(8, 8, 8, 8, 0, 0);
    if (overlay) d(40, 8, 8, 8, 0, 0);
    return;
  }

  const headX = aw;
  const bodyX = aw;
  const rightArmX = view === 'front' ? 0 : aw + 8;
  const leftArmX = view === 'front' ? aw + 8 : 0;
  const rightLegX = view === 'front' ? aw : aw + 4;
  const leftLegX = view === 'front' ? aw + 4 : aw;

  if (view === 'front') {
    // Base layer
    d(8, 8, 8, 8, headX, 0); // head
    d(20, 20, 8, 12, bodyX, 8); // body
    d(44, 20, aw, 12, rightArmX, 8); // right arm
    if (legacy) d(44, 20, aw, 12, leftArmX, 8, true);
    else d(36, 52, aw, 12, leftArmX, 8); // left arm
    d(4, 20, 4, 12, rightLegX, 20); // right leg
    if (legacy) d(4, 20, 4, 12, leftLegX, 20, true);
    else d(20, 52, 4, 12, leftLegX, 20); // left leg

    // Overlay layer
    if (overlay) {
      d(40, 8, 8, 8, headX, 0); // hat
      if (!legacy) {
        d(20, 36, 8, 12, bodyX, 8); // jacket
        d(44, 36, aw, 12, rightArmX, 8); // right sleeve
        d(52, 52, aw, 12, leftArmX, 8); // left sleeve
        d(4, 36, 4, 12, rightLegX, 20); // right pants
        d(4, 52, 4, 12, leftLegX, 20); // left pants
      }
    }
  } else {
    // Back view
    const armBackX = 44 + aw + 4;
    const leftArmBackX = 36 + aw + 4;
    d(24, 8, 8, 8, headX, 0);
    d(32, 20, 8, 12, bodyX, 8);
    d(armBackX, 20, aw, 12, rightArmX, 8);
    if (legacy) d(armBackX, 20, aw, 12, leftArmX, 8, true);
    else d(leftArmBackX, 52, aw, 12, leftArmX, 8);
    d(12, 20, 4, 12, rightLegX, 20);
    if (legacy) d(12, 20, 4, 12, leftLegX, 20, true);
    else d(28, 52, 4, 12, leftLegX, 20);

    if (overlay) {
      d(56, 8, 8, 8, headX, 0);
      if (!legacy) {
        d(32, 36, 8, 12, bodyX, 8);
        d(armBackX, 36, aw, 12, rightArmX, 8);
        d(52 + aw + 4, 52, aw, 12, leftArmX, 8);
        d(12, 36, 4, 12, rightLegX, 20);
        d(12, 52, 4, 12, leftLegX, 20);
      }
    }
  }
}

function makeBoxElement({ w, h, d, x, y, z, faces, isOverlay = false, unit = 6, className = '' }) {
  const pad = isOverlay ? 0.52 : 0;
  const W = w * unit + pad * 2;
  const H = h * unit + pad * 2;
  const D = d * unit + pad * 2;

  const box = document.createElement('div');
  box.className = `mc3d-box${isOverlay ? ' mc3d-overlay' : ''}${className ? ` ${className}` : ''}`;
  box.style.width = `${W}px`;
  box.style.height = `${H}px`;
  box.style.marginLeft = `${-W / 2}px`;
  box.style.marginTop = `${-H / 2}px`;
  box.style.transform = `translate3d(${x * unit}px, ${y * unit}px, ${z * unit}px)`;

  const defs = [
    ['front', W, H, `translateZ(${D / 2}px)`, faces.front],
    ['back', W, H, `rotateY(180deg) translateZ(${D / 2}px)`, faces.back],
    ['right', D, H, `rotateY(-90deg) translateZ(${W / 2}px)`, faces.right],
    ['left', D, H, `rotateY(90deg) translateZ(${W / 2}px)`, faces.left],
    ['top', W, D, `rotateX(90deg) translateZ(${H / 2}px)`, faces.top],
    ['bottom', W, D, `rotateX(-90deg) translateZ(${H / 2}px)`, faces.bottom],
  ];

  for (const [side, fw, fh, tr, url] of defs) {
    if (!url) continue;
    const face = document.createElement('div');
    face.className = `mc3d-face mc3d-${side}`;
    face.style.width = `${fw}px`;
    face.style.height = `${fh}px`;
    face.style.left = `${(W - fw) / 2}px`;
    face.style.top = `${(H - fh) / 2}px`;
    face.style.transform = tr;
    face.style.backgroundImage = `url("${url}")`;
    box.appendChild(face);
  }
  return box;
}

export function createSkin3DViewer(container, img, { slim = false, overlay = true, spin = true, unit = 6.5 } = {}) {
  const legacy = img.naturalHeight === 32 || img.height === 32;
  const aw = slim ? 3 : 4;
  const f = (sx, sy, sw, sh, flip = false) => faceUrlAlways(img, sx, sy, sw, sh, flip);
  const fo = (sx, sy, sw, sh, flip = false) => sliceFaceDataUrl(img, sx, sy, sw, sh, flip);

  const state = {
    yaw: -28,
    pitch: -8,
    spin: spin && !document.body.classList.contains('reduce-motion') && !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches,
    dragging: false,
    lastX: 0,
    lastY: 0,
    overlay,
  };

  container.innerHTML = '';
  const stage = document.createElement('div');
  stage.className = 'mc3d-stage';
  stage.setAttribute('aria-label', 'Интерактивный 3D-просмотр скина');

  const model = document.createElement('div');
  model.className = 'mc3d-model';

  const makeParts = (showOverlay) => {
    model.innerHTML = '';
    // Coordinates centered around waist (y = 0 at top of legs, head top = -20, feet = +12)
    // Shift vertically so visual center sits nicely in viewport: offset = +4
    const oy = 4;

    model.appendChild(
      makeBoxElement({
        w: 8, h: 8, d: 8, x: 0, y: -16 + oy, z: 0, unit,
        faces: {
          front: f(8, 8, 8, 8),
          back: f(24, 8, 8, 8),
          right: f(0, 8, 8, 8),
          left: f(16, 8, 8, 8),
          top: f(8, 0, 8, 8),
          bottom: f(16, 0, 8, 8),
        },
      })
    );
    if (showOverlay) {
      model.appendChild(
        makeBoxElement({
          w: 8, h: 8, d: 8, x: 0, y: -16 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(40, 8, 8, 8),
            back: fo(56, 8, 8, 8),
            right: fo(32, 8, 8, 8),
            left: fo(48, 8, 8, 8),
            top: fo(40, 0, 8, 8),
            bottom: fo(48, 0, 8, 8),
          },
        })
      );
    }

    // Body
    model.appendChild(
      makeBoxElement({
        w: 8, h: 12, d: 4, x: 0, y: -6 + oy, z: 0, unit,
        faces: {
          front: f(20, 20, 8, 12),
          back: f(32, 20, 8, 12),
          right: f(16, 20, 4, 12),
          left: f(28, 20, 4, 12),
          top: f(20, 16, 8, 4),
          bottom: f(28, 16, 8, 4),
        },
      })
    );
    if (showOverlay && !legacy) {
      model.appendChild(
        makeBoxElement({
          w: 8, h: 12, d: 4, x: 0, y: -6 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(20, 36, 8, 12),
            back: fo(32, 36, 8, 12),
            right: fo(16, 36, 4, 12),
            left: fo(28, 36, 4, 12),
            top: fo(20, 32, 8, 4),
            bottom: fo(28, 32, 8, 4),
          },
        })
      );
    }

    // Right Arm (viewer's left)
    const armX = 4 + aw / 2;
    model.appendChild(
      makeBoxElement({
        w: aw, h: 12, d: 4, x: -armX, y: -6 + oy, z: 0, unit,
        faces: {
          front: f(44, 20, aw, 12),
          back: f(44 + aw + 4, 20, aw, 12),
          right: f(40, 20, 4, 12),
          left: f(44 + aw, 20, 4, 12),
          top: f(44, 16, aw, 4),
          bottom: f(44 + aw, 16, aw, 4),
        },
      })
    );
    if (showOverlay && !legacy) {
      model.appendChild(
        makeBoxElement({
          w: aw, h: 12, d: 4, x: -armX, y: -6 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(44, 36, aw, 12),
            back: fo(44 + aw + 4, 36, aw, 12),
            right: fo(40, 36, 4, 12),
            left: fo(44 + aw, 36, 4, 12),
            top: fo(44, 32, aw, 4),
            bottom: fo(44 + aw, 32, aw, 4),
          },
        })
      );
    }

    // Left Arm (viewer's right)
    model.appendChild(
      makeBoxElement({
        w: aw, h: 12, d: 4, x: armX, y: -6 + oy, z: 0, unit,
        faces: legacy
          ? {
              front: f(44, 20, aw, 12, true),
              back: f(44 + aw + 4, 20, aw, 12, true),
              right: f(44 + aw, 20, 4, 12, true),
              left: f(40, 20, 4, 12, true),
              top: f(44, 16, aw, 4, true),
              bottom: f(44 + aw, 16, aw, 4, true),
            }
          : {
              front: f(36, 52, aw, 12),
              back: f(36 + aw + 4, 52, aw, 12),
              right: f(32, 52, 4, 12),
              left: f(36 + aw, 52, 4, 12),
              top: f(36, 48, aw, 4),
              bottom: f(36 + aw, 48, aw, 4),
            },
      })
    );
    if (showOverlay && !legacy) {
      model.appendChild(
        makeBoxElement({
          w: aw, h: 12, d: 4, x: armX, y: -6 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(52, 52, aw, 12),
            back: fo(52 + aw + 4, 52, aw, 12),
            right: fo(48, 52, 4, 12),
            left: fo(52 + aw, 52, 4, 12),
            top: fo(52, 48, aw, 4),
            bottom: fo(52 + aw, 48, aw, 4),
          },
        })
      );
    }

    // Right Leg (viewer's left)
    model.appendChild(
      makeBoxElement({
        w: 4, h: 12, d: 4, x: -2, y: 6 + oy, z: 0, unit,
        faces: {
          front: f(4, 20, 4, 12),
          back: f(12, 20, 4, 12),
          right: f(0, 20, 4, 12),
          left: f(8, 20, 4, 12),
          top: f(4, 16, 4, 4),
          bottom: f(8, 16, 4, 4),
        },
      })
    );
    if (showOverlay && !legacy) {
      model.appendChild(
        makeBoxElement({
          w: 4, h: 12, d: 4, x: -2, y: 6 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(4, 36, 4, 12),
            back: fo(12, 36, 4, 12),
            right: fo(0, 36, 4, 12),
            left: fo(8, 36, 4, 12),
            top: fo(4, 32, 4, 4),
            bottom: fo(8, 32, 4, 4),
          },
        })
      );
    }

    // Left Leg (viewer's right)
    model.appendChild(
      makeBoxElement({
        w: 4, h: 12, d: 4, x: 2, y: 6 + oy, z: 0, unit,
        faces: legacy
          ? {
              front: f(4, 20, 4, 12, true),
              back: f(12, 20, 4, 12, true),
              right: f(8, 20, 4, 12, true),
              left: f(0, 20, 4, 12, true),
              top: f(4, 16, 4, 4, true),
              bottom: f(8, 16, 4, 4, true),
            }
          : {
              front: f(20, 52, 4, 12),
              back: f(28, 52, 4, 12),
              right: f(16, 52, 4, 12),
              left: f(24, 52, 4, 12),
              top: f(20, 48, 4, 4),
              bottom: f(24, 48, 4, 4),
            },
      })
    );
    if (showOverlay && !legacy) {
      model.appendChild(
        makeBoxElement({
          w: 4, h: 12, d: 4, x: 2, y: 6 + oy, z: 0, unit, isOverlay: true,
          faces: {
            front: fo(4, 52, 4, 12),
            back: fo(12, 52, 4, 12),
            right: fo(0, 52, 4, 12),
            left: fo(8, 52, 4, 12),
            top: fo(4, 48, 4, 4),
            bottom: fo(8, 48, 4, 4),
          },
        })
      );
    }
  };

  makeParts(state.overlay);
  stage.appendChild(model);
  container.appendChild(stage);

  const applyTransform = () => {
    model.style.transform = `rotateX(${state.pitch.toFixed(2)}deg) rotateY(${state.yaw.toFixed(2)}deg)`;
  };
  applyTransform();

  let rafId = 0;
  let lastTs = 0;
  const startLoop = () => {
    if (rafId || !state.spin || !container.isConnected) return;
    lastTs = 0;
    rafId = requestAnimationFrame(tick);
  };
  const stopLoop = () => {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
  };
  const tick = (ts) => {
    if (!container.isConnected || !state.spin) {
      rafId = 0;
      return;
    }
    if (lastTs && !state.dragging) {
      const dt = Math.min(0.05, (ts - lastTs) / 1000);
      state.yaw += dt * 32;
      applyTransform();
    }
    lastTs = ts;
    rafId = requestAnimationFrame(tick);
  };
  if (state.spin) startLoop();

  const onDown = (e) => {
    state.dragging = true;
    state.lastX = e.clientX;
    state.lastY = e.clientY;
    stage.setPointerCapture?.(e.pointerId);
    stage.classList.add('is-dragging');
  };
  const onMove = (e) => {
    if (!state.dragging) return;
    const dx = e.clientX - state.lastX;
    const dy = e.clientY - state.lastY;
    state.lastX = e.clientX;
    state.lastY = e.clientY;
    state.yaw += dx * 0.75;
    state.pitch = Math.max(-55, Math.min(55, state.pitch - dy * 0.55));
    applyTransform();
  };
  const onUp = () => {
    state.dragging = false;
    stage.classList.remove('is-dragging');
  };

  stage.addEventListener('pointerdown', onDown);
  stage.addEventListener('pointermove', onMove);
  stage.addEventListener('pointerup', onUp);
  stage.addEventListener('pointercancel', onUp);
  stage.addEventListener('lostpointercapture', onUp);

  return {
    setView(view) {
      state.spin = false;
      stopLoop();
      state.yaw = view === 'back' ? 180 : view === 'side' ? -55 : 0;
      state.pitch = -6;
      applyTransform();
    },
    setSpin(next) {
      state.spin = Boolean(next);
      if (state.spin) startLoop();
      else stopLoop();
    },
    setOverlay(next) {
      state.overlay = Boolean(next);
      makeParts(state.overlay);
    },
    destroy() {
      if (rafId) cancelAnimationFrame(rafId);
      rafId = 0;
    },
  };
}
