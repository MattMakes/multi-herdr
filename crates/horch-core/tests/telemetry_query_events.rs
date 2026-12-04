use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Utc};
use horch_core::clock;
use horch_core::execution::legacy::Record;
use horch_core::execution::ExecutionStatus;
use horch_core::telemetry::query::*;
use horch_core::telemetry::store::{self, Table};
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
    let table = Table::from_events(events);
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
    let table = Table::from_events(events);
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
        json!({"row": "sonnet", "col": "r1", "tokens": tokens(2), "cost_usd": 3.0,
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
    let table = Table::from_events(&[
        event("2026-12-01T10:30:00Z", "r1", None),
        event("2026-12-01T10:15:00Z", "r1", None),
        event("2026-12-01T17:00:00Z", "other", None),
    ]);
    let got = session_durations(&[record(ExecutionStatus::Done, None)], &table, now());
    assert_eq!(got, HashMap::from([("r1".to_string(), 30.0)]));
}

#[test]
fn event_file_facts_count_the_files_and_name_the_first_date() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        store::event_file_facts(tmp.path()),
        store::FileFacts::default()
    );
    for (name, text) in [
        ("events-2026-11-02.jsonl", "abc"),
        ("events-2026-11-01.jsonl", "de"),
        ("events-.jsonl", ""),
        ("events-undated.jsonl", "f"),
        ("cursors.json", "ignored"),
    ] {
        std::fs::write(tmp.path().join(name), text).unwrap();
    }
    assert_eq!(
        store::event_file_facts(tmp.path()),
        store::FileFacts {
            count: 4,
            bytes: 6,
            starts_at: Some("2026-11-01".into()),
        }
    );
}
