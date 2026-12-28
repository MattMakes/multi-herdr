import { execFile, spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, rmSync, readFileSync, writeFileSync } from 'node:fs';
import { constants, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';

const scriptsDir = dirname(fileURLToPath(import.meta.url));
if (process.argv[2] === '--self-test') process.exit(await selfTest(process.argv.includes('--timings')));
const tm = {}, tStart = performance.now();
const addTime = (phase, t) => (tm[phase] = (tm[phase] || 0) + performance.now() - t);
function timed(phase, fn) {
  const t = performance.now();
  return Promise.resolve().then(fn).finally(addTime.bind(null, phase, t));
}

const [projectDir, sceneId] = process.argv.slice(2).map(String);
const timeline = JSON.parse(readFileSync(join(projectDir, 'timeline.json'), 'utf8'));
const scene = timeline.scenes.find((s) => s.id === sceneId);
if (!scene) throw new Error(`no scene ${sceneId} in timeline.json`);
const mod = await import(pathToFileURL(resolve(projectDir, 'captures/src', `${sceneId}.mjs`)));
const cfg = { dsf: 2, seed: 1, clockIso: '2026-01-15T10:00:00Z', cursor: true, fixtures: {}, allow: [], ...mod.config };
const { fps, width: W, height: H } = timeline.meta;
const frameMs = 1000 / fps, totalFrames = Math.round(scene.duration_sec * fps);
const captionPx = Math.ceil(Math.max((W * 10.5) / 360, Math.min(W, H) / 30));

function mulberry32(state) {
  state.s = (state.s + 0x6d2b79f5) >>> 0; let t = state.s;
  t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
}
function prng(seed) {
  return mulberry32.bind(null, { s: seed >>> 0 });
}
const rand = prng(cfg.seed + 1);

const prelude = `(() => {
  const s0 = ${cfg.seed}, t0 = ${Date.parse(cfg.clockIso)};
  ${mulberry32.toString()}
  Math.random = (${prng.toString()})(s0);
  let now = 0, nextId = 1; const timers = new Map(), rafs = new Map(), R = Date;
  class D extends R { constructor(...a) { a.length ? super(...a) : super(t0 + now); } static now() { return t0 + now; } }
  globalThis.Date = D; performance.now = () => now;
  const add = (fn, ms, args, every) => { const id = nextId++; timers.set(id, { at: now + Math.max(every || 0, +ms || 0), every, fn, args }); return id; };
  globalThis.setTimeout = (fn, ms, ...a) => add(fn, ms, a, 0);
  globalThis.setInterval = (fn, ms, ...a) => add(fn, ms, a, Math.max(1, +ms || 0));
  globalThis.clearTimeout = globalThis.clearInterval = (id) => timers.delete(id);
  const realRaf = requestAnimationFrame.bind(globalThis); // the harness waits on real frames, the page never sees them
  globalThis.requestAnimationFrame = (fn) => { const id = nextId++; rafs.set(id, fn); return id; };
  globalThis.cancelAnimationFrame = (id) => rafs.delete(id);
  const run = (fn, a) => { try { typeof fn === 'function' && fn(...a); } catch (e) { reportError(e); } };
  let inflight = 0; const landed = () => { inflight--; }; // the harness waits on this count
  const realFetch = fetch.bind(globalThis), realSend = XMLHttpRequest.prototype.send;
  const bodyRead = (r) => r.clone().arrayBuffer().then(() => r, () => r);
  globalThis.fetch = (...a) => { inflight++; return realFetch(...a).then(bodyRead).finally(landed); };
  XMLHttpRequest.prototype.send = function (...a) { inflight++; this.addEventListener('loadend', landed, { once: true }); return realSend.apply(this, a); };
  const css = '*,*::before,*::after{caret-color:transparent!important;cursor:none!important}' +
    '::-webkit-scrollbar{display:none!important}html{scrollbar-width:none!important}';
  const ARROW = '<svg width="28" height="28" viewBox="0 0 28 28"><path d="M4 2 L4 22 L9.5 17 L13 25 L16.5 23.5 L13 15.8 L20.5 15.8 Z" fill="#111" stroke="#fff" stroke-width="1.5" stroke-linejoin="round"/></svg>';
  let ov, cur, cap;
  const overlay = () => {
    if (ov) return;
    const st = document.createElement('style'); st.textContent = css; document.documentElement.append(st);
    ov = document.createElement('div');
    ov.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483647';
    cur = document.createElement('div'); cur.innerHTML = ${cfg.cursor} ? ARROW : '';
    cur.style.cssText = 'position:absolute;left:0;top:0;width:28px;height:28px;margin:-2px 0 0 -4px';
    cap = document.createElement('div');
    cap.style.cssText = 'position:absolute;left:50%;transform:translateX(-50%);width:max-content;max-width:88%;box-sizing:border-box;' +
      'padding:.3em .7em;border-radius:.3em;background:rgba(0,0,0,.75);color:#fff;text-align:center;font:600 ${captionPx}px/1.25 Helvetica,Arial,sans-serif';
    ov.append(cap, cur); document.documentElement.append(ov);
  };
  window.__cap = {
    step(dt, x, y, ripples, caption) {
      overlay(); const end = now + dt;
      for (let n = 0; n < 10000; n++) {
        let id = 0, t = null;
        for (const [k, v] of timers) if (v.at <= end && (!t || v.at < t.at)) { id = k; t = v; }
        if (!t) break;
        now = t.at; t.every ? (t.at += t.every) : timers.delete(id); run(t.fn, t.args);
      }
      now = end;
      const due = [...rafs.values()]; rafs.clear(); for (const fn of due) run(fn, [now]);
      for (const a of document.getAnimations()) {
        if (a.playState === 'running') a.currentTime = (a.currentTime || 0) + dt * (a.playbackRate || 1);
      }
      cur.style.transform = 'translate(' + x + 'px,' + y + 'px)';
      cap.textContent = caption.text; cap.style.display = caption.text ? 'block' : 'none';
      cap.style[caption.at] = '6%'; cap.style[caption.at === 'top' ? 'bottom' : 'top'] = 'auto';
      ov.querySelectorAll('.__rip').forEach((r) => r.remove());
      for (const r of ripples) {
        const d = document.createElement('div'); d.className = '__rip'; const rad = 6 + 22 * r.p;
        d.style.cssText = 'position:absolute;border-radius:50%;border:3px solid rgba(59,130,246,' + (0.85 * (1 - r.p)) + ');' +
          'left:' + (r.x - rad) + 'px;top:' + (r.y - rad) + 'px;width:' + 2 * rad + 'px;height:' + 2 * rad + 'px;box-sizing:border-box';
        ov.append(d);
      }
      return new Promise((done) => realRaf(() => realRaf(done))); // resolve after a real frame holds this state
    },
    inflight: () => inflight,
    ready: async () => { await document.fonts.ready; await Promise.all([...document.images].map((i) => i.decode().catch(() => {}))); return document.fonts.status; },
  };
})();`;

const userDir = mkdtempSync(join(tmpdir(), 'cap-chrome-'));
function horchBinary() {
  const r = spawnSync('horch', ['browser', 'binary'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
  return r.status === 0 ? r.stdout.trim() : '';
}
const chromePath = process.env.CHROME_PATH || horchBinary() || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const chromeArgs = ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${userDir}`,
  '--hide-scrollbars', '--mute-audio', '--no-first-run', '--no-default-browser-check',
  '--force-color-profile=srgb', '--font-render-hinting=none', '--disable-lcd-text',
  '--disable-features=MacAppCodeSignClone', 'about:blank'];
function onChromeLog(log, ok, chunk) {
  log.text += chunk;
  const m = log.text.match(/DevTools listening on (ws:\/\/\S+)/);
  return m && ok(m[1]);
}
function onChromeExit(fail, code) {
  fail(new Error(`chrome exited ${code}`));
}
function watchChrome(p, ok, fail) {
  p.stderr.on('data', onChromeLog.bind(null, { text: '' }, ok));
  p.on('error', fail);
  p.on('exit', onChromeExit.bind(null, fail));
  setTimeout(ok, 15000, '').unref();
}
const live = { chrome: null };
function launchChrome() {
  const p = spawn(chromePath, chromeArgs, { stdio: ['ignore', 'ignore', 'pipe'], detached: true });
  live.chrome = p;
  return { p, url: new Promise(watchChrome.bind(null, p)) };
}
function cleanupOnExit() {
  live.chrome && spawnSync('kill', ['-KILL', '--', `-${live.chrome.pid}`]);
  rmSync(userDir, { recursive: true, force: true });
}
function exitOnSignal(signal) {
  process.exit(128 + constants.signals[signal]);
}
process.on('exit', cleanupOnExit);
process.on('SIGTERM', exitOnSignal);
process.on('SIGINT', exitOnSignal);
const ACQUIRED = 'ACQUIRED\n';
function onLockData(st, ok, chunk) {
  st.out += chunk;
  return st.out.includes(ACQUIRED) && ok(st.lock);
}
function onLockError(ok, fail, e) {
  return e.code === 'ENOENT' ? ok(null) : fail(e);
}
function runUnlocked(ok, code) {
  console.error(`horch browser run-exclusive --hold exited ${code} before ACQUIRED; Chrome starts without the machine-wide lock`);
  ok(null);
}
function handleLockFailure(st, ok, fail, code) {
  return /unrecognized subcommand ['‘](?:browser|run-exclusive)['’]/.test(st.err)
    ? runUnlocked(ok, code) : fail(new Error(`horch browser run-exclusive failed (${code}): ${st.err}`));
}
function onLockExit(st, ok, fail, code) {
  return st.out.includes(ACQUIRED) || handleLockFailure(st, ok, fail, code);
}
function onLockStderr(st, chunk) {
  st.err += chunk;
}
function watchLock(lock, ok, fail) {
  const st = { lock, out: '', err: '' };
  lock.stdout.on('data', onLockData.bind(null, st, ok));
  lock.stderr.on('data', onLockStderr.bind(null, st));
  lock.on('error', onLockError.bind(null, ok, fail));
  lock.on('close', onLockExit.bind(null, st, ok, fail));
}
function acquireLock() {
  const lock = spawn('horch', ['browser', 'run-exclusive', '--hold'], { stdio: ['pipe', 'pipe', 'pipe'] });
  return new Promise(watchLock.bind(null, lock));
}
function endLock(lock) {
  lock.stdin.end();
  return lock.exitCode === null && lock.signalCode === null ? once(lock, 'exit') : undefined;
}
function releaseLock(lock) {
  return lock ? endLock(lock) : undefined;
}
function killChrome(p) {
  spawnSync('pkill', ['-KILL', '-P', String(p.pid)]);
  p.kill('SIGKILL');
}
function retryChrome(c, tries) {
  killChrome(c.p);
  return tries > 1 ? startChrome(tries - 1) : Promise.reject(new Error('chrome did not print its DevTools URL in 15 s, 3 tries'));
}
async function startChrome(tries) {
  const c = launchChrome(), url = await c.url;
  return url ? { chrome: c.p, wsUrl: url } : retryChrome(c, tries);
}
function noChrome() {
  console.error(`Chrome not found at ${chromePath}. Set CHROME_PATH or install Google Chrome.`);
  process.exit(2);
}
function chromeMissing(e) {
  return e.code === 'ENOENT' ? noChrome() : Promise.reject(e);
}
existsSync(chromePath) || noChrome();
const lock = await timed('chrome-lock', acquireLock);
const { chrome, wsUrl } = await timed('chrome-start', () => startChrome(3)).catch(chromeMissing);
const ws = new WebSocket(wsUrl);
await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = fail; });
const cdp = { ws, msgId: 0, sessionId: undefined, pending: new Map(), events: [] };
function settle(m) {
  const p = cdp.pending.get(m.id); cdp.pending.delete(m.id);
  return m.error ? p.fail(new Error(m.error.message)) : p.ok(m.result);
}
const callWith = (m, fn) => fn(m);
function dispatch(m) {
  cdp.events.forEach(callWith.bind(null, m));
}
ws.onmessage = (e) => { const m = JSON.parse(e.data); return m.id ? settle(m) : dispatch(m); };
function enqueue(method, params, ok, fail) {
  const id = ++cdp.msgId; cdp.pending.set(id, { ok, fail });
  cdp.ws.send(JSON.stringify({ id, method, params, sessionId: cdp.sessionId }));
}
const send = (method, params = {}) => new Promise(enqueue.bind(null, method, params));
function pageThrew(d) {
  throw new Error(d.exception?.description || d.text);
}
const evalValue = (r) => (r.exceptionDetails ? pageThrew(r.exceptionDetails) : r.result.value);
const evaluate = (expression) => send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }).then(evalValue);

const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
cdp.sessionId = (await send('Target.attachToTarget', { targetId, flatten: true })).sessionId;
const errors = [];
const argText = (a) => a.value ?? a.description;
const ON_EVENT = {
  'Runtime.exceptionThrown': ({ exceptionDetails: d }) => errors.push(`uncaught in page: ${d.exception?.description || d.text}`),
  'Runtime.consoleAPICalled': ({ type, args }) => type === 'error' && errors.push(`page logged an error: ${args.map(argText).join(' ')}`),
  'Fetch.requestPaused': (p) => route(p),
};
cdp.events.push((m) => ON_EVENT[m.method]?.(m.params));
const held = [];
const fulfil = ({ requestId, fx }) => {
  const body = Buffer.from(typeof fx.body === 'string' ? fx.body : JSON.stringify(fx.json ?? {})).toString('base64');
  return send('Fetch.fulfillRequest', { requestId, responseCode: fx.status ?? 200, body,
    responseHeaders: [{ name: 'Content-Type', value: fx.type ?? 'application/json' }, { name: 'Access-Control-Allow-Origin', value: '*' }] });
};
const isLocal = (url) => /^(file:|data:|about:)/.test(url) || cfg.allow.some((p) => url.startsWith(p));
const hold = ({ requestId }, fx) => held.push({ requestId, fx, at: vt + fx.delay_ms });
const passThrough = ({ requestId }) => send('Fetch.continueRequest', { requestId });
function block({ requestId, request }) {
  errors.push(`blocked live request: ${request.url}`);
  return send('Fetch.failRequest', { requestId, errorReason: 'BlockedByClient' });
}
const ROUTES = [
  [(r, fx) => fx?.delay_ms > 0, hold],
  [(r, fx) => fx, ({ requestId }, fx) => fulfil({ requestId, fx })],
  [(r) => isLocal(r.request.url), passThrough],
  [() => true, block],
];
const route = (r) => { const fx = cfg.fixtures[r.request.url]; return ROUTES.find(([when]) => when(r, fx))[1](r, fx); };
for (const d of ['Page', 'Runtime', 'Animation']) await send(`${d}.enable`);
await send('Animation.setPlaybackRate', { playbackRate: 0 });
await send('Fetch.enable', { patterns: [{ urlPattern: '*' }] });
await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: cfg.dsf, mobile: false });
await send('Emulation.setTimezoneOverride', { timezoneId: 'UTC' });
await send('Emulation.setLocaleOverride', { locale: 'en-US' });
await send('Page.addScriptToEvaluateOnNewDocument', { source: prelude });

const outMp4 = join(projectDir, 'captures', `${sceneId}.mp4`);
const ff = spawn('ffmpeg', ['-v', 'error', '-y', '-f', 'image2pipe', '-c:v', 'png', '-framerate', String(fps), '-i', '-',
  '-vsync', 'cfr', '-r', String(fps), '-c:v', 'libx264', '-preset', 'slow', '-crf', '14', '-pix_fmt', 'yuv420p', outMp4],
  { stdio: ['pipe', 'inherit', 'inherit'] });
const ffDone = new Promise((ok) => ff.on('exit', ok));

const tel = { scene_id: sceneId, fps, width: W * cfg.dsf, height: H * cfg.dsf, duration_sec: 0,
  cursor: [], clicks: [], keys: [], zoom_keyframes: [{ t_sec: 0, scale: 1, cx: 0.5, cy: 0.5, ease: 'linear' }], speed_ramps: [], captions: [] };
const NO_CAPTION = { text: '', at: 'bottom', t_sec: 0 };
let out = 0, vt = 0, owed = 0, caption = NO_CAPTION; const pos = { x: W / 2, y: H / 2 }, ripples = [];
const tNow = () => +(out / fps).toFixed(4);
const px = (v) => Math.round(v * cfg.dsf);
const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));
const heldOnly = (n) => n <= held.length;
const isDue = (d) => d.at <= vt + 1e-6;
const sendHeld = (d) => { held.splice(held.indexOf(d), 1); return fulfil(d); };
const inflightCalm = async (isCalm) => isCalm(await evaluate('__cap.inflight()'));
const retryCalm = (isCalm, tries) => pause(10).then(() => pageCalm(isCalm, tries - 1));
const pageCalm = async (isCalm, tries = 200) => (tries === 0 || (await inflightCalm(isCalm)) ? undefined : retryCalm(isCalm, tries));
const sendAll = (list) => list.reduce((chain, d) => chain.then(() => sendHeld(d)), Promise.resolve());
const settleAfter = (due) => (due.length ? pageCalm(heldOnly) : undefined);
const release = () => Promise.resolve(held.filter(isDue)).then((due) => sendAll(due).then(() => settleAfter(due)));
const ripplesNow = () => ripples.filter((r) => vt - r.t0 < 240).map((r) => ({ x: r.x, y: r.y, p: (vt - r.t0) / 240 }));
const stepPage = () => evaluate(`__cap.step(${frameMs}, ${pos.x}, ${pos.y}, ${JSON.stringify(ripplesNow())}, ${JSON.stringify(caption)})`);
const screenshot = async () => Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64');
async function advance() {
  await timed('calm', pageCalm.bind(null, heldOnly));
  vt += frameMs;
  await timed('release', release);
}
async function shoot() {
  await advance();
  await timed('step', stepPage);
  return timed('screenshot', screenshot);
}
function tooLong() {
  throw new Error(`scene is longer than timeline duration_sec ${scene.duration_sec} s`);
}
function onDrain(ok) {
  ff.stdin.once('drain', ok);
}
const drained = () => new Promise(onDrain);
async function emit(png) {
  out < totalFrames || tooLong();
  out++;
  return ff.stdin.write(png) || timed('encode-backpressure', drained);
}
async function shootOne() {
  return emit(await shoot());
}
const inOrder = (list, fn) => list.reduce((chain, x) => chain.then(() => fn(x)), Promise.resolve());
const isLoaded = async () => (await evaluate('document.readyState')) === 'complete';
const retryLoaded = (tries) => pause(25).then(waitLoaded.bind(null, tries - 1));
const waitLoaded = async (tries) => (tries === 0 || (await isLoaded()) ? undefined : retryLoaded(tries));
async function loadPage(url) {
  await send('Page.navigate', { url });
  await waitLoaded(200);
  await evaluate('__cap.ready()');
}
const easeInOut = (u) => (u < 0.5 ? 4 * u * u * u : 1 - (-2 * u + 2) ** 3 / 2);
const smooth = (u) => u * u * (3 - 2 * u);

function takeFrame() {
  const due = owed >= frameMs - 1e-6;
  owed -= due ? frameMs : 0;
  return due;
}
function holdOwed() {
  return takeFrame() ? shootOne().then(holdOwed) : undefined;
}
function control(p0, d, m, w) {
  return { x: p0.x + (m * d.dx) / 3 + d.nx * d.bow * w, y: p0.y + (m * d.dy) / 3 + d.ny * d.bow * w };
}
function bend(p0, x, y) {
  const dx = x - p0.x, dy = y - p0.y, dist = Math.hypot(dx, dy);
  return { dx, dy, dist, bow: (rand() < 0.5 ? -1 : 1) * Math.min(80, dist * 0.12), nx: dist ? -dy / dist : 0, ny: dist ? dx / dist : 0 };
}
function bowPath(x, y) {
  const p0 = { ...pos }, d = bend(p0, x, y);
  return { dist: d.dist, p0, c1: control(p0, d, 1, 1), c2: control(p0, d, 2, 0.6), p3: { x, y } };
}
function cubic(a, b, c, d, u, v) {
  return v * v * v * a + 3 * v * v * u * b + 3 * v * u * u * c + u * u * u * d;
}
function pathPoint({ p0, c1, c2, p3 }, u) {
  const v = 1 - u;
  return { x: cubic(p0.x, c1.x, c2.x, p3.x, u, v), y: cubic(p0.y, c1.y, c2.y, p3.y, u, v) };
}
const cursorNow = () => ({ t_sec: tNow(), x: px(pos.x), y: px(pos.y) });
async function moveStep(path, n, i) {
  Object.assign(pos, pathPoint(path, easeInOut(i / n)));
  await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: pos.x, y: pos.y });
  tel.cursor.push(cursorNow());
  await shootOne();
}
const stepNumber = (_, k) => k + 1;
const stepNumbers = (n) => Array.from({ length: n }, stepNumber);
function noElement(sel) {
  throw new Error(`no element ${sel}`);
}
const pressAt = (button, type) => send('Input.dispatchMouseEvent', { type, x: pos.x, y: pos.y, button, clickCount: 1 });
const cursorXY = () => ({ x: pos.x, y: pos.y });
const addRipple = () => ripples.push({ ...cursorXY(), t0: vt });
function recordClick(button) {
  tel.clicks.push({ ...cursorNow(), button });
  addRipple();
}
async function typeChar(ch) {
  await send('Input.dispatchKeyEvent', { type: 'keyDown', key: ch, text: ch });
  await send('Input.dispatchKeyEvent', { type: 'keyUp', key: ch });
  tel.keys.push({ t_sec: tNow(), key: ch });
  await h.hold(35 + 20 * rand());
}
function zoomFrom(last) {
  return tNow() > last.t_sec ? [{ ...last, t_sec: tNow(), ease: 'linear' }] : [];
}
async function termChar(ch) {
  await evaluate(`termWrite(${JSON.stringify(ch)})`);
  tel.keys.push({ t_sec: tNow(), key: ch });
  await h.hold(35 + 20 * rand());
}
const parseLine = (line) => JSON.parse(line);
const isOutput = ([, kind]) => kind === 'o';
const castEvents = (file) => readFileSync(file, 'utf8').trim().split('\n').slice(1).map(parseLine).filter(isOutput);
async function castStep(last, [t, , data]) {
  const gap = (t - last) * 1000;
  await (gap >= 500 ? h.wait(gap) : h.hold(gap));
  await h.term(data);
  return t;
}
const nextCast = (chain, e) => chain.then((last) => castStep(last, e));
const waitDone = async (w, v, frames) => (typeof w.until === 'number' ? v >= w.until - 1e-6 : frames.length && (await evaluate(w.until)));
function timedOut(w) {
  throw new Error(`wait timed out: ${w.until}`);
}
async function shootInto(frames) {
  frames.push(await shoot());
}
async function waitFrames(w, frames, v) {
  const done = await waitDone(w, v, frames);
  return done ? frames : v > w.timeoutMs ? timedOut(w) : shootInto(frames).then(waitFrames.bind(null, w, frames, v + frameMs));
}
function rampOf(D) {
  const [F, P] = D < 1 ? [2, 0.15] : D < 2 ? [3, 0.2] : [4, 0.25];
  const T = 2 * P + (D - P * (F + 1)) / F;
  return { F, P, T, N: Math.max(1, Math.round(T * fps)) };
}
function rampSpeed(r, u) {
  return 1 + (r.F - 1) * smooth(Math.min(1, u / r.P, (r.T - u) / r.P));
}
function addStep(r, cum, _, j) {
  cum.push(cum[j] + rampSpeed(r, ((j + 0.5) / r.N) * r.T));
  return cum;
}
const cumulative = (r) => Array.from({ length: r.N }).reduce(addStep.bind(null, r), [0]);
function pickFrame(frames, cum, r, c) {
  return frames[Math.min(frames.length - 1, Math.floor((c / cum[r.N]) * frames.length))];
}
async function emitRamp(frames) {
  const r = rampOf((frames.length * frameMs) / 1000), cum = cumulative(r), t0 = tNow();
  await inOrder(cum.slice(0, r.N).map(pickFrame.bind(null, frames, cum, r)), emit);
  tel.speed_ramps.push({ in_sec: t0, out_sec: tNow(), factor: r.F, pad_in_sec: r.P, pad_out_sec: r.P });
}

const captionMinSec = (text) => 1 + 0.4 * text.split(/\s+/).filter(Boolean).length;
const captionLeftMs = () => Math.max(0, captionMinSec(caption.text) - (tNow() - caption.t_sec)) * 1000;
async function endCaption() {
  await h.hold(captionLeftMs());
  Object.assign(tel.captions.at(-1), { end_sec: tNow() });
  caption = NO_CAPTION;
}
function startCaption(text, at) {
  caption = { text, at, t_sec: tNow() };
  tel.captions.push({ text, t_sec: caption.t_sec });
}

const h = {
  W, H, fps, rand,
  termUrl: pathToFileURL(join(scriptsDir, 'term.html')).href,
  async goto(url) {
    await timed('navigate', loadPage.bind(null, url));
  },
  async hold(ms) {
    owed += ms;
    await holdOwed();
  },
  async move(x, y, ms) {
    const path = bowPath(x, y);
    ms ??= Math.min(700, Math.max(400, 400 + path.dist * 0.3));
    const n = Math.max(1, Math.round(ms / frameMs));
    await inOrder(stepNumbers(n), moveStep.bind(null, path, n));
  },
  async box(sel) {
    const b = await evaluate(`(() => { const r = document.querySelector(${JSON.stringify(sel)})?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    return b || noElement(sel);
  },
  async click(sel, button = 'left') {
    const b = await h.box(sel); await h.move(b.x, b.y);
    await inOrder(['mousePressed', 'mouseReleased'], pressAt.bind(null, button));
    recordClick(button);
    await h.hold(240);
  },
  async type(text) {
    await inOrder([...text], typeChar);
  },
  async press(key) {
    const k = { Enter: [13, '\r'], Tab: [9, '\t'], Backspace: [8, ''], Escape: [27, ''] }[key];
    await send('Input.dispatchKeyEvent', { type: 'keyDown', key, code: key, windowsVirtualKeyCode: k[0], text: k[1] || undefined });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key, code: key, windowsVirtualKeyCode: k[0] });
    tel.keys.push({ t_sec: tNow(), key }); await h.hold(120);
  },
  zoom(scale, cx = 0.5, cy = 0.5, ms = 500, ease = 'cubic-bezier(0.22, 1, 0.36, 1)') {
    tel.zoom_keyframes.push(...zoomFrom(tel.zoom_keyframes.at(-1)), { t_sec: +(tNow() + ms / 1000).toFixed(4), scale, cx, cy, ease });
  },
  async zoomTo(sel, scale = 1.6) { const b = await h.box(sel); h.zoom(scale, +(b.x / W).toFixed(4), +(b.y / H).toFixed(4)); },
  async caption(text, at = 'bottom') {
    if (caption.text) await endCaption();
    if (text) startCaption(text, at);
  },
  term: (data) => evaluate(`termWrite(${JSON.stringify(data)})`),
  async termType(text) {
    await inOrder([...text], termChar);
  },
  async termCast(file) {
    await castEvents(file).reduce(nextCast, Promise.resolve(0));
  },
  async wait(msOrExpr, timeoutMs = 30000) {
    const frames = await waitFrames({ until: msOrExpr, timeoutMs }, [], 0);
    await ((frames.length * frameMs) / 1000 < 0.5 ? inOrder(frames, emit) : emitRamp(frames));
  },
};

const pidList = (out) => out.split(/\s+/).filter(Boolean);
const childPids = (pid) => pidList(spawnSync('pgrep', ['-P', String(pid)], { encoding: 'utf8' }).stdout);
const livePids = (pids) => (pids.length ? pidList(spawnSync('ps', ['-o', 'pid=', '-p', pids.join(',')], { encoding: 'utf8' }).stdout) : []);
const forceKill = (pids) => pids.length && spawnSync('kill', ['-KILL', ...pids]);
async function helpersGone(pids, tries = 500) {
  const alive = livePids(pids);
  if (!alive.length || tries === 0) return forceKill(alive);
  await pause(10);
  return helpersGone(alive, tries - 1);
}
function killMain(ok) {
  chrome.once('exit', ok); chrome.kill();
}
async function stopChrome() {
  const helpers = childPids(chrome.pid);
  await new Promise(killMain);
  await helpersGone(helpers);
}

try {
  await mod.default(h);
  while (out < totalFrames) await emit(await shoot());
} finally {
  ff.stdin.end(); const code = await timed('encode-finish', () => ffDone);
  tel.duration_sec = +(out / fps).toFixed(4);
  if (caption.text) tel.captions.at(-1).end_sec = tel.duration_sec;
  writeFileSync(join(projectDir, 'captures', `${sceneId}.json`), JSON.stringify(tel, null, 2) + '\n');
  ws.close(); await timed('chrome-exit', stopChrome); live.chrome = null; rmSync(userDir, { recursive: true, force: true });
  await releaseLock(lock);
  if (code !== 0) errors.push(`ffmpeg exited ${code}`);
}
if (errors.length) { console.error(errors.join('\n')); process.exit(1); }
console.log(`captures/${sceneId}.mp4: ${out} frames at ${fps} fps`);
if (process.argv.includes('--timings')) printTimings();

function phaseText([phase, ms]) {
  return `${phase} ${(ms / 1000).toFixed(2)} s`;
}
function printTimings() {
  const total = ((performance.now() - tStart) / 1000).toFixed(2);
  console.log(`timing ${sceneId}: total ${total} s; ${Object.entries(tm).map(phaseText).join('; ')}`);
}

async function selfTest(timings) {
  selfTest.timings = timings;
  const t0 = Date.now(), results = await runChecks(makeRunDirs());
  const passed = results.filter(Boolean).length;
  console.log(`capture self-test: ${passed} of ${results.length} checks pass in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
  return passed === results.length ? 0 : 1;
}

function makeRunDirs() {
  const dir = mkdtempSync(join(tmpdir(), 'cap-selftest-'));
  process.on('exit', rmSync.bind(null, dir, { recursive: true, force: true }));
  const dirs = [1, 2, 3].map(runDir.bind(null, dir));
  dirs.forEach(writeFixtures);
  return dirs;
}

function runDir(dir, i) {
  return join(dir, `run-${i}`);
}

async function runChecks(dirs) {
  const [main] = dirs, lock = [...(await testLockAndSignal(main)), ...(await testHorchBinary(main))];
  const failedLock = testFailedLock(main);
  const rec = testRecCast(await runAsync(main, process.execPath, recCastArgs()), main);
  const webs = testDeterminism(dirs, await inSequence(dirs, captureWeb));
  return [...lock, failedLock, ...rec, ...webs, ...(await sceneChecks(main))];
}

function testFailedLock(dir) {
  const stubs = writeStubs(dir), log = join(stubs, 'failed-log');
  writeFileSync(join(stubs, 'horch'), '#!/bin/sh\necho lock-failed >&2\nexit 1\n', { mode: 0o755 });
  writeFileSync(join(stubs, 'chrome'), '#!/bin/sh\necho chrome >> "$HORCH_STUB_LOG"\nexit 1\n', { mode: 0o755 });
  const result = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '.', 'web'], { cwd: dir, env: stubEnv(stubs, log), timeout: 2000 });
  return outcome(result.status !== 0 && !readLog(log).includes('chrome'), 'failed lock prevents Chrome launch');
}

async function sceneChecks(main) {
  const err = await captureIn(main, 'err'), term = await captureIn(main, 'term'), cap = await captureIn(main, 'cap');
  return [...testTelemetry(main), ...testPlates(main, term), ...testCaptions(main, cap),...testErrors(err), ...testMissingChrome(main)];
}

function inSequence(items, fn) {
  return items.reduce(chainResult.bind(null, fn), Promise.resolve([]));
}

async function chainResult(fn, chain, item) {
  const results = await chain;
  results.push(await fn(item));
  return results;
}

function horchStub() {
  return '#!/bin/sh\nif [ "$1 $2" = "browser binary" ]; then echo binary >> "$HORCH_STUB_LOG"; echo "$(dirname "$0")/chrome"; exit 0; fi\n' +
    'echo "lock $*" >> "$HORCH_STUB_LOG"\nsleep 1\necho acquired >> "$HORCH_STUB_LOG"\necho ACQUIRED\n' +
    'cat > /dev/null\necho released >> "$HORCH_STUB_LOG"\n';
}

function chromeStub() {
  return '#!/bin/sh\necho "chrome $$ $*" >> "$HORCH_STUB_LOG"\nexec sleep 30\n';
}

function writeStubs(dir) {
  const stubs = join(dir, 'stubs');
  mkdirSync(stubs, { recursive: true });
  writeFileSync(join(stubs, 'horch'), horchStub(), { mode: 0o755 });
  writeFileSync(join(stubs, 'chrome'), chromeStub(), { mode: 0o755 });
  return stubs;
}

function readLog(log) {
  return existsSync(log) ? readFileSync(log, 'utf8') : '';
}

async function untilLogHas(log, text, tries) {
  const found = readLog(log).includes(text);
  return found || tries === 0 ? found : delay(20).then(untilLogHas.bind(null, log, text, tries - 1));
}

function delay(ms) {
  return new Promise(waitFor.bind(null, ms));
}

function waitFor(ms, ok) {
  setTimeout(ok, ms);
}

function firstWord(line) {
  return line.split(' ')[0];
}

function processGone(pid) {
  return spawnSync('kill', ['-0', pid]).status !== 0;
}

function stubEnv(stubs, log) {
  return { ...process.env, PATH: `${stubs}:${process.env.PATH}`, CHROME_PATH: join(stubs, 'chrome'), HORCH_STUB_LOG: log };
}

function horchBinaryEnv(stubs, log) {
  const env = stubEnv(stubs, log);
  delete env.CHROME_PATH;
  return env;
}

async function terminateAfterChrome(dir, log, env) {
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), '.', 'web'], { cwd: dir, env, stdio: 'ignore' });
  const exited = once(child, 'exit');
  await untilLogHas(log, 'chrome ', 500);
  child.kill('SIGTERM');
  const [code] = await exited;
  await untilLogHas(log, 'released', 500);
  return code;
}

function lockOrder(text) {
  const order = text.trim().split('\n').map(firstWord).join(',');
  const ok = text.startsWith('lock browser run-exclusive --hold\n') && order === 'lock,acquired,chrome,released';
  return outcome(ok, `Chrome starts only after horch browser run-exclusive --hold prints ACQUIRED (order ${order})`);
}

function signalCleanup(text, code) {
  const [, pid = '0', profile = ''] = /^chrome (\d+) .*--user-data-dir=(\S+)/m.exec(text) || [];
  const ok = code === 143 && processGone(pid) && profile !== '' && !existsSync(profile);
  return outcome(ok, `SIGTERM exits 143, kills Chrome and removes its profile (exit ${code})`);
}

async function testLockAndSignal(dir) {
  const log = join(writeStubs(dir), 'log'), code = await terminateAfterChrome(dir, log, stubEnv(dirname(log), log)), text = readLog(log);
  return [lockOrder(text), signalCleanup(text, code)];
}

async function testHorchBinary(dir) {
  const stubs = writeStubs(join(dir, 'binary')), log = join(stubs, 'log');
  await terminateAfterChrome(dir, log, horchBinaryEnv(stubs, log));
  const order = readLog(log).trim().split('\n').map(firstWord).join(',');
  return [outcome(order === 'binary,lock,acquired,chrome,released', `without CHROME_PATH, Chrome is the binary that horch browser binary prints (order ${order})`)];
}

function captureWeb(dir) {
  return captureIn(dir, 'web');
}

function outcome(ok, what) {
  console.log(`${ok ? 'pass' : 'FAIL'}: ${what}`);
  return ok;
}

function runIn(dir, cmd, args) {
  const t = Date.now();
  return noteTiming(cmd, args, t, spawnSync(cmd, args, { cwd: dir, encoding: 'utf8' }));
}

function runAsync(dir, cmd, args) {
  const t = Date.now(), run = promisify(execFile)(cmd, args, { cwd: dir, encoding: 'utf8' });
  return run.then(asResult, asResult).then(noteTiming.bind(null, cmd, args, t));
}

function asResult(r) {
  return { status: r instanceof Error ? r.code ?? 1 : 0, stdout: r.stdout, stderr: r.stderr };
}

function noteTiming(cmd, args, t, r) {
  selfTest.timings && printStepTiming(cmd, args, r, Date.now() - t);
  return r;
}

function printStepTiming(cmd, args, r, ms) {
  const name = [cmd, ...args].map(baseName).join(' ').slice(0, 60);
  r.stdout.split('\n').filter(isTimingLine).forEach(printIndented);
  console.log(`timing: ${name}: ${(ms / 1000).toFixed(2)} s`);
}

function baseName(path) {
  return path.split('/').at(-1);
}

function isTimingLine(line) {
  return line.startsWith('timing ');
}

function printIndented(line) {
  console.log(`  ${line}`);
}

function captureIn(dir, id) {
  const extra = selfTest.timings ? ['--timings'] : [];
  return runAsync(dir, process.execPath, [fileURLToPath(import.meta.url), '.', id, ...extra]);
}

function exitNote(r) {
  return r.status ? `: ${r.stderr.trim()}` : '';
}

function frameHash(dir, id) {
  return runIn(dir, 'ffmpeg', ['-v', 'error', '-i', `captures/${id}.mp4`, '-f', 'framemd5', '-']).stdout.replace(/^#.*\n/gm, '');
}

function writeFixtures(dir) {
  mkdirSync(join(dir, 'app'), { recursive: true });
  mkdirSync(join(dir, 'captures/src'), { recursive: true });
  const files = fixtureFiles();
  for (const rel of Object.keys(files)) writeFileSync(join(dir, rel), files[rel]);
}

function fixtureFiles() {
  return {
    'timeline.json': fixtureTimeline(),
    'app/index.html': fixtureWebPage(),
    'app/err.html': fixtureErrPage(),
    'captures/src/web.mjs': fixtureWebTake(),
    'captures/src/term.mjs': fixtureTermTake(),
    'captures/src/err.mjs': fixtureErrTake(),
    'app/blank.html': '<!doctype html><p></p>',
    'captures/src/cap.mjs': fixtureCaptionTake(),
  };
}

function fixtureCaptionTake() {
  return `export default async (h) => {
  await h.goto(new URL('../../app/blank.html', import.meta.url).href);
  await h.caption('Before');
  await h.caption('After it', 'top');
  await h.caption('');
};`;
}

function fixtureTimeline() {
  return JSON.stringify({ meta: { fps: 30, width: 640, height: 360 }, scenes: [
      { id: 'web', kind: 'capture', duration_sec: 2.5 },
      { id: 'term', kind: 'capture', duration_sec: 1.5 },
      { id: 'cap', kind: 'capture', duration_sec: 3.5 },
      { id: 'err', kind: 'capture', duration_sec: 0.5 }] });
}

function fixtureWebPage() {
  return `<!doctype html><meta charset="utf-8">
<style>html,body{margin:0;height:100%;background:#0d1117;color:#e6edf3;font:24px/1.4 Menlo,monospace}
input,button{font:inherit}@keyframes spin{to{transform:rotate(360deg)}}
#s{width:24px;height:24px;margin:16px;background:#3fb950;animation:spin 1s linear infinite}</style>
<input id="q" size="10"> <button id="go">Go</button><div id="s"></div><p id="api"></p><p id="res"></p>
<script>
  const x = new XMLHttpRequest(); x.open('GET', 'https://api.example.test/items', false); x.send();
  document.getElementById('api').textContent = 'items: ' + JSON.parse(x.responseText).count;
  document.getElementById('go').onclick = () => fetch('https://api.example.test/slow').then((r) => r.json()).then((j) => {
    document.getElementById('res').textContent = j.n + ' ' + Math.random().toFixed(4) + ' ' + new Date().toISOString();
  });
</script>`;
}

function fixtureErrPage() {
  return '<!doctype html><p>err</p><img src="https://live.example.test/x.png"><script>console.error("boom")</script>';
}

function fixtureWebTake() {
  return `export const config = { fixtures: { 'https://api.example.test/items': { json: { count: 3 } },
  'https://api.example.test/slow': { json: { n: 7 }, delay_ms: 800 } } };
export default async (h) => {
  await h.goto(new URL('../../app/index.html', import.meta.url).href);
  await h.hold(200);
  await h.click('#q');
  await h.zoomTo('#q', 1.6);
  await h.type('ab');
  await h.click('#go');
  await h.wait('document.querySelector("#res").textContent !== ""');
  h.zoom(1);
  await h.hold(200);
};`;
}

function fixtureTermTake() {
  return `export const config = { dsf: 1, cursor: false };
export default async (h) => {
  await h.goto(h.termUrl);
  await h.term('$ ');
  await h.termType('make');
  await h.term('\\r\\n');
  await h.termCast('captures/src/term.cast');
};`;
}

function fixtureErrTake() {
  return `export default async (h) => { await h.goto(new URL('../../app/err.html', import.meta.url).href); await h.hold(100); };`;
}

function recCastArgs() {
  return [join(scriptsDir, 'rec-cast.mjs'), 'captures/src/term.cast', '--', 'sh', '-c', 'echo building; sleep 0.6; echo done'];
}

function testRecCast(rec, dir) {
  const cast = rec.status === 0 ? readFileSync(join(dir, 'captures/src/term.cast'), 'utf8') : '';
  return [outcome(cast.includes('done'), 'rec-cast.mjs records an asciicast v2 file')];
}

function testDeterminism(dirs, webs) {
  const runs = webs.map((r, i) => webRun(dirs[i], r, i + 1));
  const hashes = new Set(runs.map(hashOf));
  const frames = runs[0].hash.split('\n').length - 1;
  const same = hashes.size === 1 && frames > 0;
  return [...runs.map(okOf), outcome(same, `3 web runs give identical decoded frames (${frames} frames)`)];
}

function webRun(dir, r, i) {
  return { ok: outcome(r.status === 0, `web capture run ${i} exits 0${exitNote(r)}`), hash: frameHash(dir, 'web') };
}

function hashOf(run) {
  return run.hash;
}

function okOf(run) {
  return run.ok;
}

function testTelemetry(dir) {
  const tel = JSON.parse(readFileSync(join(dir, 'captures/web.json'), 'utf8'));
  const counts = [tel.width, tel.clicks.length, tel.keys.length, tel.speed_ramps.length];
  const ok = JSON.stringify(counts) === JSON.stringify([1280, 2, 2, 1]) && tel.zoom_keyframes.length >= 3;
  return [outcome(ok, `web telemetry: ${tel.width}x${tel.height}, ${tel.clicks.length} clicks, ${tel.keys.length} keys, ` +
    `${tel.zoom_keyframes.length} zoom keyframes, ${tel.speed_ramps.length} speed ramps`)];
}

function testPlates(dir, term) {
  const termOk = outcome(term.status === 0, `term capture exits 0${exitNote(term)}`);
  return [termOk, ...['web', 'term'].map(plateGate.bind(null, dir))];
}

function testCaptions(dir, cap) {
  const { captions } = JSON.parse(readFileSync(join(dir, 'captures/cap.json'), 'utf8'));
  const times = captions.map((c) => `${c.text} ${c.t_sec}-${c.end_sec}`).join(', ');
  const ok = cap.status === 0 && times === 'Before 0-1.4, After it 1.4-3.2';
  return [outcome(ok, `a caption stays 1 s plus 0.4 s for each word (${times}${exitNote(cap)})`), plateGate(dir, 'cap')];
}

function plateGate(dir, id) {
  const g = runIn(dir, 'python3', [join(scriptsDir, 'check_plate.py'), id]);
  return outcome(g.status === 0, `${id} plate gate: ${g.stdout.trim()}`);
}

function testMissingChrome(dir) {
  const missing = '/nonexistent/chrome-for-self-test';
  const r = spawnSync(process.execPath, [fileURLToPath(import.meta.url), '.', 'web'], { cwd: dir, encoding: 'utf8', env: { ...process.env, CHROME_PATH: missing } });
  const ok = r.status === 2 && r.stderr.trim() === `Chrome not found at ${missing}. Set CHROME_PATH or install Google Chrome.`;
  return [outcome(ok, `a missing Chrome binary exits 2 with a clear message (exit ${r.status})`)];
}

function testErrors(err) {
  const ok = err.status === 1 && err.stderr.includes('page logged an error: boom') && err.stderr.includes('blocked live request');
  return [outcome(ok, `console.error and a live request make the capture exit 1 (exit ${err.status})`)];
}
