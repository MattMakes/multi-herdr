use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use crate::clock::civil::{DateTime, Duration, Utc};
use anyhow::{ensure, Result};
use serde::Serialize;

use super::{
    select, session_minutes, EventKey, Filter, QueryKey, SortDir, TimeRange, TimeWindow,
    DEFAULT_LIMIT, MAX_LIMIT,
};
use crate::clock;
use crate::execution::legacy::Record;
use crate::execution::records::IDLE_TASK;
use crate::execution::ExecutionStatus;
use crate::routing::quota::QuotaView;
use crate::telemetry::context::CompactionMark;
use crate::telemetry::invocations::Invocation;
use crate::telemetry::store::Table;
use crate::telemetry::{plan_slug, Event, TokenClasses};

const TASK_HEAD_CHARS: usize = 60;
const IDLE_AFTER_MIN: i64 = 10;
const RATE_MIN: i64 = 5;

words!(SessionSort, "sort", {
    StartedAt => "started_at",
    Cost => "cost",
    Tokens => "tokens",
    Fresh => "fresh",
    CacheRead => "cache_read",
    Output => "output",
    Minutes => "minutes",
    Teammate => "teammate",
    Role => "role",
    Project => "project",
    Model => "model",
    Phase => "phase",
    Run => "run",
    State => "state",
});

#[derive(Debug, Clone, PartialEq)]
pub struct SessionsQuery {
    pub range: TimeRange,
    pub filter: Filter<EventKey>,
    pub q: Option<String>,
    pub live_only: bool,
    pub sort: SessionSort,
    pub dir: SortDir,
    pub limit: usize,
    pub offset: usize,
}

impl Default for SessionsQuery {
    fn default() -> Self {
        SessionsQuery {
            range: TimeRange::default(),
            filter: Filter::default(),
            q: None,
            live_only: false,
            sort: SessionSort::StartedAt,
            dir: SortDir::Desc,
            limit: DEFAULT_LIMIT,
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub record_id: String,
    pub session_id: Option<String>,
    pub role: String,
    pub teammate: String,
    pub via: Option<String>,
    pub substitution_reason: Option<String>,
    pub kind: String,
    pub agent: String,
    pub model: String,
    pub effort: Option<String>,
    pub phase: Option<String>,
    pub plan: Option<String>,
    pub run: Option<String>,
    pub task_id: Option<String>,
    pub task_head: String,
    pub project: Option<String>,
    pub pool: String,
    pub pool_state: String,
    pub status: String,
    pub live: bool,
    pub idle: bool,
    pub done: bool,
    pub started_at: String,
    pub updated_at: String,
    pub finished_at: Option<String>,
    pub minutes: Option<f64>,
    pub tokens: TokenClasses,
    pub fresh: u64,
    pub cost_usd: f64,
    pub unpriced_events: u64,
    pub rate_tokens_per_min: f64,
    pub rate_usd_per_hour: f64,
    pub last_event_at: Option<String>,
    pub invocation_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionsResponse {
    pub from: String,
    pub to: String,
    pub total: usize,
    pub live_count: usize,
    pub limit: usize,
    pub offset: usize,
    pub rows: Vec<SessionSummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionTurn {
    pub index: usize,
    pub ts: String,
    pub event_id: String,
    pub model: String,
    pub subagent: bool,
    pub delta: bool,
    pub tokens: TokenClasses,
    pub cost_usd: Option<f64>,
    pub cumulative_cost_usd: f64,
    pub context_tokens: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionContext {
    pub current_tokens: Option<u64>,
    pub threshold: Option<u64>,
    pub window: Option<u64>,
    pub provisional: bool,
    pub pending: bool,
    pub compactions: Vec<CompactionMark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskMeta {
    pub run: Option<String>,
    pub task_id: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetail {
    pub session: SessionSummary,
    pub invocation: Option<Invocation>,
    pub task: Option<TaskMeta>,
    pub turns: Vec<SessionTurn>,
    pub context: Option<SessionContext>,
}

struct Clocks {
    now: DateTime<Utc>,
    rate_since: String,
    idle_before: String,
}

impl Clocks {
    fn new(now: DateTime<Utc>) -> Clocks {
        Clocks {
            now,
            rate_since: clock::stamp(now - Duration::minutes(RATE_MIN)),
            idle_before: clock::stamp(now - Duration::minutes(IDLE_AFTER_MIN)),
        }
    }
}

#[derive(Default)]
struct Usage<'e> {
    tokens: TokenClasses,
    cost: f64,
    unpriced: u64,
    last: Option<&'e str>,
    recent_tokens: u64,
    recent_cost: f64,
}

impl<'e> Usage<'e> {
    fn add(&mut self, ts: &'e str, tokens: &TokenClasses, cost: Option<f64>, clocks: &Clocks) {
        self.tokens.add(tokens);
        self.unpriced += u64::from(cost.is_none());
        self.last = self.last.max(Some(ts));
        let cost = cost.unwrap_or(0.0);
        self.cost += cost;
        if ts >= clocks.rate_since.as_str() {
            self.recent_tokens += tokens.total();
            self.recent_cost += cost;
        }
    }
}

fn usage_by_record<'t>(table: &'t Table, clocks: &Clocks) -> HashMap<&'t str, Usage<'t>> {
    let mut ids: HashMap<u32, Usage> = HashMap::new();
    for e in &table.kept {
        let record = table.rows[e.row as usize].record;
        let usage = ids.entry(record).or_default();
        usage.add(&e.ts, &e.tokens, e.cost, clocks);
    }
    ids.into_iter()
        .map(|(id, usage)| (&*table.names.names[id as usize], usage))
        .collect()
}

pub fn invocations_by_record(invocations: &[Invocation]) -> HashMap<&str, &Invocation> {
    let mut latest: HashMap<&str, &Invocation> = HashMap::new();
    for row in invocations {
        let Some(record) = row.record_id.as_deref() else {
            continue;
        };
        let kept = latest.entry(record).or_insert(row);
        if row.ts > kept.ts {
            *kept = row;
        }
    }
    latest
}

pub fn session_span(
    record: &Record,
    last_event: Option<&str>,
    now: DateTime<Utc>,
) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let start = clock::parse(&record.created_at)?;
    let minutes = session_minutes(record, last_event, now).unwrap_or(0.0);
    Some((
        start,
        start + Duration::seconds((minutes * 60.0).round() as i64),
    ))
}

fn overlaps(window: TimeWindow, start: DateTime<Utc>, end: DateTime<Utc>) -> bool {
    start < window.to && (end > window.from || start >= window.from)
}

fn status_word(status: &ExecutionStatus) -> &'static str {
    match status {
        ExecutionStatus::Planned => "planned",
        ExecutionStatus::Starting | ExecutionStatus::Running => "working",
        ExecutionStatus::Done => "done",
        ExecutionStatus::Failed { .. } | ExecutionStatus::LaunchFailed { .. } => "failed",
    }
}

fn summary(
    r: &Record,
    usage: &Usage,
    invocation: Option<&Invocation>,
    quota: &QuotaView,
    clocks: &Clocks,
) -> SessionSummary {
    let status = r.execution_status();
    let live = status.is_live();
    let quiet = usage.last.is_none_or(|l| l < clocks.idle_before.as_str());
    let assessment = quota.assess(&r.agent, &r.model);
    SessionSummary {
        record_id: r.record_id.clone(),
        session_id: r.session_id.clone(),
        role: r.role.clone(),
        teammate: r.tier.clone(),
        via: r.via.clone(),
        substitution_reason: r.substitution_reason.clone(),
        kind: r.kind.clone(),
        agent: r.agent.clone(),
        model: r.model.clone(),
        effort: r.effort.clone(),
        phase: r.phase.map(|p| p.to_string()),
        plan: r.plan.clone().or_else(|| plan_slug(&r.task)),
        run: r.run.clone(),
        task_id: r.task_id.clone(),
        task_head: r.task.chars().take(TASK_HEAD_CHARS).collect(),
        project: r.project.clone(),
        pool: assessment.pool,
        pool_state: assessment.state.as_str().to_string(),
        status: status_word(&status).to_string(),
        live,
        idle: live && (r.task == IDLE_TASK || quiet),
        done: status == ExecutionStatus::Done,
        started_at: r.created_at.clone(),
        updated_at: r.updated_at.clone(),
        finished_at: r.finished_at.clone(),
        minutes: session_minutes(r, usage.last, clocks.now),
        tokens: usage.tokens,
        fresh: usage.tokens.fresh(),
        cost_usd: usage.cost,
        unpriced_events: usage.unpriced,
        rate_tokens_per_min: usage.recent_tokens as f64 / RATE_MIN as f64,
        rate_usd_per_hour: usage.recent_cost * 60.0 / RATE_MIN as f64,
        last_event_at: usage.last.map(String::from),
        invocation_id: invocation.map(|i| i.invocation_id.clone()),
    }
}

struct Matcher<'t> {
    filter: &'t Filter<EventKey>,
    by_event: BTreeSet<&'t str>,
    needle: String,
}

impl<'t> Matcher<'t> {
    fn new(table: &'t Table, q: &'t SessionsQuery, window: TimeWindow) -> Matcher<'t> {
        let by_event = if q.filter.is_empty() {
            BTreeSet::new()
        } else {
            select(table, &q.filter, window)
                .map(|hit| &*table.names.names[hit.row.record as usize])
                .collect()
        };
        Matcher {
            filter: &q.filter,
            by_event,
            needle: q.q.as_deref().unwrap_or("").trim().to_lowercase(),
        }
    }

    fn keeps(&self, row: &SessionSummary, start: DateTime<Utc>) -> bool {
        let filtered =
            self.by_event.contains(row.record_id.as_str()) || self.filter_matches(row, start);
        filtered && self.search_matches(row)
    }

    fn filter_matches(&self, row: &SessionSummary, start: DateTime<Utc>) -> bool {
        self.filter.clauses().all(|(key, values)| match key.time() {
            Some(time) => values.contains(&time.label(time.ordinal(start))),
            None => values.contains(dimension(row, key)),
        })
    }

    fn search_matches(&self, row: &SessionSummary) -> bool {
        let fields = [
            Some(&row.role),
            Some(&row.teammate),
            row.via.as_ref(),
            Some(&row.agent),
            Some(&row.model),
            row.phase.as_ref(),
            row.plan.as_ref(),
            row.run.as_ref(),
            Some(&row.task_head),
            row.project.as_ref(),
            Some(&row.record_id),
        ];
        let mut present = fields.into_iter().flatten();
        present.any(|field| field.to_lowercase().contains(&self.needle))
    }
}

fn dimension(row: &SessionSummary, key: EventKey) -> &str {
    let optional = match key {
        EventKey::Teammate => Some(&row.teammate),
        EventKey::Via => row.via.as_ref(),
        EventKey::Phase => row.phase.as_ref(),
        EventKey::Agent => Some(&row.agent),
        EventKey::Model => Some(&row.model),
        EventKey::Effort => row.effort.as_ref(),
        EventKey::Project => row.project.as_ref(),
        EventKey::Plan => row.plan.as_ref(),
        EventKey::Run => row.run.as_ref(),
        EventKey::Kind => Some(&row.kind),
        EventKey::Pool => Some(&row.pool),
        EventKey::Role => Some(&row.role),
        EventKey::Record | EventKey::Date | EventKey::Hour | EventKey::Weekday => {
            Some(&row.record_id)
        }
    };
    optional.map_or("-", String::as_str)
}

fn state_rank(row: &SessionSummary) -> f64 {
    match row.status.as_str() {
        "working" if !row.idle => 0.0,
        "working" => 1.0,
        "done" => 2.0,
        "planned" => 3.0,
        _ => 4.0,
    }
}

fn sort_number(sort: SessionSort, row: &SessionSummary, start: DateTime<Utc>) -> f64 {
    match sort {
        SessionSort::StartedAt => start.timestamp_millis() as f64,
        SessionSort::Cost => row.cost_usd,
        SessionSort::Tokens => row.tokens.total() as f64,
        SessionSort::Fresh => row.fresh as f64,
        SessionSort::CacheRead => row.tokens.cache_read as f64,
        SessionSort::Output => row.tokens.output as f64,
        SessionSort::Minutes => row.minutes.unwrap_or(-1.0),
        SessionSort::State => state_rank(row),
        _ => 0.0,
    }
}

fn sort_text(sort: SessionSort, row: &SessionSummary) -> &str {
    let optional = match sort {
        SessionSort::Teammate => Some(&row.teammate),
        SessionSort::Role => Some(&row.role),
        SessionSort::Project => row.project.as_ref(),
        SessionSort::Model => Some(&row.model),
        SessionSort::Phase => row.phase.as_ref(),
        SessionSort::Run => row.run.as_ref(),
        _ => None,
    };
    optional.map_or("", String::as_str)
}

type Dated = (DateTime<Utc>, SessionSummary);

fn order(q: &SessionsQuery, a: &Dated, b: &Dated) -> Ordering {
    let number = |row: &Dated| sort_number(q.sort, &row.1, row.0);
    let by_key = number(a)
        .total_cmp(&number(b))
        .then_with(|| sort_text(q.sort, &a.1).cmp(sort_text(q.sort, &b.1)));
    let by_key = match q.dir {
        SortDir::Asc => by_key,
        SortDir::Desc => by_key.reverse(),
    };
    by_key.then_with(|| a.1.record_id.cmp(&b.1.record_id))
}

pub fn query_sessions(
    records: &[Record],
    table: &Table,
    invocations: &[Invocation],
    quota: &QuotaView,
    q: &SessionsQuery,
    now: DateTime<Utc>,
) -> Result<SessionsResponse> {
    ensure!(
        (1..=MAX_LIMIT).contains(&q.limit),
        "invalid limit `{}`: give 1 to {MAX_LIMIT}",
        q.limit
    );
    let window = q.range.resolve(now)?;
    let clocks = Clocks::new(now);
    let usages = usage_by_record(table, &clocks);
    let linked = invocations_by_record(invocations);
    let matcher = Matcher::new(table, q, window);
    let none = Usage::default();
    let dated = |r: &Record| {
        let id = r.record_id.as_str();
        let usage = usages.get(id).unwrap_or(&none);
        let (start, end) = session_span(r, usage.last, now)?;
        if !overlaps(window, start, end) {
            return None;
        }
        let row = summary(r, usage, linked.get(id).copied(), quota, &clocks);
        let kept = matcher.keeps(&row, start) && (row.live || !q.live_only);
        kept.then_some((start, row))
    };
    let mut rows: Vec<Dated> = records.iter().filter_map(dated).collect();
    rows.sort_by(|a, b| order(q, a, b));
    Ok(SessionsResponse {
        from: clock::stamp(window.from),
        to: clock::stamp(window.to),
        total: rows.len(),
        live_count: rows.iter().filter(|(_, row)| row.live).count(),
        limit: q.limit,
        offset: q.offset,
        rows: rows
            .into_iter()
            .skip(q.offset)
            .take(q.limit)
            .map(|(_, row)| row)
            .collect(),
    })
}

fn turns(events: &[Event]) -> Vec<SessionTurn> {
    let mut cumulative = 0.0;
    let turn = |(i, e): (usize, &Event)| {
        cumulative += e.cost_usd.unwrap_or(0.0);
        SessionTurn {
            index: i + 1,
            ts: e.ts.clone(),
            event_id: e.event_id.clone(),
            model: e.model.clone(),
            subagent: e.subagent,
            delta: e.delta,
            tokens: e.tokens,
            cost_usd: e.cost_usd,
            cumulative_cost_usd: cumulative,
            context_tokens: (!e.subagent).then(|| e.tokens.total()),
        }
    };
    events.iter().enumerate().map(turn).collect()
}

pub fn build_session_detail(
    record: &Record,
    events: &[Event],
    invocation: Option<&Invocation>,
    context: Option<SessionContext>,
    task: Option<TaskMeta>,
    quota: &QuotaView,
    now: DateTime<Utc>,
) -> SessionDetail {
    let clocks = Clocks::new(now);
    let mut usage = Usage::default();
    for e in events {
        usage.add(&e.ts, &e.tokens, e.cost_usd, &clocks);
    }
    SessionDetail {
        session: summary(record, &usage, invocation, quota, &clocks),
        invocation: invocation.cloned(),
        task,
        turns: turns(events),
        context,
    }
}
