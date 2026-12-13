import type { ChannelMapping, ConflictItem, EffectKind, DeviceSyncMode } from './types';

export type StoredMapping = Omit<ChannelMapping, 'hardware_label' | 'bus' | 'requires_pawnio' | 'needs_mapping'> & {
  scale: number;
  rotation_deg: number;
};

export type Color = { r: number; g: number; b: number };
export type Effect =
  | {kind:'music'; sensitivity:number; mode:'spectrum'|'bass_pulse';color_style:'rainbow'|'primary_secondary'}
  | { kind: 'custom_leds'; per_led_colors: Color[] }
  | { kind: 'rainbow_cycle'; speed:number }
  | { kind: 'pastel_diffusion'; speed: number; brightness: number }
  | { kind: 'spectrum_wave'; density:number;reverse:boolean; speed: number; angle_deg: number; saturation: number; brightness: number }
  | { kind: 'static_color'; color: Color; brightness: number }
  | { kind: 'breathing_halo'; dual_color:boolean; primary: Color; secondary: Color; speed: number; brightness: number }
  | { kind: 'solid_color' }
  | { kind: 'aurora_drift'; speed: number }
  | { kind: 'warm_candle'; speed: number }
  | { kind: 'ambient_screen'; speed: number; brightness: number };

export const effects: Record<EffectKind, Effect> = {
  music:{kind:'music',sensitivity:1,mode:'spectrum',color_style:'rainbow'},
  custom_leds: {kind:'custom_leds',per_led_colors:[]},
  pastel_diffusion: { kind: 'pastel_diffusion', speed: 0.45, brightness: 0.9 },
  rainbow_cycle: {kind:'rainbow_cycle',speed:1},
  spectrum_wave: { kind: 'spectrum_wave', speed:1, density:1,reverse:false, angle_deg: 0, saturation:1, brightness:1 },
  static_color: { kind: 'static_color', color: { r: 200, g: 191, b: 224 }, brightness: 0.9 },
  breathing_halo: { kind: 'breathing_halo',dual_color:false, primary: { r: 230, g: 225, b: 242 }, secondary: { r: 220, g: 234, b: 245 }, speed: 1, brightness: 1 },
  solid_color: { kind: 'solid_color' },
  aurora_drift: { kind: 'aurora_drift', speed: 0.5 },
  warm_candle: { kind: 'warm_candle', speed: 0.35 },
  ambient_screen: { kind: 'ambient_screen', speed: 0.6, brightness: 0.9 },
};

export interface SceneProfile {
  name: string;
  effect: Effect;
  brightness: number;
  speed: number;
  primary_color: Color;
  secondary_color: Color;
}

export interface HaloConfig {
  experimental_devices:boolean;
  room:import('./room').RoomConfig;
  onboarding_completed: boolean;
  prompt_admin_on_launch: boolean;
  keep_hardware_animating_on_quit: boolean;
  device_overrides?: Record<string, {
    sync_mode?: DeviceSyncMode;
    color_override?: Color;
    brightness_override?: number;
    effect_override?: Effect;
  }>;
  active_effect: Effect;
  mappings: Record<string, StoredMapping>;
  pawnio_opt_in: boolean;
  target_fps: number;
  yielded_vid_pids: string[];
  conflict_policies?: Record<string,string>;
  brightness?: number;
  speed?: number;
  primary_color?: Color;
  secondary_color?: Color;
  active_profile?: string;
  profiles?: SceneProfile[];
}

export interface DetectedConflict {
  rule: Pick<ConflictItem, 'id' | 'display_name' | 'severity' | 'note'>;
  matched_process: string;
}

export function savedChannels(config: HaloConfig): ChannelMapping[] {
  return Object.values(config.mappings).map(mapping => ({
    ...mapping,
    hardware_label: mapping.device_id,
    bus: 'Saved mapping',
    requires_pawnio: mapping.template === 'ram_stick',
    needs_mapping: false,
  }));
}
