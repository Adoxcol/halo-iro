export type ThemeId =
  | 'light'
  | 'dark'
  | 'forest_grove'
  | 'retro_crt'
  | 'cotton_candy'
  | 'slate_dusk'
  | 'sandstone'
  | 'nordic_spruce'
  | 'terracotta_olive'
  | 'dusty_rose'
  | 'ochre_mineral'
  | 'sage_espresso'
  | 'muted_plum'
  | 'warm_umber';

export interface ThemeDefinition {
  id: ThemeId;
  name: string;
  role: string;
  isDark: boolean;
  swatches: [string, string, string];
}

export interface HardwarePalette {
  caseBg: string;
  caseBorder: string;
  wellBg: string;
  bladeBg: string;
  hubBg: string;
  keycapBg: string;
  ledOff: string;
  ledOffRing: string;
  pinBg: string;
}

export const THEMES: ThemeDefinition[] = [
  {
    id: 'light',
    name: 'Halo Iro Light',
    role: 'Muted daylight',
    isDark: false,
    swatches: ['#EAECEF', '#2D3440', '#4A576B'],
  },
  {
    id: 'dark',
    name: 'Halo Iro Dark',
    role: 'Soft slate dark',
    isDark: true,
    swatches: ['#1F232C', '#282D38', '#A6B2C4'],
  },
  {
    id: 'forest_grove',
    name: 'Forest Grove',
    role: 'Sage & fern',
    isDark: false,
    swatches: ['#D5DDD0', '#E8EEE4', '#345C44'],
  },
  {
    id: 'retro_crt',
    name: 'Retro CRT',
    role: 'Muted navy & phosphor',
    isDark: true,
    swatches: ['#161D33', '#202A46', '#8FC182'],
  },
  {
    id: 'cotton_candy',
    name: 'Cotton Candy',
    role: 'Pastel plum',
    isDark: false,
    swatches: ['#F2E8F1', '#EBDDF0', '#403158'],
  },
  {
    id: 'slate_dusk',
    name: 'Slate Dusk',
    role: 'Cool indigo dusk',
    isDark: true,
    swatches: ['#1A2130', '#242D40', '#8EA7D1'],
  },
  {
    id: 'sandstone',
    name: 'Sandstone Linen',
    role: 'Warm stone & clay',
    isDark: false,
    swatches: ['#E2DCD2', '#EEE9E0', '#51695C'],
  },
  {
    id: 'nordic_spruce',
    name: 'Nordic Spruce',
    role: 'Muted spruce teal',
    isDark: true,
    swatches: ['#172321', '#21312E', '#7AB8A8'],
  },
  {
    id: 'terracotta_olive',
    name: 'Terracotta & Olive',
    role: 'Raw linen & clay',
    isDark: false,
    swatches: ['#EAE2D6', '#657557', '#B46E52'],
  },
  {
    id: 'dusty_rose',
    name: 'Dusty Rose & Clay',
    role: 'Soft blush & sage',
    isDark: false,
    swatches: ['#EFE5E4', '#9E6E74', '#7E8B7B'],
  },
  {
    id: 'ochre_mineral',
    name: 'Ochre & Mineral',
    role: 'Warm putty & slate',
    isDark: false,
    swatches: ['#E6E3DC', '#A8824B', '#58707C'],
  },
  {
    id: 'sage_espresso',
    name: 'Espresso & Sage',
    role: 'Roasted earth & fern',
    isDark: true,
    swatches: ['#211D1B', '#8BA58B', '#C98C6B'],
  },
  {
    id: 'muted_plum',
    name: 'Dusky Plum & Mauve',
    role: 'Velvet plum & mist',
    isDark: true,
    swatches: ['#211C26', '#B892A9', '#8FA6B8'],
  },
  {
    id: 'warm_umber',
    name: 'Umber & Driftwood',
    role: 'Warm umber & moss',
    isDark: true,
    swatches: ['#201E1A', '#C0A27A', '#7F9C8E'],
  },
];

const HARDWARE_PALETTES: Record<ThemeId, HardwarePalette> = {
  light: {
    caseBg: '#F1F3F6',
    caseBorder: '#BCC4D1',
    wellBg: '#E3E8EF',
    bladeBg: '#D6DDE8',
    hubBg: '#E9EDF3',
    keycapBg: '#E5E9F0',
    ledOff: '#D1D8E3',
    ledOffRing: '#99A4B6',
    pinBg: '#C4A15E',
  },
  sandstone: {
    caseBg: '#F4EFE7',
    caseBorder: '#C3BBB0',
    wellBg: '#E7E1D7',
    bladeBg: '#DCD5CA',
    hubBg: '#EDE8DF',
    keycapBg: '#E8E2D7',
    ledOff: '#D7D0C4',
    ledOffRing: '#9A9083',
    pinBg: '#B58D4E',
  },
  dark: {
    caseBg: '#232834',
    caseBorder: 'rgba(205, 214, 230, 0.24)',
    wellBg: '#1B1F29',
    bladeBg: '#2F3747',
    hubBg: '#262C39',
    keycapBg: '#191D26',
    ledOff: '#1F2430',
    ledOffRing: '#56617A',
    pinBg: '#C9A465',
  },
  retro_crt: {
    caseBg: '#1E2842',
    caseBorder: 'rgba(155, 196, 146, 0.30)',
    wellBg: '#161F35',
    bladeBg: '#2B3A5B',
    hubBg: '#23304E',
    keycapBg: '#161D31',
    ledOff: '#1C253E',
    ledOffRing: '#5D7667',
    pinBg: '#D6A660',
  },
  slate_dusk: {
    caseBg: '#21293C',
    caseBorder: 'rgba(162, 186, 224, 0.26)',
    wellBg: '#192030',
    bladeBg: '#2D3A54',
    hubBg: '#242F46',
    keycapBg: '#181E2D',
    ledOff: '#1E2638',
    ledOffRing: '#576887',
    pinBg: '#CDA26D',
  },
  nordic_spruce: {
    caseBg: '#1E2E2B',
    caseBorder: 'rgba(136, 196, 180, 0.26)',
    wellBg: '#172422',
    bladeBg: '#2A403C',
    hubBg: '#213431',
    keycapBg: '#162220',
    ledOff: '#1C2A28',
    ledOffRing: '#527770',
    pinBg: '#C79B6B',
  },
  forest_grove: {
    caseBg: '#E8EEE3',
    caseBorder: '#8A9F8D',
    wellBg: '#D8E1D1',
    bladeBg: '#CBD7C6',
    hubBg: '#E1E8DB',
    keycapBg: '#D7E0D0',
    ledOff: '#C5D1BF',
    ledOffRing: '#728875',
    pinBg: '#A47D45',
  },
  cotton_candy: {
    caseBg: '#F6EDF5',
    caseBorder: '#B199C4',
    wellBg: '#EADEEF',
    bladeBg: '#DFD1EB',
    hubBg: '#F2E6F2',
    keycapBg: '#E8DCEE',
    ledOff: '#DFD3E9',
    ledOffRing: '#8D78A5',
    pinBg: '#BF9862',
  },
  terracotta_olive: {
    caseBg: '#F2ECE2',
    caseBorder: '#B6A899',
    wellBg: '#E4DCD0',
    bladeBg: '#D8CFC1',
    hubBg: '#ECE5DA',
    keycapBg: '#E6DDD0',
    ledOff: '#D4CBBD',
    ledOffRing: '#8D7F70',
    pinBg: '#B46E52',
  },
  dusty_rose: {
    caseBg: '#F5EFEF',
    caseBorder: '#C0ABAE',
    wellBg: '#EAE0E0',
    bladeBg: '#DED2D3',
    hubBg: '#EFE7E7',
    keycapBg: '#E9DFDF',
    ledOff: '#DBCFD0',
    ledOffRing: '#967F83',
    pinBg: '#A98374',
  },
  ochre_mineral: {
    caseBg: '#F0EDE6',
    caseBorder: '#B5B0A4',
    wellBg: '#E3DFD6',
    bladeBg: '#D7D3C9',
    hubBg: '#EAE7DF',
    keycapBg: '#E3DFD6',
    ledOff: '#D3CFC4',
    ledOffRing: '#888378',
    pinBg: '#A8824B',
  },
  sage_espresso: {
    caseBg: '#2B2522',
    caseBorder: 'rgba(190, 178, 166, 0.25)',
    wellBg: '#211D1A',
    bladeBg: '#39312D',
    hubBg: '#302A26',
    keycapBg: '#1F1B19',
    ledOff: '#27221F',
    ledOffRing: '#6D625A',
    pinBg: '#C98C6B',
  },
  muted_plum: {
    caseBg: '#2B2432',
    caseBorder: 'rgba(196, 174, 204, 0.25)',
    wellBg: '#211C26',
    bladeBg: '#3A3144',
    hubBg: '#302939',
    keycapBg: '#1E1924',
    ledOff: '#26202D',
    ledOffRing: '#6C5D7A',
    pinBg: '#B892A9',
  },
  warm_umber: {
    caseBg: '#2A2722',
    caseBorder: 'rgba(196, 184, 162, 0.25)',
    wellBg: '#201E1A',
    bladeBg: '#38342D',
    hubBg: '#2F2C26',
    keycapBg: '#1D1B18',
    ledOff: '#26231E',
    ledOffRing: '#6B6458',
    pinBg: '#C0A27A',
  },
};

export function getHardwarePalette(theme: ThemeId): HardwarePalette {
  return HARDWARE_PALETTES[theme] ?? HARDWARE_PALETTES.light;
}

const THEME_SET = new Set<string>(THEMES.map((t) => t.id));

export function isThemeId(value: unknown): value is ThemeId {
  return typeof value === 'string' && THEME_SET.has(value);
}

export function loadSavedTheme(
  storage: Pick<Storage, 'getItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): ThemeId {
  try {
    const raw = storage?.getItem('theme');
    return isThemeId(raw) ? raw : 'light';
  } catch {
    return 'light';
  }
}

export function saveTheme(
  theme: ThemeId,
  storage: Pick<Storage, 'setItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): void {
  try {
    storage?.setItem('theme', theme);
  } catch {}
}

export function loadUiSoundsEnabled(
  storage: Pick<Storage, 'getItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): boolean {
  try {
    const raw = storage?.getItem('halo.uiSounds');
    if (raw === '0' || raw === 'false') return false;
    return true;
  } catch {
    return true;
  }
}

export function saveUiSoundsEnabled(
  enabled: boolean,
  storage: Pick<Storage, 'setItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): void {
  try {
    storage?.setItem('halo.uiSounds', enabled ? '1' : '0');
  } catch {}
}

export function isDarkTheme(theme: ThemeId): boolean {
  return (
    theme === 'dark' ||
    theme === 'retro_crt' ||
    theme === 'slate_dusk' ||
    theme === 'nordic_spruce' ||
    theme === 'sage_espresso' ||
    theme === 'muted_plum' ||
    theme === 'warm_umber'
  );
}

export function nextTheme(current: ThemeId): ThemeId {
  const idx = THEMES.findIndex((t) => t.id === current);
  return THEMES[(idx + 1) % THEMES.length].id;
}
