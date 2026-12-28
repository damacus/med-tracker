import { DIGITS, luminance, regions } from './reading-photo-pixels.js';

function distance(a, b) {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function line(a, b) {
  const length = distance(a, b);
  const x = (b.y - a.y) / length;
  const y = (a.x - b.x) / length;
  return { x, y, offset: x * a.x + y * a.y };
}

function intersection(a, b) {
  const det = a.x * b.y - b.x * a.y;
  return {
    x: (a.offset * b.y - b.offset * a.y) / det,
    y: (a.x * b.offset - b.x * a.offset) / det,
  };
}

function fitSide(points, a, b) {
  const axis = line(a, b);
  const length = distance(a, b);
  const bins = new Float64Array(32).fill(-Infinity);
  for (const p of points) {
    const along = ((p.y - a.y) * axis.x - (p.x - a.x) * axis.y) / length;
    if (along < 0.15 || along >= 0.85) continue;
    const i = Math.floor(along * bins.length);
    bins[i] = Math.max(bins[i], p.x * axis.x + p.y * axis.y - axis.offset);
  }
  let slope = 0,
    shift = 0;
  for (const tolerance of [0.22, 0.09, 0.055, 0.036]) {
    let count = 0,
      u = 0,
      v = 0,
      uu = 0,
      uv = 0;
    for (let i = 0; i < bins.length; i += 1) {
      const x = ((i + 0.5) * length) / bins.length;
      const y = bins[i];
      if (Math.abs(y - shift - slope * x) > tolerance * length) continue;
      count += 1;
      u += x;
      v += y;
      uu += x * x;
      uv += x * y;
    }
    if (count < 8) return null;
    slope = (count * uv - u * v) / (count * uu - u * u);
    shift = (v - slope * u) / count;
  }
  const x = axis.x + slope * axis.y,
    y = axis.y - slope * axis.x;
  return { x, y, offset: x * a.x + y * a.y + shift };
}

function corners(panel, queue, stride) {
  const min = new Int32Array(panel.height).fill(stride);
  const max = new Int32Array(panel.height).fill(-1);
  const upper = new Int32Array(panel.width).fill(panel.height);
  const lower = new Int32Array(panel.width).fill(-1);
  for (let i = 0; i < panel.count; i += 1) {
    const x = queue[i] % stride;
    const y = Math.floor(queue[i] / stride) - panel.top;
    min[y] = Math.min(x, min[y]);
    max[y] = Math.max(x, max[y]);
    upper[x - panel.left] = Math.min(y, upper[x - panel.left]);
    lower[x - panel.left] = Math.max(y, lower[x - panel.left]);
  }
  const points = [];
  for (let i = 0; i < panel.width; i += 1) {
    const x = panel.left + i;
    points.push({ x, y: panel.top + upper[i] }, { x, y: panel.top + lower[i] });
  }
  for (let i = 0; i < panel.height; i += 1) {
    const y = panel.top + i;
    points.push({ x: min[i], y }, { x: max[i], y });
  }
  const extreme = (score) => points.reduce((a, b) => (score(a) > score(b) ? a : b));
  const centre = { x: panel.left + panel.width / 2, y: panel.top + panel.height / 2 };
  const a = extreme((p) => distance(centre, p));
  const c = extreme((p) => distance(a, p));
  const diagonal = line(a, c);
  const project = (p) => diagonal.x * p.x + diagonal.y * p.y;
  const quad = [a, extreme(project), c, extreme((p) => -project(p))];
  const sides = quad.map((p, i) => fitSide(points, p, quad[(i + 1) % 4]));
  if (sides.some((s) => !s)) return null;
  const fitted = sides.map((s, i) => intersection(sides[(i + 3) % 4], s));
  if (
    !fitted.every((a, i) => {
      const b = fitted[(i + 1) % 4],
        c = fitted[(i + 2) % 4];
      return (b.x - a.x) * (c.y - a.y) > (b.y - a.y) * (c.x - a.x);
    })
  )
    return null;
  const lengths = fitted.map((p, i) => distance(p, fitted[(i + 1) % 4]));
  if (!(Math.min(...lengths) > Math.max(...lengths) * 0.48)) return null;
  const start = lengths[0] + lengths[2] < lengths[1] + lengths[3] ? 0 : 1;
  const top =
    fitted[start].y + fitted[start + 1].y < fitted[start + 2].y + fitted[(start + 3) % 4].y ? start : start + 2;
  return fitted.map((_, i) => fitted[(i + top) % 4]);
}

function* panels(image) {
  const { width, height, data } = image;
  const queue = new Uint32Array(width * height);
  const mask = new Uint8Array(queue.length);
  const passes = [
    ...[5, 30].map((colour) => ({ colour })),
    ...[32, 36, 40, 44, 48, 55, 80].map((edge) => ({ edge })),
  ];
  for (const { colour, edge } of passes) {
    for (let i = 0; i < mask.length; i += 1) {
      const r = data[i * 4],
        b = data[i * 4 + 2];
      if (colour) {
        mask[i] = Number(r - b > colour);
        continue;
      }
      const x = i % width;
      if (x < 2 || x >= width - 2 || i < 2 * width || i >= mask.length - 2 * width) {
        mask[i] = 0;
        continue;
      }
      const horizontal = Math.abs(data[i * 4 + 8] - data[i * 4 - 8]);
      const vertical = Math.abs(data[(i + 2 * width) * 4] - data[(i - 2 * width) * 4]);
      mask[i] = Number(r > b && r > 30 && Math.max(horizontal, vertical) < edge);
    }
    for (const region of regions(mask, width, height, 1, queue)) {
      if (
        region.count < mask.length * 0.04 ||
        region.left === 0 ||
        region.top === 0 ||
        region.width + region.left >= width ||
        region.height + region.top >= height
      )
        continue;
      const quad = corners(region, queue, width);
      if (quad && quad.every(({ x, y }) => x >= 0 && x < width - 1 && y >= 0 && y < height - 1)) yield quad;
    }
  }
}

export function rectify(source, quad, width, height) {
  const [a, b, c, d] = quad;
  const ux = b.x - c.x,
    uy = b.y - c.y;
  const vx = d.x - c.x,
    vy = d.y - c.y;
  const dx = a.x - b.x + c.x - d.x,
    dy = a.y - b.y + c.y - d.y;
  const det = ux * vy - uy * vx;
  const g = (dx * vy - dy * vx) / det,
    h = (dy * ux - dx * uy) / det;
  const data = new Uint8ClampedArray(width * height * 4);
  for (let j = 0; j < height; j += 1) {
    const v = (j + 0.5) / height;
    for (let i = 0; i < width; i += 1) {
      const u = (i + 0.5) / width;
      const divisor = 1 + g * u + h * v;
      const x = Math.round((a.x * (1 - u - v) + b.x * (1 + g) * u + d.x * (1 + h) * v) / divisor);
      const y = Math.round((a.y * (1 - u - v) + b.y * (1 + g) * u + d.y * (1 + h) * v) / divisor);
      const offset =
        4 *
        (Math.min(source.height - 1, Math.max(0, y)) * source.width +
          Math.min(source.width - 1, Math.max(0, x)));
      const index = 4 * (j * width + i);
      for (let k = 0; k < 3; k += 1) data[index + k] = source.data[offset + k];
      data[index + 3] = 255;
    }
  }
  return { data, width, height };
}

function stroke(p, x, y, scale, horizontal) {
  let total = 0;
  const step = horizontal ? 1 : 200;
  const normal = horizontal ? 200 : 1;
  const side = Math.round(scale * 10) * normal;
  const near = Math.round(scale * 7) * normal;
  for (let j = -4; j <= 4; j += 1) {
    const index = Math.round(y) * 200 + Math.round(x) + step * Math.round(j * scale * 2.2);
    const center = (p[index - normal] + p[index] + p[index + normal]) / 3;
    const a = p[index - side],
      b = p[index + side];
    const local = (p[index - near] + p[index + near]) / 2 - center;
    total += Math.min(
      120,
      0.65 * Math.min(a, b) + 0.35 * Math.max(a, b) - center,
      horizontal ? 120 : local * 1.15,
    );
  }
  return Math.round(total / 9);
}

function segments(p, x, y, s, w) {
  return [
    stroke(p, x, y - 30 * s, s, true),
    stroke(p, x + w * s, y - 16 * s, s, false),
    stroke(p, x + w * s, y + 16 * s, s, false),
    stroke(p, x, y + 30 * s, s, true),
    stroke(p, x - w * s, y + 16 * s, s, false),
    stroke(p, x - w * s, y - 16 * s, s, false),
    stroke(p, x, y, s, true),
  ];
}

const STACKED_LCD = [
  [40, 74, 1],
  [96, 74, 1],
  [152, 74, 1],
  [40, 152, 1],
  [96, 152, 1],
  [152, 152, 1],
  [91, 219, 0.64],
  [126, 219, 0.64],
  [162, 219, 0.64],
];

function locate(p, [x, y, s], optional) {
  const radius = optional ? Math.round(8 * s) : 8;
  let best = -Infinity,
    result;
  for (let dx = -radius; dx <= radius; dx += 1)
    for (let dy = -9; dy <= 9; dy += 1)
      for (const w of s < 1 ? [16] : [16, 17]) {
        if (y + dy + 40 * s >= 250) continue;
        const values = segments(p, x + dx, y + dy, s, w);
        const quality = values.reduce((sum, n) => sum + Math.max(0, n - 8), 0) - 0.4 * (dx * dx + dy * dy);
        if (quality > best) {
          best = quality;
          result = values;
        }
      }
  return result;
}

function identify(values, optional) {
  const levels = [...values].sort((a, b) => b - a);
  if (optional && levels[0] < 12) return '';
  let best = 0,
    digit = null;
  for (let n = 2; n <= 7; n += 1) {
    const on = levels[n - 1],
      off = Math.max(0, levels[n] ?? 0);
    if (
      on < 10 ||
      (levels[6] < 10 && n >= 5 && on < levels[1] * 0.4 && levels[0] > levels[1] * 1.4) ||
      off > Math.max(16, levels[1] * 0.42) ||
      off > on * 0.8
    )
      continue;
    const key = values.map((v) => (v >= on ? '1' : '0')).join('');
    const value = DIGITS.get(key);
    const quality = (on - off) / Math.max(20, levels[1]);
    if (value && quality > best) {
      best = quality;
      digit = value;
    }
  }
  return digit;
}

function decode(p) {
  return STACKED_LCD.map((l, i) => {
    const values = locate(p, l, i % 3 === 0);
    return identify(values, i % 3 === 0);
  });
}

export function findMonitor(image) {
  const { width, height } = image;
  if (width < 100 || height < 130) return null;
  const candidates = [];
  for (const quad of panels(image)) {
    const slots = decode(luminance(rectify(image, quad, 200, 250)).pixels);
    if (slots.includes(null)) continue;
    const rows = [0, 3, 6].map((i) => slots.slice(i, i + 3).join(''));
    if (rows.some((row) => row.startsWith('0'))) continue;
    const key = rows.join('/');
    const [systolic, diastolic, pulse] = rows;
    candidates.push({ key, quad, readings: { systolic, diastolic, pulse } });
  }
  for (const candidate of candidates) {
    const matching = candidates.filter(
      (other) =>
        other.key === candidate.key &&
        other.quad.every((p, i) => distance(p, candidate.quad[i]) < Math.min(width, height) * 0.07),
    );
    if (matching.length < 2 || matching.length < candidates.length * 0.8) continue;
    const quad = candidate.quad.map((_, i) => {
      const middle = (axis) =>
        matching.map((m) => m.quad[i][axis]).sort((a, b) => a - b)[Math.floor(matching.length / 2)];
      return { x: middle('x') / width, y: middle('y') / height };
    });
    const xs = quad.map((p) => 100 * p.x),
      ys = quad.map((p) => 100 * p.y);
    const frame = [
      Math.floor(Math.min(...xs)),
      Math.ceil(Math.max(...xs)),
      Math.floor(Math.min(...ys)),
      Math.ceil(Math.max(...ys)),
    ];
    return { frame, quad, readings: candidate.readings };
  }
  return null;
}
