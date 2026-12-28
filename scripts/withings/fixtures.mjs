export const defaultUser = 900001;
const baseTime = Date.UTC(2026, 0, 1) / 1000;
const device = 'simulator-device';
const weight = (value) => [{ type: 1, value, unit: -3 }, { type: 6, value: 226, unit: -1 }];
const bloodPressure = () => [
  { type: 9, value: 78, unit: 0 }, { type: 10, value: 118, unit: 0 }, { type: 11, value: 67, unit: 0 },
];
const temperature = () => [{ type: 71, value: 367, unit: -1 }];

export const families = {
  weight: { notification: 1, measures: weight, value: 72400 },
  temperature: { notification: 2, measures: temperature },
  'blood-pressure': { notification: 4, measures: bloodPressure },
  activity: { notification: 16 },
  sleep: { notification: 44 },
  ecg: { notification: 54 },
  stethoscope: { notification: 61 },
};

export function createFixture(family, sequence, value = families[family].value) {
  const timestamp = baseTime + (sequence - 1) * 86400;
  const date = new Date(timestamp * 1000).toISOString().slice(0, 10);
  const common = { family, timestamp, date, modified: timestamp };
  const definition = families[family];
  if (definition.measures) {
    return { ...common, measure: { grpid: sequence, date: timestamp, created: timestamp,
      modified: timestamp, attrib: 0, category: 1, deviceid: device, measures: definition.measures(value) } };
  }
  if (family === 'activity') {
    const totals = { steps: 3600, distance: 2670, calories: 142.5 };
    return { ...common, activity: { date, timezone: 'UTC', ...totals },
      intraday: { steps: 32, distance: 24, calories: 2 },
      workout: { id: sequence, startdate: timestamp, enddate: timestamp + 1800, category: 4,
        deviceid: device, data: totals } };
  }
  if (family === 'sleep') {
    const duration = { lightsleepduration: 14400, deepsleepduration: 5400,
      remsleepduration: 5400, wakeupduration: 600 };
    return { ...common, sleep: { startdate: timestamp, enddate: timestamp + 600, state: 0 },
      summary: { id: sequence, date, startdate: timestamp, enddate: timestamp + 25800,
        modified: timestamp, timezone: 'UTC', model: 63, data: duration } };
  }
  const recording = { signalid: sequence, timestamp, deviceid: device };
  return { ...common, recording: family === 'ecg'
    ? { ...recording, heart_rate: 67, ecg: { signalid: sequence, afib: 0 } }
    : recording };
}

export function correctWeight(record, modified) {
  const value = record.measure.measures[0].value + 300;
  record.modified = modified;
  record.measure.modified = record.modified;
  record.measure.measures = weight(value);
}

export function project(path, action, records, params, pageSize) {
  const number = (key, fallback) => params.has(key) ? Number(params.get(key)) : fallback;
  const matches = records.filter(({ timestamp, modified, date }) =>
    timestamp >= number('startdate', -Infinity) &&
    timestamp <= number('enddate', Infinity) &&
    modified > number('lastupdate', -Infinity) &&
    date >= (params.get('startdateymd') ?? '') &&
    date <= (params.get('enddateymd') ?? '9999-12-31'));
  if (action === 'getmeas') {
    const rawTypes = params.get('meastypes') ?? params.get('meastype');
    const types = rawTypes === null ? [] : rawTypes.split(',').map(Number);
    const groups = matches.flatMap(({ measure }) => {
      if (!measure || measure.category !== number('category', 1)) return [];
      const measures = measure.measures.filter(({ type }) => !types.length || types.includes(type));
      return measures.length ? [{ ...measure, measures }] : [];
    });
    return { updatetime: Math.max(0, ...groups.map(({ modified }) => modified)),
      timezone: 'UTC', ...page('measuregrps', groups, params, pageSize) };
  }
  if (action === 'getactivity') return page('activities', matches.flatMap(({ activity }) => activity ?? []), params, pageSize);
  if (action === 'getintradayactivity') {
    return { series: Object.fromEntries(matches.flatMap(({ timestamp, intraday }) =>
      intraday ? [[timestamp, intraday]] : [])) };
  }
  const field = { getworkouts: 'workout', getsummary: 'summary' }[action];
  if (field) return page('series', matches.flatMap((record) => record[field] ?? []), params, pageSize);
  if (path === '/v2/sleep') return { series: matches.flatMap(({ sleep }) => sleep ?? []), model: 63 };

  const family = path === '/v2/heart' ? 'ecg' : 'stethoscope';
  const recordings = matches.filter((record) => record.family === family).map(({ recording }) => recording);
  if (action === 'list') return page('series', recordings, params, pageSize);
  if (!recordings.some(({ signalid }) => signalid === number('signalid', -1))) return null;
  return family === 'ecg'
    ? { signal: [0, 10, 0, -10, 0], sampling_frequency: 300, wearposition: 0, model: 44 }
    : { signal: [213, 212, 213, 85, 213], frequency: 4000, size: 5, resolution: 8,
      channel: 1, model: 44 };
}

function page(key, values, params, pageSize) {
  const offset = Number(params.get('offset'));
  const end = offset + pageSize;
  return { [key]: values.slice(offset, end), more: end < values.length ? 1 : 0,
    ...(end < values.length ? { offset: end } : {}) };
}
