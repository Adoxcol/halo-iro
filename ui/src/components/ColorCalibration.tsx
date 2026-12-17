import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Bluetooth, Check, Eye, EyeOff, Info, Minus, Plus, RotateCcw } from 'lucide-react';
import {
  applyColorCalibration,
  DEFAULT_CALIBRATION,
  formatCalibrationSummary,
  isIdentityCalibration,
  normalizeCalibration,
} from '../calibration';
import { fromHex, toHex } from '../painting';
import type { RoomConfig } from '../room';
import type { Color } from '../settings';
import type { ChannelMapping, ColorCalibration as CalibrationSpec } from '../types';
import { categories, DeviceIcon, keyOf, label } from './DevicePanel';

const REFERENCE_SWATCHES: { name: string; hex: string }[] = [
  { name: 'Purple', hex: '#a855f7' },
  { name: 'Lavender', hex: '#c8a1ea' },
  { name: 'Magenta', hex: '#ec4899' },
  { name: 'Pure White', hex: '#ffffff' },
  { name: 'Warm White', hex: '#ffe4c4' },
  { name: 'Sky Blue', hex: '#38bdf8' },
  { name: 'Mint', hex: '#34d399' },
  { name: 'Coral', hex: '#fb7185' },
];

type CalibrationTarget = {
  key: string;
  name: string;
  subtitle: string;
  kind: 'channel' | 'ble';
  channel?: ChannelMapping;
  virtualOnly: boolean;
  staticOnly: boolean;
  unavailableReason: string | null;
};

type Props = {
  devices: ChannelMapping[];
  room: RoomConfig;
  calibrations: Record<string, CalibrationSpec>;
  pawnIoReady: boolean;
  desktop: boolean;
  busy: boolean;
  selectedKey: string;
  onSelectKey: (key: string) => void;
  onChangeCalibration: (key: string, next: CalibrationSpec | null) => void;
  onPreviewTestColor: (color: Color | null) => void;
};

export function ColorCalibration({
  devices,
  room,
  calibrations,
  pawnIoReady,
  desktop,
  busy,
  selectedKey,
  onSelectKey,
  onChangeCalibration,
  onPreviewTestColor,
}: Props) {
  const targets = useMemo<CalibrationTarget[]>(() => {
    const pcTargets: CalibrationTarget[] = devices
      .filter((d) => !d.hidden)
      .map((d) => {
        const mode = d.sync_mode ?? d.default_sync_mode ?? 'full_dynamic';
        const unavailableReason = !d.enabled
          ? 'Channel is disabled.'
          : desktop && d.requires_pawnio && !pawnIoReady
            ? 'RAM hardware control requires PawnIO enabled in Settings.'
            : null;
        return {
          key: keyOf(d),
          name: label(d),
          subtitle: `${categories[d.category ?? 'other'][0]} · ${d.led_count === 1 ? 'Single zone' : `${d.led_count} LEDs`} · ${d.bus}`,
          kind: 'channel',
          channel: d,
          virtualOnly: d.device_id.startsWith('virtual::'),
          staticOnly: mode === 'static_only',
          unavailableReason,
        };
      });

    const bleTargets: CalibrationTarget[] = room.strips
      .filter((s) => !s.hidden)
      .map((s) => ({
        key: `ble::${s.address}`,
        name: s.name || s.address,
        subtitle: `Bluetooth · ${s.protocol === 'auto' ? 'Uncalibrated protocol' : s.protocol.toUpperCase()}`,
        kind: 'ble',
        virtualOnly: false,
        staticOnly: false,
        unavailableReason: !s.connect
          ? 'Connect this Bluetooth strip on the Bluetooth tab to test live.'
          : s.protocol === 'auto'
            ? 'Confirm the strip protocol on the Bluetooth tab first.'
            : null,
      }));

    return [...pcTargets, ...bleTargets];
  }, [devices, room.strips, desktop, pawnIoReady]);

  const activeTarget = targets.find((t) => t.key === selectedKey) ?? targets[0];
  const savedCal = activeTarget ? normalizeCalibration(calibrations[activeTarget.key]) : DEFAULT_CALIBRATION;

  const [draft, setDraft] = useState<CalibrationSpec>(savedCal);
  const draggingRef = useRef(false);
  const liveTimerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    if (!draggingRef.current) {
      setDraft(savedCal);
    }
  }, [activeTarget?.key, savedCal.r, savedCal.g, savedCal.b]);

  const [refHex, setRefHex] = useState('#a855f7');
  const [hexInput, setHexInput] = useState('#a855f7');
  const [liveCompare, setLiveCompare] = useState(desktop);
  const refColor = useMemo(() => fromHex(refHex), [refHex]);

  useEffect(() => {
    if (!desktop) return;
    if (liveCompare) {
      onPreviewTestColor(refColor);
    } else {
      onPreviewTestColor(null);
    }
  }, [desktop, liveCompare, refColor]);

  useEffect(() => {
    return () => {
      window.clearTimeout(liveTimerRef.current);
      if (desktop) onPreviewTestColor(null);
    };
  }, [desktop]);

  function commitCalibration(next: CalibrationSpec, drag = false) {
    if (!activeTarget) return;
    const normalized = normalizeCalibration(next);
    setDraft(normalized);
    if (drag) {
      draggingRef.current = true;
      window.clearTimeout(liveTimerRef.current);
      liveTimerRef.current = window.setTimeout(() => {
        if (!activeTarget.staticOnly) {
          onChangeCalibration(activeTarget.key, isIdentityCalibration(normalized) ? null : normalized);
        }
      }, 65);
      return;
    }
    draggingRef.current = false;
    window.clearTimeout(liveTimerRef.current);
    onChangeCalibration(activeTarget.key, isIdentityCalibration(normalized) ? null : normalized);
  }

  function pickReferenceHex(next: string) {
    setRefHex(next);
    setHexInput(next);
  }

  const calibratedOutput = useMemo(() => applyColorCalibration(refColor, draft), [refColor, draft]);
  const outputHex = useMemo(() => toHex(calibratedOutput), [calibratedOutput]);
  const calibratedCount = Object.values(calibrations).filter((c) => !isIdentityCalibration(c)).length;

  const channels: {
    id: keyof CalibrationSpec;
    label: string;
    dot: string;
    hint: string;
  }[] = [
    { id: 'r', label: 'Red channel', dot: '#e0636e', hint: 'Lower Red if whites look pinkish or warm reds overpower.' },
    { id: 'g', label: 'Green channel', dot: '#56b582', hint: 'Lower Green if whites or yellows lean greenish.' },
    { id: 'b', label: 'Blue channel', dot: '#5d97e8', hint: 'Lower Blue if purple looks too blue or whites look cool.' },
  ];

  return (
    <section className="calibration-page">
      <div className="flex items-center justify-between gap-3 flex-wrap">
        <div className="flex items-center gap-2.5">
          <h1 className="hi-title">Color Calibration</h1>
          <span
            className="hi-hint-dot"
            title="Calibrate R, G, and B balance individually per device. Saved profiles automatically adjust every preset, effect, and 2D Canvas color sent to that device without altering UI color pickers."
          >
            <Info size={14} strokeWidth={1.5} />
          </span>
        </div>
        <div className="flex items-center gap-2.5 flex-wrap">
          <span className="hi-badge">{calibratedCount} calibrated</span>
          {desktop && (
            <button
              type="button"
              className={'hi-action' + (liveCompare ? ' hi-primary' : '')}
              aria-pressed={liveCompare}
              onClick={() => setLiveCompare((v) => !v)}
              title="Temporarily send the selected solid reference color to all devices so you can compare them side-by-side"
            >
              {liveCompare ? <Eye size={15} /> : <EyeOff size={15} />}
              {liveCompare ? 'Hardware compare active' : 'Compare on hardware'}
            </button>
          )}
        </div>
      </div>

      <div className="calibration-layout">
        <aside className="calibration-panel frosted-panel">
          <div className="flex items-center justify-between gap-2 mb-3">
            <h2 className="hi-subhead">Devices</h2>
            <span className="hi-note">{targets.length} available</span>
          </div>
          <div className="calibration-device-list" role="listbox" aria-label="Devices to calibrate">
            {targets.length === 0 && (
              <p className="hi-note">No visible devices found. Restore hidden devices in Settings.</p>
            )}
            {targets.map((target) => {
              const selected = activeTarget?.key === target.key;
              const cal = calibrations[target.key];
              const isCalibrated = !isIdentityCalibration(cal);
              return (
                <button
                  key={target.key}
                  type="button"
                  role="option"
                  aria-selected={selected}
                  className="calibration-device-item"
                  onClick={() => onSelectKey(target.key)}
                >
                  <span className="shrink-0">
                    {target.channel ? <DeviceIcon device={target.channel} /> : <Bluetooth size={17} strokeWidth={1.5} />}
                  </span>
                  <span className="min-w-0 flex-1 text-left">
                    <span className="block font-medium truncate">{target.name}</span>
                    <small className="block text-xs opacity-75 truncate">{target.subtitle}</small>
                  </span>
                  <span className={'calibration-chip' + (isCalibrated ? ' active' : '')}>
                    {formatCalibrationSummary(cal)}
                  </span>
                </button>
              );
            })}
          </div>
        </aside>

        <article className="calibration-panel frosted-panel calibration-workbench">
          {activeTarget ? (
            <>
              <header className="flex items-start justify-between gap-3 flex-wrap">
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    {activeTarget.channel ? <DeviceIcon device={activeTarget.channel} /> : <Bluetooth size={18} strokeWidth={1.5} />}
                    <h2 className="hi-subhead truncate">{activeTarget.name}</h2>
                  </div>
                  <p className="hi-note mt-0.5">{activeTarget.subtitle}</p>
                </div>
                <button
                  type="button"
                  className="hi-action"
                  disabled={busy || isIdentityCalibration(draft)}
                  onClick={() => commitCalibration(DEFAULT_CALIBRATION, false)}
                >
                  <RotateCcw size={14} />
                  Reset to 100%
                </button>
              </header>

              {activeTarget.unavailableReason && (
                <p role="status" className="calibration-notice">
                  {activeTarget.unavailableReason}
                </p>
              )}
              {!activeTarget.unavailableReason && activeTarget.virtualOnly && (
                <p role="status" className="calibration-notice">
                  Virtual preview mode. Connect physical hardware to compare real LEDs; calibration profiles still save and apply automatically.
                </p>
              )}
              {!activeTarget.unavailableReason && !activeTarget.virtualOnly && activeTarget.staticOnly && (
                <p role="status" className="calibration-notice">
                  Static Only device: hardware updates when you release each slider to prevent flicker and flash wear.
                </p>
              )}

              <section className="calibration-section">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <h3 className="text-sm font-medium">Reference solid color</h3>
                  <div className="flex items-center gap-2">
                    <input
                      type="color"
                      aria-label="Reference solid color picker"
                      value={refHex}
                      onChange={(e) => pickReferenceHex(e.target.value)}
                      className="calibration-color-input"
                    />
                    <input
                      type="text"
                      aria-label="Reference solid color hex"
                      maxLength={7}
                      value={hexInput}
                      onBlur={() => setHexInput(refHex)}
                      onChange={(e) => {
                        const raw = e.target.value;
                        setHexInput(raw);
                        if (/^#?[0-9a-f]{6}$/i.test(raw)) {
                          const normalized = '#' + raw.replace('#', '').toLowerCase();
                          setRefHex(normalized);
                        }
                      }}
                      className="hex !w-24"
                    />
                  </div>
                </div>
                <div className="calibration-swatches">
                  {REFERENCE_SWATCHES.map((swatch) => {
                    const active = refHex.toLowerCase() === swatch.hex.toLowerCase();
                    return (
                      <button
                        key={swatch.name}
                        type="button"
                        className="calibration-swatch-btn"
                        aria-pressed={active}
                        onClick={() => pickReferenceHex(swatch.hex)}
                        title={`${swatch.name} (${swatch.hex.toUpperCase()})`}
                      >
                        <span className="calibration-swatch-dot" style={{ background: swatch.hex }} />
                        <span>{swatch.name}</span>
                        {active && <Check size={12} />}
                      </button>
                    );
                  })}
                </div>
              </section>

              <section className="calibration-compare">
                <div className="calibration-compare-card">
                  <span className="calibration-compare-dot" style={{ background: refHex }} />
                  <div className="min-w-0">
                    <span className="block text-sm font-medium">Intended reference</span>
                    <small className="block hi-note font-mono">
                      RGB({refColor.r}, {refColor.g}, {refColor.b}) · {refHex.toUpperCase()}
                    </small>
                  </div>
                </div>
                <div className="calibration-compare-card">
                  <span className="calibration-compare-dot" style={{ background: outputHex }} />
                  <div className="min-w-0">
                    <span className="block text-sm font-medium">Adjusted output to {activeTarget.name}</span>
                    <small className="block hi-note font-mono">
                      RGB({calibratedOutput.r}, {calibratedOutput.g}, {calibratedOutput.b}) · {outputHex.toUpperCase()}
                    </small>
                  </div>
                </div>
              </section>

              <section className="calibration-channels">
                {channels.map(({ id, label: chLabel, dot, hint }) => {
                  const pct = Math.round(draft[id] * 100);
                  const stepChange = (delta: number) => {
                    const nextVal = Math.min(1, Math.max(0, Math.round((draft[id] + delta) * 100) / 100));
                    commitCalibration({ ...draft, [id]: nextVal }, false);
                  };
                  return (
                    <div key={id} className="calibration-channel-row">
                      <div className="flex items-center justify-between gap-2">
                        <label htmlFor={`cal-${id}`} className="flex items-center gap-2 font-medium text-sm">
                          <span className="w-2.5 h-2.5 rounded-full shrink-0" style={{ background: dot }} />
                          {chLabel}
                        </label>
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            className="calibration-nudge"
                            aria-label={`Decrease ${chLabel}`}
                            disabled={pct <= 0}
                            onClick={() => stepChange(-0.01)}
                          >
                            <Minus size={12} />
                          </button>
                          <output className="font-mono text-sm tabular-nums w-11 text-center">{pct}%</output>
                          <button
                            type="button"
                            className="calibration-nudge"
                            aria-label={`Increase ${chLabel}`}
                            disabled={pct >= 100}
                            onClick={() => stepChange(0.01)}
                          >
                            <Plus size={12} />
                          </button>
                        </div>
                      </div>
                      <input
                        id={`cal-${id}`}
                        type="range"
                        aria-label={chLabel}
                        min={0}
                        max={1}
                        step={0.01}
                        value={draft[id]}
                        onChange={(e) => commitCalibration({ ...draft, [id]: e.target.valueAsNumber }, true)}
                        onPointerUp={() => commitCalibration(draft, false)}
                        onPointerCancel={() => commitCalibration(draft, false)}
                        onKeyUp={() => commitCalibration(draft, false)}
                        onBlur={() => {
                          if (draggingRef.current) commitCalibration(draft, false);
                        }}
                      />
                      <small className="hi-note block">{hint}</small>
                    </div>
                  );
                })}
              </section>

              <p className="hi-note">
                Calibration saves automatically per device and applies in the background to every preset, All Presets, Custom Canvas paint, and live effect without changing your UI color pickers.
              </p>
            </>
          ) : (
            <p className="hi-note">Connect or restore a device to calibrate its RGB channels.</p>
          )}
        </article>
      </div>
    </section>
  );
}
