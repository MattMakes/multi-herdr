#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::harness::HarnessKind;
use horch_core::hooks::spec::{LaunchLevels, RunLimit, Spec, TaskFile};
use horch_core::messaging::mail::Mail;
use horch_core::roster::hooks::{HookEvent, HookMap};
use horch_core::taskledger::{workers, Store};
use horch_core::telemetry::hook_runs::{read_all, HookOutcome};
use serde_json::{json, Value};

const PATH: &str = "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin";
const RUN_BRANCH: &str = "fleet/r1";
const RECORD: &str = "rec-1";
const WORKSPACE: &str = "w1";

pub(super) struct World {
    _no_courier: std::fs::File,
    _tmp: tempfile::TempDir,
    root: PathBuf,
    pub(super) worker: String,
}

pub(super) struct Ran {
    pub(super) code: i32,
    pub(super) out: String,
    pub(super) err: String,
}

impl World {
    fn new(check: &str) -> World {
        let mut world = World::with_run();
        world.ok(&[
            "ledger",
            "add",
            "--file",
            "t.md",
            "--primary",
            "opus",
            "--check",
            check,
        ]);
        world.add_worker();
        world
    }

    pub(super) fn with_run() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let mail = Mail::under(&root.join("state"), WORKSPACE);
        mail.ensure_dir().unwrap();
        let world = World {
            _no_courier: mail.lock_courier().unwrap().unwrap(),
            _tmp: tmp,
            root,
            worker: String::new(),
        };
        std::fs::create_dir_all(world.project()).unwrap();
        world.git(&world.project(), &["init", "-q", "-b", "main"]);
        world.git(&world.project(), &["config", "user.name", "n"]);
        world.git(&world.project(), &["config", "user.email", "a@example.com"]);
        let ignored = ".worktrees/\n";
        world.commit(
            &world.project(),
            &[
                ("t.md", "# Do it\n\n**Kind:** report\n"),
                (".gitignore", ignored),
            ],
        );
        world.ok(&["ledger", "run", "new", "r1", "--steps", "check,land"]);
        world
    }

    pub(super) fn add_worker(&mut self) {
        let new = [
            "ledger",
            "worker",
            "new",
            "--persona",
            "opus",
            "--role",
            "opus-1",
        ];
        self.worker = self.ok(&new).trim().to_string();
        workers::set_record(self.store().conn(), &self.worker, RECORD).unwrap();
    }

    fn claimed(check: &str, harness: HarnessKind, hooks: Value) -> World {
        let world = World::new(check);
        world.launch(harness, hooks);
        world.ok(&["ledger", "claim"]);
        world
    }

    fn with_work(check: &str, harness: HarnessKind, hooks: Value) -> World {
        let world = World::claimed(check, harness, hooks);
        world.ok(&["ledger", "worktree", "new", "feat"]);
        world.commit(&world.worktree(), &[("mine.txt", "mine\n")]);
        world
    }

    pub(super) fn launch(&self, harness: HarnessKind, hooks: Value) {
        let teammate: HookMap = serde_json::from_value(hooks).unwrap();
        let spec = Spec {
            version: 1,
            harness,
            persona: "opus".into(),
            role: "opus-1".into(),
            record_id: RECORD.into(),
            worker_id: Some(self.worker.clone()),
            ledger: self.path("ledger.sqlite3"),
            workdir: self.project(),
            run_limit: RunLimit::Unlimited,
            levels: LaunchLevels {
                base: HookMap::default(),
                teammate,
            },
        };
        std::fs::create_dir_all(self.pane_folder()).unwrap();
        let text = serde_json::to_vec(&spec).unwrap();
        std::fs::write(self.pane_folder().join("spec.json"), text).unwrap();
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub(super) fn project(&self) -> PathBuf {
        self.path("proj")
    }

    pub(super) fn worktree(&self) -> PathBuf {
        self.project().join(".worktrees/T1-feat")
    }

    pub(super) fn pane_folder(&self) -> PathBuf {
        self.path("data/horch/hooks").join(RECORD)
    }

    pub(super) fn store(&self) -> Store {
        Store::open(&self.path("ledger.sqlite3")).unwrap()
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(dir)
            .env_clear()
            .env("PATH", PATH)
            .env("HOME", self.path("home"));
        command
    }

    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let done = ran(self.command("git", dir).args(args));
        assert_eq!(done.code, 0, "git {args:?}: {}", done.err);
        done.out.trim_end().to_string()
    }

    pub(super) fn commit(&self, dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        self.git(dir, &["add", "--all"]);
        self.git(dir, &["commit", "-q", "-m", "work"]);
    }

    fn horch(&self, args: &[&str]) -> Ran {
        ran(&mut self.horch_command(args))
    }

    fn horch_command(&self, args: &[&str]) -> Command {
        let mut command = self.command(env!("CARGO_BIN_EXE_horch"), &self.project());
        command
            .args(args)
            .env("XDG_DATA_HOME", self.path("data"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_PROJECT_DIR", self.project())
            .env("HORCH_WORKSPACE_ID", WORKSPACE)
            .env("HORCH_HERDR_BIN", self.path("no-herdr"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1");
        if !self.worker.is_empty() {
            command.env("HORCH_WORKER_ID", &self.worker);
        }
        command
    }

    pub(super) fn ok(&self, args: &[&str]) -> String {
        let done = self.horch(args);
        assert_eq!(done.code, 0, "{args:?}: {}{}", done.out, done.err);
        done.out
    }

    fn the_orchestrator_runs(&self, words: &str) {
        let words: Vec<&str> = words.split(' ').collect();
        let done = ran(self.horch_command(&words).env_remove("HORCH_WORKER_ID"));
        assert_eq!(done.code, 0, "{words:?}: {}{}", done.out, done.err);
    }

    pub(super) fn finish(&self) -> Ran {
        self.horch(&["ledger", "finish", "--wait"])
    }

    fn writes(&self, word: &str) -> Value {
        let script = format!("echo {word} >> '{}'", self.path("order").display());
        json!(["/bin/sh", "-c", script])
    }

    fn order(&self) -> Vec<String> {
        std::fs::read_to_string(self.path("order"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn records(&self) -> Vec<(HookEvent, HookOutcome)> {
        read_all(&self.path("state"))
            .unwrap()
            .into_iter()
            .map(|run| (run.event, run.outcome))
            .collect()
    }

    fn task_status(&self) -> String {
        let store = self.store();
        store
            .conn()
            .query_row("SELECT status FROM tasks", [], |row| row.get(0))
            .unwrap()
    }

    fn notes_to_the_orchestrator(&self) -> Vec<String> {
        Mail::under(&self.path("state"), WORKSPACE)
            .pending()
            .unwrap()
            .into_iter()
            .map(|message| message.text)
            .collect()
    }

    fn lands_other_work_and_loses_it(&self) {
        self.git(&self.project(), &["switch", "-q", RUN_BRANCH]);
        self.commit(&self.project(), &[("landed.txt", "landed\n")]);
        self.git(&self.project(), &["switch", "-q", "main"]);
        let worktree = self.worktree();
        self.git(&worktree, &["reset", "-q", "--soft", RUN_BRANCH]);
        self.git(&worktree, &["commit", "-q", "-m", "squashed"]);
    }
}

fn ran(command: &mut Command) -> Ran {
    let done = command.output().unwrap();
    Ran {
        code: done.status.code().unwrap(),
        out: String::from_utf8(done.stdout).unwrap(),
        err: String::from_utf8(done.stderr).unwrap(),
    }
}

fn keep_landed_work() -> Value {
    json!({"pre_finish": [{"use": "keep-landed-work"}]})
}

const LAND_RUNS_THE_CHECK_AGAIN: &str = "check";

const LEDGER_EVENTS: [HookEvent; 5] = [
    HookEvent::PostClaim,
    HookEvent::PreFinish,
    HookEvent::PostCheck,
    HookEvent::PostFinish,
    HookEvent::PreDone,
];

fn world_that_writes_the_order() -> World {
    let world = World::new("echo check >> ../../../order");
    let hooks: serde_json::Map<String, Value> = LEDGER_EVENTS
        .iter()
        .map(|event| {
            let name = event.as_str();
            let entry = json!([{"id": "note", "run": world.writes(name)}]);
            (name.to_string(), entry)
        })
        .collect();
    world.launch(HarnessKind::Claude, Value::Object(hooks));
    world
}

#[test]
fn a_task_runs_its_hooks_at_both_ends_and_after_the_check() {
    let world = world_that_writes_the_order();
    world.ok(&["ledger", "claim"]);
    let task = std::fs::read(world.pane_folder().join("task.json")).unwrap();
    let task: TaskFile = serde_json::from_slice(&task).unwrap();
    assert_eq!((&*task.task, &*task.run), ("T-1", "r1"));
    assert_eq!(task.worker_id, world.worker);
    assert_eq!(task.run_branch.as_deref(), Some(RUN_BRANCH));

    world.ok(&["ledger", "worktree", "new", "feat"]);
    world.commit(&world.worktree(), &[("mine.txt", "mine\n")]);
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
    world.ok(&["ledger", "done", "all done"]);

    let order = [
        "post_claim",
        "pre_finish",
        "check",
        "post_check",
        LAND_RUNS_THE_CHECK_AGAIN,
        "post_finish",
        "pre_done",
    ];
    assert_eq!(world.order(), order);
    let once = LEDGER_EVENTS.map(|event| (event, HookOutcome::Pass));
    assert_eq!(world.records(), once);
}

#[test]
fn a_finish_after_the_land_does_not_run_pre_finish_again() {
    let world = world_that_writes_the_order();
    world.ok(&["ledger", "claim"]);
    world.ok(&["ledger", "worktree", "new", "feat"]);
    world.commit(&world.worktree(), &[("mine.txt", "mine\n")]);
    world.finish();
    world.finish();
    let starts = world.order().iter().filter(|e| *e == "pre_finish").count();
    assert_eq!(starts, 1);
}

#[test]
fn finish_runs_pre_finish_for_an_opencode_pane_and_for_a_prime_pane() {
    for harness in [HarnessKind::OpenCode, HarnessKind::Prime] {
        let hooks = json!({"pre_finish": [{"id": "stop", "run": ["/bin/sh", "-c", "echo no; exit 2"], "on_fail": "block"}]});
        let world = World::with_work("true", harness, hooks);
        let finished = world.finish();
        assert_eq!(finished.code, 1, "{harness}: {}", finished.out);
        assert!(
            finished.out.contains("T-1 stopped by hook stop: no"),
            "{harness}: {}",
            finished.out
        );
        assert_eq!(
            world.records(),
            [(HookEvent::PreFinish, HookOutcome::Block)]
        );
    }
}

#[test]
fn a_soft_reset_onto_the_run_branch_stops_the_finish_until_the_hook_is_off() {
    let world = World::with_work("true", HarnessKind::Claude, keep_landed_work());
    world.lands_other_work_and_loses_it();
    let tip = world.git(&world.project(), &["rev-parse", RUN_BRANCH]);

    let stopped = world.finish();
    assert_eq!(stopped.code, 1, "{}", stopped.out);
    let has = |text: &str| assert!(stopped.out.contains(text), "{text}: {}", stopped.out);
    has("T-1 stopped by hook keep-landed-work: ");
    has(&format!("git checkout {} -- 'landed.txt'", &tip[..12]));
    has("horch hook off keep-landed-work --task T-1 --run r1");
    assert!(!stopped.out.contains("passed"), "{}", stopped.out);
    assert_eq!(world.git(&world.project(), &["rev-parse", RUN_BRANCH]), tip);

    world.the_orchestrator_runs("hook off keep-landed-work --task T-1 --run r1");
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
}

#[test]
fn the_third_block_of_a_hook_sends_1_note_to_the_orchestrator() {
    let world = World::with_work("true", HarnessKind::Claude, keep_landed_work());
    world.lands_other_work_and_loses_it();
    world.finish();
    world.finish();
    assert_eq!(world.notes_to_the_orchestrator(), Vec::<String>::new());
    world.finish();
    world.finish();
    let notes = world.notes_to_the_orchestrator();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("horch hook off keep-landed-work --task T-1 --run r1"));
}

#[test]
fn a_check_that_runs_no_test_gives_a_warning_and_the_finish_goes_on() {
    let hooks = json!({"post_check": [{"use": "check-ran-tests"}]});
    let check = "echo 'test result: ok. 0 passed; 0 failed; 9 filtered out'";
    let world = World::with_work(check, HarnessKind::Claude, hooks);
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
    let warning = "hook check-ran-tests: 1 of 1 test commands in the check ran 0 tests";
    assert!(finished.out.contains(warning), "{}", finished.out);
    assert_eq!(world.records(), [(HookEvent::PostCheck, HookOutcome::Warn)]);
}

#[test]
fn the_next_finish_says_1_time_that_a_native_hook_did_not_start() {
    let world = World::with_work("true", HarnessKind::Claude, json!({}));
    std::fs::write(world.pane_folder().join("runner-failed"), "").unwrap();
    let line = "hook runner: ";
    let first = world.finish();
    assert_eq!(first.out.matches(line).count(), 1, "{}", first.out);
    assert!(!world.finish().out.contains(line));
}

#[test]
fn an_unreadable_spec_does_not_stop_the_task_and_is_reported() {
    let world = World::with_work("true", HarnessKind::Claude, keep_landed_work());
    std::fs::write(world.pane_folder().join("spec.json"), "{").unwrap();
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
    assert!(finished.out.contains("hook spec: no hook ran: "));
    assert!(world
        .records()
        .contains(&(HookEvent::PreFinish, HookOutcome::Error)));
}

fn pre_done_blocks() -> Value {
    json!({"pre_done": [{"id": "report", "run": ["/bin/sh", "-c", "echo no table; exit 2"], "on_fail": "block"}]})
}

#[test]
fn done_with_an_output_runs_pre_done_and_a_block_keeps_the_task_open() {
    let world = World::claimed("none", HarnessKind::Claude, pre_done_blocks());
    let finished = world.finish();
    assert_eq!(finished.code, 0, "{}{}", finished.out, finished.err);
    std::fs::write(world.project().join("report.md"), "text\n").unwrap();

    let refused = world.horch(&["ledger", "done", "report", "--output", "report.md"]);

    assert_eq!(refused.code, 1, "{}", refused.out);
    let text = "T-1 stopped by hook report: no table";
    assert!(refused.err.contains(text), "{}", refused.err);
    assert_eq!(world.task_status(), "landing");
    assert_eq!(world.records(), [(HookEvent::PreDone, HookOutcome::Block)]);
}

#[test]
fn done_unlanded_runs_no_hook() {
    let world = World::with_work("true", HarnessKind::Claude, pre_done_blocks());
    world.ok(&["ledger", "done", "--unlanded", "it cannot land", "parked"]);
    assert_eq!(world.records(), []);
}

#[test]
fn done_again_after_the_task_is_done_runs_no_hook() {
    let world = world_that_writes_the_order();
    world.ok(&["ledger", "claim"]);
    world.ok(&["ledger", "worktree", "new", "feat"]);
    world.commit(&world.worktree(), &[("mine.txt", "mine\n")]);
    world.finish();
    world.ok(&["ledger", "done", "all done"]);
    let once = world.order();
    world.ok(&["ledger", "done", "all done"]);
    assert_eq!(world.order(), once);
}
