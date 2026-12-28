import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import { correctWeight, createFixture, defaultUser, families, project } from './fixtures.mjs';

export const clientId = 'medtracker-local-client';
export const clientSecret = 'medtracker-local-secret';
const scopes = new Set(['user.metrics', 'user.activity', 'user.info', 'user.sleepevents']);
const notificationScopes = new Map([
  ...[1, 2, 4, 54, 58, 61, 62, 63, 64].map((topic) => [topic, 'user.metrics']),
  [16, 'user.activity'],
  [44, 'user.activity'],
  [46, 'user.info'],
]);
const dataRoutes = new Map([
  ['/measure', ['getmeas']],
  ['/v2/measure', ['getmeas', 'getactivity', 'getintradayactivity', 'getworkouts']],
  ['/v2/sleep', ['get', 'getsummary']],
  ['/v2/heart', ['list', 'get']],
  ['/v2/stetho', ['list', 'get']],
]);

function send(response, status, body, error, httpStatus = 200, headers) {
  response.writeHead(httpStatus, { 'content-type': 'application/json', 'cache-control': 'no-store', ...headers });
  response.end(JSON.stringify({ status, ...(body === undefined ? {} : { body }), ...(error ? { error } : {}) }));
}

function localUrl(value) {
  if (!value) return null;
  try {
    const url = new URL(value);
    const local = ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname);
    return local && url.protocol === 'http:' && !url.username && !url.password && !url.hash ? url : null;
  } catch {
    return null;
  }
}

async function parameters(request) {
  let body = '';
  request.setEncoding('utf8');
  for await (const chunk of request) {
    body += chunk;
    if (body.length > 8192) throw new Error('Form too large');
  }
  return new URLSearchParams(body);
}

async function callback(url, method, body) {
  const destination = new URL(url);
  if (destination.hostname === 'localhost') destination.hostname = '127.0.0.1';
  try {
    const response = await fetch(destination, {
      method, body, redirect: 'manual', signal: AbortSignal.timeout(2000),
    });
    await response.body?.cancel();
    return response.ok;
  } catch {
    return false;
  }
}

export function createSimulator() {
  let tokenSequence = 0;
  const accounts = new Map();
  const codes = new Map();
  const refreshTokens = new Map();
  const accessTokens = new Map();

  function account(userid) {
    if (!accounts.has(userid)) {
      accounts.set(userid, { userid, sequence: 0, records: [], subscriptions: new Map(),
        pageSize: 100, failures: [] });
    }
    return accounts.get(userid);
  }

  function authorize(response, params) {
    const redirect = localUrl(params.get('redirect_uri'));
    const scope = params.get('scope')?.split(',');
    const userid = Number(params.get('sim_user') ?? defaultUser);
    if (!redirect || params.get('client_id') !== clientId || params.get('response_type') !== 'code' ||
        !params.get('state') || !scope?.every((value) => scopes.has(value)) ||
        !Number.isSafeInteger(userid) || userid < defaultUser) {
      return send(response, 400, undefined, 'Invalid local authorisation request', 400);
    }
    redirect.searchParams.set('state', params.get('state'));
    if (params.get('sim_deny') === '1') {
      redirect.searchParams.set('error', 'access_denied');
    } else {
      const code = 'sim-code-' + ++tokenSequence;
      codes.set(code, { userid, scope, redirect: params.get('redirect_uri'), expires: Date.now() + 30000 });
      redirect.searchParams.set('code', code);
    }
    response.writeHead(302, { location: redirect.href, 'cache-control': 'no-store' }).end();
  }

  function requestToken(response, params) {
    if (params.get('action') !== 'requesttoken' || params.get('client_id') !== clientId ||
        params.get('client_secret') !== clientSecret) {
      return send(response, 401, undefined, 'invalid_client');
    }
    const grant = params.get('grant_type');
    let identity;
    if (grant === 'authorization_code') {
      const code = params.get('code');
      identity = codes.get(code);
      if (!identity || identity.expires <= Date.now() || identity.redirect !== params.get('redirect_uri')) {
        return send(response, 304, undefined, 'invalid_grant');
      }
      codes.delete(code);
    } else if (grant === 'refresh_token') {
      const refresh = params.get('refresh_token');
      identity = refreshTokens.get(refresh);
      if (!identity) return send(response, 304, undefined, 'invalid_grant');
      refreshTokens.delete(refresh);
      accessTokens.delete(identity.accessToken);
    } else {
      return send(response, 400, undefined, 'unsupported_grant_type');
    }
    const sequence = ++tokenSequence;
    const accessToken = 'sim-access-' + sequence;
    const refreshToken = 'sim-refresh-' + sequence;
    const expiresIn = 10800;
    const session = { userid: identity.userid, scope: identity.scope, accessToken,
      expires: Date.now() + expiresIn * 1000 };
    accessTokens.set(accessToken, session);
    refreshTokens.set(refreshToken, session);
    send(response, 0, { userid: session.userid, scope: session.scope.join(','), token_type: 'Bearer',
      access_token: accessToken, refresh_token: refreshToken, expires_in: expiresIn });
  }

  async function notify(response, params, session, user) {
    const action = params.get('action');
    const appli = Number(params.get('appli'));
    const callbackurl = params.get('callbackurl');
    const required = notificationScopes.get(appli);
    if (action === 'list') {
      const profiles = [...user.subscriptions.values()].filter((profile) =>
        (!appli || profile.appli === appli) && session.scope.includes(notificationScopes.get(profile.appli)));
      return send(response, 0, { profiles });
    }
    if (!required || !localUrl(callbackurl)) return send(response, 400, undefined, 'Unknown category or non-local callback');
    if (!session.scope.includes(required)) return send(response, 403, undefined, 'Insufficient scope');
    const key = JSON.stringify([appli, callbackurl]);
    const existing = user.subscriptions.get(key);
    if (action === 'subscribe') {
      if (!await callback(callbackurl, 'HEAD')) return send(response, 400, undefined, 'Callback verification failed');
      user.subscriptions.set(key, { appli, callbackurl, comment: params.get('comment') ?? '' });
      return send(response, 0, {});
    }
    if (!existing) return send(response, 404, undefined, 'Subscription not found');
    if (action === 'get') return send(response, 0, existing);
    if (action === 'update') {
      existing.comment = params.get('comment') ?? '';
      return send(response, 0, {});
    }
    if (action === 'revoke') {
      user.subscriptions.delete(key);
      return send(response, 0, {});
    }
    send(response, 400, undefined, 'Unknown notification action');
  }

  async function emit(user, record) {
    const appli = families[record.family].notification;
    const fields = appli === 16 ? { date: record.date } : {
      startdate: record.timestamp, enddate: record.summary?.enddate ?? record.timestamp,
    };
    const body = new URLSearchParams({ userid: user.userid, appli, ...fields });
    const deliveries = await Promise.all([...user.subscriptions.values()]
      .filter((profile) => profile.appli === appli)
      .map(({ callbackurl }) => callback(callbackurl, 'POST', body)));
    return { delivered: deliveries.filter(Boolean).length, failed: deliveries.filter((ok) => !ok).length };
  }

  async function controls(response, path, params) {
    const userid = Number(params.get('userid') ?? defaultUser);
    if (!Number.isSafeInteger(userid) || userid < defaultUser) return send(response, 400, undefined, 'Invalid synthetic user');
    const user = account(userid);
    const family = params.get('family') ?? (path === '/sim/seed' ? 'all' : 'weight');
    if (path === '/sim/seed') {
      const selected = family === 'all' ? Object.keys(families) : [family];
      if (!selected.every((entry) => Object.hasOwn(families, entry))) {
        return send(response, 400, undefined, 'Unknown family');
      }
      user.sequence = 0;
      user.pageSize = 100;
      user.failures = [];
      user.records = selected.map((entry) => createFixture(entry, ++user.sequence));
      return send(response, 0, { userid, families: selected });
    }
    if (path === '/sim/measure') {
      const value = params.has('value') ? Number(params.get('value')) : undefined;
      if (!Object.hasOwn(families, family) ||
          (value !== undefined && (family !== 'weight' || !Number.isSafeInteger(value) || value <= 0))) {
        return send(response, 400, undefined, 'Use a known family and a positive integer weight in grams');
      }
      const record = createFixture(family, ++user.sequence, value);
      user.records.push(record);
      return send(response, 0, { userid, family, date: record.timestamp, ...await emit(user, record) });
    }
    const scenario = params.get('name');
    if (['update', 'unlink', 'delete'].includes(scenario)) {
      const body = new URLSearchParams({ userid, appli: 46, action: scenario });
      const deliveries = await Promise.all([...user.subscriptions.values()]
        .filter(({ appli }) => appli === 46)
        .map(({ callbackurl }) => callback(callbackurl, 'POST', body)));
      if (scenario !== 'update') {
        user.subscriptions.clear();
        for (const tokens of [accessTokens, refreshTokens, codes]) {
          for (const [token, session] of tokens) if (session.userid === userid) tokens.delete(token);
        }
        if (scenario === 'delete') accounts.delete(userid);
      }
      return send(response, 0, { scenario, delivered: deliveries.filter(Boolean).length });
    }
    if (scenario === 'correction' || scenario === 'duplicate') {
      const record = user.records.findLast((entry) => entry.family === 'weight');
      if (!record) return send(response, 404, undefined, 'Seed or generate weight first');
      if (scenario === 'correction') {
        const latestUpdate = user.records.reduce((latest, entry) => Math.max(latest, entry.modified), 0);
        correctWeight(record, latestUpdate + 1);
      }
      return send(response, 0, { scenario, ...await emit(user, record) });
    }
    if (scenario === 'failure' || scenario === 'rate-limit') {
      user.failures.push(scenario);
    } else if (scenario === 'pagination') {
      user.pageSize = 1;
      for (let count = 0; count < 2; count += 1) {
        user.records.push(createFixture('weight', ++user.sequence));
      }
    } else if (scenario === 'expired-token') {
      for (const session of accessTokens.values()) {
        if (session.userid === userid) session.expires = 0;
      }
    } else if (Object.hasOwn(families, scenario)) {
      const record = createFixture(scenario, ++user.sequence);
      user.records.push(record);
      return send(response, 0, { scenario, ...await emit(user, record) });
    } else {
      return send(response, 400, undefined, 'Unknown scenario');
    }
    send(response, 0, { scenario });
  }

  return createServer(async (request, response) => {
    try {
      const url = new URL(request.url, 'http://127.0.0.1');
      const path = url.pathname;
      if (request.method === 'GET' && (path === '/oauth2_user/authorize2' || path === '/oauth2/authorize')) {
        return authorize(response, url.searchParams);
      }
      if (request.method === 'GET' && path === '/health') return send(response, 0, { simulator: 'withings' });
      if (request.method !== 'POST') return send(response, 405, undefined, 'Method not allowed', 405);
      const params = await parameters(request);
      if (path === '/v2/oauth2') return requestToken(response, params);
      if (['/sim/seed', '/sim/measure', '/sim/scenario'].includes(path)) {
        return await controls(response, path, params);
      }
      if (!dataRoutes.has(path) && path !== '/notify') return send(response, 404, undefined, 'Unknown route', 404);
      const bearer = request.headers.authorization?.match(/^Bearer (\S+)$/i)?.[1];
      const session = accessTokens.get(bearer);
      if (!session || session.expires <= Date.now()) return send(response, 401, undefined, 'Invalid access token');
      const user = account(session.userid);
      if (path === '/notify') return await notify(response, params, session, user);
      const action = params.get('action');
      if (!dataRoutes.get(path).includes(action)) return send(response, 400, undefined, 'Unknown data action');
      const required = (path === '/v2/measure' && action !== 'getmeas') || path === '/v2/sleep'
        ? 'user.activity' : 'user.metrics';
      if (!session.scope.includes(required)) return send(response, 403, undefined, 'Insufficient scope');
      const offset = Number(params.get('offset'));
      if (!Number.isSafeInteger(offset) || offset < 0) return send(response, 400, undefined, 'Invalid page offset');
      const failure = user.failures.shift();
      if (failure === 'rate-limit') return send(response, 429, undefined, 'Synthetic rate limit', 429, { 'retry-after': '1' });
      if (failure === 'failure') return send(response, 2555, undefined, 'Synthetic provider failure');
      const body = project(path, action, user.records, params, user.pageSize);
      return body === null ? send(response, 404, undefined, 'Recording not found') : send(response, 0, body);
    } catch {
      if (!response.headersSent) send(response, 400, undefined, 'Invalid simulator request', 400);
    }
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const port = Number(process.env.WITHINGS_SIM_PORT ?? 8788);
  if (!Number.isSafeInteger(port) || port < 1 || port > 65535) throw new Error('Invalid WITHINGS_SIM_PORT');
  createSimulator().listen(port, '127.0.0.1', () => {
    console.log('Withings simulator listening on http://127.0.0.1:' + port);
  });
}
