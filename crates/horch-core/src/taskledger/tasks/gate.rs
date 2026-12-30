use anyhow::{bail, Result};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{params, Connection};

use crate::taskledger::model::{HeldReason, TaskStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateAnswer {
    Yes,
    No,
}

impl GateAnswer {
    pub fn as_str(self) -> &'static str {
        match self {
            GateAnswer::Yes => "yes",
            GateAnswer::No => "no",
        }
    }
}

impl FromSql for GateAnswer {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let word = value.as_str()?;
        [GateAnswer::Yes, GateAnswer::No]
            .into_iter()
            .find(|answer| answer.as_str() == word)
            .ok_or(FromSqlError::InvalidType)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateSpec {
    pub question: String,
    pub default: Option<GateAnswer>,
    pub timeout_s: Option<u32>,
}

impl From<String> for GateSpec {
    fn from(question: String) -> Self {
        GateSpec {
            question,
            default: None,
            timeout_s: None,
        }
    }
}

impl From<&str> for GateSpec {
    fn from(question: &str) -> Self {
        question.to_string().into()
    }
}

pub(super) fn record(conn: &Connection, task_id: &str, gate: &GateSpec) -> Result<()> {
    conn.execute(
        "UPDATE tasks SET held_reason = ?2 WHERE task_id = ?1",
        params![
            task_id,
            format!("{}{}", HeldReason::GATE_PREFIX, gate.question)
        ],
    )?;
    match (gate.default, gate.timeout_s) {
        (None, None) => {}
        (Some(default), Some(timeout_s)) => {
            conn.execute(
                "INSERT INTO task_gates (task_id, default_ans, timeout_s) VALUES (?1, ?2, ?3)",
                params![task_id, default.as_str(), timeout_s],
            )?;
        }
        _ => bail!(
            "the gate '{}' has only 1 of a default answer and a time",
            gate.question
        ),
    }
    Ok(())
}

pub(super) fn wait_for(conn: &Connection, task_id: &str, blocker_id: &str) -> Result<()> {
    let blocker = super::get(conn, blocker_id)?;
    let has_default: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM task_gates WHERE task_id = ?1)",
        [blocker_id],
        |r| r.get(0),
    )?;
    if has_default && blocker.status()? != TaskStatus::Done {
        bail!(
            "the gate of {} has a default answer, so no task can wait for it",
            blocker.short()
        );
    }
    conn.execute(
        "INSERT INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
        params![task_id, blocker_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::Run;
    use crate::taskledger::tasks::tests::store_with_run;
    use crate::taskledger::tasks::{add, blockers, NewTask, Task};
    use crate::taskledger::Store;

    fn demo_gate() -> GateSpec {
        GateSpec {
            default: Some(GateAnswer::Yes),
            timeout_s: Some(30),
            ..GateSpec::from("Create a video?")
        }
    }

    fn add_gated(store: &mut Store, run: &Run, gate: GateSpec) -> Result<Task> {
        let mut new = NewTask::work("a", "tickets/a.md", "dev");
        new.gate = Some(gate);
        store.immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
    }

    fn add_waiting(store: &mut Store, run: &Run) -> Result<Task> {
        let mut new = NewTask::work("b", "tickets/b.md", "dev");
        new.blocked_by = vec!["T-1".into()];
        store.immediate(|tx| add(tx, run, &new, Actor::Orchestrator))
    }

    fn gate_rows(store: &Store) -> Vec<(String, u32, Option<String>)> {
        let mut rows = store
            .conn()
            .prepare("SELECT default_ans, timeout_s, ready_at FROM task_gates")
            .unwrap();
        rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn a_gate_with_a_default_holds_the_task_and_adds_its_row() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let task = add_gated(&mut store, &run, demo_gate()).unwrap();
        assert_eq!(task.held_reason.as_deref(), Some("gate: Create a video?"));
        assert_eq!(gate_rows(&store), [("yes".to_string(), 30, None)]);
    }

    #[test]
    fn a_gate_without_a_default_adds_no_row() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let task = add_gated(&mut store, &run, "Go?".into()).unwrap();
        assert_eq!(task.held_reason.as_deref(), Some("gate: Go?"));
        assert!(gate_rows(&store).is_empty());
        assert!(add_waiting(&mut store, &run).is_ok());
    }

    #[test]
    fn a_gate_with_only_1_of_default_and_time_queues_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        let half = GateSpec {
            timeout_s: None,
            ..demo_gate()
        };
        assert!(add_gated(&mut store, &run, half).is_err());
        let tasks: i64 = store
            .conn()
            .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tasks, 0);
    }

    #[test]
    fn a_task_waits_for_a_gate_with_a_default_only_when_it_is_done() {
        let dir = tempfile::tempdir().unwrap();
        let (mut store, run) = store_with_run(dir.path());
        add_gated(&mut store, &run, demo_gate()).unwrap();
        let refused = add_waiting(&mut store, &run).unwrap_err().to_string();
        assert!(refused.contains("the gate of T-1"), "{refused}");
        store
            .conn()
            .execute("UPDATE tasks SET status = 'done'", [])
            .unwrap();
        let waiting = add_waiting(&mut store, &run).unwrap();
        assert_eq!(blockers(store.conn(), &waiting.task_id).unwrap().len(), 1);
    }
}
