use std::path::{Path, PathBuf};

use anyhow::Result;
use rusqlite::{params, Connection, Row, Transaction};
use serde::Serialize;

use super::model::{TaskStatus, WorkerStatus};
use super::orchestrator::{self, Claimed, Seat};
use super::presence::Evidence;
use super::runs;
use super::store;
use super::tasks::{self, Requeue};
use super::workers::{self, Worker};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InterruptedTask {
    pub task_id: String,
    pub seq: i64,
    pub run_slug: String,
    pub previous_status: String,
    pub worker_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TakeoverPlan {
    pub run_slugs: Vec<String>,
    pub open_tasks: Vec<String>,
    pub requeued: Vec<InterruptedTask>,
    pub handoff_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunTransfer {
    pub run_slug: String,
    pub refusal: Option<String>,
}

pub fn interrupted_tasks(
    conn: &Connection,
    run_ids: &[String],
    worker_alive: &dyn Fn(&Worker) -> bool,
) -> Result<Vec<InterruptedTask>> {
    let mut interrupted = Vec::new();
    for run_id in run_ids {
        let active = active_tasks(conn, run_id)?;
        interrupted.extend(without_live_worker(conn, active, worker_alive)?);
    }
    Ok(interrupted)
}

pub fn requeue_interrupted(
    conn: &Connection,
    run_ids: &[String],
    worker_alive: &dyn Fn(&Worker) -> bool,
    reason: &str,
) -> Result<Vec<InterruptedTask>> {
    if run_ids.is_empty() {
        return Ok(Vec::new());
    }
    if !conn.is_autocommit() {
        return requeue_in(conn, run_ids, worker_alive, reason);
    }
    let tx = store::begin_write(conn)?;
    let requeued = requeue_in(&tx, run_ids, worker_alive, reason)?;
    tx.commit()?;
    Ok(requeued)
}

pub fn transfer_runs(
    tx: &Transaction<'_>,
    run_ids: &[String],
    seat: &Seat<'_>,
    evidence: &dyn Evidence,
) -> Result<Vec<RunTransfer>> {
    run_ids
        .iter()
        .map(|id| transfer_run(tx, id, seat, evidence))
        .collect()
}

pub fn build_briefing(
    conn: &Connection,
    state_root: &Path,
    previous_worker: &Worker,
    run_ids: &[String],
    requeued: &[InterruptedTask],
) -> Result<TakeoverPlan> {
    let mut run_slugs = Vec::new();
    let mut open_tasks = Vec::new();
    for run_id in run_ids {
        run_slugs.push(runs::get(conn, run_id)?.slug);
        open_tasks.extend(queued_task_shorts(conn, run_id)?);
    }
    Ok(TakeoverPlan {
        run_slugs,
        open_tasks,
        requeued: requeued.to_vec(),
        handoff_path: previous_handoff(conn, state_root, previous_worker)?,
    })
}

pub fn format_briefing(plan: &TakeoverPlan) -> String {
    let mut lines = vec![
        "== Takeover ==".into(),
        format!("Inherited active runs: {}", list_or_none(&plan.run_slugs)),
    ];
    if !plan.requeued.is_empty() {
        let requeued: Vec<_> = plan.requeued.iter().map(requeued_task_short).collect();
        lines.push(format!(
            "Requeued interrupted tasks: {}",
            requeued.join(", ")
        ));
    }
    lines.push(format!(
        "Open queued tasks: {}",
        list_or_none(&plan.open_tasks)
    ));
    let status_step = match &plan.handoff_path {
        Some(path) => {
            lines.push(format!("1. Read {}.", path.display()));
            2
        }
        None => 1,
    };
    lines.push(format!("{status_step}. Run horch ledger status."));
    lines.join("\n")
}

fn active_tasks(conn: &Connection, run_id: &str) -> Result<Vec<InterruptedTask>> {
    let mut stmt = conn.prepare(
        "SELECT t.task_id, t.seq, r.slug, t.status, t.current_worker_id
         FROM tasks t JOIN runs r ON r.run_id = t.run_id
         WHERE t.run_id = ?1 AND t.status IN (?2, ?3) ORDER BY t.seq",
    )?;
    let tasks = stmt
        .query_map(
            params![
                run_id,
                TaskStatus::Running.as_str(),
                TaskStatus::Landing.as_str()
            ],
            interrupted_row,
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(tasks)
}

fn interrupted_row(row: &Row<'_>) -> rusqlite::Result<InterruptedTask> {
    Ok(InterruptedTask {
        task_id: row.get(0)?,
        seq: row.get(1)?,
        run_slug: row.get(2)?,
        previous_status: row.get(3)?,
        worker_id: row.get(4)?,
    })
}

fn without_live_worker(
    conn: &Connection,
    active: Vec<InterruptedTask>,
    worker_alive: &dyn Fn(&Worker) -> bool,
) -> Result<Vec<InterruptedTask>> {
    let mut interrupted = Vec::new();
    for task in active {
        let worker = task
            .worker_id
            .as_deref()
            .map(|id| workers::find(conn, id))
            .transpose()?
            .flatten();
        if !worker.as_ref().is_some_and(worker_alive) {
            interrupted.push(task);
        }
    }
    Ok(interrupted)
}

fn requeue_in(
    conn: &Connection,
    run_ids: &[String],
    worker_alive: &dyn Fn(&Worker) -> bool,
    reason: &str,
) -> Result<Vec<InterruptedTask>> {
    let interrupted = interrupted_tasks(conn, run_ids, worker_alive)?;
    let mut requeued = Vec::new();
    for task in interrupted {
        if requeue_task(conn, &task, reason)? == Requeue::Queued {
            requeued.push(task);
        }
    }
    Ok(requeued)
}

fn requeue_task(conn: &Connection, task: &InterruptedTask, reason: &str) -> Result<Requeue> {
    if let Some(worker_id) = &task.worker_id {
        workers::end(
            conn,
            worker_id,
            WorkerStatus::Incomplete,
            "interrupted",
            None,
        )?;
    }
    tasks::requeue(conn, &task.task_id, reason)
}

fn transfer_run(
    tx: &Transaction<'_>,
    run_id: &str,
    seat: &Seat<'_>,
    evidence: &dyn Evidence,
) -> Result<RunTransfer> {
    let run_slug = runs::get(tx, run_id)?.slug;
    tx.execute_batch("SAVEPOINT takeover_claim")?;
    let claim = orchestrator::claim_on(tx, run_id, seat, evidence);
    let refusal = claim_refusal(claim, &run_slug);
    if refusal.is_some() {
        tx.execute_batch("ROLLBACK TO takeover_claim")?;
    }
    tx.execute_batch("RELEASE takeover_claim")?;
    Ok(RunTransfer { run_slug, refusal })
}

fn claim_refusal(claim: Result<orchestrator::Claim>, run_slug: &str) -> Option<String> {
    match claim {
        Ok(claim) => match claim.claimed {
            Claimed::Changed(_) => None,
            Claimed::Skipped { text, .. } | Claimed::Unjudged(text) => Some(text),
            Claimed::Unchanged => Some(format!("The claim for run {run_slug} made no change.")),
        },
        Err(error) => Some(format!("{error:#}")),
    }
}

fn queued_task_shorts(conn: &Connection, run_id: &str) -> Result<Vec<String>> {
    let tasks = tasks::of_run(conn, run_id)?;
    Ok(tasks
        .into_iter()
        .filter(|task| task.status == TaskStatus::Queued.as_str())
        .map(|task| format!("{}: {}", task.short(), task.title))
        .collect())
}

fn previous_handoff(
    conn: &Connection,
    state_root: &Path,
    worker: &Worker,
) -> Result<Option<PathBuf>> {
    let (Some(workspace), Some(root)) = (&worker.workspace_id, &worker.project_root) else {
        return Ok(None);
    };
    let path = orchestrator::handoff_file(conn, state_root, workspace, Path::new(root), worker)?;
    Ok(path.is_file().then_some(path))
}

fn requeued_task_short(task: &InterruptedTask) -> String {
    format!("{}/T-{}", task.run_slug, task.seq)
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        return "none".into();
    }
    items.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Backend;
    use crate::taskledger::model::{Actor, TaskStatus, WorkerKind, WorkerStatus};
    use crate::taskledger::orchestrator::By;
    use crate::taskledger::presence::tests::Facts;
    use crate::taskledger::runs::{self, NewRun, Run};
    use crate::taskledger::tasks::{self, NewTask, Task};
    use crate::taskledger::workers::{self, NewWorker};
    use crate::taskledger::Store;
    use rusqlite::params;

    #[test]
    fn interrupted_tasks_includes_dead_worker_running_and_landing_skips_alive() {
        let (_dir, store, run, _tasks) = task_fixture();
        let found = interrupted_tasks(store.conn(), &[run.run_id], &worker_alive).unwrap();
        assert_eq!(task_sequences(&found), vec![1, 2]);
        assert_eq!(found[0].previous_status, TaskStatus::Running.as_str());
        assert_eq!(found[1].previous_status, TaskStatus::Landing.as_str());
    }

    #[test]
    fn requeue_interrupted_moves_tasks_to_queued_and_ends_dead_workers() {
        let (_dir, store, run, tasks) = task_fixture();
        let conn = store.conn();
        let moved = requeue_interrupted(conn, &[run.run_id], &worker_alive, "takeover").unwrap();
        assert_eq!(task_sequences(&moved), vec![1, 2]);
        assert_queued_and_ended(conn, &tasks[0]);
        assert_queued_and_ended(conn, &tasks[1]);
        let live = tasks::get(conn, &tasks[2].task_id).unwrap();
        assert_eq!(live.status, TaskStatus::Running.as_str());
        assert_eq!(live.current_worker_id, tasks[2].current_worker_id);
    }

    #[test]
    fn transfer_runs_succeeds_when_previous_orchestrator_is_gone() {
        let (dir, mut store) = ledger();
        let run = owned_run(&mut store, dir.path(), "first");
        let results = transfer(
            &mut store,
            dir.path(),
            std::slice::from_ref(&run.run_id),
            &Facts::new(),
        );
        assert_eq!(
            results,
            vec![RunTransfer {
                run_slug: run.slug,
                refusal: None
            }]
        );
        assert_workspace(&store, &run.run_id, "ws-new");
    }

    #[test]
    fn transfer_runs_refuses_when_previous_orchestrator_is_live() {
        let (dir, mut store) = ledger();
        let run = owned_run(&mut store, dir.path(), "first");
        let facts = Facts::new().holding("ws-old", 4242);
        let results = transfer(
            &mut store,
            dir.path(),
            std::slice::from_ref(&run.run_id),
            &facts,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].run_slug, run.slug);
        let reason = results[0].refusal.as_deref().unwrap();
        assert!(reason.contains("ws-old"), "{reason}");
        assert!(reason.contains("PID 4242"), "{reason}");
        assert_workspace(&store, &run.run_id, "ws-old");
    }

    #[test]
    fn transfer_runs_reports_both_outcomes_when_second_run_is_refused() {
        let (dir, mut store) = ledger();
        let first = owned_run(&mut store, dir.path(), "first");
        let second = owned_run(&mut store, dir.path(), "second");
        let ids = [first.run_id.clone(), second.run_id.clone()];
        let results = transfer(&mut store, dir.path(), &ids, &Facts::new());
        assert_eq!(results.len(), 2);
        assert_eq!(
            results[0],
            RunTransfer {
                run_slug: first.slug,
                refusal: None
            }
        );
        assert_eq!(results[1].run_slug, second.slug);
        assert!(results[1]
            .refusal
            .as_deref()
            .unwrap()
            .contains("run first is active there"));
        assert_workspace(&store, &first.run_id, "ws-new");
        assert_workspace(&store, &second.run_id, "ws-old");
    }

    #[test]
    fn format_briefing_names_runs_requeued_tasks_and_existing_handoff() {
        let dir = tempfile::tempdir().unwrap();
        let handoff = dir.path().join("orchestrator-whats-next.md");
        std::fs::write(&handoff, "Continue the run.").unwrap();
        let mut plan = briefing_plan(handoff.clone());
        let text = format_briefing(&plan);
        assert!(text.starts_with("== Takeover =="), "{text}");
        assert_briefing_lines(&text, &handoff);
        plan.handoff_path = None;
        let without_handoff = format_briefing(&plan);
        assert!(!without_handoff.contains("Read "), "{without_handoff}");
        assert!(without_handoff.contains("1. Run horch ledger status"));
    }

    fn ledger() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        (dir, store)
    }

    fn make_run(conn: &Connection, root: &Path, slug: &str) -> Run {
        runs::create(
            conn,
            root,
            &NewRun {
                slug: slug.into(),
                workspace_id: Some("ws-old".into()),
                ..Default::default()
            },
        )
        .unwrap()
    }

    fn task_fixture() -> (tempfile::TempDir, Store, Run, [Task; 4]) {
        let (dir, mut store) = ledger();
        let (run, tasks) = store
            .immediate(|tx| {
                let run = make_run(tx, dir.path(), "work");
                let tasks = [
                    assigned_task(tx, &run, TaskStatus::Running, "dead-running"),
                    assigned_task(tx, &run, TaskStatus::Landing, "dead-landing"),
                    assigned_task(tx, &run, TaskStatus::Running, "alive"),
                    add_task(tx, &run, "Queued"),
                ];
                Ok((run, tasks))
            })
            .unwrap();
        (dir, store, run, tasks)
    }

    fn add_task(conn: &Connection, run: &Run, title: &str) -> Task {
        let new = NewTask::work(title, &format!("{title}.md"), "developer");
        tasks::add(conn, run, &new, Actor::Orchestrator).unwrap()
    }

    fn assigned_task(conn: &Connection, run: &Run, status: TaskStatus, role: &str) -> Task {
        let task = add_task(conn, run, role);
        let worker = workers::insert(
            conn,
            &NewWorker {
                run_id: run.run_id.clone(),
                role: Some(role.into()),
                persona: "developer".into(),
                ..Default::default()
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE workers SET task_id = ?1, status = ?2, attempt = 1 WHERE worker_id = ?3",
            params![task.task_id, WorkerStatus::Working.as_str(), worker],
        )
        .unwrap();
        conn.execute(
            "UPDATE tasks SET status = ?1, current_worker_id = ?2 WHERE task_id = ?3",
            params![status.as_str(), worker, task.task_id],
        )
        .unwrap();
        tasks::get(conn, &task.task_id).unwrap()
    }

    fn worker_alive(worker: &Worker) -> bool {
        worker.role.as_deref() == Some("alive")
    }

    fn task_sequences(tasks: &[InterruptedTask]) -> Vec<i64> {
        tasks.iter().map(|task| task.seq).collect()
    }

    fn assert_queued_and_ended(conn: &Connection, before: &Task) {
        let after = tasks::get(conn, &before.task_id).unwrap();
        assert_eq!(after.status, TaskStatus::Queued.as_str());
        assert_eq!(after.current_worker_id, None);
        let worker = workers::get(conn, before.current_worker_id.as_deref().unwrap()).unwrap();
        assert_eq!(worker.status, WorkerStatus::Incomplete.as_str());
        assert_eq!(worker.end_reason.as_deref(), Some("interrupted"));
        assert!(worker.ended_at.is_some());
    }

    fn owned_run(store: &mut Store, root: &Path, slug: &str) -> Run {
        store.immediate(|tx| {
            let run = make_run(tx, root, slug);
            let worker = workers::insert(tx, &NewWorker {
                run_id: run.run_id.clone(),
                workspace_id: run.workspace_id.clone(),
                kind: Some(WorkerKind::Orchestrator),
                role: Some("orchestrator".into()),
                persona: "orchestrator".into(),
                ..Default::default()
            })?;
            tx.execute(
                "UPDATE workers SET status = ?1, agent_pid = 4242, agent_started = 1 WHERE worker_id = ?2",
                params![WorkerStatus::Working.as_str(), worker],
            )?;
            runs::set_orchestrator(tx, &run.run_id, &worker)?;
            runs::get(tx, &run.run_id)
        }).unwrap()
    }

    fn transfer(
        store: &mut Store,
        root: &Path,
        ids: &[String],
        evidence: &Facts,
    ) -> Vec<RunTransfer> {
        let seat = Seat {
            workspace: "ws-new",
            pane: Some("pane-new"),
            backend: Backend::Herdr,
            state_root: root,
            by: By::Launch,
        };
        store
            .immediate(|tx| transfer_runs(tx, ids, &seat, evidence))
            .unwrap()
    }

    fn assert_workspace(store: &Store, id: &str, workspace: &str) {
        let run = runs::get(store.conn(), id).unwrap();
        assert_eq!(run.workspace_id.as_deref(), Some(workspace));
    }

    fn briefing_plan(handoff: PathBuf) -> TakeoverPlan {
        TakeoverPlan {
            run_slugs: vec!["run-one".into(), "run-two".into()],
            open_tasks: vec![
                "T-3: First open task".into(),
                "T-4: Second open task".into(),
            ],
            requeued: vec![InterruptedTask {
                task_id: "task-2".into(),
                seq: 2,
                run_slug: "run-one".into(),
                previous_status: TaskStatus::Landing.as_str().into(),
                worker_id: None,
            }],
            handoff_path: Some(handoff),
        }
    }

    fn assert_briefing_lines(text: &str, handoff: &Path) {
        for expected in [
            "run-one",
            "run-two",
            "T-2",
            "T-3: First open task",
            "T-4: Second open task",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert!(
            text.contains(&format!("1. Read {}", handoff.display())),
            "{text}"
        );
        assert!(text.contains("2. Run horch ledger status"), "{text}");
    }
}
