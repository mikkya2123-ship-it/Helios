/* Preview mock for the Helios UI. Mirrors the Tauri command surface with synthetic data. */
const listeners = new Map();
let emitSeq = 0;

const nowIso = (daysAgo = 0, hoursAgo = 0) => new Date(Date.now() - daysAgo * 86400000 - hoursAgo * 3600000).toISOString();

const store = {
  settings: {
    defaultMemoryMb: 4096,
    javaPath: null,
    msClientId: '',
    optimizeJvm: true,
    liquidGlass: true,
    reduceMotion: false,
    showCosmos: true,
    theme: 'observatory',
    activeInstance: 'a3f1c2d4-0001-4a1b-9c3d-111111111111',
    activeSkin: null,
    updateRepo: '',
    autoBackupWorlds: true,
    servers: [
      {
        id: 'srv-aternos',
        name: 'Aternos друзей',
        address: 'friends-smp.aternos.me',
        instanceId: 'a3f1c2d4-0001-4a1b-9c3d-111111111111',
        kind: 'companion',
        notes: 'Включает Дима по вечерам. Сборка Fabric 1.21.1.',
        remoteId: null,
        panelUrl: null,
        remoteDir: 'mods',
        localModsDir: null,
        sftpHost: null,
        sftpPort: null,
        sftpUser: null,
        sftpKeyPath: null,
        localSoftware: null,
        localMcVersion: null,
        localLoaderVersion: null,
        localMemoryMb: null,
        hasToken: false,
        cachedManifestAt: nowIso(0, 2),
      },
      {
        id: 'srv-exaroton',
        name: 'Наш SMP',
        address: 'sunforge.exaroton.me',
        instanceId: 'a3f1c2d4-0001-4a1b-9c3d-111111111111',
        kind: 'exaroton',
        notes: 'Основной сезон 3 с Create и голосом.',
        remoteId: 'exa9f2d1',
        panelUrl: null,
        remoteDir: 'mods',
        localModsDir: null,
        sftpHost: null,
        sftpPort: null,
        sftpUser: null,
        sftpKeyPath: null,
        localSoftware: null,
        localMcVersion: null,
        localLoaderVersion: null,
        localMemoryMb: null,
        hasToken: true,
        cachedManifestAt: nowIso(0, 1),
      },
      {
        id: 'srv-ptero',
        name: 'Тестовый стенд',
        address: 'play.example.com:25565',
        instanceId: 'a3f1c2d4-0002-4a1b-9c3d-222222222222',
        kind: 'pterodactyl',
        notes: 'Хостинг на панели Pterodactyl.',
        remoteId: 'a1b2c3d4',
        panelUrl: 'https://panel.example.com',
        remoteDir: 'mods',
        localModsDir: null,
        sftpHost: null,
        sftpPort: null,
        sftpUser: null,
        sftpKeyPath: null,
        localSoftware: null,
        localMcVersion: null,
        localLoaderVersion: null,
        localMemoryMb: null,
        hasToken: true,
        cachedManifestAt: nowIso(1),
      },
      {
        id: 'srv-local',
        name: 'Локальный Fabric',
        address: '127.0.0.1:25565',
        instanceId: 'a3f1c2d4-0001-4a1b-9c3d-111111111111',
        kind: 'local',
        notes: 'Для проверки модов перед загрузкой на хостинг.',
        remoteId: null,
        panelUrl: null,
        remoteDir: 'mods',
        localModsDir: null,
        sftpHost: null,
        sftpPort: null,
        sftpUser: null,
        sftpKeyPath: null,
        localSoftware: 'fabric',
        localMcVersion: '1.21.1',
        localLoaderVersion: '0.16.5',
        localMemoryMb: 3072,
        hasToken: false,
        cachedManifestAt: nowIso(0, 4),
      },
    ],
    storedProfile: { kind: 'offline', name: 'Nova', uuid: 'e0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5' },
    offlineLicenseConfirmed: true,
  },
  instances: [
    {
      id: 'a3f1c2d4-0001-4a1b-9c3d-111111111111',
      name: 'Солнечная кузница',
      versionId: '1.21.1',
      avatar: 'default',
      loader: 'fabric',
      loaderVersion: '0.16.5',
      resolvedVersionId: 'fabric-loader-0.16.5-1.21.1',
      memoryMb: 6144,
      createdAt: nowIso(34),
      lastPlayed: nowIso(0, 3),
      playtimeSecs: 186540,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: { width: 2560, height: 1440 },
      notes: 'Выживание с друзьями: сборка на Fabric с оптимизацией и шейдерами. Мир от 12 декабря, без сброса чанков.',
    },
    {
      id: 'a3f1c2d4-0002-4a1b-9c3d-222222222222',
      name: 'Лунная мастерская',
      versionId: '1.20.1',
      avatar: 'default',
      loader: 'forge',
      loaderVersion: '47.3.0',
      memoryMb: 8192,
      createdAt: nowIso(21),
      lastPlayed: nowIso(2, 5),
      playtimeSecs: 90420,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: null,
      notes: 'Технологичная сборка на Forge: Create, AE2 и большие базы.',
    },
    {
      id: 'a3f1c2d4-0003-4a1b-9c3d-333333333333',
      name: 'Чистая 26.4.1',
      versionId: '26.4.1',
      avatar: 'default',
      loader: 'vanilla',
      memoryMb: 4096,
      createdAt: nowIso(9),
      lastPlayed: nowIso(1, 2),
      playtimeSecs: 5200,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: null,
      notes: '',
    },
    {
      id: 'a3f1c2d4-0004-4a1b-9c3d-444444444444',
      name: 'Relic: авантюра',
      versionId: '1.20.1',
      avatar: 'default',
      loader: 'neoforge',
      loaderVersion: '47.1.106',
      memoryMb: 8192,
      createdAt: nowIso(6),
      lastPlayed: null,
      playtimeSecs: 0,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: null,
      notes: 'Модпак «Relic Adventure» · 2.4.1',
    },
    {
      id: 'a3f1c2d4-0005-4a1b-9c3d-555555555555',
      name: 'Ретро 1.7.10',
      versionId: '1.7.10',
      avatar: 'default',
      loader: 'vanilla',
      memoryMb: 2048,
      createdAt: nowIso(4),
      lastPlayed: nowIso(4),
      playtimeSecs: 3700,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: null,
      notes: '',
    },
  ],
  mods: {
    'a3f1c2d4-0001-4a1b-9c3d-111111111111': [
      { projectId: 'AANobbMI', title: 'Sodium', versionId: 'P6SEPTir', versionNumber: 'mc1.21.1-0.8.15-fabric', filename: 'sodium-fabric-0.8.15+mc1.21.1.jar', projectType: 'mod', iconUrl: modIcon('#8c8b87', 'S'), installedAt: nowIso(3), fileSize: 1578370 },
      { projectId: 'gvQqBUqZ', title: 'Lithium', versionId: 'x1', versionNumber: 'mc1.21.1-0.15.3-fabric', filename: 'lithium-fabric-0.15.3+mc1.21.1.jar', projectType: 'mod', iconUrl: modIcon('#6f6f6d', 'L'), installedAt: nowIso(3), fileSize: 920100 },
      { projectId: 'YL57xq9U', title: 'Iris Shaders', versionId: 'x2', versionNumber: '1.8.12+1.21.1-fabric', filename: 'iris-fabric-1.8.12+mc1.21.1.jar', projectType: 'mod', iconUrl: modIcon('#575757', 'I'), installedAt: nowIso(3), fileSize: 4210000 },
    ],
    'a3f1c2d4-0002-4a1b-9c3d-222222222222': [],
  },
  running: new Map(),
  installedByInstance: new Map(),
};

function modIcon(shade, letter) {
  try {
    const c = document.createElement('canvas');
    c.width = 96;
    c.height = 96;
    const ctx = c.getContext('2d');
    const g = ctx.createLinearGradient(0, 0, 96, 96);
    g.addColorStop(0, '#e9e6df');
    g.addColorStop(1, shade);
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 96, 96);
    ctx.fillStyle = '#0b0b0d';
    ctx.font = '600 46px Georgia, serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText(letter, 48, 50);
    return c.toDataURL('image/png');
  } catch {
    return '';
  }
}

const ICON = {
  AANobbMI: modIcon('#a8a5a0', 'S'),
  PtjYWJkn: modIcon('#8d8a86', 'S'),
  gvQqBUqZ: modIcon('#737270', 'L'),
  YL57xq9U: modIcon('#5b5a5a', 'I'),
  P7dR8mSH: modIcon('#9b9893', 'F'),
  w0TnF2U5: modIcon('#666563', 'A'),
  R6F2Y6gG: modIcon('#b4b1ab', 'C'),
  l4ZoiJ8x: modIcon('#4c4b4b', 'M'),
  '9s6osm5g': modIcon('#86847f', 'C'),
  GZd1Q7s5: modIcon('#a09d97', 'R'),
  '6e8b1c2a': modIcon('#777570', 'D'),
};

const sampleHits = [
  {
    projectId: 'AANobbMI',
    projectType: 'mod',
    slug: 'sodium',
    title: 'Sodium',
    description: 'A high-performance rendering engine replacement for Minecraft, which greatly improves frame rates and reduces micro-stutter.',
    author: 'jellysquid3',
    categories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    displayCategories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    versions: ['1.16.3', '1.17', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '1.21.4', '26.1', '26.4', '26.4.1'],
    downloads: 267514375,
    follows: 43890,
    iconUrl: ICON.AANobbMI,
    dateModified: nowIso(1),
    color: 8703084,
  },
  {
    projectId: 'PtjYWJkn',
    projectType: 'mod',
    slug: 'sodium-extra',
    title: 'Sodium Extra',
    description: "A Sodium addon that adds features that shouldn't be in Sodium.",
    author: 'FlashyReese',
    categories: ['fabric', 'neoforge', 'optimization', 'quilt', 'utility'],
    displayCategories: ['fabric', 'neoforge', 'optimization', 'quilt', 'utility'],
    versions: ['1.16.2', '1.17', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.1', '26.4.1'],
    downloads: 113568659,
    follows: 14169,
    iconUrl: ICON.PtjYWJkn,
    dateModified: nowIso(2),
    color: 16577485,
  },
  {
    projectId: 'gvQqBUqZ',
    projectType: 'mod',
    slug: 'lithium',
    title: 'Lithium',
    description: 'No-compromises game logic/server optimization mod',
    author: 'jellysquid3',
    categories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    displayCategories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    versions: ['1.16', '1.17', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 158201440,
    follows: 19840,
    iconUrl: ICON.gvQqBUqZ,
    dateModified: nowIso(4),
    color: 6906993,
  },
  {
    projectId: 'YL57xq9U',
    projectType: 'mod',
    slug: 'iris',
    title: 'Iris Shaders',
    description: 'A modern shaders mod intended for use with Sodium',
    author: 'coderbot',
    categories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    displayCategories: ['fabric', 'neoforge', 'optimization', 'quilt'],
    versions: ['1.16', '1.17', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 120443120,
    follows: 23410,
    iconUrl: ICON.YL57xq9U,
    dateModified: nowIso(5),
    color: 4349000,
  },
  {
    projectId: 'P7dR8mSH',
    projectType: 'mod',
    slug: 'fabric-api',
    title: 'Fabric API',
    description: 'Lightweight and modular API providing common hooks and intercompatibility measures utilized by mods using the Fabric framework.',
    author: 'modmuss50',
    categories: ['fabric', 'library', 'quilt'],
    displayCategories: ['fabric', 'library', 'quilt'],
    versions: ['1.14', '1.16', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 420881230,
    follows: 38620,
    iconUrl: ICON.P7dR8mSH,
    dateModified: nowIso(0, 6),
    color: 15777443,
  },
  {
    projectId: 'w0TnF2U5',
    projectType: 'mod',
    slug: 'reeses-sodium-options',
    title: "Reese's Sodium Options",
    description: 'Replaces Sodium\'s Options Screen with a more usable and polished version.',
    author: 'FlashyReese',
    categories: ['fabric', 'neoforge', 'optimization', 'quilt', 'utility'],
    displayCategories: ['fabric', 'neoforge', 'optimization', 'quilt', 'utility'],
    versions: ['1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 90812040,
    follows: 8820,
    iconUrl: ICON.w0TnF2U5,
    dateModified: nowIso(3),
    color: 6519395,
  },
  {
    projectId: 'R6F2Y6gG',
    projectType: 'mod',
    slug: 'c2me-fabric',
    title: 'Concurrent Chunk Management Engine (Fabric)',
    description: 'A Fabric mod designed to improve the chunk performance of Minecraft.',
    author: 'RelativityMC',
    categories: ['fabric', 'quilt', 'optimization'],
    displayCategories: ['fabric', 'quilt', 'optimization'],
    versions: ['1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 41220710,
    follows: 5120,
    iconUrl: ICON.R6F2Y6gG,
    dateModified: nowIso(2),
    color: 11447211,
  },
  {
    projectId: 'l4ZoiJ8x',
    projectType: 'mod',
    slug: 'modmenu',
    title: 'Mod Menu',
    description: 'Adds a mod menu to view the list of mods you have installed.',
    author: 'Prospector',
    categories: ['fabric', 'quilt', 'utility', 'management'],
    displayCategories: ['fabric', 'quilt', 'utility', 'management'],
    versions: ['1.16', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 268114992,
    follows: 20460,
    iconUrl: ICON.l4ZoiJ8x,
    dateModified: nowIso(4),
    color: 4618555,
  },
  {
    projectId: '9s6osm5g',
    projectType: 'mod',
    slug: 'clumps',
    title: 'Clumps',
    description: 'Clumps XP orbs together to reduce lag',
    author: 'Jared',
    categories: ['fabric', 'forge', 'neoforge', 'quilt', 'optimization', 'utility'],
    displayCategories: ['fabric', 'forge', 'neoforge', 'quilt', 'optimization', 'utility'],
    versions: ['1.16', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 75012011,
    follows: 3980,
    iconUrl: ICON['9s6osm5g'],
    dateModified: nowIso(6),
    color: 8610943,
  },
  {
    projectId: 'GZd1Q7s5',
    projectType: 'mod',
    slug: 'ferritecore',
    title: 'FerriteCore',
    description: 'FerriteCore reduces the memory usage of Minecraft in a few different ways.',
    author: 'malte0811',
    categories: ['fabric', 'forge', 'neoforge', 'quilt', 'optimization', 'utility'],
    displayCategories: ['fabric', 'forge', 'neoforge', 'quilt', 'optimization', 'utility'],
    versions: ['1.16', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 61009312,
    follows: 4320,
    iconUrl: ICON.GZd1Q7s5,
    dateModified: nowIso(5),
    color: 10350103,
  },
];

const packHits = [
  {
    projectId: '6e8b1c2a',
    projectType: 'modpack',
    slug: 'relic-adventure',
    title: 'Relic Adventure',
    description: 'Атмосферный приключенческий модпак: руины, боссы и новые измерения. Собран для NeoForge 1.20.1.',
    author: 'Solstice Studio',
    categories: ['neoforge', 'adventure', 'multiplayer'],
    displayCategories: ['neoforge', 'adventure', 'multiplayer'],
    versions: ['1.20.1'],
    downloads: 184200,
    follows: 980,
    iconUrl: ICON['6e8b1c2a'],
    dateModified: nowIso(3),
    color: 5921642,
  },
  {
    projectId: '7c2b4e1f',
    projectType: 'modpack',
    slug: 'northern-lights',
    title: 'Northern Lights',
    description: 'Спокойный ванильный плюс на Fabric: квесты, новые биомы и декоративные блоки. Для игры с друзьями.',
    author: 'Solstice Studio',
    categories: ['fabric', 'adventure', 'multiplayer'],
    displayCategories: ['fabric', 'adventure', 'multiplayer'],
    versions: ['1.21.1', '1.20.1'],
    downloads: 96400,
    follows: 510,
    iconUrl: modIcon('#5f5e5c', 'N'),
    dateModified: nowIso(5),
    color: 6709886,
  },
];

const shaderHits = [
  {
    projectId: 'sh1',
    projectType: 'shader',
    slug: 'complementary-reimagined',
    title: 'Complementary Shaders - Reimagined',
    description: 'Preserving the unique visuals of the original Complementary Shaders, while improving quality and adding new features.',
    author: 'EminGT',
    categories: ['iris', 'optifine', 'atmospheric', 'semi-realistic'],
    displayCategories: ['atmospheric', 'semi-realistic'],
    versions: ['1.18', '1.20', '1.20.1', '1.21.1', '26.4.1'],
    downloads: 42012093,
    follows: 6120,
    iconUrl: modIcon('#8b8984', 'C'),
    dateModified: nowIso(4),
    color: 9933586,
  },
  {
    projectId: 'sh2',
    projectType: 'shader',
    slug: 'bsl-shaders',
    title: 'BSL Shaders',
    description: 'BSL Shaders is a shaderpack developed by capttatsu with unique style and setup.',
    author: 'capttatsu',
    categories: ['iris', 'optifine', 'atmospheric', 'semi-realistic'],
    displayCategories: ['atmospheric', 'semi-realistic'],
    versions: ['1.7.10', '1.12.2', '1.20.1', '1.21.1', '26.4.1'],
    downloads: 31009122,
    follows: 4820,
    iconUrl: modIcon('#6d6c6a', 'B'),
    dateModified: nowIso(6),
    color: 8021348,
  },
];

const rpHits = [
  {
    projectId: 'rp1',
    projectType: 'resourcepack',
    slug: 'fresh-animations',
    title: 'Fresh Animations',
    description: 'Fresh Animations is a work in progress resource pack that gives your minecraft an animated texture pack feel!',
    author: 'FreshLX',
    categories: ['16x', 'vanilla-like', 'entities', 'tweaks'],
    displayCategories: ['vanilla-like', 'entities', 'tweaks'],
    versions: ['1.17', '1.18', '1.19', '1.20', '1.20.1', '1.21', '1.21.1', '26.4', '26.4.1'],
    downloads: 100547544,
    follows: 15230,
    iconUrl: modIcon('#908e89', 'F'),
    dateModified: nowIso(2),
    color: 9891251,
  },
  {
    projectId: 'rp2',
    projectType: 'resourcepack',
    slug: 'low-on-fire',
    title: 'Low On Fire',
    description: 'Lowers the fire on your screen so it does not block your view.',
    author: 'Mister',
    categories: ['16x', 'vanilla-like', 'tweaks', 'utility'],
    displayCategories: ['vanilla-like', 'tweaks', 'utility'],
    versions: ['1.19', '1.20', '1.20.1', '1.21.1', '26.4.1'],
    downloads: 33200110,
    follows: 3201,
    iconUrl: modIcon('#7a7875', 'L'),
    dateModified: nowIso(8),
    color: 7051502,
  },
];

const allHits = { mod: sampleHits, modpack: packHits, shader: shaderHits, resourcepack: rpHits, datapack: [] };

function hitById(id) {
  for (const list of Object.values(allHits)) {
    const hit = list.find((h) => h.projectId === id);
    if (hit) return hit;
  }
  return null;
}

function makeVersions(hit) {
  const base = hit.projectType === 'mod' ? hit.slug : `${hit.slug}`;
  const versions = [];
  const n = hit.projectType === 'modpack' ? 2 : 7;
  for (let i = 0; i < n; i++) {
    const vnum =
      hit.projectType === 'modpack'
        ? `2.4.${i + 1}`
        : hit.projectType === 'shader'
          ? `r5.${2 - i}.${i}`
          : hit.projectType === 'resourcepack'
            ? `1.${9 + i}`
            : `mc1.21.1-0.${8 - i}.${15 - i}-fabric`;
    versions.push({
      id: `${hit.projectId}-v${i}`,
      projectId: hit.projectId,
      name: hit.projectType === 'modpack' ? `Relic Adventure ${vnum}` : `${hit.title} ${vnum}`,
      versionNumber: vnum,
      versionType: i === 0 ? 'release' : i === 1 ? 'beta' : 'release',
      gameVersions: hit.projectType === 'modpack' ? ['1.20.1'] : ['1.21.1', ...(i % 2 ? ['1.20.1'] : [])],
      loaders:
        hit.projectType === 'shader'
          ? ['iris']
          : hit.projectType === 'resourcepack'
            ? ['minecraft']
            : hit.projectType === 'datapack'
              ? ['datapack']
              : (hit.categories || []).filter((c) => ['fabric', 'forge', 'neoforge', 'quilt'].includes(c)),
      datePublished: nowIso(i * 9 + 1),
      downloads: Math.max(1000, 9000000 - i * 50000),
      files: [
        {
          filename: `${base}-${vnum}.jar`,
          url: 'https://cdn.modrinth.com/data/example/example.jar',
          primary: true,
          size: hit.projectType === 'modpack' ? 42000000 : 1250000 + i * 1000,
          hashes: { sha1: '', sha512: '' },
        },
      ],
      dependencies: hit.projectType === 'mod' && hit.projectId !== 'P7dR8mSH' && i === 0 ? [{ project_id: 'P7dR8mSH', dependency_type: 'required' }] : [],
    });
  }
  return versions;
}

function makeProject(hit) {
  return {
    id: hit.projectId,
    slug: hit.slug,
    title: hit.title,
    description: hit.description,
    body:
      hit.projectType === 'modpack'
        ? '## О модпаке\n\nRelic Adventure: приключение про забытые механизмы и свет древних обсерваторий. Внутри 132 мода, собственная карта и квестовая линия, рассчитанная на 60–80 часов одиночной игры или 2–4 игроков.\n\n- NeoForge 1.20.1, выделенная память от 6 ГБ\n- собственные шейдеры и ресурспак включены в сборку\n- сохранения совместимы с версиями 2.4.x\n\nФиксация порядка багов ведётся на GitHub автора.'
        : `## О проекте\n\n${hit.title}: ${hit.description}\n\nПроект распространяется бесплатно по открытой лицензии. Пожалуйста, не перепубликуйте файлы без разрешения автора и не используйте проект в платных сборках.\n\n### Совместимость\n\n- Minecraft ${hit.projectType === 'shader' ? '1.18–26.4.1' : '1.16–26.4.1'}\n- Загрузчики: ${(hit.categories || []).filter((c) => ['fabric', 'forge', 'neoforge', 'quilt'].includes(c)).join(', ') || 'мультиплатформенный'}\n- Пакет не требует дополнительных модов, кроме перечисленных в разделе «Зависимости».\n\n### Установка\n\nНажмите «Установить», выберите версию в списке ниже и нажмите «Установить». Файл попадёт в папку соответствующего инстанса и появится во вкладке «Установленные».`,
    projectType: hit.projectType,
    categories: hit.categories,
    clientSide: 'required',
    serverSide: 'optional',
    downloads: hit.downloads,
    followers: hit.follows,
    iconUrl: hit.iconUrl,
    gallery: [],
    license: { id: 'LicenseRef-Polyform-Shield-1.0.0', name: 'Polyform Shield License 1.0.0' },
    versions: [`${hit.projectId}-v0`],
    gameVersions: hit.versions,
    loaders: ['fabric', 'neoforge', 'quilt'],
    sourceUrl: 'https://example.org/source',
    updated: hit.dateModified,
    published: hit.dateModified,
  };
}

const versionCatalog = (() => {
  const releases = [];
  const year = new Date().getFullYear();
  const recent = ['26.4.1', '26.4', '26.3', '26.2', '26.1.2', '26.1.1', '26.1', '1.21.11', '1.21.10', '1.21.9', '1.21.8', '1.21.7', '1.21.6', '1.21.5', '1.21.4', '1.21.3', '1.21.2', '1.21.1', '1.21', '1.20.6', '1.20.5', '1.20.4', '1.20.3', '1.20.2', '1.20.1', '1.20', '1.19.4', '1.19.3', '1.19.2', '1.19.1', '1.19', '1.18.2', '1.18.1', '1.18', '1.17.1', '1.17', '1.16.5', '1.16.4', '1.16.3', '1.16.2', '1.16.1', '1.15.2', '1.15.1', '1.15', '1.14.4', '1.14.3', '1.14.2', '1.14.1', '1.14', '1.13.2', '1.13.1', '1.13', '1.12.2', '1.12.1', '1.12', '1.11.2', '1.11', '1.10.2', '1.10', '1.9.4', '1.9.2', '1.9', '1.8.9', '1.8.8', '1.8.7', '1.8.3', '1.8.2', '1.8.1', '1.8', '1.7.10', '1.7.9', '1.7.5', '1.7.4', '1.7.2', '1.6.4', '1.6.2', '1.6.1', '1.5.2', '1.5.1', '1.5', '1.4.7', '1.4.6', '1.4.5', '1.4.4', '1.4.2', '1.3.2', '1.3.1', '1.2.5', '1.2.4', '1.2.3', '1.2.2', '1.2.1', '1.1', '1.0.1', '1.0'];
  const snapshots = ['26.4.1-rc-4', '26.4.1-rc-3', '26.4.1-rc-2', '26.4.1-rc-1', '26.4-rc-2', '26.4-rc-1', '26.3-rc-2', '26.3-rc-1', '26.2-rc-2', '26.2-rc-1', '26.1.2-rc-1', '26.1.1-rc-1', '26.1-rc-2', '26.1-rc-1', '26.1-snapshot-11', '26.1-snapshot-10', '26.1-snapshot-9', '26.1-snapshot-8', '26.1-snapshot-7', '26.1-snapshot-6', '26.1-snapshot-5', '26.1-snapshot-4', '26.1-snapshot-3', '26.1-snapshot-2', '26.1-snapshot-1', '25w50a', '25w49a', '25w48a', '25w47a', '25w46a', '25w45a', '24w46a', '24w45a', '24w44a', '24w43a', '24w42a', '24w41a', '24w40a', '24w39a', '24w38a', '24w37a', '24w36a', '24w35a', '24w34a', '24w33a', '1.21.4-rc-3', '1.21.4-rc-2', '1.21.4-rc-1', '1.21.4-pre-4', '1.21.4-pre-3', '1.21.4-pre-2', '1.21.4-pre-1', '1.21.2-rc-2', '1.21.2-rc-1', '1.21.2-pre-5', '1.21.2-pre-4', '1.21.2-pre-3', '1.21.2-pre-2', '1.21.2-pre-1', '24w14a', '24w13a', '24w12a', '24w11a', '24w10a', '24w09a', '24w08a', '24w07a', '24w06a', '24w05a', '24w04a', '24w03a', '23w51b', '23w51a', '23w50a', '23w49a', '23w48a', '23w47a', '23w46a', '23w45a', '23w44a', '23w43a', '23w42a', '23w41a', '23w40a', '23w39a', '23w38a', '23w37a', '23w36a', '23w35a', '23w34a', '23w33a', '23w32a', '23w31a', '23w30a', '23w29a', '23w28a', '23w27a', '23w26a', '23w25a', '23w24a', '23w23a', '23w22a', '23w21a', '23w20a', '23w19a', '23w18a', '23w17a', '23w16a', '23w15a', '23w14a', '23w13a', '23w12a', '23w11a', '23w10a', '23w09a', '23w08a', '23w07a', '23w06a', '23w05a'];
  const old = ['b1.7.3', 'b1.7.2', 'b1.6.6', 'b1.5_01', 'b1.4_01', 'b1.3_01', 'b1.2_02', 'b1.1_02', 'b1.0.2', 'a1.2.6', 'a1.2.5', 'a1.2.4_01', 'a1.2.3_04', 'a1.2.2b', 'a1.2.1_01', 'a1.2.0_02', 'a1.1.2_01', 'a1.1.0', 'a1.0.17_04', 'a1.0.15', 'a1.0.4', 'a1.0.1_01', 'a1.0.0', 'inf-20100618', 'inf-20100611', 'rd-132328', 'rd-132211', 'c0.30_01c', 'c0.0.13a_03', 'c0.0.11a', 'c0.0.9a'];
  let d = new Date();
  for (const id of recent) {
    releases.push({ id, kind: 'release', releaseTime: d.toISOString() });
    d = new Date(d.getTime() - (id.startsWith('26.') ? 14 : 21) * 86400000);
  }
  let sd = new Date(d.getTime() + 7 * 86400000);
  snapshots.forEach((id, i) => {
    releases.push({ id, kind: 'snapshot', releaseTime: sd.toISOString() });
    sd = new Date(sd.getTime() - 9 * 86400000);
  });
  old.forEach((id, i) => {
    releases.push({ id, kind: id.startsWith('a') || id.startsWith('c') || id.startsWith('r') || id.startsWith('i') ? 'old_alpha' : 'old_beta', releaseTime: new Date(Date.UTC(2010, 5, 1) + (old.length - i) * 7 * 86400000).toISOString() });
  });
  const sorted = releases.sort((a, b) => (b.releaseTime || '').localeCompare(a.releaseTime || ''));
  return {
    latestRelease: '26.4.1',
    latestSnapshot: '26.4.1-rc-4',
    counts: {
      release: recent.length,
      snapshot: snapshots.length,
      old_beta: old.filter((x) => x.startsWith('b')).length,
      old_alpha: old.filter((x) => !x.startsWith('b')).length,
      total: sorted.length,
    },
    versions: sorted,
  };
})();

function emit(eventName, payload) {
  const set = listeners.get(eventName);
  if (set) for (const fn of set) fn(payload);
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function progressSequence(taskId, steps, onDone) {
  (async () => {
    let total = 0;
    for (const step of steps) {
      total = step.total || 0;
      emit('download-progress', {
        taskId,
        stage: step.stage,
        label: step.label,
        current: 0,
        total,
        percent: 0,
        indeterminate: !total,
        done: false,
        error: null,
      });
      await sleep(step.ms || 520);
      if (total) {
        emit('download-progress', {
          taskId,
          stage: step.stage,
          label: step.label,
          current: Math.round(total * 0.55),
          total,
          percent: 55,
          indeterminate: false,
          done: false,
          error: null,
        });
        await sleep(step.ms || 520);
        emit('download-progress', {
          taskId,
          stage: step.stage,
          label: step.label,
          current: total,
          total,
          percent: 100,
          indeterminate: false,
          done: false,
          error: null,
        });
        await sleep(180);
      }
    }
    onDone?.();
  })();
}

function bootstrap() {
  return {
    instances: store.instances.slice(),
    settings: { ...store.settings },
    account: store.settings.storedProfile
      ? {
          loggedIn: true,
          kind: store.settings.storedProfile.kind,
          name: store.settings.storedProfile.name,
          uuid: store.settings.storedProfile.uuid,
          offline: store.settings.storedProfile.kind === 'offline',
          ownsLicense: true,
          sessionExpiresAt: null,
          rememberedName: store.settings.storedProfile.name,
          rememberedKind: store.settings.storedProfile.kind,
        }
      : { loggedIn: false, kind: '', name: '', uuid: '', offline: false, ownsLicense: false, sessionExpiresAt: null, rememberedName: null, rememberedKind: null },
    running: [...store.running.entries()].map(([instanceId, r]) => ({ instanceId, pid: r.pid, startedAt: r.startedAt })),
    launcherVersion: '1.0.4',
    sharedDir: 'C:\\Users\\Nova\\AppData\\Roaming\\Helios\\shared',
    baseDir: 'C:\\Users\\Nova\\AppData\\Roaming\\Helios',
    platform: 'windows-x64',
    systemMemory: { totalMb: 16384, availableMb: 9400, recommendedMb: 6144, safeMaxMb: 12288 },
  };
}

const handlers = {
  async bootstrap() {
    return bootstrap();
  },
  async get_versions({ refresh }) {
    await sleep(refresh ? 700 : 120);
    return versionCatalog;
  },
  async get_loader_versions({ mcVersion, loader }) {
    await sleep(420);
    if (!['1.21.1', '1.20.1', '1.20.2', '1.19.2', '26.4.1'].includes(mcVersion)) {
      throw new Error(`${loader} не поддерживает Minecraft ${mcVersion}`);
    }
    const map = {
      fabric: ['0.20.1', '0.19.2', '0.18.4', '0.17.3', '0.16.10', '0.16.5'],
      quilt: ['0.24.0', '0.20.0-beta.9', '0.18.1-beta.9'],
      forge: ['52.1.22', '52.0.3', '51.0.33'],
      neoforge: ['21.1.219', '21.1.132', '21.1.72'],
    };
    return (map[loader] || ['1.0.0']).map((v, i) => ({ version: v, stable: i < 2 && !v.includes('beta') }));
  },
  async set_active_instance({ instanceId }) {
    store.settings.activeInstance = instanceId;
  },
  async create_instance({ input }) {
    await sleep(350);
    const inst = {
      id: `a3f1c2d4-${String(Math.floor(Math.random() * 9000) + 1000)}-4a1b-9c3d-${String(Math.floor(Math.random() * 900000) + 100000)}`,
      name: input.name,
      avatar: input.avatar || 'default',
      versionId: input.versionId,
      loader: input.loader || 'vanilla',
      loaderVersion: input.loaderVersion || null,
      memoryMb: input.memoryMb || 4096,
      createdAt: new Date().toISOString(),
      lastPlayed: null,
      playtimeSecs: 0,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: input.resolution || null,
      notes: '',
    };
    store.instances.unshift(inst);
    store.settings.activeInstance = inst.id;
    return bootstrap();
  },
  async update_instance({ instanceId, input }) {
    const inst = store.instances.find((i) => i.id === instanceId);
    if (!inst) throw new Error('Инстанс не найден');
    Object.assign(inst, {
      name: input.name,
      avatar: input.avatar || inst.avatar || 'default',
      memoryMb: input.memoryMb,
      resolution: input.resolution,
      optimizeJvm: input.optimizeJvm,
      customJvmArgs: String(input.customJvmArgs || '').split(/\s+/).filter(Boolean),
      notes: input.notes,
    });
    return bootstrap();
  },
  async delete_instance({ instanceId }) {
    if (store.running.has(instanceId)) throw new Error('Нельзя удалить инстанс, пока игра запущена');
    store.instances = store.instances.filter((i) => i.id !== instanceId);
    delete store.mods[instanceId];
    if (store.settings.activeInstance === instanceId) store.settings.activeInstance = store.instances[0]?.id || null;
    return bootstrap();
  },
  async duplicate_instance({ instanceId }) {
    const src = store.instances.find((i) => i.id === instanceId);
    if (!src) throw new Error('Инстанс не найден');
    const copy = { ...src, id: `dup-${Date.now()}`, name: `${src.name} (копия)`, lastPlayed: null, playtimeSecs: 0, createdAt: new Date().toISOString() };
    store.instances.splice(store.instances.indexOf(src) + 1, 0, copy);
    store.mods[copy.id] = (store.mods[src.id] || []).map((m) => ({ ...m }));
    store.settings.activeInstance = copy.id;
    return bootstrap();
  },
  async save_ms_client_id({ msClientId }) {
    store.settings.msClientId = String(msClientId || '').trim();
    return bootstrap();
  },
  async save_settings({ patch }) {
    if (patch && typeof patch === 'object') {
      if (typeof patch.defaultMemoryMb === 'number') store.settings.defaultMemoryMb = Math.min(65536, Math.max(512, Math.round(patch.defaultMemoryMb)));
      if ('javaPath' in patch) store.settings.javaPath = patch.javaPath || null;
      if (typeof patch.msClientId === 'string') store.settings.msClientId = patch.msClientId.trim();
      if (typeof patch.optimizeJvm === 'boolean') store.settings.optimizeJvm = patch.optimizeJvm;
      if (typeof patch.liquidGlass === 'boolean') store.settings.liquidGlass = patch.liquidGlass;
      if (typeof patch.reduceMotion === 'boolean') store.settings.reduceMotion = patch.reduceMotion;
      if (typeof patch.showCosmos === 'boolean') store.settings.showCosmos = patch.showCosmos;
      if (typeof patch.theme === 'string') {
        store.settings.theme = ['minecraft', 'newyear'].includes(patch.theme) ? patch.theme : 'observatory';
      }
    }
    return bootstrap();
  },
  async open_instance_folder() {
    return null;
  },
  async open_external() {
    return null;
  },
  async launch_instance({ instanceId, taskId }) {
    const inst = store.instances.find((i) => i.id === instanceId);
    if (!inst) throw new Error('Инстанс не найден');
    if (store.settings.activeInstance !== instanceId) store.settings.activeInstance = instanceId;
    if (inst.lastPlayed == null) {
      // First launch shows the full preparation sequence.
      progressSequence(
        taskId,
        [
          { stage: 'manifest', label: 'Получение описания версии…', ms: 420 },
          { stage: 'loader', label: `Подготовка ${inst.loader} для ${inst.versionId}…`, total: 0, ms: 600 },
          { stage: 'java', label: 'Скачивание Java 21…', total: 187000000, ms: 650 },
          { stage: 'client', label: `Скачивание клиента Minecraft ${inst.versionId}…`, total: 27600000, ms: 600 },
          { stage: 'libraries', label: 'Проверка библиотек и нативных модулей…', total: 48000000, ms: 560 },
          { stage: 'natives', label: 'Распаковка нативных библиотек…', ms: 380 },
          { stage: 'assets', label: 'Проверка ресурсов Minecraft…', total: 590000000, ms: 700 },
        ],
        () => finishStart(instanceId, taskId)
      );
      return;
    }
    progressSequence(
      taskId,
      [
        { stage: 'manifest', label: 'Проверка версии и библиотек…', ms: 280 },
        { stage: 'assets', label: 'Проверка ресурсов игры…', total: 590000000, ms: 380 },
      ],
      () => finishStart(instanceId, taskId)
    );
  },
  async stop_game({ instanceId }) {
    const r = store.running.get(instanceId);
    if (!r) throw new Error('Этот инстанс сейчас не запущен');
    clearInterval(r.timer);
    store.running.delete(instanceId);
    emit('game-exit', { instanceId, code: 0, error: null, playtimeSecs: 120 });
  },
  async read_game_log() {
    return ['[12:04:10] [main/INFO] [Helios] Launching Minecraft 26.4.1', '[12:04:11] [main/INFO] Loading 0 mods', '[12:04:13] [Render thread/INFO] OpenAL initialized on device OpenAL Soft', '[12:04:15] [Render thread/INFO] Created: 2560x1440 minecraft:window', '[12:04:22] [Server thread/INFO] Preparing spawn area: 84%', '[12:04:26] [Render thread/INFO] Sound engine started'];
  },
  async modrinth_search({ query, projectType, loader, gameVersion, index, offset, limit }) {
    await sleep(480);
    if (window.__mockFailSearch) throw new Error('Не удалось связаться с Modrinth: проверьте подключение');
    let list = allHits[projectType] || [];
    if (gameVersion) list = list.filter((h) => (h.versions || []).includes(gameVersion) || h.projectType === 'modpack' || h.projectType === 'shader' || h.projectType === 'resourcepack');
    if (loader && (projectType === 'mod' || projectType === 'modpack')) list = list.filter((h) => (h.categories || []).includes(loader));
    if (projectType === 'mod' && gameVersion && !['1.21.1', '1.20.1', '26.4.1'].includes(gameVersion)) list = [];
    if (query) {
      const q = query.toLowerCase();
      list = list.filter((h) => `${h.title} ${h.description} ${h.slug}`.toLowerCase().includes(q));
    }
    list = [...list].sort((a, b) => (index === 'follows' ? b.follows - a.follows : index === 'newest' ? b.dateModified.localeCompare(a.dateModified) : b.downloads - a.downloads));
    return { hits: list.slice(offset, offset + limit), offset, limit, totalHits: list.length };
  },
  async modrinth_project({ projectId }) {
    await sleep(380);
    const hit = hitById(projectId);
    if (!hit) throw new Error('Проект не найден в предпросмотре');
    return makeProject(hit);
  },
  async modrinth_versions({ projectId }) {
    await sleep(260);
    const hit = hitById(projectId);
    if (!hit) return [];
    return makeVersions(hit);
  },
  async list_instance_mods({ instanceId }) {
    await sleep(140);
    return (store.mods[instanceId] || []).slice();
  },
  async install_mod({ instanceId, projectId, versionId }) {
    await sleep(650);
    const hit = hitById(projectId);
    if (!hit) throw new Error('Мод не найден');
    const versions = makeVersions(hit);
    const v = versions.find((x) => x.id === versionId) || versions[0];
    const list = store.mods[instanceId] || (store.mods[instanceId] = []);
    const existing = list.findIndex((m) => m.projectId === projectId);
    const record = {
      projectId,
      title: hit.title,
      versionId: v.id,
      versionNumber: v.versionNumber,
      filename: v.files[0].filename,
      projectType: hit.projectType,
      iconUrl: hit.iconUrl,
      installedAt: new Date().toISOString(),
      fileSize: v.files[0].size,
    };
    if (existing >= 0) list[existing] = record;
    else list.unshift(record);
    return list;
  },
  async remove_mod({ instanceId, projectType, filename }) {
    await sleep(220);
    store.mods[instanceId] = (store.mods[instanceId] || []).filter((m) => !(m.projectType === projectType && m.filename === filename));
    return store.mods[instanceId];
  },
  async install_modpack({ versionId }) {
    await sleep(900);
    const hit = packHits[0];
    const inst = {
      id: `pack-${Date.now()}`,
      name: hit.title,
      avatar: 'default',
      versionId: '1.20.1',
      loader: 'neoforge',
      loaderVersion: '47.1.106',
      memoryMb: 8192,
      createdAt: new Date().toISOString(),
      lastPlayed: null,
      playtimeSecs: 0,
      optimizeJvm: true,
      customJvmArgs: [],
      resolution: null,
      notes: `Модпак «${hit.title}» · 2.4.1`,
    };
    store.instances.unshift(inst);
    store.settings.activeInstance = inst.id;
    return bootstrap();
  },
  async get_modpack_meta() {
    return null;
  },
  async auth_logout() {
    store.settings.storedProfile = null;
    store.settings.offlineLicenseConfirmed = false;
    return {
      ...bootstrap(),
      account: { loggedIn: false, kind: '', name: '', uuid: '', offline: false, ownsLicense: false, sessionExpiresAt: null, rememberedName: null, rememberedKind: null },
    };
  },
  async auth_offline({ username, licenseConfirmed }) {
    if (!licenseConfirmed) throw new Error('Подтвердите лицензию');
    await sleep(300);
    store.settings.storedProfile = { kind: 'offline', name: username, uuid: 'e0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5' };
    store.settings.offlineLicenseConfirmed = true;
    return { loggedIn: true, kind: 'offline', name: username, uuid: 'e0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5', offline: true, ownsLicense: true, sessionExpiresAt: null };
  },
  async auth_start_device() {
    await sleep(500);
    return { userCode: 'K7Q9-PX24', verificationUri: 'https://www.microsoft.com/link', expiresIn: 900, interval: 5, message: '' };
  },
  async auth_poll_device() {
    await sleep(200);
    return { status: 'pending' };
  },
  async skins_search({ mode, query, page = 1, limit = 24 }) {
    await sleep(260);
    const items = mockSkins.filter((s) => !query || s.name.toLowerCase().includes(String(query).toLowerCase()));
    return {
      items: items.slice(0, limit).map((s) => ({
        ...s,
        saved: (store.savedSkins || []).some((x) => x.hash === s.hash),
        applied: store.settings.activeSkin?.hash === s.hash,
      })),
      page,
      perPage: limit,
      total: mode === 'all' ? 7144614 : items.length,
      lastPage: mode === 'all' ? 297693 : 1,
      hasMore: mode === 'all' && page < 297693,
      source: mode === 'all' || mode === 'search' ? 'mineskin' : 'crafty',
    };
  },
  async skins_tags() {
    return [{ slug: 'christmas', name: 'Christmas', skinsCount: 1457 }];
  },
  async skins_list_saved() {
    return (store.savedSkins || []).slice();
  },
  async skins_read_data({ idOrHash }) {
    const found = mockSkins.find((s) => s.hash === idOrHash || s.id === idOrHash) || (store.savedSkins || []).find((s) => s.hash === idOrHash || s.id === idOrHash);
    return found?.dataUrl || mockSkinDataUrl('#4b5563', '#e5e7eb', '#1f2937');
  },
  async skins_save({ hash, name, variant, source }) {
    store.savedSkins = store.savedSkins || [];
    const rec = { id: hash, name, hash, variant: variant || 'classic', legacy: false, source: source || 'crafty', savedAt: new Date().toISOString(), fileSize: 1240 };
    store.savedSkins = [rec, ...store.savedSkins.filter((s) => s.id !== hash)];
    return rec;
  },
  async skins_import({ name, variant, pngBase64 }) {
    store.savedSkins = store.savedSkins || [];
    const id = `local-${Date.now()}`;
    const rec = { id, name: name || 'Мой скин', hash: id, variant: variant || 'classic', legacy: false, source: 'local', savedAt: new Date().toISOString(), fileSize: Math.round((pngBase64 || '').length * 0.75), dataUrl: pngBase64 };
    store.savedSkins.unshift(rec);
    return rec;
  },
  async skins_delete({ skinId }) {
    store.savedSkins = (store.savedSkins || []).filter((s) => s.id !== skinId);
    if (store.settings.activeSkin?.id === skinId) store.settings.activeSkin = null;
    return store.savedSkins;
  },
  async skins_export({ name }) {
    return `C:\\Users\\Demo\\Downloads\\${name || 'skin'}.png`;
  },
  async skins_apply({ hashOrId, name, variant, source }) {
    const rec = { id: hashOrId, name, hash: hashOrId, variant: variant || 'classic', source: source || 'crafty', appliedAt: new Date().toISOString(), appliedOnline: false };
    store.settings.activeSkin = rec;
    return { appliedOnline: false, activeSkin: rec, message: 'Скин сохранён локально (демо-режим).' };
  },
  async skins_open_folder() {
    return null;
  },
  async check_updates() {
    const repo = store.settings.updateRepo || 'mikkya2123-ship-it/Helios-Releases';
    return {
      configured: true,
      isDefaultRepo: !store.settings.updateRepo,
      repo,
      currentVersion: '1.0.4',
      latestVersion: '1.0.4',
      hasUpdate: false,
    };
  },
  async download_and_run_update() {
    throw new Error('Установка обновлений недоступна в режиме предпросмотра.');
  },
  async save_update_repo({ repo }) {
    store.settings.updateRepo = String(repo || '').trim();
    return bootstrap();
  },
  async analyze_crash() {
    const params = new URLSearchParams(location.search);
    if (window.__mockCrashOnlyUnknown || params.get('mockCrash') === 'unknown') {
      return {
        found: true,
        sourceName: 'latest.log',
        sourceKind: 'log',
        analyzedAt: new Date().toISOString(),
        issues: [
          {
            id: 'unknown',
            severity: 'info',
            title: 'Неизвестная причина завершения',
            summary: 'Автоматически точную причину определить не удалось.',
            detail: 'Обычно проблема видна в строках Exception или Caused by.',
            fixKind: 'open_folder',
            fixLabel: 'Открыть папку сборки',
            fixPayload: '',
          },
        ],
        excerpt: 'Connecting to friends-smp.aternos.me, 27552\nConnected to a vanilla server. Catching up missing behaviour.',
      };
    }
    return {
      found: true,
      sourceName: 'latest.log',
      sourceKind: 'log',
      analyzedAt: new Date().toISOString(),
      issues: [
        {
          id: 'missing-mod-fabric-api',
          severity: 'critical',
          title: 'Не хватает мода «Fabric API»',
          summary: 'Мод «Sodium» не запускается без «Fabric API».',
          detail: 'Нажмите кнопку ниже — Helios сам найдёт и поставит «Fabric API» вместе со всеми зависимостями.',
          fixKind: 'install_mod',
          fixLabel: 'Поставить «Fabric API»',
          fixPayload: 'fabric-api',
        },
        {
          id: 'missing-mod-cloth-config',
          severity: 'critical',
          title: 'Не хватает мода «Cloth Config»',
          summary: 'Мод «Better Combat» не запускается без «Cloth Config».',
          detail: 'Нажмите кнопку ниже — Helios сам найдёт и поставит «Cloth Config» вместе со всеми зависимостями.',
          fixKind: 'install_mod',
          fixLabel: 'Поставить «Cloth Config»',
          fixPayload: 'cloth-config',
        },
      ],
      excerpt: "Mod 'Sodium' (sodium) 0.5.8 requires version 0.14.0 or later of fabric-api, which is missing!\nMod 'Better Combat' (bettercombat) 1.8.0 requires any version of cloth-config, which is missing!",
    };
  },
  async disable_mod({ instanceId, filename }) {
    store.mods[instanceId] = (store.mods[instanceId] || []).filter((m) => m.filename !== filename);
    return { movedTo: filename, mods: (store.mods[instanceId] || []).slice() };
  },
  async check_mod_updates() {
    return [];
  },
  async update_all_mods() {
    return { updatedCount: 0, skipped: [], backupId: null, worldBackupsCreated: 0 };
  },
  async list_mod_backups() {
    return [];
  },
  async rollback_mod_backup({ instanceId }) {
    return (store.mods[instanceId] || []).slice();
  },
  async install_preset_mods({ presets }) {
    return { installed: presets || [], skipped: [] };
  },
  async auto_install_missing_mod({ instanceId, slug, targetVersion }) {
    store._preflightFixed = true;
    return { installed: [targetVersion ? `${slug} (${targetVersion})` : slug], mods: (store.mods[instanceId] || []).slice() };
  },
  async cleanup_scan_mods({ instanceId }) {
    await sleep(320);
    store._disabledMods = store._disabledMods || {};
    const dis = store._disabledMods[instanceId] || [];
    const cands = store._cleanupDone?.[instanceId]
      ? []
      : [
          {
            filename: 'MRU-1.0.4+1.20.1+forge.jar',
            title: 'MRU',
            version: '1.0.4',
            kind: 'orphan_library',
            severity: 'medium',
            reason: 'Неиспользуемая библиотека — от неё не зависит ни один оставшийся мод',
            fileSize: 287393,
            autoSelected: true,
          },
          {
            filename: 'yet_another_config_lib_v3-3.6.6+1.20.1-forge.jar',
            title: 'YetAnotherConfigLib',
            version: '3.6.6',
            kind: 'orphan_library',
            severity: 'medium',
            reason: 'Неиспользуемая библиотека — от неё не зависит ни один оставшийся мод',
            fileSize: 1105891,
            autoSelected: true,
          },
          {
            filename: 'waystones-forge-1.20.1-14.0.0.jar',
            title: 'Waystones',
            version: '14.0.0',
            kind: 'duplicate',
            severity: 'high',
            reason: 'Дубликат «Waystones» — оставляем 14.1.21',
            fileSize: 512000,
            autoSelected: true,
          },
        ];
    return {
      totalMods: (store.mods[instanceId] || []).length + cands.length,
      totalBytes: 8420000,
      candidates: cands,
      reclaimableBytes: cands.reduce((s, x) => s + x.fileSize, 0),
      disabledMods: dis,
      usedModrinth: true,
      serverManifestName: 'Aternos друзей',
    };
  },
  async cleanup_apply_mods({ instanceId, items }) {
    await sleep(320);
    store._disabledMods = store._disabledMods || {};
    store._cleanupDone = store._cleanupDone || {};
    store._cleanupDone[instanceId] = true;
    const list = store._disabledMods[instanceId] || [];
    for (const it of items || []) {
      list.unshift({
        storedName: it.filename,
        originalName: it.filename,
        title: it.title || it.filename,
        kind: it.kind || 'orphan_library',
        reason: it.reason || 'Отключён очисткой',
        disabledAt: new Date().toISOString(),
        fileSize: 380000,
      });
    }
    store._disabledMods[instanceId] = list;
    return {
      disabledCount: (items || []).length,
      deletedParts: 0,
      freedBytes: 1905284,
      disabledMods: list,
      mods: (store.mods[instanceId] || []).slice(),
    };
  },
  async cleanup_restore_mod({ instanceId, storedName }) {
    await sleep(220);
    store._disabledMods = store._disabledMods || {};
    store._disabledMods[instanceId] = (store._disabledMods[instanceId] || []).filter((d) => d.storedName !== storedName);
    return { disabledMods: store._disabledMods[instanceId], mods: (store.mods[instanceId] || []).slice() };
  },
  async cleanup_delete_disabled({ instanceId, storedNames }) {
    await sleep(180);
    store._disabledMods = store._disabledMods || {};
    const drop = new Set(storedNames || []);
    store._disabledMods[instanceId] = (store._disabledMods[instanceId] || []).filter((d) => !drop.has(d.storedName));
    return store._disabledMods[instanceId];
  },
  async list_worlds() {
    return [
      { folder: 'survival', name: 'Солнечный мир', gameMode: 'survival', hardcore: false, seed: '42019384712', mcVersion: '1.21.1', lastPlayed: nowIso(0, 3), sizeBytes: 42 * 1024 * 1024, iconDataUrl: null, backupCount: 1 },
    ];
  },
  async backup_world({ worldFolder }) {
    return { id: `bk-${Date.now()}`, worldFolder, worldName: worldFolder, filename: `${worldFolder}.zip`, createdAt: new Date().toISOString(), sizeBytes: 18 * 1024 * 1024, reason: 'manual' };
  },
  async list_world_backups() {
    return [
      { id: 'bk-demo', worldFolder: 'survival', worldName: 'Солнечный мир', filename: 'survival-demo.zip', createdAt: nowIso(1), sizeBytes: 18 * 1024 * 1024, reason: 'manual' },
    ];
  },
  async restore_world_backup() {
    return { folder: 'survival', name: 'Солнечный мир', gameMode: 'survival', hardcore: false, seed: '42019384712', mcVersion: '1.21.1', lastPlayed: nowIso(0, 1), sizeBytes: 42 * 1024 * 1024, iconDataUrl: null, backupCount: 1 };
  },
  async delete_world_backup() {
    return [];
  },
  async list_screenshots() {
    return [];
  },
  async read_screenshot_data() {
    return '';
  },
  async copy_screenshot() {},
  async delete_screenshot() {
    return [];
  },
  async open_screenshots_folder() {},
  async save_server({ id, name, address, instanceId, extra }) {
    store.settings.servers = store.settings.servers || [];
    const ext = extra || {};
    if (id) {
      const s = store.settings.servers.find((x) => x.id === id);
      if (s) {
        s.name = name;
        s.address = address;
        s.instanceId = instanceId || null;
        if (ext.kind) s.kind = ext.kind;
        if (ext.notes !== undefined) s.notes = ext.notes || '';
        if (ext.remoteId !== undefined) s.remoteId = ext.remoteId || null;
        if (ext.panelUrl !== undefined) s.panelUrl = ext.panelUrl || null;
        if (ext.remoteDir !== undefined) s.remoteDir = ext.remoteDir || 'mods';
        if (ext.localModsDir !== undefined) s.localModsDir = ext.localModsDir || null;
        if (ext.sftpHost !== undefined) s.sftpHost = ext.sftpHost || null;
        if (ext.sftpPort !== undefined) s.sftpPort = ext.sftpPort || 22;
        if (ext.sftpUser !== undefined) s.sftpUser = ext.sftpUser || null;
        if (ext.sftpKeyPath !== undefined) s.sftpKeyPath = ext.sftpKeyPath || null;
        if (ext.localSoftware !== undefined) s.localSoftware = ext.localSoftware || null;
        if (ext.localMcVersion !== undefined) s.localMcVersion = ext.localMcVersion || null;
        if (ext.localMemoryMb !== undefined) s.localMemoryMb = ext.localMemoryMb || 2048;
        if (ext.clearToken) s.hasToken = false;
        else if (ext.token) s.hasToken = true;
      }
    } else {
      store.settings.servers.push({
        id: `srv-${Date.now()}`,
        name,
        address,
        instanceId: instanceId || null,
        kind: ext.kind || 'companion',
        notes: ext.notes || '',
        remoteId: ext.remoteId || null,
        panelUrl: ext.panelUrl || null,
        remoteDir: ext.remoteDir || 'mods',
        localModsDir: ext.localModsDir || null,
        sftpHost: ext.sftpHost || null,
        sftpPort: ext.sftpPort || 22,
        sftpUser: ext.sftpUser || null,
        sftpKeyPath: ext.sftpKeyPath || null,
        localSoftware: ext.localSoftware || null,
        localMcVersion: ext.localMcVersion || null,
        localLoaderVersion: null,
        localMemoryMb: ext.localMemoryMb || 2048,
        hasToken: Boolean(ext.token),
        cachedManifestAt: null,
      });
    }
    return bootstrap();
  },
  async delete_server({ id }) {
    store.settings.servers = (store.settings.servers || []).filter((x) => x.id !== id);
    return bootstrap();
  },
  async ping_server({ address }) {
    await sleep(160);
    if (String(address).includes('aternos.me')) {
      return { address, online: true, latencyMs: 42, playersOnline: 3, playersMax: 20, versionName: '1.21.1', motd: 'Выживание с друзьями · Fabric 1.21.1', favicon: null, error: null };
    }
    if (String(address).includes('exaroton.me')) {
      return { address, online: true, latencyMs: 31, playersOnline: 5, playersMax: 16, versionName: '1.21.1', motd: 'Наш SMP · Сезон 3', favicon: null, error: null };
    }
    if (String(address).includes('example.com')) {
      return { address, online: true, latencyMs: 24, playersOnline: 2, playersMax: 24, versionName: '1.20.1', motd: 'Pterodactyl · Forge 1.20.1', favicon: null, error: null };
    }
    return { address, online: false, latencyMs: null, playersOnline: 0, playersMax: 10, versionName: '1.21.1', motd: 'Локальный сервер Helios', favicon: null, error: 'офлайн' };
  },
  async exaroton_list_account_servers() {
    await sleep(320);
    return [
      { id: 'exa9f2d1', name: 'Наш SMP', address: 'sunforge.exaroton.me', status: 1, software: 'Fabric', version: '1.21.1', motd: 'Сезон 3' },
      { id: 'exa4c8a2', name: 'Архив 1.20', address: 'archive-20.exaroton.me', status: 0, software: 'Forge', version: '1.20.1', motd: 'Старый мир' },
    ];
  },
  async server_remote_status({ serverId }) {
    await sleep(220);
    if (serverId === 'srv-exaroton') {
      return {
        state: 'online',
        online: true,
        playersOnline: 5,
        playersMax: 16,
        playerNames: ['Nova', 'Dima', 'Kirill', 'Liza', 'Max'],
        software: 'Fabric',
        version: '1.21.1',
        motd: 'Наш SMP · Сезон 3',
        address: 'sunforge.exaroton.me',
        cpuPercent: null,
        memoryMb: null,
        memoryLimitMb: null,
        diskMb: null,
        uptimeSecs: 7840,
      };
    }
    if (serverId === 'srv-ptero') {
      return {
        state: 'running',
        online: true,
        playersOnline: 2,
        playersMax: 24,
        playerNames: ['Nova', 'Tester'],
        software: 'Forge',
        version: '1.20.1',
        motd: 'Pterodactyl · Forge',
        address: 'play.example.com:25565',
        cpuPercent: 34.2,
        memoryMb: 3840,
        memoryLimitMb: 6144,
        diskMb: 1842,
        uptimeSecs: 14920,
      };
    }
    return {
      state: store._localRunning ? 'online' : 'offline',
      online: Boolean(store._localRunning),
      playersOnline: store._localRunning ? 1 : 0,
      playersMax: 10,
      playerNames: store._localRunning ? ['Nova'] : [],
      software: 'fabric',
      version: '1.21.1',
      motd: 'Локальный сервер Helios',
      address: '127.0.0.1:25565',
      cpuPercent: null,
      memoryMb: null,
      memoryLimitMb: null,
      diskMb: null,
      uptimeSecs: store._localRunning ? 124 : null,
    };
  },
  async server_power({ serverId, signal }) {
    await sleep(300);
    if (serverId === 'srv-local') {
      if (signal === 'start' || signal === 'restart') {
        store._localRunning = true;
        emit('server-log', { serverId, line: '[12:15:01] [Server thread/INFO]: Starting Minecraft server on *:25565' });
        emit('server-log', { serverId, line: '[12:15:04] [Server thread/INFO]: Done (2.812s)! For help, type "help"' });
      } else {
        store._localRunning = false;
        emit('server-exit', { serverId, code: 0 });
      }
    }
  },
  async server_send_command({ serverId, command }) {
    await sleep(140);
    if (serverId === 'srv-local') {
      emit('server-log', { serverId, line: `[12:16:02] [Server thread/INFO]: Executed "${command}" -> There are 1 of a max of 10 players online: Nova` });
    }
    return 'Команда отправлена';
  },
  async server_read_log({ serverId }) {
    await sleep(180);
    return [
      `[12:10:01] [main/INFO] Loading Minecraft 1.21.1 with Fabric Loader 0.16.5`,
      `[12:10:04] [main/INFO] Loading 42 mods: fabric-api, lithium, ferritecore, voicechat...`,
      `[12:10:08] [Server thread/INFO] Starting minecraft server version 1.21.1`,
      `[12:10:12] [Server thread/INFO] Preparing level "world"`,
      `[12:10:15] [Server thread/INFO] Done (3.412s)! For help, type "help"`,
      serverId === 'srv-exaroton' ? `[12:12:41] [Server thread/INFO] Dima joined the game` : `[12:12:41] [Server thread/INFO] Server ready for connections`,
    ].join('\n');
  },
  async server_sync_diff({ serverId }) {
    await sleep(280);
    const srv = (store.settings.servers || []).find((s) => s.id === serverId);
    const source = srv?.kind === 'companion' ? 'mrpack' : srv?.kind || 'manifest';
    return {
      manifest: {
        schemaVersion: 1,
        name: srv?.name || 'Сервер',
        mcVersion: '1.21.1',
        loader: 'fabric',
        createdAt: nowIso(0, 1),
        source,
        mods: [
          { filename: 'lithium-fabric-0.15.3+mc1.21.1.jar', slug: 'lithium', title: 'Lithium', version: '0.15.3' },
          { filename: 'voicechat-fabric-1.21.1-2.5.26.jar', slug: 'simple-voice-chat', title: 'Simple Voice Chat', version: '2.5.26' },
          { filename: 'fabric-api-0.105.0+1.21.1.jar', slug: 'fabric-api', title: 'Fabric API', version: '0.105.0' },
          { filename: 'ferritecore-7.0.2-hotfix-fabric.jar', slug: 'ferritecore', title: 'FerriteCore', version: '7.0.2' },
        ],
      },
      diff: {
        matchedCount: 1,
        matched: [
          { filename: 'lithium-fabric-0.15.3+mc1.21.1.jar', slug: 'lithium', title: 'Lithium', version: '0.15.3' },
        ],
        missingOnClient: [
          { filename: 'voicechat-fabric-1.21.1-2.5.26.jar', slug: 'simple-voice-chat', title: 'Simple Voice Chat', version: '2.5.26', projectId: '9eGKb6K1' },
          { filename: 'fabric-api-0.105.0+1.21.1.jar', slug: 'fabric-api', title: 'Fabric API', version: '0.105.0', projectId: 'P7dR8mSH' },
        ],
        missingOnServer: [
          { filename: 'c2me-fabric-0.3.0.jar', slug: 'c2me-fabric', title: 'C2ME (Fabric)', version: '0.3.0', projectId: 'R6F2Y6gG' },
        ],
        versionMismatches: [
          {
            key: 'ferritecore',
            title: 'FerriteCore',
            client: { filename: 'ferritecore-7.0.0-fabric.jar', slug: 'ferritecore', title: 'FerriteCore', version: '7.0.0' },
            server: { filename: 'ferritecore-7.0.2-hotfix-fabric.jar', slug: 'ferritecore', title: 'FerriteCore', version: '7.0.2' },
          },
        ],
        clientOnlySkipped: [
          { filename: 'sodium-fabric-0.8.15+mc1.21.1.jar', slug: 'sodium', title: 'Sodium', clientOnly: true, clientOnlyReason: 'рендер-движок клиента' },
          { filename: 'iris-fabric-1.8.12+mc1.21.1.jar', slug: 'iris', title: 'Iris Shaders', clientOnly: true, clientOnlyReason: 'шейдеры клиента' },
        ],
      },
      clientCount: 5,
      serverCount: 4,
      error: null,
    };
  },
  async server_import_manifest() {
    await sleep(300);
    return { schemaVersion: 1, name: 'Импорт SMP', mcVersion: '1.21.1', loader: 'fabric', createdAt: new Date().toISOString(), source: 'mrpack', mods: [{ filename: 'voicechat-fabric.jar' }, { filename: 'fabric-api.jar' }] };
  },
  async server_export_manifest() {
    await sleep(240);
    return 'C:\\Users\\Nova\\Downloads\\sunforge-server-mods.json';
  },
  async server_export_mods_zip() {
    await sleep(320);
    return { path: 'C:\\Users\\Nova\\Downloads\\sunforge-server-mods.zip', included: 18, skippedClient: 5 };
  },
  async server_upload_mods({ filenames }) {
    await sleep(480);
    return { ok: filenames || [], failed: [] };
  },
  async server_delete_mod() {
    await sleep(220);
  },
  async server_install_missing_on_client({ queries }) {
    await sleep(600);
    return { ok: queries || [], failed: [] };
  },
  async server_preflight_check() {
    await sleep(220);
    const params = new URLSearchParams(location.search);
    const mode = store._preflightFixed ? 'ready' : (params.get('mockPreflight') || 'issues');
    if (mode === 'ready') {
      return {
        status: 'ready',
        headline: 'Готово к запуску',
        detail: 'Minecraft 1.20.1 и все моды сервера (10) совпадают. Пропущено серверных/необязательных: 13.',
        source: 'forge_ping',
        serverOnline: true,
        latencyMs: 80,
        serverMcVersion: '1.20.1',
        serverLoader: 'forge',
        clientMcVersion: '1.20.1',
        clientLoader: 'forge',
        checkedCount: 10,
        ignoredCount: 13,
        truncated: false,
        missingMods: [],
        versionMismatches: [],
      };
    }
    if (mode === 'offline') {
      return {
        status: 'offline',
        headline: 'Сервер выключен',
        detail: 'Включите сервер, чтобы Helios заранее проверил все моды и версии до запуска игры — или импортируйте .mrpack/JSON.',
        source: 'none',
        serverOnline: false,
        latencyMs: null,
        serverMcVersion: null,
        serverLoader: null,
        clientMcVersion: '1.20.1',
        clientLoader: 'forge',
        checkedCount: 0,
        ignoredCount: 0,
        truncated: false,
        missingMods: [],
        versionMismatches: [],
      };
    }
    return {
      status: 'issues',
      headline: 'Нужно поправить перед входом (2)',
      detail: 'Helios заранее сравнил ваши моды с сервером (10 проверено, 13 серверных/оптимизационных пропущено). Нажмите «Исправить автоматически» — все нужные версии поставятся разом.',
      source: 'forge_ping',
      serverOnline: true,
      latencyMs: 80,
      serverMcVersion: '1.20.1',
      serverLoader: 'forge',
      clientMcVersion: '1.20.1',
      clientLoader: 'forge',
      checkedCount: 10,
      ignoredCount: 13,
      truncated: false,
      missingMods: [
        {
          modId: 'carryon',
          slug: 'carry-on',
          title: 'Carry On',
          clientVersion: null,
          targetVersion: '2.1.2.7',
          required: true,
          reason: 'Обязательный мод сервера — отсутствует на ПК',
        },
      ],
      versionMismatches: [
        {
          modId: 'sophisticatedbackpacks',
          slug: 'sophisticated-backpacks',
          title: 'Sophisticated Backpacks',
          clientVersion: '3.26.27.2293',
          targetVersion: '3.26.22.2264',
          required: true,
          reason: 'У вас 3.26.27.2293, на сервере 3.26.22.2264',
        },
      ],
    };
  },
  async server_analyze_kick() {
    await sleep(280);
    const params = new URLSearchParams(location.search);
    const kind = window.__mockKickKind || params.get('mockKick') || 'mod_mismatch';
    if (kind === 'dyn_ip') {
      return {
        found: true,
        kind: 'dyn_ip',
        title: 'Aternos попросил динамический адрес',
        summary: 'Вместо обычного адреса сервер просит зайти через spookfish.aternos.host:27552.',
        detail: 'Нажмите «Войти через этот адрес» — Helios сразу запустит игру напрямую. Чтобы постоянно заходить по *.aternos.me, можно сменить DNS в Windows на 1.1.1.1 или 8.8.8.8.',
        missingSlugs: [],
        suggestedAddress: 'spookfish.aternos.host:27552',
        excerpt: 'Try to connect using this address:\nspookfish.aternos.host:27552\naternos.org/connect',
      };
    }
    if (kind === 'aternos_redirect_hint') {
      return {
        found: true,
        kind: 'aternos_redirect_hint',
        title: 'Aternos отклонил вход на уровне прокси',
        summary: 'Minecraft не записывает текст экрана Aternos в latest.log — обычно там указан временный адрес вида *.aternos.host:порт.',
        detail: 'Вставьте ниже адрес (или весь текст ошибки с экрана игры) — Helios сам вытащит *.aternos.host:порт и зайдёт через него. Постоянное решение: DNS 1.1.1.1 или 8.8.8.8.',
        missingSlugs: [],
        suggestedAddress: null,
        excerpt: 'Connecting to friends-smp.aternos.me, 27552\nConnected to a vanilla server. Catching up missing behaviour.',
      };
    }
    if (kind === 'mod_version_mismatch') {
      return {
        found: true,
        kind: 'mod_version_mismatch',
        title: 'Не совпадают версии модов с сервером',
        summary: 'Разные версии: sophisticated-backpacks (сервер: 3.26.22.2264), sophisticated-core (сервер: 1.5.42.2509).',
        detail: 'Helios прочитал debug.log и знает точные версии сервера. Нажмите «Исправить автоматически» — он скачает нужные версии с Modrinth и уберёт старые файлы в отключённые.',
        missingSlugs: [],
        versionFixes: [
          { modId: 'sophisticatedbackpacks', slug: 'sophisticated-backpacks', targetVersion: '3.26.22.2264' },
          { modId: 'sophisticatedcore', slug: 'sophisticated-core', targetVersion: '1.5.42.2509' },
        ],
        serverModIds: ['sophisticatedbackpacks', 'sophisticatedcore', 'waystones', 'corpse'],
        suggestedAddress: null,
        excerpt: "Channel 'sophisticatedbackpacks:channel' : Version test of '3.26.22.2264' from server : REJECTED\nChannel 'sophisticatedcore:channel' : Version test of '1.5.42.2509' from server : REJECTED",
      };
    }
    if (kind === 'auth') {
      return {
        found: true,
        kind: 'auth',
        title: 'Сервер требует лицензию Microsoft',
        summary: 'У сервера включён режим online-mode=true, а сейчас используется локальный профиль.',
        detail: 'Войдите через Microsoft в Helios или включите пиратский режим в настройках сервера.',
        missingSlugs: [],
        suggestedAddress: null,
        excerpt: 'Disconnected: Failed to verify username!',
      };
    }
    return {
      found: true,
      kind: 'mod_mismatch',
      title: 'Не совпадают моды с сервером',
      summary: 'Обнаружено несовпадение по модам: simple-voice-chat, waystones.',
      detail: 'Нажмите «Исправить автоматически» ниже — Helios скачает недостающие моды вместе с зависимостями.',
      missingSlugs: ['simple-voice-chat', 'waystones'],
      suggestedAddress: null,
      excerpt: 'Internal Exception: incompatible mod set — missing voicechat, waystones',
    };
  },
  async pick_folder_for_server() {
    return 'D:\\MinecraftServer\\mods';
  },
  async pick_ssh_key_file() {
    return 'C:\\Users\\Nova\\.ssh\\id_ed25519';
  },
  async local_server_get_info() {
    await sleep(140);
    return {
      jarReady: true,
      eulaAccepted: true,
      running: Boolean(store._localRunning),
      pid: store._localRunning ? 24112 : null,
      properties: {
        motd: 'Локальный сервер Helios',
        serverPort: 25565,
        maxPlayers: 10,
        onlineMode: true,
        difficulty: 'normal',
        gamemode: 'survival',
        pvp: true,
        whiteList: false,
        viewDistance: 10,
        levelName: 'world',
      },
      dir: 'C:\\Users\\Nova\\AppData\\Roaming\\Helios\\local-servers\\srv-local',
    };
  },
  async local_server_prepare({ software, mcVersion }) {
    await sleep(500);
    return `${software} · ${mcVersion}`;
  },
  async local_server_save_props({ props }) {
    await sleep(220);
    return props;
  },
  async local_server_backup_world() {
    await sleep(420);
    return 'world-20261226-061000.zip';
  },
  async local_server_open_folder() {
    return null;
  },
  async export_instance_mrpack() {
    return null;
  },
  async import_instance_mrpack() {
    return null;
  },
  async set_instance_skin({ instanceId, skinId }) {
    const inst = store.instances.find((i) => i.id === instanceId);
    if (inst) inst.skinId = skinId || null;
    return bootstrap();
  },
  async window_control() {},
};

function mockSkinDataUrl(primary, skin, hair) {
  const c = document.createElement('canvas');
  c.width = 64;
  c.height = 64;
  const g = c.getContext('2d');
  g.fillStyle = skin;
  g.fillRect(8, 8, 8, 8);
  g.fillRect(0, 8, 8, 8);
  g.fillRect(16, 8, 8, 8);
  g.fillRect(24, 8, 8, 8);
  g.fillStyle = hair;
  g.fillRect(8, 0, 8, 8);
  g.fillRect(8, 8, 8, 2);
  g.fillRect(0, 8, 8, 4);
  g.fillRect(16, 8, 8, 4);
  g.fillRect(24, 8, 8, 6);
  g.fillStyle = '#111827';
  g.fillRect(9, 12, 2, 1);
  g.fillRect(13, 12, 2, 1);
  g.fillStyle = primary;
  g.fillRect(20, 20, 8, 12);
  g.fillRect(32, 20, 8, 12);
  g.fillRect(44, 20, 4, 12);
  g.fillRect(36, 52, 4, 12);
  g.fillStyle = '#1f2937';
  g.fillRect(4, 20, 4, 12);
  g.fillRect(20, 52, 4, 12);
  return c.toDataURL('image/png');
}

const mockSkins = [
  ['Скин Рыцарь', '#64748b', '#f1d4c2', '#1e293b', false, 18420, 62300],
  ['Скин Неон', '#0f766e', '#e7c6b0', '#0b1120', true, 12910, 41200],
  ['Скин Закат', '#b45309', '#f3d8c4', '#451a03', true, 9840, 29400],
  ['Скин Обсерватория', '#374151', '#d6b49d', '#09090b', false, 24100, 89500],
  ['Скин Изумруд', '#166534', '#f1d4c2', '#14532d', false, 7310, 22100],
  ['Скин Кварц', '#52525b', '#fde2d0', '#e4e4e7', true, 15200, 51800],
].map(([name, primary, skin, hair, slim, playersCount, views], i) => {
  const hash = `000000000000000000000000000000000000000000000000000000000000000${i + 1}`;
  return {
    id: hash,
    source: 'crafty',
    name,
    hash,
    textureUrl: '',
    dataUrl: mockSkinDataUrl(primary, skin, hair),
    slim,
    legacy: false,
    playersCount,
    views,
    upvotes: Math.round(playersCount / 20),
    author: name.replace('Скин ', ''),
  };
});

function finishStart(instanceId, taskId) {
  const inst = store.instances.find((i) => i.id === instanceId);
  const startedAt = Math.floor(Date.now() / 1000);
  inst.lastPlayed = new Date().toISOString();
  const timer = setInterval(() => {}, 1e9);
  store.running.set(instanceId, { pid: 18420 + Math.floor(Math.random() * 500), startedAt, timer });
  emit('download-progress', {
    taskId,
    stage: 'done',
    label: 'Игра запущена',
    current: 1,
    total: 1,
    percent: 100,
    indeterminate: false,
    done: true,
    error: null,
  });
  if (window.__mockLaunchFail && inst.name === 'Лунная мастерская') {
    clearInterval(timer);
    store.running.delete(instanceId);
    emit('download-progress', { taskId, stage: 'error', label: 'Запуск не удался', current: 0, total: 0, percent: 0, indeterminate: true, done: true, error: 'Не удалось скачать клиент Minecraft: Не удалось подключиться к piston-data.mojang.com: соединение сброшено' });
    return;
  }
  setTimeout(() => {
    emit('game-started', { instanceId, pid: store.running.get(instanceId)?.pid || 18420, startedAt });
    emit('game-log', { instanceId, line: '[12:04:10] [main/INFO] [Helios] Launching Minecraft' });
  }, 350);
}

window.__heliosMock = {
  invoke(command, args) {
    const fn = handlers[command];
    if (!fn) return Promise.reject(new Error(`Mock command not implemented: ${command}`));
    return Promise.resolve().then(() => fn(args || {}));
  },
  listen(eventName, handler) {
    if (!listeners.has(eventName)) listeners.set(eventName, new Set());
    listeners.get(eventName).add(handler);
    return Promise.resolve(() => listeners.get(eventName)?.delete(handler));
  },
  emit,
  store,
  reset() {
    store.settings.activeInstance = store.instances[0].id;
    for (const r of store.running.values()) clearInterval(r.timer);
    store.running.clear();
  },
};
