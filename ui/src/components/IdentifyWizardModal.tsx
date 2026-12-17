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
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4">
      <div className="hi-dialog w-full max-w-2xl space-y-5">
        <div className="flex items-start justify-between">
          <div className="space-y-1">
            <div className="inline-flex items-center gap-2 text-xs font-mono uppercase tracking-wider opacity-75">
              <Sparkles className="w-4 h-4" strokeWidth={1.5} />
              Signal Identify &amp; Template Wizard
            </div>
            <h2 className="hi-title">
              Which component is lit cyan?
            </h2>
            <p className="hi-note font-mono">
              Channel: {target.hardware_label} · Bus: {target.bus}
            </p>
          </div>
          <button
            aria-label="Close wizard"
            onClick={() => {
              onCalibratePreview(null);
              onClose();
            }}
            className="hi-action"
          >
            <X className="w-4 h-4" strokeWidth={1.5} />
          </button>
        </div>

        {/* Nickname */}
        <div className="space-y-1.5">
          <label className="text-sm font-medium block">
            Custom Nickname
          </label>
          <input
            value={nickname}
            onChange={(e) => setNickname(e.target.value)}
            placeholder="For example, Front fans"
            className="w-full rounded-lg border border-current/20 bg-transparent px-3.5 py-2 text-base"
          />
        </div>

        {/* Template Picker */}
        <div className="space-y-2">
          <label className="text-sm font-medium block">
            Select Hardware Template
          </label>
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
            {TEMPLATES.map((item) => {
              const active = template === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setTemplate(item.id)}
                  className="hi-option flex-col items-start gap-0.5 p-3"
                >
                  <div className="text-sm font-medium">{item.label}</div>
                  <div className="text-xs opacity-75 line-clamp-1">
                    {item.desc}
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Live LED-Count Calibrator */}
        <div className="rounded-xl border border-current/15 p-4 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <span className="inline-flex items-center gap-2 text-sm font-medium">
              <SlidersHorizontal className="w-4 h-4" strokeWidth={1.5} />
              Live LED-Count Calibrator (Stop when last LED turns red)
            </span>
            <span className="hi-badge font-mono">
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
            className="w-full"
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
              <span className="text-xs font-mono opacity-75">+{ledCount - 30} more</span>
            )}
          </div>

          {template === 'mirrored_fan_hub' && (
            <div className="pt-2 flex items-center justify-between text-sm">
              <span>Number of fans mirrored on this passive hub:</span>
              <input
                type="number"
                min={1}
                max={12}
                value={mirroredCopies}
                onChange={(e) => setMirroredCopies(Math.max(1, Number(e.target.value)))}
                className="w-16 rounded border border-current/25 bg-transparent px-2 py-1 text-center font-mono"
              />
            </div>
          )}
        </div>

        <div className="flex items-center justify-end gap-2.5 pt-1">
          <button
            onClick={() => {
              onCalibratePreview(null);
              onClose();
            }}
            className="hi-action"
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
            className="hi-action hi-primary"
          >
            <Check className="w-4 h-4" strokeWidth={1.5} />
            Save to Canvas
          </button>
        </div>
      </div>
    </div>
  );
};
