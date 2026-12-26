import { icon, instanceArt } from '../icons.js';
import { openServerModal } from './servers-modal.js';
import {
  esc,
  safeImgUrl,
  javaMajorFor,
  fmtPlaytime,
  fmtRelative,
  fmtBytes,
  loaderLabel,
  plural,
  toast,
  normalizeError,
} from '../ui.js';

const ANSI_LEVELS = [
  { limit: 0.045, glyph: ' ', ink: 0 },
  { limit: 0.085, glyph: '░', ink: 1 },
  { limit: 0.13, glyph: '░', ink: 2 },
  { limit: 0.19, glyph: '▒', ink: 2 },
  { limit: 0.26, glyph: '▒', ink: 3 },
  { limit: 0.34, glyph: '▓', ink: 3 },
  { limit: 0.45, glyph: '▓', ink: 4 },
  { limit: 0.6, glyph: '█', ink: 4 },
  { limit: 2, glyph: '█', ink: 5 },
];
let holeArtCache = null;

function holeClamp(v, min, max) {
  return Math.max(min, Math.min(max, v));
}

function holeSmooth(from, to, x) {
  const t = holeClamp((x - from) / (to - from), 0, 1);
  return t * t * (3 - 2 * t);
}

function holeNoise(x, y) {
  const s = Math.sin(x * 127.1 + y * 311.7) * 43758.5453123;
  return s - Math.floor(s);
}

function ansiLevel(v) {
  for (const level of ANSI_LEVELS) {
    if (v < level.limit) return level;
  }
  return ANSI_LEVELS[ANSI_LEVELS.length - 1];
}

function buildBlackHoleArt() {
  if (holeArtCache) return holeArtCache;
  const W = 80;
  const H = 32;
  const aspect = 0.55;
  const cx = (W - 1) / 2;
  const cy = (H - 1) / 2;
  const horizon = 8.35;
  const photonR = horizon * 1.075;
  const diskX = 19.2;
  const diskY = 5.1;
  const tilt = -0.125;
  const ct = Math.cos(tilt);
  const st = Math.sin(tilt);
  const rows = [];

  for (let r = 0; r < H; r++) {
    const y = r - cy;
    let line = '';
    let runInk = 0;
    let run = '';
    const flush = () => {
      if (!run) return;
      line += runInk === 0 ? run : `<span class="ansi-${runInk}">${run}</span>`;
      run = '';
    };

    for (let c = 0; c < W; c++) {
      const x = (c - cx) * aspect;
      const radius = Math.hypot(x, y);
      const angle = Math.atan2(y, x);
      const dx = x * ct + y * st;
      const dy = -x * st + y * ct;
      const rho = Math.hypot(dx / diskX, dy / diskY);

      const band = holeSmooth(0.34, 0.56, rho) * (1 - holeSmooth(0.6, 1.12, rho));
      const hotRim = Math.exp(-Math.pow((rho - 0.54) / 0.11, 2));
      const beam = 0.92 + 0.16 * holeClamp(-dx / diskX, -1, 1) + 0.06 * holeClamp(dy / diskY, -1, 1);
      const streak = 1 + 0.1 * Math.sin(angle * 9 + rho * 11) + 0.05 * Math.sin(angle * 21 - rho * 17);
      const grain = 0.95 + 0.1 * holeNoise(c, r);
      const disk = holeClamp((band * 0.78 + hotRim * 0.28) * beam * streak * grain, 0, 1);

      const ringBand = Math.exp(-Math.pow((radius - photonR) / 0.54, 2));
      const ringTone = 0.92 + 0.12 * holeClamp(-Math.cos(angle - 0.6), -1, 1);
      const photon = ringBand * ringTone;

      const nx = x / (((W - 1) / 2) * aspect);
      const ny = y / ((H - 1) / 2);
      const edgeFade = 1 - 0.46 * holeSmooth(0.54, 1.02, Math.hypot(nx, ny));
      const halo =
        0.17 *
        Math.exp(-Math.max(0, radius - horizon) / 3.4) *
        edgeFade *
        (0.8 + 0.25 * holeNoise(c * 0.7, r * 0.7));

      let v;
      if (radius < horizon) {
        const front = holeSmooth(0.1, 1.5, dy) * holeSmooth(0.2, horizon, radius);
        v = disk * front;
      } else {
        const rim = holeSmooth(horizon * 0.98, horizon * 1.05, radius);
        v = Math.max(disk * rim, photon) + halo;
      }
      const hx = c / (W - 1);
      const sideFade = holeSmooth(0, 0.18, hx) * (1 - holeSmooth(0.82, 1, hx));
      v = holeClamp(v * edgeFade * (0.3 + 0.7 * sideFade), 0, 1);

      const level = ansiLevel(v);
      if (level.ink !== runInk) {
        flush();
        runInk = level.ink;
      }
      run += level.glyph;
    }
    flush();
    rows.push(line);
  }

  const html = rows.join('\n');
  holeArtCache = { html };
  return holeArtCache;
}

let treeArtCache = null;

function buildNewYearTreeArt() {
  if (treeArtCache) return treeArtCache;
  const W = 80;
  const H = 32;
  const aspect = 0.55;
  const cx = (W - 1) / 2;
  const cy = (H - 1) / 2;

  // Built with the exact same 80x32 CP437 density-field method as buildBlackHoleArt:
  // pure ░▒▓█ characters, directional light, subtle dithering, smooth edge vignette.
  const rows = [];
  for (let r = 0; r < H; r++) {
    const y = r - cy;
    let line = '';
    let runCls = '';
    let run = '';
    const flush = () => {
      if (!run) return;
      line += runCls ? `<span class="${runCls}">${run}</span>` : run;
      run = '';
    };
    const push = (ch, cls) => {
      if (cls !== runCls) {
        flush();
        runCls = cls;
      }
      run += ch;
    };

    for (let c = 0; c < W; c++) {
      const x = (c - cx) * aspect;
      const adx = Math.abs(x);
      const nx = x / (((W - 1) / 2) * aspect);
      const ny = y / ((H - 1) / 2);
      const edgeFade = 1 - 0.55 * holeSmooth(0.48, 1.0, Math.hypot(nx, ny));
      const hx = c / (W - 1);
      const sideFade = holeSmooth(0.0, 0.18, hx) * (1 - holeSmooth(0.82, 1.0, hx));
      const vignette = edgeFade * (0.3 + 0.7 * sideFade);
      const grain = 0.92 + 0.16 * holeNoise(c, r);

      // Minimal crisp symmetrical sparkle centered on row 4 (y = -11.5)
      const sy = y + 11.5;
      const starR = Math.hypot(x, sy);
      const starCore = Math.exp(-Math.pow(starR / 0.78, 2));
      const starV = Math.exp(-adx / 0.62) * Math.exp(-Math.abs(sy) / 1.6);
      const starH = Math.exp(-Math.abs(sy) / 0.52) * Math.exp(-adx / 1.35);
      const star = holeClamp(Math.max(starCore, starV * 0.76, starH * 0.68), 0, 1);

      // Graceful 4-tier Nordic spruce (y ≈ -9.8 to +10.4)
      const t = (y + 9.8) / 20.2;
      let pine = 0;
      let pineRim = 0;
      let frost = 0;
      let maxTierX = 0;
      if (t >= 0 && t <= 1.0) {
        const tierCount = 4.0;
        const tp = t * tierCount;
        const ti = Math.min(3, Math.floor(tp));
        const tf = tp - ti;
        const tierStartW = [0.2, 2.2, 4.1, 5.9][ti];
        const tierEndW = [3.9, 6.4, 9.0, 11.6][ti];
        const boughCurve = Math.pow(tf, 0.9);
        const dip = 0.25 * Math.cos(adx * 1.1) * tf;
        maxTierX = tierStartW + (tierEndW - tierStartW) * boughCurve + dip;
        const distIn = maxTierX - adx;
        if (distIn > -0.35) {
          const edgeMask = holeSmooth(-0.35, 0.75, distIn);
          const overhang = 0.66 + 0.34 * holeSmooth(0.0, 0.25, tf);
          const keyLight = 0.78 + 0.28 * holeClamp(-x / Math.max(1.2, maxTierX), -1, 1);
          const centerRound = 0.72 + 0.32 * Math.sqrt(holeClamp(1 - Math.pow(adx / Math.max(1, maxTierX), 2), 0, 1));
          const needle = 0.9 + 0.16 * Math.sin(x * 2.6 + y * 1.4) + 0.06 * Math.sin(x * 4.8 - y * 2.1);
          pine = holeClamp(edgeMask * overhang * keyLight * centerRound * needle * grain * 0.54, 0, 1);
          pineRim = holeClamp(Math.exp(-Math.pow(distIn / 0.55, 2)) * (0.45 + 0.45 * (1 - tf)), 0, 1);
          frost = holeSmooth(0.76, 0.98, tf) * holeSmooth(0.0, 0.9, adx / Math.max(1, maxTierX)) * (0.55 + 0.45 * holeNoise(c * 0.8, r * 0.8));
        }
      }

      // Slim minimal trunk shadow (y = 10.2 to 12.6)
      let trunk = 0;
      if (y > 10.2 && y < 12.6) {
        const tw = 1 - holeSmooth(0.7, 1.2, adx);
        const tb = 1 - holeSmooth(11.6, 12.6, y);
        trunk = holeClamp(tw * tb * 0.48 * grain, 0, 1);
      }

      // Feathered subtle snow ellipse at base (matching black hole base feel)
      const groundY = 12.35 + 0.012 * x * x;
      const gBand = Math.exp(-Math.pow((y - groundY) / 0.78, 2));
      const gSpan = 1 - holeSmooth(4.0, 12.2, adx);
      const snow = holeClamp(gBand * gSpan * (0.34 + 0.14 * holeNoise(c * 0.75, r * 0.75)) * (1 - 0.7 * trunk), 0, 1);

      // 4 crisp continuous garland swags draping cleanly edge-to-edge inside the white tree
      let garlandVal = 0;
      let garlandGroup = 0;
      let wireVal = 0;
      if (pine > 0.05 && adx <= maxTierX - 0.55) {
        const arcs = [
          { rL: 8.6, rR: 9.8, sag: 1.0, span: 3.1, bulbCols: 4, phase: 0 },
          { rL: 14.3, rR: 12.8, sag: 1.4, span: 5.7, bulbCols: 4, phase: 1 },
          { rL: 17.8, rR: 19.6, sag: 1.7, span: 8.4, bulbCols: 4, phase: 2 },
          { rL: 24.4, rR: 22.8, sag: 1.6, span: 10.6, bulbCols: 4, phase: 3 },
        ];
        for (const arc of arcs) {
          if (adx <= arc.span) {
            const u = x / arc.span; // -1 (left) .. +1 (right)
            const baseR = ((arc.rL + arc.rR) / 2) + ((arc.rR - arc.rL) / 2) * u;
            if (r === Math.round(baseR + arc.sag * (1 - u * u))) {
              wireVal = 1;
              const shifted = c + arc.phase * 2;
              if (shifted % arc.bulbCols === 0) {
                const idx = Math.floor(shifted / arc.bulbCols) + arc.phase;
                garlandVal = 1;
                garlandGroup = (Math.abs(idx) % 4) + 1;
              }
              break;
            }
          }
        }
      }

      // Ultra-delicate sparse snow wisps in dark sky
      const skyHash = holeNoise(c * 2.31 + 7, r * 3.19 + 3);
      const flake = skyHash > 0.992 ? 0.095 * vignette : 0;

      // Resolve layer & intensity (pure ░▒▓█ ramp!)
      let v = 0;
      let cls = '';
      if (star > 0.14) {
        v = holeClamp(star * vignette, 0, 1);
        cls = v > 0.52 ? 'ny-star' : v > 0.26 ? 'ny-star-ray' : 'ny-star-halo';
      } else if (garlandVal > 0) {
        v = 0.92;
        cls = `ny-g ny-g${garlandGroup}`;
      } else if (wireVal > 0) {
        v = 0.22;
        cls = 'ny-wire';
      } else if (trunk > 0.12 && trunk >= pine) {
        v = holeClamp(trunk * vignette, 0, 1);
        cls = v > 0.3 ? 'ny-trunk-hi' : 'ny-trunk';
      } else if (snow > 0.08 && snow >= pine * 0.65) {
        v = holeClamp(snow * vignette, 0, 1);
        cls = v > 0.24 ? 'ny-snow' : 'ny-snow-dim';
      } else if (pine > 0.04) {
        v = holeClamp((pine + pineRim * 0.12 + frost * 0.18) * vignette, 0, 1);
        if (v < 0.15) {
          cls = 'ny-p1';
        } else if (v < 0.28) {
          cls = 'ny-p2';
        } else if (v < 0.42) {
          cls = 'ny-p3';
        } else {
          cls = 'ny-p4';
        }
      } else if (flake > 0.05) {
        v = flake;
        cls = 'ny-flake';
      }

      const level = ansiLevel(v);
      const ch = cls.startsWith('ny-g')
        ? '█'
        : cls === 'ny-wire'
          ? '░'
          : level.ink === 0
            ? ' '
            : level.glyph;
      push(ch, ch === ' ' ? '' : cls);
    }
    flush();
    rows.push(line);
  }

  treeArtCache = { html: rows.join('\n') };
  return treeArtCache;
}

export function blackHoleStageHtml({ task = null, caption = '', compact = false } = {}) {
  const isNewYear = document.documentElement.dataset.theme === 'newyear';
  if (isNewYear) {
    const tree = buildNewYearTreeArt();
    return `<div class="black-hole-stage ny-tree-stage${compact ? ' is-compact' : ''}" aria-hidden="true">
      <div class="black-hole-art ny-tree-art">
        <div class="ansi-stack ny-tree-stack">
          <pre class="ansi-hole ny-tree">${tree.html}</pre>
        </div>
      </div>
      <span class="stage-caption"${task ? ` data-progress-caption-for="${esc(task.taskId)}"` : ''}>${esc(caption)}</span>
    </div>`;
  }
  const art = buildBlackHoleArt();
  return `<div class="black-hole-stage${compact ? ' is-compact' : ''}" aria-hidden="true">
    <div class="black-hole-art">
      <div class="ansi-stack">
        <pre class="ansi-hole">${art.html}</pre>
        <pre class="ansi-hole ansi-spot">${art.html}</pre>
      </div>
    </div>
    <span class="stage-caption"${task ? ` data-progress-caption-for="${esc(task.taskId)}"` : ''}>${esc(caption)}</span>
  </div>`;
}

function taskPanelHtml(task, active) {
  const ev = task.event || {};
  const isError = Boolean(ev.error || task.failed);
  const isDone = Boolean(ev.done && !ev.error && !task.failed);
  const pct = Math.max(0, Math.min(100, Number(ev.percent) || 0));
  const stageLabels = {
    manifest: 'Версия',
    loader: 'Загрузчик',
    java: 'Java',
    client: 'Клиент',
    libraries: 'Библиотеки',
    natives: 'Нативы',
    assets: 'Ресурсы',
    launch: 'Запуск',
    done: 'Готово',
    error: 'Ошибка',
  };
  return `<div class="task-panel${isError ? ' is-error' : isDone ? ' is-done' : ''}" data-progress-for="${esc(task.taskId)}" role="status">
    <div class="task-head">
      <span class="task-stage" data-p-stage>${isError ? 'Ошибка' : isDone ? 'Готово' : esc(stageLabels[ev.stage] || 'Подготовка')}</span>
      <span class="task-percent" data-p-percent>${isError ? '-' : isDone ? 'Готово' : ev.indeterminate === false ? `${Math.round(pct)}%` : '…'}</span>
    </div>
    <p class="task-label" data-p-label>${isError ? 'Не удалось выполнить запуск' : esc(ev.label || 'Получаем описание версии…')}</p>
    <div class="task-bar${ev.indeterminate !== false && !ev.done && !isError ? ' indeterminate' : ''}" data-p-bar><i data-p-fill style="width:${ev.indeterminate === false || ev.done ? pct : 0}%"></i></div>
    <div class="task-foot">
      <span data-p-foot>${isError ? 'Проверьте подключение и попробуйте снова' : ev.total > 0 ? `${fmtBytes(ev.current || 0)} из ${fmtBytes(ev.total)}` : 'Проверка и загрузка официальных файлов'}</span>
      <span>SHA-1 проверка</span>
    </div>
    <p class="task-error" data-p-error ${isError ? '' : 'hidden'}>${isError ? esc(ev.error || 'Неизвестная ошибка') : ''}</p>
  </div>`;
}

function picksSkeleton(count = 4) {
  return Array.from({ length: count })
    .map(
      () => `<div class="pick-row" aria-hidden="true">
        <span class="sk" style="width:40px;height:40px"></span>
        <div style="flex:1;min-width:0;display:flex;flex-direction:column;gap:7px">
          <span class="sk" style="height:11px;width:46%"></span>
          <span class="sk" style="height:10px;width:82%"></span>
        </div>
        <span class="sk" style="width:30px;height:30px"></span>
      </div>`
    )
    .join('');
}

function pickRowHtml(hit, index, installedIds, loadingId) {
  const pid = hit.projectId || hit.project_id;
  const installed = installedIds.has(pid);
  const busy = loadingId === pid;
  const iconUrl = safeImgUrl(hit.iconUrl || hit.icon_url);
  const type = hit.projectType || hit.project_type || 'mod';
  const monogram = esc((hit.title || '?').slice(0, 1).toUpperCase());
  return `<div class="pick-row">
    <span class="mod-icon" data-monogram="${monogram}">${iconUrl ? `<img src="${esc(iconUrl)}" alt="" loading="lazy">` : `<span class="mono">${monogram}</span>`}</span>
    <button type="button" class="pick-main" data-pick-open="${index}" title="Открыть карточку в SolsticeMods">
      <span class="pick-title">${esc(hit.title)}</span>
      <span class="pick-desc">${esc(hit.description || '')}</span>
    </button>
    <button type="button" class="pick-action${installed ? ' installed' : ''}" data-pick-install="${index}" aria-label="${installed ? `${esc(hit.title)} уже установлен: открыть карточку` : `Установить ${esc(hit.title)}`}" title="${installed ? 'Установлено · открыть карточку' : type === 'shader' ? 'Установить шейдер' : 'Установить'}" ${busy ? 'disabled' : ''}>
      ${busy ? icon('refresh', 15, 'spin') : installed ? icon('check', 15) : icon('plus', 15)}
    </button>
  </div>`;
}

export function createPlayView(ctx) {
  let rootEl = null;
  let active = null;
  const art = (inst, size) => instanceArt(inst.avatar, size);
  let currentPicks = { hits: [], loadingIds: new Set() };
  let picksKey = '';
  let picksStatus = 'loading';

  function getActive() {
    return ctx.activeInstance;
  }

  function captionFor(inst, task, running) {
    if (running) return 'Minecraft работает';
    if (task && !task.failed) return 'Подготовка к запуску';
    if (task?.failed) return 'Запуск остановлен';
    if (!ctx.data.account.loggedIn) return 'Нужен профиль';
    return 'Готово к запуску';
  }

  function render() {
    active = getActive();
    if (!active) {
      return `<div class="view play-view">
        <section class="onboarding-hero reveal" style="--i:0">
          <div class="onboarding-copy">
            <h1>Любая версия Minecraft<br>в одном лаунчере.</h1>
            <p>Helios запускает Vanilla, Fabric, Quilt, Forge и NeoForge. Моды, шейдеры и ресурспаки ставятся из SolsticeMods в отдельную папку каждой сборки.</p>
            <div class="empty-actions">
              <button type="button" class="btn btn-primary btn-lg" data-empty-create>${icon('plus', 17)} Создать первый инстанс</button>
              <button type="button" class="btn btn-ghost btn-lg" data-empty-account>${icon('user', 16)} Настроить профиль</button>
            </div>
            <p class="onboarding-note">Для игры нужна лицензионная копия Minecraft: Java Edition. Helios скачивает официальные файлы Mojang по мере запуска.</p>
          </div>
          ${blackHoleStageHtml({ caption: 'Сборка не создана', compact: true })}
        </section>
      </div>`;
    }

    const running = ctx.isRunning(active.id);
    const task = ctx.state.playTask && ctx.state.playTask.instanceId === active.id ? ctx.state.playTask : null;
    const activeTask = task && !task.failed ? task : null;
    const java = javaMajorFor(active.versionId);
    const notes = active.notes?.trim() || 'Отдельная сборка: свои моды, миры и настройки, изолированно от остальных инстансов.';
    const installedList = ctx.state.installedMods.get(active.id);
    const installedCount = installedList === undefined ? undefined : installedList.filter((m) => m.projectType === 'mod').length;
    const logsOpen = ctx.state.logsOpen === active.id;
    const logLines = ctx.state.logs.get(active.id) || [];
    const runningInfo = ctx.state.running.get(active.id);
    const taskForUi = task ? task : null;
    const caption = captionFor(active, task, running);

    const playArea = running
      ? `<div class="launch-actions">
          <button type="button" class="btn btn-ghost stop-btn btn-lg" data-stop>${icon('stop', 15)} Остановить игру</button>
          <button type="button" class="btn btn-quiet btn-lg${logsOpen ? ' is-on' : ''}" data-logs aria-expanded="${logsOpen}">${icon('log', 16)} ${logsOpen ? 'Скрыть логи' : 'Логи'}</button>
        </div>`
      : `<div class="launch-actions">
          <button type="button" class="lg play-btn" data-glass data-glass-pull data-play ${task && !task.failed ? 'disabled' : ''}>
            <span class="lg__warp"></span><span class="lg__tint"></span>
            <span class="play-ic">${task && !task.failed ? icon('refresh', 20, 'spin') : icon('play', 22)}</span>
            <span class="play-label">${task && !task.failed ? 'Подготовка' : task?.failed ? 'Повторить' : 'Играть'}</span>
          </button>
          <button type="button" class="btn btn-ghost btn-lg" data-folder title="Открыть папку сборки">${icon('folder', 16)} Папка</button>
          <button type="button" class="btn btn-quiet btn-lg" data-edit>${icon('sliders', 16)} Настроить</button>
        </div>`;

    const statusStrip = taskForUi && !taskForUi.failed
      ? taskPanelHtml(taskForUi, active)
      : taskForUi?.failed
        ? taskPanelHtml(taskForUi, active)
        : !ctx.data.account.loggedIn
          ? `<div class="notice notice-warn">${icon('lock', 17)}<div><strong>Профиль не выбран.</strong> Нажмите «Играть», чтобы войти через Microsoft или создать локальный профиль.</div></div>`
          : ctx.data.account.offline
            ? `<div class="notice notice-offline">
                ${icon('info', 17)}
                <div class="notice-body">
                  <div><strong>Локальный профиль:</strong> на серверы с <code>online-mode=false</code> и в LAN можно заходить сразу, а для серверов с проверкой лицензии (<code>online-mode=true</code>) нужен вход через Microsoft. Для игры с друзьями в своём мире подойдут <strong>e4mc</strong>, <strong>World Host</strong> или <strong>LAN Server Properties</strong>.</div>
                  <div class="notice-actions">
                    <button type="button" class="btn btn-ghost btn-sm" data-open-ms-auth>${icon('shield', 14)} Войти через Microsoft</button>
                    <button type="button" class="btn btn-quiet btn-sm" data-coop-search="e4mc">${icon('search', 14)} e4mc</button>
                    <button type="button" class="btn btn-quiet btn-sm" data-coop-search="World Host">${icon('search', 14)} World Host</button>
                    <button type="button" class="btn btn-quiet btn-sm" data-coop-search="LAN Server Properties">${icon('search', 14)} LAN Server Properties</button>
                  </div>
                </div>
              </div>`
            : '';

    const logsBlock = logsOpen
      ? `<div class="logs-wrap">
          <div class="logs-head">
            <span>Журнал запуска</span>
            <div class="logs-head-actions">
              <span>${running ? 'обновляется' : 'последний запуск'}</span>
              <button type="button" class="link-btn" data-analyze-crash>${icon('zap', 12)} Разобрать вылет</button>
            </div>
          </div>
          <div class="log-box" data-log-box="${esc(active.id)}" tabindex="0" aria-label="Журнал запуска Minecraft">${logLines.map((l) => `<div>${esc(l)}</div>`).join('')}</div>
        </div>`
      : '';

    return `<div class="view play-view">
      <section class="launch-grid">
        <div class="launch-copy reveal" style="--i:0">
          <h1 class="instance-name">${esc(active.name)}</h1>
          <div class="spec-line">
            <span><b>Minecraft</b> ${esc(active.versionId)}</span>
            <span><b>${esc(loaderLabel(active.loader))}</b>${active.loaderVersion ? ` ${esc(active.loaderVersion)}` : ''}</span>
            <span><b>Java</b> ${java}</span>
            ${running ? `<span class="spec-running">запущен${runningInfo?.pid ? ` · PID ${runningInfo.pid}` : ''}</span>` : ''}
          </div>
          <p class="instance-notes">${esc(notes)}</p>
          ${playArea}
          <div class="launch-meta">
            <span><span class="meta-k">Последний запуск</span> <strong>${esc(fmtRelative(active.lastPlayed))}</strong></span>
            <span><span class="meta-k">Память</span> <strong>${active.memoryMb} МБ</strong></span>
            <span><span class="meta-k">Модов</span> <strong data-mods-count>${installedCount === undefined ? '…' : installedCount}</strong></span>
            <span><span class="meta-k">Наиграно</span> <strong>${esc(fmtPlaytime(active.playtimeSecs) === '-' ? '0 мин' : fmtPlaytime(active.playtimeSecs))}${active.launchCount ? ` · ${active.launchCount} зап.` : ''}</strong></span>
          </div>
          <div class="quick-links">
            <button type="button" class="link-btn" data-go-worlds>${icon('globe', 13)} Миры и копии</button>
            <button type="button" class="link-btn" data-go-shots>${icon('camera', 13)} Скриншоты</button>
            <button type="button" class="link-btn" data-analyze-crash>${icon('zap', 13)} Проверить логи</button>
          </div>
          ${statusStrip}
          ${logsBlock}
        </div>
        <div class="hole-col reveal" style="--i:1">
          ${blackHoleStageHtml({ task: activeTask, caption })}
        </div>
      </section>

      <section class="launch-lower reveal" style="--i:2">
        ${renderInstancesPanel()}
        ${renderPicksPanel()}
      </section>
      <section class="servers-section reveal" style="--i:3">
        ${renderServersPanel()}
      </section>
    </div>`;
  }

  function renderInstancesPanel() {
    const list = ctx.data.instances.slice(0, 4);
    return `<div class="lower-col">
      <div class="section-head">
        <h2 class="section-title">Ваши инстансы <span class="hint">${ctx.data.instances.length} ${plural(ctx.data.instances.length, ['сборка', 'сборки', 'сборок'])}</span></h2>
        <button type="button" class="link-btn" data-action="all-instances">Все инстансы</button>
      </div>
      <div class="instance-list">
        ${list
          .map((inst) => {
            const isAct = inst.id === active.id;
            const live = ctx.isRunning(inst.id);
            return `<button type="button" class="pick-instance${isAct ? ' is-active' : ''}" data-pick-instance="${esc(inst.id)}">
              ${art(inst, 46)}
              <span class="pi-body">
                <span class="pi-name"><span class="pi-name-text">${esc(inst.name)}</span>${isAct ? '<span class="pi-now">активная</span>' : ''}</span>
                <span class="pi-meta">${esc(loaderLabel(inst.loader))}${inst.loaderVersion ? ` ${esc(inst.loaderVersion)}` : ''} · ${esc(inst.versionId)}</span>
              </span>
              <span class="pi-side">
                <span class="pi-time">${live ? 'запущен сейчас' : esc(fmtRelative(inst.lastPlayed))}</span>
                <span class="pi-sub">${esc(fmtPlaytime(inst.playtimeSecs))}</span>
              </span>
            </button>`;
          })
          .join('')}
      </div>
    </div>`;
  }

  function renderServersPanel() {
    const servers = ctx.data.settings.servers || [];
    const listHtml = servers.length
      ? `<div class="servers-grid">
          ${servers
            .map((srv) => {
              const ping = ctx.state.serverPings.get(srv.address);
              const statusCls = !ping ? 'is-pending' : ping.online ? 'is-online' : 'is-offline';
              const statusText = !ping
                ? 'проверяем…'
                : ping.online
                  ? `${ping.playersOnline}/${ping.playersMax}${ping.latencyMs !== null && ping.latencyMs !== undefined ? ` · ${ping.latencyMs} мс` : ''}`
                  : ping.error || 'офлайн';
              const fav = ping?.favicon && safeImgUrl(ping.favicon);
              return `<article class="server-card ${statusCls}">
                <span class="server-fav">${fav ? `<img src="${esc(fav)}" alt="">` : icon('server', 18)}</span>
                <div class="server-body">
                  <div class="server-name-row">
                    <strong>${esc(srv.name)}</strong>
                    <span class="server-dot" aria-hidden="true"></span>
                  </div>
                  <div class="server-meta">${esc(srv.address)} · <span class="server-status">${esc(statusText)}</span></div>
                  ${ping?.motd ? `<div class="server-motd">${esc(ping.motd)}</div>` : ''}
                </div>
                <div class="server-actions">
                  <button type="button" class="btn btn-primary btn-sm" data-join-server="${esc(srv.address)}" data-server-inst="${esc(srv.instanceId || '')}" title="Запустить и сразу подключиться">${icon('play', 12)} Войти</button>
                  <button type="button" class="icon-btn" data-open-srv-hub="${esc(srv.id)}" title="Открыть в разделе Серверы">${icon('sliders', 13)}</button>
                  <button type="button" class="icon-btn" data-edit-server="${esc(srv.id)}" title="Изменить">${icon('edit', 13)}</button>
                  <button type="button" class="icon-btn" data-del-server="${esc(srv.id)}" title="Удалить">${icon('trash', 13)}</button>
                </div>
              </article>`;
            })
            .join('')}
        </div>`
      : `<div class="empty-block servers-empty">${icon('server', 18)}<span>Добавьте любимые серверы — Helios покажет онлайн, пинг и подключит в один клик.</span></div>`;
    return `<div class="section-head">
        <h2 class="section-title">Избранные серверы <span class="hint">${servers.length ? `${servers.length} сохран.` : 'онлайн и пинг'}</span></h2>
        <div class="servers-head-actions">
          <button type="button" class="link-btn" data-open-servers-hub>${icon('server', 12)} Все серверы</button>
          ${servers.length ? `<button type="button" class="link-btn" data-ping-all>${icon('refresh', 12)} Обновить пинг</button>` : ''}
          <button type="button" class="btn btn-ghost btn-sm" data-add-server>${icon('plus', 13)} Добавить сервер</button>
        </div>
      </div>
      ${listHtml}`;
  }

  async function pingAllServers() {
    const servers = ctx.data.settings.servers || [];
    if (!servers.length || !rootEl) return;
    await Promise.all(
      servers.map(async (srv) => {
        try {
          const res = await ctx.api.invoke('ping_server', { address: srv.address });
          ctx.state.serverPings.set(srv.address, res);
        } catch {
          ctx.state.serverPings.set(srv.address, { address: srv.address, online: false, error: 'ошибка опроса' });
        }
        if (rootEl?.isConnected && ctx.state.route === 'launch') {
          const section = rootEl.querySelector('.servers-section');
          if (section) section.innerHTML = renderServersPanel();
        }
      })
    );
  }

  function renderPicksPanel() {
    return `<div class="lower-col">
      <div class="section-head">
        <h2 class="section-title">SolsticeMods <span class="hint">${active.loader === 'vanilla' ? 'шейдеры для вашей версии' : `подборка для ${esc(loaderLabel(active.loader))} ${esc(active.versionId)}`}</span></h2>
        <button type="button" class="link-btn" data-action="open-catalog">Весь каталог</button>
      </div>
      <div class="pick-list" id="play-picks" aria-busy="true">
        ${picksSkeleton()}
      </div>
    </div>`;
  }

  function updatePicksDom() {
    if (!rootEl || !active) return;
    const box = rootEl.querySelector('#play-picks');
    if (!box) return;
    const installedIds = new Set((ctx.state.installedMods.get(active.id) || []).map((m) => m.projectId).filter(Boolean));
    box.setAttribute('aria-busy', picksStatus === 'loading' ? 'true' : 'false');
    if (picksStatus === 'loading') {
      box.innerHTML = picksSkeleton();
      return;
    }
    if (picksStatus === 'error') {
      box.innerHTML = `<div class="empty-block">${icon('cloud-off', 20)}<span>${esc(currentPicks.error || 'SolsticeMods сейчас недоступен.')}</span><button type="button" class="btn btn-ghost btn-sm" data-picks-retry>${icon('refresh', 14)} Повторить</button></div>`;
      return;
    }
    if (!currentPicks.hits.length) {
      box.innerHTML = active.loader === 'vanilla'
        ? `<div class="empty-block"><span>Для этой версии пока нет шейдеров в SolsticeMods. Загляните в полный каталог: там моды, ресурспаки и модпаки.</span><button type="button" class="link-btn" data-action="open-catalog">Открыть SolsticeMods</button></div>`
        : `<div class="empty-block"><span>Для ${esc(loaderLabel(active.loader))} ${esc(active.versionId)} пока нет популярных модов в SolsticeMods. Откройте каталог, чтобы посмотреть другие версии и сборки.</span><button type="button" class="link-btn" data-action="open-catalog">Открыть SolsticeMods</button></div>`;
      return;
    }
    box.innerHTML = currentPicks.hits.map((hit, i) => pickRowHtml(hit, i, installedIds, currentPicks.loadingId)).join('');
    ctx.addIconGuards?.(box);
  }

  async function loadPicks(force = false) {
    if (!active) return;
    const key = `${active.id}:${active.loader}:${active.versionId}`;
    if (!force && picksKey === key && picksStatus === 'ready') {
      updatePicksDom();
      return;
    }
    picksKey = key;
    picksStatus = 'loading';
    currentPicks = { hits: [], loadingId: null, error: null };
    updatePicksDom();
    try {
      const entry = await ctx.getPlayPicks(active, force);
      if (!rootEl?.isConnected || !active || picksKey !== key) return;
      currentPicks.hits = entry.hits || [];
      picksStatus = 'ready';
    } catch (error) {
      if (!rootEl?.isConnected || picksKey !== key) return;
      picksStatus = 'error';
      currentPicks.error = normalizeError(error);
    }
    updatePicksDom();
  }

  async function refreshModsCount() {
    if (!active) return;
    const inst = active;
    try {
      const mods = await ctx.getInstalledMods(inst.id);
      const el = rootEl?.querySelector('[data-mods-count]');
      if (el && active && active.id === inst.id) el.textContent = String(mods.filter((m) => m.projectType === 'mod').length);
    } catch {}
  }

  function mount(root) {
    rootEl = root;

    root.addEventListener('click', async (event) => {
      const target = event.target.closest('button, [data-quick]');
      if (!target) return;
      if (target.matches('[data-empty-create]')) return void ctx.openCreateModal();
      if (target.matches('[data-empty-account]')) return void ctx.openAccountModal();
      if (target.matches('[data-open-ms-auth]')) return void ctx.openAccountModal({ focusMs: true });
      if (target.matches('[data-coop-search]')) {
        ctx.openModsSearch(target.dataset.coopSearch, 'mod');
        return;
      }
      if (!active && target.closest('.onboarding-hero')) return;

      if (target.matches('[data-play]')) {
        if (active) void ctx.launchInstance(active.id);
        return;
      }
      if (target.matches('[data-stop]')) {
        if (active) void ctx.stopInstance(active.id);
        return;
      }
      if (target.matches('[data-logs]')) {
        if (active) void ctx.toggleLogs(active.id);
        return;
      }
      if (target.matches('[data-analyze-crash]')) {
        if (active) void ctx.openCrashModal?.(active.id, null);
        return;
      }
      if (target.matches('[data-go-worlds]')) {
        if (active) {
          ctx.state.selectedInstanceId = active.id;
          ctx.state.instanceTab = 'worlds';
          ctx.navigate('instances');
        }
        return;
      }
      if (target.matches('[data-go-shots]')) {
        if (active) {
          ctx.state.selectedInstanceId = active.id;
          ctx.state.instanceTab = 'screenshots';
          ctx.navigate('instances');
        }
        return;
      }
      if (target.matches('[data-open-servers-hub]')) {
        ctx.navigate('servers');
        return;
      }
      if (target.matches('[data-open-srv-hub]')) {
        ctx.openServerInHub?.(target.dataset.openSrvHub, 'overview');
        return;
      }
      if (target.matches('[data-add-server]')) {
        openServerModal(ctx, null, () => {
          const sec = rootEl?.querySelector('.servers-section');
          if (sec) sec.innerHTML = renderServersPanel();
          void pingAllServers();
        });
        return;
      }
      if (target.matches('[data-edit-server]')) {
        const srv = (ctx.data.settings.servers || []).find((s) => s.id === target.dataset.editServer);
        if (srv) {
          openServerModal(ctx, srv, () => {
            const sec = rootEl?.querySelector('.servers-section');
            if (sec) sec.innerHTML = renderServersPanel();
            void pingAllServers();
          });
        }
        return;
      }
      if (target.matches('[data-del-server]')) {
        const id = target.dataset.delServer;
        try {
          const data = await ctx.api.invoke('delete_server', { id });
          ctx.applyBootstrap(data);
          const sec = rootEl?.querySelector('.servers-section');
          if (sec) sec.innerHTML = renderServersPanel();
        } catch (err) {
          toast(normalizeError(err), 'error');
        }
        return;
      }
      if (target.matches('[data-ping-all]')) {
        void pingAllServers();
        return;
      }
      if (target.matches('[data-join-server]')) {
        const addr = target.dataset.joinServer;
        const targetInst = target.dataset.serverInst || active?.id;
        if (targetInst && addr) {
          await ctx.activateInstance(targetInst, false);
          void ctx.launchInstance(targetInst, { quickPlayServer: addr });
        }
        return;
      }
      if (target.matches('[data-edit]')) {
        if (active) {
          ctx.state.selectedInstanceId = active.id;
          ctx.navigate('instances');
        }
        return;
      }
      if (target.matches('[data-folder]')) {
        if (active) {
          try {
            await ctx.api.invoke('open_instance_folder', { instanceId: active.id });
          } catch (error) {
            toast(normalizeError(error), 'error');
          }
        }
        return;
      }
      if (target.matches('[data-pick-instance]')) {
        const id = target.getAttribute('data-pick-instance');
        if (id && id !== active?.id) await ctx.activateInstance(id, false);
        return;
      }
      if (target.matches('[data-action="all-instances"]')) {
        ctx.navigate('instances');
        return;
      }
      if (target.matches('[data-action="open-catalog"]')) {
        ctx.navigate('mods');
        return;
      }
      if (target.matches('[data-picks-retry]')) {
        void loadPicks(true);
        return;
      }
      if (target.matches('[data-pick-open]')) {
        const idx = Number(target.getAttribute('data-pick-open'));
        const hit = currentPicks.hits[idx];
        if (hit) void ctx.openInMods(hit.projectId || hit.project_id, hit.projectType || hit.project_type || 'mod');
        return;
      }
      if (target.matches('[data-pick-install]')) {
        const idx = Number(target.getAttribute('data-pick-install'));
        const hit = currentPicks.hits[idx];
        if (!hit || !active) return;
        const pid = hit.projectId || hit.project_id;
        const installedIds = new Set((ctx.state.installedMods.get(active.id) || []).map((m) => m.projectId).filter(Boolean));
        if (installedIds.has(pid)) {
          void ctx.openInMods(pid, hit.projectType || hit.project_type || 'mod');
          return;
        }
        if (currentPicks.loadingIds.has(pid)) return;
        currentPicks.loadingIds.add(pid);
        currentPicks.loadingId = pid;
        updatePicksDom();
        const ok = await ctx.installLatestForTarget(hit);
        currentPicks.loadingIds.delete(pid);
        currentPicks.loadingId = currentPicks.loadingIds.size ? [...currentPicks.loadingIds][0] : null;
        if (!rootEl?.isConnected || !active) return;
        if (ok) await refreshModsCount();
        updatePicksDom();
      }
    });

    const stage = root.querySelector('.black-hole-stage');
    const artEl = stage?.querySelector('.black-hole-art');
    const field = stage?.querySelector('.ansi-stack');
    if (artEl && field) {
      artEl.addEventListener('pointermove', (event) => {
        if (
          document.body.classList.contains('reduce-motion') ||
          window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
        ) {
          return;
        }
        const rect = field.getBoundingClientRect();
        const x = Math.max(0, Math.min(100, ((event.clientX - rect.left) / rect.width) * 100));
        const y = Math.max(0, Math.min(100, ((event.clientY - rect.top) / rect.height) * 100));
        field.style.setProperty('--spot-x', `${x.toFixed(2)}%`);
        field.style.setProperty('--spot-y', `${y.toFixed(2)}%`);
        artEl.classList.add('is-lit');
      });
      artEl.addEventListener('pointerleave', () => {
        artEl.classList.remove('is-lit');
        field.style.removeProperty('--spot-x');
        field.style.removeProperty('--spot-y');
      });
    }

    void refreshModsCount();
    if (active) void loadPicks(false);
    if ((ctx.data.settings.servers || []).length) void pingAllServers();
  }

  return { render, mount };
}
