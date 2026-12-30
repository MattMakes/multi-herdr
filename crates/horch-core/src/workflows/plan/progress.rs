use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::Connection;
use serde::Serialize;

use super::render::step_in;
use super::Plan;
use crate::taskledger::map::ticket_facts;
use crate::taskledger::model::HeldReason;
use crate::taskledger::orchestrator_steps::OrchestratorWork;
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::teams::known_team;
use crate::workflows::graph::Edge;
use crate::workflows::work::Work;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseProgress {
    pub id: String,
    pub title: String,
    pub state: String,
    pub task: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct RunGraph {
    pub workflows: Vec<String>,
    pub nodes: Vec<RunPhase>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Serialize)]
pub struct RunPhase {
    #[serde(flatten)]
    pub progress: PhaseProgress,
    pub tasks: Vec<String>,
    pub teammate: Option<String>,
    pub skills: Vec<String>,
    pub gate: Option<String>,
    pub failure: Option<String>,
    pub kind: PhaseKind,
    pub node: Option<String>,
    pub members: Vec<MemberProgress>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PhaseKind {
    Step,
    Orchestrator,
    Team,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemberProgress {
    pub task: String,
    pub teammate: Option<String>,
    pub state: String,
    pub failure: Option<String>,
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
            let is_a_team = matches!(ticket.work, Work::Team { .. });
            let is_a_placeholder = is_a_team || ticket.fan_out.is_some();
            let (state, task) = match of_phase.iter().max_by_key(|t| t.seq) {
                None => ("unqueued".to_string(), None),
                Some(newest) => (
                    state(is_a_placeholder, &of_phase, newest),
                    Some(newest.short()),
                ),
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

impl RunGraph {
    pub fn of_run(conn: &Connection, run_id: &str) -> Result<RunGraph> {
        let tasks = tasks::of_run(conn, run_id)?;
        let mut phases: BTreeMap<&str, Vec<&Task>> = BTreeMap::new();
        for task in &tasks {
            if let Some(phase) = task.phase.as_deref().filter(|p| p.contains('/')) {
                phases.entry(phase).or_default().push(task);
            }
        }
        let mut graph = RunGraph::default();
        for (phase, of_phase) in &phases {
            let (Some(first), Some(newest)) = (of_phase.first(), of_phase.last()) else {
                continue;
            };
            graph.add_workflow_of(phase);
            graph.nodes.push(RunPhase::of(phase, of_phase, newest));
            for blocker in tasks::blockers(conn, &first.task_id)? {
                let is_first = |(_, others): &(&&str, &Vec<&Task>)| {
                    others.first().is_some_and(|t| t.seq == blocker.seq)
                };
                graph
                    .edges
                    .extend(phases.iter().find(is_first).map(|(from, _)| Edge {
                        from: from.to_string(),
                        to: phase.to_string(),
                    }));
            }
        }
        Ok(graph)
    }

    fn add_workflow_of(&mut self, phase: &str) {
        let workflow = phase.split('/').next().unwrap_or_default();
        if !self.workflows.iter().any(|known| known == workflow) {
            self.workflows.push(workflow.to_string());
        }
    }
}

impl RunPhase {
    fn of(phase: &str, tasks: &[&Task], newest: &Task) -> RunPhase {
        let (placeholders, others): (Vec<&Task>, Vec<&Task>) =
            tasks.iter().partition(|t| is_replaced_by_its_members(t));
        let has_a_placeholder = !placeholders.is_empty();
        let members = others.into_iter().filter(|_| has_a_placeholder);
        let failed = tasks.iter().find(|t| t.is_held_for_failed_attempts());
        RunPhase {
            progress: PhaseProgress {
                id: phase.to_string(),
                title: tasks[0].title.clone(),
                state: state(has_a_placeholder, tasks, newest),
                task: Some(newest.short()),
            },
            tasks: tasks.iter().map(|t| t.short()).collect(),
            teammate: newest.primary_persona.clone(),
            skills: newest.skills.clone(),
            gate: newest.gate_question().map(str::to_string),
            failure: failed.and_then(|t| t.held_reason.clone()),
            kind: PhaseKind::of(tasks),
            node: tasks.iter().find_map(|t| step_in(ticket_of(t))),
            members: members.map(MemberProgress::of).collect(),
        }
    }
}

impl PhaseKind {
    fn of(tasks: &[&Task]) -> PhaseKind {
        let decides = |t: &&Task| OrchestratorWork::of(t) == Some(OrchestratorWork::Decide);
        if tasks.iter().any(|t| known_team(t).is_some()) {
            PhaseKind::Team
        } else if tasks.iter().any(decides) {
            PhaseKind::Orchestrator
        } else {
            PhaseKind::Step
        }
    }
}

impl MemberProgress {
    fn of(task: &Task) -> MemberProgress {
        let is_failed = task.is_held_for_failed_attempts();
        MemberProgress {
            task: task.short(),
            teammate: task.claimable_by.clone().or(task.primary_persona.clone()),
            state: task_state(task),
            failure: task.held_reason.clone().filter(|_| is_failed),
        }
    }
}

fn ticket_of(task: &Task) -> &str {
    task.ticket_snapshot.as_deref().unwrap_or_default()
}

fn is_replaced_by_its_members(task: &Task) -> bool {
    known_team(task).is_some() || ticket_facts(ticket_of(task)).fan_out.is_some()
}

fn state(has_a_placeholder: bool, tasks: &[&Task], newest: &Task) -> String {
    let is_expanded = has_a_placeholder && tasks.len() > 1;
    let is_open = tasks
        .iter()
        .any(|t| !matches!(t.status.as_str(), "done" | "cancelled"));
    match (is_expanded, is_open) {
        (true, true) => "active".to_string(),
        (true, false) => "completed".to_string(),
        (false, _) => task_state(newest),
    }
}

fn task_state(t: &Task) -> String {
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
