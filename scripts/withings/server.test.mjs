import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { test } from 'node:test';
import { createSimulator, clientId, clientSecret } from './server.mjs';

async function listen(t, server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => new Promise((resolve) => server.close(resolve)));
  return 'http://127.0.0.1:' + server.address().port;
}

async function setup(t, scope = 'user.metrics,user.activity', userid) {
  const origin = await listen(t, createSimulator());
  const redirect = origin + '/callback?preserved=yes';
  async function request(path, fields, accessToken) {
    const headers = accessToken ? { Authorization: 'Bearer ' + accessToken } : {};
    const response = await fetch(origin + path, {
      method: 'POST',
      headers,
      body: new URLSearchParams(fields),
    });
    const result = await response.json();
    if (response.status === 429) assert.equal(response.headers.get('retry-after'), '1');
    else assert.equal(response.status, 200);
    return result;
  }
  function token(fields) {
    return request('/v2/oauth2', { action: 'requesttoken', client_id: clientId,
      client_secret: clientSecret, ...fields });
  }
  const authorization = await fetch(origin + '/oauth2_user/authorize2?' + new URLSearchParams({
    response_type: 'code', client_id: clientId, scope, redirect_uri: redirect, state: 'local-state',
    ...(userid === undefined ? {} : { sim_user: userid }),
  }), { redirect: 'manual' });
  assert.equal(authorization.status, 302);
  const location = new URL(authorization.headers.get('location'));
  assert.equal(location.searchParams.get('state'), 'local-state');
  assert.equal(location.searchParams.get('preserved'), 'yes');
  const grant = { grant_type: 'authorization_code', redirect_uri: redirect,
    code: location.searchParams.get('code') };
  const result = await token(grant);
  assert.equal(result.status, 0);
  return { request, token, grant, auth: result.body };
}

test('authorisation codes are single-use and refresh rotates both tokens', async (t) => {
  const { request, token, grant, auth } = await setup(t);
  assert.equal((await token(grant)).status, 304);
  const refresh = { grant_type: 'refresh_token', refresh_token: auth.refresh_token };
  const rotated = await token(refresh);
  assert.equal(rotated.status, 0);
  assert.equal(rotated.body.userid, auth.userid);
  assert.notEqual(rotated.body.access_token, auth.access_token);
  assert.notEqual(rotated.body.refresh_token, auth.refresh_token);
  assert.equal((await token(refresh)).status, 304);
  assert.equal((await request('/measure', { action: 'getmeas' }, auth.access_token)).status, 401);
  assert.equal((await request('/measure', { action: 'getmeas' }, rotated.body.access_token)).status, 0);
});

test('seeded families have shaped responses, and scope limits access', async (t) => {
  const { request, auth } = await setup(t);
  assert.equal((await request('/sim/seed', {})).status, 0);
  for (const [path, action, field] of [
    ['/measure', 'getmeas', 'measuregrps'],
    ['/v2/measure', 'getactivity', 'activities'],
    ['/v2/measure', 'getintradayactivity', 'series'],
    ['/v2/measure', 'getworkouts', 'series'],
    ['/v2/sleep', 'get', 'series'],
    ['/v2/sleep', 'getsummary', 'series'],
    ['/v2/heart', 'list', 'series'],
    ['/v2/stetho', 'list', 'series'],
  ]) {
    const result = await request(path, { action }, auth.access_token);
    assert.equal(result.status, 0, action);
    assert.ok(Object.keys(result.body[field]).length > 0, action);
  }
  const limited = await setup(t, 'user.metrics');
  assert.equal((await limited.request('/v2/sleep', { action: 'get' }, limited.auth.access_token)).status, 403);
  for (const path of ['/v2/heart', '/v2/stetho']) {
    const listed = await request(path, { action: 'list' }, auth.access_token);
    const signalid = listed.body.series[0].signalid;
    assert.equal((await request(path, { action: 'get', signalid }, auth.access_token)).body.signal.length, 5);
    assert.equal((await request(path, { action: 'get', signalid: signalid + 100 }, auth.access_token)).status, 404);
  }
});

test('measure, correction and scenarios exercise filtering and recoverable failure', async (t) => {
  const { request, auth } = await setup(t);
  const fields = { action: 'getmeas', meastypes: '1' };
  const measures = () => request('/measure', fields, auth.access_token);
  await request('/sim/seed', { family: 'weight' });
  const before = (await measures()).body.measuregrps[0];
  await request('/sim/scenario', { name: 'correction' });
  const after = (await measures()).body.measuregrps[0];
  assert.equal(before.grpid, after.grpid);
  assert.equal(before.date, after.date);
  assert.ok(after.modified > before.modified);
  assert.notEqual(before.measures[0].value, after.measures[0].value);
  assert.equal((await request('/measure', { ...fields, lastupdate: before.modified },
    auth.access_token)).body.measuregrps.length, 1);
  await request('/sim/scenario', { name: 'failure' });
  assert.equal((await measures()).status, 2555);
  assert.equal((await measures()).status, 0);
  await request('/sim/measure', { family: 'weight', value: '81000' });
  assert.equal((await measures()).body.measuregrps.at(-1).measures[0].value, 81000);
  await request('/sim/scenario', { name: 'rate-limit' });
  assert.equal((await measures()).status, 429);
  assert.equal((await measures()).status, 0);
  await request('/sim/scenario', { name: 'pagination' });
  const page = (await measures()).body;
  const next = (await request('/measure', { ...fields, offset: page.offset }, auth.access_token)).body;
  assert.equal(page.more, 1);
  assert.equal(page.measuregrps.length, 1);
  assert.equal(next.measuregrps.length, 1);
  assert.notEqual(page.measuregrps[0].grpid, next.measuregrps[0].grpid);
  await request('/sim/seed', {});
  const previous = (await request('/measure', { action: 'getmeas' }, auth.access_token)).body.updatetime;
  await request('/sim/scenario', { name: 'correction' });
  assert.equal((await request('/measure', { ...fields, lastupdate: previous },
    auth.access_token)).body.measuregrps.length, 1);
});

test('controls and token expiry are isolated to a synthetic account', async (t) => {
  const { request, auth, token } = await setup(t, 'user.metrics', 900002);
  const fetchMeasures = (accessToken) => request('/measure', { action: 'getmeas' }, accessToken);
  await request('/sim/seed', { family: 'weight' });
  assert.deepEqual((await fetchMeasures(auth.access_token)).body.measuregrps, []);
  await request('/sim/seed', { family: 'weight', userid: auth.userid });
  assert.equal((await fetchMeasures(auth.access_token)).body.measuregrps.length, 1);
  await request('/sim/scenario', { name: 'expired-token', userid: auth.userid });
  assert.equal((await fetchMeasures(auth.access_token)).status, 401);
  const rotated = await token({ grant_type: 'refresh_token', refresh_token: auth.refresh_token });
  assert.equal((await fetchMeasures(rotated.body.access_token)).status, 0);
});

test('profile subscriptions signal account withdrawal and stop further delivery', async (t) => {
  const received = [];
  const callbackurl = await listen(t, createServer(async (req, res) => {
    let body = '';
    for await (const chunk of req) body += chunk;
    if (req.method === 'POST') received.push(Object.fromEntries(new URLSearchParams(body)));
    res.writeHead(204).end();
  }));
  const { request, auth } = await setup(t, 'user.metrics,user.info');
  const grant = { action: 'subscribe', appli: 46, callbackurl };
  assert.equal((await request('/notify', grant, auth.access_token)).status, 0);
  for (const name of ['update', 'unlink']) {
    assert.equal((await request('/sim/scenario', { name })).status, 0);
  }
  assert.deepEqual(received, ['update', 'unlink'].map(action => ({
    userid: String(auth.userid), appli: '46', action,
  })));
  assert.equal((await request('/measure', { action: 'getmeas' }, auth.access_token)).status, 401);
});

test('local subscriptions verify by HEAD and receive form notifications', async (t) => {
  const received = [];
  const callback = await listen(t, createServer(async (req, res) => {
    let body = '';
    for await (const chunk of req) body += chunk;
    received.push([req.method, new URLSearchParams(body)]);
    res.writeHead(204).end();
  }));
  const { request, auth } = await setup(t);
  const fields = { appli: 1, callbackurl: callback };
  const notify = (action) => request('/notify', { action, ...fields }, auth.access_token);
  assert.equal((await notify('subscribe')).status, 0);
  assert.equal(received[0][0], 'HEAD');
  assert.equal((await notify('list')).body.profiles.length, 1);
  await request('/sim/measure', { family: 'weight' });
  assert.equal(received[1][0], 'POST');
  assert.equal(received[1][1].get('userid'), String(auth.userid));
  assert.equal(received[1][1].get('appli'), '1');
  assert.ok(received[1][1].has('startdate'));
  await request('/sim/scenario', { name: 'duplicate' });
  assert.deepEqual(received[2], received[1]);
  assert.equal((await notify('revoke')).status, 0);
  await request('/sim/measure', { family: 'weight' });
  assert.equal(received.length, 3);
  const rejected = await request('/notify', { action: 'subscribe', appli: 1,
    callbackurl: 'http://192.0.2.1' }, auth.access_token);
  assert.notEqual(rejected.status, 0);
});
