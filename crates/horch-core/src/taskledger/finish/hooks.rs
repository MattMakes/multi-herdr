use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use rusqlite::Connection;

use super::group::Part;
use super::{held_task, land, live_worktree, shared_start, steps_of, Attempt, Outcome, Ran, Tools};
use crate::hooks::spec::{self, TaskFile, TaskLevels};
use crate::hooks::{self, task_levels, Block, HookInput, Host, Verdict};
use crate::roster::hooks::HookEvent;
use crate::roster::Roster;
use crate::taskledger::model::{StepName, StepStatus, WorkerStatus};
use crate::taskledger::runs::{self, Run};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, Task};
use crate::taskledger::workers::{self, Worker};
use crate::telemetry::hook_runs::{read_all, HookOutcome};
use crate::workflows::catalog::WorkflowCatalog;
use crate::workflows::named::NamedWorkflows;
use crate::workspace::paneshell::shell_word;

const BLOCKS_BEFORE_THE_NOTE: usize = 3;

#[derive(Debug, Clone)]
pub struct LedgerHooks {
    pub host: Host,
    pub roster: Roster,
}

pub fn after_claim(
    store: &Store,
    tools: &Tools,
    workflows: &WorkflowCatalog,
    worker_id: &str,
) -> Result<Vec<String>> {
    let Some(ledger_hooks) = &tools.hooks else {
        return Ok(Vec::new());
    };
    let (worker, task) = held_task(store.conn(), worker_id)?;
    let event = HookEvent::PostClaim;
    let host = &ledger_hooks.host;
    let mut site = Site::of(store.conn(), tools, &worker, &task)?;
    let mut said = Vec::new();
    if let Some(phase) = &task.phase {
        let named = NamedWorkflows::in_data_root(&host.data_root);
        match task_levels::of_phase(workflows, &named, phase) {
            Ok(levels) => site.file.levels = levels,
            Err(e) => said.push(hooks::fault(host, event, None, "workflow", &e)),
        }
    }
    if let Some(record_id) = &worker.legacy_record_id {
        if let Err(e) = site.file.write(&host.data_root, record_id) {
            said.push(hooks::fault(host, event, None, "task", &e));
        }
    }
    let roster = &ledger_hooks.roster;
    said.extend(task_levels::report_uninstalled(
        host,
        roster,
        &worker,
        site.file.clone(),
    ));
    let verdict = site.run(ledger_hooks, event, &HookInput::default());
    said.extend(verdict.messages);
    Ok(said)
}

pub fn before_done(store: &Store, tools: &Tools, worker_id: &str) -> Result<Vec<String>> {
    let worker = workers::get(store.conn(), worker_id)?;
    let Some(task_id) = &worker.task_id else {
        return Ok(Vec::new());
    };
    if worker.status()? == WorkerStatus::Done {
        return Ok(Vec::new());
    }
    let task = tasks::get(store.conn(), task_id)?;
    land::refuse_commits_after_finish(store, &tools.git, &worker, &task)?;
    let Some(ledger_hooks) = &tools.hooks else {
        return Ok(Vec::new());
    };
    let site = Site::of(store.conn(), tools, &worker, &task)?;
    let verdict = site.run(ledger_hooks, HookEvent::PreDone, &HookInput::default());
    if let Some(block) = &verdict.block {
        let lines = [
            verdict.messages,
            vec![stopped(&task, &site.file.run, block)],
        ]
        .concat();
        bail!(lines.join("\n"));
    }
    Ok(verdict.messages)
}

impl Attempt<'_> {
    pub(super) fn run_pre_finish(&self, store: &Store) -> Result<Ran> {
        let mut ran = Ran::default();
        let Some(ledger_hooks) = &self.tools.hooks else {
            return Ok(ran);
        };
        ran.hooks
            .extend(spec::take_runner_failure(&ledger_hooks.host, &self.w));
        if self.has_landed(store)? {
            return Ok(ran);
        }
        let member_files = match self.part(store, StepName::Check)? {
            Part::Member(work) => Some(work.files),
            Part::Alone | Part::Close(_) => None,
        };
        let input = HookInput {
            member_files,
            ..HookInput::default()
        };
        let verdict = self.run_hooks(store, HookEvent::PreFinish, &input)?;
        ran.hooks.extend(verdict.messages);
        if let Some(block) = verdict.block {
            ran.stopped_at = Some(format!("hook {}", block.hook));
            let run = runs::get(store.conn(), &self.task.run_id)?.slug;
            ran.message = stopped(&self.task, &run, &block);
            ran.orchestrator_note =
                self.note_after_many_blocks(store, ledger_hooks, &run, &block)?;
        }
        Ok(ran)
    }

    pub(super) fn run_post_check(
        &self,
        store: &Store,
        name: StepName,
        outcome: &Outcome,
    ) -> Result<Vec<String>> {
        let is_check = matches!(name, StepName::Check | StepName::Recheck);
        if !is_check || outcome.status != StepStatus::Passed {
            return Ok(Vec::new());
        }
        let input = HookInput {
            check_log: outcome.evidence.clone(),
            ..HookInput::default()
        };
        self.run_hooks(store, HookEvent::PostCheck, &input)
            .map(|verdict| verdict.messages)
    }

    pub(super) fn run_post_finish(&self, store: &Store) -> Result<Vec<String>> {
        self.run_hooks(store, HookEvent::PostFinish, &HookInput::default())
            .map(|verdict| verdict.messages)
    }

    fn run_hooks(&self, store: &Store, event: HookEvent, input: &HookInput) -> Result<Verdict> {
        let Some(ledger_hooks) = &self.tools.hooks else {
            return Ok(Verdict::default());
        };
        let site = Site::of(store.conn(), self.tools, &self.w, &self.task)?;
        Ok(site.run(ledger_hooks, event, input))
    }

    fn has_landed(&self, store: &Store) -> Result<bool> {
        let steps = steps_of(store.conn(), &self.task.task_id, &self.w.worker_id)?;
        Ok(steps.iter().any(|step| {
            step.name == StepName::Land.as_str() && step.status == StepStatus::Passed.as_str()
        }))
    }

    fn note_after_many_blocks(
        &self,
        store: &Store,
        ledger_hooks: &LedgerHooks,
        run: &str,
        block: &Block,
    ) -> Result<Option<String>> {
        let attempts = workers::attempts_at(store.conn(), &self.task.task_id)?;
        let is_attempt = |worker_id: &Option<String>| {
            attempts
                .iter()
                .any(|attempt| Some(&attempt.worker_id) == worker_id.as_ref())
        };
        let blocks = read_all(&ledger_hooks.host.state_root)?
            .iter()
            .filter(|run| run.outcome == HookOutcome::Block && run.hook == block.hook)
            .filter(|run| is_attempt(&run.worker_id))
            .count();
        Ok((blocks == BLOCKS_BEFORE_THE_NOTE).then(|| {
            format!(
                "NOTE: hook {} blocked {} {blocks} times. If the hook is wrong, run {}. {}",
                block.hook,
                self.task.short(),
                off_command(&self.task.short(), run, &block.hook),
                block.reason
            )
        }))
    }
}

struct Site<'a> {
    worker: &'a Worker,
    project_root: PathBuf,
    file: TaskFile,
}

impl<'a> Site<'a> {
    fn of(conn: &Connection, tools: &Tools, worker: &'a Worker, task: &Task) -> Result<Site<'a>> {
        let run = runs::get(conn, &task.run_id)?;
        Ok(Site {
            worker,
            file: task_file(conn, &tools.evidence_root, &run, task, worker)?,
            project_root: PathBuf::from(run.project_root),
        })
    }

    fn run(&self, ledger_hooks: &LedgerHooks, event: HookEvent, input: &HookInput) -> Verdict {
        let host = Host {
            workdir: self.project_root.clone(),
            ..ledger_hooks.host.clone()
        };
        let task = self.file.clone();
        hooks::run_ledger_event(&host, &ledger_hooks.roster, event, self.worker, task, input)
    }
}

fn task_file(
    conn: &Connection,
    evidence_root: &Path,
    run: &Run,
    task: &Task,
    worker: &Worker,
) -> Result<TaskFile> {
    let worktree = live_worktree(conn, task)?;
    let base_commit = match &worktree {
        Some(row) => row.landed_commit.clone().or(row.base_commit.clone()),
        None => shared_start(evidence_root, &task.task_id),
    };
    Ok(TaskFile {
        version: spec::VERSION,
        task: task.short(),
        task_id: task.task_id.clone(),
        worker_id: worker.worker_id.clone(),
        run: run.slug.clone(),
        worktree: worktree.map(|row| PathBuf::from(row.path)),
        run_branch: run.run_branch.clone(),
        base_commit: base_commit.filter(|commit| !commit.is_empty()),
        levels: TaskLevels::default(),
    })
}

fn stopped(task: &Task, run: &str, block: &Block) -> String {
    format!(
        "{} stopped by {}\nOnly the orchestrator can turn this hook off: {}",
        task.short(),
        block.reason,
        off_command(&task.short(), run, &block.hook)
    )
}

fn off_command(task: &str, run: &str, hook: &str) -> String {
    let run = shell_word(run);
    format!("horch hook off {hook} --task {task} --run {run}")
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_off_command_quotes_the_run() {
        assert_eq!(
            off_command("T-1", "a $(b) `c` d'e\nf", "format"),
            "horch hook off format --task T-1 --run 'a $(b) `c` d'\\''e\nf'"
        );
    }
}
