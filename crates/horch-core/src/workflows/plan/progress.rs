use serde::Serialize;

use super::{Plan, PlannedPhase};
use crate::taskledger::model::HeldReason;
use crate::taskledger::tasks::Task;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseProgress {
    pub id: String,
    pub title: String,
    pub state: String,
    pub task: Option<String>,
}

pub fn progress(plan: &Plan, tasks: &[Task]) -> Vec<PhaseProgress> {
    plan.tickets
        .iter()
        .map(|ticket| {
            let phase = format!("{}/{}", plan.id, ticket.id);
            let of_phase: Vec<&Task> = tasks
                .iter()
                .filter(|t| t.phase.as_deref() == Some(&phase))
                .collect();
            let (state, task) = match of_phase.iter().max_by_key(|t| t.seq) {
                None => ("unqueued".to_string(), None),
                Some(newest) => (state(ticket, &of_phase, newest), Some(newest.short())),
            };
            PhaseProgress {
                id: ticket.id.clone(),
                title: ticket.title.clone(),
                state,
                task,
            }
        })
        .collect()
}

fn state(ticket: &PlannedPhase, tasks: &[&Task], newest: &Task) -> String {
    let is_expanded = ticket.fan_out.is_some() && tasks.len() > 1;
    let is_open = tasks
        .iter()
        .any(|t| !matches!(t.status.as_str(), "done" | "cancelled"));
    match (is_expanded, is_open) {
        (true, true) => "active".to_string(),
        (true, false) => "completed".to_string(),
        (false, _) => task_state(newest),
    }
}

pub(crate) fn task_state(t: &Task) -> String {
    let gated = t
        .held_reason
        .as_deref()
        .is_some_and(|r| r.starts_with(HeldReason::GATE_PREFIX));
    match t.status.as_str() {
        "done" => "completed".into(),
        "running" | "landing" => "active".into(),
        "queued" if gated => "gate-waiting".into(),
        other => other.into(),
    }
}
