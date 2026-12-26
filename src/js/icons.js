const P = {
  play: '<path d="M8 5.3v13.4a.6.6 0 0 0 .93.5l10.2-6.7a.6.6 0 0 0 0-1L8.93 4.8A.6.6 0 0 0 8 5.3Z" fill="currentColor" stroke="none"/>',
  stop: '<rect x="6.5" y="6.5" width="11" height="11" rx="2.2" fill="currentColor" stroke="none"/>',
  layers: '<path d="m12 3.2 8.8 4.9L12 13 3.2 8.1 12 3.2Z"/><path d="m3.5 12.2 8.5 4.7 8.5-4.7"/><path d="m3.5 16.1 8.5 4.7 8.5-4.7"/>',
  prism: '<path d="M12 2.8 20 7.2v9.6L12 21.2 4 16.8V7.2l8-4.4Z"/><path d="m4 7.2 8 4.4 8-4.4M12 11.6v9.6"/>',
  stack: '<ellipse cx="12" cy="6.4" rx="7.8" ry="2.9"/><path d="M4.2 6.4v5.2c0 1.6 3.5 2.9 7.8 2.9s7.8-1.3 7.8-2.9V6.4"/><path d="M4.2 11.6v5.4c0 1.6 3.5 2.9 7.8 2.9s7.8-1.3 7.8-2.9v-5.4"/>',
  settings: '<path d="M4 7h9.2M18.2 7H20M4 17h1.8M10.8 17H20"/><circle cx="15.7" cy="7" r="2.4"/><circle cx="8.3" cy="17" r="2.4"/>',
  search: '<circle cx="10.8" cy="10.8" r="6.4"/><path d="m15.6 15.6 4.6 4.6"/>',
  download: '<path d="M12 3.5v11.2M7.6 10.5 12 14.9l4.4-4.4M4.5 19.8h15"/>',
  check: '<path d="m4.6 12.6 4.9 4.9L19.4 6.7"/>',
  trash: '<path d="M4 7h16M9.6 7V4.8h4.8V7M6.6 7l.8 12.2h9.2L17.4 7M10 10.8v4.8M14 10.8v4.8"/>',
  copy: '<rect x="8.6" y="8.6" width="11" height="11" rx="2.3"/><path d="M15.4 8.6V6.6a2.1 2.1 0 0 0-2.1-2.1H6.6a2.1 2.1 0 0 0-2.1 2.1v6.7a2.1 2.1 0 0 0 2.1 2.1h2"/>',
  folder: '<path d="M3.5 7.4a2 2 0 0 1 2-2h4l2.2 2.3h6.8a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7.4Z"/>',
  edit: '<path d="m4 20 1.2-4.3L16.4 4.5a2 2 0 0 1 2.8 0l.3.3a2 2 0 0 1 0 2.8L8.3 18.8 4 20Z"/><path d="m14.5 6.4 3.1 3.1"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  chevronDown: '<path d="m6 9 6 6 6-6"/>',
  chevronRight: '<path d="m9 6 6 6-6 6"/>',
  arrowLeft: '<path d="M19 12H5m6.2-6.2L5 12l6.2 6.2"/>',
  arrowRight: '<path d="M5 12h14m-6.2-6.2L19 12l-6.2 6.2"/>',
  x: '<path d="m6 6 12 12M18 6 6 18"/>',
  square: '<rect x="5.5" y="5.5" width="13" height="13"/>',
  restore: '<rect x="4.8" y="7.5" width="11.7" height="11.7" rx="1.8"/><path d="M8.2 5.2h8.4a2.2 2.2 0 0 1 2.2 2.2v8.4"/>',
  refresh: '<path d="M19.6 12a7.6 7.6 0 1 1-2.2-5.4"/><path d="M19.8 4.6v4.6h-4.6"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4.5 20c.8-3.6 3.8-5.5 7.5-5.5s6.7 1.9 7.5 5.5"/>',
  alert: '<path d="M12 3.8 21 19H3L12 3.8Z"/><path d="M12 9.5v4.5M12 16.7v.1"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 7.8v.1"/>',
  arrowUpRight: '<path d="M7 17 17 7M8.5 7H17v8.5"/>',
  external: '<path d="M13 5h6v6M19 5l-8.5 8.5M18 14v3.8a2.2 2.2 0 0 1-2.2 2.2H6.2A2.2 2.2 0 0 1 4 17.8V8.2A2.2 2.2 0 0 1 6.2 6H10"/>',
  shield: '<path d="M12 3 19.5 6v5.4c0 4.6-3 8.1-7.5 9.6-4.5-1.5-7.5-5-7.5-9.6V6L12 3Z"/><path d="m8.8 12 2.3 2.3 4.2-4.4"/>',
  log: '<path d="M5.5 4.5h13v15h-13z"/><path d="M8.5 8.5h7M8.5 12h7M8.5 15.5h4"/>',
  power: '<path d="M12 3.5v8.2"/><path d="M7 6.7a7.5 7.5 0 1 0 10 0"/>',
  cpu: '<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M9.5 3v4M14.5 3v4M9.5 17v4M14.5 17v4M3 9.5h4M3 14.5h4M17 9.5h4M17 14.5h4"/>',
  drive: '<path d="M4.5 6h15a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 16.5v-9A1.5 1.5 0 0 1 4.5 6Z"/><path d="M7 12h6M16.5 12v.1M16.5 15v.1"/>',
  monitor: '<rect x="3" y="4.5" width="18" height="12.5" rx="2"/><path d="M8.5 20h7M12 17v3"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.6v2.2M12 19.2v2.2M2.6 12h2.2M19.2 12h2.2M5.4 5.4l1.6 1.6M17 17l1.6 1.6M18.6 5.4 17 7M7 17l-1.6 1.6"/>',
  clock: '<circle cx="12" cy="12" r="8.6"/><path d="M12 7.4V12l3 1.9"/>',
  logout: '<path d="M10 4.5H6.6a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2H10M9.5 12h10M16 8.5l3.5 3.5-3.5 3.5"/>',
  dots: '<circle cx="5.5" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="18.5" cy="12" r="1.2" fill="currentColor" stroke="none"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.2"/><path d="M8.2 10.5V8a3.8 3.8 0 0 1 7.6 0v2.5"/>',
  calendar: '<rect x="3.5" y="5.5" width="17" height="15" rx="2.4"/><path d="M3.5 10h17M8 3.5v4M16 3.5v4"/>',
  filter: '<path d="M4 6h16M7 12h10M10 18h4"/>',
  sliders: '<path d="M4 7h9.2M18.2 7H20M4 17h1.8M10.8 17H20"/><circle cx="15.7" cy="7" r="2.4"/><circle cx="8.3" cy="17" r="2.4"/>',
  'cloud-off': '<path d="M4.5 8.6A5 5 0 0 0 6 18.4h10.2M9.3 5.3A5.8 5.8 0 0 1 18.6 8.2 4.4 4.4 0 0 1 19.4 16.8M4 4l16 16"/>',
  globe: '<circle cx="12" cy="12" r="8.8"/><path d="M3.4 12h17.2M12 3.2c2.6 2.5 3.9 5.5 3.9 8.8s-1.3 6.3-3.9 8.8c-2.6-2.5-3.9-5.5-3.9-8.8S9.4 5.7 12 3.2Z"/>',
  key: '<circle cx="8" cy="15.5" r="3.8"/><path d="m10.8 12.7 8-8M16.2 7.3l2.3 2.3M13.6 9.9l2 2"/>',
  skin: '<rect x="7" y="3.5" width="10" height="8"/><path d="M5 12h14v5h-3v4H8v-4H5z"/><path d="M9.8 7h.2M14 7h.2"/>',
  image: '<rect x="3.5" y="4.5" width="17" height="15" rx="2.4"/><circle cx="8.6" cy="9.6" r="1.5"/><path d="m4.5 17 4.6-4.6 3.4 3.4 2.6-2.4 4.4 4.2"/>',
  server: '<rect x="3.5" y="4" width="17" height="6.5" rx="1.8"/><rect x="3.5" y="13.5" width="17" height="6.5" rx="1.8"/><path d="M7.5 7.25h.01M7.5 16.75h.01M12 7.25h5M12 16.75h5"/>',
  archive: '<rect x="3.5" y="4.5" width="17" height="4.5" rx="1.2"/><path d="M5 9v10a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 19V9M10 13h4"/>',
  upload: '<path d="M12 15.5V4.5M7.5 9 12 4.5 16.5 9M4.5 19.5h15"/>',
  undo: '<path d="M4.5 9h10a5 5 0 0 1 0 10H10M8.5 5 4.5 9l4 4"/>',
  sparkles: '<path d="M12 3.5 13.8 8.7 19 10.5 13.8 12.3 12 17.5 10.2 12.3 5 10.5 10.2 8.7Z"/><path d="M19 4v3M17.5 5.5h3"/>',
  zap: '<path d="M13 2.8 4.8 13.2h6.1l-1 8L19.2 10.8h-6.1l-.1-8Z"/>',
  camera: '<path d="M4 8.5A2 2 0 0 1 6 6.5h2l1.6-2h4.8l1.6 2h2a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-9Z"/><circle cx="12" cy="13" r="3.4"/>',
};

const NAV_P = {
  play: '<path d="M8.4 6.2c0-1.1 1.2-1.8 2.2-1.2l8.5 5.8c.9.6.9 1.8 0 2.4l-8.5 5.8c-1 .6-2.2-.1-2.2-1.2V6.2Z" fill="currentColor" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>',
  layers: '<path d="M12 3.8 19.6 8a.9.9 0 0 1 0 1.6L12 13.8 4.4 9.6a.9.9 0 0 1 0-1.6L12 3.8Z" fill="currentColor" fill-opacity="0.16"/><path d="m4.2 13.4 7.3 4a1 1 0 0 0 1 0l7.3-4"/><path d="m4.2 17.3 7.3 4a1 1 0 0 0 1 0l7.3-4"/>',
  prism: '<path d="M11.3 3.7a1.5 1.5 0 0 1 1.4 0l6.6 3.7a1.5 1.5 0 0 1 .7 1.3v6.6a1.5 1.5 0 0 1-.7 1.3l-6.6 3.7a1.5 1.5 0 0 1-1.4 0l-6.6-3.7A1.5 1.5 0 0 1 4 15.3V8.7a1.5 1.5 0 0 1 .7-1.3l6.6-3.7Z" fill="currentColor" fill-opacity="0.14"/><path d="m4.6 8.1 7.4 4.1 7.4-4.1M12 12.2v8"/>',
  stack: '<ellipse cx="12" cy="6.6" rx="7.6" ry="3.1" fill="currentColor" fill-opacity="0.16"/><path d="M4.4 6.6v5.4c0 1.7 3.4 3.1 7.6 3.1s7.6-1.4 7.6-3.1V6.6"/><path d="M4.4 12v5.4c0 1.7 3.4 3.1 7.6 3.1s7.6-1.4 7.6-3.1V12"/>',
  server: '<rect x="3.8" y="4.2" width="16.4" height="6.4" rx="2.1" fill="currentColor" fill-opacity="0.16"/><rect x="3.8" y="13.4" width="16.4" height="6.4" rx="2.1" fill="currentColor" fill-opacity="0.16"/><circle cx="7.8" cy="7.4" r=".95" fill="currentColor" stroke="none"/><circle cx="7.8" cy="16.6" r=".95" fill="currentColor" stroke="none"/><path d="M11.6 7.4h5M11.6 16.6h5"/>',
  skin: '<rect x="7.4" y="3.8" width="9.2" height="7.6" rx="2.6" fill="currentColor" fill-opacity="0.16"/><path d="M5.2 15.2a3.2 3.2 0 0 1 3.2-3.2h7.2a3.2 3.2 0 0 1 3.2 3.2v1.6a1.8 1.8 0 0 1-1.8 1.8h-1.1v1.2a1.6 1.6 0 0 1-1.6 1.6H9.7a1.6 1.6 0 0 1-1.6-1.6v-1.2H7a1.8 1.8 0 0 1-1.8-1.8v-1.6Z"/><circle cx="10.2" cy="7.6" r=".95" fill="currentColor" stroke="none"/><circle cx="13.8" cy="7.6" r=".95" fill="currentColor" stroke="none"/>',
  settings: '<path d="M4.5 7.2h8.2M18.3 7.2h1.2M4.5 16.8h1.2M11.3 16.8h8.2"/><circle cx="15.5" cy="7.2" r="2.8" fill="currentColor" fill-opacity="0.16"/><circle cx="8.5" cy="16.8" r="2.8" fill="currentColor" fill-opacity="0.16"/>',
  chevronRight: '<path d="m9.5 6.5 5.5 5.5-5.5 5.5"/>',
  plus: '<path d="M12 5.2v13.6M5.2 12h13.6"/>',
};

export function icon(name, size = 18, extraClass = '') {
  const path = P[name] || P.info;
  return `<svg class="ic ${extraClass}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter" aria-hidden="true">${path}</svg>`;
}

export function navIcon(name, size = 20, extraClass = '') {
  const path = NAV_P[name] || P[name] || P.info;
  return `<svg class="ic nav-svg ${extraClass}" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${path}</svg>`;
}

export function brandMark(size = 24) {
  return `<svg class="brand-mark" width="${size}" height="${size}" viewBox="0 0 32 32" fill="none" aria-hidden="true">
    <ellipse cx="16" cy="16" rx="14" ry="5.6" transform="rotate(-28 16 16)" stroke="rgba(244,242,236,.42)" stroke-width="1"/>
    <circle cx="16.4" cy="15.6" r="6.9" fill="#f4f2ec"/>
    <circle cx="13.8" cy="17.1" r="6.7" fill="#08080a"/>
    <path d="M18.1 7.4a7 7 0 0 1 5 6.8" stroke="#f4f2ec" stroke-width="1.5" stroke-linecap="butt"/>
    <rect x="25.6" y="20.1" width="2.8" height="2.8" fill="#f4f2ec"/>
  </svg>`;
}

export function nyBrandMark(size = 24) {
  return `<svg class="brand-mark brand-mark-ny" width="${size}" height="${size}" viewBox="0 0 32 32" fill="none" aria-hidden="true">
    <path d="M16 2.5 18.9 10.6 27.5 10.8 20.6 15.9 23.1 24.1 16 19.2 8.9 24.1 11.4 15.9 4.5 10.8 13.1 10.6Z" fill="#f3cf7a"/>
    <circle cx="16" cy="14" r="2.2" fill="#0b1b20"/>
    <circle cx="25.5" cy="24.5" r="2.2" fill="#e05660"/>
    <circle cx="6.5" cy="24.5" r="1.6" fill="#9de2ff"/>
  </svg>`;
}

export function mcBrandMark(size = 24) {
  return `<svg class="brand-mark brand-mark-mc" width="${size}" height="${size}" viewBox="0 0 16 16" shape-rendering="crispEdges" aria-hidden="true">
    <rect width="16" height="16" fill="#000"/>
    <rect x="1" y="1" width="14" height="14" fill="#3a2413"/>
    <rect x="1" y="1" width="14" height="4" fill="#6ba53a"/>
    <rect x="2" y="2" width="3" height="2" fill="#8cc653"/>
    <rect x="6" y="1" width="2" height="2" fill="#7fbf3f"/>
    <rect x="11" y="2" width="3" height="2" fill="#8cc653"/>
    <rect x="2" y="6" width="4" height="3" fill="#5b3a1e"/>
    <rect x="8" y="5" width="3" height="3" fill="#7a5532"/>
    <rect x="12" y="7" width="3" height="4" fill="#4b2f18"/>
    <rect x="3" y="11" width="4" height="3" fill="#7a5532"/>
    <rect x="9" y="10" width="3" height="4" fill="#5b3a1e"/>
  </svg>`;
}

export function loaderGlyph(loader, size = 14) {
  const map = {
    vanilla: '<circle cx="12" cy="12" r="7.5"/><path d="M12 8.5v7"/>',
    fabric: '<path d="M5 7.5 12 4l7 3.5v9L12 20l-7-3.5v-9Z"/><path d="m5 7.5 7 3.7 7-3.7M12 11.2V20"/>',
    quilt: '<path d="M4 5.6 9.6 3.2l4.9 2.4L20 3.8v14.6l-5.5 2.4-4.9-2.4L4 20.4V5.6Z"/><path d="M9.6 3.2v14.8M14.5 5.6v14.8"/>',
    forge: '<path d="M12 3.5 4.5 8v8l7.5 4.5L19.5 16V8L12 3.5Z"/><path d="M8.5 12h7M12 8.5v7"/>',
    neoforge: '<path d="M12 3.2 19.8 8v8L12 20.8 4.2 16V8L12 3.2Z"/><path d="m8.5 15.5 7-7M8.5 8.5l7 7"/>',
  };
  return `<svg class="loader-ic" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="square" stroke-linejoin="miter" aria-hidden="true">${map[loader] || map.vanilla}</svg>`;
}

export { DEFAULT_AVATAR, normalizeAvatar, instanceArt } from './avatar-art.js';
