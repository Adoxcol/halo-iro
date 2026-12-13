export type DeviceTemplate =
  | 'case_fan'
  | 'mirrored_fan_hub'
  | 'led_strip'
  | 'aio_pump'
  | 'ram_stick'
  | 'gpu'
  | 'keyboard'
  | 'mouse'
  | 'motherboard_zone'
  | 'custom_zone';

export type EffectKind =
  | 'custom_leds'
  | 'music'
  | 'rainbow_cycle'
  | 'pastel_diffusion'
  | 'spectrum_wave'
  | 'breathing_halo'
  | 'static_color'
  | 'solid_color'
  | 'aurora_drift'
  | 'warm_candle'
  | 'ambient_screen';

export type DeviceSyncMode = 'static_only' | 'full_dynamic';
export type DeviceCategory = 'keyboard'|'mouse'|'case_fans'|'aio_cooler'|'gpu'|'ram'|'motherboard'|'led_strip'|'headset'|'desk_mat'|'other';

export interface ChannelMapping {
  sync_mode?: DeviceSyncMode | null;
  default_sync_mode?: DeviceSyncMode;
  device_id: string;
  channel_index: number;
  nickname?: string | null;
  auto_nickname?: string;
  category?: DeviceCategory;
  auto_classified?: boolean;
  hidden?: boolean;
  is_webhid_peripheral?: boolean;
  hardware_label: string;
  max_led_count?: number;
  resizable?: boolean;
  scale?: number;
  rotation_deg?: number;
  bus: string;
  template: DeviceTemplate;
  led_count: number;
  led_count_calibrated?: boolean;
  reported_led_count?: number | null;
  mirrored_copies: number;
  physical_positions?: {x:number;y:number}[];
  position: { x: number; y: number };
  requires_pawnio: boolean;
  needs_mapping: boolean;
  enabled: boolean;
}

export interface ConflictItem {
  id: string;
  display_name: string;
  matched_process: string;
  severity: string;
  note: string;
  policy?: 'pause' | 'yield' | 'ignore';
}

export interface PawnIoStatus {
  user_opted_in: boolean;
  driver_installed: boolean;
  state: 'running' | 'registered' | 'not_installed' | 'service_stopped' | 'access_denied' | 'unavailable';
  detail: string;
  winget_command: string;
  official_url: string;
}
