export const DIGITS = new Map([
  ['1111110', '0'], ['0110000', '1'], ['1101101', '2'], ['1111001', '3'],
  ['0110011', '4'], ['1011011', '5'], ['1011111', '6'], ['1110000', '7'],
  ['1111111', '8'], ['1111011', '9'], ['1110010', '7'],
]);

export function luminance({ data, width, height }) {
  const pixels = new Uint8Array(width * height);
  const histogram = new Uint32Array(256);
  let sum = 0;
  for (let pixel = 0; pixel < pixels.length; pixel += 1) {
    const offset = pixel * 4;
    const level = (data[offset] * 54 + data[offset + 1] * 183 + data[offset + 2] * 19) >> 8;
    pixels[pixel] = level;
    histogram[level] += 1;
    sum += level;
  }
  return { pixels, histogram, sum };
}

export function* regions(mask, width, height, foreground, queue) {
  for (let start = 0; start < mask.length; start += 1) {
    if (mask[start] !== foreground) continue;
    let left = width, right = 0, top = height, bottom = 0;
    let count = 0;
    function visit(i) {
      if (mask[i] !== foreground) return;
      queue[count++] = i;
      mask[i] = 2;
    }
    visit(start);
    for (let index = 0; index < count; index += 1) {
      const i = queue[index];
      const x = i % width;
      const y = Math.floor(i / width);
      left = Math.min(left, x);
      right = Math.max(right, x + 1);
      top = Math.min(top, y);
      bottom = Math.max(bottom, y + 1);
      if (x) visit(i - 1);
      if (x + 1 < width) visit(i + 1);
      visit(i - width);
      visit(i + width);
    }
    yield { left, top, width: right - left, height: bottom - top, count };
  }
}
