import type { ChannelMapping, DeviceCategory, DeviceTemplate } from '../types';
import type { Color } from '../settings';
import type { Point } from '../painting';
import { getHardwarePalette, type HardwarePalette } from '../themes.ts';

type Key = Point & { w: number; h: number };
type Ctx = CanvasRenderingContext2D;
export type Layout = {
  kind: 'keyboard' | 'ram' | 'fan' | 'gpu' | 'strip';
  category?: DeviceCategory;
  template?: DeviceTemplate;
  points: Key[];
  center: Point;
  w: number;
  h: number;
  radius: number;
  caps?: Key[];
};

const DEFAULT_PALETTE = getHardwarePalette('dark');

export function shape(d: ChannelMapping): Layout['kind'] {
  if (d.template === 'keyboard' || d.category === 'keyboard') return 'keyboard';
  if (d.template === 'ram_stick' || d.category === 'ram') return 'ram';
  if (
    ['case_fan', 'mirrored_fan_hub', 'aio_pump'].includes(d.template) ||
    ['case_fans', 'aio_cooler'].includes(d.category ?? '')
  ) {
    return 'fan';
  }
  if (d.template === 'gpu' || d.category === 'gpu') return 'gpu';
  return 'strip';
}

// Six rows in key units. Gaps and navigation keys follow the 82-key ANSI map.
const ones = (n: number) => Array<number>(n).fill(1);
const ansi = [
  [1, ...ones(12), 1],
  [...ones(13), 2, 1],
  [1.5, ...ones(12), 1.5, 1],
  [1.75, ...ones(11), 2.25, 1],
  [2.25, ...ones(10), 1.75, 1, 1],
  [1.25, 1.25, 1.25, 6.25, 1, 1, 1, 1, 1, 1],
];

function keyboard(n: number): Key[] {
  if (n === 82) {
    return ansi.flatMap((row, r) => {
      let x = 0;
      return row.map((w, i) => {
        if (
          (r === 0 && [1, 5, 9, 13].includes(i)) ||
          (r > 0 && r < 5 && i === row.length - 1) ||
          (r === 5 && i === 7)
        ) {
          x += 0.25;
        }
        const arrow = (r === 4 && i === 12) || (r === 5 && i >= 7);
        const key = { x: x + w / 2, y: r + 0.5 + (r === 0 ? 0 : arrow ? 0.5 : 0.25), w: w - 0.12, h: 0.88 };
        x += w;
        return key;
      });
    });
  }
  const rows = n < 12 ? 1 : n <= 70 ? 5 : 6;
  const cols = Math.ceil(n / rows);
  return Array.from({ length: rows }, (_, r) => {
    const count = Math.floor(n / rows) + (r < n % rows ? 1 : 0);
    const sizes = ones(count);
    if (rows > 1 && count >= 8) {
      if (r === rows - 1) sizes[Math.floor(count * 0.4)] = 5.5;
      else if (r === rows - 2) {
        sizes[0] = 2.25;
        sizes[count - 1] = 2.5;
      } else if (r === rows - 3) {
        sizes[0] = 1.75;
        sizes[count - 1] = 2.25;
      } else if (r === rows - 4) sizes[0] = 1.5;
    }
    const unit = 16.25 / sizes.reduce((a, b) => a + b, 0);
    let left = 0;
    return sizes.map((size) => {
      const w = size * unit;
      const key = { x: left + w / 2, y: ((r + 0.5) * 6.5) / rows, w: w * 0.89, h: Math.min((6.5 / rows) * 0.87, 16 / cols) };
      left += w;
      return key;
    });
  }).flat();
}

export function geometry(dev: ChannelMapping, width: number, height: number): Layout {
  const kind = shape(dev);
  const n = Math.max(1, dev.led_count);
  const ratio = { keyboard: 2.48, ram: 0.245, fan: 1, gpu: 3.7, strip: 7 }[kind];
  const w = Math.min(width, height * ratio) * 0.94;
  const h = w / ratio;
  const cx = width / 2;
  const cy = height / 2;
  const center = { x: cx, y: cy };
  const keys = kind === 'keyboard' ? keyboard(n === 1 ? 82 : n) : [];
  const keyRect = (k: Key) => {
    const u = w / 17;
    return { x: cx + (k.x - 8.125) * u, y: cy + (k.y - 3.25) * u, w: k.w * u, h: k.h * u };
  };
  if (kind === 'keyboard' && n === 1) {
    return {
      kind,
      category: dev.category,
      template: dev.template,
      center,
      w,
      h,
      points: [{ ...center, w: w * 0.94, h: h * 0.93 }],
      radius: 1,
      caps: keys.map(keyRect),
    };
  }
  const points = Array.from({ length: n }, (_, i) => {
    if (kind === 'keyboard') return keyRect(keys[i]);
    if (kind === 'fan') {
      const t = (i / n) * 2 * Math.PI;
      const r = w * 0.413;
      const size = Math.min(w * 0.094, (r * 5.8) / n);
      return { x: cx + r * Math.cos(t), y: cy + r * Math.sin(t), w: size, h: size };
    }
    const f = (i + 0.5) / n - 0.5;
    if (kind === 'ram') return { x: cx - w * 0.08, y: cy + f * h * 0.9, w: w * 0.44, h: (h * 0.83) / n };
    return { x: cx + f * w * 0.93, y: cy - (kind === 'gpu' ? h * 0.31 : 0), w: (w * 0.86) / n, h: h * (kind === 'gpu' ? 0.13 : 0.52) };
  });
  const radius = Math.max(0.2, Math.min(...points.map((p) => Math.min(p.w, p.h))) * 0.54);
  return { kind, category: dev.category, template: dev.template, center, w, h, points, radius };
}

function rect(c: Ctx, x: number, y: number, w: number, h: number, r: number) {
  c.beginPath();
  c.roundRect(x - w / 2, y - h / 2, w, h, r);
  c.fill();
}

export function drawCase(c: Ctx, layout: Layout, palette: HardwarePalette = DEFAULT_PALETTE) {
  const { kind, category, template, w, h, center: { x, y } } = layout;
  const rCorner = Math.min(w, h) * 0.11;

  c.fillStyle = palette.caseBg;
  c.lineWidth = 1.25;
  c.strokeStyle = palette.caseBorder;
  rect(c, x, y, w, h, rCorner);
  c.stroke();

  if (kind === 'gpu' || kind === 'fan') {
    const ring = (cx: number, cy: number, r: number) => {
      c.save();
      c.translate(cx, cy);
      c.fillStyle = palette.wellBg;
      c.beginPath();
      c.arc(0, 0, r, 0, 2 * Math.PI);
      c.fill();
      c.strokeStyle = palette.caseBorder;
      c.lineWidth = 1;
      c.stroke();

      c.fillStyle = palette.bladeBg;
      for (let j = 0; j < 9; j++) {
        c.rotate((Math.PI * 2) / 9);
        c.beginPath();
        c.moveTo(0, -r * 0.1);
        c.quadraticCurveTo(-r * 0.35, -r * 0.58, -r * 0.1, -r * 0.93);
        c.quadraticCurveTo(r * 0.24, -r * 0.99, r * 0.38, -r * 0.78);
        c.quadraticCurveTo(0, -r * 0.65, r * 0.18, -r * 0.12);
        c.fill();
      }
      c.fillStyle = palette.hubBg;
      c.beginPath();
      c.arc(0, 0, r * 0.3, 0, Math.PI * 2);
      c.fill();
      c.strokeStyle = palette.caseBorder;
      c.stroke();
      c.restore();
    };

    if (kind === 'gpu') {
      for (let i = -1; i <= 1; i++) {
        ring(x + i * w * 0.31, y + h * 0.13, h * 0.315);
      }
    } else if (category === 'aio_cooler' || template === 'aio_pump') {
      c.fillStyle = palette.wellBg;
      rect(c, x, y, w * 0.72, h * 0.72, rCorner * 0.8);
      c.strokeStyle = palette.caseBorder;
      c.stroke();
      c.fillStyle = palette.hubBg;
      c.beginPath();
      c.arc(x, y, w * 0.2, 0, Math.PI * 2);
      c.fill();
      c.stroke();
    } else {
      ring(x, y, w * 0.35);
      c.fillStyle = palette.bladeBg;
      for (const a of [-1, 1]) {
        for (const b of [-1, 1]) {
          rect(c, x + a * w * 0.41, y + b * w * 0.41, w * 0.06, w * 0.06, w * 0.03);
        }
      }
    }
  } else if (kind === 'ram') {
    c.fillStyle = palette.wellBg;
    rect(c, x + w * 0.12, y, w * 0.34, h * 0.9, 2);
    c.fillStyle = palette.pinBg;
    for (let i = 0; i < 32; i++) {
      if (i !== 13) rect(c, x + w * 0.445, y + h * 0.027 * (i - 15.5), w * 0.085, h * 0.019, 1);
    }
  } else if (category === 'mouse' || template === 'mouse') {
    c.fillStyle = palette.wellBg;
    rect(c, x, y - h * 0.18, w * 0.09, h * 0.22, 3);
  }
}

export function drawLight(
  c: Ctx,
  l: Layout,
  i: number,
  color: Color,
  hover: boolean,
  palette: HardwarePalette = DEFAULT_PALETTE,
) {
  if (l.caps) {
    const board = { ...l, points: l.caps, caps: undefined };
    l.caps.forEach((_, j) => drawLight(c, board, j, color, false, palette));
    if (hover) {
      c.strokeStyle = palette.caseBorder;
      c.lineWidth = 2;
      rectOutline(c, l.center.x, l.center.y, l.w, l.h);
    }
    return;
  }
  const { x, y, w, h } = l.points[i];
  const peak = Math.max(color.r, color.g, color.b);
  const boost = peak > 0 ? Math.max(1, (96 + (159 * peak) / 255) / peak) : 1;
  const fill = peak
    ? 'rgb(' + [color.r, color.g, color.b].map((v) => Math.min(255, Math.round(v * boost))).join(',') + ')'
    : palette.ledOff;
  const size = Math.min(w, h);
  c.shadowColor = peak ? fill : 'transparent';
  c.shadowBlur = peak ? Math.min(18, size * 0.85) : 0;
  c.fillStyle = fill;
  if (l.kind === 'fan') {
    const angle = (i / l.points.length) * Math.PI * 2;
    const step = Math.PI / l.points.length;
    c.beginPath();
    c.arc(l.center.x, l.center.y, l.w * 0.413, angle - step * 0.96, angle + step * 0.96);
    c.strokeStyle = fill;
    c.lineWidth = l.w * 0.086;
    c.stroke();
    if (i === 0) {
      c.beginPath();
      c.arc(l.center.x, l.center.y, l.w * 0.073, 0, Math.PI * 2);
      c.strokeStyle = fill;
      c.lineWidth = l.w * 0.014;
      c.stroke();
    }
  }
  rect(c, x, y, w, h, l.kind === 'keyboard' ? size * 0.17 : size * 0.35);
  c.shadowBlur = 0;

  if (!peak) {
    c.strokeStyle = palette.ledOffRing;
    c.lineWidth = 0.75;
    c.beginPath();
    c.roundRect(x - w / 2, y - h / 2, w, h, l.kind === 'keyboard' ? size * 0.17 : size * 0.35);
    c.stroke();
  }

  if (l.kind === 'keyboard') {
    c.fillStyle = palette.keycapBg;
    rect(c, x, y - h * 0.035, w * 0.84, h * 0.78, size * 0.12);
    c.fillStyle = fill;
    rect(c, x, y, w * 0.28, h * 0.14, size * 0.06);
  }
  if (hover) {
    c.strokeStyle = palette.caseBorder;
    c.lineWidth = 2;
    rectOutline(c, x, y, w, h);
  }
}

function rectOutline(c: Ctx, x: number, y: number, w: number, h: number) {
  c.beginPath();
  c.roundRect(x - w / 2 - 1, y - h / 2 - 1, w + 2, h + 2, 3);
  c.stroke();
}
