export function uploadProgress({ lengthComputable, loaded, total }) {
  if (!lengthComputable || !total) return 'Uploading ZIP…';
  if (loaded >= total) return 'Verifying archive…';
  return `Uploading ZIP · ${Math.floor(100 * loaded / total)}%`;
}

export function mountImporter(main) {
  const page = main.querySelector('[data-dmd]');
  if (!page) return;
  const controller = new AbortController();
  const { signal } = controller;
  const job = page.querySelector('[data-dmd-job]');
  const notice = page.querySelector('[data-dmd-notice]');
  const error = page.querySelector('[data-dmd-error]');
  const active = () => job.querySelector('[data-dmd-active]');
  const endpoint = '/administration/nhs-dmd';
  let timer;
  let uploading = false;

  function formatCounts(root) {
    for (const count of root.querySelectorAll('[data-count]')) {
      if (/^\d+$/.test(count.textContent)) count.textContent = Number(count.textContent).toLocaleString('en-GB');
    }
  }

  function showError(message) {
    error.textContent = message;
    error.hidden = !message;
  }

  function updateHistory(next, previousId) {
    const history = page.querySelector('.dmd-history');
    const incoming = next.querySelector('.dmd-history');
    for (const old of history.querySelectorAll('details')) {
      const match = incoming.querySelector('#' + old.id);
      if (match) match.open = old.open;
    }
    const result = previousId ? incoming.querySelector('#import-' + previousId) : incoming.querySelector('details');
    if (result && !history.querySelector('#' + result.id)) result.open = true;
    const focused = history.contains(document.activeElement) && document.activeElement.closest('details')?.id;
    history.replaceWith(incoming);
    if (focused) incoming.querySelector('#' + focused + ' summary')?.focus({ preventScroll: true });
    page.querySelector('[data-dmd-success]').replaceWith(next.querySelector('[data-dmd-success]'));
    return result;
  }

  function update(next) {
    const running = next.querySelector('[data-dmd-active]');
    const previousId = active()?.dataset.dmdActive;
    formatCounts(next);
    if (running) {
      if (previousId !== running.dataset.dmdActive) updateHistory(next, previousId);
      job.replaceChildren(running);
      const stage = running.querySelector('h2').textContent;
      notice.classList.add('sr-only');
      if (notice.textContent !== stage) notice.textContent = stage;
      timer = setTimeout(refresh, 2500);
      return;
    }
    const result = updateHistory(next, previousId);
    job.replaceChildren(next.querySelector('form'));
    prepareForm();
    notice.classList.remove('sr-only');
    notice.textContent = !result || !error.hidden ? '' : result.querySelector('.dmd-ok') ? 'Import complete.' : 'Import failed. See the final log below.';
    if (document.activeElement === job) result?.querySelector('summary').focus({ preventScroll: true });
  }

  async function read(url) {
    const response = await fetch(url, { cache: 'no-store', signal: AbortSignal.any([signal, AbortSignal.timeout(15000)]) });
    signal.throwIfAborted();
    if ([401, 403].includes(response.status) || response.redirected) {
      location.replace(endpoint);
      return null;
    }
    if (!response.ok) throw Error();
    return new DOMParser().parseFromString(await response.text(), 'text/html');
  }

  async function refresh() {
    try {
      const fragment = await read(endpoint + '/progress');
      if (!fragment || signal.aborted) return;
      if (fragment.querySelector('[data-dmd-active]')?.dataset.dmdActive === active()?.dataset.dmdActive) {
        update(fragment);
      } else {
        const doc = await read(endpoint);
        if (doc && !signal.aborted) update(doc.querySelector('[data-dmd]'));
      }
    } catch {
      if (signal.aborted) return;
      notice.classList.remove('sr-only');
      notice.textContent = 'Progress temporarily unavailable. Retrying…';
      timer = setTimeout(refresh, 5000);
    }
  }

  function prepareForm() {
    const form = job.querySelector('form');
    const input = form.elements.archive;
    const label = form.querySelector('[data-dmd-selection]');
    const original = label.cloneNode(true);
    const actions = form.querySelector('.dmd-actions');
    const progress = form.querySelector('progress');
    const reset = form.querySelector('[type=reset]');
    actions.hidden = !input.files.length;
    reset.hidden = false;
    function select(file) {
      input.setCustomValidity('');
      showError('');
      notice.textContent = '';
      actions.hidden = !file;
      if (!file) {
        label.replaceChildren(...original.cloneNode(true).childNodes);
        return;
      }
      label.textContent = `${file.name} · ${(file.size / 1048576).toLocaleString('en-GB', { maximumFractionDigits: 2 })} MB`;
      if (!/\.zip$/i.test(file.name) || file.size > 500 * 1048576 || !file.size) {
        input.setCustomValidity('Choose a non-empty ZIP file up to 500 MB.');
        showError(input.validationMessage);
      }
    }
    input.onchange = () => select(input.files[0]);
    form.onreset = () => { select(null); input.focus(); };
    form.onsubmit = event => {
      event.preventDefault();
      if (uploading) return;
      const body = new FormData(form);
      uploading = true;
      if (form.contains(document.activeElement)) job.focus({ preventScroll: true });
      input.disabled = actions.hidden = true;
      progress.hidden = false;
      progress.removeAttribute('value');
      showError('');
      notice.textContent = 'Uploading ZIP… Keep this page open.';
      const xhr = new XMLHttpRequest();
      xhr.open('POST', endpoint);
      xhr.responseType = 'document';
      xhr.upload.onprogress = event => {
        if (signal.aborted) return;
        notice.textContent = uploadProgress(event) + ' Keep this page open.';
        if (event.lengthComputable && event.loaded < event.total) progress.value = 100 * event.loaded / event.total;
        else progress.removeAttribute('value');
      };
      xhr.onloadend = () => {
        if (signal.aborted) return;
        uploading = false;
        progress.hidden = true;
        input.disabled = actions.hidden = false;
        const next = xhr.response?.querySelector('[data-dmd]');
        if (next) {
          showError(xhr.status === 409
            ? 'Your upload was not accepted because another release was being imported.'
            : next.querySelector('[data-dmd-error]').textContent);
        }
        if (next && (xhr.status === 200 || next.querySelector('[data-dmd-active]'))) {
          update(next);
        } else {
          notice.textContent = '';
          if (next) {
            formatCounts(next);
            updateHistory(next);
          }
          if (error.hidden) showError('Upload could not be confirmed. Reload to check the import history before retrying.');
          if (document.activeElement === job) input.focus({ preventScroll: true });
        }
      };
      xhr.send(body);
    };
  }

  formatCounts(page);
  if (active()) timer = setTimeout(refresh, 2500);
  else prepareForm();
  return () => {
    controller.abort();
    clearTimeout(timer);
  };
}
