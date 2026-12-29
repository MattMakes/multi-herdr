use horch_core::clock;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::routing::quota_override::QuotaHistoryEntry;
use horch_core::telemetry::invocations::{
    Invocation, InvocationMode, InvocationOutcome, InvokedBy,
};
use horch_core::telemetry::query::*;
use serde_json::{json, Value};

const SINCE: &str = "2026-11-15T09:00:00.5Z";

fn now() -> DateTime<Utc> {
    clock::parse("2026-12-01T18:00:00Z").unwrap()
}

fn spawned(ts: &str, id: &str) -> Invocation {
    Invocation {
        ts: ts.into(),
        invocation_id: id.into(),
        project: Some("/p".into()),
        workspace: None,
        requested: "sonnet".into(),
        ran_as: Some("sonnet".into()),
        outcome: InvocationOutcome::Spawned,
        reason: None,
        agent: Some("claude".into()),
        model: Some("claude-sonnet-5-5".into()),
        effort: None,
        phase: Some("implementation".into()),
        pool: Some("claude".into()),
        pool_state: Some("ok".into()),
        ran_pool: Some("claude".into()),
        mode: InvocationMode::Fresh,
        replaces: None,
        run: None,
        task: None,
        record_id: Some(format!("r-{id}")),
        role: Some("sonnet-1".into()),
        by: InvokedBy::Orchestrator,
        flags: Vec::new(),
        launch_ms: Some(100),
        backfilled: false,
    }
}

fn substituted(ts: &str, id: &str) -> Invocation {
    Invocation {
        requested: "opus".into(),
        ran_as: Some("codex-sol".into()),
        outcome: InvocationOutcome::Substituted,
        agent: Some("codex".into()),
        model: Some("gpt-6.2-sol".into()),
        phase: Some("plan".into()),
        pool_state: Some("tight".into()),
        ran_pool: Some("codex".into()),
        mode: InvocationMode::Replace,
        run: Some("telemetry-ui".into()),
        task: Some("T-4".into()),
        role: Some("opus-1".into()),
        project: Some("/a,b:c".into()),
        by: InvokedBy::Respawn,
        launch_ms: Some(300),
        ..spawned(ts, id)
    }
}

fn refused(ts: &str, id: &str) -> Invocation {
    Invocation {
        requested: "opus".into(),
        ran_as: None,
        outcome: InvocationOutcome::Refused,
        agent: None,
        model: None,
        phase: None,
        pool: Some("google".into()),
        pool_state: None,
        ran_pool: None,
        mode: InvocationMode::Resume,
        record_id: None,
        role: None,
        by: InvokedBy::Operator,
        launch_ms: None,
        ..spawned(ts, id)
    }
}

fn failed(ts: &str, id: &str) -> Invocation {
    Invocation {
        outcome: InvocationOutcome::LaunchFailed,
        by: InvokedBy::Horch,
        launch_ms: Some(200),
        ..spawned(ts, id)
    }
}

fn four() -> Vec<Invocation> {
    vec![
        spawned("2026-12-01T10:00:00Z", "a"),
        substituted("2026-12-01T10:30:00Z", "b"),
        refused("2026-12-01T12:00:00Z", "c"),
        failed("2026-12-01T12:59:59Z", "d"),
    ]
}

fn range(from: &str, to: &str) -> TimeRange {
    TimeRange {
        from: Some(from.into()),
        to: Some(to.into()),
    }
}

fn query(mode: InvocationView) -> InvocationQuery {
    InvocationQuery {
        mode,
        bucket: Bucket::Hour,
        range: range("2026-12-01T10:00:00Z", "2026-12-01T13:00:00Z"),
        ..InvocationQuery::default()
    }
}

fn by(mode: InvocationView, keys: &str) -> InvocationQuery {
    InvocationQuery {
        by: parse_by(keys).unwrap(),
        ..query(mode)
    }
}

fn ask(rows: &[Invocation], q: &InvocationQuery) -> Value {
    serde_json::to_value(query_invocations(rows, Some(SINCE), q, now()).unwrap()).unwrap()
}

fn ask_error(q: &InvocationQuery) -> String {
    format!(
        "{:#}",
        query_invocations(&four(), None, q, now()).unwrap_err()
    )
}

fn ids(got: &Value) -> Vec<&str> {
    let rows = got["rows"].as_array().unwrap();
    rows.iter()
        .map(|r| r["invocation_id"].as_str().unwrap())
        .collect()
}

#[test]
fn a_series_counts_every_attempt_and_keeps_empty_buckets() {
    let want = json!({
        "from": "2026-12-01T10:00:00Z",
        "to": "2026-12-01T13:00:00Z",
        "complete_since": SINCE,
        "total": 4,
        "bucket": "1h",
        "buckets": ["2026-12-01T10:00:00Z", "2026-12-01T11:00:00Z", "2026-12-01T12:00:00Z"],
        "series": [{"key": "total", "values": [2, 0, 2], "total": 4}],
    });
    assert_eq!(ask(&four(), &query(InvocationView::Series)), want);
}

#[test]
fn a_series_by_a_key_sorts_by_count_then_name() {
    let mut rows = four();
    rows.push(refused("2026-12-01T11:00:00Z", "e"));
    let got = ask(&rows, &by(InvocationView::Series, "outcome"));
    let want = json!([
        {"key": "refused", "values": [0, 1, 1], "total": 2},
        {"key": "launch_failed", "values": [0, 0, 1], "total": 1},
        {"key": "spawned", "values": [1, 0, 0], "total": 1},
        {"key": "substituted", "values": [1, 0, 0], "total": 1},
    ]);
    assert_eq!(got["series"], want);
    assert_eq!(got["total"], 5);
}

#[test]
fn a_one_key_breakdown_counts_every_outcome() {
    let mut rows = four();
    rows.push(spawned("2026-12-01T10:10:00Z", "e"));
    rows[4].launch_ms = Some(700);
    let want = json!({
        "from": "2026-12-01T10:00:00Z",
        "to": "2026-12-01T13:00:00Z",
        "complete_since": SINCE,
        "total": 5,
        "by": ["requested"],
        "rows": [
            {"key": "sonnet", "count": 3, "share": 0.6, "spawned": 2, "substituted": 0,
             "refused": 0, "launch_failed": 1, "median_launch_ms": 200.0},
            {"key": "opus", "count": 2, "share": 0.4, "spawned": 0, "substituted": 1,
             "refused": 1, "launch_failed": 0, "median_launch_ms": 300.0},
        ],
    });
    assert_eq!(
        ask(&rows, &by(InvocationView::Breakdown, "requested")),
        want
    );
}

#[test]
fn a_group_without_a_launch_time_has_no_median() {
    let got = ask(&four(), &by(InvocationView::Breakdown, "outcome"));
    let refused = &got["rows"][1];
    assert_eq!(refused["key"], "refused");
    assert_eq!(refused["median_launch_ms"], Value::Null);
}

#[test]
fn a_teammate_is_the_one_that_ran_else_the_one_requested() {
    let got = ask(&four(), &by(InvocationView::Breakdown, "teammate"));
    let counts: Vec<_> = got["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["key"].as_str().unwrap(), r["count"].as_u64().unwrap()))
        .collect();
    assert_eq!(counts, [("sonnet", 2), ("codex-sol", 1), ("opus", 1)]);
}

#[test]
fn a_two_key_breakdown_is_a_pivot_of_the_cells_that_occur() {
    let mut rows = four();
    rows.push(spawned("2026-12-01T10:10:00Z", "e"));
    let want = json!({
        "from": "2026-12-01T10:00:00Z",
        "to": "2026-12-01T13:00:00Z",
        "complete_since": SINCE,
        "total": 5,
        "by": ["requested", "pool"],
        "row_keys": ["sonnet", "opus"],
        "col_keys": ["claude", "google"],
        "cells": [
            {"row": "sonnet", "col": "claude", "count": 3, "spawned": 2, "substituted": 0,
             "refused": 0, "launch_failed": 1},
            {"row": "opus", "col": "claude", "count": 1, "spawned": 0, "substituted": 1,
             "refused": 0, "launch_failed": 0},
            {"row": "opus", "col": "google", "count": 1, "spawned": 0, "substituted": 0,
             "refused": 1, "launch_failed": 0},
        ],
    });
    assert_eq!(
        ask(&rows, &by(InvocationView::Breakdown, "requested,pool")),
        want
    );
}

#[test]
fn a_flow_targets_the_teammate_that_ran_else_the_outcome() {
    let mut rows = four();
    rows.push(refused("2026-12-01T11:00:00Z", "e"));
    rows.push(Invocation {
        ran_as: None,
        ..failed("2026-12-01T11:00:00Z", "f")
    });
    let want = json!({
        "from": "2026-12-01T10:00:00Z",
        "to": "2026-12-01T13:00:00Z",
        "complete_since": SINCE,
        "total": 6,
        "links": [
            {"requested": "opus", "target": "refused", "outcome": "refused", "count": 2},
            {"requested": "opus", "target": "codex-sol", "outcome": "substituted", "count": 1},
            {"requested": "sonnet", "target": "launch_failed", "outcome": "launch_failed", "count": 1},
            {"requested": "sonnet", "target": "sonnet", "outcome": "launch_failed", "count": 1},
            {"requested": "sonnet", "target": "sonnet", "outcome": "spawned", "count": 1},
        ],
    });
    assert_eq!(ask(&rows, &query(InvocationView::Flows)), want);
}

#[test]
fn rhythm_counts_by_utc_weekday_and_hour() {
    let rows = [
        spawned("2026-11-28T23:59:59Z", "sat-last"),
        spawned("2026-11-29T00:00:00Z", "sun-first"),
        spawned("2026-11-29T23:59:59.9Z", "sun-last"),
        spawned("2026-11-30T00:30:00+01:00", "sun-last-offset"),
        spawned("2026-11-30T00:00:00Z", "mon-first"),
        refused("2026-11-27T23:30:00-01:00", "sat-first-offset"),
    ];
    let q = InvocationQuery {
        mode: InvocationView::Rhythm,
        ..InvocationQuery::default()
    };
    let got = ask(&rows, &q);
    let mut counts = vec![vec![0; 24]; 7];
    counts[0][0] = 1;
    counts[0][23] = 2;
    counts[1][0] = 1;
    counts[6][0] = 1;
    counts[6][23] = 1;
    assert_eq!(got["counts"], json!(counts));
    assert_eq!(got["total"], 6);
    assert_eq!(
        got["weekdays"],
        json!(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"])
    );
    let hours: Vec<String> = (0..24).map(|h| format!("{h:02}")).collect();
    assert_eq!(got["hours"], json!(hours));
}

#[test]
fn rows_default_to_the_newest_first() {
    let got = ask(&four(), &query(InvocationView::Rows));
    assert_eq!(ids(&got), ["d", "c", "b", "a"]);
    assert_eq!(got["total"], 4);
    assert_eq!(got["limit"], 200);
    assert_eq!(got["offset"], 0);
    assert_eq!(got["complete_since"], SINCE);
    assert_eq!(got["rows"][3], serde_json::to_value(&four()[0]).unwrap());
}

#[test]
fn each_sort_orders_both_directions_and_puts_a_missing_value_lowest() {
    for (sort, want) in [
        ("ts", "abcd"),
        ("requested", "bcad"),
        ("ran_as", "cbad"),
        ("outcome", "dcab"),
        ("pool", "abdc"),
        ("launch_ms", "cadb"),
    ] {
        for dir in [SortDir::Asc, SortDir::Desc] {
            let q = InvocationQuery {
                sort: sort.parse().unwrap(),
                dir,
                ..query(InvocationView::Rows)
            };
            let got: String = ids(&ask(&four(), &q)).concat();
            let want: String = match dir {
                SortDir::Asc => want.into(),
                SortDir::Desc => want.chars().rev().collect(),
            };
            assert_eq!(got, want, "{sort} {dir:?}");
        }
    }
}

#[test]
fn the_time_sort_compares_instants_and_breaks_ties_by_id() {
    let rows = [
        spawned("2026-12-01T10:00:00.5Z", "b"),
        spawned("2026-12-01T10:00:00Z", "z"),
        spawned("2026-12-01T11:00:00+01:00", "y"),
    ];
    let got = ask(&rows, &query(InvocationView::Rows));
    assert_eq!(ids(&got), ["b", "z", "y"]);
}

#[test]
fn a_page_holds_its_limit_and_keeps_the_total() {
    for (limit, offset, want) in [
        (2, 0, "dc"),
        (2, 2, "ba"),
        (3, 3, "a"),
        (2, 4, ""),
        (2, usize::MAX, ""),
        (0, 0, ""),
        (MAX_LIMIT, 0, "dcba"),
    ] {
        let q = InvocationQuery {
            limit,
            offset,
            ..query(InvocationView::Rows)
        };
        let got = ask(&four(), &q);
        assert_eq!(ids(&got).concat(), want, "{limit} {offset}");
        assert_eq!(got["total"], 4);
        assert_eq!(got["limit"], limit);
        assert_eq!(got["offset"], offset);
    }
}

#[test]
fn a_page_holds_at_most_the_maximum_limit() {
    let rows: Vec<_> = (0..=MAX_LIMIT)
        .map(|i| spawned("2026-12-01T10:00:00Z", &format!("{i:04}")))
        .collect();
    let page = |limit, offset| {
        let q = InvocationQuery {
            limit,
            offset,
            ..query(InvocationView::Rows)
        };
        ids(&ask(&rows, &q)).len()
    };
    assert_eq!(page(DEFAULT_LIMIT, 0), DEFAULT_LIMIT);
    assert_eq!(page(MAX_LIMIT, 0), MAX_LIMIT);
    assert_eq!(page(MAX_LIMIT, MAX_LIMIT), 1);
    let q = InvocationQuery {
        limit: MAX_LIMIT + 1,
        ..query(InvocationView::Rows)
    };
    let err = ask_error(&q);
    assert!(err.contains("1001"), "{err}");
}

#[test]
fn the_window_includes_from_excludes_to_and_drops_a_bad_time() {
    let rows = [
        spawned("2026-12-01T09:59:59Z", "before"),
        spawned("2026-12-01T10:00:00Z", "first"),
        spawned("2026-12-01T12:59:59Z", "last"),
        spawned("2026-12-01T13:00:00Z", "after"),
        spawned("soon", "bad"),
        spawned("", "empty"),
    ];
    let got = ask(&rows, &query(InvocationView::Rows));
    assert_eq!(ids(&got), ["last", "first"]);
    assert_eq!(got["total"], 2);
}

#[test]
fn the_default_query_is_the_rows_of_the_last_thirty_days() {
    let rows = [
        spawned("2026-11-01T17:59:59Z", "old"),
        spawned("2026-11-01T18:00:00Z", "new"),
    ];
    let got = ask(&rows, &InvocationQuery::default());
    assert_eq!(got["from"], "2026-11-01T18:00:00Z");
    assert_eq!(got["to"], "2026-12-01T18:00:00Z");
    assert_eq!(ids(&got), ["new"]);
}

#[test]
fn a_bad_range_is_an_error_that_names_it() {
    let q = InvocationQuery {
        range: range("yesterday", "2026-12-01T10:00:00Z"),
        ..InvocationQuery::default()
    };
    let err = ask_error(&q);
    assert!(err.contains("yesterday"), "{err}");
}

#[test]
fn each_key_filters_and_groups_by_its_own_value() {
    for (key, value) in [
        ("requested", "opus"),
        ("ran_as", "codex-sol"),
        ("outcome", "substituted"),
        ("by", "respawn"),
        ("mode", "replace"),
        ("project", "/a%2Cb%3Ac"),
        ("run", "telemetry-ui"),
        ("task", "T-4"),
        ("pool", "claude"),
        ("ran_pool", "codex"),
        ("pool_state", "tight"),
        ("teammate", "codex-sol"),
        ("agent", "codex"),
        ("model", "gpt-6.2-sol"),
        ("phase", "plan"),
        ("role", "opus-1"),
        ("record", "r-b"),
        ("date", "2026-12-01"),
        ("hour", "10"),
        ("weekday", "2"),
    ] {
        let q = InvocationQuery {
            filter: Filter::parse([format!("{key}:{value}").as_str()]).unwrap(),
            ..by(InvocationView::Breakdown, key)
        };
        let other = Invocation {
            requested: "x".into(),
            ran_as: None,
            pool: None,
            ..refused("2026-11-30T09:00:00Z", "other")
        };
        let q = InvocationQuery {
            range: TimeRange::default(),
            ..q
        };
        let got = ask(&[substituted("2026-12-01T10:30:00Z", "b"), other], &q);
        assert_eq!(got["total"], 1, "{key}");
        let shown = value.replace("%2C", ",").replace("%3A", ":");
        assert_eq!(got["rows"][0]["key"], shown.as_str(), "{key}");
    }
}

#[test]
fn a_missing_value_is_a_dash() {
    for key in [
        "ran_as",
        "project",
        "run",
        "task",
        "pool",
        "ran_pool",
        "pool_state",
        "agent",
        "model",
        "phase",
        "role",
        "record",
    ] {
        let row = Invocation {
            project: None,
            pool: None,
            ..refused("2026-12-01T10:30:00Z", "c")
        };
        let q = InvocationQuery {
            filter: Filter::parse([format!("{key}:-").as_str()]).unwrap(),
            ..by(InvocationView::Breakdown, key)
        };
        let got = ask(&[row, substituted("2026-12-01T10:30:00Z", "b")], &q);
        assert_eq!(got["rows"][0]["key"], "-", "{key}");
        assert_eq!(got["total"], 1, "{key}");
    }
}

#[test]
fn filters_join_keys_with_and_and_values_with_or() {
    for (params, want) in [
        (vec!["requested:opus,outcome:refused"], "c"),
        (vec!["outcome:spawned", "outcome:refused"], "ca"),
        (vec!["requested:sonnet", "hour:12,hour:11"], "d"),
        (vec!["requested:nobody"], ""),
    ] {
        let q = InvocationQuery {
            filter: Filter::parse(params.iter().copied()).unwrap(),
            ..query(InvocationView::Rows)
        };
        assert_eq!(ids(&ask(&four(), &q)).concat(), want, "{params:?}");
    }
}

#[test]
fn an_empty_input_answers_every_mode() {
    let head = |body: Value| {
        let mut want = json!({
            "from": "2026-12-01T10:00:00Z",
            "to": "2026-12-01T13:00:00Z",
            "complete_since": null,
            "total": 0,
        });
        let want_map = want.as_object_mut().unwrap();
        want_map.extend(body.as_object().unwrap().clone());
        want
    };
    let empty = |q: &InvocationQuery| {
        serde_json::to_value(query_invocations(&[], None, q, now()).unwrap()).unwrap()
    };
    let series = empty(&query(InvocationView::Series));
    assert_eq!(
        series["series"],
        json!([{"key": "total", "values": [0, 0, 0], "total": 0}])
    );
    assert_eq!(series["complete_since"], Value::Null);
    assert_eq!(
        empty(&by(InvocationView::Series, "pool"))["series"],
        json!([])
    );
    assert_eq!(
        empty(&by(InvocationView::Breakdown, "pool")),
        head(json!({"by": ["pool"], "rows": []}))
    );
    assert_eq!(
        empty(&by(InvocationView::Breakdown, "pool,run")),
        head(json!({"by": ["pool", "run"], "row_keys": [], "col_keys": [], "cells": []}))
    );
    assert_eq!(
        empty(&query(InvocationView::Flows)),
        head(json!({"links": []}))
    );
    assert_eq!(
        empty(&query(InvocationView::Rhythm))["counts"],
        json!(vec![vec![0; 24]; 7])
    );
    assert_eq!(
        empty(&query(InvocationView::Rows)),
        head(json!({"limit": 200, "offset": 0, "rows": []}))
    );
}

#[test]
fn an_unknown_word_is_an_error_that_names_it() {
    let errors = [
        ("teamate", "teamate".parse::<InvocationKey>().unwrap_err()),
        ("pie", "pie".parse::<InvocationView>().unwrap_err()),
        ("cost", "cost".parse::<InvocationSort>().unwrap_err()),
        ("up", "up".parse::<SortDir>().unwrap_err()),
        (
            "via",
            Filter::<InvocationKey>::parse(["via:opus"]).unwrap_err(),
        ),
        (
            "pool,via",
            parse_by::<InvocationKey>("pool,via").unwrap_err(),
        ),
        (
            "pool,run,by",
            parse_by::<InvocationKey>("pool,run,by").unwrap_err(),
        ),
    ];
    for (word, err) in errors {
        let text = format!("{err:#}");
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn a_mode_rejects_a_by_it_cannot_answer() {
    use InvocationKey::{By, Pool, Run};
    for (mode, keys, want) in [
        (InvocationView::Breakdown, vec![], "breakdown"),
        (
            InvocationView::Breakdown,
            vec![Pool, Run, By],
            "`pool,run,by`",
        ),
        (InvocationView::Series, vec![Pool, Run], "`pool,run`"),
        (InvocationView::Series, vec![Pool, Run, By], "`pool,run,by`"),
        (InvocationView::Flows, vec![Pool, Run, By], "`pool,run,by`"),
        (InvocationView::Rhythm, vec![Pool, Run, By], "`pool,run,by`"),
        (InvocationView::Rows, vec![Pool, Run, By], "`pool,run,by`"),
    ] {
        let q = InvocationQuery {
            by: keys,
            ..query(mode)
        };
        let err = ask_error(&q);
        assert!(err.contains(want), "{mode:?}: {err}");
    }
}

fn entry(ts: &str, pool: &str, window: Option<&str>, scope: Option<&str>) -> QuotaHistoryEntry {
    serde_json::from_value(json!({
        "ts": ts,
        "pool": pool,
        "window": window,
        "minutes": window.map(|_| 300),
        "scope_model": scope,
        "used": window.map(|_| 0.5),
        "resets_at": null,
        "state": "ok",
        "source": "get_usage",
        "action": null,
        "note": null,
    }))
    .unwrap()
}

fn history() -> Vec<QuotaHistoryEntry> {
    vec![
        entry("2026-12-01T12:00:00Z", "claude", Some("7d"), Some("opus")),
        entry("2026-12-01T10:00:00Z", "claude", Some("5h"), None),
        entry("2026-12-01T11:00:00Z", "claude", None, None),
        entry("2026-12-01T12:59:59Z", "codex", Some("5h"), None),
        entry("2026-12-01T13:00:00Z", "codex", Some("7d"), None),
        entry("2026-11-03T08:00:00Z", "codex", Some("7d"), None),
        entry("soon", "codex", Some("7d"), None),
    ]
}

fn history_query() -> QuotaHistoryQuery {
    QuotaHistoryQuery {
        range: range("2026-12-01T10:00:00Z", "2026-12-01T13:00:00Z"),
        ..QuotaHistoryQuery::default()
    }
}

fn ask_history(entries: &[QuotaHistoryEntry], q: &QuotaHistoryQuery) -> Value {
    serde_json::to_value(query_quota_history(entries, q, now()).unwrap()).unwrap()
}

#[test]
fn the_quota_history_is_the_window_in_time_order() {
    let all = history();
    let got = ask_history(&all, &history_query());
    let want = json!({
        "from": "2026-12-01T10:00:00Z",
        "to": "2026-12-01T13:00:00Z",
        "data_starts_at": "2026-11-03T08:00:00Z",
        "entries": [all[1], all[2], all[0], all[3]],
    });
    assert_eq!(got, want);
}

#[test]
fn the_quota_history_filters_by_pool_window_and_scope() {
    for (pool, window, scope, want) in [
        (Some("claude"), None, None, vec![1, 2, 0]),
        (None, Some("5h"), None, vec![1, 3]),
        (None, None, Some("opus"), vec![0]),
        (None, None, Some("Opus"), vec![0]),
        (Some("codex"), Some("5h"), None, vec![3]),
        (Some("claude"), Some("7d"), Some("opus"), vec![0]),
        (Some("codex"), None, Some("opus"), vec![]),
        (Some("local"), None, None, vec![]),
    ] {
        let q = QuotaHistoryQuery {
            pool: pool.map(String::from),
            window: window.map(String::from),
            scope_model: scope.map(String::from),
            ..history_query()
        };
        let all = history();
        let got = ask_history(&all, &q);
        let entries: Vec<_> = want.iter().map(|i| &all[*i]).collect();
        assert_eq!(
            got["entries"],
            json!(entries),
            "{pool:?} {window:?} {scope:?}"
        );
        assert_eq!(got["data_starts_at"], "2026-11-03T08:00:00Z");
    }
}

#[test]
fn an_empty_quota_history_covers_the_default_range() {
    let got = ask_history(&[], &QuotaHistoryQuery::default());
    let want = json!({
        "from": "2026-11-01T18:00:00Z",
        "to": "2026-12-01T18:00:00Z",
        "data_starts_at": null,
        "entries": [],
    });
    assert_eq!(got, want);
}

#[test]
fn a_bad_quota_history_range_is_an_error_that_names_it() {
    let q = QuotaHistoryQuery {
        range: range("2026-12-01T10:00:00Z", "2026-12-01T10:00:00Z"),
        ..QuotaHistoryQuery::default()
    };
    let err = format!(
        "{:#}",
        query_quota_history(&history(), &q, now()).unwrap_err()
    );
    assert!(err.contains("2026-12-01T10:00:00Z"), "{err}");
}
