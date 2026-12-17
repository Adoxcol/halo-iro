import React from 'react';
import {usePresetActions} from './PresetActions';
import { Check, X } from 'lucide-react';
import { presetPreviewStyle } from '../presets';
import { type SceneProfile } from '../settings';
import { effectLabels } from './DevicePanel';

export function MinimalPinIcon({ pinned, size = 13 }: { pinned: boolean; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      aria-hidden="true"
    >
      <circle
        cx="8"
        cy="8"
        r="5.25"
        stroke="currentColor"
        strokeWidth={pinned ? 1.6 : 1.35}
        strokeOpacity={pinned ? 0.95 : 0.65}
      />
      {pinned && <circle cx="8" cy="8" r="2.4" fill="currentColor" />}
    </svg>
  );
}

export function PresetRow({
  profile,
  source,
  active,
  pinned,
  showDelete = !pinned,
  onApply,
  onTogglePin,
  onDelete,
}: {
  profile: SceneProfile;
  source: 'builtin' | 'custom';
  active: boolean;
  pinned: boolean;
  showDelete?: boolean;
  onApply: () => void;
  onTogglePin: () => void;
  onDelete?: () => void;
}) {
  const actions=usePresetActions();
  const { name, effect } = profile;
  const swatchStyle = presetPreviewStyle(profile, actions.isAltered(name) && source==='builtin' ? 'custom' : source);
  return (
    <div className="preset-item" data-active={active} onContextMenu={e=>actions.open(e,{profile,source,apply:onApply})}>
      <button
        type="button"
        className="preset-apply"
        aria-pressed={active}
        title={(source === 'custom' ? 'Custom preset · ' : 'Preset · ') + name}
        onClick={onApply}
      >
        <span className="palette" style={swatchStyle} />
        <span className="min-w-0 flex-1">
          <span className="preset-name block">{name}{source==='builtin'&&actions.isAltered(name)&&<span title="Customized" className="ml-1 opacity-60"> *</span>}</span>
          {source === 'custom' && (
            <small className="block text-xs opacity-75">
              {effectLabels[effect.kind] ?? effect.kind}
            </small>
          )}
        </span>
        {active && <Check size={14} className="shrink-0" />}
      </button>
      <div className="preset-actions">
        <button
          type="button"
          className="preset-icon-btn"
          title={pinned ? `Unpin ${name}` : `Pin ${name}`}
          aria-label={pinned ? `Unpin ${name}` : `Pin ${name}`}
          onClick={onTogglePin}
        >
          <MinimalPinIcon pinned={pinned} />
        </button>
        {showDelete && onDelete && (
          <button
            type="button"
            className="preset-icon-btn danger"
            title={`Delete ${name}`}
            aria-label={`Delete ${name}`}
            onClick={()=>actions.requestDelete(name,source)}
          >
            <X size={14} strokeWidth={1.75} />
          </button>
        )}
      </div>
    </div>
  );
}

export function DeletePresetDialog({
  dialogRef,
  pending,
  busy,
  onCancel,
  onConfirm,
}: {
  dialogRef: React.RefObject<HTMLDialogElement>;
  pending: { name: string; source: 'builtin' | 'custom' } | null;
  busy: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <dialog
      className="hi-dialog preset-dialog"
      ref={dialogRef}
      aria-labelledby="delete-preset-title"
      onCancel={(e) => {
        e.preventDefault();
        onCancel();
      }}
    >
      <h3 id="delete-preset-title" className="hi-subhead font-display">
        Are you sure you want to delete “{pending?.name ?? ''}”?
      </h3>
      <p className="hi-note my-3 leading-relaxed">
        {pending?.source === 'custom'
          ? 'This permanently removes the custom preset and cannot be undone.'
          : 'You can bring removed built-in presets back anytime with Restore.'}
      </p>
      <div className="flex justify-end gap-2 mt-4">
        <button type="button" className="hi-action" onClick={onCancel}>
          Cancel
        </button>
        <button
          type="button"
          className="hi-action bt-remove"
          disabled={busy}
          onClick={onConfirm}
        >
          <X size={14} strokeWidth={1.75} />
          Delete
        </button>
      </div>
    </dialog>
  );
}
