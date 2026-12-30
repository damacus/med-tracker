import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import test from 'node:test';
import { FlowEvent, flowHarness, settle } from './profile-flow-harness.mjs';

test('notification registration sends only the endpoint and keys accepted by the server', async () => {
  const controls = {};
  const section = {
    dataset: { accountId: '1', endpoint: '/profile/households/test/push', enabled: 'Enabled' },
    closest: () => null,
    querySelector: selector => controls[selector] ??= { addEventListener(_, listener) { this.click = listener; } },
  };
  const endpoint = 'https://fcm.googleapis.com/fcm/send/example';
  const keys = { auth: 'auth', p256dh: 'key' };
  const pushManager = {
    getSubscription: async () => null,
    subscribe: async () => ({ toJSON: () => ({ endpoint, expirationTime: null, keys }) }),
  };
  let registration;
  runInNewContext(readFileSync('assets/static/js/profile-push.js', 'utf8'), {
    document: { querySelector: () => section }, window: { PushManager: {}, Notification: {} },
    Notification: { permission: 'granted', requestPermission: async () => 'granted' },
    navigator: { serviceWorker: { register: async () => {}, ready: { pushManager }, getRegistration: async () => ({ pushManager }) } },
    atob, fetch: async (_, options) => {
      if (options.body) registration = JSON.parse(options.body).subscription;
      return Response.json({ configured: true, account_id: '1', public_key: 'AQ' });
    },
  });
  await settle();
  await controls['[data-push-enable]'].click();
  assert.deepEqual(registration, { endpoint, keys });
  assert.equal(controls['[data-push-status]'].textContent, 'Enabled');
});

test('avatar validation distinguishes format, decode, resize and output size failures', async () => {
  const source = readFileSync('assets/static/js/profile.js', 'utf8');
  const prepare = runInNewContext(source + '\nprepareAvatarUpload', {
    createImageBitmap: async file => {
      if (!file.width) throw Error('bad image');
      return { width: file.width, height: 10, close() {} };
    },
    document: {
      querySelector: () => null, getElementById: () => null, querySelectorAll: () => [], addEventListener() {},
      createElement: () => ({ getContext: () => ({ drawImage() {} }), toBlob(done) { done(this.width === 100 ? { size: 6000000 } : null); } }),
    },
  });
  const labels = { unsupported: 'format', unreadable: 'decode', resize: 'resize', tooLarge: 'size' };
  for (const [file, expected] of [
    [{ type: 'image/heic' }, 'format'],
    [{ type: 'image/png' }, 'decode'],
    [{ type: 'image/jpeg', width: 4608 }, 'resize'],
    [{ type: 'image/webp', width: 100, size: 6000000 }, 'size'],
  ]) assert.equal(await prepare({ get: () => file }, labels), expected);
});

function profileSaveHarness(slug) {
  const refreshes = [];
  const shortcuts = [];
  const listeners = new Map();
  const regions = new Map();
  const notifications = { id: 'profile-notification-summary', value: 'initial', replaceWith(next) { this.value = next.value; } };
  regions.set(notifications.id, notifications);
  const pending = new Map();
  const displayedAvatars = [];
  const avatarStatus = { textContent: '', classList: { toggle() {} } };
  const avatarInlineStatus = { textContent: '' };
  const profileStatus = { textContent: '', dataset: { savedLabel: 'Profile saved', avatarUncertain: 'Check your current avatar.' } };
  const focusHistory = [];
  const personalCard = { replaceWith() { regions.delete('profile-identity-form'); } };
  const personalDetails = { replaceWith(details) { this.value = details.value; } };
  let errorNotice;
  let reloads = 0;
  const avatar = { replaceChildren(...nodes) { displayedAvatars.push(...nodes); } };
  const origin = 'https://medtracker.example.test';
  const document = {
    body: { dataset: slug ? { navigationHousehold: slug } : {} },
    documentElement: { lang: 'en' },
    addEventListener(name, listener) { listeners.set(name, [...(listeners.get(name) || []), listener]); },
    querySelector(selector) {
      if (selector === '[data-avatar-save-status]') return avatarStatus;
      if (selector === '[data-profile-status]') return profileStatus;
      if (selector === '[data-testid="profile-personal-info-card"]') return personalCard;
      if (selector === '[data-testid="profile-personal-info-card"] dl') return personalDetails;
      return selector === '[data-avatar-profile-session]' ? { dataset: { avatarProfileSession: 'first-session' } } : null;
    },
    querySelectorAll(selector) { return selector.includes('[data-sidebar-avatar]') ? [avatar] : []; },
    getElementById(id) { return regions.get(id); },
    dispatchEvent(event) { shortcuts.push(event.detail.label); },
    createElement(tag) {
      if (tag === 'p') return { dataset: {}, setAttribute() {}, focus() {} };
      return {
        set innerHTML(content) {
          const [id, displayedAvatar, session, error] = content.split(',');
          this.content = {
            getElementById(value) {
              return value === id ? {
                cloneNode: () => region(id),
                querySelector: () => error ? { textContent: error } : null,
              } : null;
            },
            querySelector(selector) {
              if (selector === '[data-avatar-profile-session]') return { dataset: { avatarProfileSession: session, profileHousehold: slug || '', profileLanguage: 'en' } };
              if (selector === '[data-mobile-shortcuts]') return { getAttribute: () => displayedAvatar, children: [] };
              if (selector === '[data-avatar-save-status]') return { textContent: displayedAvatar === 'rocket' ? 'Avatar saved' : '' };
              if (selector === '[data-testid="profile-personal-info-card"]') return personalCard;
              if (selector === '[data-testid="profile-personal-info-card"] dl') return { value: displayedAvatar };
              return selector === 'main [data-profile-avatar]' ? { cloneNode: () => ({ childNodes: [displayedAvatar] }) } : null;
            },
            querySelectorAll(selector) {
              return selector === '[data-profile-summary][id]' ? [{ id: notifications.id, value: displayedAvatar }] : [];
            },
          };
        },
      };
    },
  };
  function region(id) {
    return {
      id, dataset: {},
      querySelector(selector) {
        if (selector === '[data-dialog-error-focus]' || selector === '[type="submit"]') {
          return { focus() { focusHistory.push(id); } };
        }
        return selector === '[data-avatar-inline-status]' ? avatarInlineStatus : null;
      },
      querySelectorAll() { return []; },
      replaceWith(replacement) { regions.set(id, replacement); },
    };
  }
  function submit(id, path) {
    const container = region(id);
    regions.set(id, container);
    const form = {
      id: path === '/profile/avatar/choice' ? 'profile-avatar-picker-form' : path === '/profile/avatar' ? 'profile-avatar-upload-form' : '',
      action: `${origin}${path}`,
      closest(selector) { return selector === '[data-profile-form-region]' ? container : null; },
      querySelector() { return null; },
      prepend(notice) { errorNotice = notice; },
    };
    return Promise.all(listeners.get('submit').map(listener => listener({ target: { closest: () => form }, preventDefault() {} })));
  }
  const success = body => ({
    status: 200, url: `${origin}/profile`, ok: true, text: async () => body,
    headers: new Headers({ 'cache-control': 'no-store', 'content-type': 'text/html' }),
  });
  function respond(path, id, displayedAvatar, session = 'first-session') {
    pending.get(`${origin}${path}`)(success(`${id},${displayedAvatar},${session}`));
  }
  const scripts = ['avatar-picker', 'profile'].map(file => readFileSync(`assets/static/js/${file}.js`, 'utf8')).join('\n');
  runInNewContext(scripts, {
    document, location: { origin, reload() { reloads += 1; } }, URL, URLSearchParams, Event, CustomEvent, CSS: { escape: value => value },
    FormData: class extends Map { constructor() { super(); } },
    fetch: (url, options) => {
      if (options.method === 'POST') return new Promise(resolve => pending.set(url, resolve));
      refreshes.push(url);
      return Promise.resolve(success('refresh,current,first-session'));
    },
  });
  return { submit, respond, displayedAvatars, avatarStatus, avatarInlineStatus, profileStatus, focusHistory, regions, personalDetails,
    listeners, pending, origin, refreshes, shortcuts, get reloads() { return reloads; }, get errorNotice() { return errorNotice; } };
}

test('overlapping saves finishing in reverse order refresh the dock once after both settle', async () => {
  const state = profileSaveHarness('home');
  const first = state.submit('profile-timezone-controls', '/profile');
  const last = state.submit('profile-avatar-controls', '/profile/avatar/choice');
  state.respond('/profile/avatar/choice', 'profile-avatar-controls', 'rocket');
  await last;
  assert.deepEqual(state.shortcuts, []);
  assert.deepEqual(state.refreshes, []);
  state.respond('/profile', 'profile-timezone-controls', 'stale');
  await first;
  await settle();
  assert.equal(state.personalDetails.value, 'current');
  assert.deepEqual(state.refreshes, ['/profile?household=home']);
  assert.deepEqual(state.shortcuts, ['current']);
  assert.equal(state.reloads, 0);
});

test('a failed profile save clears the previous success announcement', async () => {
  const state = profileSaveHarness();
  const saved = state.submit('profile-timezone-form', '/profile');
  state.respond('/profile', 'profile-timezone-form', 'current');
  await saved;
  assert.equal(state.profileStatus.textContent, 'Profile saved');

  const retry = state.submit('profile-timezone-form', '/profile');
  state.pending.get(`${state.origin}/profile`)({ url: `${state.origin}/profile`, ok: false, status: 503 });
  await retry;
  assert.equal(state.profileStatus.textContent, '');
});

test('an earlier save preserves the newer validation error, focus and status', async () => {
  const state = profileSaveHarness('home');
  const notifications = '/profile/households/home/notifications';
  const earlier = state.submit('profile-notification-controls', notifications);
  const invalid = state.submit('profile-identity-form', '/profile');
  state.pending.get(`${state.origin}/profile`)({
    url: `${state.origin}/profile`, ok: false, status: 422,
    text: async () => 'profile-identity-form,current,first-session',
  });
  await invalid;
  const rejected = state.regions.get('profile-identity-form');
  state.respond(notifications, 'profile-notification-controls', 'current');
  await earlier;
  await settle();
  assert.equal(state.regions.get('profile-notification-summary').value, 'current');
  assert.ok(rejected);
  assert.equal(state.regions.get('profile-identity-form'), rejected);
  assert.deepEqual(state.focusHistory, ['profile-identity-form']);
  assert.equal(state.profileStatus.textContent, '');
});

test('account-only saves stay on the page and a delayed response cannot replace the confirmed avatar', async () => {
  const state = profileSaveHarness();
  const { submit, respond, displayedAvatars, avatarStatus, avatarInlineStatus, profileStatus, listeners, pending, origin } = state;
  const earlier = submit('profile-timezone-controls', '/profile');
  const chosen = submit('profile-avatar-controls', '/profile/avatar/choice');
  respond('/profile/avatar/choice', 'profile-avatar-controls', 'rocket');
  await chosen;
  respond('/profile', 'profile-timezone-controls', 'old uploaded photo');
  await earlier;
  assert.equal(state.reloads, 0);
  assert.deepEqual(state.refreshes, []);
  assert.deepEqual(displayedAvatars, ['rocket']);
  assert.equal(avatarStatus.textContent, 'Avatar saved', 'the existing live region announces the avatar save');
  assert.equal(avatarInlineStatus.textContent, 'Avatar saved', 'the confirmation is displayed by the Save avatar button');
  for (const listener of listeners.get('change')) listener({ target: {
    matches: () => true,
    closest: () => ({ querySelector: () => ({ cloneNode: () => ({}) }) }),
    form: { querySelector: selector => selector === '[data-avatar-inline-status]' ? avatarInlineStatus : { replaceChildren() {} } },
  } });
  assert.equal(avatarInlineStatus.textContent, '', 'a new preview clears the earlier save message');

  const failed = submit('profile-avatar-controls', '/profile/avatar/choice');
  pending.get(`${origin}/profile/avatar/choice`)({
    url: `${origin}/profile/avatar/choice`,
    ok: false,
    status: 503,
    headers: new Headers({ 'cache-control': 'no-store' }),
    text: async () => 'profile-avatar-controls,,first-session,The avatar could not be saved. Try again.',
  });
  await failed;
  assert.equal(profileStatus.textContent, '', 'the previous success is cleared before retry feedback');
  assert.equal(state.errorNotice.textContent, 'The avatar could not be saved. Try again.');
  assert.deepEqual(displayedAvatars, ['rocket']);

  const switched = submit('profile-avatar-controls', '/profile/avatar/choice');
  respond('/profile/avatar/choice', 'profile-avatar-controls', 'second account image', 'second-session');
  await switched;
  assert.deepEqual(displayedAvatars, ['rocket']);
  assert.equal(state.reloads, 1);
});

test('photo upload reports a confirmed storage failure without replacing the current avatar', async () => {
  const state = profileSaveHarness();
  const upload = state.submit('profile-avatar-controls', '/profile/avatar');
  await settle();
  state.pending.get(`${state.origin}/profile/avatar`)({
    url: `${state.origin}/profile/avatar`,
    ok: false,
    status: 503,
    headers: new Headers({ 'cache-control': 'no-store' }),
    text: async () => 'profile-avatar-controls,,first-session,The avatar could not be saved. Try again.',
  });
  await upload;
  assert.equal(state.errorNotice.textContent, 'The avatar could not be saved. Try again.');
  assert.deepEqual(state.displayedAvatars, []);
});

test('profile enhancement uses the existing server-rendered dialog without constructing another', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  const state = flowHarness({ serverChrome: true });
  const existing = state.document.querySelector('dialog');
  const create = state.document.createElement;
  state.document.createElement = tag => { assert.notEqual(tag, 'dialog', 'dialog chrome is already rendered'); return create(tag); };
  await state.environment(async () => {
    mountProfileDialogs(state.document);
    assert.equal(state.host.dataset.profileDialogsReady, 'true');
    assert.equal(state.document.querySelector('dialog'), existing);
    assert.equal(state.document.querySelectorAll('dialog').length, 1);
  });
});

test('profile flow destinations are limited to local setting routes', async () => {
  const { localFlowUrl } = await import('../../assets/static/js/profile-dialogs.js');
  const base = new URL('https://example.test/households/one/profile');
  assert.equal(localFlowUrl('/account/security/email', base)?.pathname, '/account/security/email');
  assert.equal(localFlowUrl('https://other.test/account/security/email', base), null);
  assert.equal(localFlowUrl('/platform/users', base), null);
  assert.equal(localFlowUrl('/api/v1/households/1', base), null);
  assert.equal(localFlowUrl('/auth/oidc', base), null);
});

test('flow requests reject late replies and never replay a mutation', async () => {
  const { FlowRequests } = await import('../../assets/static/js/profile-dialogs.js');
  const requests = new FlowRequests();
  const first = requests.begin();
  const second = requests.begin();
  assert.equal(first.signal.aborted, true);
  assert.equal(requests.current(first), false);
  assert.equal(requests.current(second), true);
  requests.cancel();
  assert.equal(second.signal.aborted, true);
  assert.equal(requests.current(second), false);
});

test('explicit invalid and one-time outcomes survive independently of HTTP status', async () => {
  const { flowRoot } = await import('../../assets/static/js/profile-dialogs.js');
  const profile = new URL('https://example.test/profile');
  const root = outcome => ({ dataset: { flowProfile: '/profile', flowKind: 'password', flowOutcome: outcome }, querySelector() { return null; } });
  assert.equal(flowRoot(root('invalid'), profile).dataset.flowOutcome, 'invalid');
  assert.equal(flowRoot(root('secret-result'), profile).dataset.flowOutcome, 'secret-result');
  assert.throws(() => flowRoot(root('unrecognised'), profile));
  const unknown = root('continue');
  unknown.dataset.flowKind = 'platform';
  assert.throws(() => flowRoot(unknown, profile));
  const foreign = root('continue');
  foreign.dataset.flowProfile = '/households/foreign/profile';
  assert.throws(() => flowRoot(foreign, profile));
  const executable = root('continue');
  executable.querySelector = () => ({});
  assert.throws(() => flowRoot(executable, profile));
});

test('plan action submitters and proof fields are sent exactly once', async () => {
  const { formPayload } = await import('../../assets/static/js/profile-dialogs.js');
  class Fields extends Map {
    constructor(form) { super(form.fields); }
    append(name, value) { assert.equal(this.has(name), false); this.set(name, value); }
  }
  const payload = formPayload({ fields: [['authenticity_token', 'synthetic'], ['clinical_revision', '7']] }, { name: 'action', value: 'pause' }, Fields);
  assert.equal(payload.get('action'), 'pause');
  assert.equal(payload.get('clinical_revision'), '7');
  assert.equal(payload.get('authenticity_token'), 'synthetic');
});

test('dismissal clears one-time material and password values without caching the body', async () => {
  const { clearSecrets } = await import('../../assets/static/js/profile-dialogs.js');
  const removed = [];
  const input = { value: 'synthetic-one-time-value', removeAttribute(name) { removed.push(name); } };
  let cleared = false;
  clearSecrets({ dataset: { flowSecret: 'true' }, querySelectorAll() { return [input]; }, replaceChildren() { cleared = true; } });
  assert.equal(input.value, '');
  assert.deepEqual(removed, ['value']);
  assert.equal(cleared, true);
});

test('Done, Close and Escape refresh the key list after clearing the one-time reveal', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  for (const dismissal of ['done', 'close', 'cancel']) {
    let secret;
    let done;
    const state = flowHarness({ inline: ({ document, root, field }) => {
      const result = root('keys', 'secret-result');
      result.dataset.flowSecret = 'true';
      secret = field('api-key', 'synthetic-once');
      secret.readOnly = true;
      done = document.createElement('a');
      done.href = '/profile?household=home#security';
      done.dataset.profileFlowDone = '';
      const reveal = document.createElement('section');
      reveal.dataset.profileKeyIssued = '';
      reveal.append(secret);
      result.append(reveal, done);
      return result;
    } });
    const makeSecurity = () => {
      const security = state.document.createElement('div');
      security.id = 'profile-security-content';
      const keys = state.document.createElement('section');
      keys.id = 'profile-personal-api-keys';
      const add = state.document.createElement('a');
      add.href = '/profile?panel=keys';
      add.dataset.profileFlowEntry = 'keys';
      keys.append(add);
      security.append(keys);
      return { security, keys, add };
    };
    const before = makeSecurity();
    const after = makeSecurity();
    state.host.append(before.security);
    const complete = state.root('keys', 'complete');
    const template = state.document.createElement('template');
    template.dataset.profileSecurityRefresh = '';
    template.content = { firstElementChild: after.security };
    complete.append(template);
    let request;
    state.globals.fetch = async (url, options) => {
      assert.equal(secret.value, '');
      assert.equal(options.method, undefined);
      request = new URL(url);
      return { url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => '' };
    };
    state.globals.DOMParser = class { parseFromString() { return { querySelector: () => complete }; } };
    await state.environment(async () => {
      mountProfileDialogs(state.document);
      const dialog = state.document.querySelector('dialog');
      if (dismissal === 'done') done.dispatchEvent(new FlowEvent('click'));
      if (dismissal === 'close') dialog.querySelector('[data-profile-flow-close]').dispatchEvent(new FlowEvent('click'));
      if (dismissal === 'cancel') dialog.dispatchEvent(new FlowEvent('cancel'));
      assert.equal(secret.value, '');
      assert.equal(dialog.open, false);
      await settle();
      assert.equal(request?.searchParams.get('profile_done'), 'keys');
      assert.equal(request?.searchParams.get('household'), 'home');
      assert.equal(state.host.querySelector('#profile-personal-api-keys'), after.keys);
      assert.equal(state.document.activeElement, after.add);
    });
  }
});

test('a dialog initialisation failure restores the live inline form and leaves native entry links alone', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  let inline;
  const state = flowHarness({ throwOpen: true, inline: ({ root }) => { inline = root('password'); return inline; } });
  await state.environment(async () => {
    mountProfileDialogs(state.document);
    assert.equal(state.host.querySelector('[data-profile-flow-root]'), inline);
    assert.notEqual(state.host.dataset.profileDialogsReady, 'true');
    const entry = state.document.createElement('a');
    entry.href = 'https://example.test/profile?panel=password';
    entry.dataset.profileFlowEntry = 'password';
    state.host.append(entry);
    const click = new FlowEvent('click');
    entry.dispatchEvent(click);
    assert.equal(click.defaultPrevented, false);
  });
});

test('runtime opening failure retains native GET and password-bearing named POST actions', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  for (const action of ['link', 'form']) {
    const state = flowHarness({ throwOpen: true });
    let fetched = 0;
    state.globals.fetch = async () => { fetched += 1; throw Error('Unexpected request'); };
    await state.environment(async () => {
      mountProfileDialogs(state.document);
      const element = state.document.createElement(action === 'link' ? 'a' : 'form');
      element.dataset.profileFlowEntry = 'operation';
      element.href = 'https://example.test/profile?panel=email';
      element.action = 'https://example.test/account/security/operation?profile_flow=operation';
      const password = state.field('password', 'synthetic-password', 'input', 'password');
      const submitter = Object.assign(state.document.createElement('button'), { name: 'action', value: 'remove_password', type: 'submit' });
      element.append(password, submitter);
      state.host.append(element);
      const event = new FlowEvent(action === 'link' ? 'click' : 'submit', { submitter });
      element.dispatchEvent(event);
      await settle();
      assert.equal(event.defaultPrevented, false, 'the original native action remains available');
      assert.equal(password.value, 'synthetic-password');
      assert.equal(submitter.name, 'action');
      assert.equal(submitter.value, 'remove_password');
      assert.equal(fetched, 0);
      assert.notEqual(state.host.dataset.profileDialogsReady, 'true');
    });
  }
});

test('plan notes and readonly clinical values survive close, reopen and an unrelated edit submission', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  let form;
  let notes;
  let dose;
  let origin;
  const state = flowHarness({ inline: ({ document, root, field }) => {
    const plans = root('plans');
    form = document.createElement('form');
    form.action = 'https://example.test/profile/schedules/11111111-1111-1111-1111-111111111111?profile_flow=plans';
    notes = field('notes', 'Existing clinical notes must remain.', 'textarea');
    dose = field('dose_amount', '2');
    origin = field('origin_time_zone', 'Europe/London'); origin.readOnly = true;
    form.append(notes, dose, origin);
    plans.append(form);
    return plans;
  } });
  let posted;
  state.globals.fetch = async (url, options) => {
    posted = options.body;
    return { url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'plans' };
  };
  state.globals.DOMParser = class { parseFromString() { return { querySelector: () => state.root('plans') }; } };
  await state.environment(async () => {
    mountProfileDialogs(state.document);
    state.document.querySelector('dialog').close();
    assert.equal(notes.value, 'Existing clinical notes must remain.');
    assert.equal(origin.value, 'Europe/London');
    state.host.querySelector('[data-profile-flow-reopen]').dispatchEvent(new FlowEvent('click'));
    dose.value = '3';
    form.dispatchEvent(new FlowEvent('submit'));
    await settle();
    assert.equal(posted.get('notes'), 'Existing clinical notes must remain.');
    assert.equal(posted.get('dose_amount'), '3');
    assert.equal(posted.get('origin_time_zone'), 'Europe/London');
  });
});

test('a queued previous close cannot cancel or empty the newly opened Keys reader', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  const state = flowHarness({ queueClose: true, inline: ({ root }) => root('passkey') });
  const keys = state.root('keys');
  let signal;
  let release;
  state.globals.fetch = (url, options) => {
    signal = options.signal;
    return new Promise(resolve => { release = () => resolve({ url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'keys' }); });
  };
  state.globals.DOMParser = class { parseFromString() { return { querySelector: () => keys }; } };
  await state.environment(async () => {
    mountProfileDialogs(state.document);
    const dialog = state.document.querySelector('dialog');
    dialog.querySelector('button').dispatchEvent(new FlowEvent('click'));
    const opener = state.document.createElement('a');
    opener.href = 'https://example.test/profile?panel=keys#security';
    opener.dataset.profileFlowEntry = 'keys';
    state.host.append(opener);
    opener.dispatchEvent(new FlowEvent('click'));
    state.flushCloseEvents();
    assert.equal(signal.aborted, false);
    release();
    await settle();
    assert.equal(dialog.open, true);
    assert.equal(dialog.contains(keys), true);
  });
});

for (const dismissal of ['close', 'escape', 'done']) {
  for (const secret of [false, true]) {
    test(`${dismissal} tears down its ${secret ? 'secret result' : 'live form'} before a queued close can affect a new reader`, async () => {
      const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
      let previous;
      let form;
      let notes;
      let credential;
      let done;
      const state = flowHarness({ queueClose: true, inline: ({ document, root, field }) => {
        previous = root(secret ? 'keys' : 'plans', secret ? 'secret-result' : 'continue');
        previous.dataset.flowSecret = String(secret);
        form = document.createElement('form');
        notes = field('notes', 'Retain these clinical notes.', 'textarea');
        credential = field('credential', 'synthetic-sensitive-value', 'input', 'password');
        form.append(notes, credential);
        done = document.createElement('a');
        done.href = 'https://example.test/profile#security';
        done.dataset.profileFlowDone = '';
        previous.append(form, done);
        return previous;
      } });
      const reader = state.root('keys');
      const firstField = state.field('name', '');
      reader.append(firstField);
      let signal;
      let release;
      let fetched = 0;
      state.globals.fetch = (url, options) => {
        fetched += 1;
        signal = options.signal;
        return new Promise(resolve => { release = () => resolve({ url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'keys' }); });
      };
      state.globals.DOMParser = class { parseFromString() { return { querySelector: () => reader }; } };
      await state.environment(async () => {
        mountProfileDialogs(state.document);
        const dialog = state.document.querySelector('dialog');
        if (dismissal === 'close') dialog.querySelector('button').dispatchEvent(new FlowEvent('click'));
        else if (dismissal === 'done') done.dispatchEvent(new FlowEvent('click'));
        else {
          const cancel = new FlowEvent('cancel', { bubbles: false });
          dialog.dispatchEvent(cancel);
          if (!cancel.defaultPrevented) dialog.close();
        }
        assert.equal(dialog.open, false);
        assert.equal(credential.value, '', 'credentials clear before the native close notification');
        if (secret) assert.equal(previous.children.length, 0, 'one-time body is destroyed synchronously');
        else {
          assert.equal(state.host.contains(form), true);
          assert.equal(notes.value, 'Retain these clinical notes.');
          assert.equal(previous.querySelector('form'), form, 'the retained form keeps its identity');
        }
        const opener = state.document.createElement('a');
        opener.href = 'https://example.test/profile?panel=keys#security';
        opener.dataset.profileFlowEntry = 'keys';
        state.host.append(opener);
        opener.dispatchEvent(new FlowEvent('click'));
        assert.equal(dialog.open, true);
        const focused = dialog.querySelector('button');
        focused.focus();
        state.flushCloseEvents();
        assert.equal(signal.aborted, false, 'the previous close cannot cancel the new reader');
        assert.equal(state.document.activeElement, focused, 'a stale event cannot steal focus');
        release();
        await settle();
        assert.equal(dialog.contains(reader), true);
        assert.equal(state.document.activeElement, firstField);
        assert.equal(fetched, 1);
        assert.equal(state.location.href, 'https://example.test/profile');
      });
    });
  }
}

test('synchronous dismissal still refuses Close and Escape during one pending mutation', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  let form;
  const state = flowHarness({ queueClose: true, inline: ({ document, root, field }) => {
    const flow = root('keys');
    form = document.createElement('form');
    form.action = 'https://example.test/account/security/keys?profile_flow=keys';
    form.append(field('authenticity_token', 'synthetic-csrf'));
    flow.append(form);
    return flow;
  } });
  let signal;
  let release;
  let requests = 0;
  state.globals.fetch = (url, options) => {
    requests += 1;
    signal = options.signal;
    return new Promise(resolve => { release = () => resolve({ url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'invalid' }); });
  };
  state.globals.DOMParser = class { parseFromString() { return { querySelector: () => state.root('keys', 'invalid') }; } };
  await state.environment(async () => {
    mountProfileDialogs(state.document);
    form.dispatchEvent(new FlowEvent('submit'));
    const dialog = state.document.querySelector('dialog');
    const close = dialog.querySelector('button');
    assert.equal(close.disabled, true);
    close.dispatchEvent(new FlowEvent('click'));
    const cancel = new FlowEvent('cancel', { bubbles: false });
    dialog.dispatchEvent(cancel);
    assert.equal(cancel.defaultPrevented, true);
    assert.equal(dialog.open, true);
    assert.equal(dialog.contains(form), true);
    assert.equal(signal.aborted, false);
    assert.equal(requests, 1);
    release();
    await settle();
    assert.equal(close.disabled, false);
    assert.equal(dialog.open, true);
  });
});

test('real navigation and profile modules send one enhanced reset request without a notification transition', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  let form;
  const state = flowHarness({ inline: ({ document, root, field }) => {
    const reset = root('reset');
    form = document.createElement('form');
    form.action = 'https://example.test/reset-password?profile_flow=reset';
    form.append(field('email', 'synthetic@example.test'), field('authenticity_token', 'synthetic-csrf'));
    reset.append(form);
    return reset;
  } });
  let fetched = 0;
  const pending = state.root('reset');
  pending.append(state.document.createTextNode('Check your email'));
  state.globals.fetch = async (url, options) => {
    fetched += 1;
    assert.equal(state.messages.filter(message => message === 'auth-transition-begin').length, 0);
    assert.equal(options.body.get('email'), 'synthetic@example.test');
    assert.equal(options.body.get('authenticity_token'), 'synthetic-csrf');
    return { url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'pending' };
  };
  state.globals.DOMParser = class { parseFromString() { return { querySelector: () => pending }; } };
  await state.environment(async () => {
    state.installNavigation();
    mountProfileDialogs(state.document);
    form.dispatchEvent(new FlowEvent('submit'));
    await settle();
    assert.equal(fetched, 1);
    assert.equal(state.native.length, 0);
    assert.equal(state.location.href, 'https://example.test/profile');
    assert.equal(state.document.querySelector('dialog').open, true);
    assert.equal(state.document.querySelector('dialog').contains(pending), true);
    assert.equal(state.messages.filter(message => message === 'auth-transition-end').length, 0);
    assert.equal(state.messages.includes('closed'), false);
  });
});

test('first sign-in proceeds while worker registration is unavailable', async () => {
  const state = flowHarness();
  const form = state.document.createElement('form');
  form.action = 'https://example.test/auth/oidc';
  const button = state.document.createElement('button');
  form.append(button);
  state.host.append(form);
  let registrations = 0;
  state.navigator.serviceWorker.getRegistration = async () => undefined;
  state.navigator.serviceWorker.register = () => { registrations += 1; return new Promise(() => {}); };
  await state.environment(async () => {
    state.installNavigation();
    form.dispatchEvent(new FlowEvent('submit', { submitter: button }));
    await settle();
    assert.ok(registrations > 0);
    assert.equal(state.native.length, 1);
  });
});

test('sign-in replaces a cached legacy worker through the current worker URL', async () => {
  const state = flowHarness();
  const currentRegistration = await state.navigator.serviceWorker.getRegistration();
  const form = state.document.createElement('form');
  form.action = 'https://example.test/auth/oidc';
  const button = state.document.createElement('button');
  form.append(button);
  state.host.append(form);
  let restorePage;
  state.window.addEventListener = (type, listener) => { if (type === 'pageshow') restorePage = listener; };
  let upgraded = false;
  state.navigator.serviceWorker.getRegistration = async () => upgraded ? currentRegistration : {
    active: { state: 'activated', postMessage(_, ports) { ports[0].postMessage({ ok: true, protocol: 0 }); } },
    update: async () => { throw Error('Legacy worker URL is still cached'); },
  };
  state.navigator.serviceWorker.register = async (url, options) => {
    assert.equal(url, '/profile-service-worker.js');
    assert.equal(options.scope, '/');
    assert.equal(options.updateViaCache, 'none');
    upgraded = true;
    return currentRegistration;
  };
  await state.environment(async () => {
    state.installNavigation();
    form.dispatchEvent(new FlowEvent('submit', { submitter: button }));
    await settle();
    assert.equal(upgraded, true);
    assert.equal(state.native.length, 1);
    assert.ok(state.messages.includes('auth-transition-begin'));
    restorePage({ persisted: true });
    assert.equal(button.disabled, false);
    assert.equal(form.getAttribute('aria-busy'), null);
  });
});

test('sign-in shows a recoverable error when an old notification worker cannot update', async () => {
  const state = flowHarness();
  const form = state.document.createElement('form');
  form.action = 'https://example.test/auth/oidc';
  const button = state.document.createElement('button');
  button.type = 'submit';
  form.append(button);
  state.host.append(form);
  state.navigator.serviceWorker.getRegistration = async () => ({
    active: { state: 'activated', postMessage(_, ports) { ports[0].postMessage({ ok: true, protocol: 0 }); } },
    update: async () => { throw Error('Old worker URL is unavailable'); },
  });
  await state.environment(async () => {
    state.installNavigation();
    form.dispatchEvent(new FlowEvent('submit', { submitter: button }));
    await settle();
    assert.equal(state.native.length, 0);
    assert.match(form.querySelector('[role="alert"]')?.textContent || '', /refresh this page and try again/i);
    assert.equal(button.disabled, false);
  });
});

function webauthnHarness(mode) {
  const state = flowHarness();
  const root = state.root(mode === 'registration' ? 'passkey' : 'operation');
  const labels = state.document.createElement('span');
  labels.dataset.securityLabels = '';
  labels.dataset.labels = JSON.stringify({ operation_uncertain: 'The request may have completed. Check current security settings.', review_security: 'Review current security settings' });
  const form = state.document.createElement('form');
  const button = Object.assign(state.document.createElement('button'), { type: mode === 'registration' ? 'submit' : 'button' });
  const error = state.document.createElement('p'); error.hidden = true;
  if (mode === 'registration') { form.dataset.addPasskey = ''; error.dataset.registrationError = ''; }
  else { button.dataset.securityPasskey = ''; button.dataset.operation = 'synthetic-operation'; error.dataset.proofError = ''; }
  form.append(button);
  root.append(labels, form, error);
  const recovery = state.document.createElement('form');
  recovery.dataset.passkeySignIn = '';
  recovery.hidden = true;
  if (mode === 'registration') root.append(recovery);
  state.host.append(root);
  state.globals.PublicKeyCredential = { parseCreationOptionsFromJSON: value => value, parseRequestOptionsFromJSON: value => value };
  state.navigator.credentials = { create: async () => ({ toJSON: () => ({ synthetic: true }) }), get: async () => ({ toJSON: () => ({ synthetic: true }) }) };
  return { state, root, form, button, error, recovery };
}

for (const [stage, status, code, expected] of [
  ['start', 403, 'SESSION_NOT_FRESH', /sign out.*sign in again/i],
  ['verify', 403, 'SESSION_NOT_FRESH', /sign out.*sign in again/i],
  ['verify', 400, 'FAILED_TO_VERIFY_REGISTRATION', /could not be registered/i],
  ['verify', 503, 'SESSION_NOT_FRESH', /may have completed/i],
  ['start', 503, 'UNAVAILABLE', /could not be registered/i],
]) {
  test(`passkey registration explains ${status} ${code} at ${stage}`, async () => {
    const { mountAddPasskey } = await import('../../assets/static/js/add-passkey.js');
    const { state, root, form, button, error, recovery } = webauthnHarness('registration');
    const signals = [];
    state.globals.PublicKeyCredential.signalUnknownCredential = async credential => {
      signals.push(credential);
      throw Error('Signal rejected by authenticator');
    };
    state.navigator.credentials.create = async () => ({ id: 'new-key', toJSON: () => ({ synthetic: true }) });
    state.globals.fetch = async url => stage === 'verify' && url.endsWith('generate-register-options')
      ? Response.json({ challenge: 'synthetic', rp: { id: 'example.test' } }) : Response.json({ code }, { status });
    await state.environment(async () => {
      mountAddPasskey(root);
      form.dispatchEvent(new FlowEvent('submit'));
      await settle();
      assert.match(error.textContent, expected);
      assert.equal(recovery.hidden, status !== 403);
      assert.equal(button.disabled, status === 403 || stage === 'verify' && status >= 500);
      assert.equal(error.hidden, false);
      assert.deepEqual(signals, stage === 'verify' && status === 403
        ? [{ rpId: 'example.test', credentialId: 'new-key' }] : []);
    });
  });
}

for (const mode of ['registration', 'proof']) {
  for (const failure of ['cancel', 'start', 'transport', 'decode', 'server', 'rejected', ...(mode === 'proof' ? ['shape'] : [])]) {
    test(`${mode} ${failure} distinguishes safe cancellation from an uncertain final operation`, async () => {
      const { mountAddPasskey } = await import('../../assets/static/js/add-passkey.js');
      const { mountSecurityProof } = await import('../../assets/static/js/security-proof.js');
      const { state, root, form, button, error } = webauthnHarness(mode);
      const final = [];
      const busy = [];
      root.addEventListener('security-flow-busy', event => busy.push(event.detail));
      const alternative = Object.assign(state.document.createElement('button'), { type: 'submit' });
      if (mode === 'proof') form.append(alternative);
      state.globals.fetch = async (url) => {
        if (String(url).includes('verify-registration') || String(url).endsWith('/passkey/confirm')) {
          final.push(url);
          if (failure === 'transport') throw Error('Lost final response');
          if (failure === 'server' || failure === 'rejected') return Response.json({}, { status: failure === 'server' ? 503 : 401 });
          if (failure === 'shape') return { ok: true, status: 200, json: async () => ({}) };
          return { ok: true, status: 200, json: async () => { throw SyntaxError('Unreadable final response'); } };
        }
        if (failure === 'start') throw Error('Challenge unavailable');
        return { ok: true, json: async () => ({ challenge: 'synthetic' }) };
      };
      if (failure === 'cancel') state.navigator.credentials[mode === 'registration' ? 'create' : 'get'] = async () => { throw new DOMException('Cancelled', 'NotAllowedError'); };
      await state.environment(async () => {
        if (mode === 'registration') mountAddPasskey(root); else mountSecurityProof(root);
        (mode === 'registration' ? form : button).dispatchEvent(new FlowEvent(mode === 'registration' ? 'submit' : 'click'));
        await settle();
        const uncertain = ['transport', 'decode', 'server', 'shape'].includes(failure);
        assert.equal(button.disabled, uncertain || mode === 'registration' && failure === 'rejected');
        assert.equal(final.length, ['cancel', 'start'].includes(failure) ? 0 : 1);
        assert.deepEqual(busy, [true, false]);
        assert.equal(error.hidden, false);
        if (uncertain) {
          if (mode === 'proof') assert.equal(alternative.disabled, true);
          assert.match(error.textContent, /may have completed/);
          const recovery = error.querySelector('a');
          assert.equal(recovery.href, '/profile#security');
          assert.equal(recovery.hasAttribute('data-profile-flow-fallback'), true);
        }
      });
    });
  }
}

test('reset sends the enhanced request when the notification worker is unavailable', async () => {
  const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
  let form;
  const state = flowHarness({ inline: ({ document, root, field }) => {
    const reset = root('reset');
    form = document.createElement('form');
    form.action = 'https://example.test/reset-password?profile_flow=reset';
    form.append(field('email', 'synthetic@example.test'));
    reset.append(form);
    return reset;
  } });
  state.navigator.serviceWorker.getRegistration = async () => { throw Error('Worker unavailable'); };
  let fetched = 0;
  const pending = state.root('reset');
  state.globals.fetch = async url => {
    fetched += 1;
    return { url: String(url), headers: new Headers({ 'content-type': 'text/html' }), text: async () => 'pending' };
  };
  state.globals.DOMParser = class { parseFromString() { return { querySelector: () => pending }; } };
  await state.environment(async () => {
    state.installNavigation();
    mountProfileDialogs(state.document);
    form.dispatchEvent(new FlowEvent('submit'));
    await settle();
    assert.equal(fetched, 1);
    assert.equal(state.native.length, 0);
    const dialog = state.document.querySelector('dialog');
    assert.equal(dialog.open, true);
    assert.equal(dialog.contains(pending), true);
    assert.equal(dialog.getAttribute('aria-busy'), 'false');
    assert.equal(state.messages.includes('auth-transition-begin'), false);
  });
});

for (const enhancement of ['unavailable', 'runtime-open-failure']) {
  test(`reset ${enhancement} keeps pending feedback and submits once with an unavailable worker`, async () => {
    const { mountProfileDialogs } = await import('../../assets/static/js/profile-dialogs.js');
    const state = flowHarness({ throwOpen: true });
    const form = state.document.createElement('form');
    form.action = 'https://example.test/reset-password?profile_flow=reset';
    form.dataset.profileFlowEntry = 'reset';
    const email = state.field('email', 'synthetic@example.test');
    const submitter = Object.assign(state.document.createElement('button'), { name: 'intent', value: 'request_reset', type: 'submit' });
    form.append(email, state.field('authenticity_token', 'synthetic-csrf'), submitter);
    state.host.append(form);
    state.navigator.serviceWorker.getRegistration = async () => { throw Error('Worker unavailable'); };
    let fetched = 0;
    state.globals.fetch = async () => { fetched += 1; };
    await state.environment(async () => {
      state.installNavigation();
      if (enhancement !== 'unavailable') mountProfileDialogs(state.document);
      const event = new FlowEvent('submit', { submitter });
      form.dispatchEvent(event);
      await settle();
      assert.equal(fetched, 0);
      assert.equal(event.defaultPrevented, true);
      assert.equal(submitter.disabled, true);
      assert.equal(form.getAttribute('aria-busy'), 'true');
      assert.equal(form.querySelector('[role=status]').textContent, 'Please wait…');
      assert.equal(state.native.length, 1);
      assert.equal(state.native[0].get('email'), 'synthetic@example.test');
      assert.equal(state.native[0].get('authenticity_token'), 'synthetic-csrf');
      assert.deepEqual(state.native[0].getAll('intent'), ['request_reset']);
      form.dispatchEvent(new FlowEvent('submit', { submitter }));
      await settle();
      assert.equal(state.native.length, 1);
      assert.equal(email.value, 'synthetic@example.test');
      assert.equal(state.messages.includes('auth-transition-begin'), false);
    });
  });
}

test('profile shortcut replies must be private, current and scoped to this profile', async () => {
  const origin = 'https://medtracker.example.test';
  const dataset = { avatarProfileSession: 'current', profileHousehold: 'home', profileLanguage: 'en' };
  const result = (fields = {}, href = '/households/home/dashboard') => {
    const anchor = {
      getAttribute: name => name === 'href' ? href : 'Home',
      querySelector: () => ({ getAttribute: () => '/static/profile-icons.svg#dashboard' }),
    };
    return {
      querySelectorAll: () => [],
      querySelector: selector => selector === '[data-mobile-shortcuts]'
        ? { getAttribute: () => 'Shortcuts', children: [anchor] }
        : { dataset: { ...dataset, ...fields } },
    };
  };
  const events = [];
  const document = {
    body: { dataset: { navigationHousehold: 'home' } },
    documentElement: { lang: 'en' },
    querySelector: selector => selector === '[data-avatar-profile-session]' ? { dataset } : null,
    querySelectorAll: () => [],
    getElementById: () => null,
    addEventListener() {},
    createElement: () => ({ content: result() }),
    dispatchEvent: event => events.push(event),
  };
  const response = {
    url: origin + '/profile', status: 200,
    headers: new Headers({ 'cache-control': 'private, no-store', 'content-type': 'text/html' }),
    text: async () => '',
  };
  const context = { document, location: { origin }, URL, CustomEvent, fetch: async () => response };
  for (const file of ['mobile-shortcuts', 'profile']) {
    runInNewContext(readFileSync(`assets/static/js/${file}.js`, 'utf8'), context);
  }
  const parse = (page, res = response) => context.profileShortcuts(res, page, 'home');
  assert.equal(parse(result()).links[0].href, '/households/home/dashboard');
  for (const fields of [{ avatarProfileSession: 'other' }, { profileHousehold: 'other' }, { profileLanguage: 'fr' }]) {
    assert.equal(parse(result(fields)), null);
  }
  for (const href of ['/households/other/dashboard', '//elsewhere.test', 'https://elsewhere.test', '/households/home/../../login']) {
    assert.equal(parse(result({}, href)), null);
  }
  assert.equal(parse(result(), { ...response, headers: new Headers({ 'content-type': 'text/html' }) }), null);
  assert.equal(parse(result(), { ...response, url: origin + '/login' }), null);
  const stale = context.refreshProfileDock('home', 0);
  runInNewContext('profileRevision++', context);
  await stale;
  assert.equal(events.length, 0);
  await context.refreshProfileDock('home', 1);
  assert.equal(events.length, 1);
  assert.equal(events[0].detail.links[0].id, 'dashboard');
});
