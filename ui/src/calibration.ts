import type { Color } from './settings.ts';
import type { ColorCalibration } from './types.ts';

export const DEFAULT_CALIBRATION: ColorCalibration = { r: 1, g: 1, b: 1 };

export function normalizeCalibration(cal?: Partial<ColorCalibration> | null): ColorCalibration {
  const clamp = (v: unknown) => {
    const n = typeof v === 'number' && Number.isFinite(v) ? v : 1;
    return Math.min(1, Math.max(0, Math.round(n * 100) / 100));
  };
  if (!cal) return { ...DEFAULT_CALIBRATION };
  return {
    r: clamp(cal.r),
    g: clamp(cal.g),
    b: clamp(cal.b),
  };
}

export function isIdentityCalibration(cal?: Partial<ColorCalibration> | null): boolean {
  const n = normalizeCalibration(cal);
  return Math.abs(n.r - 1) < 1e-4 && Math.abs(n.g - 1) < 1e-4 && Math.abs(n.b - 1) < 1e-4;
}

export function applyColorCalibration(color: Color, cal?: Partial<ColorCalibration> | null): Color {
  const n = normalizeCalibration(cal);
  return {
    r: Math.min(255, Math.max(0, Math.round(color.r * n.r))),
    g: Math.min(255, Math.max(0, Math.round(color.g * n.g))),
    b: Math.min(255, Math.max(0, Math.round(color.b * n.b))),
  };
}

export function formatCalibrationSummary(cal?: Partial<ColorCalibration> | null): string {
  if (isIdentityCalibration(cal)) return 'Default';
  const n = normalizeCalibration(cal);
  return `R ${Math.round(n.r * 100)} · G ${Math.round(n.g * 100)} · B ${Math.round(n.b * 100)}%`;
}
