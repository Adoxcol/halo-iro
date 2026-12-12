import React, { useState } from 'react';
import { Sparkles, Check, X, SlidersHorizontal } from 'lucide-react';
import { ChannelMapping, DeviceTemplate } from '../types';

const TEMPLATES: { id: DeviceTemplate; label: string; desc: string }[] = [
  { id: 'mirrored_fan_hub', label: 'Mirrored Fan Hub', desc: 'A 5V ARGB splitter with several fans' },
  { id: 'case_fan', label: 'Single Case Fan', desc: 'Circular ring of addressable LEDs' },
  { id: 'led_strip', label: 'LED Strip', desc: 'Linear desk or case light strip' },
  { id: 'aio_pump', label: 'AIO Cooler / Pump', desc: 'CPU waterblock halo' },
  { id: 'ram_stick', label: 'RAM Stick', desc: 'Vertical memory light bar (DDR4/DDR5)' },
  { id: 'gpu', label: 'Graphics Card', desc: 'Horizontal shroud & side bar' },
  { id: 'keyboard', label: 'Keyboard', desc: 'Per-key matrix layout' },
  { id: 'mouse', label: 'Mouse', desc: 'Logo / scroll / underglow zone' },
  { id: 'custom_zone', label: 'Custom Zone', desc: 'Any generic lighting channel' },
];

interface Props {
  target: ChannelMapping;
  onClose: () => void;
  onSave: (updated: ChannelMapping) => void;
  onCalibratePreview: (ledCount: number | null) => void;
}

export const IdentifyWizardModal: React.FC<Props> = ({
  target,
  onClose,
  onSave,
  onCalibratePreview,
}) => {
  const [nickname, setNickname] = useState(target.nickname ?? target.auto_nickname ?? '');
  const [template, setTemplate] = useState<DeviceTemplate>(target.template);
  const [ledCount, setLedCount] = useState(target.led_count);
  const [mirroredCopies, setMirroredCopies] = useState(target.mirrored_copies);

  const handleLedChange = (val: number) => {
    setLedCount(val);
    onCalibratePreview(val);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 backdrop-blur-sm p-4">
      <div className="frosted-panel w-full max-w-2xl rounded-xl border border-white/70 dark:border-dark-outline-variant/60 p-6 space-y-5">
        <div className="flex items-start justify-between">
          <div className="space-y-1">
            <div className="inline-flex items-center gap-2 text-xs font-mono uppercase tracking-wider text-light-primary dark:text-dark-primary">
              <Sparkles className="w-3.5 h-3.5" />
              Signal Identify &amp; Template Wizard
            </div>
            <h2 className="font-display text-2xl font-light text-light-on-surface dark:text-dark-on-surface">
              Which component is lit cyan?
            </h2>
            <p className="text-xs text-light-on-surface-variant dark:text-dark-on-surface-variant font-mono">
              Channel: {target.hardware_label} · Bus: {target.bus}
            </p>
          </div>
          <button
            onClick={() => {
              onCalibratePreview(null);
              onClose();
            }}
            className="p-2 rounded-full hover:bg-black/5 dark:hover:bg-white/10"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Nickname */}
        <div className="space-y-1.5">
          <label className="text-xs font-medium text-light-on-surface-variant dark:text-dark-on-surface-variant">
            Custom Nickname
          </label>
          <input
            value={nickname}
            onChange={(e) => setNickname(e.target.value)}
            placeholder="For example, Front fans"
            className="w-full rounded-lg border border-light-outline-variant/60 dark:border-dark-outline-variant bg-white/70 dark:bg-dark-surface-container px-3.5 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-light-primary/40"
          />
        </div>

        {/* Template Picker */}
        <div className="space-y-2">
          <label className="text-xs font-medium text-light-on-surface-variant dark:text-dark-on-surface-variant">
            Select Hardware Template
          </label>
          <div className="grid grid-cols-3 gap-2">
            {TEMPLATES.map((item) => {
              const active = template === item.id;
              return (
                <button
                  key={item.id}
                  onClick={() => setTemplate(item.id)}
                  className={`text-left rounded-lg p-2.5 border transition ${
                    active
                      ? 'border-light-primary bg-misty-lavender/70 dark:bg-dark-primary/20 dark:border-dark-primary'
                      : 'border-light-outline-variant/40 dark:border-dark-outline-variant/50 hover:bg-white/50 dark:hover:bg-white/5'
                  }`}
                >
                  <div className="text-xs font-medium">{item.label}</div>
                  <div className="text-[11px] text-light-on-surface-variant dark:text-dark-on-surface-variant line-clamp-1">
                    {item.desc}
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Live LED-Count Calibrator */}
        <div className="rounded-lg bg-light-surface-container-low/80 dark:bg-dark-surface-container p-4 space-y-3 border border-light-outline-variant/30 dark:border-dark-outline-variant/40">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-xs font-medium">
              <SlidersHorizontal className="w-3.5 h-3.5" />
              Live LED-Count Calibrator (Stop when last LED turns red)
            </span>
            <span className="font-mono text-xs px-2 py-0.5 rounded bg-white/80 dark:bg-dark-surface-container-high">
              {ledCount} LEDs
            </span>
          </div>
          <input
            type="range"
            min={1}
            max={target.max_led_count ?? 120}
            disabled={target.resizable === false}
            value={ledCount}
            onChange={(e) => handleLedChange(Number(e.target.value))}
            className="w-full accent-light-primary"
          />
          <div className="flex items-center gap-1 flex-wrap">
            {Array.from({ length: Math.min(ledCount, 30) }).map((_, i) => (
              <span
                key={i}
                className="w-2.5 h-2.5 rounded-full"
                style={{
                  backgroundColor:
                    i + 1 === Math.min(ledCount, 30) ? '#FF4054' : '#5CE6A5',
                }}
              />
            ))}
            {ledCount > 30 && (
              <span className="text-[11px] font-mono opacity-70">+{ledCount - 30} more</span>
            )}
          </div>

          {template === 'mirrored_fan_hub' && (
            <div className="pt-2 flex items-center justify-between text-xs">
              <span>Number of fans mirrored on this passive hub:</span>
              <input
                type="number"
                min={1}
                max={12}
                value={mirroredCopies}
                onChange={(e) => setMirroredCopies(Math.max(1, Number(e.target.value)))}
                className="w-16 rounded border border-light-outline-variant/60 dark:border-dark-outline-variant bg-white/80 dark:bg-dark-surface-container-high px-2 py-1 text-center font-mono"
              />
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2 pt-1">
          <button
            onClick={() => {
              onCalibratePreview(null);
              onClose();
            }}
            className="px-4 py-2 rounded-lg text-xs font-medium hover:bg-black/5 dark:hover:bg-white/10"
          >
            Cancel
          </button>
          <button
            onClick={() => {
              onCalibratePreview(null);
              onSave({
                ...target,
                nickname: nickname.trim() || null,
                template,
                led_count: ledCount,
                mirrored_copies: template === 'mirrored_fan_hub' ? mirroredCopies : 1,
                needs_mapping: false,
              });
            }}
            className="inline-flex items-center gap-1.5 px-4 py-2 rounded-lg text-xs font-medium bg-light-primary text-white dark:bg-dark-primary dark:text-dark-on-primary shadow-sm"
          >
            <Check className="w-3.5 h-3.5" />
            Save to Canvas
          </button>
        </div>
      </div>
    </div>
  );
};
