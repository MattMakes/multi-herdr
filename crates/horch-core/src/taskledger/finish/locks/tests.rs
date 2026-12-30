use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};

use super::*;
use crate::taskledger::finish::check::set_check_timeout;
use crate::taskledger::finish::group::Part;
use crate::taskledger::finish::land::tests::{git, land_note, World, RUN_BRANCH};
use crate::taskledger::finish::{self, prnote, FinishReport};
use crate::taskledger::model::StepName;
use crate::taskledger::runs;
use crate::taskledger::tasks::{self, NewTask};
use crate::taskledger::workers::{self, NewWorker};

thread_local! {
    pub(super) static LOCK_WAIT: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
    pub(super) static LOCK_NOTICE: std::cell::Cell<Option<Duration>> =
        const { std::cell::Cell::new(None) };
}

#[test]
fn trf_06_a_land_lock_wait_timeout_reopens_the_worktree() {
    let mut w = World::new("true");
    let tip = w.head();
    let moved = w.move_run_branch();
    let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
    LOCK_WAIT.with(|c| c.set(Some(Duration::from_millis(200))));
    let r = w.finish();
    LOCK_WAIT.with(|c| c.set(None));
    let (verdict, note) = land_note(&r);
    assert_eq!(verdict, "not landed");
    assert!(
        note.starts_with("the land lock stayed held for the whole 0 s wait; run finish again"),
        "{note}"
    );
    let row = w.row();
    assert_eq!(row.status, "open", "no landing row is left");
    assert_eq!(row.reason.as_deref(), Some(note.as_str()));
    assert_eq!(w.head(), tip, "the rebase is undone");
    assert_eq!(git(&w.root, &["rev-parse", RUN_BRANCH]), moved);
    drop(held);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(w.row().status, "landed");
}

const WAITED: &str = "waiting for the land lock; T-9 of other (PID 1) holds it";

fn land_log(w: &World) -> PathBuf {
    w.tools
        .evidence_root
        .join(w.task_id())
        .join(&w.worker)
        .join("1-land.log")
}

fn waits_in(text: &str) -> usize {
    text.lines().filter(|l| *l == WAITED).count()
}

fn release_after_waits(
    held: crate::fsx::DirLockGuard,
    log: PathBuf,
    waits: usize,
    finish_ended: Receiver<()>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while waits_in(&std::fs::read_to_string(&log).unwrap_or_default()) < waits
            && finish_ended.recv_timeout(Duration::from_millis(10))
                == Err(RecvTimeoutError::Timeout)
        {}
        drop(held);
    })
}

fn land_after_a_held_lock(w: &mut World) -> FinishReport {
    let held = repo_land_lock(&w.tools.evidence_root, &w.root, "T-9 of other (PID 1)").unwrap();
    let (finish_runs, finish_ended) = channel();
    let release = release_after_waits(held, land_log(w), 2, finish_ended);
    LOCK_WAIT.with(|c| c.set(Some(Duration::from_secs(30))));
    LOCK_NOTICE.with(|c| c.set(Some(Duration::from_millis(20))));
    let r = w.finish();
    LOCK_WAIT.with(|c| c.set(None));
    LOCK_NOTICE.with(|c| c.set(None));
    drop(finish_runs);
    release.join().unwrap();
    r
}

#[test]
fn lw_01_each_wait_for_the_land_lock_adds_a_line_to_the_land_log() {
    let mut w = World::new("true");
    let r = land_after_a_held_lock(&mut w);
    assert!(r.complete, "{r:?}");
    let log = std::fs::read_to_string(land_log(&w)).unwrap();
    assert!(waits_in(&log) >= 2, "{log}");
    let (_, note) = land_note(&r);
    assert!(log.ends_with(&format!("{note}\n")), "{log}");
}

#[cfg(unix)]
fn planted_link(log: &std::path::Path) -> PathBuf {
    let other = log.ancestors().nth(4).unwrap().join("other-file");
    std::fs::write(&other, "keep").unwrap();
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&other, log).unwrap();
    other
}

#[cfg(unix)]
#[test]
fn a_land_and_its_check_replace_a_link_at_the_place_of_their_log() {
    let mut w = World::new("echo check-ran");
    let log = land_log(&w);
    let other = planted_link(&log);
    let r = w.finish();
    assert!(r.complete, "{r:?}");
    assert_eq!(std::fs::read_to_string(other).unwrap(), "keep");
    assert!(std::fs::symlink_metadata(&log).unwrap().is_file());
}

#[cfg(unix)]
#[test]
fn a_wait_line_is_never_added_through_a_link() {
    let w = World::new("true");
    let log = land_log(&w);
    let other = planted_link(&log);
    assert!(append_line(&log, WAITED).is_err());
    assert_eq!(std::fs::read_to_string(other).unwrap(), "keep");
}

#[test]
fn lw_02_the_first_wait_for_the_land_lock_records_1_progress_note() {
    let mut w = World::new("true");
    let r = land_after_a_held_lock(&mut w);
    assert!(r.complete, "{r:?}");
    let events =
        crate::taskledger::status::events(w.store.conn(), "task_id", &w.task_id()).unwrap();
    let notes: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "progress" && e.text == WAITED)
        .collect();
    assert_eq!(notes.len(), 1, "{events:?}");
    let log = std::fs::read_to_string(land_log(&w)).unwrap();
    assert!(waits_in(&log) >= 2, "later notices add no note: {log}");
}

#[test]
fn trf_06_the_land_lock_is_stale_after_the_check_timeout_plus_10_min() {
    let min = |m: u64| Duration::from_secs(m * 60);
    assert_eq!(lock_stale_age(CHECK_TIMEOUT), min(30));
    assert_eq!(lock_stale_age(min(120)), min(130));
    assert_eq!(
        lock_stale_age(min(48 * 60)),
        min(24 * 60 + 10),
        "capped at 24 h"
    );
    let w = World::new("true");
    let task_id = w.task_id();
    set_check_timeout(&w.tools.evidence_root, &task_id, min(120)).unwrap();
    let task = tasks::get(w.store.conn(), &task_id).unwrap();
    let worker = workers::get(w.store.conn(), &w.worker).unwrap();
    let cx = Ctx {
        tools: &w.tools,
        run: &w.run,
        task: &task,
        worker: &worker,
        worktree: Some(w.row()),
        dir: w.wt.clone(),
        root: w.root.clone(),
        evidence_dir: w.tools.evidence_root.join("ev"),
        seq: 1,
        default_check: None,
        part: Part::Alone,
        passed_check: &Default::default(),
    };
    let stale_after = |g: &crate::fsx::DirLockGuard| {
        let owner: serde_json::Value =
            serde_json::from_slice(&std::fs::read(g.path().join("owner")).unwrap()).unwrap();
        owner["stale_after_s"].as_u64()
    };
    let g = land_lock_noted(&w.store, &cx, &w.tools.evidence_root.join("land.log")).unwrap();
    assert_eq!(stale_after(&g), Some(130 * 60), "the task's own timeout");
    drop(g);
    let g = repo_land_lock(&w.tools.evidence_root, &w.root, "triage").unwrap();
    assert_eq!(
        stale_after(&g),
        Some(30 * 60),
        "no task: the default timeout"
    );
}

#[test]
fn a_land_that_waits_names_the_holder() {
    let dir = tempfile::tempdir().unwrap();
    let every = Duration::from_millis(50);
    let take = |holder: &str, timeout: Duration, notice: &mut dyn FnMut(&str)| {
        let stale = Duration::from_secs(3600);
        take_lock(dir.path(), "land-x", holder, stale, every, timeout, |h| {
            notice(h);
            Ok(())
        })
    };
    let mut held = Some(take("T-3 of w1 (PID 7)", every, &mut |_| {}).unwrap());
    let mut seen = Vec::new();
    let r = take("T-4 of w2 (PID 8)", Duration::ZERO, &mut |h| {
        seen.push(h.to_string())
    });
    assert!(r.is_err(), "the lock is held");
    assert!(seen.is_empty(), "{seen:?}");
    let g = take("T-4 of w2 (PID 8)", Duration::from_secs(600), &mut |h| {
        seen.push(h.to_string());
        if seen.len() == 2 {
            held = None;
        }
    })
    .unwrap();
    assert_eq!(seen, vec!["T-3 of w1 (PID 7)"; 2], "1 line per wait");
    assert!(held.is_none());
    assert_eq!(
        std::fs::read_to_string(g.path().join("holder")).unwrap(),
        "T-4 of w2 (PID 8)\n"
    );
}

const FAKE_GH: &str = r#"#!/bin/sh
[ "$1" = warm ] && exit 0
d="$(dirname "$0")/ghstate"
meet() {
    echo x >> "$d/$1"
    i=0
    while [ "$(wc -l < "$d/$1")" -lt 2 ] && [ $i -lt 20 ]; do
        sleep 0.05
        i=$((i + 1))
    done
}
case "$1 $2" in
"pr create")
    meet creates
    shift 9
    printf '%s\n' "$1" > "$d/body"
    echo https://github.com/o/r/pull/7;;
"pr view")
    body=$(awk '{printf "%s\\n", $0}' "$d/body")
    meet views
    printf '{"body":"%s","headRefOid":"%s"}' "$body" "$(git rev-parse fleet/r1)";;
"pr edit") cat "$5" > "$d/body";;
esac
"#;

struct PrWorld {
    w: World,
    gh_state: PathBuf,
}

impl PrWorld {
    fn new() -> PrWorld {
        let w = World::new("true");
        let remote = w.root.with_file_name("remote.git");
        let remote = remote.to_str().unwrap();
        git(&w.root, &["init", "--quiet", "--bare", remote]);
        git(&w.root, &["remote", "add", "origin", remote]);
        w.store
            .conn()
            .execute("UPDATE runs SET remote = 'origin'", [])
            .unwrap();
        w.set_steps(&[StepName::Land, StepName::Pr, StepName::Cleanup]);
        let gh_state = w.root.with_file_name("ghstate");
        std::fs::create_dir_all(&gh_state).unwrap();
        std::fs::write(gh_state.join("body"), "").unwrap();
        let warm = crate::test_support::write_warmed(&w.tools.gh, FAKE_GH, &["warm"]);
        assert!(warm.status.success());
        PrWorld { w, gh_state }
    }

    fn land_then_write_the_note(&mut self, worker: &str) {
        let r = finish::finish(&mut self.w.store, &self.w.tools, worker).unwrap();
        assert_eq!(step_status(&r, "land"), "passed", "{r:?}");
        assert_eq!(step_status(&r, "pr"), "failed", "{r:?}");
        let text =
            "## What changes\n\nIt works.\n\n## Why\n\nUsers need it.\n\n## Gotchas\n\nnone\n";
        prnote::set_note(&self.w.store, &self.w.tools.evidence_root, worker, text).unwrap();
    }

    fn second_worker(&mut self) -> String {
        let run = &self.w.run;
        let mut task = NewTask::work("second feature", "t2.md", "opus");
        task.land_check = Some("true".into());
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            role: Some("opus-2".into()),
            ..Default::default()
        };
        let id = self
            .w
            .store
            .immediate(|tx| {
                tasks::add(tx, run, &task, Actor::Orchestrator)?;
                let id = workers::insert(tx, &worker)?;
                workers::supervisor_started(tx, &id, 4244, Some(1))?;
                workers::agent_started(tx, &id, 4245, Some(2))?;
                tasks::claim(tx, &id)?;
                Ok(id)
            })
            .unwrap();
        let row =
            finish::worktree_new_in(&mut self.w.store, &self.w.tools.git, &id, "second", None)
                .unwrap();
        let dir = Path::new(&row.path);
        std::fs::write(dir.join("second.txt"), "second\n").unwrap();
        git(dir, &["add", "second.txt"]);
        git(dir, &["commit", "--quiet", "-m", "second"]);
        id
    }

    fn two_landed_workers(&mut self) -> [String; 2] {
        let workers = [self.w.worker.clone(), self.second_worker()];
        for worker in &workers {
            self.land_then_write_the_note(worker);
        }
        workers
    }

    fn finish_at_once(&self, workers: &[String; 2]) {
        let ledger = self.w.root.with_file_name("ledger.sqlite3");
        let tools = &self.w.tools;
        std::thread::scope(|scope| {
            for worker in workers {
                let mut store = Store::open(&ledger).unwrap();
                scope.spawn(move || {
                    let r = finish::finish(&mut store, tools, worker).unwrap();
                    assert!(r.complete, "{r:?}");
                });
            }
        });
    }

    fn assert_the_body_has_both_sections(&self) {
        let body = std::fs::read_to_string(self.gh_state.join("body")).unwrap();
        for section in [
            "<!-- horch:task T-1 -->\n### feature\n",
            "<!-- horch:task T-2 -->\n### second feature\n",
        ] {
            assert!(body.contains(section), "{section} is lost: {body}");
        }
    }
}

fn step_status<'a>(r: &'a FinishReport, name: &str) -> &'a str {
    &r.steps.iter().find(|s| s.name == name).unwrap().status
}

#[test]
fn a_landed_task_finishes_while_another_task_holds_the_land_lock() {
    let mut p = PrWorld::new();
    let worker = p.w.worker.clone();
    p.land_then_write_the_note(&worker);
    let _held =
        repo_land_lock(&p.w.tools.evidence_root, &p.w.root, "T-9 of other (PID 1)").unwrap();
    LOCK_WAIT.with(|c| c.set(Some(Duration::from_millis(200))));
    let r = p.w.finish();
    LOCK_WAIT.with(|c| c.set(None));
    assert!(r.complete, "{r:?}");
    assert_eq!(step_status(&r, "pr"), "passed", "{r:?}");
    assert_eq!(step_status(&r, "cleanup"), "passed", "{r:?}");
}

#[test]
fn two_pr_steps_at_the_same_time_create_1_pull_request() {
    let mut p = PrWorld::new();
    let workers = p.two_landed_workers();
    p.finish_at_once(&workers);
    let creates = std::fs::read_to_string(p.gh_state.join("creates")).unwrap();
    assert_eq!(
        creates.lines().count(),
        1,
        "gh pr create ran more than once"
    );
}

#[test]
fn two_pr_steps_at_the_same_time_keep_both_sections() {
    let mut p = PrWorld::new();
    let workers = p.two_landed_workers();
    let url = "https://github.com/o/r/pull/7";
    runs::set_pr(p.w.store.conn(), &p.w.run.run_id, 7, url).unwrap();
    p.finish_at_once(&workers);
    p.assert_the_body_has_both_sections();
}
