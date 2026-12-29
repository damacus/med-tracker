(() => {
  let root = document.querySelector('[data-health-overview]');
  if (!root) return;
  history.replaceState({ ...history.state, healthPerson: root.dataset.healthOverview }, '');
  let renderedUrl = new URL(location.href);
  let pending;
  let weightRevision = 0;

  function bindLayout() {
    const grid = root.querySelector('[data-health-tiles]');
    const dialog = root.querySelector('[data-layout-editor]');
    if (!dialog.showModal) return;
    const edit = root.querySelector('[data-edit-layout]');
    const list = dialog.querySelector('ol');
    const template = dialog.querySelector('template');
    const save = dialog.querySelector('[data-save]');
    const tiles = new Map([...grid.children].map(tile => [tile.dataset.tile, tile]));
    const defaults = [...tiles.keys()].filter(key => key === 'referrals' || !tiles.get(key).hidden);
    const defaultWide = [...tiles.keys()].filter(key => tiles.get(key).hasAttribute('data-wide'));
    const personal = ['weight', 'care', 'referrals'].filter(key => tiles.has(key));
    const enabled = key => root.hasAttribute('data-' + key + '-selected');
    function savePersonal(keys) {
      const { tileCookie, tilePath } = root.dataset;
      const flags = ['weight', 'care'].filter(key => keys.includes(key));
      if (tiles.has('referrals') && !keys.includes('referrals')) flags.push('no-referrals');
      const value = flags.join('.');
      document.cookie = tileCookie + '=' + value + '; Path=' + tilePath + '; SameSite=Strict; Max-Age=' + (value ? 31536000 : 0) + (location.protocol === 'https:' ? '; Secure' : '');
      const saved = document.cookie.split(';').map(part => part.trim()).find(part => part.startsWith(tileCookie + '='));
      return (saved || '') === (value ? tileCookie + '=' + value : '');
    }

    let wide = defaultWide;
    const storageKey = 'medtracker:health:v1:' + root.dataset.layoutScope;
    let selected = [...defaults];
    try {
      const stored = JSON.parse(localStorage.getItem(storageKey));
      const order = Array.isArray(stored) ? stored : stored?.order;
      if (Array.isArray(order)) {
        const allowed = [...new Set(order.filter(key => tiles.has(key)))];
        if (allowed.length) {
          selected = allowed;
          if (!stored.personal && tiles.has('care')) {
            const migrated = allowed.filter(key => key !== 'weight' || enabled(key));
            if (migrated.length && (migrated.includes('care') !== enabled('care') ||
                migrated.includes('referrals') !== enabled('referrals')) && savePersonal(migrated)) {
              localStorage.setItem(storageKey, JSON.stringify({ order: migrated, wide: stored.wide, personal: true }));
              location.reload();
              return;
            }
          }
        }
        if (Array.isArray(stored.wide)) wide = stored.wide.filter(key => tiles.has(key));
      }
    } catch {}
    selected = selected.filter(key => !personal.includes(key) || enabled(key));
    for (const key of personal) {
      if (enabled(key) && !selected.includes(key) && (key !== 'referrals' || !selected.length)) selected.push(key);
    }
    if (!selected.length) selected = defaults;

    function apply() {
      for (const [key, tile] of tiles) {
        tile.hidden = !selected.includes(key);
        const full = wide.includes(key);
        tile.toggleAttribute('data-wide', full);
        tile.classList.toggle('col-span-full', full);
        for (const detail of tile.querySelectorAll('[data-detail]')) detail.hidden = !full;
        for (const compact of tile.querySelectorAll('[data-compact]')) compact.hidden = full;
      }
      let remaining = wide.includes('measurements') ? 5 : 2;
      for (const row of grid.querySelectorAll('[data-summary-kind]')) {
        row.hidden = selected.includes(row.dataset.summaryKind) || remaining === 0;
        if (!row.hidden) remaining--;
      }
      for (const key of selected) grid.append(tiles.get(key));
      window.showWeightWidget(root.querySelector('[data-tile="weight"][data-wide]:not([hidden]) [data-weight-widget]'));
    }

    function update() {
      const active = [...list.children].filter(row => row.querySelector('input').checked);
      save.disabled = !active.length;
      for (const row of list.children) {
        row.draggable = active.includes(row);
        for (const control of row.querySelectorAll('select, button')) control.hidden = !row.draggable;
        row.querySelector('[data-up]').disabled = row === active[0];
        row.querySelector('[data-down]').disabled = row === active.at(-1);
      }
    }

    function populate(keys, widths) {
      list.replaceChildren();
      for (const key of new Set([...keys, ...tiles.keys()])) {
        const row = template.content.firstElementChild.cloneNode(true);
        row.dataset.key = key;
        const name = tiles.get(key).querySelector('h2').textContent.trim();
        row.querySelector('span').textContent = name;
        row.querySelector('input').checked = keys.includes(key);
        row.querySelector('select').value = widths.includes(key) ? '2' : '1';
        if (key === 'weight') {
          const size = row.querySelector('select');
          size.options[0].text += ' · ' + list.dataset.latest;
          size.options[1].text += ' · ' + list.dataset.trend;
        }
        row.querySelector('select').setAttribute('aria-label', name);
        for (const button of row.querySelectorAll('button')) {
          button.setAttribute('aria-label', button.title + ' · ' + name);
        }
        list.append(row);
      }
      update();
    }

    function move(row, before) {
      list.insertBefore(row, before);
      update();
      row.querySelector('input').focus();
    }

    list.onchange = event => {
      if (event.target.matches('input')) {
        const row = event.target.closest('li');
        const inactive = [...list.children].find(item => item !== row && !item.querySelector('input').checked);
        list.insertBefore(row, inactive || null);
        event.target.focus();
      }
      update();
    };
    list.onclick = event => {
      const button = event.target.closest('button');
      if (!button) return;
      const row = button.closest('li');
      move(row, button.hasAttribute('data-up') ? row.previousElementSibling : row.nextElementSibling.nextElementSibling);
    };
    let dragging;
    list.ondragstart = event => {
      dragging = event.target.closest('li');
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', dragging.dataset.key);
    };
    list.ondragover = event => { if (dragging) event.preventDefault(); };
    list.ondrop = event => {
      const target = event.target.closest('li');
      if (!dragging || !target?.draggable) return;
      event.preventDefault();
      move(dragging, dragging.compareDocumentPosition(target) & Node.DOCUMENT_POSITION_FOLLOWING
        ? target.nextElementSibling : target);
    };
    list.ondragend = () => { dragging = null; };
    dialog.querySelector('[data-reset]').onclick = () => populate(defaults, defaultWide);
    save.onclick = () => {
      const rows = [...list.children].filter(row => row.querySelector('input').checked);
      const previous = { selected, wide };
      selected = rows.map(row => row.dataset.key);
      wide = rows.filter(row => row.querySelector('select').value === '2').map(row => row.dataset.key);

      const warning = grid.parentElement.querySelector('[data-layout-warning]');
      const changed = personal.some(key => selected.includes(key) !== enabled(key));
      if (!changed) apply();
      try {
        const previousLayout = localStorage.getItem(storageKey);
        localStorage.setItem(storageKey, JSON.stringify({ order: selected, wide, personal: true }));
        if (changed) {
          if (!savePersonal(selected)) {
            if (previousLayout === null) localStorage.removeItem(storageKey);
            else localStorage.setItem(storageKey, previousLayout);
            selected = previous.selected;
            wide = previous.wide;
            warning.hidden = false;
          } else {
            location.reload();
          }
          dialog.close();
          return;
        }
        warning.hidden = true;
      } catch {
        if (changed) {
          selected = previous.selected;
          wide = previous.wide;
        }
        warning.hidden = false;
      }
      dialog.close();
    };
    edit.onclick = () => {
      populate(selected, wide);
      dialog.showModal();
    };
    apply();
    edit.hidden = false;
  }

  function bind() {
    bindLayout();
    if (document.hidden) conceal();
    const selector = root.querySelector('[data-dashboard-selector]');
    personSelectionHandlers.set(selector, option => {
      if (option.dataset.personId !== root.dataset.healthOverview || pending) {
        void select(option.href, option.dataset.personId, true);
      }
      return true;
    });
  }

  async function select(url, id, push) {
    window.showWeightWidget(null);
    document.dispatchEvent(new Event('health-person-changing'));
    pending?.abort();
    const request = new AbortController();
    const revision = weightRevision;
    pending = request;
    const feedback = root.querySelector('[data-dashboard-switch-feedback]');
    const status = feedback.querySelector('[role=status]');
    const retry = feedback.querySelector('button');
    retry.hidden = true;
    status.textContent = feedback.dataset.switching;
    root.setAttribute('aria-busy', 'true');
    root.querySelector('[data-edit-layout]').disabled = true;
    for (const child of root.children) child.inert = !child.contains(feedback);
    try {
      const response = await fetch(url, {
        cache: 'no-store',
        mode: 'same-origin',
        redirect: 'manual',
        headers: { 'X-MedTracker-Health-Overview': 'section' },
        signal: request.signal,
      });
      const page = new DOMParser().parseFromString(await response.text(), 'text/html');
      if (pending !== request) return;
      if (revision !== weightRevision) return select(url, id, push);
      const next = page.querySelector('[data-health-overview]');
      const [viewer, household] = root.dataset.layoutScope.split(':');
      if (!response.ok || response.redirected || !id || next?.dataset.healthOverview !== id ||
          next.dataset.layoutScope !== `${viewer}:${household}:${id}`) {
        location.replace(url);
        return;
      }
      if (push && location.href !== url) history.pushState({ healthPerson: id }, '', url);
      renderedUrl = new URL(location.href);
      root.replaceWith(next);
      root = next;
      bind();
      const name = root.querySelector('[data-dashboard-selected-identity] strong').textContent;
      root.querySelector('[role=status]').textContent = feedback.dataset.shown.replace('%{name}', () => name);
      root.querySelector('[data-dashboard-selector] summary').focus({ preventScroll: true });
    } catch {
      if (pending !== request) return;
      if (!push) {
        location.reload();
        return;
      }
      status.textContent = feedback.dataset.failed;
      retry.hidden = false;
      retry.onclick = () => select(url, id, push);
      bindLayout();
      for (const child of root.children) child.inert = false;
      root.removeAttribute('aria-busy');
      root.querySelector('[data-edit-layout]').disabled = false;
    } finally {
      if (pending === request) pending = null;
    }
  }

  function conceal() {
    window.showWeightWidget(null);
    const grid = root.querySelector('[data-health-tiles]');
    grid.hidden = true;
    pending?.abort();
    pending = null;
  }

  function refreshVisibleTiles() {
    if (document.hidden || !root.querySelector('[data-health-tiles]').hidden) return;
    const dialog = document.querySelector('main dialog[open]');
    if (dialog) {
      dialog.addEventListener('close', refreshVisibleTiles, { once: true });
      return;
    }
    void select(location.href, root.dataset.healthOverview, false);
  }

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) conceal();
    else refreshVisibleTiles();
  });
  const changeKey = 'medtracker:weight-trend-changed';
  const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel(changeKey) : null;
  let previousChange;
  function invalidateWeight(change) {
    if (!change || change === previousChange) return;
    previousChange = change;
    weightRevision++;
    window.showWeightWidget(null);
    for (const element of root.querySelectorAll('[data-tile=weight] [data-compact], [data-summary-kind=weight]')) {
      element.replaceChildren();
    }
    if (pending) return;
    conceal();
    refreshVisibleTiles();
  }
  channel?.addEventListener('message', event => invalidateWeight(event.data));
  window.addEventListener('storage', event => {
    if (event.key === changeKey) invalidateWeight(event.newValue);
  });
  bind();
  document.addEventListener('health-overview-saved', () => {
    root = document.querySelector('[data-health-overview]');
    bind();
  });
  window.addEventListener('popstate', event => {
    const id = event.state?.healthPerson;
    // Fragment jumps can create entries with no history state.
    const current = new URL(location.href);
    if (!pending && (!id || id === root.dataset.healthOverview) &&
        current.pathname === renderedUrl.pathname && current.search === renderedUrl.search &&
        current.hash !== renderedUrl.hash) {
      renderedUrl = current;
      if (!id) history.replaceState({ ...event.state, healthPerson: root.dataset.healthOverview }, '');
      return;
    }
    if (!id) {
      conceal();
      location.reload();
      return;
    }
    void select(location.href, id, false);
  });
  window.addEventListener('pagehide', () => {
    conceal();
    root.querySelector('[data-health-tiles]').replaceChildren();
  });
  window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
})();
