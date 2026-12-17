import {effectPalette} from './effectPalette.ts';
import { hex, rgb } from './room.ts';
import { effects, type SceneProfile } from './settings.ts';
import type { EffectKind } from './types.ts';

export function presetPreviewStyle(
  profile: Pick<SceneProfile, 'effect' | 'primary_color' | 'secondary_color' | 'brightness'>,
  source: 'builtin' | 'custom',
): { background: string; filter?: string } {
  void source;
  const colors=effectPalette(profile).map(hex);
  const a=colors[0], b=colors[1]??a;
  const gradient=colors.length===1?a:'linear-gradient(120deg, '+colors.join(', ')+')';
  const kind=profile.effect.kind;
  if(kind==='solid_color'||kind==='static_color'){
    const dim=profile.brightness<.35?'brightness('+Math.max(.45,.38+profile.brightness*1.4).toFixed(2)+')':undefined;
    return {background:a,...(dim?{filter:dim}:{})};
  }
  if(kind==='spectrum_wave')return {background:'repeating-linear-gradient(130deg, '+[...colors,a].map((c,i,all)=>c+' '+Math.round(i/(all.length-1)*52)+'%').join(', ')+')'};
  if(kind==='rainbow_cycle')return {background:'conic-gradient(from 0deg, '+[...colors,a].join(', ')+')'};
  if(kind==='music')return {background:'repeating-linear-gradient(90deg, transparent 0 3px, rgba(33,35,43,.55) 3px 5px), linear-gradient(0deg, '+[...colors,a].join(', ')+')'};
  if(kind==='digital_rain')return {background:'repeating-linear-gradient(90deg, transparent 0 3px, rgba(0,0,0,.65) 3px 5px), linear-gradient(180deg,'+a+','+b+')'};
  return {background:gradient};
}

function preset(
  name: string,
  kind: EffectKind,
  primary: string,
  secondary: string,
  brightness: number,
  speed = 1,
): SceneProfile {
  return {
    name,
    effect: effects[kind],
    primary_color: rgb(primary),
    secondary_color: rgb(secondary),
    brightness,
    speed,
  };
}

export const PRESET_CATALOG: SceneProfile[] = [
  preset('Halo Iro', 'halo_iro', '#f8b2da', '#a2d6fa', 0.95, 1),
  preset('Halo Iro V2', 'halo_iro_v2', '#b67aff', '#ffc248', 0.95, 1),
  preset('Solid', 'solid_color', '#f8b2da', '#a2d6fa', 0.9, 1),
  preset('RGB', 'rainbow_cycle', '#ff5782', '#54eddf', 0.9, 1),
  preset('Pastel Diffusion', 'pastel_diffusion', '#e0bfe8', '#a3e0fc', 0.9, 0.65),
  preset('Warm Desk', 'solid_color', '#ffb374', '#ffe3bd', 0.72),
  preset('Spectrum Wave', 'spectrum_wave', '#62e1e1', '#db78fe', 0.9),
  preset('Night Dim', 'solid_color', '#ff8f50', '#633b76', 0.08),
  preset('Music', 'music', '#8f86ff', '#53efce', 0.85),
  preset('Reading', 'solid_color', '#ffdcaa', '#fff6cf', 0.85),
  preset('Northern Lights', 'aurora_drift', '#67d3c1', '#907cdf', 0.8, 0.75),
  preset('Starlight', 'starlight', '#f8b2da', '#cbb2f8', 0.9, 0.7),
  preset('Color Shift', 'color_shift', '#cbb2f8', '#a2d6fa', 0.9, 0.6),
  preset('Candlelight', 'warm_candle', '#ff9054', '#ffd690', 0.48),
  preset('Screen Glow', 'ambient_screen', '#869cff', '#f298cc', 0.72),
  preset('Neon Shift', 'neon_shift', '#00e8ff', '#ff2abc', 0.92, 0.85),
  preset('Plasma Flow', 'plasma_flow', '#3078ff', '#ff76e0', 0.92, 0.8),
  preset('Campfire', 'fire_ember', '#ff7012', '#ffd254', 0.88, 0.9),
  preset('Digital Rain', 'digital_rain', '#12e06e', '#beffdc', 0.9, 0.9),
];

export const DEFAULT_PINNED_PRESETS = ['Halo Iro', 'Halo Iro V2', 'Solid', 'RGB'];

const PINNED_KEY = 'halo.home.pinned';
const LEGACY_PINNED_KEY = 'halo.home.presets';
const DELETED_BUILTINS_KEY = 'halo.home.deletedPresets';

function normalizeBuiltInName(raw: string): string {
  const lower = raw.trim().toLowerCase();
  if (lower === 'halo-iro') return 'Halo Iro';
  if (lower === 'halo-iro v2') return 'Halo Iro V2';
  return raw;
}

export function loadSavedPins(
  storage: Pick<Storage, 'getItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): string[] {
  try {
    const rawNew = storage?.getItem(PINNED_KEY);
    if (rawNew !== null && rawNew !== undefined) {
      const parsed: unknown = JSON.parse(rawNew);
      if (Array.isArray(parsed) && parsed.every((v) => typeof v === 'string')) {
        return parsed;
      }
    }
    const rawLegacy = storage?.getItem(LEGACY_PINNED_KEY);
    if (rawLegacy !== null && rawLegacy !== undefined) {
      const parsed: unknown = JSON.parse(rawLegacy);
      if (Array.isArray(parsed) && parsed.every((v) => typeof v === 'string')) {
        return Array.from(new Set(parsed.map(normalizeBuiltInName)));
      }
    }
  } catch {}
  return [...DEFAULT_PINNED_PRESETS];
}

export function savePins(
  pins: string[],
  storage: Pick<Storage, 'setItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): void {
  try {
    storage?.setItem(PINNED_KEY, JSON.stringify(pins));
  } catch {}
}

export function loadDeletedBuiltins(
  storage: Pick<Storage, 'getItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): string[] {
  try {
    const raw = storage?.getItem(DELETED_BUILTINS_KEY);
    if (raw !== null && raw !== undefined) {
      const parsed: unknown = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.every((v) => typeof v === 'string')) {
        return parsed;
      }
    }
  } catch {}
  return [];
}

export function saveDeletedBuiltins(
  deleted: string[],
  storage: Pick<Storage, 'setItem'> | undefined = typeof localStorage !== 'undefined' ? localStorage : undefined,
): void {
  try {
    storage?.setItem(DELETED_BUILTINS_KEY, JSON.stringify(deleted));
  } catch {}
}

export interface PinnedEntry {
  profile: SceneProfile;
  source: 'builtin' | 'custom';
}

export interface PartitionedPresets {
  pinned: PinnedEntry[];
  builtIn: SceneProfile[];
  custom: SceneProfile[];
}

/**
 * Partitions all presets into:
 * - `pinned`: pinned items resolved from either custom profiles or built-in catalog
 * - `builtIn`: non-deleted built-in presets not currently pinned
 * - `custom`: user custom presets not currently pinned
 */
export function partitionPresets(
  catalog: SceneProfile[],
  customProfiles: SceneProfile[],
  pinnedNames: string[],
  deletedBuiltins: string[],
): PartitionedPresets {
  const deletedSet = new Set(deletedBuiltins.map((n) => n.toLowerCase()));
  const pinnedSet = new Set(pinnedNames.map((n) => n.toLowerCase()));

  const customByLower = new Map<string, SceneProfile>();
  for (const profile of customProfiles) {
    customByLower.set(profile.name.toLowerCase(), profile);
  }
  const builtInByLower = new Map<string, SceneProfile>();
  for (const profile of catalog) {
    if (!deletedSet.has(profile.name.toLowerCase())) {
      builtInByLower.set(profile.name.toLowerCase(), profile);
    }
  }

  const pinned: PinnedEntry[] = [];
  const seenPinned = new Set<string>();
  for (const name of pinnedNames) {
    const lower = name.toLowerCase();
    if (seenPinned.has(lower)) continue;
    const customMatch = customByLower.get(lower);
    if (customMatch) {
      pinned.push({ profile: customMatch, source: 'custom' });
      seenPinned.add(lower);
      continue;
    }
    const builtInMatch = builtInByLower.get(lower);
    if (builtInMatch) {
      pinned.push({ profile: builtInMatch, source: 'builtin' });
      seenPinned.add(lower);
    }
  }

  const builtIn = catalog.filter((p) => {
    const lower = p.name.toLowerCase();
    return !deletedSet.has(lower) && !pinnedSet.has(lower);
  });

  const custom = customProfiles.filter((p) => !pinnedSet.has(p.name.toLowerCase()));

  return { pinned, builtIn, custom };
}

export function isPresetPinned(pins: string[], name: string): boolean {
  const lower = name.trim().toLowerCase();
  return pins.some((n) => n.trim().toLowerCase() === lower);
}

export function pinPresetName(pins: string[], name: string): string[] {
  const lower = name.toLowerCase();
  if (pins.some((n) => n.toLowerCase() === lower)) return pins;
  return [...pins, name];
}

export function unpinPresetName(pins: string[], name: string): string[] {
  const lower = name.toLowerCase();
  return pins.filter((n) => n.toLowerCase() !== lower);
}

export function removeDeletedPreset(
  pins: string[],
  deletedBuiltins: string[],
  name: string,
  source: 'builtin' | 'custom',
): { pins: string[]; deletedBuiltins: string[]; blocked?: boolean } {
  const nextPins = unpinPresetName(pins, name);
  if (source === 'builtin') {
    const lower = name.toLowerCase();
    const nextDeleted = deletedBuiltins.some((n) => n.toLowerCase() === lower)
      ? deletedBuiltins
      : [...deletedBuiltins, name];
    return { pins: nextPins, deletedBuiltins: nextDeleted };
  }
  return { pins: nextPins, deletedBuiltins };
}
