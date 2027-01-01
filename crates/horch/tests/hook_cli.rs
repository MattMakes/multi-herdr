#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use horch_core::harness::HarnessKind;
use horch_core::hooks::spec::{LaunchLevels, RunLimit, Spec, TaskFile, TaskLevels};
use horch_core::messaging::report;
use horch_core::roster::hooks::HookMap;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::Store;
use horch_core::telemetry::hook_runs::{read_all, HookOutcome};
use serde_json::json;

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "state", "project"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        World { _tmp: tmp, root }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn switch_file(&self) -> PathBuf {
        self.path("home/.config/horch/hooks.yaml")
    }

    fn ran_file(&self) -> PathBuf {
        self.path("ran")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_horch"));
        command
            .arg("hook")
            .args(args)
            .current_dir(self.path("project"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.path("home"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("HORCH_DATA_DIR", self.path("data/horch"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_NO_WATCHDOG", "1");
        command
    }

    fn hook(&self, args: &[&str]) -> Ran {
        ran(self.command(args), "")
    }

    fn orchestrator(&self, store: &Store) -> String {
        workers::insert_orchestrator(
            store.conn(),
            &workers::NewOrchestrator {
                project_root: self.path("project").to_str().unwrap().into(),
                persona: "orchestrator".into(),
                harness: Some("claude".into()),
                model: None,
                effort: None,
                workspace_id: None,
                pane_id: None,
                legacy_record_id: Some("rec-7".into()),
                session_id: Some("old-1".into()),
                transcript_path: None,
                resumed_from_session: None,
                previous_worker_id: None,
                backend: horch_core::runtime::Backend::Hc,
            },
        )
        .unwrap()
    }

    fn turn_end(&self, extra: &[(&str, &Path)]) -> Ran {
        let spec = self.path("spec.json");
        let args = [
            "run",
            "--spec",
            spec.to_str().unwrap(),
            "--event",
            "turn_end",
        ];
        let mut command = self.command(&args);
        command.envs(extra.iter().copied());
        ran(command, r#"{"stop_hook_active": false}"#)
    }

    fn pane_with_a_turn_end_hook(&self, script: &str) {
        let teammate: HookMap = serde_json::from_value(
            json!({"turn_end": [{"id": "note", "run": ["/bin/sh", "-c", script]}]}),
        )
        .unwrap();
        let spec = Spec {
            version: 1,
            harness: HarnessKind::Claude,
            persona: "opus".into(),
            role: "opus-1".into(),
            record_id: "rec-1".into(),
            worker_id: Some("w-1".into()),
            ledger: self.path("ledger.sqlite3"),
            workdir: self.path("project"),
            run_limit: RunLimit::Unlimited,
            levels: LaunchLevels {
                base: HookMap::default(),
                teammate,
            },
        };
        write_json(&self.path("spec.json"), &spec);
    }

    fn task_1_of(&self, project: &str, slug: &str) -> String {
        let project = self.path(project);
        std::fs::create_dir_all(&project).unwrap();
        let mut store = Store::open(&self.path("ledger.sqlite3")).unwrap();
        store
            .immediate(|tx| {
                let run = NewRun {
                    slug: slug.into(),
                    ..NewRun::default()
                };
                let run = runs::create(tx, &project, &run)?;
                let task = NewTask::work("work", "t.md", "opus");
                tasks::add(tx, &run, &task, Actor::Orchestrator).map(|task| task.task_id)
            })
            .unwrap()
    }

    fn write_switch(&self, text: &str) {
        std::fs::create_dir_all(self.switch_file().parent().unwrap()).unwrap();
        std::fs::write(self.switch_file(), text).unwrap();
    }

    fn switch_text(&self) -> String {
        std::fs::read_to_string(self.switch_file()).unwrap()
    }

    fn pane_works_on(&self, task_id: &str) {
        let task = TaskFile {
            version: 1,
            task: "T-1".into(),
            task_id: task_id.into(),
            worker_id: "w-1".into(),
            run: "the-run".into(),
            worktree: None,
            run_branch: None,
            base_commit: None,
            levels: TaskLevels::default(),
        };
        write_json(&self.path("task.json"), &task);
    }

    fn times_ran(&self) -> usize {
        std::fs::read_to_string(self.ran_file())
            .unwrap_or_default()
            .lines()
            .count()
    }

    fn worker(&self) -> String {
        let store = Store::open(&self.path("ledger.sqlite3")).unwrap();
        let run = NewRun {
            slug: "r1".into(),
            ..NewRun::default()
        };
        let run = runs::create(store.conn(), &self.path("project"), &run).unwrap();
        let worker = NewWorker {
            run_id: run.run_id,
            persona: "opus".into(),
            role: Some("opus-1".into()),
            ..NewWorker::default()
        };
        workers::insert(store.conn(), &worker).unwrap()
    }

    fn write_roster(&self) {
        let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates");
        let mine = self.path("home/.config/horch/teammates");
        std::fs::create_dir_all(&mine).unwrap();
        let hooks = "  pre_finish:\n    - {use: rust-format, on_fail: warn}\n    \
             - {id: tickets-parse, run: [./check.sh], timeout_s: 30}\n";
        let tester = std::fs::read_to_string(shipped.join("opus.md"))
            .unwrap()
            .replacen("name: opus", "name: tester", 1)
            .replacen("\n---\n", &format!("\nhooks:\n{hooks}---\n"), 1);
        std::fs::write(mine.join("tester.md"), tester).unwrap();
    }
}

fn ran(command: Command, stdin: &str) -> Ran {
    let mut child = start_hook(command);
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    hook_result(child)
}

fn start_hook(mut command: Command) -> Child {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn hook_result(child: Child) -> Ran {
    let out = child.wait_with_output().unwrap();
    Ran {
        code: out.status.code().unwrap(),
        out: String::from_utf8(out.stdout).unwrap(),
        err: String::from_utf8(out.stderr).unwrap(),
    }
}

fn write_json(path: &Path, value: &impl serde::Serialize) {
    std::fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn live_pane() -> World {
    let world = World::new();
    let script = format!("echo x >> '{}'", world.ran_file().display());
    world.pane_with_a_turn_end_hook(&script);
    world
}

#[test]
fn session_start_updates_workers_session_and_transcript() {
    let world = World::new();
    let store = Store::open(&world.path("ledger.sqlite3")).unwrap();
    let id = world.orchestrator(&store);
    let mut command = world.command(&["session-start", "--worker-id", &id]);
    command.env("HORCH_REPORT_SOCKET", world.path("unused.sock"));
    let result = ran(
        command,
        r#"{"session_id":"new-2","transcript_path":"/tmp/new-2.jsonl","source":"clear"}"#,
    );
    let worker = workers::get(store.conn(), &id).unwrap();

    assert_eq!(result.code, 0, "{}", result.err);
    assert!(result.out.is_empty());
    assert_eq!(worker.session_id.as_deref(), Some("new-2"));
    assert_eq!(worker.transcript_path.as_deref(), Some("/tmp/new-2.jsonl"));
}

#[test]
fn session_start_stores_the_session_after_a_contended_write_lock() {
    let world = World::new();
    assert_eq!(world.hook(&["session-start"]).code, 0);
    let mut store = Store::open(&world.path("ledger.sqlite3")).unwrap();
    let id = world.orchestrator(&store);
    let mut child = start_hook(world.command(&["session-start", "--worker-id", &id]));
    store
        .immediate(|_| {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(br#"{"session_id":"after-lock"}"#)?;
            std::thread::sleep(Duration::from_millis(500));
            Ok(())
        })
        .unwrap();
    let result = hook_result(child);
    let worker = workers::get(store.conn(), &id).unwrap();

    assert_eq!(result.code, 0, "{}", result.err);
    assert!(result.out.is_empty());
    assert_eq!(worker.session_id.as_deref(), Some("after-lock"));
}

#[test]
fn session_start_resolves_by_record_id_when_worker_id_omitted() {
    let world = World::new();
    let store = Store::open(&world.path("ledger.sqlite3")).unwrap();
    let id = world.orchestrator(&store);
    let result = ran(
        world.command(&["session-start", "--record-id", "rec-7"]),
        r#"{"session_id":"fork-3"}"#,
    );
    let worker = workers::get(store.conn(), &id).unwrap();

    assert_eq!(result.code, 0, "{}", result.err);
    assert_eq!(worker.session_id.as_deref(), Some("fork-3"));
}

#[test]
fn session_start_malformed_stdin_exits_0_silently() {
    let world = World::new();
    let store = Store::open(&world.path("ledger.sqlite3")).unwrap();
    let id = world.orchestrator(&store);
    let before = workers::get(store.conn(), &id).unwrap();
    let result = ran(
        world.command(&["session-start", "--worker-id", &id]),
        "not json",
    );

    assert_eq!(result.code, 0, "{}", result.err);
    assert!(result.out.is_empty());
    assert!(result.err.is_empty());
    assert_eq!(workers::get(store.conn(), &id).unwrap(), before);
}

#[test]
fn the_off_switch_acts_on_a_live_pane_and_on_turns_the_hook_back_on() {
    let world = live_pane();
    assert_eq!(world.turn_end(&[]).code, 0);
    assert_eq!(world.times_ran(), 1);
    let off = world.hook(&["off", "note"]);
    assert_eq!(off.code, 0, "{}", off.err);
    assert_eq!(world.turn_end(&[]).code, 0);
    assert_eq!(world.times_ran(), 1);
    let on = world.hook(&["on", "note"]);
    assert_eq!(on.code, 0, "{}", on.err);
    world.turn_end(&[]);
    assert_eq!(world.times_ran(), 2);
    let outcomes: Vec<HookOutcome> = read_all(&world.path("state"))
        .unwrap()
        .into_iter()
        .map(|run| run.outcome)
        .collect();
    assert_eq!(
        outcomes,
        [HookOutcome::Pass, HookOutcome::Off, HookOutcome::Pass]
    );
}

#[test]
fn off_for_1_task_does_not_stop_the_hook_for_the_same_number_in_another_run() {
    let world = live_pane();
    let named = world.task_1_of("project", "r1");
    let other = world.task_1_of("other-project", "r1");
    let off = world.hook(&["off", "all", "--task", "T-1"]);
    assert_eq!(off.code, 0, "{}", off.err);
    assert_eq!(off.out, "all is off for T-1 of run r1\n");
    world.pane_works_on(&other);
    world.turn_end(&[]);
    assert_eq!(world.times_ran(), 1);
    world.pane_works_on(&named);
    world.turn_end(&[]);
    assert_eq!(world.times_ran(), 1);
    let on = world.hook(&["on", "all", "--task", "T-1", "--run", "r1"]);
    assert_eq!(on.code, 0, "{}", on.err);
    world.turn_end(&[]);
    assert_eq!(world.times_ran(), 2);
}

#[test]
fn off_for_a_task_that_the_run_does_not_have_is_refused() {
    let world = World::new();
    world.task_1_of("project", "r1");
    let off = world.hook(&["off", "all", "--task", "T-2"]);
    assert_eq!(off.code, 1, "{}", off.out);
    assert!(off.err.contains("no task 'T-2' in this run"), "{}", off.err);
    assert!(!world.switch_file().exists());
}

#[test]
fn an_old_entry_that_names_no_run_turns_nothing_off_and_the_block_says_so() {
    let world = World::new();
    world.pane_with_a_turn_end_hook("echo no; exit 2");
    world.pane_works_on("any");
    world.write_switch("tasks:\n  T-1: [note]\n");
    let ended = world.turn_end(&[]);
    assert!(
        ended.out.contains("T-1 in hooks.yaml turns no hook off"),
        "{}",
        ended.out
    );
}

#[test]
fn the_next_change_removes_an_old_entry_that_names_no_run_and_says_so() {
    let world = World::new();
    world.write_switch("tasks:\n  T-1: [note]\n");
    let list = world.hook(&["list"]);
    assert!(
        list.err.contains("T-1 in hooks.yaml turns no hook off"),
        "{}",
        list.err
    );
    let off = world.hook(&["off", "turn-gate"]);
    assert_eq!(off.code, 0, "{}", off.err);
    assert!(off.err.contains("removed the old entry T-1"), "{}", off.err);
    assert!(!world.switch_text().contains("T-1"));
}

#[test]
fn a_change_of_the_switch_keeps_the_comments_of_the_file() {
    let world = World::new();
    world.write_switch(
        "# asked by ops\noff:\n  # slow here\n  - rust-format # see issue #12\n  - 'odd # id'\n",
    );
    world.hook(&["off", "turn-gate"]);
    world.hook(&["on", "turn-gate"]);
    let text = world.switch_text();
    for comment in [
        "# asked by ops\n",
        "# slow here\n",
        "# rust-format: see issue #12\n",
    ] {
        assert_eq!(text.matches(comment).count(), 1, "{comment}: {text}");
    }
    assert_eq!(text.matches("odd # id").count(), 1, "{text}");
}

#[test]
fn changes_of_the_switch_at_the_same_time_are_all_kept() {
    let world = World::new();
    let ids: Vec<String> = (0..12).map(|n| format!("hook-{n:02}")).collect();
    let children: Vec<_> = ids
        .iter()
        .map(|id| {
            let mut command = world.command(&["off", id]);
            command.stdout(Stdio::null()).stderr(Stdio::null());
            command.spawn().unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let text = world.switch_text();
    let lost: Vec<&String> = ids.iter().filter(|id| !text.contains(*id)).collect();
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn a_worker_cannot_use_the_switch() {
    let world = World::new();
    let worker = world.worker();
    for change in ["off", "on"] {
        let mut command = world.command(&[change, "all"]);
        command.env("HORCH_WORKER_ID", &worker);
        let refused = ran(command, "");
        assert_eq!(refused.code, 1, "{}", refused.out);
        assert!(
            refused
                .err
                .contains(&format!("horch hook {change} is for the orchestrator")),
            "{}",
            refused.err
        );
    }
    assert!(!world.switch_file().exists());
}

#[test]
fn a_switch_file_that_does_not_parse_is_refused_and_kept() {
    let world = World::new();
    world.write_switch("of: [note]\n");
    let off = world.hook(&["off", "note"]);
    assert_eq!(off.code, 1);
    assert!(off.err.contains("unknown field `of`"), "{}", off.err);
    assert_eq!(world.switch_text(), "of: [note]\n");
}

#[test]
fn the_switch_says_when_a_hook_stays_off_and_when_no_hook_has_the_id() {
    let world = World::new();
    world.hook(&["off", "all"]);
    let on = world.hook(&["on", "turn-gate"]);
    assert!(on.out.contains("turn-gate is still off"), "{}", on.out);
    let typo = world.hook(&["off", "turn-gat"]);
    assert_eq!(typo.code, 0);
    assert!(
        typo.err
            .contains("no built-in hook and no teammate has the id 'turn-gat'"),
        "{}",
        typo.err
    );
    let known = world.hook(&["off", "turn-gate"]);
    assert_eq!(known.err, "");
}

#[test]
fn a_report_pane_runs_its_hooks_and_no_other_hook_command() {
    let world = live_pane();
    let socket = world.path("report.sock");
    let ran_hook = world.turn_end(&[(report::ENV, &socket)]);
    assert_eq!(ran_hook.code, 0, "{}", ran_hook.err);
    assert_eq!(world.times_ran(), 1);
    let mut command = world.command(&["list"]);
    command.env(report::ENV, &socket);
    assert_eq!(ran(command, "").code, 1);
}

#[test]
fn a_hook_process_gets_the_scrubbed_environment() {
    let world = World::new();
    let script = format!("/usr/bin/env > '{}'", world.ran_file().display());
    world.pane_with_a_turn_end_hook(&script);
    let elsewhere = world.path("elsewhere");
    world.turn_end(&[("GIT_DIR", &elsewhere), ("KEPT", &elsewhere)]);
    let env = std::fs::read_to_string(world.ran_file()).unwrap();
    assert!(env.contains("KEPT="), "{env}");
    assert!(!env.contains("GIT_DIR="), "{env}");
}

#[test]
fn a_run_with_no_spec_file_allows_the_action() {
    let world = World::new();
    let ended = world.turn_end(&[]);
    assert_eq!((ended.code, ended.out.as_str()), (0, ""), "{}", ended.err);
    assert!(ended.err.contains("spec.json"), "{}", ended.err);
}

#[test]
fn list_of_a_teammate_prints_the_merged_hooks_and_the_level_of_each() {
    let world = World::new();
    world.write_roster();
    world.task_1_of("project", "r1");
    world.hook(&["off", "tickets-parse", "--task", "T-1"]);
    world.hook(&["off", "keep-landed-work"]);
    let list = world.hook(&["list", "--teammate", "tester"]);
    assert_eq!(
        list.out,
        "pre_finish  keep-landed-work  base  block  60 s  off\n\
         pre_finish  rust-format  teammate  warn  60 s  on\n\
         pre_finish  tickets-parse  teammate  warn  30 s  off for T-1 of run r1\n\
         post_check  check-ran-tests  base  warn  60 s  on\n",
        "{}",
        list.err
    );
    let unknown = world.hook(&["list", "--teammate", "nobody"]);
    assert_eq!(unknown.code, 1);
    assert!(unknown.err.contains("nobody"), "{}", unknown.err);
}

#[test]
fn list_prints_the_4_built_in_hooks() {
    let world = World::new();
    world.hook(&["off", "rust-format"]);
    let list = world.hook(&["list"]);
    let starts: Vec<String> = list
        .out
        .lines()
        .map(|line| line.split("  ").take(4).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        starts,
        [
            "turn-gate turn_end block on",
            "keep-landed-work pre_finish block on",
            "check-ran-tests post_check warn on",
            "rust-format pre_finish block off",
        ],
        "{}",
        list.err
    );
}

#[test]
fn list_runs_counts_each_outcome() {
    let world = live_pane();
    assert_eq!(world.hook(&["list", "--runs"]).out, "no hook runs\n");
    world.turn_end(&[]);
    world.turn_end(&[]);
    world.hook(&["off", "note"]);
    world.turn_end(&[]);
    let runs = world.hook(&["list", "--runs"]).out;
    assert!(
        runs.starts_with("note  pass 2  off 1  median ") && runs.ends_with(" ms\n"),
        "{runs}"
    );
}
