const RECONNECT_DELAYS = [1000, 2000, 5000, 10000, 30000];
const DISCONNECTED_AFTER = 3;

const isBlank = value => value === undefined || value === null || value === '';
const valuesOf = value => Array.isArray(value) ? value : [value];
const paramPairs = ([key, value]) => valuesOf(value).filter(item => !isBlank(item)).map(item => [key, String(item)]);
const prefixed = text => text ? `?${text}` : '';

export const query = (params = {}) => prefixed(new URLSearchParams(Object.entries(params).flatMap(paramPairs)).toString());

export class ApiError extends Error {
  constructor(message, status, problems = []) {
    super(message);
    this.status = status;
    this.problems = problems;
  }
}

const parse = text => Promise.resolve(text).then(JSON.parse).catch(() => undefined);
const errorText = (body, response) => typeof body?.error === 'string' ? body.error : `HTTP ${response.status} ${response.statusText}`;

const fail = (body, response) => {
  throw new ApiError(errorText(body, response), response.status, body?.problems);
};

const checked = response => body => response.ok ? body : fail(body, response);
const read = response => response.text().then(parse).then(checked(response));

const getter = fetch => (path, params, signal) => fetch(`/api/${path}${query(params)}`, { method: 'GET', signal }).then(read);
const fileName = response => /filename="([^"]+)"/.exec(response.headers.get('Content-Disposition'))?.[1];
const readFile = async response => response.ok ? { name: fileName(response), text: await response.text() } : read(response);
const fileGetter = fetch => (path, signal) => fetch(`/api/${path}`, { method: 'GET', signal }).then(readFile);
const FORBIDDEN = 403;
const READ_ONLY = "this page only reads now. Run 'horch telemetry open' to open it for writing";
const postHeaders = token => ({ 'Content-Type': 'application/json', 'X-Horch-Token': token });
const postInit = (token, body) => ({ method: 'POST', headers: postHeaders(token), body: JSON.stringify(body ?? {}) });
const postOnce = (fetch, auth, path, body) => fetch(`/api/${path}`, postInit(auth.token, body));

const refuse = () => {
  throw new ApiError(READ_ONLY, FORBIDDEN);
};

const written = response => response.status === FORBIDDEN ? refuse() : read(response);
const post = async (fetch, auth, path, body) => auth.token ? written(await postOnce(fetch, auth, path, body)) : refuse();

async function unlock(fetch, auth, key) {
  const { token } = await read(await postOnce(fetch, auth, 'unlock', { key }));
  auth.token = token;
}

const LIST_ROUTES = [['series', 'series'], ['breakdown', 'breakdown'], ['invocations', 'invocations'], ['sessions', 'sessions'], ['quotaHistory', 'quota/history'], ['journal', 'journal']];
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
  runWorkflow: runQuery(get, 'workflow'),
  runTask: runNamed(get, 'tasks'),
  runResource: runQuery(get, 'resource'),
  runChain: runNamed(get, 'chains'),
  runFile: runQuery(get, 'file')
});

const workflowRoutes = (get, post, getFile) => ({
  workflows: signal => get('workflows', {}, signal),
  workflow: (id, signal) => get(`workflows/${encodeURIComponent(id)}`, {}, signal),
  workflowParts: signal => get('workflow-parts', {}, signal),
  workflowChoices: (teammate, signal) => get('workflow-parts/choices', { teammate }, signal),
  searchParts: (params, signal) => get('workflow-parts/search', params, signal),
  searchWorkflows: (params, signal) => get('workflow-search', params, signal),
  exportWorkflow: (id, signal) => getFile(`workflows/${encodeURIComponent(id)}/export`, signal),
  forkWorkflow: postRoute(post, 'workflows/fork'),
  checkImport: postRoute(post, 'workflows/import/check'),
  importWorkflow: postRoute(post, 'workflows/import'),
  saveWorkflow: postRoute(post, 'workflows/save'),
  deleteWorkflow: postRoute(post, 'workflows/delete')
});

const routes = (get, post, getFile) => ({
  ...listRoutes(get), ...graphRoutes(get), ...runRoutes(get), ...workflowRoutes(get, post, getFile), snapshot: snapshotRoute(get), agents: agentsRoute(get), session: sessionRoute(get),
  override: postRoute(post, 'quota/override'), refresh: postRoute(post, 'refresh'), focus: postRoute(post, 'focus')
});

const hasToken = auth => auth.token !== '';

export function createApi({ fetch, token = '' }) {
  const auth = { token };
  return { ...routes(getter(fetch), post.bind(null, fetch, auth), fileGetter(fetch)), unlock: unlock.bind(null, fetch, auth), canWrite: hasToken.bind(null, auth) };
}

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
