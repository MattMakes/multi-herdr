use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use horch_core::taskledger::contention::god_files::{
    detect_god_files, GitSignal, GitSourceStatus, GodFileDetection, GodFileInput, GodFileJudgement,
    GodFileJudgementState, GodFileMode, LedgerSignal, MapSignal,
};
use horch_core::taskledger::contention::ledger_history::{
    load_project_window, LandedWorktree, LedgerFileHistory, LedgerWindowStats,
};
use horch_core::taskledger::contention::load_god_file_history;
use horch_core::taskledger::model::{
    Actor, EventKind, RunStatus, TaskKind, TaskStatus, TaskWaitReason,
};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::Store;
use rusqlite::params;

use super::git_history::{git_available, without_git_env};

const FILE: &str = "src/monolith.rs";

fn keys(count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("{n:02}")).collect()
}

fn owned_by(count: usize) -> MapSignal {
    MapSignal {
        owners: keys(count),
        ..Default::default()
    }
}

fn past(past_owners: usize, past_waits: usize, past_conflicts: usize) -> LedgerSignal {
    LedgerSignal {
        window_runs: 8,
        past_owners,
        past_runs: 3,
        past_waits,
        past_conflicts,
    }
}

fn churn(git_task_branches: usize, git_net_growth_lines: i64, exists_at_head: bool) -> GitSignal {
    GitSignal {
        git_task_branches,
        git_net_growth_lines,
        exists_at_head,
        ..Default::default()
    }
}

fn hot_ledger() -> LedgerSignal {
    past(5, 2, 0)
}

fn hot_git() -> GitSignal {
    churn(10, 200, true)
}

fn partial() -> GitSourceStatus {
    GitSourceStatus::Partial {
        missing_runs: 1,
        missing_commits: 2,
        timed_out_runs: 0,
    }
}

fn input(mode: GodFileMode, status: GitSourceStatus) -> GodFileInput {
    GodFileInput {
        mode,
        known_folders: BTreeSet::new(),
        map: BTreeMap::new(),
        ledger: BTreeMap::new(),
        git: BTreeMap::new(),
        git_status: status,
    }
}

impl Signals for GodFileInput {
    fn file(mut self, path: &str, map: MapSignal, ledger: LedgerSignal, git: GitSignal) -> Self {
        self.map.insert(path.into(), map);
        self.ledger.insert(path.into(), ledger);
        self.git.insert(path.into(), git);
        self
    }
}

trait Signals {
    fn file(self, path: &str, map: MapSignal, ledger: LedgerSignal, git: GitSignal) -> Self;
}

fn detect_one(
    mode: GodFileMode,
    status: GitSourceStatus,
    map: MapSignal,
    ledger: LedgerSignal,
    git: GitSignal,
) -> GodFileDetection {
    detect_god_files(&input(mode, status).file(FILE, map, ledger, git))
}

fn shown(found: &GodFileDetection) -> Vec<&str> {
    found.evidence.iter().map(|e| e.path.as_str()).collect()
}

fn watched(found: &GodFileDetection) -> Vec<&str> {
    found.watch.iter().map(|w| w.path.as_str()).collect()
}

#[test]
fn a_map_shows_a_file_from_4_owners_or_a_3_task_chain_on_that_file_alone() {
    let chain = |chain_len, sole_chain_len| MapSignal {
        chain_len,
        sole_chain_len,
        ..owned_by(3)
    };
    for (map, expected) in [
        (owned_by(3), false),
        (owned_by(4), true),
        (chain(3, 2), false),
        (chain(3, 3), true),
    ] {
        for mode in [GodFileMode::MapCheck, GodFileMode::RunPlan] {
            let found = detect_one(
                mode,
                GitSourceStatus::Available,
                map.clone(),
                LedgerSignal::default(),
                GitSignal::default(),
            );
            assert_eq!(!found.evidence.is_empty(), expected, "{mode:?} {map:?}");
            assert_eq!(watched(&found), Vec::<&str>::new());
        }
    }
}

#[test]
fn with_git_a_file_of_unknown_size_needs_both_the_ledger_and_the_git_source() {
    for (ledger, git, expected) in [
        (past(5, 2, 0), churn(10, 200, true), true),
        (past(5, 0, 2), churn(10, 200, true), true),
        (past(4, 9, 9), churn(10, 200, true), false),
        (past(5, 1, 1), churn(10, 200, true), false),
        (past(5, 2, 0), churn(9, 200, true), false),
        (past(5, 2, 0), churn(10, 199, true), false),
        (past(28, 9, 13), churn(55, -465, true), false),
        (past(28, 9, 13), churn(55, 380, false), false),
        (past(28, 9, 13), GitSignal::default(), false),
    ] {
        for status in [GitSourceStatus::Available, partial()] {
            let found = detect_one(
                GodFileMode::ProjectPlan,
                status,
                MapSignal::default(),
                ledger.clone(),
                git.clone(),
            );
            assert_eq!(!found.evidence.is_empty(), expected, "{ledger:?} {git:?}");
        }
    }
}

fn sized(git_task_branches: usize, lines: u64, exists_at_head: bool) -> GitSignal {
    GitSignal {
        current_lines: Some(lines),
        ..churn(git_task_branches, 0, exists_at_head)
    }
}

#[test]
fn with_git_a_large_file_that_many_branches_change_needs_no_declared_owner() {
    for (git, expected) in [
        (sized(8, 1500, true), true),
        (sized(7, 1500, true), false),
        (sized(8, 1499, true), false),
        (sized(8, 1500, false), false),
        (sized(2, 9000, true), false),
        (sized(90, 60, true), false),
    ] {
        for status in [GitSourceStatus::Available, partial()] {
            let found = detect_one(
                GodFileMode::ProjectPlan,
                status,
                MapSignal::default(),
                LedgerSignal::default(),
                git.clone(),
            );
            assert_eq!(!found.evidence.is_empty(), expected, "{git:?}");
        }
    }
}

#[test]
fn without_git_the_ledger_alone_shows_a_file_from_stricter_counts() {
    for (ledger, expected) in [
        (past(8, 4, 0), true),
        (past(8, 0, 3), true),
        (past(7, 9, 9), false),
        (past(8, 3, 2), false),
    ] {
        for status in [
            GitSourceStatus::NotAGitRepo,
            GitSourceStatus::AllCommitsMissing,
        ] {
            let found = detect_one(
                GodFileMode::ProjectPlan,
                status,
                MapSignal::default(),
                ledger.clone(),
                GitSignal::default(),
            );
            assert_eq!(!found.evidence.is_empty(), expected, "{ledger:?}");
        }
    }
}

#[test]
fn each_mode_treats_a_file_with_history_by_its_owners_in_the_map() {
    for (mode, owners, evidence, watch) in [
        (GodFileMode::MapCheck, 0, 0, 0),
        (GodFileMode::MapCheck, 1, 0, 1),
        (GodFileMode::MapCheck, 2, 1, 0),
        (GodFileMode::RunPlan, 1, 0, 0),
        (GodFileMode::RunPlan, 2, 1, 0),
        (GodFileMode::ProjectPlan, 0, 1, 0),
        (GodFileMode::ProjectPlan, 1, 1, 0),
    ] {
        let found = detect_one(
            mode,
            GitSourceStatus::Available,
            owned_by(owners),
            hot_ledger(),
            hot_git(),
        );
        assert_eq!(
            (found.evidence.len(), found.watch.len()),
            (evidence, watch),
            "{mode:?} with {owners} owners"
        );
    }
}

#[test]
fn a_watched_file_names_its_1_owner_and_keeps_its_numbers() {
    let found = detect_one(
        GodFileMode::MapCheck,
        GitSourceStatus::Available,
        owned_by(1),
        hot_ledger(),
        hot_git(),
    );

    assert_eq!(found.watch[0].owner, "01");
    assert_eq!(found.watch[0].ledger, hot_ledger());
    assert_eq!(found.watch[0].git, hot_git());
}

#[test]
fn a_map_check_keeps_a_judged_file_after_the_split_removed_its_owners() {
    let split = MapSignal {
        breakdown_tasks: BTreeMap::from([("01".into(), vec!["02".into()])]),
        ..Default::default()
    };
    let left = MapSignal {
        written_judgement: Some(GodFileJudgement::Leave {
            reason: "Small edits only.".into(),
        }),
        ..owned_by(1)
    };
    for map in [split, left] {
        let detect = |mode| {
            detect_one(
                mode,
                GitSourceStatus::Available,
                map.clone(),
                hot_ledger(),
                hot_git(),
            )
        };
        let checked = detect(GodFileMode::MapCheck);

        assert_eq!(shown(&checked), [FILE]);
        assert_eq!(watched(&checked), Vec::<&str>::new());
        assert_eq!(checked.evidence[0].ledger, hot_ledger());
        assert_eq!(checked.evidence[0].git, hot_git());
        assert_eq!(shown(&detect(GodFileMode::RunPlan)), Vec::<&str>::new());
    }
}

#[test]
fn only_a_repo_relative_file_outside_the_docs_and_fragment_folders_is_a_god_file() {
    let mut given = input(GodFileMode::MapCheck, GitSourceStatus::Available);
    given.known_folders = BTreeSet::from(["src/known/".into(), "src/bare".into()]);
    for path in [
        "src/",
        "src/known",
        "src/bare",
        "/abs/src/a.rs",
        "ai_docs/plans/spec.md",
        "changelog.d/a.md",
        "changelog.data",
        FILE,
    ] {
        given = given.file(path, owned_by(4), hot_ledger(), hot_git());
    }

    assert_eq!(
        shown(&detect_god_files(&given)),
        ["changelog.data", "src/monolith.rs"]
    );
}

fn judgement_of(map: MapSignal) -> GodFileJudgementState {
    let found = detect_one(
        GodFileMode::MapCheck,
        GitSourceStatus::Available,
        map,
        LedgerSignal::default(),
        GitSignal::default(),
    );
    found.evidence[0].judgement.clone()
}

#[test]
fn a_file_with_no_entry_and_no_break_down_ticket_is_unjudged() {
    assert_eq!(judgement_of(owned_by(4)), GodFileJudgementState::Unjudged);
}

#[test]
fn a_leave_judgement_keeps_its_reason() {
    let reason = "Each task adds 1 row.".to_string();
    let map = MapSignal {
        written_judgement: Some(GodFileJudgement::Leave {
            reason: reason.clone(),
        }),
        ..owned_by(4)
    };

    assert_eq!(judgement_of(map), GodFileJudgementState::Leave { reason });
}

#[test]
fn a_break_down_names_the_owners_that_do_not_wait_for_it() {
    let map = |blocked: &[&str]| MapSignal {
        owners: vec!["02".into(), "03".into()],
        breakdown_tasks: BTreeMap::from([(
            "01".into(),
            blocked.iter().map(|k| k.to_string()).collect(),
        )]),
        written_judgement: Some(GodFileJudgement::BreakDown {
            by_keys: vec!["01".into()],
            reason: "Split it by command.".into(),
        }),
        ..Default::default()
    };
    let expected = |unblocked: &[&str]| GodFileJudgementState::BreakDown {
        by_keys: vec!["01".into()],
        reason: "Split it by command.".into(),
        unblocked_owners: unblocked.iter().map(|k| k.to_string()).collect(),
    };

    assert_eq!(judgement_of(map(&["02", "03"])), expected(&[]));
    assert_eq!(judgement_of(map(&["02"])), expected(&["03"]));
}

#[test]
fn a_break_down_ticket_judges_its_file_without_an_entry_in_the_map() {
    let map = MapSignal {
        breakdown_tasks: BTreeMap::from([("01".into(), vec!["02".into()])]),
        ..Default::default()
    };

    assert_eq!(
        judgement_of(map),
        GodFileJudgementState::BreakDown {
            by_keys: vec!["01".into()],
            reason: String::new(),
            unblocked_owners: vec![],
        }
    );
}

#[test]
fn evidence_lists_unjudged_files_first_then_the_most_contended() {
    let judged = MapSignal {
        written_judgement: Some(GodFileJudgement::Leave { reason: "x".into() }),
        ..owned_by(9)
    };
    let found = detect_god_files(
        &input(GodFileMode::MapCheck, GitSourceStatus::Available)
            .file("a_judged", judged, past(9, 0, 0), churn(9, 0, true))
            .file("b_tied", owned_by(4), past(1, 0, 0), churn(1, 0, true))
            .file("a_tied", owned_by(4), past(1, 0, 0), churn(1, 0, true))
            .file("c_past", owned_by(4), past(2, 0, 0), churn(1, 0, true))
            .file("d_git", owned_by(4), past(1, 0, 0), churn(2, 0, true))
            .file("e_owners", owned_by(5), past(1, 0, 0), churn(1, 0, true)),
    );

    assert_eq!(
        shown(&found),
        ["e_owners", "d_git", "c_past", "a_tied", "b_tied", "a_judged"]
    );
}

#[test]
fn the_watch_lists_the_most_contended_file_first() {
    let found = detect_god_files(
        &input(GodFileMode::MapCheck, GitSourceStatus::Available)
            .file("b_tied", owned_by(1), past(5, 2, 0), churn(10, 200, true))
            .file("a_tied", owned_by(1), past(5, 2, 0), churn(10, 200, true))
            .file("c_past", owned_by(1), past(6, 2, 0), churn(10, 200, true))
            .file("d_git", owned_by(1), past(5, 2, 0), churn(11, 200, true)),
    );

    assert_eq!(watched(&found), ["d_git", "c_past", "a_tied", "b_tied"]);
}

struct World {
    dir: tempfile::TempDir,
    store: Store,
}

struct TaskSpec<'a> {
    own: &'a [&'a str],
    blocked_by: &'a [&'a str],
    claimed_at: Option<&'a str>,
    finished_at: Option<&'a str>,
}

fn owning<'a>(own: &'a [&'a str]) -> TaskSpec<'a> {
    TaskSpec {
        own,
        blocked_by: &[],
        claimed_at: None,
        finished_at: None,
    }
}

fn at(hour: u32) -> String {
    format!("2026-12-01T{hour:02}:00:00Z")
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("repo")).unwrap();
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        World { dir, store }
    }

    fn run(&mut self, slug: &str, day: u32) -> Run {
        let root = self.dir.path().join("repo");
        let new = NewRun {
            slug: slug.into(),
            ..Default::default()
        };
        let run = self
            .store
            .immediate(|tx| runs::create(tx, &root, &new))
            .unwrap();
        self.set(
            "UPDATE runs SET started_at = ?2 WHERE run_id = ?1",
            &run.run_id,
            &format!("2026-11-{day:02}T00:00:00Z"),
        );
        run
    }

    fn task(&mut self, run: &Run, spec: TaskSpec<'_>) -> Task {
        let new = NewTask {
            own: spec.own.iter().map(|p| p.to_string()).collect(),
            blocked_by: spec.blocked_by.iter().map(|b| b.to_string()).collect(),
            ..NewTask::work("Task", "t.md", "opus")
        };
        let task = self
            .store
            .immediate(|tx| tasks::add(tx, run, &new, Actor::Orchestrator))
            .unwrap();
        self.set(
            "UPDATE tasks SET created_at = ?2 WHERE task_id = ?1",
            &task.task_id,
            &at(0),
        );
        if let Some(finished) = spec.finished_at {
            self.set(
                "UPDATE tasks SET finished_at = ?2 WHERE task_id = ?1",
                &task.task_id,
                finished,
            );
        }
        if let Some(claimed) = spec.claimed_at {
            self.claim(run, &task, claimed, spec.finished_at);
        }
        task
    }

    fn set(&self, sql: &str, id: &str, value: &str) {
        assert_eq!(self.store.conn().execute(sql, [id, value]).unwrap(), 1);
    }

    fn claim(&self, run: &Run, task: &Task, claimed: &str, ended: Option<&str>) {
        self.store
            .conn()
            .execute(
                "INSERT INTO workers (worker_id, run_id, persona, host, task_id, status, origin,
                                      claimed_at, ended_at)
                 VALUES (?1, ?2, 'opus', 'h', ?3, 'done', 'native', ?4, ?5)",
                params![util::new_id(), run.run_id, task.task_id, claimed, ended],
            )
            .unwrap();
    }

    fn waited(&self, run: &Run, task: &Task, reason: TaskWaitReason, cause: &str) {
        self.store
            .conn()
            .execute(
                "INSERT INTO task_waits (run_id, task_id, reason, cause_ref, started_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![run.run_id, task.task_id, reason.as_str(), cause, at(1)],
            )
            .unwrap();
    }

    fn conflicted(&self, run: &Run, task: &Task, files_json: &str) {
        self.store
            .conn()
            .execute(
                "INSERT INTO task_conflicts (run_id, task_id, files_json, at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![run.run_id, task.task_id, files_json, at(2)],
            )
            .unwrap();
    }

    fn event(&self, run: &Run, task: &Task, kind: EventKind, text: &str) {
        let about = About {
            run: Some(&run.run_id),
            task: Some(&task.task_id),
            worker: None,
        };
        util::event(self.store.conn(), &about, Actor::Worker, kind, text).unwrap();
    }

    fn landed(&self, task: &Task, commit: &str, landed_at: &str) {
        self.store
            .conn()
            .execute(
                "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base,
                     base_commit, status, landed_commit, created_at, landed_at)
                 VALUES (?1, ?2, '/r', ?1, 'b', 'main', 'base', 'cleaned', ?1, ?3, ?3)",
                params![commit, task.task_id, landed_at],
            )
            .unwrap();
    }

    fn forget_v14_records(&self) {
        self.store
            .conn()
            .execute_batch("DROP TABLE task_waits; DROP TABLE task_conflicts;")
            .unwrap();
    }

    fn window(&self, run: &Run, max_runs: usize) -> LedgerWindowStats {
        load_project_window(self.store.conn(), &run.project_id, max_runs).unwrap()
    }
}

fn waits_and_conflicts(stats: &LedgerWindowStats, path: &str) -> (usize, usize) {
    let file = stats.files.get(path).cloned().unwrap_or_default();
    (file.past_waits, file.past_conflicts)
}

#[test]
fn the_window_counts_only_kept_work_of_runs_that_were_not_abandoned() {
    let mut w = World::new();
    let first = w.run("first", 1);
    let second = w.run("second", 2);
    let abandoned = w.run("abandoned", 3);
    for run in [&first, &second, &second, &abandoned] {
        w.task(run, owning(&[FILE, "src/"]));
    }
    let review = w.task(&second, owning(&[FILE]));
    let cancelled = w.task(&second, owning(&[FILE]));
    for dropped in [&review, &cancelled] {
        w.landed(dropped, &dropped.task_id, &at(1));
        w.conflicted(&second, dropped, r#"["src/monolith.rs"]"#);
    }
    w.set(
        "UPDATE tasks SET kind = ?2 WHERE task_id = ?1",
        &review.task_id,
        TaskKind::Review.as_str(),
    );
    w.set(
        "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
        &cancelled.task_id,
        TaskStatus::Cancelled.as_str(),
    );
    w.set(
        "UPDATE runs SET status = ?2 WHERE run_id = ?1",
        &abandoned.run_id,
        RunStatus::Abandoned.as_str(),
    );

    let stats = w.window(&first, 20);

    assert_eq!(stats.window_runs, 2);
    assert_eq!(
        stats.files,
        BTreeMap::from([(
            FILE.to_string(),
            LedgerFileHistory {
                past_owners: 3,
                past_runs: 2,
                past_waits: 0,
                past_conflicts: 0,
            }
        )])
    );
    assert_eq!(stats.landed, []);
}

#[test]
fn the_window_holds_the_newest_runs_up_to_the_cap() {
    let mut w = World::new();
    let oldest = w.run("oldest", 1);
    w.task(&oldest, owning(&["src/oldest.rs"]));
    let newest = w.run("newest", 9);
    w.task(&newest, owning(&["src/newest.rs"]));
    let middle = w.run("middle", 5);
    w.task(&middle, owning(&["src/middle.rs"]));
    let files =
        |max_runs| -> Vec<String> { w.window(&oldest, max_runs).files.into_keys().collect() };

    assert_eq!(files(0), ["src/newest.rs"]);
    assert_eq!(files(2), ["src/middle.rs", "src/newest.rs"]);
    assert_eq!(files(3).len(), 3);
}

#[test]
fn a_run_that_landed_work_comes_into_the_window_before_newer_runs_that_did_not() {
    let mut w = World::new();
    let landed = w.run("landed", 1);
    let task = w.task(&landed, owning(&["src/landed.rs"]));
    w.landed(&task, "c1", &at(1));
    for (slug, day, file) in [("older", 2, "src/older.rs"), ("newer", 3, "src/newer.rs")] {
        let parked = w.run(slug, day);
        w.task(&parked, owning(&[file]));
    }
    let files =
        |max_runs| -> Vec<String> { w.window(&landed, max_runs).files.into_keys().collect() };

    assert_eq!(files(1), ["src/landed.rs"]);
    assert_eq!(files(2), ["src/landed.rs", "src/newer.rs"]);
}

#[test]
fn the_window_never_reads_more_than_50_runs() {
    let mut w = World::new();
    let runs: Vec<Run> = (0..51).map(|n| w.run(&format!("r{n}"), 1)).collect();

    assert_eq!(w.window(&runs[0], 1000).window_runs, 50);
}

#[test]
fn a_recorded_conflict_counts_once_per_task_for_its_files_and_its_own_paths() {
    let mut w = World::new();
    let run = w.run("r", 1);
    let task = w.task(&run, owning(&[FILE]));
    w.conflicted(&run, &task, r#"["CHANGELOG.md"]"#);
    w.conflicted(&run, &task, r#"["CHANGELOG.md", "src/monolith.rs"]"#);
    w.event(&run, &task, EventKind::LandRed, "rebase on b conflicts");

    let stats = w.window(&run, 20);

    assert_eq!(waits_and_conflicts(&stats, "CHANGELOG.md"), (0, 1));
    assert_eq!(waits_and_conflicts(&stats, FILE), (0, 1));
}

#[test]
fn recorded_waits_count_once_per_task_for_the_contended_file() {
    let mut w = World::new();
    let run = w.run("r", 1);
    w.task(&run, owning(&[FILE, "src/a.rs"]));
    let blocked = w.task(
        &run,
        TaskSpec {
            blocked_by: &["T-1"],
            ..owning(&[FILE, "src/b.rs"])
        },
    );
    let overlapping = w.task(&run, owning(&["src/"]));
    w.waited(&run, &blocked, TaskWaitReason::BlockedBy, "T-1 (running)");
    w.waited(&run, &blocked, TaskWaitReason::BlockedBy, "T-1 (landing)");
    w.waited(
        &run,
        &blocked,
        TaskWaitReason::OwnOverlap,
        "src/monolith.rs (T-1)",
    );
    w.waited(&run, &overlapping, TaskWaitReason::OwnOverlap, "src/ (T-2)");

    let stats = w.window(&run, 20);

    assert_eq!(waits_and_conflicts(&stats, FILE), (2, 0));
    assert_eq!(waits_and_conflicts(&stats, "src/b.rs"), (1, 0));
    assert_eq!(waits_and_conflicts(&stats, "src/a.rs"), (0, 0));
}

#[test]
fn a_task_with_recorded_waits_is_not_reconstructed() {
    let mut w = World::new();
    let run = w.run("r", 1);
    w.task(&run, owning(&[FILE]));
    let task = w.task(
        &run,
        TaskSpec {
            blocked_by: &["T-1"],
            ..owning(&[FILE])
        },
    );
    w.waited(&run, &task, TaskWaitReason::Exclusive, "T-1");

    assert_eq!(waits_and_conflicts(&w.window(&run, 20), FILE), (0, 0));
}

#[test]
fn a_run_before_the_wait_records_replays_its_blockers_and_claims() {
    let mut w = World::new();
    let run = w.run("r", 1);
    let (one, two, three, four) = (at(1), at(2), at(3), at(4));
    let work = |claimed, finished, blocked_by| TaskSpec {
        own: &[FILE],
        blocked_by,
        claimed_at: Some(claimed),
        finished_at: Some(finished),
    };
    let runs_first = w.task(&run, work(&one, &two, &[]));
    w.task(&run, work(&two, &three, &["T-1"]));
    w.task(&run, work(&three, &four, &[]));
    w.task(
        &run,
        TaskSpec {
            claimed_at: Some(&three),
            ..owning(&["src/other.rs"])
        },
    );
    w.event(
        &run,
        &runs_first,
        EventKind::LandRed,
        "rebase on b conflicts; resolve it",
    );
    w.event(
        &run,
        &runs_first,
        EventKind::StepFailed,
        "T-1 land: rebase on b conflicts",
    );
    w.forget_v14_records();

    let stats = w.window(&run, 20);

    assert_eq!(waits_and_conflicts(&stats, FILE), (2, 1));
    assert_eq!(waits_and_conflicts(&stats, "src/other.rs"), (0, 0));
}

fn git(repo: &Path, args: &[&str]) -> String {
    let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let mut cmd = Command::new("git");
    without_git_env(&mut cmd);
    let output = cmd
        .args(identity)
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn commit(repo: &Path, files: &[&str]) -> String {
    for file in files {
        std::fs::write(repo.join(file), "line\n").unwrap();
    }
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", "Change"]);
    git(repo, &["rev-parse", "HEAD"])
}

#[test]
fn an_old_conflict_with_no_file_list_counts_for_every_file_the_task_landed() {
    if !git_available() {
        return;
    }
    let mut w = World::new();
    let repo = w.dir.path().join("repo");
    git(&repo, &["init", "--quiet"]);
    let run = w.run("r", 1);
    let old = w.task(&run, owning(&["own.rs"]));
    let recorded = w.task(&run, owning(&["named.rs"]));
    let base = commit(&repo, &["base.rs"]);
    w.landed(&old, &commit(&repo, &["own.rs", "CHANGELOG.md"]), &at(3));
    w.landed(&recorded, &commit(&repo, &["named.rs", "quiet.rs"]), &at(4));
    w.set(
        "UPDATE worktrees SET base_commit = ?2 WHERE task_id = ?1",
        &old.task_id,
        &base,
    );
    for task in [&old, &recorded] {
        w.event(&run, task, EventKind::LandRed, "rebase on b conflicts");
    }
    w.conflicted(&run, &recorded, r#"["named.rs"]"#);

    let history = load_god_file_history(w.store.conn(), &repo, None).unwrap();

    let conflicts = |path| waits_and_conflicts(&history.ledger, path).1;
    assert_eq!(conflicts("CHANGELOG.md"), 1);
    assert_eq!(conflicts("own.rs"), 1);
    assert_eq!(conflicts("named.rs"), 1);
    assert_eq!(conflicts("quiet.rs"), 0);
}

const GOD_TEST_FILE: &str = "taskledger_tests.rs";
const QUIET_LARGE_FILE: &str = "fixture_table.rs";
const GOD_TEST_LINES: usize = 4441;
const GOD_TEST_COMMITS: usize = 42;

fn write_lines(file: &Path, count: usize) {
    std::fs::write(file, "line\n".repeat(count)).unwrap();
}

fn land_a_god_test_file_that_no_task_declares(w: &mut World, repo: &Path) {
    const TASKS: usize = 8;
    git(repo, &["init", "--quiet"]);
    write_lines(&repo.join(QUIET_LARGE_FILE), GOD_TEST_LINES);
    commit(repo, &["base.rs"]);
    let run = w.run("r", 1);
    let mut lines = GOD_TEST_LINES - GOD_TEST_COMMITS;
    for number in 0..TASKS {
        let feature = format!("feature_{number}.rs");
        let task = w.task(&run, owning(&[&feature]));
        let mut tip = String::new();
        for _ in (number..GOD_TEST_COMMITS).step_by(TASKS) {
            lines += 1;
            write_lines(&repo.join(GOD_TEST_FILE), lines);
            tip = commit(repo, &[&feature]);
        }
        w.landed(&task, &tip, &at(number as u32));
    }
}

#[test]
fn a_test_file_that_grew_with_every_feature_is_named_and_a_quiet_large_file_is_not() {
    if !git_available() {
        return;
    }
    let mut w = World::new();
    let repo = w.dir.path().join("repo");
    land_a_god_test_file_that_no_task_declares(&mut w, &repo);
    let history = load_god_file_history(w.store.conn(), &repo, None).unwrap();
    let detect = |mode| {
        let owned = [GOD_TEST_FILE, QUIET_LARGE_FILE].map(|path| (path.to_string(), owned_by(2)));
        detect_god_files(&GodFileInput {
            map: BTreeMap::from(owned),
            ledger: history.ledger.signals(),
            git: history.git.files.clone(),
            ..input(mode, history.git.status.clone())
        })
    };

    let project = detect(GodFileMode::ProjectPlan);

    assert_eq!(shown(&project), [GOD_TEST_FILE]);
    assert_eq!(shown(&detect(GodFileMode::MapCheck)), [GOD_TEST_FILE]);
    let found = &project.evidence[0];
    assert_eq!(found.ledger.past_owners, 0);
    assert_eq!(found.git.git_task_branches, 8);
    assert_eq!(found.git.current_lines, Some(GOD_TEST_LINES as u64));
}

#[test]
fn a_blocker_that_ended_before_the_task_was_added_caused_no_wait() {
    let mut w = World::new();
    let run = w.run("r", 1);
    w.task(
        &run,
        TaskSpec {
            finished_at: Some("2026-11-30T00:00:00Z"),
            ..owning(&[FILE])
        },
    );
    w.task(
        &run,
        TaskSpec {
            blocked_by: &["T-1"],
            ..owning(&[FILE])
        },
    );

    assert_eq!(waits_and_conflicts(&w.window(&run, 20), FILE), (0, 0));
}

#[test]
fn only_a_failed_landing_that_names_a_conflict_counts() {
    let mut w = World::new();
    let run = w.run("r", 1);
    let task = w.task(&run, owning(&[FILE]));
    w.event(
        &run,
        &task,
        EventKind::LandRed,
        "after the rebase: the check failed",
    );
    w.event(
        &run,
        &task,
        EventKind::Blocked,
        "BLOCKED: a conflict in the ticket",
    );
    w.set(
        "UPDATE events SET mail_id = ?2 WHERE kind = 'blocked' AND task_id = ?1",
        &task.task_id,
        "mail-1",
    );

    assert_eq!(waits_and_conflicts(&w.window(&run, 20), FILE), (0, 0));
}

#[test]
fn landed_worktrees_come_in_landing_order() {
    let mut w = World::new();
    let old = w.run("old", 1);
    let new = w.run("new", 2);
    let late = w.task(&old, owning(&[FILE]));
    let second = w.task(&new, owning(&[FILE]));
    let third = w.task(&new, owning(&[FILE]));
    w.landed(&late, "c-late", &at(9));
    w.landed(&third, "c-third", &at(3));
    w.landed(&second, "c-second", &at(3));
    let expected = |run: &Run, task: &Task, commit: &str, landed_at| LandedWorktree {
        run_id: run.run_id.clone(),
        task_id: task.task_id.clone(),
        base_commit: Some("base".into()),
        landed_commit: commit.into(),
        landed_at,
        seq: task.seq,
    };

    assert_eq!(
        w.window(&old, 20).landed,
        [
            expected(&new, &second, "c-second", at(3)),
            expected(&new, &third, "c-third", at(3)),
            expected(&old, &late, "c-late", at(9)),
        ]
    );
}

#[test]
fn the_window_loads_from_a_ledger_that_refuses_every_write() {
    let mut w = World::new();
    let run = w.run("r", 1);
    let task = w.task(&run, owning(&[FILE]));
    w.conflicted(&run, &task, r#"["src/monolith.rs"]"#);
    w.waited(
        &run,
        &task,
        TaskWaitReason::OwnOverlap,
        "src/monolith.rs (T-9)",
    );
    let store = Store::open_read_only(w.store.path()).unwrap();

    let stats = load_project_window(store.conn(), &run.project_id, 20).unwrap();

    assert_eq!(waits_and_conflicts(&stats, FILE), (1, 1));
}
