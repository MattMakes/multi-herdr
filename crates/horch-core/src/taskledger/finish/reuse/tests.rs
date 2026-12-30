use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::{command_of, PassedCheck};
use crate::harness::pane_check::PaneCheck;
use crate::taskledger::finish::land::tests::{git, World, RUN_BRANCH};
use crate::taskledger::finish::{check, Attempt, CodexSandbox, FinishReport, Ran, Step};
use crate::taskledger::model::StepName;
use crate::taskledger::store::Store;
use crate::taskledger::tasks;

const REUSED: &str = "passed on the same code at ";

const CHECKING_STEPS: [StepName; 3] = [StepName::Check, StepName::Recheck, StepName::Land];

type NamedChange<'a, On> = (&'a str, &'a dyn Fn(&On));

struct Counted {
    w: World,
    runs: PathBuf,
}

impl Counted {
    fn new() -> Counted {
        Counted::checked_by("true")
    }

    fn checked_by(rest: &str) -> Counted {
        let w = World::new("true");
        let runs = w.root.parent().unwrap().join("runs");
        w.set_steps(&CHECKING_STEPS);
        let counted = Counted { w, runs };
        counted.set_check(rest);
        counted
    }

    fn command(&self, rest: &str) -> String {
        format!("echo run >> '{}'; {rest}", self.runs.display())
    }

    fn set_check(&self, rest: &str) {
        set_check(&self.w.store, &self.w.task_id(), &self.command(rest));
    }

    fn runs(&self) -> usize {
        let runs = std::fs::read_to_string(&self.runs).unwrap_or_default();
        runs.lines().count()
    }

    fn ignore(&self, file: &str) {
        let info = self.w.root.join(".git/info");
        std::fs::create_dir_all(&info).unwrap();
        std::fs::write(info.join("exclude"), format!("{file}\n")).unwrap();
    }

    fn runs_when_between(
        &mut self,
        then: StepName,
        change: impl FnOnce(&Store, &Path, &Path),
    ) -> usize {
        let World {
            store,
            tools,
            worker,
            root,
            wt,
            ..
        } = &mut self.w;
        let passed_check = PassedCheck::default();
        let attempt = Attempt::open(store, tools, worker, &passed_check).unwrap();
        attempt.seed_steps(store).unwrap();
        only(&attempt, store, StepName::Check);
        change(store, root, wt);
        only(&attempt, store, then);
        self.runs()
    }
}

fn only(attempt: &Attempt<'_>, store: &mut Store, step: StepName) -> Ran {
    attempt.run_steps(store, |name| name == step).unwrap()
}

fn set_check(store: &Store, task_id: &str, command: &str) {
    let task = tasks::get(store.conn(), task_id).unwrap();
    tasks::set_check(store.conn(), &task, Some(command), "test").unwrap();
}

fn step<'r>(report: &'r FinishReport, name: &str) -> &'r Step {
    report.steps.iter().find(|s| s.name == name).unwrap()
}

fn verdict<'r>(report: &'r FinishReport, name: &str) -> &'r str {
    step(report, name).verdict.as_deref().unwrap()
}

#[test]
fn a_finish_runs_the_check_1_time_on_the_same_code_and_each_later_step_says_so() {
    let mut c = Counted::new();

    let r = c.w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(c.runs(), 1);
    assert_eq!(verdict(&r, "check"), "exit 0");
    assert!(verdict(&r, "recheck").starts_with(REUSED), "{r:?}");
    assert_eq!(
        step(&r, "recheck").evidence_path,
        step(&r, "check").evidence_path,
        "the evidence is the log of the run that passed"
    );
    assert!(verdict(&r, "land").starts_with(&c.w.head()), "{r:?}");
    assert!(verdict(&r, "land").contains(REUSED), "{r:?}");
    assert_eq!(c.w.row().status, "landed");
}

fn finish_that_ended_after_its_check() -> Counted {
    let mut c = Counted::new();
    c.ignore("cache");
    c.w.set_steps(&[StepName::Check]);
    assert!(c.w.finish().complete);
    assert_eq!(c.runs(), 1);
    c.w.set_steps(&CHECKING_STEPS);
    c
}

#[test]
fn the_recheck_of_a_later_finish_takes_the_check_that_passed_on_the_same_code() {
    let mut c = finish_that_ended_after_its_check();

    let r = c.w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(c.runs(), 1);
    assert!(verdict(&r, "recheck").starts_with(REUSED), "{r:?}");
    assert!(verdict(&r, "land").contains(REUSED), "{r:?}");
}

#[test]
fn the_recheck_of_a_later_finish_runs_the_check_when_something_changed() {
    let changes: [NamedChange<Counted>; 4] = [
        ("commit with the same tree", &|c| {
            let args = ["commit", "--quiet", "--allow-empty", "-m", "empty"];
            git(&c.w.wt, &args);
        }),
        ("ignored file", &|c| {
            std::fs::write(c.w.wt.join("cache"), "").unwrap()
        }),
        ("check command", &|c| c.set_check(":")),
        ("unreadable result", &|c| {
            let worker = c.w.tools.evidence_root.join(c.w.task_id());
            let result = worker.join(&c.w.worker).join("passed-check.json");
            assert!(result.exists());
            std::fs::write(result, "{").unwrap();
        }),
    ];
    for (what, change) in changes {
        let mut c = finish_that_ended_after_its_check();
        change(&c);

        let r = c.w.finish();

        assert!(r.complete, "{what}: {r:?}");
        assert_eq!(c.runs(), 2, "{what}");
    }
}

#[test]
fn a_check_that_fails_removes_the_result_of_the_earlier_finish() {
    let mut c = finish_that_ended_after_its_check();
    let worker = c.w.tools.evidence_root.join(c.w.task_id());
    let result = worker.join(&c.w.worker).join("passed-check.json");
    assert!(result.exists());
    c.set_check("false");

    assert!(!c.w.finish().complete);

    assert!(!result.exists());
}

#[test]
fn a_land_that_starts_a_later_finish_runs_the_check_again() {
    let mut c = Counted::new();
    c.w.set_steps(&[StepName::Check, StepName::Recheck]);
    assert!(c.w.finish().complete);
    assert_eq!(c.runs(), 1);
    c.w.set_steps(&CHECKING_STEPS);

    let r = c.w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(c.runs(), 2);
}

#[test]
fn a_new_commit_runs_the_check_again_also_when_its_tree_is_the_same() {
    let mut changed = Counted::new();
    let runs = changed.runs_when_between(StepName::Recheck, |_, _, wt| {
        std::fs::write(wt.join("feature.txt"), "swept\n").unwrap();
        git(wt, &["commit", "--quiet", "-a", "-m", "sweep"]);
    });
    assert_eq!(runs, 2);

    let mut same_tree = Counted::new();
    let runs = same_tree.runs_when_between(StepName::Recheck, |_, _, wt| {
        git(wt, &["commit", "--quiet", "--allow-empty", "-m", "empty"]);
    });
    assert_eq!(runs, 2);
}

#[test]
fn a_moved_run_branch_runs_the_check_again_on_the_merged_tree() {
    let mut c = Counted::checked_by("ls >> ../../../seen");

    let runs = c.runs_when_between(StepName::Land, |_, root, _| {
        std::fs::write(root.join("other.txt"), "other\n").unwrap();
        git(root, &["add", "other.txt"]);
        git(root, &["commit", "--quiet", "-m", "other"]);
        let run_branch = format!("refs/heads/{RUN_BRANCH}");
        git(root, &["update-ref", &run_branch, "main"]);
    });

    assert_eq!(runs, 2);
    let seen = std::fs::read_to_string(c.runs.with_file_name("seen")).unwrap();
    assert_eq!(seen.matches("other.txt").count(), 1, "{seen}");
    assert_eq!(c.w.row().status, "landed");
}

#[test]
fn a_changed_check_command_runs_in_the_steps_that_follow() {
    for then in [StepName::Recheck, StepName::Land] {
        let mut c = Counted::new();
        let new = c.command("touch ../../../new-check");
        let task = c.w.task_id();

        let runs = c.runs_when_between(then, |store, _, _| set_check(store, &task, &new));

        assert_eq!(runs, 2, "{then:?}");
        assert!(c.runs.with_file_name("new-check").exists(), "{then:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_changed_environment_of_the_check_runs_it_again() {
    let codex = "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n\
                 while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n";
    let in_codex = || {
        let mut c = Counted::new();
        let bin = c.runs.with_file_name("codex");
        let warmed = crate::test_support::write_warmed(&bin, codex, &["warm"]);
        assert!(warmed.status.success());
        c.w.tools.codex = CodexSandbox {
            bin,
            state_root: c.runs.with_file_name("state"),
            personas: vec!["opus".into()],
            pane: None,
        };
        c
    };

    let mut same = in_codex();
    assert_eq!(same.runs_when_between(StepName::Recheck, |_, _, _| {}), 1);

    let mut other = in_codex();
    let cargo_home = other.runs.with_file_name("state").join("cargo");
    let runs = other.runs_when_between(StepName::Recheck, |_, _, _| {
        std::fs::create_dir_all(cargo_home).unwrap();
    });
    assert_eq!(runs, 2);
}

#[test]
fn a_changed_file_runs_the_check_again_when_git_reports_no_change() {
    let edit_and_restore = |wt: &Path| {
        let file = wt.join("feature.txt");
        std::fs::write(&file, "edited\n").unwrap();
        std::fs::write(&file, "feature.txt\n").unwrap();
    };
    let changes: [NamedChange<Path>; 4] = [
        ("new ignored file", &|wt| {
            std::fs::write(wt.join("cache/new"), "").unwrap()
        }),
        ("edited ignored file", &|wt| {
            std::fs::write(wt.join("cache/old"), "b").unwrap()
        }),
        ("removed ignored file", &|wt| {
            std::fs::remove_file(wt.join("cache/old")).unwrap()
        }),
        ("restored tracked file", &edit_and_restore),
    ];
    for (what, change) in changes {
        let mut c = Counted::new();
        c.ignore("cache");
        std::fs::create_dir(c.w.wt.join("cache")).unwrap();
        std::fs::write(c.w.wt.join("cache/old"), "a").unwrap();

        let runs = c.runs_when_between(StepName::Recheck, |_, _, wt| change(wt));

        assert_eq!(runs, 2, "{what}");
    }
}

#[test]
fn an_ignored_file_that_the_check_itself_writes_keeps_the_reuse() {
    let mut c = Counted::checked_by("echo built >> cache");
    c.ignore("cache");

    assert!(c.w.finish().complete);

    assert_eq!(c.runs(), 1);
}

#[test]
fn an_untracked_file_never_lands_on_a_reused_check() {
    let mut c = Counted::new();

    let runs = c.runs_when_between(StepName::Land, |_, _, wt| {
        std::fs::write(wt.join("untracked"), "").unwrap();
    });

    assert_eq!(runs, 1, "the land refuses before its check");
    assert_eq!(c.w.row().status, "open");
}

#[test]
fn a_tracked_file_that_changed_during_the_check_prevents_the_reuse() {
    let mut c = Counted::checked_by("cp README.md x; echo y > README.md; cat x > README.md; rm x");

    let r = c.w.finish();

    assert!(r.complete, "{r:?}");
    assert_eq!(c.runs(), 3);
}

#[test]
fn a_check_that_failed_or_timed_out_is_never_reused() {
    let mut failed = Counted::checked_by("false");
    assert_eq!(failed.runs_when_between(StepName::Recheck, |_, _, _| {}), 2);

    let mut slow = Counted::checked_by("exec sleep 30");
    let limit = Duration::from_millis(1100);
    let root = slow.w.tools.evidence_root.clone();
    check::set_check_timeout(&root, &slow.w.task_id(), limit).unwrap();
    assert_eq!(slow.runs_when_between(StepName::Recheck, |_, _, _| {}), 2);
}

#[test]
fn the_folder_that_each_finish_makes_for_a_pane_check_does_not_change_the_command() {
    let command_with = |socket: &str, rule: &str| {
        let pane = PaneCheck::of(Path::new("codex"), Path::new(socket));
        let tmpdir = format!("/s/{}/tmp", pane.scratch_name());
        let mut check = Command::new("codex");
        check.args([format!("{tmpdir}={rule}"), format!("TMPDIR={tmpdir}")]);
        command_of(&check, Some(&pane))
    };

    let of_1_finish = command_with("/s/a.sock", "write");

    assert_eq!(command_with("/s/b.sock", "write"), of_1_finish);
    assert_ne!(command_with("/s/b.sock", "read"), of_1_finish);
}
