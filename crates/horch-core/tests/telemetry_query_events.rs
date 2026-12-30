use std::collections::{BTreeSet, HashMap};

use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::execution::legacy::Record;
use horch_core::execution::ExecutionStatus;
use horch_core::telemetry::query::*;
use horch_core::telemetry::store::Table;
use horch_core::telemetry::{Event, TokenClasses};
use serde_json::{json, Value};

fn now() -> DateTime<Utc> {
    clock::parse("2026-12-01T18:00:00Z").unwrap()
}

fn event(ts: &str, record: &str, cost: Option<f64>) -> Event {
    Event {
        ts: ts.into(),
        project: Some("/p".into()),
        record_id: record.into(),
        session_id: format!("s-{record}"),
        event_id: format!("e-{ts}-{record}"),
        role: "sonnet-1".into(),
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
        tokens: TokenClasses {
            input: 1,
            cache_write_5m: 2,
            cache_write_1h: 4,
            cache_read: 8,
            output: 16,
            reasoning: 5,
        },
        cost_usd: cost,
        harness_cost: None,
        run: None,
    }
}

fn opus(ts: &str, record: &str, cost: Option<f64>) -> Event {
    Event {
        teammate: "opus".into(),
        role: "opus-1".into(),
        via: Some("sonnet".into()),
        kind: "orchestrator".into(),
        agent: "codex".into(),
        model: "gpt-6.2-sol".into(),
        effort: Some("high".into()),
        phase: Some("plan".into()),
        project: Some("/a,b:c".into()),
        plan: Some("big".into()),
        run: Some("telemetry-ui".into()),
        ..event(ts, record, cost)
    }
}

fn range(from: &str, to: &str) -> TimeRange {
    TimeRange {
        from: Some(from.into()),
        to: Some(to.into()),
    }
}

fn filter(params: &[&str]) -> Filter<EventKey> {
    Filter::parse(params.iter().copied()).unwrap()
}

fn filter_error(param: &str) -> String {
    format!("{:#}", Filter::<EventKey>::parse([param]).unwrap_err())
}

fn series(events: &[Event], q: &SeriesQuery) -> Value {
    let table = crate::common::stored(events);
    serde_json::to_value(query_series(&table, q, now()).unwrap()).unwrap()
}

fn hours(metric: Metric) -> SeriesQuery {
    SeriesQuery {
        metric,
        bucket: Bucket::Hour,
        range: range("2026-12-01T10:00:00Z", "2026-12-01T13:00:00Z"),
        ..SeriesQuery::default()
    }
}

#[test]
fn each_metric_sums_its_own_amount_and_keeps_empty_buckets() {
    let events = [
        event("2026-12-01T10:00:00Z", "r1", Some(0.5)),
        event("2026-12-01T10:59:59Z", "r1", None),
        event("2026-12-01T12:30:00Z", "r1", Some(2.0)),
    ];
    for (metric, values, total) in [
        (Metric::Cost, json!([0.5, 0.0, 2.0]), json!(2.5)),
        (Metric::Tokens, json!([62, 0, 31]), json!(93)),
        (Metric::Fresh, json!([14, 0, 7]), json!(21)),
        (Metric::CacheRead, json!([16, 0, 8]), json!(24)),
        (Metric::Output, json!([32, 0, 16]), json!(48)),
        (Metric::Events, json!([2, 0, 1]), json!(3)),
    ] {
        let want = json!({
            "metric": metric.as_str(),
            "bucket": "1h",
            "from": "2026-12-01T10:00:00Z",
            "to": "2026-12-01T13:00:00Z",
            "data_starts_at": "2026-12-01T10:00:00Z",
            "buckets": ["2026-12-01T10:00:00Z", "2026-12-01T11:00:00Z", "2026-12-01T12:00:00Z"],
            "series": [{"key": "total", "values": values, "total": total, "unpriced_events": 1}],
        });
        assert_eq!(series(&events, &hours(metric)), want, "{metric:?}");
    }
}

#[test]
fn every_bucket_floors_to_its_utc_boundary() {
    for (bucket, first, second) in [
        (
            Bucket::FiveMinutes,
            "2026-11-26T10:05:00Z",
            "2026-11-26T10:10:00Z",
        ),
        (Bucket::Hour, "2026-11-26T10:00:00Z", "2026-11-26T11:00:00Z"),
        (Bucket::Day, "2026-11-26T00:00:00Z", "2026-11-27T00:00:00Z"),
        (Bucket::Week, "2026-11-23T00:00:00Z", "2026-11-30T00:00:00Z"),
    ] {
        let q = SeriesQuery {
            metric: Metric::Events,
            bucket,
            range: range("2026-11-26T10:07:31Z", "2026-12-01T18:00:00Z"),
            ..SeriesQuery::default()
        };
        let got = series(&[event("2026-11-26T10:07:31Z", "r1", None)], &q);
        assert_eq!(got["buckets"][0], first, "{bucket:?}");
        assert_eq!(got["buckets"][1], second, "{bucket:?}");
        assert_eq!(got["series"][0]["values"][0], 1, "{bucket:?}");
        let lens =
            [&got["buckets"], &got["series"][0]["values"]].map(|v| v.as_array().unwrap().len());
        assert_eq!(lens[0], lens[1], "{bucket:?}");
    }
}

#[test]
fn auto_picks_the_bucket_from_the_span() {
    for (from, want) in [
        ("2026-12-01T12:00:00Z", "5m"),
        ("2026-12-01T11:59:59Z", "1h"),
        ("2026-11-29T18:00:00Z", "1h"),
        ("2026-11-29T17:59:59Z", "1d"),
        ("2026-09-02T18:00:00Z", "1d"),
        ("2026-09-02T17:59:59Z", "1w"),
    ] {
        let q = SeriesQuery {
            range: range(from, "2026-12-01T18:00:00Z"),
            ..SeriesQuery::default()
        };
        assert_eq!(series(&[], &q)["bucket"], want, "{from}");
    }
}

#[test]
fn the_window_includes_from_and_excludes_to() {
    let events = [
        event("2026-12-01T09:59:59Z", "r1", None),
        event("2026-12-01T10:00:00Z", "r1", None),
        event("2026-12-01T12:59:59Z", "r1", None),
        event("2026-12-01T13:00:00Z", "r1", None),
        event("soon", "r1", None),
        event("", "r1", None),
    ];
    let got = series(&events, &hours(Metric::Events));
    assert_eq!(got["series"][0]["values"], json!([1, 0, 1]));
    assert_eq!(got["data_starts_at"], "2026-12-01T09:59:59Z");
}

#[test]
fn the_default_range_is_the_last_thirty_days() {
    let got = series(&[], &SeriesQuery::default());
    assert_eq!(got["from"], "2026-11-01T18:00:00Z");
    assert_eq!(got["to"], "2026-12-01T18:00:00Z");
    assert_eq!(got["bucket"], "1d");
    assert_eq!(got["buckets"].as_array().unwrap().len(), 31);
    assert_eq!(got["data_starts_at"], Value::Null);
    assert_eq!(got["series"][0]["total"], 0.0);
}

#[test]
fn a_bad_range_is_an_error_that_names_it() {
    let table = Table::default();
    for (range, want) in [
        (
            range("2026-12-01T10:00:00Z", "2026-12-01T10:00:00Z"),
            "2026-12-01T10:00:00Z",
        ),
        (
            range("yesterday", "2026-12-01T10:00:00Z"),
            "from `yesterday`",
        ),
        (range("2026-12-01T10:00:00Z", "later"), "to `later`"),
    ] {
        let q = SeriesQuery {
            range,
            ..SeriesQuery::default()
        };
        let err = format!("{:#}", query_series(&table, &q, now()).unwrap_err());
        assert!(err.contains(want), "{err}");
    }
}

#[test]
fn a_range_with_too_many_buckets_is_an_error() {
    let q = SeriesQuery {
        bucket: Bucket::FiveMinutes,
        range: range("0001-01-01T00:00:00Z", "9999-12-31T23:59:59Z"),
        ..SeriesQuery::default()
    };
    let err = query_series(&Table::default(), &q, now()).unwrap_err();
    assert!(err.to_string().contains("bucket `5m`"), "{err}");
}

#[test]
fn a_series_per_key_is_sorted_by_total_then_key() {
    let events = [
        event("2026-12-01T10:10:00Z", "r1", Some(1.0)),
        opus("2026-12-01T11:10:00Z", "r2", Some(3.0)),
        opus("2026-12-01T12:10:00Z", "r2", None),
        Event {
            teammate: "haiku".into(),
            ..event("2026-12-01T10:10:00Z", "r3", Some(1.0))
        },
    ];
    let q = SeriesQuery {
        by: Some(EventKey::Teammate),
        ..hours(Metric::Cost)
    };
    let got = series(&events, &q);
    assert_eq!(
        got["series"],
        json!([
            {"key": "opus", "values": [0.0, 3.0, 0.0], "total": 3.0, "unpriced_events": 1},
            {"key": "haiku", "values": [1.0, 0.0, 0.0], "total": 1.0, "unpriced_events": 0},
            {"key": "sonnet", "values": [1.0, 0.0, 0.0], "total": 1.0, "unpriced_events": 0},
        ])
    );
}

fn matched(param: &str) -> Vec<&'static str> {
    let events = [
        event("2026-12-01T10:10:00Z", "r1", Some(1.0)),
        opus("2026-11-29T11:10:00Z", "r2", Some(1.0)),
    ];
    let q = BreakdownQuery {
        by: vec![EventKey::Record],
        filter: filter(&[param]),
        ..BreakdownQuery::default()
    };
    let keys = breakdown(&events, &q)["rows"].clone();
    ["r1", "r2"]
        .into_iter()
        .filter(|r| keys.as_array().unwrap().iter().any(|k| k["key"] == *r))
        .collect()
}

#[test]
fn every_event_key_filters() {
    let mut seen = BTreeSet::new();
    for (key, first, second) in [
        ("teammate", "sonnet", "opus"),
        ("via", "-", "sonnet"),
        ("phase", "-", "plan"),
        ("agent", "claude", "codex"),
        ("model", "claude-sonnet-5-5", "gpt-6.2-sol"),
        ("effort", "-", "high"),
        ("project", "/p", "/a%2Cb%3ac"),
        ("plan", "-", "big"),
        ("run", "-", "telemetry-ui"),
        ("kind", "worker", "orchestrator"),
        ("pool", "claude", "codex"),
        ("role", "sonnet-1", "opus-1"),
        ("record", "r1", "r2"),
        ("date", "2026-12-01", "2026-11-29"),
        ("hour", "10", "11"),
        ("weekday", "2", "0"),
    ] {
        seen.insert(key);
        assert_eq!(matched(&format!("{key}:{first}")), ["r1"], "{key}");
        assert_eq!(matched(&format!("{key}:{second}")), ["r2"], "{key}");
        let both = format!("{key}:{first},{key}:{second}");
        assert_eq!(matched(&both), ["r1", "r2"], "{key}");
    }
    let all: BTreeSet<&str> = EventKey::ALL.iter().map(|k| k.as_str()).collect();
    assert_eq!(seen, all);
}

#[test]
fn filters_and_across_keys_and_or_within_a_key() {
    assert_eq!(matched("teammate:opus,agent:claude"), [""; 0]);
    assert_eq!(
        matched("teammate:opus,teammate:sonnet,agent:claude"),
        ["r1"]
    );
    assert_eq!(matched("teammate:nobody"), [""; 0]);
    assert_eq!(matched("hour:9,hour:010"), ["r1"]);
    assert_eq!(
        filter(&["teammate:opus", "agent:codex,teammate:sonnet"]),
        filter(&["teammate:opus,teammate:sonnet,agent:codex"])
    );
    assert!(filter(&["", ","]).is_empty());
}

#[test]
fn a_bad_filter_is_an_error_that_names_it() {
    for (param, want) in [
        ("color:red", "unknown event key `color`"),
        ("teammate", "filter `teammate` is not key:value"),
        ("teammate:%zz", "invalid percent escape in `%zz`"),
        ("teammate:a%2", "invalid percent escape in `a%2`"),
        ("teammate:%", "invalid percent escape in `%`"),
        ("teammate:%ff", "`%ff` is not UTF-8"),
        ("hour:24", "invalid hour `24`"),
        ("hour:-1", "invalid hour `-1`"),
        ("weekday:7", "invalid weekday `7`"),
        ("weekday:Mon", "invalid weekday `Mon`"),
        ("date:2026-13-01", "invalid date `2026-13-01`"),
    ] {
        let err = filter_error(param);
        assert!(err.contains(want), "{param}: {err}");
    }
    let err = Filter::<InvocationKey>::parse(["via:x"]).unwrap_err();
    assert!(format!("{err:#}").contains("unknown invocation key `via`"));
}

#[test]
fn by_takes_one_or_two_known_keys() {
    assert_eq!(parse_by::<EventKey>("pool").unwrap(), [EventKey::Pool]);
    assert_eq!(
        parse_by::<InvocationKey>("ran_as, hour").unwrap(),
        [InvocationKey::RanAs, InvocationKey::Hour]
    );
    for raw in ["", "pool,", "pool,run,plan", "pool,color"] {
        let err = format!("{:#}", parse_by::<EventKey>(raw).unwrap_err());
        assert!(err.contains(&format!("by `{raw}`")), "{err}");
    }
}

fn done() -> BTreeSet<String> {
    ["r1", "r2", "never"].map(String::from).into()
}

fn minutes() -> HashMap<String, f64> {
    [("r1", 10.0), ("r2", 40.0), ("r3", 20.0)]
        .map(|(id, m)| (id.to_string(), m))
        .into()
}

fn breakdown(events: &[Event], q: &BreakdownQuery) -> Value {
    let table = crate::common::stored(events);
    let got = query_breakdown(&table, &done(), &minutes(), q, now()).unwrap();
    serde_json::to_value(got).unwrap()
}

fn fleet() -> Vec<Event> {
    let mut idle = event("2026-12-01T10:02:00Z", "r3", Some(1.0));
    idle.idle = true;
    vec![
        event("2026-12-01T10:00:00Z", "r1", Some(2.0)),
        event("2026-12-01T10:01:00Z", "r1", Some(1.0)),
        idle,
        opus("2026-12-01T10:03:00Z", "r2", Some(4.0)),
        opus("2026-12-01T10:04:00Z", "r4", None),
    ]
}

fn tokens(n: u64) -> Value {
    json!({
        "input": n, "cache_write_5m": 2 * n, "cache_write_1h": 4 * n,
        "cache_read": 8 * n, "output": 16 * n, "reasoning": 5 * n,
    })
}

#[test]
fn a_one_key_breakdown_has_rows_unpriced_models_and_totals() {
    let q = BreakdownQuery {
        by: vec![EventKey::Teammate],
        ..BreakdownQuery::default()
    };
    let hit = 8.0 / 15.0;
    let want = json!({
        "from": "2026-11-01T18:00:00Z",
        "to": "2026-12-01T18:00:00Z",
        "by": ["teammate"],
        "data_starts_at": "2026-12-01T10:00:00Z",
        "rows": [
            {"key": "opus", "tokens": tokens(2), "cost_usd": 4.0, "share": 0.5,
             "records": 2, "done": 1, "cache_hit": hit, "cost_per_done": 4.0,
             "median_minutes": 40.0, "unpriced_events": 1, "events": 2},
            {"key": "sonnet", "tokens": tokens(3), "cost_usd": 4.0, "share": 0.5,
             "records": 2, "done": 1, "cache_hit": hit, "cost_per_done": 3.0,
             "median_minutes": 15.0, "unpriced_events": 0, "events": 3},
        ],
        "unpriced": [{"model": "gpt-6.2-sol", "events": 1, "tokens": tokens(1),
                      "last_event_at": "2026-12-01T10:04:00Z"}],
        "totals": {"tokens": tokens(5), "cost_usd": 8.0, "records": 4, "done": 2,
                   "cache_hit": hit, "cost_per_done": 3.5, "orchestrator_share": 0.5,
                   "idle_spend_share": 0.125, "unpriced_events": 1, "events": 5},
    });
    assert_eq!(breakdown(&fleet(), &q), want);
}

#[test]
fn a_two_key_breakdown_is_a_sparse_pivot() {
    let q = BreakdownQuery {
        by: vec![EventKey::Teammate, EventKey::Record],
        ..BreakdownQuery::default()
    };
    let got = breakdown(&fleet(), &q);
    assert_eq!(got["by"], json!(["teammate", "record"]));
    assert_eq!(got["row_keys"], json!(["opus", "sonnet"]));
    assert_eq!(got["col_keys"], json!(["r2", "r1", "r3", "r4"]));
    let cells = got["cells"].as_array().unwrap();
    let at: Vec<(&str, &str, f64)> = cells
        .iter()
        .map(|c| {
            let text = |k: &str| c[k].as_str().unwrap();
            (text("row"), text("col"), c["cost_usd"].as_f64().unwrap())
        })
        .collect();
    assert_eq!(
        at,
        [
            ("opus", "r2", 4.0),
            ("opus", "r4", 0.0),
            ("sonnet", "r1", 3.0),
            ("sonnet", "r3", 1.0),
        ]
    );
    assert_eq!(
        cells[2],
        serde_json::json!({"row": "sonnet", "col": "r1", "tokens": tokens(2), "cost_usd": 3.0,
               "records": 1, "done": 1, "cache_hit": 8.0 / 15.0,
               "cost_per_done": 3.0, "unpriced_events": 0, "events": 2})
    );
    assert_eq!(got["unpriced"][0]["events"], 1);
    assert_eq!(got["totals"], Value::Null);
}

#[test]
fn a_breakdown_by_a_time_key_labels_each_group() {
    let events = [
        event("2026-11-29T23:59:59Z", "r1", Some(1.0)),
        event("2026-11-30T00:00:00Z", "r1", Some(2.0)),
    ];
    for (key, labels) in [
        (EventKey::Date, ["2026-11-30", "2026-11-29"]),
        (EventKey::Hour, ["0", "23"]),
        (EventKey::Weekday, ["1", "0"]),
    ] {
        let q = BreakdownQuery {
            by: vec![key],
            ..BreakdownQuery::default()
        };
        let got = breakdown(&events, &q);
        let keys: Vec<&str> = (got["rows"].as_array().unwrap().iter())
            .map(|r| r["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys, labels, "{key:?}");
    }
}

#[test]
fn an_empty_breakdown_has_no_shares() {
    let q = BreakdownQuery {
        by: vec![EventKey::Pool],
        ..BreakdownQuery::default()
    };
    let got = breakdown(&[], &q);
    assert_eq!(got["rows"], json!([]));
    assert_eq!(got["unpriced"], json!([]));
    for key in [
        "cache_hit",
        "cost_per_done",
        "orchestrator_share",
        "idle_spend_share",
    ] {
        assert_eq!(got["totals"][key], Value::Null, "{key}");
    }
}

#[test]
fn a_breakdown_needs_one_or_two_keys() {
    for by in [vec![], vec![EventKey::Pool; 3]] {
        let q = BreakdownQuery {
            by,
            ..BreakdownQuery::default()
        };
        let got = query_breakdown(&Table::default(), &done(), &minutes(), &q, now());
        let err = got.unwrap_err();
        assert!(err.to_string().contains("1 or 2 keys"), "{err}");
    }
}

#[test]
fn the_median_is_exact() {
    assert_eq!(median(vec![]), None);
    assert_eq!(median(vec![3.0]), Some(3.0));
    assert_eq!(median(vec![9.0, 1.0, 4.0]), Some(4.0));
    assert_eq!(median(vec![9.0, 1.0, 4.0, 2.0]), Some(3.0));
}

fn record(state: ExecutionStatus, finished_at: Option<&str>) -> Record {
    Record {
        record_id: "r1".into(),
        created_at: "2026-12-01T10:00:00Z".into(),
        updated_at: "2026-12-01T10:40:00Z".into(),
        finished_at: finished_at.map(String::from),
        state: Some(state),
        ..Record::default()
    }
}

#[test]
fn a_session_ends_at_now_or_at_its_best_known_end() {
    let finished = Some("2026-12-01T10:10:00Z");
    let last = Some("2026-12-01T10:20:30Z");
    for (state, finished, last, want) in [
        (ExecutionStatus::Running, finished, last, 480.0),
        (ExecutionStatus::Done, finished, last, 10.0),
        (ExecutionStatus::Done, None, last, 20.5),
        (ExecutionStatus::Done, None, None, 40.0),
        (
            ExecutionStatus::Done,
            Some("2026-12-01T09:00:00Z"),
            last,
            0.0,
        ),
    ] {
        let r = record(state, finished);
        assert_eq!(session_minutes(&r, last, now()), Some(want), "{r:?}");
    }
    let mut unknown = record(ExecutionStatus::Running, None);
    unknown.created_at = "soon".into();
    assert_eq!(session_minutes(&unknown, None, now()), None);
}

#[test]
fn session_durations_use_the_last_event_of_each_record() {
    let table = crate::common::stored(&[
        event("2026-12-01T10:30:00Z", "r1", None),
        event("2026-12-01T10:15:00Z", "r1", None),
        event("2026-12-01T17:00:00Z", "other", None),
    ]);
    let got = session_durations(&[record(ExecutionStatus::Done, None)], &table, now());
    assert_eq!(got, HashMap::from([("r1".to_string(), 30.0)]));
}

mod skill_graph_queries {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use horch_core::clock;
    use horch_core::execution::legacy::Record;
    use horch_core::skill_graph::graph::{
        GraphState, Origin, SkillNode, TeammateLink, TeammateNode,
    };
    use horch_core::skill_graph::{LinkClass, LinkType, Severity, SkillGraph};
    use horch_core::taskledger::model::SkillStepReport;
    use horch_core::telemetry::query::skill_graph::*;
    use horch_core::telemetry::query::TimeWindow;
    use horch_core::telemetry::skill_loads::SkillLoadRecord;
    use horch_core::usage::SkillLoad;

    const TDD: &str = "
schema_version: 1
skill: tdd
source_digest: abc
kind: procedure
category: general
intent: Write the failing test first.
triggers:
  - {phrase: write a test, when: a behavior changes, depth: 0, source: {file: SKILL.md}}
skill_links:
  - {type: depends_on, target: check, reason: verify at the end}
scenes:
  - id: red
    type: ACT
    goal: a failing test
    steps:
      - {id: write-test, when: start, do: write it, check: it fails, source: {file: SKILL.md}}
      - {id: run-test, when: written, do: run it, check: exit 1, needs: [write-test], source: {file: SKILL.md}}
findings:
  - {code: missing_finalize, severity: low, detail: no close-out step}
";

    const CHECK: &str = "
schema_version: 1
skill: check
source_digest: abc
kind: reference
category: general
intent: Check the work.
triggers:
  - {phrase: before done, when: work ends, depth: 0, source: {file: SKILL.md}}
topics:
  - {id: steps, title: Steps, triggers: [done], summary: read it, source: {file: SKILL.md}}
";

    fn node(id: &str, state: GraphState, logic: Option<&str>) -> (String, SkillNode) {
        let node = SkillNode {
            id: id.into(),
            origin: Origin::Builtin,
            logic_path: PathBuf::from(format!("{id}/graph/logic.yaml")),
            state,
            triggers: Vec::new(),
            logic: logic.map(|y| serde_saphyr::from_str(y).unwrap()),
        };
        (id.into(), node)
    }

    fn mate(name: &str) -> (String, TeammateNode) {
        let node = TeammateNode {
            name: name.into(),
            origin: Origin::Builtin,
            path: PathBuf::from(format!("{name}.md")),
            brief_description: String::new(),
            persona: String::new(),
            skill_links: BTreeMap::new(),
            offered: true,
            offer_when: Vec::new(),
            generic: false,
            phase: None,
            categories: Vec::new(),
        };
        (name.into(), node)
    }

    fn link(teammate: &str, skill: &str, link_type: LinkType) -> TeammateLink {
        TeammateLink {
            teammate: teammate.into(),
            skill: skill.into(),
            from: format!("teammate:{teammate}"),
            to: format!("skill:{skill}"),
            link_type,
            class: LinkClass::Gating,
            when: Vec::new(),
        }
    }

    fn graph() -> SkillGraph {
        SkillGraph {
            skills: [
                node("tdd", GraphState::Fresh, Some(TDD)),
                node("check", GraphState::Stale, Some(CHECK)),
                node("trace", GraphState::Missing, None),
            ]
            .into(),
            teammates: [mate("sonnet"), mate("opus")].into(),
            links: vec![
                link("sonnet", "tdd", LinkType::Expects),
                link("sonnet", "check", LinkType::MayUse),
                link("opus", "tdd", LinkType::Expects),
                link("opus", "trace", LinkType::BodyRef),
            ],
            unknown_skills: Vec::new(),
            problems: Vec::new(),
        }
    }

    fn record(id: &str, teammate: &str, n: u32, hour: u32) -> Record {
        Record {
            record_id: id.into(),
            tier: teammate.into(),
            role: format!("{teammate}-{n}"),
            task_id: Some(format!("T-{id}")),
            created_at: format!("2026-12-01T{hour:02}:00:00Z"),
            updated_at: format!("2026-12-01T{hour:02}:50:00Z"),
            ..Record::default()
        }
    }

    fn records() -> Vec<Record> {
        vec![
            record("s1", "sonnet", 1, 10),
            record("s2", "sonnet", 2, 12),
            record("s3", "sonnet", 3, 14),
            record("o1", "opus", 1, 10),
            record("o2", "opus", 2, 12),
            record("o3", "opus", 3, 14),
        ]
    }

    fn cli(n: u32, ts: &str, skill: &str, role: &str) -> MeasuredLoad {
        let row = SkillLoadRecord {
            ts: ts.into(),
            skill: skill.into(),
            file: "SKILL.md".into(),
            source: "skills_read".into(),
            role: Some(role.into()),
            ..SkillLoadRecord::default()
        };
        MeasuredLoad::from_cli(format!("skill-loads-2026-12.jsonl:{n}"), row)
    }

    fn telemetry() -> SkillTelemetry {
        let records = records();
        let transcript = SkillLoad {
            ts: "2026-12-01T12:10:00Z".into(),
            skill: "horch:tdd".into(),
        };
        let loads = vec![
            cli(0, "2026-12-01T10:30:00Z", "tdd", "sonnet-1"),
            cli(0, "2026-12-01T10:30:00Z", "tdd", "sonnet-1"),
            cli(9, "2026-12-01T10:31:00Z", "horch:tdd", "sonnet-1"),
            MeasuredLoad::from_transcript(&records[1], 0, &transcript),
            cli(40, "2026-11-20T10:30:00Z", "tdd", "sonnet-3"),
        ];
        let sources = [LoadSource::SkillsRead, LoadSource::Transcript];
        SkillTelemetry::new(&records, loads, &sources)
    }

    fn report(task: &str, step: &str, status: &str, at: &str) -> SkillStepReport {
        SkillStepReport {
            task_id: task.into(),
            attempt: 1,
            worker_id: None,
            persona: Some("sonnet".into()),
            skill_id: "tdd".into(),
            step_id: step.into(),
            status: status.into(),
            note: None,
            recorded_at: at.into(),
        }
    }

    fn steps() -> Vec<SkillStepReport> {
        vec![
            report("T-s1", "write-test", "done", "2026-12-01T10:45:00Z"),
            report("T-s1", "write-test", "blocked", "2026-12-01T10:35:00Z"),
            report("T-s2", "write-test", "skipped", "2026-12-01T12:20:00Z"),
        ]
    }

    fn day() -> TimeWindow {
        TimeWindow {
            from: clock::parse("2026-12-01T00:00:00Z").unwrap(),
            to: clock::parse("2026-12-02T00:00:00Z").unwrap(),
        }
    }

    fn rate_of(links: &[LinkView], teammate: &str, skill: &str) -> (u64, u64, Option<f64>) {
        let l = (links.iter())
            .find(|l| l.teammate == teammate && l.skill == skill)
            .unwrap_or_else(|| panic!("no link {teammate} -> {skill}"));
        (
            l.rate.load_count,
            l.rate.eligible_sessions,
            l.rate.load_rate,
        )
    }

    #[test]
    fn a_teammate_link_counts_cli_and_transcript_loads_per_session() {
        let view = teammate(&graph(), &telemetry(), "sonnet", &day()).unwrap();
        assert_eq!(view.sessions, 3);
        assert_eq!(
            view.load_sources,
            [LoadSource::SkillsRead, LoadSource::Transcript]
        );
        assert_eq!(
            rate_of(&view.links, "sonnet", "tdd"),
            (2, 3, Some(2.0 / 3.0))
        );
        assert_eq!(rate_of(&view.links, "sonnet", "check"), (0, 3, Some(0.0)));
        let ids: Vec<&str> = view.skills.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["check", "tdd"]);
        assert_eq!(view.skills[0].digest, DigestStatus::Stale);
        assert!(teammate(&graph(), &telemetry(), "nobody", &day()).is_none());
    }

    #[test]
    fn fu_b13_the_views_carry_the_skill_category_and_the_teammate_categories() {
        let mut g = graph();
        let tdd = g.skills.get_mut("tdd").unwrap().logic.as_mut().unwrap();
        tdd.category = Some(horch_core::skill_graph::Category::Rust);
        g.teammates.get_mut("sonnet").unwrap().categories =
            vec![horch_core::skill_graph::Category::Rust];
        let view = teammate(&g, &telemetry(), "sonnet", &day()).unwrap();
        assert_eq!(view.categories, [horch_core::skill_graph::Category::Rust]);
        let categories: Vec<_> = view
            .skills
            .iter()
            .map(|s| (s.id.as_str(), s.category))
            .collect();
        assert_eq!(
            categories,
            [
                ("check", Some(horch_core::skill_graph::Category::General)),
                ("tdd", Some(horch_core::skill_graph::Category::Rust))
            ]
        );
        let json =
            serde_json::to_value(skill(&g, &telemetry(), &[], "tdd", &day()).unwrap()).unwrap();
        assert_eq!(json["category"], "rust");
        let json =
            serde_json::to_value(skill(&g, &telemetry(), &[], "check", &day()).unwrap()).unwrap();
        assert_eq!(json["category"], "general");
    }

    #[test]
    fn duplicate_load_ids_count_once_and_a_session_counts_a_skill_once() {
        let tel = telemetry();
        assert_eq!(tel.loads.len(), 4);
        assert_eq!(tel.loads_of("s1").count(), 2);
        assert_eq!(tel.loads_of("s2").count(), 1);
        let view = skill(&graph(), &tel, &[], "tdd", &day()).unwrap();
        assert_eq!(view.loads, 3, "the load of 2026-11-20 is outside the range");
    }

    #[test]
    fn a_skill_view_joins_links_edges_steps_and_report_rates() {
        let g = graph();
        let view = skill(&g, &telemetry(), &steps(), "horch:tdd", &day()).unwrap();
        assert_eq!(view.digest, DigestStatus::Fresh);
        assert_eq!(
            view.intent.as_deref(),
            Some("Write the failing test first.")
        );
        assert_eq!(view.triggers[0].depth, 0);
        assert_eq!(rate_of(&view.teammates, "opus", "tdd"), (0, 3, Some(0.0)));
        assert_eq!(view.outgoing[0].to, "check");
        assert_eq!(view.outgoing[0].class, LinkClass::Gating);
        assert_eq!(view.tasks, 2);
        let red = &view.scenes[0];
        let write = &red.steps[0].reports;
        assert_eq!((write.done, write.skipped, write.blocked), (1, 1, 0));
        assert_eq!((write.unreported, write.done_rate), (0, Some(0.5)));
        let run = &red.steps[1].reports;
        assert_eq!((run.unreported, run.unreported_rate), (2, Some(1.0)));
        assert_eq!(red.steps[1].step.needs, ["write-test"]);
        assert_eq!(view.findings.len(), 1);

        let check = skill(&g, &telemetry(), &steps(), "check", &day()).unwrap();
        assert_eq!(check.incoming[0].from, "tdd");
        assert_eq!(check.topics[0].id, "steps");
        assert!(check.scenes.is_empty());
        assert!(skill(&g, &telemetry(), &steps(), "nope", &day()).is_none());
    }

    #[test]
    fn the_summary_counts_the_graph_the_gaps_and_the_measured_data() {
        let s = summary(&graph(), &telemetry(), &steps(), &day());
        assert_eq!((s.teammates, s.skills, s.links), (2, 3, 4));
        assert_eq!((s.strong, s.weak), (2, 2));
        assert_eq!((s.fresh, s.stale, s.missing), (1, 1, 1));
        assert_eq!((s.sessions, s.loads, s.step_reports), (6, 3, 3));
        assert_eq!(s.teammate_names, ["opus", "sonnet"]);
        assert_eq!(s.skill_ids, ["check", "tdd", "trace"]);
        assert!(s.gaps.low >= 1 && s.gaps.medium == 2, "{:?}", s.gaps);
    }

    #[test]
    fn gaps_add_low_usage_and_filter_by_each_field() {
        let (g, tel) = (graph(), telemetry());
        let all = gaps(&g, &tel, &GapFilter::all(day()));
        let low: Vec<&GapRow> = all.iter().filter(|r| r.kind == LOW_USAGE).collect();
        assert_eq!(low.len(), 1, "{all:?}");
        assert_eq!(low[0].teammate.as_deref(), Some("opus"));
        assert_eq!(
            low[0].detail,
            "teammate 'opus' loaded skill 'tdd' in 0 of 3 sessions"
        );

        let medium = GapFilter {
            severity: Some(Severity::Medium),
            ..GapFilter::all(day())
        };
        let kinds: Vec<String> = gaps(&g, &tel, &medium)
            .into_iter()
            .map(|r| r.kind)
            .collect();
        assert_eq!(kinds, ["missing_graph", "stale_graph"]);

        let sonnet = GapFilter {
            teammate: Some("sonnet".into()),
            ..GapFilter::all(day())
        };
        let rows = gaps(&g, &tel, &sonnet);
        assert!(
            rows.iter().all(|r| r.skill.as_deref() != Some("trace")),
            "{rows:?}"
        );
        assert!(
            rows.iter().all(|r| r.teammate.as_deref() != Some("opus")),
            "{rows:?}"
        );

        let trace = GapFilter {
            skill: Some("trace".into()),
            kind: Some("missing_graph".into()),
            ..GapFilter::all(day())
        };
        assert_eq!(gaps(&g, &tel, &trace).len(), 1);
    }

    fn usage_telemetry(mates: &[(&str, u32, u32)]) -> SkillTelemetry {
        let mut records = Vec::new();
        let mut loads = Vec::new();
        for &(mate, sessions, loaded) in mates {
            for n in 0..sessions {
                records.push(record(&format!("{mate}{n}"), mate, n, 10));
                if n < loaded {
                    let row = SkillLoadRecord {
                        ts: "2026-12-01T10:30:00Z".into(),
                        skill: "tdd".into(),
                        file: "SKILL.md".into(),
                        source: "skills_read".into(),
                        role: Some(format!("{mate}-{n}")),
                        ..SkillLoadRecord::default()
                    };
                    loads.push(MeasuredLoad::from_cli(format!("{mate}:{n}"), row));
                }
            }
        }
        SkillTelemetry::new(&records, loads, &[LoadSource::SkillsRead])
    }

    fn usage_graph(mates: &[&str]) -> SkillGraph {
        let mut links: Vec<TeammateLink> = (mates.iter())
            .map(|m| link(m, "tdd", LinkType::Expects))
            .collect();
        links.push(link("triple", "check", LinkType::MayUse));
        SkillGraph {
            skills: [
                node("tdd", GraphState::Fresh, Some(TDD)),
                node("check", GraphState::Fresh, Some(CHECK)),
            ]
            .into(),
            teammates: mates.iter().map(|m| mate(m)).collect(),
            links,
            ..SkillGraph::default()
        }
    }

    #[test]
    fn mut_69_a_strong_link_with_3_sessions_and_a_rate_under_a_quarter_is_low_usage() {
        let mates = [
            ("pair", 2, 0),
            ("triple", 3, 0),
            ("quarter", 4, 1),
            ("under", 25, 6),
            ("over", 50, 13),
        ];
        let names: Vec<&str> = mates.iter().map(|m| m.0).collect();
        let (g, tel) = (usage_graph(&names), usage_telemetry(&mates));
        let low: Vec<(String, String)> = gaps(&g, &tel, &GapFilter::all(day()))
            .into_iter()
            .filter(|r| r.kind == LOW_USAGE)
            .map(|r| (r.teammate.unwrap_or_default(), r.detail))
            .collect();
        assert_eq!(
            low,
            [
                (
                    "under".to_owned(),
                    "teammate 'under' loaded skill 'tdd' in 6 of 25 sessions".to_owned()
                ),
                (
                    "triple".to_owned(),
                    "teammate 'triple' loaded skill 'tdd' in 0 of 3 sessions".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn every_query_renders_with_0_sessions() {
        let (g, tel) = (graph(), SkillTelemetry::default());
        let s = summary(&g, &tel, &[], &day());
        assert_eq!((s.sessions, s.loads, s.step_reports), (0, 0, 0));
        assert!(s.load_sources.is_empty());
        let view = teammate(&g, &tel, "sonnet", &day()).unwrap();
        assert_eq!(rate_of(&view.links, "sonnet", "tdd"), (0, 0, None));
        let tdd = skill(&g, &tel, &[], "tdd", &day()).unwrap();
        let write = &tdd.scenes[0].steps[0].reports;
        assert_eq!(
            (write.tasks, write.done_rate, write.unreported_rate),
            (0, None, None)
        );
        let rows = gaps(&g, &tel, &GapFilter::all(day()));
        assert!(rows.iter().all(|r| r.kind != LOW_USAGE));
        serde_json::to_string(&(s, view, tdd, rows)).unwrap();
    }

    fn record_between(id: &str, teammate: &str, created: &str, updated: &str) -> Record {
        Record {
            created_at: created.into(),
            updated_at: updated.into(),
            ..record(id, teammate, 1, 10)
        }
    }

    #[test]
    fn only_a_session_that_overlaps_the_window_counts_for_its_teammate() {
        let records = [
            record_between(
                "in",
                "sonnet",
                "2026-12-01T10:00:00Z",
                "2026-12-01T10:50:00Z",
            ),
            record_between(
                "ends-at-from",
                "sonnet",
                "2026-11-30T22:00:00Z",
                "2026-12-01T00:00:00Z",
            ),
            record_between(
                "before",
                "sonnet",
                "2026-11-30T10:00:00Z",
                "2026-11-30T10:50:00Z",
            ),
            record_between(
                "starts-at-to",
                "sonnet",
                "2026-12-02T00:00:00Z",
                "2026-12-02T00:30:00Z",
            ),
            record_between(
                "other",
                "opus",
                "2026-12-01T12:00:00Z",
                "2026-12-01T12:50:00Z",
            ),
        ];
        let tel = SkillTelemetry::new(&records, Vec::new(), &[]);
        let view = teammate(&graph(), &tel, "sonnet", &day()).unwrap();
        assert_eq!(view.sessions, 2);
        assert_eq!(
            teammate(&graph(), &tel, "opus", &day()).unwrap().sessions,
            1
        );
        assert_eq!(summary(&graph(), &tel, &[], &day()).sessions, 3);
    }

    #[test]
    fn a_load_or_step_report_at_the_end_of_the_window_is_outside_it() {
        let loads = vec![
            cli(1, "2026-12-01T00:00:00Z", "tdd", "sonnet-1"),
            cli(2, "2026-12-02T00:00:00Z", "tdd", "sonnet-1"),
        ];
        let tel = SkillTelemetry::new(&records(), loads, &[LoadSource::SkillsRead]);
        let steps = [
            report("T-s1", "write-test", "done", "2026-12-01T00:00:00Z"),
            report("T-s1", "run-test", "done", "2026-12-02T00:00:00Z"),
        ];
        let s = summary(&graph(), &tel, &steps, &day());
        assert_eq!((s.loads, s.step_reports), (1, 1));
    }

    #[test]
    fn the_summary_counts_strong_and_weak_links_apart() {
        let g = SkillGraph {
            skills: [
                node("tdd", GraphState::Fresh, Some(TDD)),
                node("check", GraphState::Fresh, Some(CHECK)),
            ]
            .into(),
            teammates: [mate("sonnet"), mate("opus")].into(),
            links: vec![
                link("sonnet", "tdd", LinkType::Expects),
                link("opus", "tdd", LinkType::Expects),
                link("sonnet", "check", LinkType::Expects),
                link("opus", "check", LinkType::MayUse),
            ],
            ..SkillGraph::default()
        };
        let s = summary(&g, &SkillTelemetry::default(), &[], &day());
        assert_eq!((s.links, s.strong, s.weak), (4, 3, 1));
    }

    #[test]
    fn a_teammate_view_lists_only_the_findings_of_that_teammate() {
        let mates = [("under", 25, 6), ("triple", 3, 0)];
        let tel = usage_telemetry(&mates);
        let g = SkillGraph {
            skills: [
                node("tdd", GraphState::Fresh, Some(TDD)),
                node("check", GraphState::Stale, Some(CHECK)),
            ]
            .into(),
            teammates: [mate("under"), mate("triple")].into(),
            links: vec![
                link("under", "tdd", LinkType::Expects),
                link("triple", "tdd", LinkType::Expects),
            ],
            ..SkillGraph::default()
        };
        assert!(gaps(&g, &tel, &GapFilter::all(day()))
            .iter()
            .any(|r| r.kind == "stale_graph"));
        let view = teammate(&g, &tel, "under", &day()).unwrap();
        let found: Vec<(&str, Option<&str>)> = (view.findings.iter())
            .map(|r| (r.kind.as_str(), r.teammate.as_deref()))
            .collect();
        assert_eq!(found, [(LOW_USAGE, Some("under"))]);
    }

    fn blocked_graph() -> SkillGraph {
        SkillGraph {
            skills: [
                node("tdd", GraphState::Fresh, Some(TDD)),
                node("check", GraphState::Stale, Some(CHECK)),
                node("ban", GraphState::Missing, None),
            ]
            .into(),
            teammates: [mate("a"), mate("b")].into(),
            links: vec![
                link("a", "tdd", LinkType::Expects),
                link("a", "check", LinkType::MayUse),
                link("a", "ban", LinkType::Blocks),
                link("b", "tdd", LinkType::Expects),
            ],
            ..SkillGraph::default()
        }
    }

    #[test]
    fn a_teammate_filter_keeps_the_gaps_of_the_skills_it_links_and_drops_blocked_ones() {
        let tel = usage_telemetry(&[("a", 4, 0), ("b", 4, 4)]);
        let filter = GapFilter {
            teammate: Some("a".into()),
            ..GapFilter::all(day())
        };
        let rows = gaps(&blocked_graph(), &tel, &filter);
        let mut kept: Vec<(&str, &str)> = (rows.iter())
            .filter(|r| ["stale_graph", "missing_graph", LOW_USAGE].contains(&r.kind.as_str()))
            .map(|r| (r.kind.as_str(), r.node.as_str()))
            .collect();
        kept.sort();
        assert_eq!(
            kept,
            [(LOW_USAGE, "skill:tdd"), ("stale_graph", "skill:check")]
        );
    }

    fn step_report_of(
        skill: &str,
        task: &str,
        step: &str,
        status: &str,
        at: &str,
    ) -> SkillStepReport {
        SkillStepReport {
            skill_id: skill.into(),
            ..report(task, step, status, at)
        }
    }

    #[test]
    fn step_rates_count_each_status_and_leave_the_rest_unreported() {
        let at = "2026-12-01T10:00:00Z";
        let steps = [
            step_report_of("tdd", "T-a", "write-test", "done", at),
            step_report_of("tdd", "T-b", "write-test", "skipped", at),
            step_report_of("tdd", "T-c", "write-test", "blocked", at),
            step_report_of("tdd", "T-d", "run-test", "done", at),
        ];
        let view = skill(&graph(), &SkillTelemetry::default(), &steps, "tdd", &day()).unwrap();
        let r = &view.scenes[0].steps[0].reports;
        assert_eq!(
            (r.tasks, r.done, r.skipped, r.blocked, r.unreported),
            (4, 1, 1, 1, 1)
        );
        assert_eq!(
            (
                r.done_rate,
                r.skipped_rate,
                r.blocked_rate,
                r.unreported_rate
            ),
            (Some(0.25), Some(0.25), Some(0.25), Some(0.25))
        );
    }

    #[test]
    fn only_step_reports_of_the_skill_inside_the_window_name_its_tasks() {
        let steps = [
            step_report_of("tdd", "T-a", "write-test", "done", "2026-12-01T10:00:00Z"),
            step_report_of("check", "T-x", "write-test", "done", "2026-12-01T11:00:00Z"),
            step_report_of(
                "horch:tdd",
                "T-y",
                "write-test",
                "done",
                "2026-11-20T10:00:00Z",
            ),
        ];
        let view = skill(&graph(), &SkillTelemetry::default(), &steps, "tdd", &day()).unwrap();
        assert_eq!(view.tasks, 1);
    }

    fn skill_call(at: &str, skill: &str) -> String {
        serde_json::json!({
            "type": "assistant", "timestamp": at,
            "message": {
                "id": "m1", "role": "assistant", "model": "claude-opus-5-5",
                "content": [{"type": "tool_use", "id": "tu-m1", "name": "Skill",
                             "input": {"skill": skill}}],
                "usage": {"input_tokens": 2, "output_tokens": 3},
            },
        })
        .to_string()
            + "\n"
    }

    fn transcript_world(sid: &str) -> (tempfile::TempDir, horch_core::usage::Locations, Record) {
        let home = tempfile::tempdir().unwrap();
        let loc = horch_core::usage::Locations::under_home(
            home.path(),
            &horch_core::runtime::Inherited::default(),
        );
        let record = Record {
            record_id: "rec".into(),
            session_id: Some(sid.into()),
            agent: "claude".into(),
            role: "opus-1".into(),
            updated_at: "2026-12-01T10:00:00Z".into(),
            ..Record::default()
        };
        (home, loc, record)
    }

    fn transcript_path(loc: &horch_core::usage::Locations, sid: &str) -> PathBuf {
        let dir = loc.claude_projects.join("-skill");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(format!("{sid}.jsonl"))
    }

    fn skills_of(loads: Vec<MeasuredLoad>) -> Vec<String> {
        loads.into_iter().map(|l| l.skill).collect()
    }

    #[test]
    fn a_transcript_with_an_unchanged_stamp_is_not_read_again() {
        let sid = "88888888-8888-4888-8888-888888888888";
        let (_home, loc, record) = transcript_world(sid);
        let path = transcript_path(&loc, sid);
        std::fs::write(&path, skill_call("2026-12-01T10:00:00Z", "tdd")).unwrap();
        let mut cache = TranscriptLoads::default();
        assert_eq!(
            skills_of(cache.refresh(&loc, std::slice::from_ref(&record))),
            ["tdd"]
        );
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::write(&path, skill_call("2026-12-01T10:00:00Z", "abc")).unwrap();
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(stamp).unwrap();
        assert_eq!(skills_of(cache.refresh(&loc, &[record])), ["tdd"]);
    }

    fn append(path: &std::path::Path, text: &str) {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn only_the_new_lines_of_a_transcript_that_grows_are_read() {
        let sid = "77777777-7777-4777-8777-777777777777";
        let (_home, loc, record) = transcript_world(sid);
        let records = [record];
        let path = transcript_path(&loc, sid);
        std::fs::write(&path, skill_call("2026-12-01T10:00:00Z", "tdd")).unwrap();
        let mut cache = TranscriptLoads::default();
        assert_eq!(skills_of(cache.refresh(&loc, &records)), ["tdd"]);

        std::fs::write(&path, skill_call("2026-12-01T10:00:00Z", "abc")).unwrap();
        append(
            &path,
            &skill_call("2026-12-01T10:05:00Z", "check").replace("tu-m1", "tu-m2"),
        );
        assert_eq!(
            skills_of(cache.refresh(&loc, &records)),
            ["tdd", "check"],
            "the old line now says abc, and nothing may read it a second time"
        );
    }

    #[test]
    fn a_repeated_call_in_a_transcript_that_grows_counts_1_time() {
        let sid = "66666666-6666-4666-8666-666666666666";
        let (_home, loc, record) = transcript_world(sid);
        let records = [record];
        let path = transcript_path(&loc, sid);
        let call = skill_call("2026-12-01T10:00:00Z", "tdd");
        std::fs::write(&path, &call).unwrap();
        let mut cache = TranscriptLoads::default();
        cache.refresh(&loc, &records);
        append(&path, &call);
        assert_eq!(skills_of(cache.refresh(&loc, &records)), ["tdd"]);
    }

    #[test]
    fn a_record_that_moves_to_another_session_shows_the_loads_of_that_session() {
        let old = "44444444-4444-4444-8444-444444444444";
        let new = "33333333-3333-4333-8333-333333333333";
        let (_home, loc, mut record) = transcript_world(old);
        std::fs::write(
            transcript_path(&loc, old),
            skill_call("2026-12-01T10:00:00Z", "tdd"),
        )
        .unwrap();
        let mut cache = TranscriptLoads::default();
        cache.refresh(&loc, std::slice::from_ref(&record));
        std::fs::write(
            transcript_path(&loc, new),
            skill_call("2026-12-01T11:00:00Z", "check"),
        )
        .unwrap();
        record.session_id = Some(new.into());
        assert_eq!(skills_of(cache.refresh(&loc, &[record])), ["check"]);
    }

    #[test]
    fn a_transcript_that_shrank_is_read_from_its_start() {
        let sid = "55555555-5555-4555-8555-555555555555";
        let (_home, loc, record) = transcript_world(sid);
        let records = [record];
        let path = transcript_path(&loc, sid);
        let first = skill_call("2026-12-01T10:00:00Z", "tdd");
        std::fs::write(&path, first.clone() + &first.replace("tu-m1", "tu-m2")).unwrap();
        let mut cache = TranscriptLoads::default();
        assert_eq!(skills_of(cache.refresh(&loc, &records)), ["tdd", "tdd"]);
        std::fs::write(&path, skill_call("2026-12-01T11:00:00Z", "check")).unwrap();
        assert_eq!(skills_of(cache.refresh(&loc, &records)), ["check"]);
    }

    #[test]
    fn a_session_without_a_transcript_is_read_again_only_when_its_record_changes() {
        let sid = "99999999-9999-4999-8999-999999999999";
        let (_home, loc, mut record) = transcript_world(sid);
        let mut cache = TranscriptLoads::default();
        assert!(cache.refresh(&loc, &[record.clone()]).is_empty());
        let path = transcript_path(&loc, sid);
        std::fs::write(&path, skill_call("2026-12-01T10:00:00Z", "tdd")).unwrap();
        assert!(cache.refresh(&loc, &[record.clone()]).is_empty());
        record.updated_at = "2026-12-01T10:05:00Z".into();
        assert_eq!(skills_of(cache.refresh(&loc, &[record])), ["tdd"]);
    }

    #[test]
    fn the_cli_loads_are_read_from_the_skill_load_logs_of_the_state_root() {
        let state = tempfile::tempdir().unwrap();
        let row = SkillLoadRecord {
            ts: "2026-12-01T10:30:00Z".into(),
            skill: "horch:tdd".into(),
            file: "SKILL.md".into(),
            source: "skills_read".into(),
            role: Some("sonnet-1".into()),
            ..SkillLoadRecord::default()
        };
        horch_core::telemetry::skill_loads::append(state.path(), &row).unwrap();
        let loads = read_cli_loads(state.path());
        assert_eq!(loads.len(), 1, "{loads:?}");
        assert_eq!(
            (
                loads[0].skill.as_str(),
                loads[0].role.as_deref(),
                loads[0].source
            ),
            ("tdd", Some("sonnet-1"), LoadSource::SkillsRead)
        );
    }

    #[test]
    fn step_reports_are_read_only_and_an_absent_ledger_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        assert!(read_step_reports(&db).unwrap().is_empty());
        assert!(!db.exists(), "the read creates no ledger");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE other (id INTEGER)")
            .unwrap();
        drop(conn);
        assert!(read_step_reports(&db).unwrap().is_empty());
        std::fs::write(&db, "not sqlite at all, not sqlite at all, not sqlite").unwrap();
        assert!(read_step_reports(&db).is_err());
    }
}

#[test]
fn skill_step_reports_come_from_a_migrated_task_ledger() {
    use horch_core::telemetry::query::skill_graph::read_step_reports;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("ledger.sqlite3");
    drop(horch_core::taskledger::store::Store::open(&db).unwrap());
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
    conn.execute(
        "INSERT INTO skill_steps (task_id, attempt, skill_id, step_id, status, recorded_at)
         VALUES ('T-1', 1, 'tdd', 'write-test', 'done', '2026-12-01T10:00:00Z')",
        [],
    )
    .unwrap();
    drop(conn);
    let rows = read_step_reports(&db).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].task_id.as_str(),
            rows[0].step_id.as_str(),
            rows[0].status.as_str()
        ),
        ("T-1", "write-test", "done")
    );
}

#[test]
fn a_skills_read_row_names_the_skill_and_the_file_it_read() {
    use horch_core::telemetry::skill_loads::SkillLoadRecord;
    let row = SkillLoadRecord::skills_read("tdd", "references/guide.md");
    assert_eq!(
        (row.skill.as_str(), row.file.as_str(), row.source.as_str()),
        ("tdd", "references/guide.md", "skills_read")
    );
}

#[test]
fn the_skill_load_log_keeps_the_month_whose_last_day_is_the_retention_cutoff() {
    use horch_core::telemetry::skill_loads::{append, SkillLoadRecord};
    let state = tempfile::tempdir().unwrap();
    let at = |ts: &str| SkillLoadRecord {
        ts: ts.into(),
        ..SkillLoadRecord::skills_read("tdd", "SKILL.md")
    };
    append(state.path(), &at("2025-09-15T00:00:00Z")).unwrap();
    append(state.path(), &at("2025-10-15T00:00:00Z")).unwrap();
    append(state.path(), &at("2026-12-05T00:00:00Z")).unwrap();
    let dir = state.path().join("telemetry");
    assert!(!dir.join("skill-loads-2025-09.jsonl").exists());
    assert!(
        dir.join("skill-loads-2025-10.jsonl").exists(),
        "2025-10-31 is 400 days before 2026-12-05"
    );
}
