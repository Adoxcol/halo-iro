export type Point = { x: number; y: number };

export const clamp = (x: number, min = 0, max = 1) => Math.max(min, Math.min(max, x));

export function clampFocus(pt: Point, zoom: number, locked: boolean): Point {
  if (!locked) return { x: clamp(pt.x), y: clamp(pt.y) };
  const pad = zoom <= 1 ? 0.5 : 0.5 / zoom;
  return { x: clamp(pt.x, pad, 1 - pad), y: clamp(pt.y, pad, 1 - pad) };
}
