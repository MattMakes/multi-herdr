use horch_core::execution::legacy::Record;
use horch_core::execution::ExecutionStatus;
use horch_core::runtime::Backend;
use horch_core::telemetry::collect::LiveRow;
use horch_core::telemetry::query::{agent_rows, agent_workspaces, AgentState, SeenPane};

fn record(id: &str, workspace: &str, pane: Option<&str>, state: ExecutionStatus) -> Record {
    Record {
        record_id: id.into(),
        role: format!("role-{id}"),
        created_at: "2026-12-01T17:00:00Z".into(),
        workspace_id: Some(workspace.into()),
        pane_id: pane.map(str::to_string),
        state: Some(state),
        ..Record::default()
    }
}

fn live(id: &str, idle: bool) -> LiveRow {
    LiveRow {
        record_id: id.into(),
        role: format!("role-{id}"),
        project: Some("/p".into()),
        task_head: format!("task of {id}"),
        cost_usd: 1.25,
        last_event_at: Some("2026-12-01T17:55:00Z".into()),
        idle,
        ..LiveRow::default()
    }
}

fn seen(backend: Backend, pane: &str, status: Option<&str>) -> SeenPane {
    SeenPane {
        backend,
        pane_id: pane.into(),
        agent_status: status.map(str::to_string),
    }
}

fn state_with(status: Option<&str>, idle: bool, state: ExecutionStatus) -> AgentState {
    let records = [record("a", "w2", Some("w2:p3"), state)];
    let panes = [seen(Backend::Herdr, "w2:p3", status)];
    agent_rows(&[live("a", idle)], &records, &panes)[0].state
}

#[test]
fn the_pane_host_status_decides_the_state_of_a_live_session() {
    let running = ExecutionStatus::Running;
    for (status, idle, want) in [
        (Some("blocked"), false, AgentState::NeedsInput),
        (Some("blocked"), true, AgentState::NeedsInput),
        (Some("working"), true, AgentState::Working),
        (Some("idle"), false, AgentState::Idle),
        (Some("done"), false, AgentState::Idle),
        (Some("unknown"), false, AgentState::Working),
        (Some("unknown"), true, AgentState::Idle),
        (None, false, AgentState::Working),
        (None, true, AgentState::Idle),
    ] {
        assert_eq!(
            state_with(status, idle, running.clone()),
            want,
            "{status:?} idle={idle}"
        );
    }
}

#[test]
fn a_session_that_ended_is_finished_whatever_its_pane_says() {
    for status in [Some("blocked"), Some("working"), None] {
        assert_eq!(
            state_with(status, false, ExecutionStatus::Done),
            AgentState::Finished
        );
    }
}

#[test]
fn a_row_carries_where_its_pane_is_and_whether_the_host_listed_it() {
    let mut hc = record("b", "space-1", Some("term-9"), ExecutionStatus::Running);
    hc.backend = Backend::Hc;
    let records = [
        record("a", "w2", Some("w2:p3"), ExecutionStatus::Running),
        hc,
        record("c", "w2", None, ExecutionStatus::Running),
    ];
    let panes = [
        seen(Backend::Herdr, "w2:p3", Some("working")),
        seen(Backend::Herdr, "term-9", Some("blocked")),
    ];
    let rows = agent_rows(
        &[live("a", false), live("b", false), live("c", false)],
        &records,
        &panes,
    );
    let by = |id: &str| rows.iter().find(|r| r.record_id == id).unwrap();
    assert_eq!(by("a").pane_id.as_deref(), Some("w2:p3"));
    assert_eq!(by("a").workspace_id.as_deref(), Some("w2"));
    assert_eq!(by("a").backend, Backend::Herdr);
    assert_eq!(by("a").started_at, "2026-12-01T17:00:00Z");
    assert_eq!(by("a").task_head, "task of a");
    assert_eq!(by("a").agent_status.as_deref(), Some("working"));
    assert!(by("a").reachable);
    assert_eq!(by("b").backend, Backend::Hc);
    assert!(!by("b").reachable, "a pane of another backend matched");
    assert_eq!(by("b").agent_status, None);
    assert_eq!(by("b").state, AgentState::Working);
    assert!(!by("c").reachable);
    assert_eq!(by("c").pane_id, None);
}

#[test]
fn rows_sort_by_state_then_project_and_role_and_a_row_without_a_record_is_left_out() {
    let records = [
        record("w", "w1", Some("w1:p1"), ExecutionStatus::Running),
        record("n", "w1", Some("w1:p2"), ExecutionStatus::Running),
        record("f", "w1", Some("w1:p3"), ExecutionStatus::Done),
        record("i", "w1", Some("w1:p4"), ExecutionStatus::Running),
    ];
    let panes = [
        seen(Backend::Herdr, "w1:p1", Some("working")),
        seen(Backend::Herdr, "w1:p2", Some("blocked")),
        seen(Backend::Herdr, "w1:p4", Some("idle")),
    ];
    let rows = agent_rows(
        &[
            live("f", false),
            live("i", false),
            live("ghost", false),
            live("w", false),
            live("n", false),
        ],
        &records,
        &panes,
    );
    let ids: Vec<&str> = rows.iter().map(|r| r.record_id.as_str()).collect();
    assert_eq!(ids, ["n", "w", "i", "f"]);
}

#[test]
fn each_workspace_with_a_recorded_pane_is_asked_once() {
    let mut hc = record("d", "w2", Some("term-1"), ExecutionStatus::Running);
    hc.backend = Backend::Hc;
    let records = [
        record("a", "w2", Some("w2:p1"), ExecutionStatus::Running),
        record("b", "w2", Some("w2:p2"), ExecutionStatus::Running),
        record("c", "w5", None, ExecutionStatus::Running),
        hc,
        record("old", "w9", Some("w9:p1"), ExecutionStatus::Running),
    ];
    let rows = [
        live("a", false),
        live("b", false),
        live("c", false),
        live("d", false),
    ];
    assert_eq!(
        agent_workspaces(&rows, &records),
        vec![
            (Backend::Herdr, "w2".to_string()),
            (Backend::Hc, "w2".to_string())
        ]
    );
}

#[test]
fn a_worker_row_carries_its_ledger_task_and_an_orchestrator_row_has_none() {
    let mut worker = record("a", "w2", Some("w2:p3"), ExecutionStatus::Running);
    worker.task_id = Some("T-7".into());
    let records = [
        worker,
        record("o", "w2", Some("w2:p1"), ExecutionStatus::Running),
    ];
    let rows = agent_rows(&[live("a", false), live("o", false)], &records, &[]);
    let json =
        |id: &str| serde_json::to_value(rows.iter().find(|r| r.record_id == id).unwrap()).unwrap();
    assert_eq!(json("a")["task_id"], "T-7");
    assert_eq!(json("o")["task_id"], serde_json::Value::Null);
}

#[test]
fn a_row_serializes_its_state_and_backend_as_lowercase_words() {
    let records = [record("a", "w2", Some("w2:p3"), ExecutionStatus::Running)];
    let panes = [seen(Backend::Herdr, "w2:p3", Some("blocked"))];
    let rows = agent_rows(&[live("a", false)], &records, &panes);
    let json = serde_json::to_value(&rows[0]).unwrap();
    assert_eq!(json["state"], "needs_input");
    assert_eq!(json["backend"], "herdr");
    assert_eq!(json["reachable"], true);
    assert_eq!(json["cost_usd"], 1.25);
}
