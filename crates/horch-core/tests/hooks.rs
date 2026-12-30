#![cfg(unix)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::execution::SessionMode;
use horch_core::harness::launch::{self, DiscoveryTarget, LaunchRequest};
use horch_core::harness::HarnessKind;
use horch_core::hooks::spec::{LaunchLevels, RunLimit, Session, Spec, TaskFile, TaskLevels};
use horch_core::hooks::{
    answer_native, run_event, run_ledger_event, HookInput, Host, Level, Verdict,
};
use horch_core::ids::SessionId;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::roster::hooks::{HookEvent, HookMap, HookTool};
use horch_core::roster::Roster;
use horch_core::runtime::{MapEnv, RuntimeContext};
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::workers::{self, NewWorker, Worker};
use horch_core::taskledger::Store;
use horch_core::telemetry::hook_runs::{read_all, HookOutcome, HookRun};
use serde_json::{json, Value};

use crate::warm::write_warmed;

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    host: Host,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("project")).unwrap();
        let host = Host {
            data_root: root.join("data"),
            state_root: root.join("state"),
            config_root: root.join("config"),
            ledger: root.join("ledger.sqlite3"),
            workdir: root.join("project"),
            codex: root.join("codex"),
            git: "git".into(),
            rustfmt: "rustfmt".into(),
            pane_check: None,
        };
        World {
            _tmp: tmp,
            root,
            host,
        }
    }

    fn session(&self, teammate: HookMap) -> Session {
        Session {
            spec: Spec {
                version: 1,
                harness: HarnessKind::Claude,
                persona: "opus".into(),
                role: "opus-1".into(),
                record_id: "rec-1".into(),
                worker_id: Some("w-1".into()),
                ledger: self.host.ledger.clone(),
                workdir: self.host.workdir.clone(),
                run_limit: RunLimit::Unlimited,
                levels: LaunchLevels {
                    base: HookMap::default(),
                    teammate,
                },
            },
            task: None,
        }
    }

    fn run(&self, event: HookEvent, session: &Session) -> Verdict {
        run_event(&self.host, event, session, &HookInput::default())
    }

    fn pre_finish(&self, entries: &[Value]) -> Verdict {
        self.run(
            HookEvent::PreFinish,
            &self.session(hooks("pre_finish", entries)),
        )
    }

    fn records(&self) -> Vec<HookRun> {
        read_all(&self.host.state_root).unwrap()
    }

    fn outcomes(&self) -> Vec<(String, HookOutcome)> {
        self.records()
            .into_iter()
            .map(|run| (run.hook, run.outcome))
            .collect()
    }

    fn write_session(&self, session: &Session) -> PathBuf {
        let folder = self.host.data_root.join("hooks/rec-1");
        std::fs::create_dir_all(&folder).unwrap();
        let spec = folder.join("spec.json");
        std::fs::write(&spec, serde_json::to_vec(&session.spec).unwrap()).unwrap();
        if let Some(task) = &session.task {
            task.write(&self.host.data_root, "rec-1").unwrap();
        }
        spec
    }

    fn path(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().into_owned()
    }
}

fn hooks(event: &str, entries: &[Value]) -> HookMap {
    serde_json::from_value(json!({ event: entries })).unwrap()
}

fn sh(id: &str, script: &str) -> Value {
    json!({"id": id, "run": ["/bin/sh", "-c", script], "on_fail": "block"})
}

fn task_file(levels: TaskLevels) -> TaskFile {
    TaskFile {
        version: 1,
        task_id: "task-1".into(),
        task: "T-7".into(),
        worker_id: "w-1".into(),
        run: "the-run".into(),
        worktree: None,
        run_branch: None,
        base_commit: None,
        levels,
    }
}

fn is_alive(pid: &str) -> bool {
    std::process::Command::new("/bin/kill")
        .args(["-0", pid.trim()])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[track_caller]
fn assert_ends(pid_file: &str) {
    let pid = std::fs::read_to_string(pid_file).unwrap();
    let limit = Instant::now() + Duration::from_secs(60);
    while is_alive(&pid) {
        assert!(Instant::now() < limit, "process {pid} still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn exit_0_passes_and_its_output_is_information() {
    let world = World::new();
    let verdict = world.pre_finish(&[sh("quiet", "exit 0"), sh("talks", "echo 2 files")]);
    assert_eq!(verdict.block, None);
    assert_eq!(verdict.messages, ["hook talks: 2 files"]);
    assert_eq!(
        world.outcomes(),
        [
            ("quiet".into(), HookOutcome::Pass),
            ("talks".into(), HookOutcome::Pass)
        ]
    );
}

#[test]
fn exit_2_blocks_with_the_output_as_the_reason_and_starts_no_later_hook() {
    let world = World::new();
    let later = world.path("later");
    let verdict = world.pre_finish(&[
        sh("stops", "echo 'a \u{1b}[31mbad file'; exit 2"),
        sh("later", &format!("touch '{later}'")),
    ]);
    let block = verdict.block.unwrap();
    assert_eq!(block.hook, "stops");
    assert_eq!(block.reason, "hook stops: a [31mbad file");
    assert!(!Path::new(&later).exists());
    assert_eq!(world.outcomes(), [("stops".into(), HookOutcome::Block)]);
}

#[test]
fn exit_2_of_a_hook_that_warns_does_not_block() {
    let world = World::new();
    let mut entry = sh("warns", "echo look; exit 2");
    entry["on_fail"] = json!("warn");
    let verdict = world.pre_finish(&[entry, sh("next", "echo ran")]);
    assert_eq!(verdict.block, None);
    assert_eq!(verdict.messages, ["hook warns: look", "hook next: ran"]);
    assert_eq!(world.outcomes()[0], ("warns".into(), HookOutcome::Warn));
}

#[test]
fn a_broken_hook_never_blocks_and_says_why() {
    let world = World::new();
    let missing = json!({"id": "missing", "run": ["/no/such $(x)"], "on_fail": "block"});
    let verdict = world.pre_finish(&[
        sh("exit-1", "echo ignored; exit 1"),
        sh("signal", "kill -9 $$"),
        missing,
    ]);
    assert_eq!(verdict.block, None);
    for (message, start) in verdict.messages.iter().zip([
        "hook exit-1: did not run: exit status: 1",
        "hook signal: did not run: signal: 9",
        "hook missing: did not run: horch cannot start '/no/such $(x)'",
    ]) {
        assert!(message.starts_with(start), "{message}");
    }
    assert_eq!(verdict.messages.len(), 3);
    let broken = |id: &str| (id.to_string(), HookOutcome::Error);
    assert_eq!(
        world.outcomes(),
        [broken("exit-1"), broken("signal"), broken("missing")]
    );
}

#[test]
fn a_hook_over_its_time_limit_is_stopped_with_its_children() {
    let world = World::new();
    let pid = world.path("pid");
    let mut entry = sh("slow", &format!("sleep 600 & echo $! > '{pid}'; wait"));
    entry["timeout_s"] = json!(30);
    let started = Instant::now();
    let verdict = world.pre_finish(&[entry]);
    assert!(started.elapsed() < Duration::from_secs(300));
    assert_eq!(verdict.block, None);
    assert_eq!(
        verdict.messages,
        ["hook slow: did not run: it did not end in 30.0 s and was stopped"]
    );
    assert_ends(&pid);
    assert!(world.records()[0].ms >= 30_000);
}

#[test]
fn a_child_that_outlives_its_hook_is_stopped_and_delays_nothing() {
    let world = World::new();
    let pid = world.path("pid");
    let script = format!("sleep 600 & echo $! > '{pid}'; echo done");
    let started = Instant::now();
    let verdict = world.pre_finish(&[sh("leaves", &script)]);
    assert!(started.elapsed() < Duration::from_secs(300));
    assert_eq!(verdict.messages, ["hook leaves: done"]);
    assert_ends(&pid);
}

#[test]
fn an_output_of_1_mb_does_not_stop_the_hook_and_is_cut() {
    let world = World::new();
    let script = "head -c 1000000 /dev/zero | tr '\\0' x; exit 2";
    let reason = world
        .pre_finish(&[sh("loud", script)])
        .block
        .unwrap()
        .reason;
    assert_eq!(reason, format!("hook loud: {}", "x".repeat(2000)));
}

#[test]
fn a_hostile_command_and_path_reach_the_hook_only_as_json_on_stdin() {
    let world = World::new();
    let (seen, argv, env) = (world.path("seen"), world.path("argv"), world.path("env"));
    let script = format!("cat > '{seen}'; printf '%s\\n' \"$0\" \"$@\" > '{argv}'; env > '{env}'");
    let command = "echo '; touch X #'; $(touch Y)";
    let path = "/w/a\n$(touch Z) ;b.rs";
    let input = HookInput {
        tool: Some(HookTool::Shell),
        command: Some(command.into()),
        paths: vec![path.into()],
        ..HookInput::default()
    };
    let session = world.session(hooks("pre_tool", &[sh("reads", &script)]));
    let verdict = run_event(&world.host, HookEvent::PreTool, &session, &input);
    assert_eq!(verdict, Verdict::default());
    let stdin: Value = serde_json::from_slice(&std::fs::read(&seen).unwrap()).unwrap();
    assert_eq!(
        stdin,
        json!({
            "version": 1, "event": "pre_tool", "hook": "reads",
            "persona": "opus", "role": "opus-1", "run": null, "task": null,
            "cwd": world.host.workdir,
            "tool": "shell", "command": command, "paths": [path],
        })
    );
    for place in [&argv, &env] {
        let text = std::fs::read_to_string(place).unwrap();
        assert!(!text.contains("touch"), "{text}");
    }
    let made = std::fs::read_dir(&world.host.workdir).unwrap().count();
    assert_eq!(made, 0, "a shell read the input");
    let logged = std::fs::read_dir(world.host.state_root.join("telemetry"))
        .unwrap()
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect::<String>();
    assert!(
        logged.contains("reads") && !logged.contains("touch"),
        "{logged}"
    );
}

#[test]
fn a_ledger_event_names_the_task_and_no_tool_and_runs_in_the_worktree() {
    let world = World::new();
    let worktree = world.root.join("worktree");
    std::fs::create_dir(&worktree).unwrap();
    let mut session = world.session(hooks("pre_finish", &[sh("reads", "cat; pwd")]));
    session.task = Some(TaskFile {
        worktree: Some(worktree.clone()),
        ..task_file(TaskLevels::default())
    });
    let said = world.run(HookEvent::PreFinish, &session).messages.remove(0);
    let (stdin, pwd) = said
        .strip_prefix("hook reads: ")
        .and_then(|said| said.split_once('}'))
        .unwrap();
    let stdin: BTreeMap<String, Value> = serde_json::from_str(&format!("{stdin}}}")).unwrap();
    assert_eq!(pwd, worktree.to_string_lossy());
    assert_eq!(stdin["task"], "T-7");
    assert_eq!(stdin["run"], "the-run");
    assert_eq!(stdin["cwd"], json!(worktree));
    assert!(["tool", "command", "paths"]
        .iter()
        .all(|key| !stdin.contains_key(*key)));
}

#[test]
fn a_phase_turns_off_a_hook_of_the_base_and_the_record_names_the_level() {
    let world = World::new();
    let mut session = world.session(hooks("pre_finish", &[sh("mine", "exit 0")]));
    session.spec.levels.base = hooks(
        "pre_finish",
        &[sh("dropped", "exit 2"), sh("kept", "exit 0")],
    );
    session.task = Some(task_file(TaskLevels {
        workflow: hooks("pre_finish", &[sh("kept", "exit 0"), sh("flow", "exit 0")]),
        phase: hooks(
            "pre_finish",
            &[json!({"id": "dropped", "skip": "not here"})],
        ),
    }));
    assert_eq!(
        world.run(HookEvent::PreFinish, &session),
        Verdict::default()
    );
    let records = world.records();
    let levels: Vec<_> = records.iter().map(|r| (r.hook.as_str(), r.level)).collect();
    assert_eq!(
        levels,
        [
            ("kept", Some(Level::Workflow)),
            ("mine", Some(Level::Teammate)),
            ("flow", Some(Level::Workflow)),
        ]
    );
    assert_eq!(records[0].task.as_deref(), Some("T-7"));
}

#[test]
fn a_pane_with_limits_refuses_the_run_hook_of_a_workflow() {
    let marker = |world: &World| world.path("marker");
    for (limit, event, runs) in [
        (RunLimit::BuiltinsOnly, HookEvent::PreFinish, false),
        (RunLimit::LedgerEventsOnly, HookEvent::TurnEnd, false),
        (RunLimit::LedgerEventsOnly, HookEvent::PreFinish, true),
    ] {
        let world = World::new();
        let script = format!("touch '{}'; exit 2", marker(&world));
        let mut session = world.session(HookMap::default());
        session.spec.run_limit = limit;
        session.task = Some(task_file(TaskLevels {
            workflow: hooks(event.as_str(), &[sh("flow", &script)]),
            phase: HookMap::default(),
        }));
        let verdict = world.run(event, &session);
        assert_eq!(Path::new(&marker(&world)).exists(), runs, "{limit:?}");
        assert_eq!(verdict.block.is_some(), runs, "{limit:?}");
        if !runs {
            assert!(verdict.messages[0].starts_with("hook flow: did not run: a "));
            assert_eq!(
                world.outcomes(),
                [("flow".into(), HookOutcome::Unsupported)]
            );
        }
    }
}

#[test]
fn a_run_hook_of_a_codex_pane_starts_in_the_codex_sandbox() {
    let world = World::new();
    let argv = world.path("argv");
    let fake = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nprintf '%s\\n' \"$@\" > '{argv}'\n\
         while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n"
    );
    write_warmed(&world.host.codex, &fake, &["warm"]);
    let mut session = world.session(hooks("turn_end", &[sh("inside", "echo $TMPDIR; exit 2")]));
    session.spec.harness = HarnessKind::Codex;
    session.spec.run_limit = RunLimit::CodexSandbox;
    let block = world.run(HookEvent::TurnEnd, &session).block.unwrap();
    assert_eq!(
        block.reason,
        format!("hook inside: {}", world.path("state/tmp/opus-1"))
    );
    let argv = std::fs::read_to_string(argv).unwrap();
    assert!(argv.starts_with("sandbox\n"), "{argv}");
    let dir = format!("-C\n{}\n--\n", world.host.workdir.display());
    assert!(argv.contains(&dir), "{argv}");
}

#[test]
fn a_run_hook_of_a_codex_pane_gives_codex_an_empty_home_and_removes_it_after() {
    let world = World::new();
    let seen = world.path("home-seen");
    let fake = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n\
         echo \"$CODEX_HOME holds=$(ls -A \"$CODEX_HOME\")\" > '{seen}'\n"
    );
    write_warmed(&world.host.codex, &fake, &["warm"]);
    let mut session = world.session(hooks("turn_end", &[sh("inside", "exit 0")]));
    session.spec.harness = HarnessKind::Codex;
    session.spec.run_limit = RunLimit::CodexSandbox;

    world.run(HookEvent::TurnEnd, &session);

    let seen = std::fs::read_to_string(seen).unwrap();
    let home = Path::new(seen.strip_suffix(" holds=\n").expect("an empty home"));
    assert!(home.starts_with(world.path("state-broker")), "{seen}");
    assert!(!home.exists(), "{seen}");
}

#[test]
fn a_turn_that_was_refused_1_time_ends_with_no_run_hook() {
    let world = World::new();
    Store::open(&world.host.ledger).unwrap();
    let turn_gate = json!({"use": "turn-gate"});
    let session = world.session(hooks("turn_end", &[sh("again", "exit 2"), turn_gate]));
    let second = HookInput {
        already_refused_stop: true,
        ..HookInput::default()
    };
    let verdict = run_event(&world.host, HookEvent::TurnEnd, &session, &second);
    assert_eq!(verdict.block, None);
    assert_eq!(world.outcomes(), [("turn-gate".into(), HookOutcome::Pass)]);
}

#[test]
fn a_switch_file_that_does_not_parse_turns_nothing_off_and_says_so_1_time() {
    let world = World::new();
    std::fs::create_dir_all(&world.host.config_root).unwrap();
    std::fs::write(world.host.config_root.join("hooks.yaml"), "off: {").unwrap();
    let verdict = world.pre_finish(&[sh("one", "exit 0"), sh("two", "echo no; exit 2")]);
    assert_eq!(verdict.block.unwrap().hook, "two");
    assert_eq!(verdict.messages.len(), 1);
    assert!(
        verdict.messages[0].starts_with("hook switch: no hook is off, because '"),
        "{:?}",
        verdict.messages
    );
}

#[test]
fn a_bad_spec_or_input_allows_the_action_and_is_recorded() {
    let world = World::new();
    let marker = world.path("marker");
    let mut session = world.session(hooks("turn_end", &[sh("h", &format!("touch '{marker}'"))]));
    let answer =
        |path: &Path, stdin: &[u8]| answer_native(&world.host, path, HookEvent::TurnEnd, stdin);

    let good: &[u8] = br#"{"stop_hook_active": false}"#;
    let spec = world.write_session(&session);
    assert_eq!(answer(&spec.with_file_name("absent.json"), good), None);
    let mut large = vec![b' '; 1024 * 1024];
    large.extend(good);
    assert_eq!(answer(&spec, &large), None);
    assert_eq!(answer(&spec, b"not json"), None);
    assert_eq!(answer(&spec, b"{}"), None);
    session.spec.version = 2;
    assert_eq!(answer(&world.write_session(&session), good), None);
    assert!(!Path::new(&marker).exists());
    let faults =
        ["spec", "input", "input", "input", "spec"].map(|id| (id.to_string(), HookOutcome::Error));
    assert_eq!(world.outcomes(), faults);

    session.spec.version = 1;
    answer(&world.write_session(&session), good);
    assert!(
        Path::new(&marker).exists(),
        "a good spec and input run the hook"
    );
}

#[test]
fn a_tool_with_an_unknown_name_is_recorded_and_its_hooks_still_run() {
    let world = World::new();
    let mut session = world.session(hooks("pre_tool", &[sh("guard", "echo no; exit 2")]));
    session.spec.harness = HarnessKind::Antigravity;
    let spec = world.write_session(&session);
    let call = br#"{"toolCall": {"name": "patch_file", "args": {}}}"#;
    let answer = answer_native(&world.host, &spec, HookEvent::PreTool, &call[..]).unwrap();
    assert!(answer.contains(r#""decision":"deny""#), "{answer}");
    assert_eq!(
        world.outcomes(),
        [
            ("unknown-tool:patch_file".into(), HookOutcome::Error),
            ("guard".into(), HookOutcome::Block),
        ]
    );
}

struct Launched {
    world: World,
    ctx: RuntimeContext,
}

impl Launched {
    fn new() -> Launched {
        let world = World::new();
        let home = world.root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let claude = world.root.join("claude");
        write_warmed(&claude, "#!/bin/sh\nexit 0\n", &[]);
        let ctx = RuntimeContext::from_env(
            &MapEnv::new(&world.host.workdir)
                .with("HOME", &home.to_string_lossy())
                .with("PATH", "/usr/bin:/bin")
                .with("HORCH_CLAUDE_BIN", &claude.to_string_lossy())
                .with("HORCH_CLAUDE_MANAGED_SETTINGS", &world.path("managed.json"))
                .with("HORCH_LEDGER_DB", &world.path("ledger.sqlite3"))
                .with("HORCH_STATE_DIR", &world.path("state"))
                .with("HORCH_DATA_DIR", &world.path("data")),
        )
        .unwrap();
        ExecutionStore::open_in(&ctx)
            .unwrap()
            .update(|records| {
                records.push(Record {
                    record_id: "rec-1".into(),
                    role: "opus-1".into(),
                    ..Record::default()
                });
                Ok(())
            })
            .unwrap();
        Launched { world, ctx }
    }

    fn resume(&self, worker_id: &str, teammate_hooks: HookMap, base_hooks: &HookMap) {
        let mut teammate = Roster::builtin().unwrap().require("opus").unwrap().clone();
        teammate.phase = None;
        teammate.skills.clear();
        teammate.available_skills.clear();
        teammate.operator_skills = None;
        teammate.hooks = teammate_hooks;
        let mailbox = Mailbox::under(self.world.root.join("mail"), "ws");
        let workdir = self.world.host.workdir.to_string_lossy().into_owned();
        let code = launch::run_flow(
            &self.ctx,
            LaunchRequest {
                role: "opus-1",
                teammate: &teammate,
                session: &SessionMode::Resume(SessionId::new("session-1").unwrap()),
                prompt: "p",
                model_override: None,
                exec_rules: &[],
                child_env: vec![("HORCH_WORKER_ID".into(), worker_id.into())],
                record: Some(DiscoveryTarget {
                    mailbox: &mailbox,
                    record_id: "rec-1",
                    workdir: &workdir,
                }),
                fleet_window: None,
                briefing_skill: None,
                group_worktrees: None,
                base_hooks: Some(base_hooks),
                attended: true,
            },
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
    }

    fn worker(&self, record_id: Option<&str>) -> Worker {
        let store = Store::open(&self.world.host.ledger).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..NewRun::default()
        };
        let run = runs::create(store.conn(), &self.world.host.workdir, &new).unwrap();
        let new = NewWorker {
            run_id: run.run_id,
            persona: "opus".into(),
            role: Some("opus-1".into()),
            harness: Some("claude".into()),
            legacy_record_id: record_id.map(str::to_string),
            ..NewWorker::default()
        };
        let id = workers::insert(store.conn(), &new).unwrap();
        workers::get(store.conn(), &id).unwrap()
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_resume_writes_a_private_spec_and_uses_no_hook_of_the_old_task() {
    let launched = Launched::new();
    let world = &launched.world;
    let old_task = task_file(TaskLevels {
        workflow: hooks("pre_finish", &[sh("old", "exit 2")]),
        phase: HookMap::default(),
    });
    old_task.write(&world.host.data_root, "rec-1").unwrap();
    let base = hooks("pre_finish", &[sh("base", "echo base")]);
    launched.resume("w-1", hooks("pre_finish", &[sh("own", "echo own")]), &base);

    let folder = world.host.data_root.join("hooks/rec-1");
    assert!(!folder.join("task.json").exists());
    assert_eq!(
        (mode(&folder), mode(&folder.join("spec.json"))),
        (0o700, 0o600)
    );

    let session = Session::of_worker(
        &world.host,
        &Roster::default(),
        &launched.worker(Some("rec-1")),
    )
    .unwrap()
    .unwrap();
    assert_eq!(session.spec.worker_id.as_deref(), Some("w-1"));
    assert_eq!(session.spec.ledger, world.host.ledger);
    let verdict = world.run(HookEvent::PreFinish, &session);
    assert_eq!(verdict.block, None);
    assert_eq!(verdict.messages, ["hook base: base", "hook own: own"]);
}

#[test]
fn a_task_file_of_another_worker_is_ignored() {
    let launched = Launched::new();
    let world = &launched.world;
    launched.resume("w-2", HookMap::default(), &HookMap::default());
    let mut task = task_file(TaskLevels::default());
    let worker = launched.worker(Some("rec-1"));
    let read = || {
        Session::of_worker(&world.host, &Roster::default(), &worker)
            .unwrap()
            .unwrap()
    };
    task.write(&world.host.data_root, "rec-1").unwrap();
    assert_eq!(read().task, None);
    task.worker_id = "w-2".into();
    task.write(&world.host.data_root, "rec-1").unwrap();
    assert_eq!(read().task, Some(task));
}

#[test]
fn a_finish_by_the_orchestrator_uses_the_hooks_of_the_worker() {
    let launched = Launched::new();
    let world = &launched.world;
    let of_worker = hooks("pre_finish", &[sh("of-worker", "echo worker; exit 2")]);
    launched.resume("w-1", of_worker, &HookMap::default());
    let orchestrator = MapEnv::new(&world.host.workdir)
        .with("HOME", &world.path("home"))
        .with("HORCH_RECORD_ID", "rec-orchestrator")
        .with("HORCH_WORKER_ID", "w-orchestrator")
        .with("HORCH_LEDGER_DB", &world.path("ledger.sqlite3"))
        .with("HORCH_STATE_DIR", &world.path("state"))
        .with("HORCH_DATA_DIR", &world.path("data"));
    let host = Host::from_context(&RuntimeContext::from_env(&orchestrator).unwrap());
    let worker = launched.worker(Some("rec-1"));
    let session = Session::of_worker(&host, &Roster::builtin().unwrap(), &worker)
        .unwrap()
        .unwrap();
    let verdict = run_event(&host, HookEvent::PreFinish, &session, &HookInput::default());
    assert_eq!(verdict.block.unwrap().hook, "of-worker");
    assert_eq!(world.records()[0].worker_id.as_deref(), Some("w-1"));
}

#[test]
fn a_worker_with_no_spec_file_gets_the_hooks_of_the_roster_of_today() {
    let launched = Launched::new();
    let world = &launched.world;
    let home = world.root.join("home");
    let mut roster = Roster::load_layered(Some(&home), None, None).unwrap();
    let mut opus = roster.require("opus").unwrap().clone();
    opus.hooks = hooks("pre_finish", &[sh("today", "exit 0")]);
    crate::common::insert_user_teammate(&mut roster, &home, opus);
    let worker = launched.worker(Some("rec-of-an-older-horch"));
    let session = Session::of_worker(&world.host, &roster, &worker)
        .unwrap()
        .unwrap();
    assert_eq!(session.spec.harness, HarnessKind::Claude);
    world.run(HookEvent::PreFinish, &session);
    let ran = world.records();
    let today = ran.iter().find(|run| run.hook == "today").unwrap();
    assert_eq!(today.level, Some(Level::Teammate));
    assert_eq!(today.worker_id.as_deref(), Some(worker.worker_id.as_str()));
}

#[test]
fn a_worker_whose_persona_is_not_in_the_roster_has_no_hook_and_no_error() {
    let verdict = event_of_a_worker_with_no_spec("gone");
    assert_eq!(verdict, (Verdict::default(), Vec::new()));
}

#[test]
fn a_worker_whose_teammate_file_does_not_parse_gets_the_error_of_that_file() {
    let (verdict, outcomes) = event_of_a_worker_with_no_spec("torn");
    assert_eq!(verdict.block, None);
    assert_eq!(verdict.messages.len(), 1);
    assert!(verdict.messages[0].contains("torn"), "{verdict:?}");
    assert_eq!(outcomes, [HookOutcome::Error]);
}

fn event_of_a_worker_with_no_spec(persona: &str) -> (Verdict, Vec<HookOutcome>) {
    let launched = Launched::new();
    let world = &launched.world;
    let teammates = world.root.join("teammates");
    std::fs::create_dir_all(&teammates).unwrap();
    std::fs::write(teammates.join("torn.md"), "no front matter").unwrap();
    let roster = Roster::load_layered(None, Some(&teammates), None).unwrap();
    let mut worker = launched.worker(Some("rec-of-an-older-horch"));
    worker.persona = Some(persona.into());
    let verdict = run_ledger_event(
        &world.host,
        &roster,
        HookEvent::PreFinish,
        &worker,
        task_file(TaskLevels::default()),
        &HookInput::default(),
    );
    let outcomes = world.records().iter().map(|run| run.outcome).collect();
    (verdict, outcomes)
}
