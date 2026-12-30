use std::path::Path;

use anyhow::{bail, Result};
use rusqlite::Connection;

use super::shared_start_path;
use crate::taskledger::git::Git;
use crate::taskledger::runs::{self, Run};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, ClaimOutcome, Claimed, Task};
use crate::taskledger::workers;
use crate::taskledger::worktree_ops::intent;
use crate::workspace::paneshell::shell_word;

pub fn claim_task(
    store: &mut Store,
    git: &Git,
    evidence_root: &Path,
    worker_id: &str,
) -> Result<ClaimOutcome> {
    let checked_out = checked_out_branch(store.conn(), git, worker_id)?;
    let mut outcome = store.immediate(|tx| {
        let outcome = tasks::claim(tx, worker_id)?;
        if let ClaimOutcome::Claimed(c) = &outcome {
            let run = runs::get(tx, &c.task.run_id)?;
            require_run_branch(&run, &c.task, checked_out.as_deref())?;
        }
        Ok(outcome)
    })?;
    if let ClaimOutcome::Claimed(c) = &mut outcome {
        settle_worktree(store, git, c)?;
        let run = runs::get(store.conn(), &c.task.run_id)?;
        record_shared_start(git, evidence_root, &run, &c.task)?;
    }
    Ok(outcome)
}

fn settle_worktree(store: &mut Store, git: &Git, claimed: &mut Claimed) -> Result<()> {
    let recorded = super::worktree_of(store.conn(), &claimed.task.task_id)?;
    let Some(pending) = recorded.filter(intent::is_pending) else {
        return Ok(());
    };
    let settled = intent::settle(store, git, pending)?;
    claimed.worktree = settled.as_ref().map(|row| row.path.clone());
    claimed.worktree_branch = settled.map(|row| row.branch);
    Ok(())
}

fn checked_out_branch(conn: &Connection, git: &Git, worker_id: &str) -> Result<Option<String>> {
    let Some(run_id) = workers::get(conn, worker_id)?.run_id else {
        return Ok(None);
    };
    let run = runs::get(conn, &run_id)?;
    Ok(git.current_branch(Path::new(&run.project_root)))
}

fn shared_run_branch<'r>(run: &'r Run, task: &Task) -> Option<&'r str> {
    let is_shared = !task.uses_worktree() && !task.is_review();
    run.run_branch.as_deref().filter(|_| is_shared)
}

fn require_run_branch(run: &Run, task: &Task, checked_out: Option<&str>) -> Result<()> {
    let Some(run_branch) = shared_run_branch(run, task) else {
        return Ok(());
    };
    if checked_out != Some(run_branch) {
        bail!(
            "{} works in the shared checkout, and {root} is on {}, not {run_branch}. \
             Ask the orchestrator to run this in {root}: git switch {}",
            task.short(),
            checked_out.unwrap_or("a detached HEAD"),
            shell_word(run_branch),
            root = run.project_root,
        );
    }
    Ok(())
}

fn record_shared_start(git: &Git, evidence_root: &Path, run: &Run, task: &Task) -> Result<()> {
    let path = shared_start_path(evidence_root, &task.task_id);
    if shared_run_branch(run, task).is_none() || path.exists() {
        return Ok(());
    }
    let head = git.rev(Path::new(&run.project_root), "HEAD")?;
    std::fs::create_dir_all(path.parent().expect("a task folder"))?;
    std::fs::write(&path, format!("{head}\n"))?;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::taskledger::finish::shared_start;
    use crate::taskledger::model::{Actor, TaskStatus, WorktreeMode};
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;
    use crate::test_support::{another_writer, git_wrapper, while_git_waits};

    const HEAD_READ: &str = "*' rev-parse '*";

    struct World {
        _tmp: tempfile::TempDir,
        top: PathBuf,
        root: PathBuf,
        store: Store,
        worker: String,
        task_id: String,
    }

    fn world(checked_out: &str) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        repository(&root, checked_out);
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let run = NewRun {
            slug: "r1".into(),
            run_branch: Some("fleet/r1".into()),
            ..Default::default()
        };
        let mut task = NewTask::work("feature", "t.md", "opus");
        task.worktree_mode = WorktreeMode::Shared;
        let queued = store.immediate(|tx| {
            let run = runs::create(tx, &root, &run)?;
            let task = tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            let worker = NewWorker {
                run_id: run.run_id.clone(),
                persona: "opus".into(),
                ..Default::default()
            };
            Ok((workers::insert(tx, &worker)?, task.task_id))
        });
        let (worker, task_id) = queued.unwrap();
        World {
            _tmp: tmp,
            top,
            root,
            store,
            worker,
            task_id,
        }
    }

    fn repository(root: &Path, checked_out: &str) {
        std::fs::create_dir(root).unwrap();
        let git = Git::new("git");
        git.run(root, &["init", "-q", "-b", "main"]).unwrap();
        git.run(root, &["config", "user.name", "t"]).unwrap();
        git.run(root, &["config", "user.email", "t@example.com"])
            .unwrap();
        git.run(root, &["commit", "-q", "--allow-empty", "-m", "base"])
            .unwrap();
        git.run(root, &["branch", "fleet/r1"]).unwrap();
        git.run(root, &["switch", "-q", checked_out]).unwrap();
    }

    impl World {
        fn claim(&mut self, git: &Git) -> Result<ClaimOutcome> {
            let evidence = self.top.join("evidence");
            claim_task(&mut self.store, git, &evidence, &self.worker)
        }

        fn status(&self) -> String {
            tasks::get(self.store.conn(), &self.task_id).unwrap().status
        }

        fn start(&self) -> Option<String> {
            shared_start(&self.top.join("evidence"), &self.task_id)
        }
    }

    #[test]
    fn a_slow_git_command_of_a_claim_does_not_block_another_writer() {
        for on in ["*' symbolic-ref '*", HEAD_READ] {
            let mut w = world("fleet/r1");
            let top = w.top.clone();
            let ledger = top.join("ledger.sqlite3");

            let command = |slow: &Git| w.claim(slow);
            let (written, claimed) = while_git_waits(&top, on, command, || another_writer(&ledger));

            assert!(written.is_ok(), "{on}: {:#}", written.unwrap_err());
            assert!(matches!(claimed.unwrap(), ClaimOutcome::Claimed(_)));
            let head = Git::new("git").rev(&w.root, "HEAD").unwrap();
            assert_eq!(w.start(), Some(head));
        }
    }

    #[test]
    fn a_claim_on_another_branch_is_refused_and_leaves_the_task_queued() {
        let mut w = world("main");

        let why = w.claim(&Git::new("git")).unwrap_err().to_string();

        assert!(why.contains("is on main, not fleet/r1"), "{why}");
        assert_eq!(w.status(), TaskStatus::Queued.as_str());
        assert_eq!(w.start(), None);
    }

    #[test]
    fn the_refusal_quotes_the_branch_in_its_command() {
        let w = world("main");
        let task = tasks::get(w.store.conn(), &w.task_id).unwrap();
        let mut run = runs::get(w.store.conn(), &task.run_id).unwrap();
        run.run_branch = Some("a$(b)`c`d'e\nf".into());

        let why = require_run_branch(&run, &task, None).unwrap_err();

        let command = "git switch 'a$(b)`c`d'\\''e\nf'";
        assert!(why.to_string().ends_with(command), "{why}");
    }

    #[test]
    fn a_2nd_claim_records_the_start_that_the_1st_one_could_not_read() {
        let mut w = world("fleet/r1");
        let fails = git_wrapper(&w.top, HEAD_READ, "exit 1");
        assert!(w.claim(&fails).is_err());

        w.claim(&Git::new("git")).unwrap();

        assert_eq!(w.status(), TaskStatus::Running.as_str());
        assert!(w.start().is_some());
    }
}
