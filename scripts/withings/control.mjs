const action = process.argv[2];
const fields = {
  seed: { family: process.env.WITHINGS_SIM_FAMILY || 'all' },
  measure: { family: process.env.WITHINGS_SIM_FAMILY || 'weight' },
  scenario: { name: process.env.WITHINGS_SIM_SCENARIO || 'correction' },
}[action];

if (!fields) throw new Error('Choose seed, measure or scenario');
if (process.env.WITHINGS_SIM_USER) fields.userid = process.env.WITHINGS_SIM_USER;
if (action === 'measure' && process.env.WITHINGS_SIM_VALUE) fields.value = process.env.WITHINGS_SIM_VALUE;
const port = Number(process.env.WITHINGS_SIM_PORT ?? 8788);
if (!Number.isSafeInteger(port) || port < 1 || port > 65535) throw new Error('Invalid WITHINGS_SIM_PORT');

try {
  const result = await fetch('http://127.0.0.1:' + port + '/sim/' + action, {
    method: 'POST', body: new URLSearchParams(fields), redirect: 'error', signal: AbortSignal.timeout(5000),
  });
  const document = await result.json();
  console.log(JSON.stringify(document, null, 2));
  if (!result.ok || document.status !== 0) process.exitCode = 1;
} catch (error) {
  console.error('Could not reach the local Withings simulator on port ' + port + ': ' + error.message);
  process.exitCode = 1;
}
