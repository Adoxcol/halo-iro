import type { ChannelMapping, DeviceCategory } from './types';

export interface CanvasTab {
  id: string;
  label: string;
  deviceKeys: string[];
  locked: boolean;
  independent?: boolean;
}

export const PERIPHERAL_CATEGORIES: ReadonlySet<DeviceCategory> = new Set([
  'keyboard',
  'mouse',
  'headset',
  'desk_mat',
]);

export const keyOfChannel = (d: Pick<ChannelMapping, 'device_id' | 'channel_index'>): string =>
  `${d.device_id}::${d.channel_index}`;

export function isPeripheralDevice(d: Pick<ChannelMapping, 'category'>): boolean {
  return d.category ? PERIPHERAL_CATEGORIES.has(d.category) : false;
}

export function defaultTabsForChannels(channels: ChannelMapping[]): CanvasTab[] {
  const casing: string[] = [];
  const peripherals: string[] = [];
  for (const ch of channels) {
    const key = keyOfChannel(ch);
    if (isPeripheralDevice(ch)) peripherals.push(key);
    else casing.push(key);
  }
  const tabs: CanvasTab[] = [
    { id: 'casing', label: 'Casing', deviceKeys: casing, locked: true },
  ];
  if (peripherals.length > 0 || casing.length > 0) {
    tabs.push({ id: 'peripherals', label: 'Peripherals', deviceKeys: peripherals, locked: true });
  }
  return tabs;
}

export function reconcileTabs(saved: CanvasTab[] | null | undefined, channels: ChannelMapping[]): CanvasTab[] {
  if (!saved || saved.length === 0) {
    return defaultTabsForChannels(channels);
  }
  const channelMap = new Map(channels.map(ch => [keyOfChannel(ch), ch]));
  const assigned = new Set<string>();
  const next: CanvasTab[] = [];
  for (const tab of saved) {
    const kept = tab.deviceKeys.filter(k => {
      if (!channelMap.has(k) || assigned.has(k)) return false;
      assigned.add(k);
      return true;
    });
    if (kept.length > 0 || tab.id === 'casing' || tab.id === 'peripherals') {
      next.push({ ...tab, deviceKeys: kept });
    }
  }
  if (next.length === 0) {
    return defaultTabsForChannels(channels);
  }
  const hasPeripheralsTab = next.some(t => t.id === 'peripherals');
  for (const ch of channels) {
    const key = keyOfChannel(ch);
    if (assigned.has(key)) continue;
    const targetId = isPeripheralDevice(ch) && hasPeripheralsTab ? 'peripherals' : next[0].id;
    const target = next.find(t => t.id === targetId) ?? next[0];
    target.deviceKeys.push(key);
    assigned.add(key);
  }
  return next;
}

export function mergeTabs(tabs: CanvasTab[], sourceId: string, targetId: string): CanvasTab[] {
  if (sourceId === targetId) return tabs;
  const source = tabs.find(t => t.id === sourceId);
  const target = tabs.find(t => t.id === targetId);
  if (!source || !target) return tabs;
  const mergedKeys = [...target.deviceKeys];
  for (const k of source.deviceKeys) {
    if (!mergedKeys.includes(k)) mergedKeys.push(k);
  }
  return tabs
    .filter(t => t.id !== sourceId)
    .map(t => (t.id === targetId ? { ...t, deviceKeys: mergedKeys } : t));
}

export function detachDeviceToTab(
  tabs: CanvasTab[],
  sourceId: string,
  deviceKey: string,
  label: string,
): { tabs: CanvasTab[]; createdTabId: string | null } {
  const source = tabs.find(t => t.id === sourceId);
  if (!source || !source.deviceKeys.includes(deviceKey) || source.deviceKeys.length <= 1) {
    return { tabs, createdTabId: null };
  }
  const cleanId = `tab-${deviceKey.replace(/[^a-z0-9]+/gi, '-').toLowerCase()}-${Date.now()}`;
  const updatedSource: CanvasTab = {
    ...source,
    deviceKeys: source.deviceKeys.filter(k => k !== deviceKey),
  };
  const newTab: CanvasTab = {
    id: cleanId,
    label,
    deviceKeys: [deviceKey],
    locked: false,
    independent: true,
  };
  return {
    tabs: [...tabs.map(t => (t.id === sourceId ? updatedSource : t)), newTab],
    createdTabId: cleanId,
  };
}

export function toggleTabLock(tabs: CanvasTab[], tabId: string): CanvasTab[] {
  return tabs.map(t => (t.id === tabId ? { ...t, locked: !t.locked } : t));
}

export function setTabIndependent(tabs: CanvasTab[], tabId: string, independent: boolean): CanvasTab[] {
  return tabs.map(t => (t.id === tabId ? { ...t, independent } : t));
}
