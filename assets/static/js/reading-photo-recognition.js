import { DIGITS, luminance, regions } from './reading-photo-pixels.js';
import { findMonitor } from './reading-photo-panel.js';

const FIELDS = ['systolic', 'diastolic', 'pulse'];

function splitLuminance({ pixels, histogram, sum }) {
  let leftCount = 0;
  let leftSum = 0;
  let bestVariance = 0;
  let split;
  for (const [level, count] of histogram.entries()) {
    if (!count) continue;
    leftCount += count;
    leftSum += count * level;
    const rightCount = pixels.length - leftCount;
    if (!rightCount) break;
    const dark = leftSum / leftCount;
    const light = (sum - leftSum) / rightCount;
    const variance = leftCount * rightCount * (light - dark) ** 2;
    if (variance > bestVariance) {
      bestVariance = variance;
      split = { dark, light, darkIsForeground: leftCount < rightCount };
    }
  }
  return split;
}

function bands(counts, minimum, gap) {
  const intervals = [];
  for (let i = 0; i < counts.length; i += 1) {
    if (counts[i] < minimum) continue;
    const previous = intervals.at(-1);
    if (previous && i - previous[1] <= gap) previous[1] = i + 1;
    else intervals.push([i, i + 1]);
  }
  return intervals;
}

function fillRatio(pixels, stride, box, area) {
  const [left, right, top, bottom] = area;
  const firstX = box.x + Math.floor(box.width * left);
  const lastX = box.x + Math.ceil(box.width * right);
  const firstY = box.y + Math.floor(box.height * top);
  const lastY = box.y + Math.ceil(box.height * bottom);
  let filled = 0;
  for (let y = firstY; y < lastY; y += 1) {
    for (let x = firstX; x < lastX; x += 1) filled += pixels[y * stride + x];
  }
  return filled / ((lastX - firstX) * (lastY - firstY));
}

const SEGMENTS = [
  [.36, .64, 0, .10], [.78, .96, .17, .38], [.78, .96, .61, .82],
  [.36, .64, .90, 1], [.04, .22, .61, .82], [.04, .22, .17, .38], [.36, .64, .44, .56],
];

function digitAt(pixels, stride, box) {
  const proportion = box.width / box.height;
  if (proportion <= .23) {
    const upper = fillRatio(pixels, stride, box, [0, 1, .12, .43]);
    const lower = fillRatio(pixels, stride, box, [0, 1, .57, .88]);
    return upper >= .58 && lower >= .58 ? '1' : null;
  }
  if (proportion > 1 || box.width < 4) return null;
  const ratios = SEGMENTS.map(area => fillRatio(pixels, stride, box, area));
  if (ratios.some(ratio => ratio > .22 && ratio < .55)) return null;
  return DIGITS.get(ratios.map(ratio => ratio >= .55 ? '1' : '0').join('')) ?? null;
}

function readBand(pixels, width, top, bottom) {
  const columns = new Uint16Array(width);
  const height = bottom - top;
  for (let y = top; y < bottom; y += 1) {
    for (let x = 0; x < width; x += 1) columns[x] += pixels[y * width + x];
  }
  const digits = bands(columns, Math.max(2, Math.round(height * .09)), Math.round(height * .07));
  if (digits.length < 2 || digits.length > 3) return null;
  const values = digits.map(([left, right]) => digitAt(pixels, width, { x: left, y: top, width: right - left, height }));
  if (!values.every(Boolean) || values[0] === '0') return null;
  return { value: values.join(''), left: digits[0][0], right: digits.at(-1)[1], top, bottom };
}

function readAtThreshold(luminance, width, height, threshold, darkIsForeground) {
  const pixels = new Uint8Array(luminance.length);
  const rows = new Uint16Array(height);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const index = y * width + x;
      const foreground = Number((luminance[index] <= threshold) === darkIsForeground);
      pixels[index] = foreground;
      rows[y] += foreground;
    }
  }
  return readRows(pixels, rows, width, height, Math.max(4, Math.round(height * .045)));
}

function readRows(pixels, rows, width, height, gap) {
  const lines = bands(rows, Math.max(2, Math.round(width * .012)), gap)
    .filter(([top, bottom]) => bottom - top >= Math.max(14, height * .08));
  if (lines.length !== 3) return [];
  if (lines.some(([top, bottom]) => bottom - top > height * .55)) return [];
  return lines.map(([top, bottom]) => readBand(pixels, width, top, bottom));
}

function readUniformDisplay(image) {
  const { width, height } = image;
  if (width < 14 || height < 30) return [];
  const levels = luminance(image);
  const split = splitLuminance(levels);
  if (!split || split.light - split.dark < 28) return [];
  const trials = [.5, .36, .64].map(mix => readAtThreshold(
    levels.pixels, width, height, split.dark + (split.light - split.dark) * mix, split.darkIsForeground,
  ));
  const [first] = trials;
  if (trials.some(result => result.length !== first.length)) return [];
  return first.map((reading, index) =>
    reading && trials.every(result => result[index]?.value === reading.value) ? reading : null
  );
}

function readPanel(levels, stride, panel, threshold, queue) {
  const { left, top, width, height } = panel;
  const mask = new Uint8Array(width * height);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      mask[y * width + x] = Number(levels[(top + y) * stride + left + x] <= threshold);
    }
  }
  const digits = new Uint8Array(mask.length);
  const rows = new Uint16Array(height);
  for (const part of regions(mask, width, height, 1, queue)) {
    if (part.count < 3 || !part.left || !part.top ||
        part.left + part.width === width || part.top + part.height === height) continue;
    for (let i = 0; i < part.count; i += 1) {
      digits[queue[i]] = 1;
      rows[Math.floor(queue[i] / width)] += 1;
    }
  }
  for (const fraction of [.018, .035]) {
    const lines = readRows(digits, rows, width, height, Math.round(height * fraction));
    if (lines.length !== 3 || lines.some(line => !line)) continue;
    return lines.map(line => ({
      value: line.value, left: line.left + left, right: line.right + left,
      top: line.top + top, bottom: line.bottom + top,
    }));
  }
  return null;
}

function readShadedDisplay(image) {
  const { width, height } = image;
  const { pixels } = luminance(image);
  const queue = new Uint32Array(pixels.length);
  const parts = new Uint32Array(pixels.length);
  let match;
  let votes = 0;
  for (let threshold = 48; threshold <= 192; threshold += 12) {
    const mask = pixels.map(p => Number(p > threshold));
    for (const panel of regions(mask, width, height, 1, queue)) {
      if (panel.width < width * .18 || panel.height < Math.max(60, height * .2) ||
          panel.count < panel.width * panel.height * .48) continue;
      const candidate = readPanel(pixels, width, panel, threshold, parts);
      if (!candidate) continue;
      if (match && candidate.some((line, i) => line.value !== match[i].value ||
          Math.abs(line.top - match[i].top) > panel.height * .05)) return [];
      match = candidate;
      votes += 1;
    }
  }
  return votes >= 2 ? match : [];
}

function readLayout(image) {
  const rows = readUniformDisplay(image);
  if (rows.length === 3 && rows.every(Boolean)) return rows;
  const shaded = readShadedDisplay(image);
  return shaded.length ? shaded : rows;
}

export function suggestReadings(image) {
  const monitor = findMonitor(image);
  if (monitor) return monitor.readings;
  return Object.fromEntries(readLayout(image).flatMap((reading, index) =>
    reading ? [[FIELDS[index], reading.value]] : []
  ));
}

const DISPLAY_REGIONS = [[0, 0, 100, 100], [10, 10, 90, 90], [18, 6, 82, 70], [18, 18, 82, 82], [18, 30, 82, 94]];

export function suggestCrop(drawing, width, height) {
  for (const [left, top, right, bottom] of DISPLAY_REGIONS) {
    const x = Math.floor(width * left / 100);
    const y = Math.floor(height * top / 100);
    const regionWidth = Math.floor(width * right / 100) - x;
    const regionHeight = Math.floor(height * bottom / 100) - y;
    const image = drawing.getImageData(x, y, regionWidth, regionHeight);
    const rows = regionWidth === width ? readLayout(image) : readUniformDisplay(image);
    if (rows.length !== 3 || rows.some(row => !row)) continue;
    const first = Math.min(...rows.map(row => row.left));
    const last = Math.max(...rows.map(row => row.right));
    const paddingX = (last - first) * .12;
    const paddingY = (rows[2].bottom - rows[0].top) * .045;
    return [
      Math.max(0, Math.floor(100 * (x + first - paddingX) / width)),
      Math.min(100, Math.ceil(100 * (x + last + paddingX) / width)),
      Math.max(0, Math.floor(100 * (y + rows[0].top - paddingY) / height)),
      Math.min(100, Math.ceil(100 * (y + rows[2].bottom + paddingY) / height)),
    ];
  }
  return null;
}
