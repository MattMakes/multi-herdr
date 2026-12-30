use crate::common;
use horch_core::clock::civil::{DateTime, Utc};

use std::path::Path;

use horch_core::clock;
use horch_core::execution::legacy::LedgerRecordV1;
use horch_core::execution::store::{self, ExecutionStore, STATE_DB};
use horch_core::execution::{ExecutionStatus, FailureKind, LaunchStage};
use horch_core::telemetry::collect::{done_record_ids, read_ledgers};
use horch_core::telemetry::{Event, TokenClasses};

const NOW: &str = "2026-10-02T12:00:00Z";

fn now() -> DateTime<Utc> {
    clock::parse(NOW).unwrap()
}

fn record(id: &str, state: Option<ExecutionStatus>) -> LedgerRecordV1 {
    let mut r = LedgerRecordV1 {
        record_id: id.to_string(),
        session_id: None,
        agent: "claude".into(),
        tier: "sonnet".into(),
        model: "claude-sonnet-5-5".into(),
        role: id.to_string(),
        status: "working".into(),
        task: "ai_docs/plans/x.md".into(),
        created_at: NOW.into(),
        updated_at: NOW.into(),
        project: Some("/work/typed".into()),
        ..LedgerRecordV1::default()
    };
    if let Some(s) = state {
        r.set_state(s);
    }
    r
}

fn typed_records() -> Vec<LedgerRecordV1> {
    vec![
        record("planned", Some(ExecutionStatus::Planned)),
        record("starting", Some(ExecutionStatus::Starting)),
        record("running", Some(ExecutionStatus::Running)),
        record("done", Some(ExecutionStatus::Done)),
        record(
            "failed",
            Some(ExecutionStatus::Failed {
                failure: FailureKind::AgentExited { code: Some(2) },
            }),
        ),
        record(
            "launch-failed",
            Some(ExecutionStatus::LaunchFailed {
                stage: LaunchStage::Split,
                reason: "no such pane".into(),
            }),
        ),
    ]
}

const OLD_LEDGER: &str = r#"[
  {
    "record_id": "old-working",
    "session_id": null,
    "agent": "codex",
    "tier": "codex-sol",
    "model": "gpt-5",
    "role": "codex-sol-1",
    "status": "working",
    "task": "old task",
    "history": [],
    "created_at": "2026-10-02T11:00:00Z",
    "updated_at": "2026-10-02T11:00:00Z"
  },
  {
    "record_id": "old-done",
    "session_id": null,
    "agent": "codex",
    "tier": "codex-sol",
    "model": "gpt-5",
    "role": "codex-sol-2",
    "status": "done",
    "task": "old task",
    "history": [],
    "created_at": "2026-10-02T11:00:00Z",
    "updated_at": "2026-10-02T11:00:00Z"
  }
]"#;

fn state_root(root: &Path) {
    let typed = ExecutionStore::in_db(root, &root.join(STATE_DB), "/work/typed");
    std::fs::write(
        typed.path(),
        ExecutionStore::render_json(&typed_records()).unwrap(),
    )
    .unwrap();
    let old = ExecutionStore::in_db(root, &root.join(STATE_DB), "/work/old");
    std::fs::write(old.path(), OLD_LEDGER).unwrap();
    let dataset = root.join("multi-herdr/-work-typed");
    std::fs::create_dir_all(&dataset).unwrap();
    std::fs::write(
        dataset.join("ledger.json"),
        ExecutionStore::render_json(&[record("dataset", Some(ExecutionStatus::Running))]).unwrap(),
    )
    .unwrap();
}

fn event(record_id: &str, ts: &str) -> Event {
    Event {
        ts: ts.into(),
        project: Some("/work/typed".into()),
        record_id: record_id.into(),
        session_id: format!("sid-{record_id}"),
        event_id: format!("ev-{record_id}"),
        role: record_id.into(),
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
        tokens: TokenClasses::default(),
        cost_usd: Some(0.01),
        harness_cost: None,
        run: None,
    }
}

fn live_ids(rows: &[horch_core::telemetry::collect::LiveRow]) -> Vec<String> {
    let mut ids: Vec<String> = rows.iter().map(|r| r.record_id.clone()).collect();
    ids.sort();
    ids
}

#[test]
fn arc_23_telemetry_reads_executions() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("state");
    std::fs::create_dir_all(&root).unwrap();
    state_root(&root);

    let ledgers = store::read_all_ledgers(&root);
    assert_eq!(ledgers.len(), 2, "{ledgers:?}");
    let all = read_ledgers(&root);
    let ids: Vec<&str> = all.iter().map(|r| r.record_id.as_str()).collect();
    assert!(!ids.contains(&"dataset"), "dataset tree read: {ids:?}");
    assert_eq!(all.len(), 8, "{ids:?}");

    let old_working = all.iter().find(|r| r.record_id == "old-working").unwrap();
    assert!(old_working.state.is_none());
    assert_eq!(old_working.execution_status(), ExecutionStatus::Running);

    let home = tmp.path().join("home");
    let mut c = common::open_collector(&root, common::locations(&home), now());
    let snap = c.tick(now()).unwrap();
    assert_eq!(
        live_ids(&snap.live),
        vec!["old-working", "running", "starting"],
        "Planned, Done, Failed and LaunchFailed are not live"
    );
    assert!(snap.live.iter().all(|r| r.status == "working"));

    let done = done_record_ids(&all);
    let mut done: Vec<&str> = done.iter().map(String::as_str).collect();
    done.sort();
    assert_eq!(done, vec!["done", "failed", "launch-failed", "old-done"]);
}

#[test]
fn arc_23_failed_executions_are_never_live() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("state");
    std::fs::create_dir_all(&root).unwrap();
    state_root(&root);
    let recent = "2026-10-02T11:58:00Z";
    let events: Vec<Event> = ["done", "failed", "launch-failed", "planned"]
        .iter()
        .map(|id| event(id, recent))
        .collect();
    let folder = horch_core::telemetry::dir(&root);
    let mut store = horch_core::telemetry::store::Store::open(&folder, now(), 35).unwrap();
    assert_eq!(store.append(events).unwrap(), 4);

    let home = tmp.path().join("home");
    let mut c = common::open_collector(&root, common::locations(&home), now());
    let snap = c.tick(now()).unwrap();

    assert_eq!(
        live_ids(&snap.live),
        vec!["done", "old-working", "planned", "running", "starting"]
    );
    let idle: Vec<(&str, bool)> = snap
        .live
        .iter()
        .map(|r| (r.record_id.as_str(), r.idle))
        .collect();
    assert!(idle.contains(&("starting", true)), "{idle:?}");
    assert!(idle.contains(&("done", false)), "{idle:?}");
}
