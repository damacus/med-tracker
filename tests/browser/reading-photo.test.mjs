import assert from 'node:assert/strict';
import test from 'node:test';
import { findMonitor } from '../../assets/static/js/reading-photo-panel.js';
import { cropRectangle, openPhoto, photoDimensions } from '../../assets/static/js/reading-photo-image.js';
import { suggestCrop, suggestReadings } from '../../assets/static/js/reading-photo-recognition.js';

const strokesByDigit = ['abcdef', 'bc', 'abged', 'abgcd', 'fgbc', 'afgcd', 'afgecd', 'abc', 'abcdefg', 'abfgcd'];
const jpegHeader = Uint8Array.of(255, 216, 255, 224, 0, 4, 1, 2, 255, 192, 0, 11, 8, 2, 0, 4, 0, 1, 1, 17, 0);
const strokes = {
  a: [4, 0, 12, 3],
  b: [16, 4, 4, 10],
  c: [16, 18, 4, 10],
  d: [4, 29, 12, 3],
  e: [0, 18, 4, 10],
  f: [0, 4, 4, 10],
  g: [4, 14, 12, 4],
};

function display(rows, foreground = 30, background = 196, padding = 0) {
  const width = 90 + 2 * padding;
  const height = 140 + 2 * padding;
  const data = new Uint8ClampedArray(width * height * 4).fill(background);
  for (let i = 3; i < data.length; i += 4) data[i] = 255;
  for (const [row, digits] of rows.entries()) {
    for (const [column, digit] of Array.from(digits).entries()) {
      for (const stroke of strokesByDigit[Number(digit)] ?? 'ag') {
        const [left, top, w, h] = strokes[stroke];
        for (let y = 0; y < h; y += 1) {
          for (let x = 0; x < w; x += 1) {
            const scanLine = 8 + row * 46 + top + y + padding;
            const position = 6 + column * 27 + left + x + padding;
            const offset = (scanLine * width + position) * 4;
            data.fill(foreground, offset, offset + 3);
          }
        }
      }
    }
  }
  return { width, height, data };
}

test('suggests stacked seven-segment readings with a narrow leading digit', () => {
  assert.deepEqual(suggestReadings(display(['128', '76', '61'])), { systolic: '128', diastolic: '76', pulse: '61' });
});

function tiltedMonitor(rows, angle) {
  const width = 480, height = 520;
  const data = new Uint8ClampedArray(width * height * 4).fill(22);
  const digits = rows.map(row => display([row]));
  const cos = Math.cos(angle), sin = Math.sin(angle);
  for (let j = 0; j < height; j += 1) {
    for (let i = 0; i < width; i += 1) {
      const y = (j - 260) * cos - (i - 240) * sin + 150;
      const x = ((i - 240) * cos + (j - 260) * sin) / (.95 + y / 3000) + 120;
      if (x < 0 || y < 0 || x >= 240 || y >= 300) continue;
      const row = y < 130 ? 0 : y < 225 ? 1 : 2;
      const scale = row === 2 ? 1.65 : 2.5;
      const dx = Math.floor((x - (row === 2 ? 89 : 12)) / scale) + 6 + (rows[row].length - 3) * 27;
      const dy = Math.floor((y - [42, 136, 235][row]) / scale) + 8;
      const dark = dx >= 0 && dx < 90 && dy >= 0 && digits[row].data[4 * (dy * 90 + dx)] === 30;
      const level = (dark ? 58 : 187) * (x < 114 && y > 95 ? .6 : 1) + y * .08;
      const index = 4 * (j * width + i);
      data.set([level + 12, level, level - 12, 255], index);
    }
  }
  return { width, height, data };
}

test('reads a tilted monitor in perspective with a shadow and smaller pulse', () => {
  for (const angle of [-.42, .57]) {
    const image = tiltedMonitor(['129', '82', '65'], angle);
    assert.deepEqual(suggestReadings(image), { systolic: '129', diastolic: '82', pulse: '65' });
  }
});

test('frames the whole tilted display and distinguishes missing digits from unreadable segments', () => {
  for (const [systolic, diastolic, pulse] of [['98', '65', '56'], ['140', '90', '105']]) {
    const monitor = findMonitor(tiltedMonitor([systolic, diastolic, pulse], .57));
    assert.deepEqual(monitor.readings, { systolic, diastolic, pulse });
    const [left, right, top, bottom] = monitor.frame;
    assert(left > 0 && right < 100 && top > 0 && bottom < 100);
    for (const { x, y } of monitor.quad) {
      assert(x * 100 >= left && x * 100 <= right && y * 100 >= top && y * 100 <= bottom);
    }
  }
  assert.equal(findMonitor(tiltedMonitor(['128', '7?', '61'], -.42)), null);
});

test('supports bright segments and leaves unclear values for manual entry', () => {
  assert.deepEqual(suggestReadings(display(['135', '8?', '62'], 242, 40)), { systolic: '135', pulse: '62' });
  assert.deepEqual(suggestReadings(display(['128', '76', '61'], 196, 202)), {});
});

test('leaves two visible rows for manual entry when their positions are ambiguous', () => {
  assert.deepEqual(suggestReadings(display(['83', '67'])), {});
});

test('rejects excess dimensions before decoding and accepts only supported headers', () => {
  assert.deepEqual(photoDimensions(jpegHeader), { width: 1024, height: 512, type: 'image/jpeg' });
  assert.equal(photoDimensions(jpegHeader.slice(0, 14)), null);
  const png = Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 8, 0, 0, 0, 5, 0);
  assert.deepEqual(photoDimensions(png), { width: 2048, height: 1280, type: 'image/png' });
  png[17] = 2;
  assert.equal(photoDimensions(png), null);
  png[17] = 0;
  png[20] = 1;
  assert.equal(photoDimensions(png), null);
  assert.equal(photoDimensions(Uint8Array.of(71, 73, 70, 56)), null);
});

test('crop edges adjust the true source rectangle and reject crossing', () => {
  assert.deepEqual(cropRectangle(1000, 800, [13, 85, 21, 96]), { x: 130, y: 168, width: 720, height: 600 });
  assert.equal(cropRectangle(1000, 800, [88, 85, 21, 96]), null);
  assert.equal(cropRectangle(200, 100, [0, 100, 15, 16]), null);
});

test('reads a shaded LCD with close rows, a smaller pulse and barred sevens inside a dark bezel', () => {
  const width = 240;
  const height = 290;
  const data = new Uint8ClampedArray(width * height * 4).fill(15);
  const rows = ['127', '77', '63'].map(value => display([value]));
  for (let y = 0; y < 120; y += 1) {
    for (let x = 0; x < 94; x += 1) {
      const row = y < 45 ? 0 : y < 82 ? 1 : 2;
      const scale = row === 2 ? .75 : 1;
      const dx = Math.floor((x - [0, 27, 40][row]) / scale);
      const dy = Math.floor((y - [10, 47, 84][row]) / scale);
      const stroke = dx >= 0 && dx < 90 && dy >= 0 && rows[row].data[((dy + 8) * 90 + dx) * 4] === 30;
      const bar = row === 1 && dx >= 6 && (dx - 6) % 27 < 4 && dx < 40 && dy >= 4 && dy < 14;
      const index = ((y + 70) * width + x + 80) * 4;
      data.fill(stroke || bar ? 40 : 125 + y * .5 - x * .48, index, index + 3);
    }
  }
  assert.deepEqual(suggestReadings({data, width, height}), { systolic: '127', diastolic: '77', pulse: '63' });
});

test('proposes a frame only when all three rows are recognisable', () => {
  function frame(image) {
    const drawing = {
      getImageData(x, y, width, height) {
        const data = new Uint8ClampedArray(width * height * 4);
        for (let row = 0; row < height; row += 1) {
          const start = ((y + row) * image.width + x) * 4;
          data.set(image.data.subarray(start, start + width * 4), row * width * 4);
        }
        return { data, width, height };
      },
    };
    return suggestCrop(drawing, image.width, image.height);
  }
  const [left, right, top, bottom] = frame(display(['128', '76', '61'], 30, 196, 30));
  assert(left > 0 && right < 100 && top > 0 && bottom < 100);
  assert.equal(frame(display(['128', '7?', '61'], 30, 196, 30)), null);
});

test('releases a stale bitmap and skips further decoding after context changes', async () => {
  let isCurrent = true;
  let decoded = 0;
  let closed = 0;
  globalThis.createImageBitmap = async () => {
    decoded += 1;
    isCurrent = false;
    return { width: 1024, height: 512, close() { closed += 1; } };
  };
  try {
    const file = new File([jpegHeader], 'monitor.jpeg', { type: 'image/jpeg' });
    const current = () => isCurrent;
    assert.equal(await openPhoto(file, current), null);
    assert.equal(await openPhoto(file, current), null);
    assert.equal(decoded, 1);
    assert.equal(closed, 1);
  } finally {
    delete globalThis.createImageBitmap;
  }
});
