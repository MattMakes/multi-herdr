const RECONNECT_DELAYS = [1000, 2000, 5000, 10000, 30000];
const DISCONNECTED_AFTER = 3;

const isBlank = value => value === undefined || value === null || value === '';
const valuesOf = value => Array.isArray(value) ? value : [value];
const paramPairs = ([key, value]) => valuesOf(value).filter(item => !isBlank(item)).map(item => [key, String(item)]);

export function query(params = {}) {
  const text = new URLSearchParams(Object.entries(params).flatMap(paramPairs)).toString();
  return text ? `?${text}` : '';
}

export class ApiError extends Error {
  constructor(message, status) {
    super(message);
    this.status = status;
  }
}

function parse(text) {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

const errorText = (body, response) => typeof body?.error === 'string' ? body.error : `HTTP ${response.status} ${response.statusText}`;

async function read(response) {
  const body = parse(await response.text());
  if (!response.ok) throw new ApiError(errorText(body, response), response.status);
  return body;
}

export function createApi({ fetch, token }) {
  const get = (path, params, signal) => fetch(`/api/${path}${query(params)}`, { method: 'GET', signal }).then(read);
  const headers = { 'Content-Type': 'application/json', 'X-Horch-Token': token };
  const post = (path, body) => fetch(`/api/${path}`, { method: 'POST', headers, body: JSON.stringify(body ?? {}) }).then(read);
  return {
    snapshot: signal => get('snapshot', {}, signal),
    series: (params, signal) => get('series', params, signal),
    breakdown: (params, signal) => get('breakdown', params, signal),
    invocations: (params, signal) => get('invocations', params, signal),
    sessions: (params, signal) => get('sessions', params, signal),
    session: (id, signal) => get(`session/${encodeURIComponent(id)}`, {}, signal),
    quotaHistory: (params, signal) => get('quota/history', params, signal),
    override: body => post('quota/override', body),
    refresh: () => post('refresh', {})
  };
}

const delayFor = attempts => RECONNECT_DELAYS[Math.min(attempts, RECONNECT_DELAYS.length) - 1];
const statusFor = attempts => attempts > DISCONNECTED_AFTER ? 'disconnected' : 'reconnecting';

export function connectStream({ EventSource, timers, onStatus, onSnapshot, url = '/api/stream' }) {
  const link = { source: null, timer: null, attempts: 0, stopped: false };

  function fail() {
    link.source.close();
    link.attempts += 1;
    onStatus(statusFor(link.attempts));
    link.timer = timers.set(open, delayFor(link.attempts));
  }

  function opened() {
    link.attempts = 0;
    onStatus('live');
  }

  function open() {
    if (link.stopped) return;
    link.source = new EventSource(url);
    link.source.addEventListener('open', opened);
    link.source.addEventListener('error', fail);
    link.source.addEventListener('snapshot', event => onSnapshot(JSON.parse(event.data)));
  }

  function close() {
    link.stopped = true;
    timers.clear(link.timer);
    link.source?.close();
  }

  onStatus('reconnecting');
  open();
  return { close };
}
