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
  { teammate: 'antigravity', agent: 'antigravity', model: 'gemini-3.8-flash', pool: 'google', kind: 'worker' },
  { teammate: 'local-pi', agent: 'pi', model: 'seed-unpriced-model', pool: 'local', kind: 'worker' }
];
const OUTCOMES = ['spawned', 'spawned', 'spawned', 'spawned', 'substituted', 'refused', 'launch_failed'];

const iso = time => new Date(time).toISOString().replace(/\.\d{3}Z$/, 'Z');
const day = time => iso(time).slice(0, 10);
const month = time => iso(time).slice(0, 7);
const utcMidnight = time => Math.floor(time / DAY) * DAY;

function random(seed) {
  let value = seed;
  return () => {
    value = (Math.imul(value, 1664525) + 1013904223) >>> 0;
    return value / 4294967296;
  };
}

const pickFrom = next => values => values[Math.floor(next() * values.length)];

function prepare(dir) {
  if (existsSync(dir) && readdirSync(dir).length) throw new Error(`${dir} is not empty`);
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

const priced = (member, tokens) => member.model === 'seed-unpriced-model' ? null : Number(((tokens.cache_read * 0.3 + tokens.output * 15 + tokens.input * 3) / 1e6).toFixed(6));

function sessionPlan(next, index, start, end) {
  const pick = pickFrom(next);
  const member = index % 9 === 0 ? ROSTER[0] : pick(ROSTER.slice(1));
  const at = Math.min(end - MINUTE, start + Math.floor(next() * (end - start)));
  const project = next() < 0.6 ? 0 : pick([1, 2]);
  return { member, at, minutes: 5 + Math.floor(next() * 85), project, phase: pick(PHASES), id: `seed-${index}` };
}

function record(plan, status, finished) {
  const { member, at, project, phase, id } = plan;
  return {
    record_id: id,
    session_id: `session-${id}`,
    agent: member.agent,
    tier: member.teammate,
    model: member.model,
    effort: 'medium',
    phase,
    role: member.kind === 'orchestrator' ? 'orchestrator' : `${member.teammate}-${(Number(id.split('-')[1]) % 4) + 1}`,
    status,
    task: `Seeded task for ${member.teammate}`,
    history: [{ at: iso(at), event: 'spawned', text: 'seeded' }],
    created_at: iso(at),
    updated_at: iso(finished),
    ...(member.kind === 'orchestrator' ? { kind: 'orchestrator' } : {}),
    project: PROJECTS[project],
    plan: `${RUNS[project]}-plan`,
    run: RUNS[project],
    task_id: `T-${1 + (Number(id.split('-')[1]) % 30)}`,
    ...(status === 'working' ? {} : { finished_at: iso(finished) })
  };
}

function eventsFor(next, plan, row, end) {
  const count = 3 + Math.floor(next() * 6);
  const span = Math.max(MINUTE, end - plan.at);
  return Array.from({ length: count }, (_, i) => {
    const tokens = tokensFor(next, 2000 + Math.floor(next() * 6000));
    return {
      ts: iso(plan.at + Math.floor(span * (i + 1) / (count + 1))),
      project: row.project,
      record_id: row.record_id,
      session_id: row.session_id,
      event_id: `${row.record_id}-e${i}`,
      role: row.role,
      teammate: plan.member.teammate,
      via: null,
      kind: plan.member.kind,
      agent: plan.member.agent,
      model: plan.member.model,
      effort: row.effort,
      phase: row.phase,
      plan: row.plan,
      subagent: i === count - 1 && next() < 0.2,
      delta: false,
      idle: next() < 0.05,
      tokens,
      cost_usd: priced(plan.member, tokens),
      run: row.run
    };
  });
}

function invocationFor(plan, row, outcome) {
  const launched = outcome === 'spawned' || outcome === 'substituted';
  const ranAs = { spawned: plan.member.teammate, substituted: 'codex-sol' }[outcome] ?? null;
  return {
    ts: iso(plan.at),
    invocation_id: `inv-${plan.id}`,
    project: row.project,
    workspace: 'wSeed',
    requested: plan.member.teammate,
    ran_as: ranAs,
    outcome,
    reason: { spawned: 'eligible pool', substituted: 'claude 7d 79%', refused: 'quota guard: claude exhausted', launch_failed: 'pane startup timed out' }[outcome],
    agent: plan.member.agent,
    model: plan.member.model,
    effort: 'medium',
    phase: row.phase,
    pool: plan.member.pool,
    pool_state: outcome === 'refused' ? 'exhausted' : 'ok',
    ran_pool: launched ? plan.member.pool : null,
    mode: 'fresh',
    replaces: null,
    run: row.run,
    task: row.task_id,
    record_id: launched ? row.record_id : null,
    role: launched ? row.role : null,
    by: plan.member.kind === 'orchestrator' ? 'operator' : 'orchestrator',
    flags: [],
    launch_ms: launched ? 400 + Math.floor(plan.minutes * 31) : null
  };
}

function history(next, now) {
  const start = utcMidnight(now) - (DAYS - 1) * DAY;
  const plans = Array.from({ length: DAYS * 8 }, (_, i) => sessionPlan(next, i, start, now - 2 * HOUR));
  const live = Array.from({ length: 4 }, (_, i) => sessionPlan(next, DAYS * 8 + i, now - HOUR, now - 5 * MINUTE));
  return { plans, live };
}

function closedSession(next, now, plan, i) {
  const outcome = OUTCOMES[i % OUTCOMES.length];
  const finished = Math.min(now - MINUTE, plan.at + plan.minutes * MINUTE);
  const row = record(plan, i % 6 === 0 ? 'failed' : 'done', finished);
  const launched = outcome === 'spawned' || outcome === 'substituted';
  const shaped = outcome === 'substituted' ? { ...row, via: 'codex-sol', substitution_reason: 'claude 7d 79%' } : row;
  return { row: launched ? shaped : null, events: launched ? eventsFor(next, plan, shaped, finished) : [], invocation: invocationFor(plan, row, outcome) };
}

function liveSession(next, now, plan) {
  const row = record(plan, 'working', now);
  return { row, events: eventsFor(next, plan, row, now), invocation: invocationFor(plan, row, 'spawned') };
}

function byKey(items, key) {
  const groups = new Map();
  for (const item of items) groups.set(key(item), [...(groups.get(key(item)) ?? []), item]);
  return groups;
}

const lines = items => items.map(item => JSON.stringify(item)).join('\n') + '\n';

function writeGrouped(dir, items, name) {
  for (const [stamp, group] of byKey(items, name.key)) writeFileSync(join(dir, 'telemetry', name.file(stamp)), lines(group));
}

const window = (name, minutes, used, resetsAt, scope = null) => ({ name, minutes, scope_model: scope, used, resets_at: iso(resetsAt) });

function quota(now) {
  const observed = iso(now - 30 * MINUTE);
  return {
    schema: 1,
    written_at: observed,
    pools: {
      claude: { state: 'tight', observed_at: observed, source: 'get_usage', windows: [window('5h', 300, 0.22, now + 3 * HOUR), window('7d', 10080, 0.79, now + 3 * DAY), window('7d', 10080, 0.87, now + 3 * DAY, 'fable')] },
      codex: { state: 'ok', observed_at: observed, source: 'app-server', windows: [window('7d', 10080, 0.01, now + 5 * DAY)] },
      google: { state: 'ok', observed_at: observed, source: 'rollout', windows: [window('5h', 300, 0, now + 4 * HOUR, 'gemini')] },
      'opencode-zen': { state: 'ok', observed_at: observed, no_signal: true, reason: 'public work only', windows: [] },
      local: { state: 'broken', observed_at: observed, error: 'pi --version exited 1', windows: [] }
    }
  };
}

const historyEntry = (ts, used, extra = {}) => ({
  ts: iso(ts), pool: 'claude', window: '7d', minutes: 10080, scope_model: null, used, resets_at: null,
  state: used > 0.75 ? 'tight' : 'ok', source: 'get_usage', action: null, note: null, ...extra
});

function quotaHistory(now) {
  const probes = Array.from({ length: 28 }, (_, i) => historyEntry(now - (4 * DAY) + i * 3 * HOUR, Number((0.2 + i * 0.021).toFixed(3))));
  const manual = historyEntry(now - 20 * MINUTE, 0.85, { source: 'manual', action: 'set', note: 'settings page shows 85%' });
  return [...probes, manual];
}

function overrides(now) {
  return {
    schema: 1,
    overrides: [{ pool: 'codex', window: '7d', minutes: 10080, scope_model: null, used: 0.5, resets_at: iso(now + 5 * DAY), set_at: iso(now - 10 * MINUTE), hold: 'pinned', note: 'seeded override' }],
    state_overrides: []
  };
}

function writeJson(path, value) {
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

export function seed(dir, now = Math.floor(Date.now() / MINUTE) * MINUTE) {
  prepare(dir);
  const next = random(42);
  const { plans, live } = history(next, now);
  const sessions = [...plans.map((plan, i) => closedSession(next, now, plan, i)), ...live.map(plan => liveSession(next, now, plan))];
  const events = sessions.flatMap(session => session.events).sort((a, b) => a.ts.localeCompare(b.ts));
  const invocations = sessions.map(session => session.invocation).sort((a, b) => a.ts.localeCompare(b.ts));
  writeJson(join(dir, 'seed-workspace.json'), sessions.map(session => session.row).filter(Boolean));
  writeGrouped(dir, events, { key: event => event.ts.slice(0, 10), file: stamp => `events-${stamp}.jsonl` });
  writeGrouped(dir, invocations, { key: row => row.ts.slice(0, 7), file: stamp => `invocations-${stamp}.jsonl` });
  writeGrouped(dir, quotaHistory(now), { key: row => row.ts.slice(0, 7), file: stamp => `quota-history-${stamp}.jsonl` });
  writeJson(join(dir, 'telemetry', 'invocations-backfill.json'), { schema: 1, completed_at: iso(now), complete_since: iso(utcMidnight(now) - 20 * DAY), rows: 0 });
  writeJson(join(dir, 'telemetry', 'quota.json'), quota(now));
  writeJson(join(dir, 'telemetry', 'quota-overrides.json'), overrides(now));
  return { events: events.length, invocations: invocations.length, sessions: sessions.length, from: day(now - (DAYS - 1) * DAY), month: month(now) };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dir = process.argv[2];
  if (!dir) {
    console.error('usage: node crates/horch/ui-tests/seed.mjs <empty state dir>');
    process.exit(2);
  }
  console.log(JSON.stringify(seed(dir)));
}
