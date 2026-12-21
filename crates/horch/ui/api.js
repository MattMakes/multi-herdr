const RECONNECT_DELAYS = [1000, 2000, 5000, 10000, 30000];
const DISCONNECTED_AFTER = 3;

const isBlank = value => value === undefined || value === null || value === '';
const valuesOf = value => Array.isArray(value) ? value : [value];
const paramPairs = ([key, value]) => valuesOf(value).filter(item => !isBlank(item)).map(item => [key, String(item)]);
const prefixed = text => text ? `?${text}` : '';

export const query = (params = {}) => prefixed(new URLSearchParams(Object.entries(params).flatMap(paramPairs)).toString());

export class ApiError extends Error {
  constructor(message, status) {
    super(message);
    this.status = status;
  }
}

const parse = text => Promise.resolve(text).then(JSON.parse).catch(() => undefined);
const errorText = (body, response) => typeof body?.error === 'string' ? body.error : `HTTP ${response.status} ${response.statusText}`;

const fail = (body, response) => {
  throw new ApiError(errorText(body, response), response.status);
};

const checked = response => body => response.ok ? body : fail(body, response);
const read = response => response.text().then(parse).then(checked(response));

const getter = fetch => (path, params, signal) => fetch(`/api/${path}${query(params)}`, { method: 'GET', signal }).then(read);
const FORBIDDEN = 403;
const TOKEN_META = /<meta name="horch-token" content="([^"]*)"/;
const postHeaders = token => ({ 'Content-Type': 'application/json', 'X-Horch-Token': token });
const postInit = (token, body) => ({ method: 'POST', headers: postHeaders(token), body: JSON.stringify(body ?? {}) });
const postOnce = (fetch, auth, path, body) => fetch(`/api/${path}`, postInit(auth.token, body));
const pageToken = fetch => fetch('/', { method: 'GET' }).then(page => page.text()).then(html => html.match(TOKEN_META)?.[1] ?? null, () => null);

async function retryWithPageToken(fetch, auth, path, body, first) {
  const token = await pageToken(fetch);
  if (!token || token === auth.token) return read(first);
  auth.token = token;
  return read(await postOnce(fetch, auth, path, body));
}

async function post(fetch, auth, path, body) {
  const first = await postOnce(fetch, auth, path, body);
  return first.status === FORBIDDEN ? retryWithPageToken(fetch, auth, path, body, first) : read(first);
}

const poster = (fetch, token) => post.bind(null, fetch, { token });

const LIST_ROUTES = [['series', 'series'], ['breakdown', 'breakdown'], ['invocations', 'invocations'], ['sessions', 'sessions'], ['quotaHistory', 'quota/history']];
const listRoute = get => ([name, path]) => [name, (params, signal) => get(path, params, signal)];
const listRoutes = get => Object.fromEntries(LIST_ROUTES.map(listRoute(get)));
const snapshotRoute = get => signal => get('snapshot', {}, signal);
const agentsRoute = get => signal => get('agents', {}, signal);
const sessionRoute = get => (id, signal) => get(`session/${encodeURIComponent(id)}`, {}, signal);
const postRoute = (post, path) => body => post(path, body);
const graphNamed = (get, kind) => (name, params, signal) => get(`skill-graph/${kind}/${encodeURIComponent(name)}`, params, signal);
const graphRoute = (get, path) => (params, signal) => get(`skill-graph/${path}`, params, signal);

const graphRoutes = get => ({
  graphSummary: graphRoute(get, 'summary'), graphGaps: graphRoute(get, 'gaps'), graphTeammate: graphNamed(get, 'teammate'), graphSkill: graphNamed(get, 'skill')
});

const runPath = (slug, rest) => `runs/${encodeURIComponent(slug)}/${rest}`;
const runQuery = (get, rest) => (slug, params, signal) => get(runPath(slug, rest), params, signal);
const runNamed = (get, kind) => (slug, name, signal) => get(runPath(slug, `${kind}/${encodeURIComponent(name)}`), {}, signal);

const runRoutes = get => ({
  runsList: (params, signal) => get('runs', params, signal),
  runBoard: runQuery(get, 'board'),
  runMap: runQuery(get, 'map'),
  runTask: runNamed(get, 'tasks'),
  runResource: runQuery(get, 'resource'),
  runChain: runNamed(get, 'chains'),
  runFile: runQuery(get, 'file')
});

const routes = (get, post) => ({
  ...listRoutes(get), ...graphRoutes(get), ...runRoutes(get), snapshot: snapshotRoute(get), agents: agentsRoute(get), session: sessionRoute(get),
  override: postRoute(post, 'quota/override'), refresh: postRoute(post, 'refresh'), focus: postRoute(post, 'focus')
});

export const createApi = ({ fetch, token }) => routes(getter(fetch), poster(fetch, token));

const delayFor = attempts => RECONNECT_DELAYS[Math.min(attempts, RECONNECT_DELAYS.length) - 1];
const statusFor = attempts => attempts > DISCONNECTED_AFTER ? 'disconnected' : 'reconnecting';
const reopen = link => () => open(link);

function markLive(link) {
  link.attempts = 0;
  link.onStatus('live');
}

function retry(link) {
  link.source.close();
  link.attempts += 1;
  link.onStatus(statusFor(link.attempts));
  link.timer = link.timers.set(reopen(link), delayFor(link.attempts));
}

const deliver = (link, event) => link.onSnapshot(JSON.parse(event.data));
const SOURCE_EVENTS = { open: markLive, error: retry, snapshot: deliver };
const addHandler = (source, link) => ([type, handle]) => source.addEventListener(type, event => handle(link, event));

function attach(link, source) {
  link.source = source;
  Object.entries(SOURCE_EVENTS).forEach(addHandler(source, link));
}

const open = link => link.stopped || attach(link, new link.EventSource(link.url));

function close(link) {
  link.stopped = true;
  link.timers.clear(link.timer);
  link.source?.close();
}

export function connectStream(options) {
  const link = { url: '/api/stream', ...options, source: null, timer: null, attempts: 0, stopped: false };
  link.onStatus('reconnecting');
  open(link);
  return { close: () => close(link) };
}
