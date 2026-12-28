const MAX_SOURCE_BYTES = 20 * 1024 * 1024;
const MAX_SOURCE_EDGE = 8192;
const MAX_SOURCE_PIXELS = 24_000_000;
const MAX_SAVED_BYTES = 1024 * 1024;
const MAX_SAVED_EDGE = 2048;
const JPEG_PREFIX = 'data:image/jpeg;base64,';
const PNG_SIGNATURE = [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82];

function supportedDimensions(width, height) {
  return width >= 12 && height >= 12 && width <= MAX_SOURCE_EDGE && height <= MAX_SOURCE_EDGE &&
    width * height <= MAX_SOURCE_PIXELS;
}

function jpegDimensions(bytes, view) {
  let position = 2;
  while (position + 3 < bytes.length && bytes[position] === 255) {
    while (bytes[position] === 255) position += 1;
    const marker = bytes[position];
    position += 1;
    if (marker === 0xd9 || marker === 0xda || position + 2 > bytes.length) break;
    const length = view.getUint16(position);
    if (length < 2 || position + length > bytes.length) break;
    if ([0xc0, 0xc1, 0xc2].includes(marker) && length >= 11) {
      return { width: view.getUint16(position + 5), height: view.getUint16(position + 3), type: 'image/jpeg' };
    }
    position += length;
  }
  return null;
}

export function photoDimensions(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let dimensions;
  if (bytes[0] === 255 && bytes[1] === 216) {
    dimensions = jpegDimensions(bytes, view);
  } else if (bytes.length >= 24 && PNG_SIGNATURE.every((byte, index) => bytes[index] === byte)) {
    dimensions = { width: view.getUint32(16), height: view.getUint32(20), type: 'image/png' };
  }
  return dimensions && supportedDimensions(dimensions.width, dimensions.height) ? dimensions : null;
}

export async function openPhoto(file, current) {
  if (!file.size || file.size > MAX_SOURCE_BYTES) throw new Error('Photo size');
  const bytes = new Uint8Array(await file.slice(0, 1024 * 1024).arrayBuffer());
  if (!current()) return null;
  const dimensions = photoDimensions(bytes);
  if (!dimensions) throw new Error('Photo dimensions or format');
  const bitmap = await createImageBitmap(file.slice(0, file.size, dimensions.type), { imageOrientation: 'from-image' });
  if (!matchesSourceDimensions(bitmap, dimensions) || !current()) {
    bitmap.close();
    if (!current()) return null;
    throw new Error('Decoded dimensions');
  }
  return bitmap;
}

function matchesSourceDimensions(bitmap, source) {
  return (bitmap.width === source.width && bitmap.height === source.height) ||
    (bitmap.width === source.height && bitmap.height === source.width);
}

export function cropRectangle(width, height, [left, right, top, bottom]) {
  const x = Math.floor(width * left / 100);
  const y = Math.floor(height * top / 100);
  const cropWidth = Math.floor(width * right / 100) - x;
  const cropHeight = Math.floor(height * bottom / 100) - y;
  return cropWidth >= 12 && cropHeight >= 12 ? { x, y, width: cropWidth, height: cropHeight } : null;
}

export function paintCrop(canvas, source, crop, maxEdge) {
  const scale = Math.min(1, maxEdge / Math.max(crop.width, crop.height));
  canvas.width = Math.max(1, Math.round(crop.width * scale));
  canvas.height = Math.max(1, Math.round(crop.height * scale));
  const drawing = canvas.getContext('2d', { alpha: false });
  drawing.fillStyle = '#fff';
  drawing.fillRect(0, 0, canvas.width, canvas.height);
  drawing.drawImage(source, crop.x, crop.y, crop.width, crop.height, 0, 0, canvas.width, canvas.height);
  return drawing;
}

export function encodeCrop(canvas, source, crop) {
  for (const maxEdge of [MAX_SAVED_EDGE, 1536, 1024, 768]) {
    paintCrop(canvas, source, crop, maxEdge);
    for (const quality of [0.85, 0.65]) {
      const data = canvas.toDataURL('image/jpeg', quality);
      if (!data.startsWith(JPEG_PREFIX)) continue;
      const jpeg = data.slice(JPEG_PREFIX.length);
      const padding = jpeg.endsWith('==') ? 2 : Number(jpeg.endsWith('='));
      if (jpeg.length * 3 / 4 - padding <= MAX_SAVED_BYTES) return jpeg;
    }
  }
  throw new Error('Crop could not be saved as JPEG');
}
