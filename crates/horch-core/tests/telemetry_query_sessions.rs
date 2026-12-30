use std::path::Path;

use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::execution::legacy::{Record, KIND_ORCHESTRATOR};
use horch_core::execution::records::IDLE_TASK;
use horch_core::execution::ExecutionStatus;
use horch_core::execution::FailureKind;
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{QuotaFile, QuotaView};
use horch_core::telemetry::context::CompactionMark;
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::telemetry::query::*;
use horch_core::telemetry::store::{self, Table};
use horch_core::telemetry::{Event, TokenClasses};

const TOKENS: TokenClasses = TokenClasses {
    input: 1,
    cache_write_5m: 2,
    cache_write_1h: 4,
    cache_read: 8,
    output: 16,
    reasoning: 5,
};

fn now() -> DateTime<Utc> {
    clock::parse("2026-12-01T18:00:00Z").unwrap()
}

fn quota() -> QuotaView {
    QuotaView::new(QuotaFile::default(), now(), Policy::default(), true)
}

fn record(id: &str, started: &str, state: ExecutionStatus) -> Record {
    Record {
        record_id: id.into(),
        session_id: Some(format!("s-{id}")),
        agent: "claude".into(),
        tier: "sonnet".into(),
        model: "claude-sonnet-5-5".into(),
        role: format!("role-{id}"),
        status: "working".into(),
        task: "Run horch ledger claim.".into(),
        created_at: started.into(),
        updated_at: started.into(),
        project: Some("/p".into()),
        state: Some(state),
        ..Record::default()
    }
}

fn closed(id: &str, started: &str, finished: &str) -> Record {
    Record {
        finished_at: Some(finished.into()),
        ..record(id, started, ExecutionStatus::Done)
    }
}

fn failed() -> ExecutionStatus {
    ExecutionStatus::Failed {
        failure: FailureKind::Crashed,
    }
}

fn event(ts: &str, id: &str, cost: Option<f64>) -> Event {
    Event {
        ts: ts.into(),
        project: Some("/p".into()),
        record_id: id.into(),
        session_id: format!("s-{id}"),
        event_id: format!("e-{ts}"),
        role: format!("role-{id}"),
        teammate: "sonnet".into(),
        via: None,
        kind: "worker".into(),
        agent: "claude".into(),
        model: "claude-sonnet-5-5".into(),
        effort: None,
        phase: None,
        plan: None,
        subagent: false,
        delta: false,
        tool_nested: false,
        idle: false,
        tokens: TOKENS,
        cost_usd: cost,
        harness_cost: None,
        run: None,
    }
}

fn invocation(id: &str, ts: &str, record: Option<&str>) -> Invocation {
    Invocation {
        ts: ts.into(),
        invocation_id: id.into(),
        project: None,
        workspace: None,
        requested: "sonnet".into(),
        ran_as: Some("sonnet".into()),
        outcome: InvocationOutcome::Spawned,
        reason: None,
        agent: None,
        model: None,
        effort: None,
        phase: None,
        pool: None,
        pool_state: None,
        ran_pool: None,
        mode: InvocationMode::Fresh,
        replaces: None,
        run: None,
        task: None,
        record_id: record.map(String::from),
        role: None,
        by: InvokedBy::Operator,
        flags: Vec::new(),
        launch_ms: None,
        backfilled: false,
    }
}

fn range(from: &str, to: &str) -> TimeRange {
    TimeRange {
        from: Some(from.into()),
        to: Some(to.into()),
    }
}

fn filtered(pair: &str) -> SessionsQuery {
    SessionsQuery {
        filter: Filter::parse([pair]).unwrap(),
        ..SessionsQuery::default()
    }
}

fn run(records: &[Record], events: &[Event], q: &SessionsQuery) -> SessionsResponse {
    let table = crate::common::stored(events);
    query_sessions(records, &table, &[], &quota(), q, now()).unwrap()
}

fn ids(response: &SessionsResponse) -> Vec<&str> {
    response.rows.iter().map(|r| r.record_id.as_str()).collect()
}

fn error(q: &SessionsQuery) -> String {
    let table = Table::default();
    let err = query_sessions(&[], &table, &[], &quota(), q, now()).unwrap_err();
    format!("{err:#}")
}

#[test]
fn a_row_holds_the_whole_session_and_its_invocation() {
    let mut r = record("r1", "2026-12-01T17:12:00Z", ExecutionStatus::Running);
    r.via = Some("opus".into());
    r.substitution_reason = Some("claude 7d 79%".into());
    r.effort = Some("medium".into());
    r.plan = Some("golden".into());
    r.run = Some("telemetry-ui".into());
    r.task_id = Some("T-4".into());
    r.task = "x".repeat(61);
    r.updated_at = "2026-12-01T17:58:00Z".into();
    let events = [
        event("2026-12-01T17:58:00Z", "r1", Some(0.5)),
        event("2026-12-01T17:20:00Z", "r1", None),
        event("2026-12-01T17:59:00Z", "unknown", Some(9.0)),
    ];
    let invocations = [
        invocation("new", "2026-12-01T17:30:00Z", Some("r1")),
        invocation("old", "2026-12-01T17:12:00Z", Some("r1")),
        invocation("refused", "2026-12-01T17:40:00Z", None),
    ];
    let table = crate::common::stored(&events);
    let q = SessionsQuery {
        range: range("2026-12-01T17:30:00Z", "2026-12-01T18:00:00Z"),
        ..SessionsQuery::default()
    };
    let got = query_sessions(&[r], &table, &invocations, &quota(), &q, now()).unwrap();
    assert_eq!(
        got,
        SessionsResponse {
            from: "2026-12-01T17:30:00Z".into(),
            to: "2026-12-01T18:00:00Z".into(),
            total: 1,
            live_count: 1,
            limit: 200,
            offset: 0,
            rows: vec![SessionSummary {
                record_id: "r1".into(),
                session_id: Some("s-r1".into()),
                role: "role-r1".into(),
                teammate: "sonnet".into(),
                via: Some("opus".into()),
                substitution_reason: Some("claude 7d 79%".into()),
                kind: "worker".into(),
                agent: "claude".into(),
                model: "claude-sonnet-5-5".into(),
                effort: Some("medium".into()),
                phase: None,
                plan: Some("golden".into()),
                run: Some("telemetry-ui".into()),
                task_id: Some("T-4".into()),
                task_head: "x".repeat(60),
                project: Some("/p".into()),
                pool: "claude".into(),
                pool_state: "unknown".into(),
                status: "working".into(),
                live: true,
                idle: false,
                done: false,
                started_at: "2026-12-01T17:12:00Z".into(),
                updated_at: "2026-12-01T17:58:00Z".into(),
                finished_at: None,
                minutes: Some(48.0),
                tokens: TokenClasses {
                    input: 2,
                    cache_write_5m: 4,
                    cache_write_1h: 8,
                    cache_read: 16,
                    output: 32,
                    reasoning: 10,
                },
                fresh: 14,
                cost_usd: 0.5,
                unpriced_events: 1,
                rate_tokens_per_min: 6.2,
                rate_usd_per_hour: 6.0,
                last_event_at: Some("2026-12-01T17:58:00Z".into()),
                invocation_id: Some("new".into()),
            }],
        }
    );
}

#[test]
fn a_session_without_events_is_a_row_with_zero_usage() {
    let records = [record(
        "r1",
        "2026-12-01T17:00:00Z",
        ExecutionStatus::Starting,
    )];
    let got = run(&records, &[], &SessionsQuery::default());
    let row = &got.rows[0];
    assert_eq!(row.tokens, TokenClasses::default());
    assert_eq!((row.cost_usd, row.unpriced_events), (0.0, 0));
    assert_eq!((&row.last_event_at, &row.invocation_id), (&None, &None));
}

#[test]
fn search_matches_each_field_and_ignores_case() {
    let mut r = record("REC-id", "2026-12-01T17:00:00Z", ExecutionStatus::Running);
    r.role = "the-Role".into();
    r.tier = "the-Teammate".into();
    r.via = Some("the-Via".into());
    r.agent = "the-Agent".into();
    r.model = "the-Model".into();
    r.phase = Some("validation".parse().unwrap());
    r.plan = Some("the-Plan".into());
    r.run = Some("the-Run".into());
    r.task = "the-Task".into();
    r.project = Some("/the-Project".into());
    let other = record("other", "2026-12-01T17:00:00Z", ExecutionStatus::Running);
    let records = [r, other];
    for needle in [
        "THE-role",
        "the-teammate",
        "the-via",
        "the-agent",
        "the-model",
        "VALIDATION",
        "the-plan",
        "the-run",
        "the-task",
        "/the-project",
        "rec-ID",
        "  the-role ",
    ] {
        let q = SessionsQuery {
            q: Some(needle.into()),
            ..SessionsQuery::default()
        };
        let got = run(&records, &[], &q);
        assert_eq!(ids(&got), ["REC-id"], "{needle}");
        assert_eq!((got.total, got.live_count), (1, 1), "{needle}");
    }
    for (needle, total) in [("no such session", 0), ("s-REC-id", 0), ("", 2), (" ", 2)] {
        let q = SessionsQuery {
            q: Some(needle.into()),
            ..SessionsQuery::default()
        };
        assert_eq!(run(&records, &[], &q).total, total, "{needle:?}");
    }
}

#[test]
fn a_record_without_a_plan_takes_the_plan_of_its_task() {
    let mut r = record("r1", "2026-12-01T17:00:00Z", ExecutionStatus::Running);
    r.task = "Do ai_docs/plans/from-task.md".into();
    let got = run(&[r], &[], &filtered("plan:from-task"));
    assert_eq!(got.rows[0].plan.as_deref(), Some("from-task"));
}

fn sortable() -> (Vec<Record>, Vec<Event>) {
    let mut a = record("a", "2026-12-01T16:00:00Z", ExecutionStatus::Running);
    let mut b = closed("b", "2026-12-01T17:00:00Z", "2026-12-01T17:10:00Z");
    let mut c = closed("c", "2026-12-01T15:00:00Z", "2026-12-01T16:00:00Z");
    for (r, word, phase) in [
        (&mut a, "2", "plan"),
        (&mut b, "3", "validation"),
        (&mut c, "1", "implementation"),
    ] {
        r.tier = format!("t{word}");
        r.role = format!("r{word}");
        r.project = Some(format!("/p{word}"));
        r.model = format!("m{word}");
        r.run = Some(format!("run{word}"));
        r.phase = Some(phase.parse().unwrap());
    }
    c.state = Some(failed());
    let sized = |id: &str, n: u64| Event {
        tokens: TokenClasses {
            input: n,
            cache_read: 10 * n,
            output: 100 * n,
            ..TokenClasses::default()
        },
        ..event("2026-12-01T17:59:00Z", id, Some(n as f64))
    };
    let events = vec![sized("a", 1), sized("b", 2), sized("c", 3)];
    (vec![b, c, a], events)
}

#[test]
fn each_sort_orders_the_rows_in_both_directions() {
    let (records, events) = sortable();
    for (sort, ascending) in [
        (SessionSort::StartedAt, ["c", "a", "b"]),
        (SessionSort::Cost, ["a", "b", "c"]),
        (SessionSort::Tokens, ["a", "b", "c"]),
        (SessionSort::Fresh, ["a", "b", "c"]),
        (SessionSort::CacheRead, ["a", "b", "c"]),
        (SessionSort::Output, ["a", "b", "c"]),
        (SessionSort::Minutes, ["b", "c", "a"]),
        (SessionSort::Teammate, ["c", "a", "b"]),
        (SessionSort::Role, ["c", "a", "b"]),
        (SessionSort::Project, ["c", "a", "b"]),
        (SessionSort::Model, ["c", "a", "b"]),
        (SessionSort::Phase, ["c", "a", "b"]),
        (SessionSort::Run, ["c", "a", "b"]),
        (SessionSort::State, ["a", "b", "c"]),
    ] {
        let mut q = SessionsQuery {
            sort,
            dir: SortDir::Asc,
            ..SessionsQuery::default()
        };
        assert_eq!(ids(&run(&records, &events, &q)), ascending, "{sort:?} asc");
        q.dir = SortDir::Desc;
        let mut descending = ascending;
        descending.reverse();
        assert_eq!(
            ids(&run(&records, &events, &q)),
            descending,
            "{sort:?} desc"
        );
    }
}

#[test]
fn the_default_order_starts_with_the_newest_and_a_tie_orders_by_record() {
    let at = "2026-12-01T17:00:00Z";
    let records = [
        record("b", at, ExecutionStatus::Running),
        record("a", at, ExecutionStatus::Running),
        record("new", "2026-12-01T12:30:00-05:00", ExecutionStatus::Running),
    ];
    let got = run(&records, &[], &SessionsQuery::default());
    assert_eq!(ids(&got), ["new", "a", "b"]);
}

#[test]
fn a_page_holds_the_limit_and_the_counts_hold_every_match() {
    let records: Vec<Record> = (0..5)
        .map(|i| {
            record(
                &format!("r{i}"),
                &format!("2026-12-01T17:0{i}:00Z"),
                ExecutionStatus::Running,
            )
        })
        .collect();
    for (limit, offset, want) in [
        (2, 0, vec!["r4", "r3"]),
        (2, 4, vec!["r0"]),
        (2, 5, vec![]),
        (1000, 0, vec!["r4", "r3", "r2", "r1", "r0"]),
    ] {
        let q = SessionsQuery {
            limit,
            offset,
            ..SessionsQuery::default()
        };
        let got = run(&records, &[], &q);
        assert_eq!(ids(&got), want, "{limit} {offset}");
        assert_eq!((got.total, got.live_count), (5, 5));
        assert_eq!((got.limit, got.offset), (limit, offset));
    }
}

#[test]
fn a_bad_limit_or_range_is_an_error_that_names_it() {
    for limit in [0, MAX_LIMIT + 1] {
        let q = SessionsQuery {
            limit,
            ..SessionsQuery::default()
        };
        assert!(error(&q).contains(&format!("limit `{limit}`")));
    }
    let q = SessionsQuery {
        range: range("2026-12-01T18:00:00Z", "2026-12-01T17:00:00Z"),
        ..SessionsQuery::default()
    };
    assert!(error(&q).contains("2026-12-01T17:00:00Z"));
}

#[test]
fn live_only_keeps_the_live_sessions() {
    let started = "2026-12-01T17:00:00Z";
    let records = [
        record("running", started, ExecutionStatus::Running),
        record("starting", started, ExecutionStatus::Starting),
        record("planned", started, ExecutionStatus::Planned),
        closed("done", started, "2026-12-01T17:10:00Z"),
        record("failed", started, failed()),
    ];
    let all = run(&records, &[], &SessionsQuery::default());
    assert_eq!((all.total, all.live_count), (5, 2));
    let words: Vec<(&str, &str, bool, bool)> = (all.rows.iter())
        .map(|r| (r.record_id.as_str(), r.status.as_str(), r.live, r.done))
        .collect();
    assert_eq!(
        words,
        [
            ("done", "done", false, true),
            ("failed", "failed", false, false),
            ("planned", "planned", false, false),
            ("running", "working", true, false),
            ("starting", "working", true, false),
        ]
    );
    let q = SessionsQuery {
        live_only: true,
        ..SessionsQuery::default()
    };
    let live = run(&records, &[], &q);
    assert_eq!(ids(&live), ["running", "starting"]);
    assert_eq!((live.total, live.live_count), (2, 2));
}

#[test]
fn only_a_live_session_without_work_or_a_recent_event_is_idle() {
    let started = "2026-12-01T10:00:00Z";
    let mut waiting = record("waiting", started, ExecutionStatus::Running);
    waiting.task = IDLE_TASK.into();
    let mut closed_idle = closed("closed", started, "2026-12-01T17:55:00Z");
    closed_idle.task = IDLE_TASK.into();
    let records = [
        record("busy", started, ExecutionStatus::Running),
        record("quiet", started, ExecutionStatus::Running),
        waiting,
        closed_idle,
    ];
    let events = [
        event("2026-12-01T17:50:00Z", "busy", None),
        event("2026-12-01T17:49:59Z", "quiet", None),
        event("2026-12-01T17:59:00Z", "waiting", None),
    ];
    let q = SessionsQuery {
        sort: SessionSort::State,
        dir: SortDir::Asc,
        ..SessionsQuery::default()
    };
    let got = run(&records, &events, &q);
    let idle: Vec<(&str, bool)> = (got.rows.iter())
        .map(|r| (r.record_id.as_str(), r.idle))
        .collect();
    assert_eq!(
        idle,
        [
            ("busy", false),
            ("quiet", true),
            ("waiting", true),
            ("closed", false)
        ]
    );
}

#[test]
fn a_live_session_ends_at_now_and_a_closed_one_at_its_best_known_end() {
    let started = "2026-12-01T10:00:00Z";
    let mut updated = record("updated", started, ExecutionStatus::Done);
    updated.updated_at = "2026-12-01T10:40:00Z".into();
    let mut last = updated.clone();
    last.record_id = "last".into();
    let mut live = closed("live", started, "2026-12-01T10:05:00Z");
    live.state = Some(ExecutionStatus::Running);
    let records = [
        closed("finished", started, "2026-12-01T10:10:00Z"),
        last,
        live,
        updated,
    ];
    let events = [
        event("2026-12-01T10:20:00Z", "finished", None),
        event("2026-12-01T10:20:00Z", "last", None),
        event("2026-12-01T10:20:00Z", "live", None),
    ];
    let got = run(&records, &events, &SessionsQuery::default());
    let minutes: Vec<(&str, Option<f64>)> = (got.rows.iter())
        .map(|r| (r.record_id.as_str(), r.minutes))
        .collect();
    assert_eq!(
        minutes,
        [
            ("finished", Some(10.0)),
            ("last", Some(20.0)),
            ("live", Some(480.0)),
            ("updated", Some(40.0)),
        ]
    );
}

#[test]
fn the_window_keeps_each_session_that_overlaps_it() {
    let records = [
        closed("before", "2026-11-30T10:00:00Z", "2026-12-01T00:00:00Z"),
        closed("midnight", "2026-11-30T23:50:00Z", "2026-12-01T00:10:00Z"),
        closed("instant", "2026-12-01T00:00:00Z", "2026-12-01T00:00:00Z"),
        closed("inside", "2026-12-01T10:00:00Z", "2026-12-01T11:00:00Z"),
        closed("across", "2026-11-29T10:00:00Z", "2026-12-03T00:00:00Z"),
        closed("after", "2026-12-02T00:00:00Z", "2026-12-02T01:00:00Z"),
        closed("no start", "soon", "2026-12-01T11:00:00Z"),
        closed("no end", "2026-12-01T12:00:00Z", "soon"),
    ];
    let day = |from: &str, to: &str| SessionsQuery {
        range: range(from, to),
        sort: SessionSort::StartedAt,
        dir: SortDir::Asc,
        ..SessionsQuery::default()
    };
    let got = run(&records, &[], &day("2026-12-01", "2026-12-02"));
    assert_eq!(
        ids(&got),
        ["across", "midnight", "instant", "inside", "no end"]
    );
    let got = run(&records, &[], &day("2026-11-30", "2026-12-01"));
    assert_eq!(ids(&got), ["across", "before", "midnight"]);
}

#[test]
fn a_filter_matches_the_record_on_each_key() {
    let mut r = record("r1", "2026-12-01T17:00:00Z", ExecutionStatus::Running);
    r.via = Some("opus".into());
    r.phase = Some("plan".parse().unwrap());
    r.effort = Some("high".into());
    r.plan = Some("big".into());
    r.run = Some("telemetry-ui".into());
    r.kind = KIND_ORCHESTRATOR.into();
    let mut other = record("other", "2026-11-30T12:00:00Z", ExecutionStatus::Running);
    other.tier = "haiku".into();
    other.agent = "codex".into();
    other.model = "gpt-6.2-sol".into();
    other.project = None;
    let records = [r, other];
    for pair in [
        "teammate:sonnet",
        "via:opus",
        "phase:plan",
        "agent:claude",
        "model:claude-sonnet-5-5",
        "effort:high",
        "project:/p",
        "plan:big",
        "run:telemetry-ui",
        "kind:orchestrator",
        "pool:claude",
        "role:role-r1",
        "record:r1",
        "date:2026-12-01",
        "hour:17",
        "weekday:2",
    ] {
        assert_eq!(ids(&run(&records, &[], &filtered(pair))), ["r1"], "{pair}");
    }
    for pair in [
        "project:-",
        "run:-",
        "via:-",
        "phase:-",
        "effort:-",
        "plan:-",
    ] {
        assert_eq!(
            ids(&run(&records, &[], &filtered(pair))),
            ["other"],
            "{pair}"
        );
    }
    let both = filtered("teammate:sonnet,teammate:haiku");
    assert_eq!(run(&records, &[], &both).total, 2);
    let neither = filtered("teammate:sonnet,agent:codex");
    assert_eq!(run(&records, &[], &neither).total, 0);
    assert_eq!(run(&records, &[], &filtered("record:unknown")).total, 0);
}

#[test]
fn a_filter_matches_a_session_that_has_a_matching_event_in_the_window() {
    let records = [
        closed("r1", "2026-11-30T23:50:00Z", "2026-12-01T00:10:00Z"),
        closed("r2", "2026-11-30T23:50:00Z", "2026-12-01T00:10:00Z"),
    ];
    let mut haiku = event("2026-12-01T00:05:00Z", "r1", Some(0.1));
    haiku.model = "claude-haiku-5-5".into();
    let events = [event("2026-11-30T23:55:00Z", "r1", Some(1.0)), haiku];
    for pair in ["model:claude-haiku-5-5", "date:2026-12-01", "hour:0"] {
        let got = run(&records, &events, &filtered(pair));
        assert_eq!(ids(&got), ["r1"], "{pair}");
        assert!((got.rows[0].cost_usd - 1.1).abs() < 1e-12, "{pair}");
    }
    let early = SessionsQuery {
        range: range("2026-11-30T00:00:00Z", "2026-12-01T00:00:00Z"),
        ..filtered("model:claude-haiku-5-5")
    };
    assert_eq!(run(&records, &events, &early).total, 0);
}

fn write(dir: &Path, date: &str, events: &[Event]) {
    let lines: String = (events.iter())
        .map(|e| serde_json::to_string(e).unwrap() + "\n")
        .collect();
    std::fs::write(dir.join(format!("events-{date}.jsonl")), lines).unwrap();
}

fn scan(dir: &Path, r: &Record, last: Option<&str>) -> Vec<String> {
    (store::session_events(dir, r, last, now()).into_iter())
        .map(|e| e.event_id)
        .collect()
}

fn named(id: &str, ts: &str, record: &str) -> Event {
    Event {
        event_id: id.into(),
        ..event(ts, record, Some(0.1))
    }
}

#[test]
fn the_scan_reads_a_session_that_crosses_midnight_in_time_order() {
    let tmp = tempfile::tempdir().unwrap();
    write(
        tmp.path(),
        "2026-11-30",
        &[
            named("late", "2026-11-30T23:59:00Z", "r1"),
            named("tie 1", "2026-11-30T23:55:00Z", "r1"),
            named("other", "2026-11-30T23:56:00Z", "r2"),
            named("tie 2", "2026-11-30T23:55:00Z", "r1"),
            named("late", "2026-11-30T23:59:00Z", "r1"),
        ],
    );
    write(
        tmp.path(),
        "2026-12-01",
        &[named("next day", "2026-12-01T00:05:00Z", "r1")],
    );
    let r = closed("r1", "2026-11-30T23:50:00Z", "2026-12-01T00:10:00Z");
    assert_eq!(
        scan(tmp.path(), &r, None),
        ["tie 1", "tie 2", "late", "next day"]
    );
}

#[test]
fn the_scan_opens_only_the_files_from_the_start_date_to_the_end_date() {
    let tmp = tempfile::tempdir().unwrap();
    for date in ["2026-11-28", "2026-11-29", "2026-11-30", "2026-12-01"] {
        let ts = format!("{date}T12:00:00Z");
        write(tmp.path(), date, &[named(date, &ts, "r1")]);
    }
    write(tmp.path(), "undated", &[named("undated", "soon", "r1")]);
    let done = record("r1", "2026-11-29T10:00:00Z", ExecutionStatus::Done);
    let mut finished = done.clone();
    finished.finished_at = Some("2026-11-29T23:00:00Z".into());
    let mut live = done.clone();
    live.state = Some(ExecutionStatus::Running);
    let one = vec!["2026-11-29"];
    let two = vec!["2026-11-29", "2026-11-30"];
    let three = vec!["2026-11-29", "2026-11-30", "2026-12-01"];
    let last = Some("2026-11-30T12:00:00Z");
    for (name, r, last, want) in [
        ("updated_at", &done, None, &one),
        ("last event", &done, last, &two),
        ("finished_at", &finished, None, &one),
        ("an event after finished_at", &finished, last, &two),
        ("live", &live, None, &three),
        ("live with a last event", &live, last, &three),
    ] {
        assert_eq!(&scan(tmp.path(), r, last), want, "{name}");
    }
}

#[test]
fn the_scan_of_an_unknown_record_or_an_unknown_start_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let r = record("r1", "2026-12-01T10:00:00Z", ExecutionStatus::Running);
    assert!(scan(&tmp.path().join("missing"), &r, None).is_empty());
    write(
        tmp.path(),
        "2026-12-01",
        &[named("e1", "2026-12-01T11:00:00Z", "r1")],
    );
    assert_eq!(scan(tmp.path(), &r, None), ["e1"]);
    let unknown = record("r9", "2026-12-01T10:00:00Z", ExecutionStatus::Running);
    assert!(scan(tmp.path(), &unknown, None).is_empty());
    let undated = record("r1", "soon", ExecutionStatus::Running);
    assert!(scan(tmp.path(), &undated, None).is_empty());
}

fn detail(r: &Record, events: &[Event]) -> SessionDetail {
    build_session_detail(r, events, None, None, None, &quota(), now())
}

#[test]
fn each_turn_holds_its_cumulative_cost_and_context() {
    let r = closed("r1", "2026-12-01T10:00:00Z", "2026-12-01T10:30:00Z");
    let mut unpriced = event("2026-12-01T10:02:00Z", "r1", None);
    unpriced.delta = true;
    let mut subagent = event("2026-12-01T10:03:00Z", "r1", Some(0.25));
    subagent.subagent = true;
    subagent.model = "claude-haiku-5-5".into();
    let events = [
        event("2026-12-01T10:01:00Z", "r1", Some(0.5)),
        unpriced,
        subagent,
    ];
    let got = detail(&r, &events);
    let turn = |index: usize, minute: usize, cost: Option<f64>, total: f64| SessionTurn {
        index,
        ts: format!("2026-12-01T10:0{minute}:00Z"),
        event_id: format!("e-2026-12-01T10:0{minute}:00Z"),
        model: "claude-sonnet-5-5".into(),
        subagent: false,
        delta: false,
        tokens: TOKENS,
        cost_usd: cost,
        cumulative_cost_usd: total,
        context_tokens: Some(31),
    };
    assert_eq!(
        got.turns,
        [
            turn(1, 1, Some(0.5), 0.5),
            SessionTurn {
                delta: true,
                ..turn(2, 2, None, 0.5)
            },
            SessionTurn {
                subagent: true,
                model: "claude-haiku-5-5".into(),
                context_tokens: None,
                ..turn(3, 3, Some(0.25), 0.75)
            },
        ]
    );
    assert_eq!(got.session.cost_usd, 0.75);
    assert_eq!(got.session.unpriced_events, 1);
    assert_eq!(got.session.minutes, Some(30.0));
}

#[test]
fn the_session_of_a_detail_is_its_row_in_the_list() {
    let r = record("r1", "2026-12-01T10:00:00Z", ExecutionStatus::Running);
    let events = [
        event("2026-12-01T17:57:00Z", "r1", Some(0.5)),
        event("2026-12-01T17:58:00Z", "r1", None),
    ];
    let invocations = [invocation("i1", "2026-12-01T10:00:00Z", Some("r1"))];
    let linked = invocations_by_record(&invocations)["r1"];
    let table = crate::common::stored(&events);
    let records = [r.clone()];
    let q = SessionsQuery::default();
    let list = query_sessions(&records, &table, &invocations, &quota(), &q, now()).unwrap();
    let got = build_session_detail(&r, &events, Some(linked), None, None, &quota(), now());
    assert_eq!(got.session, list.rows[0]);
    assert_eq!(got.invocation.as_ref(), Some(linked));
}

#[test]
fn a_detail_holds_the_context_and_the_task_that_it_is_given() {
    let r = record("r1", "2026-12-01T10:00:00Z", ExecutionStatus::Running);
    let context = SessionContext {
        current_tokens: None,
        threshold: Some(300_000),
        window: Some(1_000_000),
        provisional: false,
        pending: true,
        compactions: vec![CompactionMark {
            at: "2026-12-01T17:40:00Z".into(),
            offset: 412_000,
            trigger: Some("auto".into()),
            pre_tokens: Some(168_000),
            post_tokens: Some(42_000),
        }],
    };
    let task = TaskMeta {
        run: Some("telemetry-ui".into()),
        task_id: "T-4".into(),
        title: "Title".into(),
        status: "working".into(),
    };
    let (c, t) = (Some(context.clone()), Some(task.clone()));
    let got = build_session_detail(&r, &[], None, c, t, &quota(), now());
    assert_eq!((got.context, got.task), (Some(context), Some(task)));
    assert_eq!((got.turns, got.invocation), (Vec::new(), None));

    let bare = detail(&r, &[]);
    assert_eq!((bare.context, bare.task), (None, None));
    assert_eq!(bare.session.last_event_at, None);
    assert_eq!(bare.session.minutes, Some(480.0));
}
