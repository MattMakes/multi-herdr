#[path = "w3_finish_steps/code_sweep.rs"]
mod code_sweep;
#[path = "w3_finish_steps/complexity.rs"]
mod complexity;
#[path = "w3_finish_steps/done_after_land.rs"]
mod done_after_land;
#[path = "w3_finish_steps/land.rs"]
mod land;
#[path = "w3_finish_steps/pr.rs"]
mod pr;
#[path = "w3_finish_steps/worktrees.rs"]
mod worktrees;

use crate::warm;

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::finish::{
    self, prnote, CodexSandbox, FinishReport, Step, Tools, WorktreeRow,
};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{Actor, ReviewMode, StepName, WorkKind};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::worktree_ops;
use horch_core::taskledger::Store;

const RUN_BRANCH: &str = "fleet/r1";
const BRANCH: &str = "fleet/r1-T1-feat";
const NOTE: &str =
    "## What changes\n\nThe parser reads CSV.\n\n## Why\n\nUsers export CSV.\n\n## Gotchas\n\nnone\n";

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {}: {}",
        args.join(" "),
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn commit(dir: &Path, file: &str, body: &str) -> String {
    std::fs::write(dir.join(file), body).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "--quiet", "-m", file]);
    git(dir, &["rev-parse", "HEAD"])
}

struct World {
    tmp: tempfile::TempDir,
    root: PathBuf,
    store: Store,
    run: Run,
    tools: Tools,
    base: String,
}

impl World {
    fn new(steps: &[StepName], remote: bool) -> World {
        World::build(steps, remote, None)
    }

    fn titled(steps: &[StepName], title: Option<&str>) -> World {
        World::build(steps, true, title)
    }

    fn build(steps: &[StepName], remote: bool, title: Option<&str>) -> World {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path().canonicalize().unwrap();
        let root = top.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "--quiet", "-b", "main"]);
        for (k, v) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgsign", "false"),
        ] {
            git(&root, &["config", k, v]);
        }
        let base = commit(&root, "README.md", "base\n");
        git(&root, &["branch", RUN_BRANCH]);
        let remote = remote.then(|| {
            let bare = top.join("remote.git");
            git(
                &top,
                &["init", "--quiet", "--bare", &bare.to_string_lossy()],
            );
            git(&root, &["remote", "add", "origin", &bare.to_string_lossy()]);
            git(&root, &["push", "--quiet", "origin", RUN_BRANCH]);
            "origin".to_string()
        });
        let mut store = Store::open(&top.join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        title: title.map(Into::into),
                        base_branch: Some("main".into()),
                        run_branch: Some(RUN_BRANCH.into()),
                        remote,
                        finish_steps: steps.to_vec(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let tools = Tools {
            git: Git::new("git"),
            gh: top.join("gh"),
            node: "/bin/sh".into(),
            complexity_cli: None,
            gdcomplexity_cli: None,
            code_sweep_dir: None,
            evidence_root: top.join("evidence"),
            shell: "/bin/sh".into(),
            reviewers_down: Vec::new(),
            codex: CodexSandbox::default(),
            broker: None,
            hooks: None,
        };
        World {
            tmp,
            root,
            store,
            run,
            tools,
            base,
        }
    }

    fn top(&self) -> PathBuf {
        self.tmp.path().canonicalize().unwrap()
    }

    fn claimed(&mut self, persona: &str, f: impl FnOnce(&mut NewTask)) -> String {
        let mut t = NewTask::work("feature", "t.md", persona);
        f(&mut t);
        let run = self.run.clone();
        self.store
            .immediate(|tx| {
                tasks::add(tx, &run, &t, Actor::Orchestrator)?;
                self::worker(tx, &run, persona)
            })
            .unwrap()
    }

    fn task(&mut self, check: Option<&str>, file: &str) -> (String, PathBuf) {
        let w = self.claimed("opus", |t| {
            t.land_check = check.map(Into::into);
            t.check_none = check.is_none();
        });
        let wt =
            finish::worktree_new_in(&mut self.store, &self.tools.git, &w, "feat", None).unwrap();
        let path = PathBuf::from(&wt.path);
        commit(&path, file, "work\n");
        (w, path)
    }

    fn noted_task(&mut self, file: &str) -> (String, PathBuf) {
        let (w, path) = self.task(None, file);
        self.write_note(&w, NOTE).unwrap();
        (w, path)
    }

    fn write_note(&mut self, w: &str, text: &str) -> anyhow::Result<tasks::Task> {
        prnote::set_note(&self.store, &self.tools.evidence_root, w, text)
    }

    fn no_section(&mut self, w: &str, reason: &str) -> anyhow::Result<tasks::Task> {
        prnote::set_no_section(&self.store, &self.tools.evidence_root, w, reason)
    }

    fn finish(&mut self, w: &str) -> FinishReport {
        finish::finish(&mut self.store, &self.tools, w).unwrap()
    }

    fn worktree(&self) -> WorktreeRow {
        let task: String = self
            .store
            .conn()
            .query_row("SELECT task_id FROM tasks WHERE seq = 1", [], |r| r.get(0))
            .unwrap();
        finish::worktree_of(self.store.conn(), &task)
            .unwrap()
            .unwrap()
    }

    fn rev(&self, rev: &str) -> String {
        git(&self.root, &["rev-parse", rev])
    }

    fn log(&self, w: &str, file: &str) -> PathBuf {
        let task = &self.worktree().task_id.unwrap();
        self.tools.evidence_root.join(task).join(w).join(file)
    }
}

fn worker(tx: &rusqlite::Transaction<'_>, run: &Run, persona: &str) -> anyhow::Result<String> {
    let n: i64 = tx.query_row("SELECT count(*) FROM workers", [], |r| r.get(0))?;
    let id = workers::insert(
        tx,
        &NewWorker {
            run_id: run.run_id.clone(),
            persona: persona.into(),
            role: Some(format!("{persona}-{}", n + 1)),
            ..Default::default()
        },
    )?;
    workers::supervisor_started(tx, &id, 4242, Some(1))?;
    workers::agent_started(tx, &id, 4243, Some(2))?;
    tasks::claim(tx, &id)?;
    Ok(id)
}

fn step<'a>(r: &'a FinishReport, name: &str) -> &'a Step {
    r.steps.iter().find(|s| s.name == name).unwrap()
}

fn note(r: &FinishReport, name: &str) -> String {
    step(r, name).note.clone().unwrap_or_default()
}

fn verdict(r: &FinishReport, name: &str) -> String {
    step(r, name).verdict.clone().unwrap_or_default()
}

const FAKE_GH: &str = r#"#!/bin/sh
d="$(dirname "$0")/ghstate"
n=$(ls "$d/calls" | wc -l | tr -d ' ')
printf '%s\0' "$@" > "$d/calls/$n"
case "$1 $2" in
"pr create") cat "$9" > "$d/created"; printf 'Creating pull request\nhttps://github.com/o/r/pull/7\n';;
"pr view") cat "$d/view.json";;
"pr edit") cat "$5" > "$d/edited";;
esac
"#;

fn fake_gh(w: &World) -> PathBuf {
    let state = w.top().join("ghstate");
    std::fs::create_dir_all(state.join("calls")).unwrap();
    assert!(warm::write_warmed(&w.tools.gh, FAKE_GH, &["warm"])
        .status
        .success());
    std::fs::remove_dir_all(state.join("calls")).unwrap();
    std::fs::create_dir_all(state.join("calls")).unwrap();
    state
}

fn gh_calls(state: &Path) -> Vec<Vec<String>> {
    let mut names: Vec<u32> = std::fs::read_dir(state.join("calls"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().parse().unwrap())
        .collect();
    names.sort();
    names
        .iter()
        .map(|n| {
            std::fs::read_to_string(state.join("calls").join(n.to_string()))
                .unwrap()
                .split_terminator('\0')
                .map(String::from)
                .collect()
        })
        .collect()
}

const REVIEWER_NAMES: &[&str] = &[
    "bug-hunter",
    "vulnerability-scanner",
    "structure-inspector",
    "efficiency-auditor",
    "clarity-checker",
    "coverage-analyst",
    "contract-guardian",
    "waste-detector",
    "reliability-auditor",
    "dependency-examiner",
    "power-of-ten-reviewer",
    "interface-auditor",
];

fn sweep_world() -> World {
    let mut w = World::new(&[StepName::CodeSweep], false);
    let sweep = w.top().join("code-sweep");
    std::fs::create_dir_all(sweep.join("reviewers")).unwrap();
    for r in REVIEWER_NAMES {
        std::fs::write(sweep.join("reviewers").join(format!("{r}.md")), "x\n").unwrap();
    }
    w.tools.code_sweep_dir = Some(sweep);
    w
}

fn reviews(w: &World) -> Vec<(String, String)> {
    let mut stmt = w
        .store
        .conn()
        .prepare("SELECT seq, spec_ref FROM tasks WHERE kind = 'review' ORDER BY seq")
        .unwrap();
    stmt.query_map([], |r| {
        Ok((format!("T-{}", r.get::<_, i64>(0)?), r.get(1)?))
    })
    .unwrap()
    .map(|r| r.unwrap())
    .collect()
}

const NONE: &str = "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n";

#[test]
fn finish_refuses_a_review_task_and_a_task_without_its_worktree() {
    let mut w = sweep_world();
    let id = w.claimed("opus", |_| {});
    let e = finish::finish(&mut w.store, &w.tools, &id).unwrap_err();
    assert_eq!(
        e.to_string(),
        "T-1 has no worktree. Make it with horch ledger worktree new <name>, work and commit there, then run finish"
    );
    finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    commit(&PathBuf::from(w.worktree().path), "feature.txt", "x\n");
    w.finish(&id);
    let run = w.run.clone();
    let reviewer = w
        .store
        .immediate(|tx| worker(tx, &run, "codex-reviewer"))
        .unwrap();
    let e = finish::finish(&mut w.store, &w.tools, &reviewer).unwrap_err();
    assert_eq!(
        e.to_string(),
        "T-2 is a review task: it has no finish steps; run horch ledger done"
    );
}

#[test]
fn the_finish_note_for_codex_keeps_horch_the_whole_command() {
    let mut w = World::new(&[StepName::Check], false);
    let (id, _) = w.task(None, "feature.txt");
    let sql = "UPDATE workers SET harness = 'codex' WHERE worker_id = ?1";
    w.store.conn().execute(sql, [&id]).unwrap();
    let root = w.root.display().to_string();
    assert_eq!(
        w.finish(&id).message,
        format!(
            "T-1: every finish step passed. Set the working directory to {root} and run: horch ledger done \"<summary>\""
        )
    );
}

#[test]
fn a_passed_step_stands_until_the_tree_changes_and_after_the_land() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let count = w.top().join("count");
    let check = format!("echo x >> {}", count.display());
    let (id, path) = w.task(Some(&check), "feature.txt");
    let runs = || std::fs::read_to_string(&count).unwrap().lines().count();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    let root = w.root.display();
    assert_eq!(
        r.message,
        format!(
            "T-1: every finish step passed. Run `cd '{root}'` alone first. Then run: horch ledger done \"<summary>\""
        )
    );
    assert_eq!(r.stopped_at, None);
    assert_eq!(runs(), 1, "the land takes the result of the check");
    let r = w.finish(&id);
    assert!(r.complete);
    assert_eq!(runs(), 1, "nothing runs again on the same tree");
    git(&path, &["reset", "--quiet", "--hard", &w.base]);
    let r = w.finish(&id);
    assert!(r.complete);
    assert_eq!(runs(), 1);
    git(&path, &["reset", "--quiet", "--hard", RUN_BRANCH]);
    let new = commit(&path, "more.txt", "y\n");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(runs(), 2, "the check runs again on the new tree");
    assert_eq!(w.rev(RUN_BRANCH), new);
}

#[test]
fn a_changed_tree_runs_a_passed_step_again_before_the_land() {
    let mut w = World::new(&[StepName::Check], false);
    let count = w.top().join("count");
    let (id, path) = w.task(
        Some(&format!("echo x >> {}", count.display())),
        "feature.txt",
    );
    w.finish(&id);
    w.finish(&id);
    assert_eq!(std::fs::read_to_string(&count).unwrap(), "x\n");
    commit(&path, "more.txt", "y\n");
    let r = w.finish(&id);
    assert!(r.complete);
    assert_eq!(std::fs::read_to_string(&count).unwrap(), "x\nx\n");
    assert_eq!(step(&r, "check").rounds, 2);
}

#[test]
fn a_failed_step_stops_finish_and_names_the_step() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let (id, _) = w.task(Some("false"), "feature.txt");
    let r = w.finish(&id);
    assert!(!r.complete);
    assert_eq!(r.stopped_at.as_deref(), Some("check"));
    assert_eq!(
        r.message,
        format!(
            "T-1 check: `false` failed; read {}; fix it",
            w.log(&id, "1-check.log").display()
        )
    );
    assert_eq!(step(&r, "land").status, "pending");
    let task = tasks::get(w.store.conn(), &w.worktree().task_id.unwrap()).unwrap();
    assert_eq!(task.status, "landing");
}

#[test]
fn done_checks_the_summary_and_the_steps() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let (id, _) = w.task(Some("false"), "feature.txt");
    let e = finish::complete(&mut w.store, &id, " ", None).unwrap_err();
    assert_eq!(
        e.to_string(),
        "give a summary: horch ledger done \"<what you did, files, decisions, gotchas>\""
    );
    let not_finished = |open: &str| {
        format!(
            "T-1 is not finished: {open}. Run horch ledger finish until every step passes. \
             Only if the work truly cannot land: horch ledger done --unlanded \"<reason>\" \"<summary>\""
        )
    };
    let e = finish::complete(&mut w.store, &id, "s", None).unwrap_err();
    assert_eq!(e.to_string(), not_finished("no finish step ran yet"));
    w.finish(&id);
    let e = finish::complete(&mut w.store, &id, "s", None).unwrap_err();
    assert_eq!(
        e.to_string(),
        not_finished("check (failed), land (pending)")
    );
}

#[test]
fn done_after_every_step_passed_and_its_retry() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, _) = w.task(None, "feature.txt");
    w.finish(&id);
    let c = finish::complete(&mut w.store, &id, "all done", None).unwrap();
    assert_eq!(c.task, "T-1");
    assert!(!c.review && !c.unlanded && !c.already);
    assert_eq!(c.reviews_in_for, None);
    let task = tasks::get(w.store.conn(), &c.task_id).unwrap();
    assert_eq!(task.status, "done");
    assert_eq!(task.summary.as_deref(), Some("all done"));
    let wk = workers::get(w.store.conn(), &id).unwrap();
    assert_eq!(wk.status, "done");
    let again = finish::complete(&mut w.store, &id, "all done", None).unwrap();
    assert!(again.already);
    assert_eq!(again.task_id, c.task_id);
}

#[test]
fn done_unlanded_parks_the_task_and_its_worktree() {
    let mut w = World::new(&[StepName::Land], false);
    let (id, _) = w.task(Some("false"), "feature.txt");
    let c = finish::complete(&mut w.store, &id, "tried", Some("no way")).unwrap();
    assert!(c.unlanded);
    let task = tasks::get(w.store.conn(), &c.task_id).unwrap();
    assert_eq!(task.status, "queued");
    assert_eq!(task.held_reason.as_deref(), Some("unlanded"));
    assert_eq!(task.summary.as_deref(), Some("UNLANDED: no way | tried"));
    let wt: (String, Option<String>) = w
        .store
        .conn()
        .query_row(
            "SELECT status, reason FROM worktrees WHERE task_id = ?1",
            [&c.task_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(wt, ("unlanded".to_string(), Some("no way".to_string())));
}

#[test]
fn the_last_review_in_names_the_author_to_wake() {
    let mut w = sweep_world();
    let (id, _) = w.task(None, "feature.txt");
    w.finish(&id);
    let run = w.run.clone();
    let mut reviewers = Vec::new();
    for _ in 0..3 {
        reviewers.push(
            w.store
                .immediate(|tx| worker(tx, &run, "codex-reviewer"))
                .unwrap(),
        );
    }
    let files = reviews(&w);
    let e = finish::complete(&mut w.store, &reviewers[0], "0", None).unwrap_err();
    assert_eq!(
        e.to_string(),
        format!("write your findings file first: {}", files[0].1)
    );
    let mut woke = Vec::new();
    for (r, (_, file)) in reviewers.iter().zip(&files) {
        std::fs::write(file, NONE).unwrap();
        let c = finish::complete(&mut w.store, r, "0 findings", None).unwrap();
        assert!(c.review);
        woke.push(c.reviews_in_for);
    }
    assert_eq!(
        woke,
        vec![
            None,
            None,
            Some(("T-1".to_string(), Some("opus-1".to_string())))
        ]
    );
}

const ALL_STEPS: [StepName; 8] = [
    StepName::Check,
    StepName::CommentSweep,
    StepName::CodeSweep,
    StepName::ComplexitySweep,
    StepName::Recheck,
    StepName::Land,
    StepName::Pr,
    StepName::Cleanup,
];

fn report(t: &mut NewTask) {
    t.check_none = true;
    t.work_kind = Some(WorkKind::Report);
    t.review_mode = Some(ReviewMode::Full);
}

#[test]
fn fu_a15_a_report_with_check_none_and_no_worktree_finishes_without_touching_the_checkout() {
    let mut w = World::new(&ALL_STEPS, true);
    let state = fake_gh(&w);
    let id = w.claimed("opus", report);
    std::fs::write(w.root.join("stray.txt"), "not the task's\n").unwrap();
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    for s in &r.steps {
        assert_eq!(s.status, "not_applicable", "{s:?}");
        assert_eq!(
            s.note.as_deref(),
            Some("the task has no worktree and changed no file"),
            "{s:?}"
        );
    }
    assert_eq!(w.rev(RUN_BRANCH), w.base, "the run branch did not move");
    assert!(gh_calls(&state).is_empty(), "{:?}", gh_calls(&state));
}

fn report_without_a_worktree(check: &str) -> impl FnOnce(&mut NewTask) + '_ {
    move |t| {
        t.land_check = Some(check.into());
        t.work_kind = Some(WorkKind::Report);
        t.ticket_snapshot = Some(format!(
            "# 01: R\n\n<!-- horch-ticket: 1 -->\n**Kind:** report\n**Check:** `{check}`\n\
             **Worktree:** none\n"
        ));
    }
}

#[test]
fn a_report_with_worktree_none_runs_its_check_in_the_main_checkout() {
    let mut w = World::new(&ALL_STEPS, true);
    let state = fake_gh(&w);
    let id = w.claimed(
        "opus",
        report_without_a_worktree("test -f ai_docs/report.md"),
    );
    let red = w.finish(&id);
    assert_eq!(red.stopped_at.as_deref(), Some("check"), "{red:?}");

    std::fs::create_dir_all(w.root.join("ai_docs")).unwrap();
    std::fs::write(w.root.join("ai_docs/report.md"), "findings\n").unwrap();
    std::fs::write(w.root.join("README.md"), "work of the operator\n").unwrap();
    let green = w.finish(&id);

    assert!(green.complete, "{green:?}");
    assert_eq!(step(&green, "check").status, "passed");
    for s in green.steps.iter().filter(|s| s.name != "check") {
        assert_eq!(s.status, "not_applicable", "{s:?}");
    }
    assert_eq!(w.rev(RUN_BRANCH), w.base, "the run branch did not move");
    assert!(gh_calls(&state).is_empty(), "{:?}", gh_calls(&state));
}

#[test]
fn a_report_with_worktree_none_gets_no_worktree() {
    let mut w = World::new(&[StepName::Check], false);
    let id = w.claimed("opus", report_without_a_worktree("true"));
    for from in [None, Some("main")] {
        let git = &w.tools.git;
        let made = worktree_ops::create(&mut w.store, git, &id, "feat", from, false, None);
        let why = made.unwrap_err().to_string();
        assert!(why.contains("Worktree: none"), "{why}");
    }
    assert!(!w.root.join(".worktrees").exists());
}

#[test]
fn a_spawn_makes_no_worktree_for_a_report_with_worktree_none() {
    let mut w = World::new(&[StepName::Check], false);
    let mut t = NewTask::work("report", "t.md", "opus");
    report_without_a_worktree("true")(&mut t);
    let run = w.run.clone();
    let reserved = w.store.immediate(|tx| {
        tasks::add(tx, &run, &t, Actor::Orchestrator)?;
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let worker = workers::insert(tx, &new)?;
        tasks::reserve_for_worktree(tx, &worker)
    });
    assert!(reserved.unwrap().is_none());
}

#[test]
fn fu_a15_a_feature_with_check_none_still_needs_a_worktree() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let id = w.claimed("opus", |t| t.check_none = true);
    let e = finish::finish(&mut w.store, &w.tools, &id).unwrap_err();
    assert!(e.to_string().contains("has no worktree"), "{e:#}");
}

#[test]
fn fu_a15_a_report_with_a_committed_worktree_lands_as_usual() {
    let mut w = World::new(&[StepName::Check, StepName::Land], false);
    let id = w.claimed("opus", report);
    let wt = finish::worktree_new_in(&mut w.store, &w.tools.git, &id, "feat", None).unwrap();
    let head = commit(Path::new(&wt.path), "report.md", "findings\n");
    let r = w.finish(&id);
    assert!(r.complete, "{r:?}");
    assert_eq!(step(&r, "land").status, "passed", "{r:?}");
    assert_eq!(w.rev(RUN_BRANCH), head);
}

#[test]
fn fu_a11_set_check_after_a_passed_check_runs_the_new_check() {
    let mut w = World::new(&[StepName::Check, StepName::Recheck], false);
    let (id, _) = w.task(Some("true"), "feature.txt");
    assert!(w.finish(&id).complete);
    let t = tasks::resolve(w.store.conn(), &w.run.run_id, "T-1").unwrap();
    w.store
        .immediate(|tx| tasks::set_check(tx, &t, Some("false"), "the check was too weak"))
        .unwrap();
    let r = w.finish(&id);
    assert!(!r.complete, "{r:?}");
    assert_eq!(r.stopped_at.as_deref(), Some("check"), "{r:?}");
    assert!(note(&r, "check").contains("`false` failed"), "{r:?}");
}
