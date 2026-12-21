use serde::Serialize;

use crate::execution::legacy::Record;
use crate::runtime::Backend;
use crate::telemetry::collect::LiveRow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    NeedsInput,
    Working,
    Idle,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenPane {
    pub backend: Backend,
    pub pane_id: String,
    pub agent_status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentRow {
    pub record_id: String,
    pub role: String,
    pub teammate: String,
    pub via: Option<String>,
    pub kind: String,
    pub agent: String,
    pub model: String,
    pub project: Option<String>,
    pub run: Option<String>,
    pub task_id: Option<String>,
    pub phase: Option<String>,
    pub pool: String,
    pub task_head: String,
    pub cost_usd: f64,
    pub unpriced_events: u64,
    pub started_at: String,
    pub last_event_at: Option<String>,
    pub state: AgentState,
    pub agent_status: Option<String>,
    pub backend: Backend,
    pub workspace_id: Option<String>,
    pub pane_id: Option<String>,
    pub reachable: bool,
}

pub fn agent_workspaces(live: &[LiveRow], records: &[Record]) -> Vec<(Backend, String)> {
    let mut out: Vec<(Backend, String)> = Vec::new();
    for record in live.iter().filter_map(|row| record_of(records, row)) {
        let Some(workspace) = record.workspace_id.clone() else {
            continue;
        };
        let key = (record.backend, workspace);
        if record.pane_id.is_some() && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

pub fn agent_rows(live: &[LiveRow], records: &[Record], seen: &[SeenPane]) -> Vec<AgentRow> {
    let mut rows: Vec<AgentRow> = live
        .iter()
        .filter_map(|row| Some(agent_row(row, record_of(records, row)?, seen)))
        .collect();
    rows.sort_by(|a, b| {
        (a.state, &a.project, &a.role, &a.record_id).cmp(&(
            b.state,
            &b.project,
            &b.role,
            &b.record_id,
        ))
    });
    rows
}

fn record_of<'a>(records: &'a [Record], row: &LiveRow) -> Option<&'a Record> {
    records.iter().find(|r| r.record_id == row.record_id)
}

fn pane_of<'a>(record: &Record, seen: &'a [SeenPane]) -> Option<&'a SeenPane> {
    let pane = record.pane_id.as_deref()?;
    seen.iter()
        .find(|s| s.backend == record.backend && s.pane_id == pane)
}

fn state_of(row: &LiveRow, record: &Record, status: Option<&str>) -> AgentState {
    if !record.execution_status().is_live() {
        return AgentState::Finished;
    }
    match status {
        Some("blocked") => AgentState::NeedsInput,
        Some("working") => AgentState::Working,
        Some("idle" | "done") => AgentState::Idle,
        _ if row.idle => AgentState::Idle,
        _ => AgentState::Working,
    }
}

fn agent_row(row: &LiveRow, record: &Record, seen: &[SeenPane]) -> AgentRow {
    let pane = pane_of(record, seen);
    let agent_status = pane.and_then(|p| p.agent_status.clone());
    AgentRow {
        record_id: row.record_id.clone(),
        role: row.role.clone(),
        teammate: row.teammate.clone(),
        via: row.via.clone(),
        kind: row.kind.clone(),
        agent: row.agent.clone(),
        model: row.model.clone(),
        project: row.project.clone(),
        run: row.run.clone(),
        task_id: record.task_id.clone(),
        phase: row.phase.clone(),
        pool: row.pool.clone(),
        task_head: row.task_head.clone(),
        cost_usd: row.cost_usd,
        unpriced_events: row.unpriced_events,
        started_at: record.created_at.clone(),
        last_event_at: row.last_event_at.clone(),
        state: state_of(row, record, agent_status.as_deref()),
        agent_status,
        backend: record.backend,
        workspace_id: record.workspace_id.clone(),
        pane_id: record.pane_id.clone(),
        reachable: pane.is_some(),
    }
}
