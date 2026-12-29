import { findMonitor, rectify } from './reading-photo-panel.js';
import { cropRectangle, encodeCrop, openPhoto, paintCrop } from './reading-photo-image.js';
import { suggestCrop, suggestReadings } from './reading-photo-recognition.js';

const CONTEXT_FIELDS = ['authenticity_token', 'viewer_id', 'person_id', 'id', 'photo_binding', 'kind'];

function encodeDisplay(canvas, bitmap, box, points) {
  const drawing = paintCrop(canvas, bitmap, box, 2048);
  const quad = points.map(({ x, y }) => ({
    x: (x * bitmap.width - box.x) * canvas.width / box.width,
    y: (y * bitmap.height - box.y) * canvas.height / box.height,
  }));
  const side = quad.map((p, i) => {
    const next = quad[(i + 1) % 4];
    return Math.hypot(next.x - p.x, next.y - p.y);
  });
  const width = Math.round((side[0] + side[2]) / 2);
  const height = Math.round((side[1] + side[3]) / 2);
  const source = drawing.getImageData(0, 0, canvas.width, canvas.height);
  const display = rectify(source, quad, width, height);
  canvas.width = width;
  canvas.height = height;
  drawing.putImageData(new ImageData(display.data, width, height), 0, 0);
  return encodeCrop(document.createElement('canvas'), canvas, { x: 0, y: 0, width, height });
}

export function mountReadingPhoto(panel, loadPhoto = openPhoto) {
  const form = panel.closest('form');
  const fields = panel.closest('fieldset');
  const picker = panel.querySelector('[data-photo-file]');
  const camera = panel.querySelector('[data-photo-camera]');
  const take = panel.querySelector('[data-photo-take]');
  const controls = panel.querySelector('[data-photo-crop]');
  const review = panel.querySelector('[data-photo-review]');
  const canvas = panel.querySelector('[data-photo-preview]');
  const image = panel.querySelector('[data-photo-reviewed-image]');
  const unit = panel.querySelector('[data-photo-unit]');
  const edges = Array.from(controls.querySelectorAll('input[type="range"]'));
  const reviewButton = controls.querySelector('button');
  const adjustButton = review.querySelector('button');
  const removeButton = panel.querySelector('[data-photo-remove]');
  const status = panel.querySelector('[data-photo-status]');
  const confirmation = fields.querySelector('[data-photo-confirmation]');
  const confirm = confirmation.querySelector('input');
  const upload = panel.querySelector('[name="reading_photo"]');
  const readings = new Map(['systolic', 'diastolic', 'pulse'].map(name => [name, fields.querySelector(`[name="${name}"]`)]));
  const manual = new Set();
  const suggestions = new Map();
  let draftContext;
  let bitmap;
  let jpeg;
  let recognised;
  let queued;
  let decoding = false;
  let staleContext = false;

  function context() {
    return JSON.stringify([location.href, form.action, ...CONTEXT_FIELDS.map(name => form.elements.namedItem(name)?.value)]);
  }

  function current(candidate) {
    return panel.isConnected && candidate === draftContext && candidate.context === context() && !fields.disabled;
  }

  const announce = key => { status.textContent = key ? status.dataset[key] : ''; };

  function clearSuggestions() {
    for (const [input, value] of suggestions) {
      if (input.value === value) input.value = '';
    }
    suggestions.clear();
  }

  function clearReview() {
    clearSuggestions();
    recognised = null;
    jpeg = '';
    upload.value = '';
    image.removeAttribute('src');
    review.hidden = true;
    confirmation.hidden = true;
    confirm.disabled = true;
    confirm.checked = false;
  }

  function reset(keptPicker) {
    draftContext = null;
    queued = null;
    bitmap?.close();
    bitmap = null;
    clearReview();
    unit.value = 'unknown';
    if (keptPicker !== picker) picker.value = '';
    if (keptPicker !== camera) camera.value = '';
    controls.hidden = true;
    removeButton.hidden = true;
    canvas.width = 1;
    canvas.height = 1;
    announce(staleContext ? 'contextChanged' : undefined);
  }

  function invalidate() {
    staleContext = true;
    reset();
  }

  const crop = () => cropRectangle(bitmap.width, bitmap.height, edges.map(input => input.valueAsNumber));
  const fullPhoto = () => ({ x: 0, y: 0, width: bitmap.width, height: bitmap.height });

  function drawSelection() {
    for (const [start, end, size] of [[edges[0], edges[1], bitmap.width], [edges[2], edges[3], bitmap.height]]) {
      const minimum = Math.ceil(1200 / size);
      start.max = String(end.valueAsNumber - minimum);
      end.min = String(start.valueAsNumber + minimum);
    }
    const box = crop();
    reviewButton.disabled = !box;
    const drawing = paintCrop(canvas, bitmap, fullPhoto(), 640);
    if (!box) return;
    const x = box.x * canvas.width / bitmap.width;
    const y = box.y * canvas.height / bitmap.height;
    const width = box.width * canvas.width / bitmap.width;
    const height = box.height * canvas.height / bitmap.height;
    drawing.fillStyle = 'rgba(0, 0, 0, 0.60)';
    drawing.beginPath();
    drawing.rect(0, 0, canvas.width, canvas.height);
    drawing.rect(x, y, width, height);
    drawing.fill('evenodd');
    drawing.strokeStyle = '#000';
    drawing.lineWidth = 4;
    drawing.strokeRect(x, y, width, height);
    drawing.strokeStyle = '#fff';
    drawing.lineWidth = 2;
    drawing.strokeRect(x, y, width, height);
  }

  async function decodeQueued() {
    if (decoding) return;
    decoding = true;
    while (queued) {
      const { file, candidate } = queued;
      queued = null;
      try {
        const source = await loadPhoto(file, () => current(candidate));
        if (!current(candidate)) {
          source?.close();
          if (candidate === draftContext) invalidate();
          continue;
        }
        if (!source) throw new Error('Photo unavailable');
        bitmap = source;
        const drawing = paintCrop(canvas, bitmap, fullPhoto(), 640);
        candidate.monitor = findMonitor(drawing.getImageData(0, 0, canvas.width, canvas.height));
        let frame = candidate.monitor?.frame;
        if (!frame) {
          paintCrop(canvas, bitmap, fullPhoto(), 384);
          frame = suggestCrop(drawing, canvas.width, canvas.height);
        }
        const selection = frame ?? [0, 100, 0, 100];
        for (const [index, input] of edges.entries()) {
          input.min = '0';
          input.max = '100';
          input.value = String(selection[index]);
        }
        const moveFocus = [document.body, picker, camera, take].includes(document.activeElement);
        if (frame) showReview(moveFocus);
        else adjustCrop(moveFocus);
      } catch {
        if (!current(candidate)) continue;
        reset();
        announce('openError');
      }
    }
    decoding = false;
  }

  for (const input of readings.values()) {
    input.addEventListener('input', () => {
      confirm.checked = false;
      manual.add(input);
      suggestions.delete(input);
    });
  }

  function choosePhoto(event) {
    const file = event.target.files[0];
    if (!file || staleContext) return;
    reset(event.target);
    draftContext = { context: context() };
    queued = { file, candidate: draftContext };
    removeButton.hidden = false;
    announce('opening');
    void decodeQueued();
  }
  picker.addEventListener('change', choosePhoto);
  camera.addEventListener('change', choosePhoto);
  take.addEventListener('click', () => camera.click());
  take.hidden = !matchMedia('(any-pointer: coarse)').matches;
  controls.addEventListener('input', () => {
    if (draftContext && current(draftContext)) drawSelection();
  });
  function updateSuggestions() {
    clearSuggestions();
    confirm.checked = false;
    const pressureIsMmhg = unit.value === 'mmHg';
    for (const [name, input] of readings) {
      if (!pressureIsMmhg && name !== 'pulse') continue;
      if (!manual.has(input) && !input.value && recognised[name]) {
        input.value = recognised[name];
        suggestions.set(input, input.value);
      }
    }
    if (!pressureIsMmhg) announce('manualPressure');
    else announce(recognised.systolic && recognised.diastolic ? 'checkValues' : 'manualValues');
  }

  unit.addEventListener('change', () => {
    if (draftContext && current(draftContext) && !review.hidden) updateSuggestions();
  });

  function showReview(moveFocus) {
    if (!draftContext || !current(draftContext)) return invalidate();
    const box = crop();
    if (!box) return adjustCrop(moveFocus);
    const work = document.createElement('canvas');
    const monitor = draftContext.monitor;
    const automatic = monitor?.frame.every((edge, i) => edge === edges[i].valueAsNumber);
    try {
      if (automatic) {
        jpeg = encodeDisplay(work, bitmap, box, monitor.quad);
        recognised = monitor.readings;
      } else {
        jpeg = encodeCrop(work, bitmap, box);
        const drawing = paintCrop(work, bitmap, box, 512);
        recognised = suggestReadings(drawing.getImageData(0, 0, work.width, work.height));
      }
    } catch {
      adjustCrop(moveFocus);
      announce('cropError');
      return;
    }
    image.src = 'data:image/jpeg;base64,' + jpeg;
    controls.hidden = true;
    canvas.width = 1;
    canvas.height = 1;
    review.hidden = false;
    confirmation.hidden = false;
    confirm.disabled = false;
    updateSuggestions();
    if (moveFocus) unit.focus({ preventScroll: true });
  }
  image.addEventListener('load', () => {
    if (!review.hidden && document.activeElement === unit) {
      unit.scrollIntoView({ block: 'center' });
    }
  });

  function adjustCrop(moveFocus) {
    if (!draftContext || !current(draftContext)) return invalidate();
    clearReview();
    announce();
    controls.hidden = false;
    drawSelection();
    if (moveFocus) edges[0].focus();
    else status.textContent = `${controls.querySelector('p').textContent} ${reviewButton.textContent}`;
  }
  reviewButton.addEventListener('click', () => showReview(true));
  adjustButton.addEventListener('click', () => adjustCrop(true));
  removeButton.addEventListener('click', () => {
    reset();
    picker.focus();
  });
  form.querySelector('[data-measurement-type]')?.addEventListener('change', reset);
  form.addEventListener('reset', reset);
  form.addEventListener('submit', event => {
    if (staleContext || (draftContext && !current(draftContext))) {
      event.preventDefault();
      invalidate();
      status.focus();
      return;
    }
    if (!draftContext) return;
    if (!jpeg || !confirm.checked) {
      event.preventDefault();
      announce('finishReview');
      if (!reviewButton.disabled && !controls.hidden) reviewButton.focus();
      else removeButton.focus();
      return;
    }
    upload.value = jpeg;
  });
  const contextObserver = new MutationObserver(() => {
    if (draftContext && !current(draftContext)) invalidate();
  });
  contextObserver.observe(form, { attributeFilter: ['action'] });
  contextObserver.observe(fields, { attributeFilter: ['disabled'] });
  for (const name of CONTEXT_FIELDS) {
    const input = form.elements.namedItem(name);
    if (input) contextObserver.observe(input, { attributeFilter: ['value'] });
  }
  window.addEventListener('pagehide', reset);
  window.addEventListener('pageshow', event => { if (event.persisted) reset(); });
  window.addEventListener('popstate', reset);
  reset();
  panel.hidden = false;
}

if (typeof document !== 'undefined' && typeof createImageBitmap === 'function') {
  for (const panel of document.querySelectorAll('[data-reading-photo]')) mountReadingPhoto(panel);
}
