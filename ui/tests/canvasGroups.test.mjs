import assert from 'node:assert/strict';
import test from 'node:test';
import { sample as sampleColor, sampleCustomLeds, usesColorControls } from '../src/effects.ts';
import {
  getHardwarePalette,
  isDarkTheme,
  loadSavedTheme,
  loadUiSoundsEnabled,
  nextTheme,
  saveTheme,
  saveUiSoundsEnabled,
  THEMES,
} from '../src/themes.ts';
import {
  applyColorCalibration,
  formatCalibrationSummary,
  isIdentityCalibration,
  normalizeCalibration,
} from '../src/calibration.ts';
import {
  DEFAULT_PINNED_PRESETS,
  loadDeletedBuiltins,
  loadSavedPins,
  partitionPresets,
  pinPresetName,
  PRESET_CATALOG,
  presetPreviewStyle,
  removeDeletedPreset,
  saveDeletedBuiltins,
  savePins,
  unpinPresetName,
} from '../src/presets.ts';
import { playUiSound } from '../src/sound.ts';
import {
  defaultTabsForChannels,
  detachDeviceToTab,
  mergeTabs,
  reconcileTabs,
  toggleTabLock,
} from '../src/canvasGroups.ts';

const sample = [
  { device_id: 'board-1', channel_index: 0, category: 'case_fans' },
  { device_id: 'gpu-0', channel_index: 0, category: 'gpu' },
  { device_id: 'ram-0', channel_index: 0, category: 'ram' },
  { device_id: 'kb-0', channel_index: 0, category: 'keyboard' },
  { device_id: 'mouse-0', channel_index: 0, category: 'mouse' },
];

test('default tabs separate casing components from peripherals with group lock enabled', () => {
  const tabs = defaultTabsForChannels(sample);
  assert.equal(tabs.length, 2);
  assert.equal(tabs[0].id, 'casing');
  assert.equal(tabs[0].locked, true);
  assert.deepEqual(tabs[0].deviceKeys, ['board-1::0', 'gpu-0::0', 'ram-0::0']);
  assert.equal(tabs[1].id, 'peripherals');
  assert.equal(tabs[1].locked, true);
  assert.deepEqual(tabs[1].deviceKeys, ['kb-0::0', 'mouse-0::0']);
});

test('dragging Peripherals onto Casing merges both into one unified canvas', () => {
  const initial = defaultTabsForChannels(sample);
  const unified = mergeTabs(initial, 'peripherals', 'casing');
  assert.equal(unified.length, 1);
  assert.equal(unified[0].id, 'casing');
  assert.equal(unified[0].deviceKeys.length, 5);
});

test('unlocking a tab allows detaching a single component to its own independent tab and merging back', () => {
  const initial = defaultTabsForChannels(sample);
  const unlocked = toggleTabLock(initial, 'peripherals');
  assert.equal(unlocked[1].locked, false);
  const { tabs: withDetached, createdTabId } = detachDeviceToTab(unlocked, 'peripherals', 'kb-0::0', 'Keychron K2 HE');
  assert.ok(createdTabId);
  assert.equal(withDetached.length, 3);
  const detached = withDetached.find(t => t.id === createdTabId);
  assert.equal(detached.independent, true);
  assert.deepEqual(detached.deviceKeys, ['kb-0::0']);
  assert.deepEqual(withDetached[1].deviceKeys, ['mouse-0::0']);

  const rejoined = mergeTabs(withDetached, createdTabId, 'peripherals');
  assert.equal(rejoined.length, 2);
  assert.deepEqual(rejoined[1].deviceKeys, ['mouse-0::0', 'kb-0::0']);
});

test('reconcileTabs assigns newly connected devices appropriately while preserving unified state', () => {
  const unified = mergeTabs(defaultTabsForChannels(sample.slice(0, 4)), 'peripherals', 'casing');
  const next = reconcileTabs(unified, sample);
  assert.equal(next.length, 1);
  assert.equal(next[0].deviceKeys.length, 5);
});

test('halo_iro_v2 cycles smoothly through Lavender -> Pink -> Warm Orange-Yellow', () => {
  const globals = { primary: { r: 182, g: 122, b: 255 }, secondary: { r: 255, g: 194, b: 72 }, speed: 1, brightness: 1 };
  const v2 = { kind: 'halo_iro_v2', speed: 1, brightness: 1, density: 1, angle_deg: 0 };
  const lavender = sampleColor(0, 0.5, v2, 0, globals);
  const pink = sampleColor(0, 0.5, v2, 4, globals);
  const warm = sampleColor(0, 0.5, v2, 8, globals);
  const wrap = sampleColor(0, 0.5, v2, 12, globals);
  assert.deepEqual(lavender, wrap);
  assert.ok(lavender.b > lavender.r && lavender.r > lavender.g);
  assert.ok(pink.r === 255 && pink.b > pink.g && pink.g < 100);
  assert.ok(warm.r === 255 && warm.g > 180 && warm.b < 90);
});

test('custom_leds supports breathing, cycle motion options (RAM vs Fan/GPU), and music reactive', () => {
  const globals = { primary: { r: 182, g: 122, b: 255 }, secondary: { r: 255, g: 194, b: 72 }, speed: 1, brightness: 1 };
  const red = { r: 255, g: 40, b: 40 };
  const blue = { r: 40, g: 120, b: 255 };
  const yellow = { r: 255, g: 210, b: 50 };
  const green = { r: 50, g: 230, b: 130 };

  const ram = { led_count: 4, category: 'ram', template: 'ram_stick' };
  const ramPos = [0, 1, 2, 3].map(i => ({ x: 0.5, y: i / 3 }));
  const ramCycle = { kind: 'custom_leds', per_led_colors: [red, blue, yellow, green], animation: 'cycle', motion: 'circular', speed: 1, sensitivity: 1 };
  const r0 = sampleCustomLeds(ram, ramPos, ramCycle, 0, globals);
  const r1 = sampleCustomLeds(ram, ramPos, ramCycle, 1 / (0.45 * 4), globals);
  assert.deepEqual(r0, [red, blue, yellow, green]);
  assert.deepEqual(r1[1], red);

  const fan = { led_count: 8, category: 'case_fans', template: 'mirrored_fan_hub' };
  const fanPos = Array.from({ length: 8 }, (_, i) => {
    const t = (i / 8) * Math.PI * 2;
    return { x: 0.5 + 0.1 * Math.cos(t), y: 0.5 + 0.1 * Math.sin(t) };
  });
  const fanCols = [red, red, blue, blue, yellow, yellow, green, green];
  const fc = sampleCustomLeds(fan, fanPos, { kind: 'custom_leds', per_led_colors: fanCols, animation: 'cycle', motion: 'circular', speed: 1 }, 0.5, globals);
  const ftb = sampleCustomLeds(fan, fanPos, { kind: 'custom_leds', per_led_colors: fanCols, animation: 'cycle', motion: 'top_to_bottom', speed: 1 }, 0.5, globals);
  assert.notDeepEqual(fc, ftb);

  const gpu = { led_count: 6, category: 'gpu', template: 'gpu' };
  const gpuPos = [
    { x: 0.2, y: 0.4 }, { x: 0.3, y: 0.4 }, { x: 0.4, y: 0.4 },
    { x: 0.6, y: 0.4 }, { x: 0.7, y: 0.4 }, { x: 0.55, y: 0.55 },
  ];
  const gpuCols = [red, red, blue, yellow, green, green];
  const gc = sampleCustomLeds(gpu, gpuPos, { kind: 'custom_leds', per_led_colors: gpuCols, animation: 'cycle', motion: 'circular', speed: 1 }, 0.4, globals);
  const gtb = sampleCustomLeds(gpu, gpuPos, { kind: 'custom_leds', per_led_colors: gpuCols, animation: 'cycle', motion: 'top_to_bottom', speed: 1 }, 0.4, globals);
  assert.notDeepEqual(gc, gtb);

  const quiet = sampleCustomLeds(ram, ramPos, { kind: 'custom_leds', per_led_colors: [red, blue, yellow, green], animation: 'music_reactive', sensitivity: 1.5 }, 0, globals, Array(8).fill(0));
  const loud = sampleCustomLeds(ram, ramPos, { kind: 'custom_leds', per_led_colors: [red, blue, yellow, green], animation: 'music_reactive', sensitivity: 1.5 }, 0, globals, Array(8).fill(0.9));
  assert.ok(loud[0].r > quiet[0].r);
});

test('primary and secondary color controls are hidden for modes where they have no effect', () => {
  for (const kind of ['halo_iro', 'halo_iro_v2', 'rainbow_cycle', 'spectrum_wave', 'warm_candle', 'neon_shift', 'plasma_flow', 'fire_ember', 'digital_rain', 'ambient_screen', 'custom_leds']) {
    const res = usesColorControls({ kind });
    assert.equal(res.primary, false, `${kind} should hide primary`);
    assert.equal(res.secondary, false, `${kind} should hide secondary`);
  }
  assert.deepEqual(usesColorControls({ kind: 'solid_color' }), { primary: true, secondary: false, speed: false });
  assert.deepEqual(usesColorControls({ kind: 'aurora_drift', speed: 1 }), { primary: true, secondary: true, speed: true });
  assert.deepEqual(usesColorControls({ kind: 'music', sensitivity: 1, mode: 'spectrum', color_style: 'rainbow' }), { primary: false, secondary: false, speed: false });
  assert.deepEqual(usesColorControls({ kind: 'music', sensitivity: 1, mode: 'spectrum', color_style: 'primary_secondary' }), { primary: true, secondary: true, speed: false });
  assert.deepEqual(usesColorControls({ kind: 'breathing_halo', dual_color: false, primary: { r: 0, g: 0, b: 0 }, secondary: { r: 0, g: 0, b: 0 }, speed: 1, brightness: 1 }), { primary: true, secondary: false, speed: true });
  assert.deepEqual(usesColorControls({ kind: 'breathing_halo', dual_color: true, primary: { r: 0, g: 0, b: 0 }, secondary: { r: 0, g: 0, b: 0 }, speed: 1, brightness: 1 }), { primary: true, secondary: true, speed: true });
});

test('themes include Halo Iro, Forest Grove, Retro CRT, Cotton Candy, and Dribbble-inspired muted themes', () => {
  const ids = THEMES.map(t => t.id);
  assert.deepEqual(ids, [
    'light', 'dark', 'forest_grove', 'retro_crt', 'cotton_candy', 'slate_dusk', 'sandstone', 'nordic_spruce',
    'terracotta_olive', 'dusty_rose', 'ochre_mineral', 'sage_espresso', 'muted_plum', 'warm_umber',
  ]);
  assert.equal(isDarkTheme('light'), false);
  assert.equal(isDarkTheme('dark'), true);
  assert.equal(isDarkTheme('forest_grove'), false);
  assert.equal(isDarkTheme('retro_crt'), true);
  assert.equal(isDarkTheme('cotton_candy'), false);
  assert.equal(isDarkTheme('slate_dusk'), true);
  assert.equal(isDarkTheme('sandstone'), false);
  assert.equal(isDarkTheme('nordic_spruce'), true);
  assert.equal(isDarkTheme('terracotta_olive'), false);
  assert.equal(isDarkTheme('dusty_rose'), false);
  assert.equal(isDarkTheme('ochre_mineral'), false);
  assert.equal(isDarkTheme('sage_espresso'), true);
  assert.equal(isDarkTheme('muted_plum'), true);
  assert.equal(isDarkTheme('warm_umber'), true);

  assert.equal(getHardwarePalette('light').caseBg, '#F1F3F6');
  assert.equal(getHardwarePalette('sandstone').caseBg, '#F4EFE7');
  assert.equal(getHardwarePalette('dark').caseBg, '#232834');
  assert.equal(getHardwarePalette('forest_grove').caseBg, '#E8EEE3');
  assert.equal(getHardwarePalette('cotton_candy').caseBg, '#F6EDF5');

  for (const theme of THEMES) {
    for (const swatch of theme.swatches) {
      assert.notEqual(swatch.toUpperCase(), '#FFFFFF', `${theme.id} should avoid pure white`);
      assert.notEqual(swatch.toUpperCase(), '#000000', `${theme.id} should avoid pure black`);
    }
    const hw = getHardwarePalette(theme.id);
    assert.notEqual(hw.caseBg.toUpperCase(), '#FFFFFF', `${theme.id} hardware case should avoid pure white`);
  }

  const mem = new Map();
  const storage = {
    getItem: k => mem.get(k) ?? null,
    setItem: (k, v) => { mem.set(k, v); },
  };
  assert.equal(loadSavedTheme(storage), 'light');
  for (const id of ids) {
    saveTheme(id, storage);
    assert.equal(loadSavedTheme(storage), id);
  }
  assert.equal(nextTheme('warm_umber'), 'light');
});

test('presetPreviewStyle renders the effect’s actual distinct colors in default and custom presets', () => {
  for (const preset of PRESET_CATALOG) {
    const style = presetPreviewStyle(preset, 'builtin');
    assert.ok(style.background.length > 0, `${preset.name} should produce a background`);
  }
  const nightDim = PRESET_CATALOG.find(p => p.name === 'Night Dim');
  assert.ok(nightDim && presetPreviewStyle(nightDim, 'builtin').filter, 'Night Dim preview reflects dim brightness');
  const spectrum = PRESET_CATALOG.find(p => p.name === 'Spectrum Wave');
  assert.ok(spectrum && presetPreviewStyle(spectrum, 'builtin').background.includes('repeating-linear-gradient'));
  const custom = {
    name: 'My Look',
    effect: { kind: 'halo_iro' },
    brightness: 0.9,
    speed: 1,
    primary_color: { r: 255, g: 100, b: 120 },
    secondary_color: { r: 80, g: 160, b: 255 },
  };
  assert.equal(presetPreviewStyle(custom, 'custom').background, 'linear-gradient(120deg, #ff76c0, #af7aff, #69caff, #ffe480)');
  const edited={...custom,effect:{kind:'halo_iro',palette:[custom.primary_color,custom.secondary_color]}};
  assert.equal(presetPreviewStyle(edited,'custom').background,'linear-gradient(120deg, #ff6478, #50a0ff)');
});

test('pinned presets pre-pin Halo Iro, Halo Iro V2, Solid, and RGB, preserve existing pins, move on pin/unpin, and delete across restarts', () => {
  const mem = new Map();
  const storage = {
    getItem: k => mem.get(k) ?? null,
    setItem: (k, v) => { mem.set(k, v); },
  };

  assert.deepEqual(loadSavedPins(storage), DEFAULT_PINNED_PRESETS);

  const legacyMem = new Map([['halo.home.presets', JSON.stringify(['Warm Desk', 'RGB'])]]);
  const legacyStorage = { getItem: k => legacyMem.get(k) ?? null, setItem: () => {} };
  assert.deepEqual(loadSavedPins(legacyStorage), ['Warm Desk', 'RGB']);

  const customProfiles = [{
    name: 'Studio Glow',
    effect: { kind: 'solid_color' },
    brightness: 0.9,
    speed: 1,
    primary_color: { r: 255, g: 200, b: 140 },
    secondary_color: { r: 255, g: 200, b: 140 },
  }];

  let pins = loadSavedPins(storage);
  let deleted = loadDeletedBuiltins(storage);

  let part = partitionPresets(PRESET_CATALOG, customProfiles, pins, deleted);
  assert.deepEqual(part.pinned.map(e => e.profile.name), ['Halo Iro', 'Halo Iro V2', 'Solid', 'RGB']);
  assert.equal(part.builtIn.some(p => p.name === 'Halo Iro'), false);
  assert.deepEqual(part.custom.map(p => p.name), ['Studio Glow']);

  pins = pinPresetName(pins, 'Studio Glow');
  savePins(pins, storage);
  part = partitionPresets(PRESET_CATALOG, customProfiles, loadSavedPins(storage), deleted);
  assert.equal(part.custom.length, 0);
  assert.equal(part.pinned.some(e => e.profile.name === 'Studio Glow' && e.source === 'custom'), true);

  pins = unpinPresetName(pins, 'Studio Glow');
  savePins(pins, storage);
  part = partitionPresets(PRESET_CATALOG, customProfiles, loadSavedPins(storage), deleted);
  assert.deepEqual(part.custom.map(p => p.name), ['Studio Glow']);
  assert.equal(part.pinned.some(e => e.profile.name === 'Studio Glow'), false);

  // Deleting a pinned preset also removes its pin.
  const afterDelete = removeDeletedPreset(pins, deleted, 'Solid', 'builtin');
  assert.equal(afterDelete.pins.some(n => n.toLowerCase() === 'solid'), false);
  assert.notEqual(afterDelete.blocked, true);
  pins = afterDelete.pins;
  deleted = afterDelete.deletedBuiltins;
  savePins(pins, storage);
  saveDeletedBuiltins(deleted, storage);

  part = partitionPresets(PRESET_CATALOG, customProfiles, loadSavedPins(storage), loadDeletedBuiltins(storage));
  assert.equal(part.pinned.some(e => e.profile.name === 'Solid'), false);
  assert.equal(part.builtIn.some(p => p.name === 'Solid'), false);
});

test('ui sounds persist independently and mute cleanly', () => {
  const mem = new Map();
  const storage = {
    getItem: k => mem.get(k) ?? null,
    setItem: (k, v) => { mem.set(k, v); },
  };
  assert.equal(loadUiSoundsEnabled(storage), true);
  saveUiSoundsEnabled(false, storage);
  assert.equal(loadUiSoundsEnabled(storage), false);
  saveUiSoundsEnabled(true, storage);
  assert.equal(loadUiSoundsEnabled(storage), true);

  let oscCount = 0;
  const fakeCtx = {
    currentTime: 0,
    destination: {},
    createOscillator: () => {
      oscCount += 1;
      return {
        type: 'sine',
        frequency: { setValueAtTime: () => {} },
        connect: () => {},
        start: () => {},
        stop: () => {},
      };
    },
    createGain: () => ({
      gain: { setValueAtTime: () => {}, exponentialRampToValueAtTime: () => {} },
      connect: () => {},
    }),
  };

  assert.equal(playUiSound('preset_save', false, fakeCtx), false);
  assert.equal(oscCount, 0);
  assert.equal(playUiSound('preset_save', true, fakeCtx), true);
  assert.equal(oscCount, 2);
});

test('per-device color calibration normalizes, scales channels accurately, and detects default identity', () => {
  assert.equal(isIdentityCalibration(undefined), true);
  assert.equal(isIdentityCalibration({ r: 1, g: 1, b: 1 }), true);
  assert.equal(formatCalibrationSummary({ r: 1, g: 1, b: 1 }), 'Default');

  const fanCal = normalizeCalibration({ r: 1.0, g: 0.92, b: 0.65 });
  assert.equal(isIdentityCalibration(fanCal), false);
  assert.equal(formatCalibrationSummary(fanCal), 'R 100 · G 92 · B 65%');

  const intendedPurple = { r: 168, g: 85, b: 247 };
  assert.deepEqual(applyColorCalibration(intendedPurple, fanCal), { r: 168, g: 78, b: 161 });
  // Intended reference color stays unchanged for an uncalibrated device.
  assert.deepEqual(applyColorCalibration(intendedPurple, undefined), intendedPurple);
});
