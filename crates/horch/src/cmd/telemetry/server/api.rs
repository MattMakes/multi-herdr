use std::str::FromStr;
use std::sync::{Arc, PoisonError};

use anyhow::{anyhow, bail, Context, Result};
use horch_core::clock;
use horch_core::clock::civil::{DateTime, Duration, FixedOffset, Months, NaiveDate, Utc};
use horch_core::compaction::window::{self, WindowDecision, BASE_THRESHOLD};
use horch_core::execution::legacy::Record;
use horch_core::harness::HarnessKind;
use horch_core::routing::quota::{QuotaFile, QuotaView};
use horch_core::routing::quota_override::{merge_overrides, QuotaHistoryEntry};
use horch_core::routing::snapshot::read_quota_history;
use horch_core::skill_graph::schema::Severity;
use horch_core::taskledger::model::SearchKind;
use horch_core::taskledger::{self, tasks};
use horch_core::telemetry::collect::{done_record_ids, SharedState};
use horch_core::telemetry::context::read_current;
use horch_core::telemetry::hooks::HOOK_MEMORY_DAYS;
use horch_core::telemetry::invocations::{self, Invocation, INVOCATION_MEMORY_DAYS};
use horch_core::telemetry::journal::{DayRequest, IdleClose, JournalInputs};
use horch_core::telemetry::query::skill_graph::{self as graph_query, GapFilter, SearchOffers};
use horch_core::telemetry::query::*;
use horch_core::telemetry::store::{self, read_table};
use serde::Serialize;
use serde_json::Value;

use super::{Ctx, Reply};
use crate::cmd::journal::parse_date;

type Answer = std::result::Result<Value, Reply>;

impl From<anyhow::Error> for Reply {
    fn from(e: anyhow::Error) -> Reply {
        Reply::error(400, &format!("{e:#}"))
    }
}

fn broken(e: anyhow::Error) -> Reply {
    Reply::error(500, &format!("{e:#}"))
}

pub(super) struct Params(Vec<(String, String)>);

impl Params {
    pub(super) fn parse(query: &str) -> Result<Params> {
        let pairs = query.split('&').filter(|p| !p.is_empty()).map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode(key).with_context(|| format!("invalid parameter `{key}`"))?;
            let value = decode(value).with_context(|| format!("invalid {key} `{value}`"))?;
            Ok((key, value))
        });
        pairs.collect::<Result<_>>().map(Params)
    }

    pub(super) fn one(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.0
            .iter()
            .filter(move |(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    fn word<T: FromStr<Err = anyhow::Error>>(&self, name: &str, default: T) -> Result<T> {
        self.one(name).map_or(Ok(default), str::parse)
    }

    fn number(&self, name: &str, default: usize) -> Result<usize> {
        let Some(raw) = self.one(name) else {
            return Ok(default);
        };
        raw.parse()
            .map_err(|_| anyhow!("invalid {name} `{raw}`: give a whole number"))
    }

    fn flag(&self, name: &str) -> Result<bool> {
        match self.one(name) {
            None | Some("false") => Ok(false),
            Some("true") => Ok(true),
            Some(raw) => bail!("invalid {name} `{raw}`: give true or false"),
        }
    }

    fn text(&self, name: &str) -> Option<String> {
        self.one(name).filter(|v| !v.is_empty()).map(String::from)
    }

    fn range(&self) -> TimeRange {
        TimeRange {
            from: self.text("from"),
            to: self.text("to"),
        }
    }

    fn filter<K: QueryKey>(&self) -> Result<Filter<K>> {
        Filter::parse(self.all("filter")).context("invalid filter")
    }

    fn by<K: QueryKey>(&self) -> Result<Vec<K>> {
        self.one("by").map_or(Ok(Vec::new()), parse_by)
    }
}

fn decode(raw: &str) -> Result<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let (byte, used) = match bytes[i] {
            b'+' => (b' ', 1),
            b'%' => (
                hex(bytes.get(i + 1..i + 3)).context("bad percent escape")?,
                3,
            ),
            other => (other, 1),
        };
        out.push(byte);
        i += used;
    }
    String::from_utf8(out).context("not UTF-8")
}

fn hex(pair: Option<&[u8]>) -> Option<u8> {
    let text = std::str::from_utf8(pair?).ok()?;
    u8::from_str_radix(text, 16).ok()
}

fn state<T>(ctx: &Ctx, read: impl FnOnce(&SharedState) -> T) -> T {
    let shared = ctx
        .live
        .shared
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    read(&shared)
}

fn json(value: impl Serialize) -> Answer {
    serde_json::to_value(value)
        .context("encoding the reply")
        .map_err(broken)
}

pub fn get(ctx: &Arc<Ctx>, route: &str, query: &str) -> Reply {
    let params = match Params::parse(query) {
        Ok(params) => params,
        Err(e) => return e.into(),
    };
    let now = clock::now();
    let answer = match route {
        "series" => series(ctx, &params, now),
        "breakdown" => breakdown(ctx, &params, now),
        "invocations" => invocation_query(ctx, &params, now),
        "sessions" => sessions(ctx, &params, now),
        "quota/history" => quota_history(ctx, &params, now),
        "journal" => journal(ctx, &params, now),
        _ => match route.strip_prefix("skill-graph/") {
            Some(rest) => skill_graph(ctx, rest, &params, now),
            None => return detail_route(ctx, route, now),
        },
    };
    match answer {
        Ok(value) => Reply::json(200, &value),
        Err(reply) => reply,
    }
}

fn detail_route(ctx: &Ctx, route: &str, now: DateTime<Utc>) -> Reply {
    let Some(raw) = route.strip_prefix("session/") else {
        return Reply::not_found();
    };
    let Ok(id) = decode(raw) else {
        return Reply::error(400, &format!("invalid record id `{raw}`"));
    };
    match session_detail(ctx, &id, now) {
        Some(Ok(value)) => Reply::json(200, &value),
        Some(Err(reply)) => reply,
        None => Reply::error(404, &format!("no session `{id}`")),
    }
}

fn series(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let by = p
        .one("by")
        .map(str::parse)
        .transpose()
        .context("invalid by")?;
    let q = SeriesQuery {
        metric: p.word("metric", Metric::Cost)?,
        bucket: p.word("bucket", Bucket::Auto)?,
        range: p.range(),
        by,
        filter: p.filter()?,
    };
    let answer = state(ctx, |s| query_series(&read_table(&s.table), &q, now))?;
    json(answer)
}

fn breakdown(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let raw = p.one("by").context("missing by: give 1 or 2 event keys")?;
    let q = BreakdownQuery {
        range: p.range(),
        by: parse_by(raw)?,
        filter: p.filter()?,
    };
    let answer = state(ctx, |s| {
        let table = read_table(&s.table);
        let durations = session_durations(&s.records, &table, now);
        let done = done_record_ids(&s.records);
        query_breakdown(&table, &done, &durations, &q, now)
    })?;
    json(answer)
}

fn invocation_params(p: &Params) -> Result<InvocationQuery> {
    Ok(InvocationQuery {
        mode: p.word("mode", InvocationView::Rows)?,
        bucket: p.word("bucket", Bucket::Auto)?,
        range: p.range(),
        by: p.by()?,
        filter: p.filter()?,
        limit: p.number("limit", DEFAULT_LIMIT)?,
        offset: p.number("offset", 0)?,
        sort: p.word("sort", InvocationSort::Ts)?,
        dir: p.word("dir", SortDir::Desc)?,
    })
}

fn invocation_query(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let q = invocation_params(p)?;
    let window = q.range.resolve(now)?;
    if window.from >= now - Duration::days(INVOCATION_MEMORY_DAYS) {
        let answer = state(ctx, |s| {
            let since = s.invocations_complete_since.as_deref();
            query_invocations(&s.invocations, since, &q, now)
        })?;
        return json(answer);
    }
    let since = state(ctx, |s| s.invocations_complete_since.clone());
    let rows = invocations::read_between(&ctx.state_root, window.from, window.to);
    json(query_invocations(&rows, since.as_deref(), &q, now)?)
}

fn tz_offset(raw: &str) -> Result<FixedOffset> {
    let invalid =
        || format!("invalid tz_offset `{raw}`: give [+-]HH:MM (send + as %2B) or minutes");
    let seconds = match raw.parse::<i32>() {
        Ok(minutes) => minutes.checked_mul(60),
        Err(_) => return horch_core::runtime::tz_offset(raw).with_context(invalid),
    };
    seconds
        .and_then(FixedOffset::east_opt)
        .with_context(invalid)
}

fn journal_project(p: &Params) -> Result<Option<String>> {
    let filter: Filter<EventKey> = p.filter()?;
    let mut project = None;
    for (key, values) in filter.clauses() {
        if key != EventKey::Project || values.len() != 1 {
            let key = key.as_str();
            bail!("invalid filter `{key}`: the journal takes 1 project:<path> clause");
        }
        project = values.first().cloned();
    }
    Ok(project)
}

fn journal_request(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Result<DayRequest> {
    let offset = p
        .one("tz_offset")
        .map_or(Ok(ctx.runtime.settings.tz_offset), tz_offset)?;
    let date = match p.one("date") {
        Some(raw) => parse_date(raw).map_err(|e| anyhow!("invalid date `{raw}`: {e}"))?,
        None => now.with_timezone(&offset).date_naive(),
    };
    Ok(DayRequest {
        date,
        offset,
        project: journal_project(p)?,
        now,
        idle: state(ctx, |s| IdleClose::from(&s.policy)),
    })
}

fn journal(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let req = journal_request(ctx, p, now)?;
    let inputs = if req.starts_at() >= now - Duration::days(HOOK_MEMORY_DAYS) {
        let hooks = state(ctx, |s| s.hooks.clone());
        JournalInputs::load_with_hooks(&ctx.runtime, &req, hooks)
    } else {
        JournalInputs::load(&ctx.runtime, &req)
    };
    json(inputs.map_err(broken)?.day(&req))
}

fn sessions_params(p: &Params) -> Result<SessionsQuery> {
    Ok(SessionsQuery {
        range: p.range(),
        filter: p.filter()?,
        q: p.text("q"),
        live_only: p.flag("live_only")?,
        sort: p.word("sort", SessionSort::StartedAt)?,
        dir: p.word("dir", SortDir::Desc)?,
        limit: p.number("limit", DEFAULT_LIMIT)?,
        offset: p.number("offset", 0)?,
    })
}

fn quota_file(ctx: &Ctx) -> (QuotaFile, bool) {
    let fixed = ctx.runtime.settings.quota_file.as_deref();
    let file = QuotaFile::load(&ctx.state_root, fixed).unwrap_or_default();
    (file, fixed.is_some())
}

fn quota_view(s: &SharedState, (file, fixed): &(QuotaFile, bool), now: DateTime<Utc>) -> QuotaView {
    let merged = merge_overrides(file, &s.overrides, now);
    QuotaView::new(merged, now, s.policy.clone(), *fixed)
}

fn sessions(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let q = sessions_params(p)?;
    let file = quota_file(ctx);
    let answer = state(ctx, |s| {
        let table = read_table(&s.table);
        let quota = quota_view(s, &file, now);
        query_sessions(&s.records, &table, &s.invocations, &quota, &q, now)
    })?;
    json(answer)
}

struct Found {
    record: Record,
    last_event: Option<String>,
    invocation: Option<Invocation>,
    quota: QuotaView,
}

fn find(ctx: &Ctx, id: &str, now: DateTime<Utc>) -> Option<Found> {
    let file = quota_file(ctx);
    state(ctx, |s| {
        let record = s.records.iter().find(|r| r.record_id == id)?.clone();
        let table = read_table(&s.table);
        let last_event = last_events(&table).get(id).map(|t| t.to_string());
        let invocation = invocations_by_record(&s.invocations)
            .get(id)
            .map(|row| (*row).clone());
        Some(Found {
            record,
            last_event,
            invocation,
            quota: quota_view(s, &file, now),
        })
    })
}

fn session_detail(ctx: &Ctx, id: &str, now: DateTime<Utc>) -> Option<Answer> {
    let found = find(ctx, id, now)?;
    let dir = horch_core::telemetry::dir(&ctx.state_root);
    let events = store::session_events(&dir, &found.record, found.last_event.as_deref(), now);
    let detail = build_session_detail(
        &found.record,
        &events,
        found.invocation.as_ref(),
        Some(context(ctx, &found.record)),
        task(ctx, &found.record),
        &found.quota,
        now,
    );
    Some(json(detail))
}

fn context(ctx: &Ctx, record: &Record) -> SessionContext {
    let loc = horch_core::usage::Locations::from_context(&ctx.runtime);
    let cache = ctx.runtime.paths.state_root.join("context");
    let sid = record.session_id.as_deref();
    let reading = read_current(&loc, &cache, &record.agent, sid).ok();
    let model = reading.as_ref().and_then(|r| r.model.clone());
    let model = model.unwrap_or_else(|| record.model.clone());
    let kind = record.agent.parse().unwrap_or(HarnessKind::None);
    let trigger = kind.capabilities().compaction.trigger;
    let seen = reading.as_ref().and_then(|r| r.window);
    let setting = record
        .compact_window
        .as_ref()
        .and_then(WindowDecision::from_ledger)
        .and_then(|d| d.tokens);
    let model_spec = kind.adapter().model_context_spec(&ctx.runtime, &model);
    let native = model_spec
        .map(|s| s.native_trigger)
        .or_else(|| window::native_trigger(trigger, &record.agent, &model, setting, seen));
    let threshold = model_spec
        .map(|s| s.threshold)
        .unwrap_or_else(|| window::threshold(BASE_THRESHOLD, native));
    SessionContext {
        current_tokens: reading.as_ref().and_then(|r| r.tokens),
        threshold: Some(threshold),
        window: seen
            .or_else(|| model_spec.map(|s| s.window))
            .or_else(|| window::model_window(&record.agent, &model, trigger)),
        provisional: reading.as_ref().is_some_and(|r| r.provisional),
        pending: reading.as_ref().is_some_and(|r| r.pending),
        compactions: reading
            .and_then(|r| r.last_compaction)
            .into_iter()
            .collect(),
    }
}

fn task(ctx: &Ctx, record: &Record) -> Option<TaskMeta> {
    let task_id = record.task_id.as_deref()?;
    let ledger = taskledger::open_existing_read_only(&ctx.runtime).ok()??;
    let task = tasks::get(ledger.conn(), task_id).ok()?;
    Some(TaskMeta {
        run: record.run.clone().or(Some(task.run_id.clone())),
        task_id: task.short(),
        title: task.title,
        status: task.status,
    })
}

fn months(from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<String> {
    let first = |t: DateTime<Utc>| NaiveDate::from_ymd_opt(t.year(), t.month(), 1);
    let (Some(mut month), Some(last)) = (first(from), first(to - Duration::nanoseconds(1))) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while month <= last {
        out.push(month.format("%Y-%m").to_string());
        let Some(next) = month.checked_add_months(Months::new(1)) else {
            break;
        };
        month = next;
    }
    out
}

fn quota_history(ctx: &Ctx, p: &Params, now: DateTime<Utc>) -> Answer {
    let q = QuotaHistoryQuery {
        range: p.range(),
        pool: p.text("pool"),
        window: p.text("window"),
        scope_model: p.text("scope_model"),
    };
    let span = q.range.resolve(now)?;
    let mut entries: Vec<QuotaHistoryEntry> = Vec::new();
    for month in months(span.from, span.to) {
        entries.extend(read_quota_history(&ctx.state_root, &month).map_err(broken)?);
    }
    json(query_quota_history(&entries, &q, now)?)
}

enum GraphRoute {
    Summary,
    Gaps,
    Teammate(String),
    Skill(String),
}

fn graph_route(route: &str) -> std::result::Result<GraphRoute, Reply> {
    match route {
        "summary" => return Ok(GraphRoute::Summary),
        "gaps" => return Ok(GraphRoute::Gaps),
        _ => {}
    }
    if let Some(raw) = route.strip_prefix("teammate/") {
        return graph_name(raw, "teammate name").map(GraphRoute::Teammate);
    }
    if let Some(raw) = route.strip_prefix("skill/") {
        return graph_name(raw, "skill id").map(GraphRoute::Skill);
    }
    Err(Reply::not_found())
}

fn graph_name(raw: &str, what: &str) -> std::result::Result<String, Reply> {
    match decode(raw) {
        Ok(name) if !name.trim().is_empty() && !name.contains('/') => Ok(name),
        _ => Err(Reply::error(400, &format!("invalid {what} `{raw}`"))),
    }
}

fn severity(raw: &str) -> Result<Severity> {
    match raw {
        "high" => Ok(Severity::High),
        "medium" => Ok(Severity::Medium),
        "low" => Ok(Severity::Low),
        _ => bail!("invalid severity `{raw}`: give high, medium or low"),
    }
}

fn gap_filter(p: &Params, window: TimeWindow) -> Result<GapFilter> {
    Ok(GapFilter {
        window,
        severity: p.text("severity").as_deref().map(severity).transpose()?,
        kind: p.text("kind"),
        teammate: p.text("teammate"),
        skill: p.text("skill"),
    })
}

fn in_window(value: impl Serialize, window: &TimeWindow) -> Answer {
    let mut value = json(value)?;
    if let Some(object) = value.as_object_mut() {
        object.insert("from".into(), clock::stamp(window.from).into());
        object.insert("to".into(), clock::stamp(window.to).into());
    }
    Ok(value)
}

#[derive(Serialize)]
struct Offered<T> {
    #[serde(flatten)]
    view: T,
    searches: SearchOffers,
}

fn skill_graph(ctx: &Ctx, route: &str, p: &Params, now: DateTime<Utc>) -> Answer {
    let route = graph_route(route)?;
    let window = p.range().resolve(now)?;
    let cache = &ctx.live.wake.skill_graph;
    let graph = cache
        .graph(&ctx.runtime)
        .map_err(|e| Reply::error(500, &e))?;
    let usage = cache.usage();
    let (tel, steps) = (&usage.telemetry, usage.steps.as_slice());
    let offers = |kind, id: &str| {
        state(ctx, |s| {
            let offer = (kind, id);
            graph_query::search_offers(&usage.searches, tel, &s.invocations, offer, &window)
        })
    };
    match route {
        GraphRoute::Summary => {
            in_window(graph_query::summary(&graph, tel, steps, &window), &window)
        }
        GraphRoute::Gaps => {
            let rows = graph_query::gaps(&graph, tel, &gap_filter(p, window)?);
            in_window(serde_json::json!({ "gaps": rows }), &window)
        }
        GraphRoute::Teammate(name) => match graph_query::teammate(&graph, tel, &name, &window) {
            Some(view) => {
                let searches = offers(SearchKind::Teammate, &view.name);
                in_window(Offered { view, searches }, &window)
            }
            None => Err(Reply::error(404, &format!("no teammate `{name}`"))),
        },
        GraphRoute::Skill(id) => match graph_query::skill(&graph, tel, steps, &id, &window) {
            Some(view) => {
                let searches = offers(SearchKind::Skill, &view.id);
                in_window(Offered { view, searches }, &window)
            }
            None => Err(Reply::error(404, &format!("no skill `{id}`"))),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::path::Path;
    use std::sync::RwLock;

    use horch_core::execution::ExecutionStatus;
    use horch_core::routing::policy::Policy;
    use horch_core::routing::quota::State;
    use horch_core::routing::snapshot::append_quota_history;
    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::taskledger::model::Actor;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::NewTask;
    use horch_core::telemetry::hooks::{HookEvent, HookHarness, HookKind};
    use horch_core::telemetry::invocations::{InvocationMode, InvocationOutcome, InvokedBy};
    use horch_core::telemetry::store::Store;
    use horch_core::telemetry::{Event, TokenClasses};

    use super::super::{server_file, start, Server, ServerInfo};
    use super::*;
    use crate::cmd::telemetry::collector::Live;

    const TOKENS: TokenClasses = TokenClasses {
        input: 100,
        cache_write_5m: 0,
        cache_write_1h: 50,
        cache_read: 9000,
        output: 400,
        reasoning: 80,
    };
    const DAY: &str = "from=2026-11-30T00:00:00Z&to=2026-12-01T00:00:00Z";
    const SECRET: &str = "SECRET-PROMPT-TEXT-a@b.example";

    struct Fixture {
        _tmp: tempfile::TempDir,
        _server: Server,
        port: u16,
    }

    #[derive(Default)]
    struct Seed {
        events: Vec<Event>,
        records: Vec<Record>,
        invocations: Vec<Invocation>,
        hooks: Vec<HookEvent>,
    }

    fn event(ts: &str, record: &str, teammate: &str, project: &str) -> Event {
        Event {
            ts: ts.into(),
            project: Some(project.into()),
            record_id: record.into(),
            session_id: format!("s-{record}"),
            event_id: format!("e-{record}-{ts}"),
            role: format!("{teammate}-1"),
            teammate: teammate.into(),
            via: None,
            kind: "worker".into(),
            agent: "claude".into(),
            model: "claude-sonnet-5".into(),
            effort: None,
            phase: None,
            plan: None,
            subagent: false,
            delta: false,
            tool_nested: false,
            idle: false,
            tokens: TOKENS,
            cost_usd: Some(1.5),
            harness_cost: None,
            run: Some("telemetry-ui".into()),
        }
    }

    fn record(id: &str, teammate: &str) -> Record {
        Record {
            record_id: id.into(),
            session_id: Some(format!("s-{id}")),
            agent: "claude".into(),
            tier: teammate.into(),
            model: "claude-sonnet-5".into(),
            role: format!("{teammate}-1"),
            status: "done".into(),
            task: format!("Run horch ledger claim. {}{SECRET}", " ".repeat(80)),
            created_at: "2026-11-30T10:00:00Z".into(),
            updated_at: "2026-11-30T11:00:00Z".into(),
            finished_at: Some("2026-11-30T11:00:00Z".into()),
            project: Some("/p/a".into()),
            run: Some("telemetry-ui".into()),
            state: Some(ExecutionStatus::Done),
            ..Record::default()
        }
    }

    fn invocation(ts: &str, requested: &str) -> Invocation {
        Invocation {
            ts: ts.into(),
            invocation_id: format!("i-{ts}"),
            project: None,
            workspace: None,
            requested: requested.into(),
            ran_as: Some(requested.into()),
            outcome: InvocationOutcome::Spawned,
            reason: None,
            agent: None,
            model: None,
            effort: None,
            phase: None,
            pool: Some("claude".into()),
            pool_state: None,
            ran_pool: None,
            mode: InvocationMode::Fresh,
            replaces: None,
            run: None,
            task: None,
            record_id: Some("r1".into()),
            role: None,
            by: InvokedBy::Operator,
            flags: Vec::new(),
            launch_ms: Some(900),
            backfilled: false,
        }
    }

    fn seeded() -> Seed {
        let at = |h: u32| format!("2026-11-30T{h:02}:00:00Z");
        Seed {
            events: vec![
                event(&at(10), "r1", "opus", "/p/a"),
                event(&at(10), "r2", "sonnet", "/p/b"),
                event(&at(11), "r1", "opus", "/p/a"),
            ],
            records: vec![record("r1", "opus"), record("r2", "sonnet")],
            invocations: vec![invocation(&clock::stamp(clock::now()), "opus")],
            hooks: Vec::new(),
        }
    }

    fn runtime(root: &Path) -> RuntimeContext {
        let path = |name: &str| root.join(name).to_string_lossy().into_owned();
        let env = MapEnv::new("/")
            .with("HOME", &path("home"))
            .with("HORCH_STATE_DIR", &path("state"))
            .with("HORCH_LEDGER_DB", &path("ledger.sqlite3"))
            .with("HORCH_TELEMETRY_PORT", "0");
        RuntimeContext::from_env(&env).unwrap()
    }

    fn add_task(ctx: &RuntimeContext, root: &Path) -> String {
        let mut ledger = taskledger::open(ctx).unwrap();
        let new_run = NewRun {
            slug: "telemetry-ui".into(),
            ..Default::default()
        };
        let work = NewTask::work("Serve the read API", "12.md", "opus");
        let task = ledger.immediate(|tx| {
            let run = runs::create(tx, root, &new_run)?;
            tasks::add(tx, &run, &work, Actor::Orchestrator)
        });
        task.unwrap().task_id
    }

    fn shared(state: &Path, mut seed: Seed, task_id: String) -> Live {
        let now = clock::parse("2026-12-01T00:00:00Z").unwrap();
        let mut store = Store::open(&horch_core::telemetry::dir(state), now, 35).unwrap();
        store.append(seed.events).unwrap();
        if let Some(first) = seed.records.first_mut() {
            first.task_id = Some(task_id);
        }
        let state = SharedState {
            snapshot: Arc::default(),
            overrides: Default::default(),
            table: store.shared_table(),
            records: seed.records.into(),
            invocations: seed.invocations,
            invocations_complete_since: Some("2026-11-01T00:00:00Z".into()),
            hooks: seed.hooks,
            tick_count: 0,
            tick_samples: VecDeque::new(),
            last_error: None,
            policy: Policy::default(),
        };
        Live {
            shared: Arc::new(RwLock::new(state)),
            wake: Arc::default(),
        }
    }

    fn serve(seed: Seed) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = runtime(tmp.path());
        let task_id = add_task(&ctx, tmp.path());
        let state = ctx.paths.state_root.clone();
        let server = start(&ctx, shared(&state, seed, task_id)).expect("the server starts");
        let text = std::fs::read_to_string(server_file(&state)).unwrap();
        let info: ServerInfo = serde_json::from_str(&text).unwrap();
        Fixture {
            _tmp: tmp,
            _server: server,
            port: info.port,
        }
    }

    fn get(f: &Fixture, path: &str) -> (u16, Value) {
        let mut stream = TcpStream::connect(("127.0.0.1", f.port)).unwrap();
        let host = format!("127.0.0.1:{}", f.port);
        let raw = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
        stream.write_all(raw.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        (status, serde_json::from_str(body).unwrap())
    }

    fn ok(f: &Fixture, path: &str) -> Value {
        let (status, body) = get(f, path);
        assert_eq!(status, 200, "{path}: {body}");
        assert!(!body.to_string().contains(SECRET), "{path} leaks: {body}");
        body
    }

    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    fn assert_keys(value: &Value, want: &[&str]) {
        let mut want = want.to_vec();
        want.sort_unstable();
        assert_eq!(keys(value), want, "{value}");
    }

    #[test]
    fn series_gives_dense_buckets_per_key() {
        let f = serve(seeded());
        let body = ok(
            &f,
            &format!("/api/series?metric=cost&bucket=1h&by=teammate&{DAY}"),
        );
        assert_keys(
            &body,
            &[
                "metric",
                "bucket",
                "from",
                "to",
                "data_starts_at",
                "buckets",
                "series",
            ],
        );
        assert_eq!(
            (&body["metric"], &body["bucket"]),
            (&"cost".into(), &"1h".into())
        );
        assert_eq!(body["buckets"].as_array().unwrap().len(), 24);
        assert_eq!(body["buckets"][10], "2026-11-30T10:00:00Z");
        let opus = &body["series"][0];
        assert_keys(opus, &["key", "values", "total", "unpriced_events"]);
        assert_eq!(
            (&opus["key"], &opus["total"]),
            (&"opus".into(), &3.0.into())
        );
        assert_eq!(opus["values"][11], 1.5);
    }

    #[test]
    fn breakdown_answers_rows_for_1_key() {
        let f = serve(seeded());
        let body = ok(&f, &format!("/api/breakdown?by=teammate&{DAY}"));
        assert_keys(
            &body,
            &[
                "from",
                "to",
                "by",
                "data_starts_at",
                "rows",
                "unpriced",
                "totals",
            ],
        );
        assert_eq!(body["by"], serde_json::json!(["teammate"]));
        let row = &body["rows"][0];
        assert_keys(
            row,
            &[
                "key",
                "tokens",
                "cost_usd",
                "share",
                "records",
                "done",
                "cache_hit",
                "cost_per_done",
                "median_minutes",
                "unpriced_events",
                "events",
            ],
        );
        assert_eq!(
            (&row["key"], &row["cost_usd"]),
            (&"opus".into(), &3.0.into())
        );
        assert_eq!(
            (&row["done"], &row["median_minutes"]),
            (&1.into(), &60.0.into())
        );
        assert_eq!(body["totals"]["records"], 2);
    }

    #[test]
    fn breakdown_answers_a_pivot_for_2_keys() {
        let f = serve(seeded());
        let body = ok(&f, &format!("/api/breakdown?by=teammate,project&{DAY}"));
        assert_keys(
            &body,
            &[
                "from",
                "to",
                "by",
                "data_starts_at",
                "row_keys",
                "col_keys",
                "cells",
                "unpriced",
            ],
        );
        assert_eq!(body["row_keys"], serde_json::json!(["opus", "sonnet"]));
        assert_eq!(body["col_keys"], serde_json::json!(["/p/a", "/p/b"]));
    }

    #[test]
    fn a_filter_combines_repeated_and_comma_forms_and_decodes_values() {
        let f = serve(seeded());
        let one = "filter=project:%252Fp%252Fa";
        let either = "filter=project%3A%2Fp%2Fa,project:/p/b&filter=teammate:sonnet";
        let path = |filter: &str| format!("/api/breakdown?by=teammate&{DAY}&{filter}");
        let body = ok(&f, &path(one));
        assert_eq!(body["rows"].as_array().unwrap().len(), 1);
        assert_eq!(body["rows"][0]["key"], "opus");
        let body = ok(&f, &path(either));
        assert_eq!(body["rows"].as_array().unwrap().len(), 1);
        assert_eq!(body["rows"][0]["key"], "sonnet");
    }

    fn recent() -> String {
        let from = clock::stamp(clock::now() - Duration::hours(1));
        format!("from={}", from.replace(':', "%3A"))
    }

    #[test]
    fn invocations_answer_rows_from_memory() {
        let f = serve(seeded());
        let body = ok(&f, &format!("/api/invocations?{}", recent()));
        assert_keys(
            &body,
            &[
                "from",
                "to",
                "complete_since",
                "total",
                "limit",
                "offset",
                "rows",
            ],
        );
        assert_eq!((&body["total"], &body["limit"]), (&1.into(), &200.into()));
        assert_eq!(body["rows"][0]["requested"], "opus");
        let body = ok(
            &f,
            &format!("/api/invocations?mode=breakdown&by=requested&{}", recent()),
        );
        assert_eq!(body["rows"][0]["count"], 1);
    }

    #[test]
    fn invocations_before_the_memory_horizon_read_the_month_files() {
        let tmp_seed = Seed {
            invocations: Vec::new(),
            ..seeded()
        };
        let f = serve(tmp_seed);
        let state = f._tmp.path().join("state");
        invocations::append(&state, &invocation("2026-09-10T08:00:00Z", "sonnet")).unwrap();
        let range = "from=2026-09-01T00:00:00Z&to=2026-10-01T00:00:00Z";
        let body = ok(
            &f,
            &format!("/api/invocations?mode=series&bucket=1d&{range}"),
        );
        assert_keys(
            &body,
            &[
                "from",
                "to",
                "bucket",
                "complete_since",
                "total",
                "buckets",
                "series",
            ],
        );
        assert_eq!(body["total"], 1);
        assert_eq!(body["complete_since"], "2026-11-01T00:00:00Z");
    }

    const SUMMARY_KEYS: [&str; 34] = [
        "record_id",
        "session_id",
        "role",
        "teammate",
        "via",
        "substitution_reason",
        "kind",
        "agent",
        "model",
        "effort",
        "phase",
        "plan",
        "run",
        "task_id",
        "task_head",
        "project",
        "pool",
        "pool_state",
        "status",
        "live",
        "idle",
        "done",
        "started_at",
        "updated_at",
        "finished_at",
        "minutes",
        "tokens",
        "fresh",
        "cost_usd",
        "unpriced_events",
        "rate_tokens_per_min",
        "rate_usd_per_hour",
        "last_event_at",
        "invocation_id",
    ];

    #[test]
    fn sessions_answer_summaries_with_paging() {
        let f = serve(seeded());
        let body = ok(&f, &format!("/api/sessions?{DAY}&sort=cost&limit=1&q=OPUS"));
        assert_keys(
            &body,
            &[
                "from",
                "to",
                "total",
                "live_count",
                "limit",
                "offset",
                "rows",
            ],
        );
        assert_eq!((&body["total"], &body["limit"]), (&1.into(), &1.into()));
        let row = &body["rows"][0];
        assert_keys(row, &SUMMARY_KEYS);
        assert_eq!(
            (&row["record_id"], &row["cost_usd"]),
            (&"r1".into(), &3.0.into())
        );
        assert_eq!(row["minutes"], 60.0);
    }

    #[test]
    fn a_session_detail_has_turns_the_task_and_a_null_context_reading() {
        let f = serve(seeded());
        let body = ok(&f, "/api/session/r1");
        assert_keys(
            &body,
            &["session", "invocation", "task", "turns", "context"],
        );
        assert_keys(&body["session"], &SUMMARY_KEYS);
        assert_eq!(body["turns"].as_array().unwrap().len(), 2);
        assert_eq!(body["turns"][1]["cumulative_cost_usd"], 3.0);
        assert_eq!(body["turns"][1]["context_tokens"], 9550);
        assert_eq!(body["invocation"]["requested"], "opus");
        assert_eq!(body["task"]["task_id"], "T-1");
        assert_eq!(body["task"]["title"], "Serve the read API");
        let context = &body["context"];
        assert_keys(
            context,
            &[
                "current_tokens",
                "threshold",
                "window",
                "provisional",
                "pending",
                "compactions",
            ],
        );
        assert_eq!(context["current_tokens"], Value::Null);
        assert_eq!(
            (&context["threshold"], &context["window"]),
            (&300_000.into(), &1_000_000.into())
        );
        assert_eq!(ok(&f, "/api/session/r2")["task"], Value::Null);
    }

    fn history(ts: &str, pool: &str) -> QuotaHistoryEntry {
        QuotaHistoryEntry {
            ts: ts.into(),
            pool: pool.into(),
            window: Some("5h".into()),
            minutes: Some(300),
            scope_model: None,
            used: Some(0.4),
            resets_at: None,
            state: State::Ok,
            source: "probe".into(),
            action: None,
            note: None,
        }
    }

    #[test]
    fn quota_history_reads_only_the_months_of_the_range() {
        let f = serve(Seed::default());
        let state = f._tmp.path().join("state");
        let rows = [
            history("2026-08-31T23:00:00Z", "claude"),
            history("2026-09-02T00:00:00Z", "claude"),
            history("2026-09-03T00:00:00Z", "codex"),
            history("2026-10-02T00:00:00Z", "claude"),
        ];
        append_quota_history(&state, &rows).unwrap();
        let range = "from=2026-09-01T00:00:00Z&to=2026-10-01T00:00:00Z";
        let body = ok(&f, &format!("/api/quota/history?pool=claude&{range}"));
        assert_keys(&body, &["from", "to", "data_starts_at", "entries"]);
        assert_eq!(body["entries"].as_array().unwrap().len(), 1);
        assert_eq!(body["entries"][0]["ts"], "2026-09-02T00:00:00Z");
        assert_eq!(body["data_starts_at"], "2026-09-02T00:00:00Z");
    }

    #[test]
    fn a_bad_value_gives_400_that_names_it() {
        let f = serve(seeded());
        let cases = [
            ("/api/series?metric=joules", "joules"),
            ("/api/series?bucket=2h", "2h"),
            ("/api/series?by=colour", "colour"),
            ("/api/series?filter=colour:red", "colour"),
            ("/api/series?from=yesterday", "yesterday"),
            (
                "/api/series?from=2026-12-01T00:00:00Z&to=2026-11-01T00:00:00Z",
                "from",
            ),
            ("/api/breakdown", "by"),
            ("/api/breakdown?by=a,b,c", "by"),
            ("/api/invocations?limit=5000", "limit"),
            ("/api/invocations?offset=-1", "offset"),
            ("/api/invocations?mode=pie", "pie"),
            ("/api/sessions?live_only=maybe", "maybe"),
            ("/api/sessions?sort=size", "size"),
            ("/api/sessions?q=%zz", "q"),
        ];
        for (path, named) in cases {
            let (status, body) = get(&f, path);
            assert_eq!(status, 400, "{path}: {body}");
            let message = body["error"].as_str().unwrap();
            assert!(message.contains(named), "{path}: {message}");
        }
    }

    #[test]
    fn an_unknown_session_or_route_gives_404() {
        let f = serve(seeded());
        let (status, body) = get(&f, "/api/session/nope");
        assert_eq!(
            (status, body["error"].as_str()),
            (404, Some("no session `nope`"))
        );
        assert_eq!(get(&f, "/api/sessionz").0, 404);
        assert_eq!(get(&f, "/api/session/").0, 404);
    }

    #[test]
    fn an_empty_store_answers_every_route_with_empty_data() {
        let f = serve(Seed::default());
        let series = ok(&f, &format!("/api/series?{DAY}"));
        assert_eq!(series["series"][0]["total"], 0.0);
        assert_eq!(series["data_starts_at"], Value::Null);
        assert_eq!(
            ok(&f, &format!("/api/breakdown?by=pool&{DAY}"))["rows"],
            serde_json::json!([])
        );
        assert_eq!(ok(&f, "/api/invocations")["total"], 0);
        assert_eq!(ok(&f, "/api/sessions")["total"], 0);
        assert_eq!(
            ok(&f, "/api/quota/history")["entries"],
            serde_json::json!([])
        );
    }

    fn operator_prompt(session: &str, at: DateTime<Utc>) -> HookEvent {
        HookEvent {
            event_id: format!("e-{session}"),
            ts: clock::stamp(at),
            harness: HookHarness::Claude,
            session_id: session.into(),
            kind: HookKind::Prompt,
            project: Some("/p/a".into()),
            model: None,
            tool_name: None,
            tool_error: false,
            prompt_preview: Some("fix the login".into()),
            record_id: None,
            worker_id: None,
            role: None,
        }
    }

    fn sessions_of(day: &Value) -> Vec<&str> {
        day["operator"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["session_id"].as_str().unwrap())
            .collect()
    }

    fn journal_path(at: DateTime<Utc>) -> String {
        format!(
            "/api/journal?date={}&tz_offset=%2B00:00",
            at.date_naive().format("%Y-%m-%d")
        )
    }

    #[test]
    fn journal_answers_a_recent_day_from_the_hook_tail_in_memory() {
        let at = clock::now() - Duration::hours(1);
        let f = serve(Seed {
            hooks: vec![operator_prompt("s-mem", at)],
            ..Seed::default()
        });
        let day = ok(&f, &journal_path(at));
        assert_eq!(day["date"], at.date_naive().format("%Y-%m-%d"));
        assert_eq!(sessions_of(&day), ["s-mem"]);
        let filtered = ok(&f, &format!("{}&filter=project:/p/b", journal_path(at)));
        assert_eq!(sessions_of(&filtered), Vec::<&str>::new());
        assert_eq!(filtered["project"], "/p/b");
    }

    #[test]
    fn journal_answers_a_day_older_than_35_days_from_the_month_files() {
        let at = clock::now() - Duration::days(60);
        let f = serve(Seed {
            hooks: vec![operator_prompt("s-mem", clock::now())],
            ..Seed::default()
        });
        let dir = horch_core::telemetry::dir(&f._tmp.path().join("state"));
        std::fs::create_dir_all(&dir).unwrap();
        let line = serde_json::to_string(&operator_prompt("s-disk", at)).unwrap();
        let file = dir.join(format!("hooks-{}.jsonl", at.format("%Y-%m")));
        std::fs::write(file, line + "\n").unwrap();
        assert_eq!(sessions_of(&ok(&f, &journal_path(at))), ["s-disk"]);
    }

    #[test]
    fn journal_takes_the_offset_in_minutes_or_as_hh_mm() {
        let f = serve(Seed::default());
        let minutes = ok(&f, "/api/journal?date=2026-12-12&tz_offset=-90");
        let hh_mm = ok(&f, "/api/journal?date=2026-12-12&tz_offset=-01:30");
        assert_eq!(minutes, hh_mm);
        assert_eq!(minutes["from"], "2026-12-12T01:30:00Z");
    }

    #[test]
    fn journal_refuses_a_bad_date_offset_or_filter_with_400() {
        let f = serve(Seed::default());
        let cases = [
            ("date=2026-13-01", "2026-13-01"),
            ("date=2026-2-1", "2026-2-1"),
            ("tz_offset=soon", "soon"),
            ("tz_offset=%2B25:00", "+25:00"),
            ("tz_offset=1440", "1440"),
            ("filter=colour:red", "colour"),
            ("filter=model:opus", "model"),
            ("filter=project:/a,project:/b", "project"),
            ("filter=project", "project"),
        ];
        for (query, named) in cases {
            let path = format!("/api/journal?{query}");
            let (status, body) = get(&f, &path);
            assert_eq!(status, 400, "{path}: {body}");
            let message = body["error"].as_str().unwrap();
            assert!(message.contains(named), "{path}: {message}");
        }
    }
}
