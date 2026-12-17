export type UiSoundKind = 'primary_action' | 'scene_apply' | 'preset_save';

let audioCtx: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === 'undefined') return null;
  const Ctor = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!Ctor) return null;
  if (!audioCtx) {
    try {
      audioCtx = new Ctor();
    } catch {
      return null;
    }
  }
  if (audioCtx.state === 'suspended') {
    void audioCtx.resume().catch(() => {});
  }
  return audioCtx;
}

export function shouldPlayUiSound(
  enabled: boolean,
  kind: UiSoundKind | null | undefined,
): boolean {
  return Boolean(enabled && kind);
}

/**
 * Quiet, synthesized Web Audio tones reserved strictly for deliberate actions
 * (saving a preset, applying a scene, primary actions).
 * Hover, sliders, startup, and repeated LED painting remain silent.
 */
export function playUiSound(
  kind: UiSoundKind,
  enabled: boolean,
  ctxOverride?: Pick<AudioContext, 'createOscillator' | 'createGain' | 'currentTime' | 'destination'> | null,
): boolean {
  if (!shouldPlayUiSound(enabled, kind)) return false;
  const ctx = ctxOverride === undefined ? getAudioContext() : ctxOverride;
  if (!ctx) return false;

  const now = ctx.currentTime;
  const tone = (freq: number, startOffset: number, duration: number, peak: number, type: OscillatorType = 'sine') => {
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now + startOffset);
    gain.gain.setValueAtTime(0.0001, now + startOffset);
    gain.gain.exponentialRampToValueAtTime(peak, now + startOffset + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + startOffset + duration);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start(now + startOffset);
    osc.stop(now + startOffset + duration + 0.01);
  };

  try {
    if (kind === 'primary_action') {
      tone(540, 0, 0.075, 0.028, 'sine');
    } else if (kind === 'scene_apply') {
      tone(440, 0, 0.09, 0.028, 'sine');
      tone(659.25, 0.045, 0.11, 0.026, 'sine');
    } else {
      tone(523.25, 0, 0.09, 0.032, 'triangle');
      tone(783.99, 0.055, 0.13, 0.032, 'sine');
    }
    return true;
  } catch {
    return false;
  }
}
