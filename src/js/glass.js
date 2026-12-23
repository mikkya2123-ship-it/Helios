const NS = 'http://www.w3.org/2000/svg';
const CACHE_LIMIT = 24;

let seq = 0;
let enabled = true;
let reducedMotion = false;
let pointer = { x: -9999, y: -9999 };
let pointerRaf = 0;
let defsSvg = null;
const observers = new WeakMap();
const tracked = new Set();
const assetCache = new Map();
const springs = new Map();
let springRaf = 0;
let springLast = 0;
let drag = null;
let suppressClickEl = null;
let suppressTimer = 0;

function clamp(v, a, b) {
  return Math.max(a, Math.min(b, v));
}

function smoothstep(a, b, x) {
  const t = clamp((x - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
}

function ensureDefs() {
  if (defsSvg && defsSvg.isConnected) return defsSvg;
  defsSvg = document.createElementNS(NS, 'svg');
  defsSvg.setAttribute('id', 'lg-defs');
  defsSvg.setAttribute('aria-hidden', 'true');
  defsSvg.setAttribute('width', '0');
  defsSvg.setAttribute('height', '0');
  defsSvg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
  defsSvg.innerHTML = '<defs></defs>';
  document.body.appendChild(defsSvg);
  return defsSvg;
}

function svgNode(tag, attrs = {}) {
  const node = document.createElementNS(NS, tag);
  for (const [name, value] of Object.entries(attrs)) node.setAttribute(name, String(value));
  return node;
}

/**
 * Signed distance to a rounded rectangle. Returns the depth inward from the rim
 * (negative outside) and the inward-facing unit normal at that point.
 */
function roundedBox(px, py, w, h, radius) {
  const r = clamp(radius, 0, Math.min(w, h) / 2);
  const qx = Math.abs(px) - (w / 2 - r);
  const qy = Math.abs(py) - (h / 2 - r);
  const sx = px < 0 ? -1 : 1;
  const sy = py < 0 ? -1 : 1;
  const ox = Math.max(qx, 0);
  const oy = Math.max(qy, 0);
  const signed = Math.min(Math.max(qx, qy), 0) + Math.hypot(ox, oy) - r;
  let nx = 0;
  let ny = 0;
  if (qx > 0 && qy > 0) {
    const len = Math.hypot(qx, qy) || 1;
    nx = (sx * qx) / len;
    ny = (sy * qy) / len;
  } else if (qx > qy) {
    nx = sx;
  } else {
    ny = sy;
  }
  return { depth: -signed, nx: -nx, ny: -ny };
}

function readOptions(el, cs, w, h) {
  const num = (name, fallback) => {
    const value = parseFloat(cs.getPropertyValue(name));
    return Number.isFinite(value) ? value : fallback;
  };
  const scale = clamp(num('--lg-scale', 1), 0.4, 2.5);
  const bezel = clamp(num('--lg-bezel', 16) * scale, 2, Math.min(w, h) * 0.46);
  const depth = clamp(num('--lg-depth', 13) * scale, 0, h * 0.6);
  const gap = clamp(num('--lg-gap', 6) * scale, 0, h * 0.3);
  return {
    bezel,
    depth,
    gap,
    ior: clamp(num('--lg-ior', 1.5), 1.01, 2.5),
    blur: clamp(num('--lg-blur', 5), 0, 40),
    brightness: clamp(num('--lg-bright', 1.06), 0.5, 2),
    saturation: clamp(num('--lg-saturate', 1.18), 0.5, 2.5),
    rainbow: clamp(num('--lg-rainbow', 0.9) * scale, 0, 6),
    shine: clamp(num('--lg-shine', 0.8), 0, 1.5),
    glow: clamp(num('--lg-glow', 0.24), 0, 1.5),
    rim: clamp(num('--lg-rim', 1.5), 0.4, 6),
    side: clamp(num('--lg-side', 0.28), 0, 1),
    back: clamp(num('--lg-back', 1), 0, 1),
    shade: clamp(num('--lg-shade', 0.45), 0, 1),
    light: num('--lg-light', 315),
  };
}

/**
 * Shape of the polished rim: flat in the middle, a quarter-squircle falloff
 * at the edge. t = 0 is the outer rim, t = 1 is where the flat top begins.
 */
function rimHeight(t) {
  return Math.pow(1 - Math.pow(1 - t, 4), 0.25);
}

/**
 * Snell's law applied to the rim. At d px from the edge the view ray enters
 * the curved glass, bends towards the normal and lands closer to the middle:
 *   sin(a) = ior * sin(b)
 *   shift = (height * depth + gap) * tan(a - b)
 */
function bendAt(d, o) {
  if (d >= o.bezel) return 0;
  const t = clamp(d / o.bezel, 0.001, 0.999);
  const e = 0.002;
  const t1 = Math.min(0.9999, t + e);
  const t0 = Math.max(0.0001, t - e);
  const slope = clamp(((rimHeight(t1) - rimHeight(t0)) / (t1 - t0)) * (o.depth / o.bezel), 0, 80);
  const a = Math.atan(slope);
  const b = Math.asin(clamp(Math.sin(a) / o.ior, -1, 1));
  const shift = (rimHeight(t) * o.depth + o.gap) * Math.tan(clamp(a - b, -1.25, 1.25));
  return Number.isFinite(shift) ? shift : 0;
}

function buildBendTable(o, hardMax) {
  const fine = 4;
  const count = Math.max(2, Math.ceil(o.bezel * fine) + 1);
  const raw = new Float32Array(count);
  let peak = 0;
  for (let i = 0; i < count; i++) {
    raw[i] = bendAt(i / fine, o);
    peak = Math.max(peak, Math.abs(raw[i]));
  }
  const maxBend = Math.max(0.25, Math.min(peak || 0.25, hardMax));
  const at = (d) => {
    const x = clamp(d, 0, o.bezel) * fine;
    const i = Math.min(count - 2, Math.floor(x));
    const v = raw[i] + (raw[i + 1] - raw[i]) * clamp(x - i, 0, 1);
    return clamp(v, -maxBend, maxBend);
  };
  return { at, maxBend };
}

function grain(x, y) {
  const v = 52.9829189 * ((0.06711056 * x + 0.00583715 * y) % 1);
  return v - Math.floor(v);
}

function makeBendCanvas(w, h, radius, o, table) {
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  const image = ctx.createImageData(w, h);
  const data = image.data;
  const invMax = 127.5 / table.maxBend;
  for (let y = 0; y < h; y++) {
    const py = y + 0.5 - h / 2;
    for (let x = 0; x < w; x++) {
      const px = x + 0.5 - w / 2;
      const idx = (y * w + x) * 4;
      const { depth, nx, ny } = roundedBox(px, py, w, h, radius);
      if (depth <= 0 || depth >= o.bezel) {
        data[idx] = 128;
        data[idx + 1] = 128;
        data[idx + 2] = 128;
        data[idx + 3] = 255;
        continue;
      }
      const shift = table.at(depth);
      const r = 127.5 + nx * shift * invMax + (grain(x, y) - 0.5) * 0.9;
      const g = 127.5 + ny * shift * invMax + (grain(x + 47, y + 17) - 0.5) * 0.9;
      data[idx] = clamp(Math.round(r), 0, 255);
      data[idx + 1] = clamp(Math.round(g), 0, 255);
      data[idx + 2] = 128;
      data[idx + 3] = 255;
    }
  }
  ctx.putImageData(image, 0, 0);
  return canvas.toDataURL('image/png');
}

function makeTurnCanvas(w, h, radius, o) {
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d');
  const image = ctx.createImageData(w, h);
  const data = image.data;
  const band = Math.max(1.5, Math.min(o.bezel * 0.72, h * 0.42));
  for (let y = 0; y < h; y++) {
    const py = y + 0.5 - h / 2;
    for (let x = 0; x < w; x++) {
      const px = x + 0.5 - w / 2;
      const idx = (y * w + x) * 4;
      const { depth, nx, ny } = roundedBox(px, py, w, h, radius);
      if (depth <= 0 || depth >= band) {
        data[idx] = 128;
        data[idx + 1] = 128;
        data[idx + 2] = 128;
        data[idx + 3] = 255;
        continue;
      }
      const fade = 1 - smoothstep(0, band, depth);
      const tx = -ny;
      const ty = nx;
      data[idx] = clamp(Math.round(127.5 + 127.5 * tx * fade + (grain(x, y) - 0.5) * 0.8), 0, 255);
      data[idx + 1] = clamp(Math.round(127.5 + 127.5 * ty * fade + (grain(x + 31, y + 53) - 0.5) * 0.8), 0, 255);
      data[idx + 2] = 128;
      data[idx + 3] = 255;
    }
  }
  ctx.putImageData(image, 0, 0);
  return canvas.toDataURL('image/png');
}

/**
 * Rim light computed from the same normals as the lens:
 * a thin specular line where the edge faces the lamp, a dimmer return line
 * on the opposite side, a soft inner glow and a dark hairline that holds the
 * contour even on a flat dark backdrop.
 */
function makeLightCanvas(w, h, radius, o) {
  const dpr = Math.min(3, Math.max(2, window.devicePixelRatio || 1));
  const W = Math.max(2, Math.round(w * dpr));
  const H = Math.max(2, Math.round(h * dpr));
  const canvas = document.createElement('canvas');
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext('2d');
  const image = ctx.createImageData(W, H);
  const data = image.data;
  const angle = (o.light * Math.PI) / 180;
  const ca = Math.cos(angle);
  const sa = Math.sin(angle);
  const reach = o.rim * 6 + 3;
  for (let y = 0; y < H; y++) {
    const py = (y + 0.5) / dpr - h / 2;
    for (let x = 0; x < W; x++) {
      const px = (x + 0.5) / dpr - w / 2;
      const { depth: d, nx, ny } = roundedBox(px, py, w, h, radius);
      if (d < -0.5 || d > reach) continue;
      const facing = ny * ca - nx * sa;
      const lit = (facing > 0 ? 1 : o.back) * Math.pow(Math.abs(facing), 1.6);
      const cover = clamp(d + 0.5, 0, 1);
      const line = clamp(
        o.shine * Math.exp(-Math.pow((d / o.rim - 0.72) / 0.48, 2)) * (o.side + (1 - o.side) * lit),
        0,
        1
      );
      const glow = clamp(o.glow * Math.exp(-Math.pow(Math.max(0, d - 0.8) / (o.rim * 2.1), 2)) * lit, 0, 1);
      const white = clamp((line + glow - line * glow) * cover, 0, 1);
      const black = clamp(o.shade * Math.exp(-Math.pow((d + 0.2) / 0.55, 2)) * cover, 0, 1);
      const alpha = clamp(white + black * (1 - white), 0, 1);
      if (alpha <= 0.0005) continue;
      const value = white / alpha;
      const idx = (y * W + x) * 4;
      const channel = clamp(Math.round(value * 255), 0, 255);
      data[idx] = channel;
      data[idx + 1] = channel;
      data[idx + 2] = channel;
      data[idx + 3] = clamp(Math.round(alpha * 255), 0, 255);
    }
  }
  ctx.putImageData(image, 0, 0);
  return canvas.toDataURL('image/png');
}

function buildAssets(w, h, radius, o) {
  const dpr = (window.devicePixelRatio || 1).toFixed(2);
  const key = [
    dpr,
    w,
    h,
    Math.round(radius * 10),
    o.bezel.toFixed(2),
    o.depth.toFixed(2),
    o.gap.toFixed(2),
    o.ior.toFixed(3),
    o.rainbow.toFixed(2),
    o.rim.toFixed(2),
    o.shine.toFixed(2),
    o.glow.toFixed(2),
    o.side.toFixed(2),
    o.back.toFixed(2),
    o.shade.toFixed(2),
    Math.round(o.light),
  ].join('|');
  const cached = assetCache.get(key);
  if (cached) {
    assetCache.delete(key);
    assetCache.set(key, cached);
    return { key, ...cached };
  }
  const table = buildBendTable(o, Math.min(w, h) * 0.19);
  const bendUrl = makeBendCanvas(w, h, radius, o, table);
  const turnUrl = makeTurnCanvas(w, h, radius, o);
  const lightUrl = makeLightCanvas(w, h, radius, o);
  const asset = { bendUrl, turnUrl, lightUrl, maxBend: table.maxBend };
  if (assetCache.size >= CACHE_LIMIT) assetCache.delete(assetCache.keys().next().value);
  assetCache.set(key, asset);
  return { key, ...asset };
}

function buildFilter(id, w, h, asset, o) {
  const filter = svgNode('filter', {
    id,
    x: 0,
    y: 0,
    width: w,
    height: h,
    filterUnits: 'userSpaceOnUse',
    primitiveUnits: 'userSpaceOnUse',
    'color-interpolation-filters': 'sRGB',
  });
  const add = (tag, attrs) => {
    const node = svgNode(tag, attrs);
    filter.appendChild(node);
    return node;
  };
  add('feImage', {
    href: asset.bendUrl,
    x: 0,
    y: 0,
    width: w,
    height: h,
    preserveAspectRatio: 'none',
    result: 'lgMap',
  });
  add('feImage', {
    href: asset.turnUrl,
    x: 0,
    y: 0,
    width: w,
    height: h,
    preserveAspectRatio: 'none',
    result: 'lgTurn',
  });
  add('feDisplacementMap', {
    in: 'SourceGraphic',
    in2: 'lgMap',
    scale: (2 * asset.maxBend).toFixed(2),
    xChannelSelector: 'R',
    yChannelSelector: 'G',
    result: 'lgBent',
  });
  if (o.rainbow > 0.01) {
    add('feDisplacementMap', {
      in: 'lgBent',
      in2: 'lgTurn',
      scale: (2 * o.rainbow).toFixed(2),
      xChannelSelector: 'R',
      yChannelSelector: 'G',
      result: 'lgRedShift',
    });
    add('feColorMatrix', {
      in: 'lgRedShift',
      type: 'matrix',
      values: '1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0',
      result: 'lgRed',
    });
    add('feColorMatrix', {
      in: 'lgBent',
      type: 'matrix',
      values: '0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0',
      result: 'lgGreen',
    });
    add('feDisplacementMap', {
      in: 'lgBent',
      in2: 'lgTurn',
      scale: (-2 * o.rainbow).toFixed(2),
      xChannelSelector: 'R',
      yChannelSelector: 'G',
      result: 'lgBlueShift',
    });
    add('feColorMatrix', {
      in: 'lgBlueShift',
      type: 'matrix',
      values: '0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0',
      result: 'lgBlue',
    });
    add('feComposite', {
      in: 'lgRed',
      in2: 'lgGreen',
      operator: 'arithmetic',
      k2: 1,
      k3: 1,
      result: 'lgRedGreen',
    });
    add('feComposite', {
      in: 'lgRedGreen',
      in2: 'lgBlue',
      operator: 'arithmetic',
      k2: 1,
      k3: 1,
      result: 'lgRgb',
    });
    add('feGaussianBlur', { in: 'lgRgb', stdDeviation: 0.35 });
  } else {
    add('feGaussianBlur', { in: 'lgBent', stdDeviation: 0.35 });
  }
  return filter;
}

function ensureFilter(el) {
  if (!enabled || !el.isConnected) return;
  const rect = el.getBoundingClientRect();
  const w = Math.round(rect.width);
  const h = Math.round(rect.height);
  if (w < 12 || h < 12) return;
  if (!el.dataset.glassId) el.dataset.glassId = String(++seq);
  const id = el.dataset.glassId;
  const filterId = `lg-filter-${id}`;
  const cs = getComputedStyle(el);
  const radius = clamp(parseFloat(cs.borderTopLeftRadius) || Math.min(w, h) / 2, 0, Math.min(w, h) / 2);
  const o = readOptions(el, cs, w, h);
  const asset = buildAssets(w, h, radius, o);
  if (el.dataset.glassKey === asset.key && defsSvg.querySelector(`#${filterId}`)) return;

  const defs = defsSvg.querySelector('defs');
  const old = defs.querySelector(`#${filterId}`);
  if (old) old.remove();
  defs.appendChild(buildFilter(filterId, w, h, asset, o));

  const warp = el.querySelector('.lg__warp');
  if (warp) {
    const chain = `url(#${filterId}) blur(${o.blur.toFixed(2)}px) saturate(${o.saturation.toFixed(2)}) brightness(${o.brightness.toFixed(2)})`;
    warp.style.backdropFilter = chain;
    warp.style.webkitBackdropFilter = chain;
  }
  el.style.setProperty('--lg-light-image', `url("${asset.lightUrl}")`);
  el.dataset.glassKey = asset.key;
  el.classList.add('lg-ready');
}

function stripSpringVars(el) {
  el.classList.remove('is-pulling', 'can-pull');
  for (const prop of ['--lg-ox', '--lg-oy', '--lg-skew-x', '--lg-skew-y']) el.style.removeProperty(prop);
}

function isPullable(el) {
  return !reducedMotion && !el.disabled && el.matches('button, [data-glass-pull]');
}

function resetElement(el) {
  const warp = el.querySelector('.lg__warp');
  if (warp) {
    warp.style.backdropFilter = '';
    warp.style.webkitBackdropFilter = '';
  }
  el.style.removeProperty('--lg-light-image');
  el.style.removeProperty('--lg-tx');
  el.style.removeProperty('--lg-ty');
  el.style.removeProperty('--lg-sx');
  el.style.removeProperty('--lg-sy');
  stripSpringVars(el);
  springs.delete(el);
  if (drag && drag.el === el) drag = null;
  el.classList.remove('lg-ready');
  delete el.dataset.glassKey;
}

function softLimit(value, limit) {
  if (!limit) return 0;
  return limit * Math.tanh(value / limit);
}

function applySpringTransform(el, s) {
  const ax = Math.abs(s.dirX);
  const ay = Math.abs(s.dirY);
  const ex = (s.out * ax) / s.w;
  const ey = (s.out * ay) / s.h;
  let sx = 1 + ex;
  let sy = 1 + ey;
  const cross = 1 - Math.max(Math.abs(ex), Math.abs(ey)) * 0.36;
  if (ax > ay + 0.15) sy *= cross;
  else if (ay > ax + 0.15) sx *= cross;
  sx = clamp(sx, 0.78, 1.24);
  sy = clamp(sy, 0.73, 1.34);
  const skewX = clamp(((-s.tan * ay) / s.h) * 0.9, -0.18, 0.18) * (180 / Math.PI);
  const skewY = clamp(((s.tan * ax) / s.w) * 0.9, -0.18, 0.18) * (180 / Math.PI);
  el.style.setProperty('--lg-ox', `${s.originX.toFixed(2)}%`);
  el.style.setProperty('--lg-oy', `${s.originY.toFixed(2)}%`);
  el.style.setProperty('--lg-skew-x', `${skewX.toFixed(3)}deg`);
  el.style.setProperty('--lg-skew-y', `${skewY.toFixed(3)}deg`);
  el.style.setProperty('--lg-tx', '0px');
  el.style.setProperty('--lg-ty', '0px');
  el.style.setProperty('--lg-sx', sx.toFixed(4));
  el.style.setProperty('--lg-sy', sy.toFixed(4));
}

function startSpringLoop() {
  if (springRaf) return;
  springLast = performance.now();
  springRaf = requestAnimationFrame(stepSprings);
}

function stepSprings(now) {
  springRaf = 0;
  if (!springs.size) {
    springLast = 0;
    return;
  }
  const dt = springLast ? clamp((now - springLast) / 1000, 0.001, 0.032) : 1 / 60;
  springLast = now;
  for (const [el, s] of [...springs]) {
    if (!el.isConnected || !enabled) {
      settleSpring(el);
      continue;
    }
    const h = dt / 2;
    for (let i = 0; i < 2; i++) {
      const aOut = (s.targetOut - s.out) * s.kOut - s.vOut * s.c;
      const aTan = (s.targetTan - s.tan) * s.kTan - s.vTan * s.c;
      s.vOut += aOut * h;
      s.vTan += aTan * h;
      s.out += s.vOut * h;
      s.tan += s.vTan * h;
    }
    if (
      !s.dragging &&
      Math.abs(s.out) < 0.06 &&
      Math.abs(s.tan) < 0.06 &&
      Math.abs(s.vOut) < 0.8 &&
      Math.abs(s.vTan) < 0.8
    ) {
      settleSpring(el);
      continue;
    }
    applySpringTransform(el, s);
  }
  if (springs.size) springRaf = requestAnimationFrame(stepSprings);
  else springLast = 0;
}

function settleSpring(el) {
  if (!springs.has(el)) return;
  springs.delete(el);
  stripSpringVars(el);
  updatePointerVars();
}

function cancelAllSprings() {
  drag = null;
  clearTimeout(suppressTimer);
  suppressClickEl = null;
  for (const el of [...springs.keys()]) {
    springs.delete(el);
    stripSpringVars(el);
  }
  if (springRaf) {
    cancelAnimationFrame(springRaf);
    springRaf = 0;
  }
  springLast = 0;
}

function onPointerDown(e) {
  if (!enabled || reducedMotion || drag || e.button !== 0) return;
  const target = e.target instanceof Element ? e.target : null;
  const el = target?.closest?.('[data-glass]');
  if (!el || !el.isConnected || !isPullable(el)) return;
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  if (!w || !h) return;
  const rect = el.getBoundingClientRect();
  if (rect.width < 1 || rect.height < 1) return;
  const localX = ((e.clientX - rect.left) / rect.width) * w - w / 2;
  const localY = ((e.clientY - rect.top) / rect.height) * h - h / 2;
  const radius = clamp(
    parseFloat(getComputedStyle(el).borderTopLeftRadius) || Math.min(w, h) / 2,
    0,
    Math.min(w, h) / 2
  );
  const field = roundedBox(localX, localY, w, h, radius);
  const grabBand = clamp(h * 0.3, 10, 18);
  if (field.depth < 0 || field.depth > grabBand) return;
  const dirX = -field.nx;
  const dirY = -field.ny;
  const previous = springs.get(el);
  const s = {
    el,
    w,
    h,
    dirX,
    dirY,
    originX: 50 - 50 * dirX,
    originY: 50 - 50 * dirY,
    out: previous ? previous.out : 0,
    tan: previous ? previous.tan : 0,
    vOut: previous ? previous.vOut : 0,
    vTan: previous ? previous.vTan : 0,
    targetOut: 0,
    targetTan: 0,
    dragging: true,
    pointerId: e.pointerId,
    startX: e.clientX,
    startY: e.clientY,
    moved: false,
    maxOut: clamp(Math.min(w, h) * 0.34, 10, 26),
    maxTan: clamp(Math.min(w, h) * 0.3, 8, 22),
    kOut: 560,
    kTan: 460,
    c: 26,
  };
  springs.set(el, s);
  drag = s;
  el.classList.add('is-pulling');
  applySpringTransform(el, s);
  try {
    el.setPointerCapture(e.pointerId);
  } catch {}
  startSpringLoop();
  if (!pointerRaf) pointerRaf = requestAnimationFrame(updatePointerVars);
}

function releaseDrag(e, clicked) {
  if (!drag) return;
  if (e && e.pointerId !== undefined && e.pointerId !== drag.pointerId) return;
  const s = drag;
  drag = null;
  s.dragging = false;
  s.targetOut = 0;
  s.targetTan = 0;
  s.c = 9;
  if (clicked && s.moved) {
    suppressClickEl = s.el;
    clearTimeout(suppressTimer);
    suppressTimer = setTimeout(() => {
      if (suppressClickEl === s.el) suppressClickEl = null;
    }, 80);
  }
  try {
    if (s.el.hasPointerCapture?.(s.pointerId)) s.el.releasePointerCapture(s.pointerId);
  } catch {}
  startSpringLoop();
}

function onPointerUp(e) {
  releaseDrag(e, true);
}

function onPointerCancel(e) {
  releaseDrag(e, false);
}

function onLostPointerCapture(e) {
  if (!drag || e.target !== drag.el) return;
  if (e.pointerId !== undefined && e.pointerId !== drag.pointerId) return;
  releaseDrag(null, false);
}

function onClickCapture(e) {
  if (!suppressClickEl) return;
  const target = e.target instanceof Element ? e.target : null;
  if (!target?.closest) return;
  if (target.closest('[data-glass]') === suppressClickEl) {
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    suppressClickEl = null;
    clearTimeout(suppressTimer);
  }
}

function updatePointerVars() {
  pointerRaf = 0;
  if (!enabled) return;
  const els = document.querySelectorAll('[data-glass]');
  for (const el of els) {
    if (!el.isConnected) continue;
    const rect = el.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) continue;
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = pointer.x - cx;
    const dy = pointer.y - cy;
    const edgeX = Math.max(0, Math.abs(dx) - rect.width / 2);
    const edgeY = Math.max(0, Math.abs(dy) - rect.height / 2);
    const edgeDistance = Math.hypot(edgeX, edgeY);
    const inside = edgeDistance === 0;
    const pull = reducedMotion ? 0 : clamp(1 - edgeDistance / 140, 0, 1);

    if (inside || edgeDistance < 140) {
      const gx = clamp(((pointer.x - rect.left) / rect.width) * 100, 0, 100);
      const gy = clamp(((pointer.y - rect.top) / rect.height) * 100, 0, 100);
      el.style.setProperty('--gx', `${gx.toFixed(1)}%`);
      el.style.setProperty('--gy', `${gy.toFixed(1)}%`);
    } else {
      el.style.setProperty('--gx', '30%');
      el.style.setProperty('--gy', '0%');
    }

    if (isPullable(el)) {
      let nearRim = false;
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      if (!springs.has(el) && w && h && inside) {
        const localX = ((pointer.x - rect.left) / rect.width) * w - w / 2;
        const localY = ((pointer.y - rect.top) / rect.height) * h - h / 2;
        const radius = clamp(
          parseFloat(getComputedStyle(el).borderTopLeftRadius) || Math.min(w, h) / 2,
          0,
          Math.min(w, h) / 2
        );
        const field = roundedBox(localX, localY, w, h, radius);
        nearRim = field.depth >= 0 && field.depth <= clamp(h * 0.3, 10, 18);
      }
      el.classList.toggle('can-pull', nearRim);
    } else if (el.classList.contains('can-pull')) {
      el.classList.remove('can-pull');
    }

    if (springs.has(el)) continue;

    if (!pull) {
      el.style.setProperty('--lg-tx', '0px');
      el.style.setProperty('--lg-ty', '0px');
      el.style.setProperty('--lg-sx', '1');
      el.style.setProperty('--lg-sy', '1');
      continue;
    }
    const ux = clamp(dx / (rect.width / 2 || 1), -1.5, 1.5);
    const uy = clamp(dy / (rect.height / 2 || 1), -1.5, 1.5);
    const len = Math.hypot(ux, uy) || 1;
    const nx = ux / len;
    const ny = uy / len;
    const amount = 0.2 * pull;
    const sx = 1 + Math.abs(nx) * amount * 0.28 - Math.abs(ny) * amount * 0.14;
    const sy = 1 + Math.abs(ny) * amount * 0.28 - Math.abs(nx) * amount * 0.14;
    const tx = clamp(dx / (rect.width / 2 || 1), -1, 1) * 2.4 * pull;
    const ty = clamp(dy / (rect.height / 2 || 1), -1, 1) * 1.6 * pull;
    el.style.setProperty('--lg-tx', `${tx.toFixed(2)}px`);
    el.style.setProperty('--lg-ty', `${ty.toFixed(2)}px`);
    el.style.setProperty('--lg-sx', sx.toFixed(4));
    el.style.setProperty('--lg-sy', sy.toFixed(4));
  }
}

function onPointerMove(e) {
  pointer.x = e.clientX;
  pointer.y = e.clientY;
  if (drag && (e.pointerId === undefined || e.pointerId === drag.pointerId)) {
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    if (!drag.moved && Math.hypot(dx, dy) > 4) drag.moved = true;
    const rawOut = dx * drag.dirX + dy * drag.dirY;
    const rawTan = -dx * drag.dirY + dy * drag.dirX;
    const limitOut = rawOut >= 0 ? drag.maxOut : drag.maxOut * 0.55;
    drag.targetOut = softLimit(rawOut, limitOut);
    drag.targetTan = softLimit(rawTan, drag.maxTan);
    drag.c = 26;
  }
  if (!pointerRaf) pointerRaf = requestAnimationFrame(updatePointerVars);
}

function onPointerLeave() {
  pointer.x = -9999;
  pointer.y = -9999;
  if (!pointerRaf) pointerRaf = requestAnimationFrame(updatePointerVars);
}

function onWindowBlur() {
  onPointerLeave();
  if (drag) releaseDrag(null, false);
}

let listenersBound = false;
function bindGlobalListeners() {
  if (listenersBound) return;
  listenersBound = true;
  window.addEventListener('pointermove', onPointerMove, { passive: true });
  window.addEventListener('pointerdown', onPointerDown, { passive: true });
  window.addEventListener('pointerup', onPointerUp, { passive: true });
  window.addEventListener('pointercancel', onPointerCancel, { passive: true });
  document.addEventListener('pointerleave', onPointerLeave, { passive: true });
  document.addEventListener('lostpointercapture', onLostPointerCapture, true);
  document.addEventListener('click', onClickCapture, true);
  window.addEventListener('blur', onWindowBlur);
}

function pruneFilters() {
  if (!defsSvg) return;
  const alive = new Set([...document.querySelectorAll('[data-glass]')].map((el) => `lg-filter-${el.dataset.glassId}`));
  for (const filter of defsSvg.querySelectorAll('filter')) {
    if (!alive.has(filter.getAttribute('id'))) filter.remove();
  }
}

export function initLiquidGlass(root = document) {
  ensureDefs();
  bindGlobalListeners();
  for (const el of [...tracked]) {
    if (!el.isConnected) {
      observers.get(el)?.disconnect();
      observers.delete(el);
      tracked.delete(el);
      if (springs.has(el)) settleSpring(el);
    }
  }
  const nodes = root.querySelectorAll ? root.querySelectorAll('[data-glass]') : [];
  for (const el of nodes) {
    if (!el.dataset.glassId) el.dataset.glassId = String(++seq);
    if (!observers.has(el)) {
      let timer = 0;
      const ro = new ResizeObserver(() => {
        clearTimeout(timer);
        timer = setTimeout(() => ensureFilter(el), 80);
      });
      ro.observe(el);
      observers.set(el, ro);
      tracked.add(el);
    }
    ensureFilter(el);
  }
  pruneFilters();
  updatePointerVars();
}

export function setGlassEnabled(value) {
  enabled = !!value;
  document.body.classList.toggle('glass-off', !enabled);
  if (enabled) {
    initLiquidGlass(document);
  } else {
    cancelAllSprings();
    for (const el of document.querySelectorAll('[data-glass]')) resetElement(el);
    if (defsSvg) defsSvg.querySelector('defs').innerHTML = '';
  }
}

export function setGlassMotion(reduce) {
  const sysReduce = typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  reducedMotion = !!reduce || sysReduce;
  if (reducedMotion) cancelAllSprings();
  updatePointerVars();
}
