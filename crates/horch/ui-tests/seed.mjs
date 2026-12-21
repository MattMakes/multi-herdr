import { existsSync, mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const MINUTE = 60000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const DAYS = 35;
const PROJECTS = ['/Users/seed/repo/multi-herdr', '/Users/seed/games/miner', '/Users/seed/infra'];
const RUNS = ['telemetry-ui', 'miner-levels', 'infra-dns'];
const PHASES = ['research', 'plan', 'implementation', 'validation'];
const ROSTER = [
  { teammate: 'orchestrator', agent: 'claude', model: 'claude-opus-5-5', pool: 'claude', kind: 'orchestrator' },
  { teammate: 'opus', agent: 'claude', model: 'claude-opus-5-5', pool: 'claude', kind: 'worker' },
  { teammate: 'sonnet', agent: 'claude', model: 'claude-sonnet-5-5', pool: 'claude', kind: 'worker' },
  { teammate: 'frontend-developer', agent: 'claude', model: 'claude-sonnet-5-5', pool: 'claude', kind: 'worker' },
  { teammate: 'codex-sol', agent: 'codex', model: 'gpt-6.2-sol', pool: 'codex', kind: 'worker' },
  { teammate: 'codex-terra', agent: 'codex', model: 'gpt-6.2-terra', pool: 'codex', kind: 'worker' },
  { teammate: 'antigravity', agent: 'antigravity', model: 'gemini-4-hydrogen-medium', pool: 'google', kind: 'worker' },
  { teammate: 'local-pi', agent: 'pi', model: 'seed-unpriced-model', pool: 'local', kind: 'worker' }
];
const OUTCOMES = ['spawned', 'spawned', 'spawned', 'spawned', 'substituted', 'refused', 'launch_failed'];
const LAUNCHED = new Set(['spawned', 'substituted']);
const REASONS = { spawned: 'eligible pool', substituted: 'claude 7d 79%', refused: 'quota guard: claude exhausted', launch_failed: 'pane startup timed out' };

const iso = time => new Date(time).toISOString().replace(/\.\d{3}Z$/, 'Z');
const day = time => iso(time).slice(0, 10);
const month = time => iso(time).slice(0, 7);
const utcMidnight = time => Math.floor(time / DAY) * DAY;
const currentMinute = () => Math.floor(Date.now() / MINUTE) * MINUTE;

const step = state => (state.value = (Math.imul(state.value, 1664525) + 1013904223) >>> 0) / 4294967296;
const stepper = state => () => step(state);
const random = seed => stepper({ value: seed });

const pickFrom = next => values => values[Math.floor(next() * values.length)];

const isFilled = dir => existsSync(dir) && readdirSync(dir).length > 0;

function refuse(dir) {
  throw new Error(`${dir} is not empty`);
}

function prepare(dir) {
  isFilled(dir) && refuse(dir);
  mkdirSync(join(dir, 'telemetry'), { recursive: true });
}

const tokensFor = (next, size) => ({
  input: Math.round(size * 0.05),
  cache_write_5m: Math.round(size * 0.02),
  cache_write_1h: Math.round(size * 0.08),
  cache_read: Math.round(size * (7 + 3 * next())),
  output: Math.round(size * (0.1 + 0.2 * next())),
  reasoning: Math.round(size * 0.03)
});

const listPrice = tokens => Number(((tokens.cache_read * 0.3 + tokens.output * 15 + tokens.input * 3) / 1e6).toFixed(6));
const priced = (member, tokens) => member.model === 'seed-unpriced-model' ? null : listPrice(tokens);

const memberFor = (next, index) => index % 9 === 0 ? ROSTER[0] : pickFrom(next)(ROSTER.slice(1));
const timeIn = (next, start, end) => Math.min(end - MINUTE, start + Math.floor(next() * (end - start)));
const projectFor = next => next() < 0.6 ? 0 : pickFrom(next)([1, 2]);
const minutesFor = next => 5 + Math.floor(next() * 85);

const sessionPlan = (next, index, start, end) => ({
  member: memberFor(next, index),
  at: timeIn(next, start, end),
  project: projectFor(next),
  minutes: minutesFor(next),
  phase: pickFrom(next)(PHASES),
  id: `seed-${index}`
});

const seqOf = id => Number(id.split('-')[1]);
const isOrchestrator = member => member.kind === 'orchestrator';
const roleFor = (member, id) => isOrchestrator(member) ? 'orchestrator' : `${member.teammate}-${(seqOf(id) % 4) + 1}`;
const kindField = member => isOrchestrator(member) ? { kind: 'orchestrator' } : {};
const finishField = (status, finished) => status === 'working' ? {} : { finished_at: iso(finished) };

const agentFields = (member, id) => ({
  agent: member.agent, tier: member.teammate, model: member.model, effort: 'medium', role: roleFor(member, id), ...kindField(member)
});

const runFields = (project, id) => ({
  project: PROJECTS[project], plan: `${RUNS[project]}-plan`, run: RUNS[project], task_id: `T-${1 + (seqOf(id) % 30)}`
});

const timeFields = (at, status, finished) => ({
  history: [{ at: iso(at), event: 'spawned', text: 'seeded' }], created_at: iso(at), updated_at: iso(finished), ...finishField(status, finished)
});

const recordHead = (plan, status) => ({
  record_id: plan.id, session_id: `session-${plan.id}`, phase: plan.phase, status, task: `Seeded task for ${plan.member.teammate}`
});

const record = (plan, status, finished) => ({
  ...recordHead(plan, status), ...agentFields(plan.member, plan.id), ...runFields(plan.project, plan.id), ...timeFields(plan.at, status, finished)
});

const eventCount = next => 3 + Math.floor(next() * 6);
const spanTo = (plan, end) => Math.max(MINUTE, end - plan.at);
const eventSize = next => 2000 + Math.floor(next() * 6000);
const eventStamp = (ctx, i) => iso(ctx.plan.at + Math.floor(ctx.span * (i + 1) / (ctx.count + 1)));
const usage = (member, tokens) => ({ tokens, cost_usd: priced(member, tokens) });

const rowFields = row => ({
  project: row.project, record_id: row.record_id, session_id: row.session_id, role: row.role,
  effort: row.effort, phase: row.phase, plan: row.plan, run: row.run
});

const memberFields = member => ({ teammate: member.teammate, kind: member.kind, agent: member.agent, model: member.model });
const eventFlags = (ctx, i) => ({ via: null, subagent: i === ctx.count - 1 && ctx.next() < 0.2, delta: false, idle: ctx.next() < 0.05 });

const eventAt = (ctx, i) => ({
  ts: eventStamp(ctx, i),
  event_id: `${ctx.row.record_id}-e${i}`,
  ...usage(ctx.plan.member, tokensFor(ctx.next, eventSize(ctx.next))),
  ...rowFields(ctx.row),
  ...memberFields(ctx.plan.member),
  ...eventFlags(ctx, i)
});

const eventContext = (next, plan, row, end) => ({ next, plan, row, count: eventCount(next), span: spanTo(plan, end) });
const eventList = ctx => Array.from({ length: ctx.count }, (_, i) => eventAt(ctx, i));
const eventsFor = (next, plan, row, end) => eventList(eventContext(next, plan, row, end));

const ranAsFor = (plan, outcome) => ({ spawned: plan.member.teammate, substituted: 'codex-sol' }[outcome] ?? null);
const poolStateFor = outcome => outcome === 'refused' ? 'exhausted' : 'ok';
const requesterFor = member => isOrchestrator(member) ? 'operator' : 'orchestrator';
const NOT_STARTED = { ran_pool: null, record_id: null, role: null, launch_ms: null };
const started = (plan, row) => ({ ran_pool: plan.member.pool, record_id: row.record_id, role: row.role, launch_ms: 400 + Math.floor(plan.minutes * 31) });
const launchFields = (plan, row, outcome) => LAUNCHED.has(outcome) ? started(plan, row) : NOT_STARTED;

const requestFields = (plan, outcome) => ({
  requested: plan.member.teammate, ran_as: ranAsFor(plan, outcome), outcome, reason: REASONS[outcome],
  pool_state: poolStateFor(outcome), by: requesterFor(plan.member)
});

const invocationHead = (plan, row) => ({
  ts: iso(plan.at), invocation_id: `inv-${plan.id}`, project: row.project, workspace: 'wSeed', effort: 'medium',
  phase: row.phase, mode: 'fresh', replaces: null, run: row.run, task: row.task_id, flags: []
});

const invocationFor = (plan, row, outcome) => ({
  ...invocationHead(plan, row),
  agent: plan.member.agent, model: plan.member.model, pool: plan.member.pool,
  ...requestFields(plan, outcome),
  ...launchFields(plan, row, outcome)
});

const planRange = (next, count, offset, [start, end]) => Array.from({ length: count }, (_, i) => sessionPlan(next, offset + i, start, end));
const pastWindow = now => [utcMidnight(now) - (DAYS - 1) * DAY, now - 2 * HOUR];
const liveWindow = now => [now - HOUR, now - 5 * MINUTE];
const history = (next, now) => ({ plans: planRange(next, DAYS * 8, 0, pastWindow(now)), live: planRange(next, 4, DAYS * 8, liveWindow(now)) });

const substituted = row => ({ ...row, via: 'codex-sol', substitution_reason: 'claude 7d 79%' });
const shapeRow = (row, outcome) => outcome === 'substituted' ? substituted(row) : row;
const finishTime = (now, plan) => Math.min(now - MINUTE, plan.at + plan.minutes * MINUTE);
const closedStatus = i => i % 6 === 0 ? 'failed' : 'done';
const NO_LAUNCH = Object.freeze({ row: null, events: [] });

const launchedSession = (ctx, row) => ({ row, events: eventsFor(ctx.next, ctx.plan, row, ctx.finished) });
const sessionBody = (ctx, row) => LAUNCHED.has(ctx.outcome) ? launchedSession(ctx, shapeRow(row, ctx.outcome)) : NO_LAUNCH;
const closedFrom = (ctx, row) => ({ ...sessionBody(ctx, row), invocation: invocationFor(ctx.plan, row, ctx.outcome) });
const closedRecord = ctx => record(ctx.plan, closedStatus(ctx.index), ctx.finished);
const closedFor = ctx => closedFrom(ctx, closedRecord(ctx));

const closedContext = (next, now, plan, index) => ({
  next, plan, index, outcome: OUTCOMES[index % OUTCOMES.length], finished: finishTime(now, plan)
});

const closedSession = (next, now) => (plan, index) => closedFor(closedContext(next, now, plan, index));
const liveFrom = (next, now, plan, row) => ({ row, events: eventsFor(next, plan, row, now), invocation: invocationFor(plan, row, 'spawned') });
const liveSession = (next, now) => plan => liveFrom(next, now, plan, record(plan, 'working', now));

const addTo = key => (groups, item) => groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
const byKey = (items, key) => items.reduce(addTo(key), new Map());
const lines = items => items.map(item => JSON.stringify(item)).join('\n') + '\n';
const telemetryPath = (dir, name) => join(dir, 'telemetry', name);
const writeGroup = (dir, name) => ([stamp, group]) => writeFileSync(telemetryPath(dir, name.file(stamp)), lines(group));
const writeGrouped = (dir, items, name) => [...byKey(items, name.key)].forEach(writeGroup(dir, name));

const dayKey = row => row.ts.slice(0, 10);
const monthKey = row => row.ts.slice(0, 7);
const LOG_FILES = {
  events: { key: dayKey, file: stamp => `events-${stamp}.jsonl` },
  invocations: { key: monthKey, file: stamp => `invocations-${stamp}.jsonl` },
  history: { key: monthKey, file: stamp => `quota-history-${stamp}.jsonl` }
};

const window = (name, minutes, used, resetsAt, scope = null) => ({ name, minutes, scope_model: scope, used, resets_at: iso(resetsAt) });

const claudeWindows = now => [window('5h', 300, 0.22, now + 3 * HOUR), window('7d', 10080, 0.79, now + 3 * DAY), window('7d', 10080, 0.87, now + 3 * DAY, 'fable')];

const POOLS = {
  claude: now => ({ state: 'tight', source: 'get_usage', windows: claudeWindows(now) }),
  codex: now => ({ state: 'ok', source: 'app-server', windows: [window('7d', 10080, 0.01, now + 5 * DAY)] }),
  google: now => ({ state: 'ok', source: 'rollout', windows: [window('5h', 300, 0, now + 4 * HOUR, 'gemini')] }),
  'opencode-zen': () => ({ state: 'ok', no_signal: true, reason: 'public work only', windows: [] }),
  local: () => ({ state: 'broken', error: 'pi --version exited 1', windows: [] })
};

const buildPool = (now, observed) => ([name, build]) => [name, { ...build(now), observed_at: observed }];
const quotaPools = (now, observed) => Object.fromEntries(Object.entries(POOLS).map(buildPool(now, observed)));
const quotaAt = (now, observed) => ({ schema: 1, written_at: observed, pools: quotaPools(now, observed) });
const quota = now => quotaAt(now, iso(now - 30 * MINUTE));

const historyEntry = (ts, used, extra = {}) => ({
  ts: iso(ts), pool: 'claude', window: '7d', minutes: 10080, scope_model: null, used, resets_at: null,
  state: used > 0.75 ? 'tight' : 'ok', source: 'get_usage', action: null, note: null, ...extra
});

const probeUse = i => Number((0.2 + i * 0.021).toFixed(3));
const probeEntry = now => (_, i) => historyEntry(now - (4 * DAY) + i * 3 * HOUR, probeUse(i));
const manualEntry = now => historyEntry(now - 20 * MINUTE, 0.85, { source: 'manual', action: 'set', note: 'settings page shows 85%' });
const quotaHistory = now => [...Array.from({ length: 28 }, probeEntry(now)), manualEntry(now)];

const pinnedOverride = now => ({
  pool: 'codex', window: '7d', minutes: 10080, scope_model: null, used: 0.5,
  resets_at: iso(now + 5 * DAY), set_at: iso(now - 10 * MINUTE), hold: 'pinned', note: 'seeded override'
});

const overrides = now => ({ schema: 1, overrides: [pinnedOverride(now)], state_overrides: [] });
const backfill = now => ({ schema: 1, completed_at: iso(now), complete_since: iso(utcMidnight(now) - 20 * DAY), rows: 0 });

function writeJson(path, value) {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

const byTs = (a, b) => a.ts.localeCompare(b.ts);
const eventsOf = session => session.events;
const invocationOf = session => session.invocation;
const rowOf = session => session.row;

const allSessions = (next, now, { plans, live }) => [...plans.map(closedSession(next, now)), ...live.map(liveSession(next, now))];
const collect = sessions => ({ sessions, events: sessions.flatMap(eventsOf).sort(byTs), invocations: sessions.map(invocationOf).sort(byTs) });
const buildData = (next, now) => collect(allSessions(next, now, history(next, now)));

function writeLogs(dir, now, data) {
  writeGrouped(dir, data.events, LOG_FILES.events);
  writeGrouped(dir, data.invocations, LOG_FILES.invocations);
  writeGrouped(dir, quotaHistory(now), LOG_FILES.history);
}

function writeState(dir, now, data) {
  writeJson(join(dir, 'seed-workspace.json'), data.sessions.map(rowOf).filter(Boolean));
  writeJson(telemetryPath(dir, 'invocations-backfill.json'), backfill(now));
  writeJson(telemetryPath(dir, 'quota.json'), quota(now));
  writeJson(telemetryPath(dir, 'quota-overrides.json'), overrides(now));
}

const summary = (now, data) => ({
  events: data.events.length, invocations: data.invocations.length, sessions: data.sessions.length,
  from: day(now - (DAYS - 1) * DAY), month: month(now)
});

export function seed(dir, now = currentMinute()) {
  prepare(dir);
  const data = buildData(random(42), now);
  writeLogs(dir, now, data);
  writeState(dir, now, data);
  return summary(now, data);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2];
  if (!dir) {
    console.error('usage: node crates/horch/ui-tests/seed.mjs <empty state dir>');
    process.exit(2);
  }
  console.log(JSON.stringify(seed(dir)));
}
