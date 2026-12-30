#![cfg(unix)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::process::{Command, Output};

use horch_core::messaging::mail::Mail;
use horch_core::runtime::process::make_executable;
use horch_core::taskledger::Store;
use horch_e2e::bin_dir;
use horch_e2e::harness::{fixtures, repo_root, wait_for, Harness, DEADLINE};

use crate::taskledger::support::{add_remote_and_gh, git_in};

const BOXED: &str = "---\nname: boxed\nbrief_description: Test-only boxed.\noffered: false\n\
     base: fleet-worker\nagent: claude\nmodel: opus\nsandbox: {}\n---\nTest-only teammate.\n";

const CONTROLLER: &str = "---\nname: ctl\nbrief_description: Test-only ctl.\noffered: false\n\
     base: fleet-worker\nagent: claude\nmodel: opus\nsandbox: {}\nspawn_only: [\"part\"]\n---\n\
     Test-only teammate.\n";

const PART: &str = "---\nname: part\nbrief_description: Test-only part.\noffered: false\n\
     base: report-worker\nagent: none\nmodel: none\nhorch_access: report\nsandbox: {}\n---\n\
     Test-only role.\n";

fn text(o: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        o.status,
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn ok(h: &Harness, args: &[&str]) -> String {
    let o = h.run(args);
    assert!(o.status.success(), "horch {args:?}: {}", text(&o));
    String::from_utf8(o.stdout).unwrap()
}

pub(crate) fn world(name: &str) -> Harness {
    world_with(name, &["--check", "true"])
}

fn world_with(name: &str, run_options: &[&str]) -> Harness {
    let h = fleet(name);
    queue_the_feature(&h, run_options);
    h
}

fn queue_the_feature(h: &Harness, run_options: &[&str]) {
    queue_the_feature_for(h, "boxed", run_options);
}

fn queue_the_feature_for(h: &Harness, teammate: &str, run_options: &[&str]) {
    let ticket = h.root.join("ticket.md");
    std::fs::write(&ticket, "# Feature\n").unwrap();
    let ticket = ticket.to_string_lossy().into_owned();
    let run = [&["ledger", "run", "new", "boxed-run"], run_options].concat();
    ok(h, &run);
    let add = ["ledger", "add", "--file", &ticket, "--primary", teammate];
    ok(h, &add);
}

fn fleet(name: &str) -> Harness {
    let mut h = Harness::new(name).with_git();
    std::fs::create_dir_all(h.root.join("ledger")).unwrap();
    let db = h.root.join("ledger/ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    h.set("HORCH_NO_WAKE", "1");
    h.set("HORCH_NO_WATCHDOG", "1");
    let quota = fixtures().join("quota/all-ok.json");
    h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
    h.set("HORCH_WORKSPACE_ID", "w1");
    let teammates = h.root.join("teammates");
    std::fs::create_dir_all(&teammates).unwrap();
    for (name, teammate) in [("boxed", BOXED), ("ctl", CONTROLLER), ("part", PART)] {
        std::fs::write(teammates.join(format!("{name}.md")), teammate).unwrap();
    }
    let debugger = repo_root().join("teammates/debugger.md");
    std::fs::copy(debugger, teammates.join("debugger.md")).unwrap();
    h.set("HORCH_TEAMMATES_DIR", teammates.to_string_lossy());
    let mut create = Command::new(h.bin.join("herdr"));
    h.seal(&mut create);
    let o = create
        .args(["workspace", "create", "--label", name])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", text(&o));
    h
}

const PANE: &str = "export HORCH_LEDGER_DB=/nonexistent/ledger.sqlite3\n\
     export HORCH_STATE_DIR=/nonexistent/state\n\
     export HORCH_WORKER_ID=another-worker\n\
     export HORCH_ROLE=orchestrator\n";

pub(crate) fn commands_in_a_pane(h: &Harness, commands: &[&str]) -> Vec<(String, String)> {
    commands_in_a_pane_of(h, "boxed", commands)
}

fn commands_in_a_pane_of(h: &Harness, teammate: &str, commands: &[&str]) -> Vec<(String, String)> {
    let out = h.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let steps = commands.iter().enumerate().map(|(at, command)| {
        let file = out.join(at.to_string());
        let file = file.display();
        format!("{command} > '{file}' 2>&1\necho $? > '{file}.code'\n")
    });
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *\" --settings \"*) ;; *) exec '{}' \"$@\";; esac\n{PANE}FILES='{}'\n{}",
        bin_dir().join("fake-claude").display(),
        h.project.display(),
        steps.collect::<String>()
    );
    h.write_bin("claude", script.as_bytes());
    let spawn = [
        "spawn",
        teammate,
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ];
    let pane = ok(h, &spawn);
    let mut launch = h.spawned_worker(&format!("{teammate}-1"));
    launch.env("HERDR_PANE_ID", pane.lines().last().unwrap().trim());
    let o = launch.output().unwrap();
    let read = |name: String| std::fs::read_to_string(out.join(name));
    let results = (0..commands.len()).map(|at| {
        let code = read(format!("{at}.code"))
            .unwrap_or_else(|e| panic!("{}: {e}: {}", commands[at], text(&o)));
        (code.trim().to_string(), read(at.to_string()).unwrap())
    });
    results.collect()
}

pub(crate) fn events(h: &Harness) -> Vec<(String, String)> {
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT kind, text FROM events ORDER BY event_id";
    let mut found = store.conn().prepare(sql).unwrap();
    let rows = found.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

pub(crate) fn recorded(events: &[(String, String)], kind: &str, part: &str) -> bool {
    events.iter().any(|(k, m)| k == kind && m.contains(part))
}

const BRIEFING: &[(&str, &str)] = &[
    ("horch ledger claim", "# Feature"),
    ("horch ledger progress 'milestone one'", ""),
    ("horch ledger step tdd see-red --note 'seen'", ""),
    ("{ horch ledger status; test $? = 1; }", "boxed"),
    ("horch ledger show T-1", "Feature"),
    ("horch ledger steps", ""),
    ("horch ledger events", "claimed"),
    (
        "horch ledger debug 'parser panics' --evidence \"$FILES/error.log\" --own src/a.rs",
        "",
    ),
    ("horch ledger pr-note \"$FILES/note.md\"", "recorded"),
    ("horch note 'a plain note'", ""),
    (
        "horch note --fact 'a project fact'",
        "Project fact recorded",
    ),
    ("horch tell orchestrator '[boxed-1] NOTE: hello'", ""),
    ("horch inbox", "boxed-1"),
    ("horch context", ""),
    ("horch skills read tdd", "Tdd"),
    ("horch skills search 'write a regression test'", "tdd"),
    ("horch skills path tdd", "tdd"),
];

#[test]
fn each_command_of_the_briefing_works_in_a_pane_that_cannot_open_the_ledger() {
    let h = world("pane-brief");
    std::fs::write(h.project.join("error.log"), "panicked at parse.rs:7\n").unwrap();
    let note = "## What changes\nA.\n\n## Why\nB.\n\n## Gotchas\nnone\n";
    std::fs::write(h.project.join("note.md"), note).unwrap();
    let commands: Vec<&str> = BRIEFING.iter().map(|(command, _)| *command).collect();

    let results = commands_in_a_pane(&h, &commands);

    for ((command, part), (code, out)) in BRIEFING.iter().zip(&results) {
        assert_eq!(code, "0", "{command}: {out}");
        assert!(out.contains(part), "{command}: {out}");
    }
    let events = events(&h);
    for (kind, part) in [
        ("claimed", "boxed-1"),
        ("progress", "milestone one"),
        ("note", "a plain note"),
        ("added", "parser panics"),
    ] {
        assert!(recorded(&events, kind, part), "{kind}: {events:?}");
    }
}

#[test]
fn a_pane_that_cannot_open_the_ledger_ends_its_task_with_done() {
    let h = world("pane-done");
    std::fs::write(h.project.join("report.md"), "# Report\n").unwrap();

    let results = commands_in_a_pane(
        &h,
        &[
            "horch ledger claim",
            "horch ledger done 'all is said' --unlanded 'a test' --output \"$FILES/report.md\"",
        ],
    );

    assert_eq!(results[1].0, "0", "{}", results[1].1);
    let events = events(&h);
    assert!(
        recorded(&events, "unlanded", "a test | all is said"),
        "{events:?}"
    );
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT evidence_path FROM run_files WHERE kind = 'report'";
    let copy: String = store.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "# Report\n");
}

#[test]
fn a_pane_that_cannot_open_the_ledger_hands_its_task_off() {
    let h = world("pane-hand");
    std::fs::write(h.project.join("next.md"), "# Next\nread a.rs\n").unwrap();

    let handoff = "horch ledger handoff \"$FILES/next.md\"";
    let results = commands_in_a_pane(&h, &["horch ledger claim", handoff]);

    assert_eq!(results[1].0, "0", "{}", results[1].1);
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT handoff_path FROM workers WHERE handoff_path IS NOT NULL";
    let copy: String = store.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    let copy = std::fs::read_to_string(copy).unwrap();
    assert_eq!(copy, "# Next\nread a.rs\n");
}

const SEND_A_BRIEF: &str = "horch spawn part --exact 'Read and follow /x/brief.md exactly.'";

#[test]
fn a_controller_spawns_the_roles_of_its_list_through_its_parent() {
    let h = fleet("pane-ctl");
    queue_the_feature_for(&h, "ctl", &["--check", "true"]);

    let another = "horch spawn boxed --exact";
    let results = commands_in_a_pane_of(&h, "ctl", &[SEND_A_BRIEF, another]);

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    let brief = h.state.join("herdr-orchestration-w1/part-1.brief.json");
    let brief: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(brief).unwrap()).unwrap();
    assert_eq!(brief["controller"], "ctl-1", "{brief}");
    assert_eq!(brief["task"], "Read and follow /x/brief.md exactly.");
    assert_ne!(results[1].0, "0", "{}", results[1].1);
    assert!(
        results[1].1.contains("may spawn only [part]"),
        "{}",
        results[1].1
    );
}

#[test]
fn a_pane_of_a_teammate_without_a_spawn_only_list_spawns_nothing() {
    let h = world("pane-nosp");

    let results = commands_in_a_pane(&h, &[SEND_A_BRIEF, "horch spawn part --exact"]);

    for (code, out) in &results {
        assert_ne!(code, "0", "{out}");
        assert!(out.contains("no spawn_only list"), "{out}");
    }
    let brief = h.state.join("herdr-orchestration-w1/part-1.brief.json");
    assert!(!brief.exists());
}

#[test]
fn a_pane_outside_every_run_sends_mail_and_ends_but_has_no_ledger_task() {
    let h = fleet("pane-norun");
    let prompt = "{ for word; do printf '%s\\n' \"$word\"; done; }";

    let results = commands_in_a_pane(
        &h,
        &[
            prompt,
            "horch note 'a plain note'",
            "horch tell orchestrator '[boxed-1] NOTE: hello'",
            "horch inbox",
            "horch ledger progress 'milestone one'",
            "horch ledger commit -m 'Add it' -- a.txt",
            "horch done 'all is said'",
        ],
    );

    for at in [0, 1, 2, 3, 6] {
        assert_eq!(results[at].0, "0", "{at}: {}", results[at].1);
    }
    assert!(
        results[0].1.contains("This pane has no ledger task"),
        "{}",
        results[0].1
    );
    for at in [4, 5] {
        assert_ne!(results[at].0, "0", "{at}: {}", results[at].1);
    }
    assert!(
        results[5].1.contains("no task in the ledger"),
        "{}",
        results[5].1
    );
}

fn own_git(h: &Harness, marker: &Path) -> String {
    let own = h.root.join("own");
    std::fs::create_dir(&own).unwrap();
    std::fs::write(own.join("a.txt"), "a\n").unwrap();
    let program = h.root.join("program");
    let script = format!("#!/bin/sh\necho ran >> '{}'\n", marker.display());
    std::fs::write(&program, script).unwrap();
    make_executable(&program).unwrap();
    let program = program.to_string_lossy();
    for args in [
        &["init", "--quiet"][..],
        &["add", "a.txt"],
        &["config", "filter.own.clean", &program],
        &["config", "core.fsmonitor", &program],
    ] {
        let o = h.git_cmd(args).current_dir(&own).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", text(&o));
    }
    format!(
        "{{ echo 'gitdir: {}' > .git && echo 'a.txt filter=own' > .gitattributes && echo bb > a.txt; }}",
        own.join(".git").display()
    )
}

#[test]
fn a_command_of_the_pane_starts_no_program_of_its_worktree() {
    let h = world("pane-own");
    let marker = h.root.join("marker");
    let own_git = own_git(&h, &marker);
    let mut commands = vec!["horch ledger claim", &own_git, "pwd"];
    commands.extend(BRIEFING.iter().map(|(command, _)| *command));
    commands.push("horch ledger done 'all is said' --unlanded 'a test'");

    let results = commands_in_a_pane(&h, &commands);

    assert_eq!(results[1].0, "0", "{}", results[1].1);
    let ran = std::fs::read_to_string(&marker);
    assert!(ran.is_err(), "{ran:?}: {results:?}");
    let status = ["-C", results[2].1.trim(), "status"];
    let o = h.git_cmd(&status).output().unwrap();
    assert!(marker.exists(), "the stand-in never ran: {}", text(&o));
}

const WORK: [&str; 3] = [
    "horch ledger claim",
    "{ echo work > worker.txt; }",
    "horch ledger commit -m 'Add the work' -- worker.txt",
];

fn finish_world(name: &str, check: &str) -> Harness {
    world_with(name, &["--steps", "check,land", "--check", check])
}

fn after(work: &[&str], mut results: Vec<(String, String)>) -> Vec<(String, String)> {
    let rest = results.split_off(work.len());
    for (command, (code, out)) in work.iter().zip(&results) {
        assert_eq!(code, "0", "{command}: {out}");
    }
    rest
}

fn work_then(h: &Harness, commands: &[&str]) -> Vec<(String, String)> {
    after(&WORK, commands_in_a_pane(h, &[&WORK, commands].concat()))
}

fn wait_for_the_commands(h: &Harness, count: usize) {
    for at in 0..count {
        let code = h.root.join("out").join(format!("{at}.code"));
        wait_for(&format!("the end of pane command {at}"), || {
            code.exists().then_some(())
        });
    }
}

fn finish_mail(state: &Path) -> String {
    wait_for("the mail of the finish", || {
        let mail = Mail::to_role(state, "w1", "boxed-1").pending().ok()?;
        let mut texts = mail.into_iter().map(|m| m.text);
        texts.find(|text| text.starts_with("[horch] NOTE: ") && text.contains("finish"))
    })
}

pub(crate) fn until(file: &Path) -> String {
    let tries = DEADLINE.as_millis() / 100;
    format!(
        "n=0; until test -f '{}'; do test $n -lt {tries} || exit 1; n=$((n+1)); /bin/sleep 0.1; done",
        file.display()
    )
}

fn finish_in_an_open_pane(
    h: &Harness,
    commands: &[&str],
    meanwhile: impl FnOnce() + Send,
) -> (Vec<(String, String)>, String) {
    let (results, mail) = in_an_open_pane(h, &[&WORK, commands].concat(), meanwhile);
    (after(&WORK, results), mail)
}

fn in_an_open_pane(
    h: &Harness,
    commands: &[&str],
    meanwhile: impl FnOnce() + Send,
) -> (Vec<(String, String)>, String) {
    let end = h.root.join("end");
    let hold = until(&end);
    let state = h.state.clone();
    std::thread::scope(|scope| {
        let mail = scope.spawn(|| {
            meanwhile();
            wait_for_the_commands(h, commands.len());
            let mail = finish_mail(&state);
            std::fs::write(&end, "").unwrap();
            mail
        });
        let results = commands_in_a_pane(h, &[commands, &[&hold]].concat());
        (results, mail.join().unwrap())
    })
}

fn landed_file(h: &Harness) -> Option<String> {
    let args = ["show", "fleet/boxed-run:worker.txt"];
    let mut show = h.git_cmd(&args);
    let o = show.current_dir(&h.project).output().unwrap();
    o.status
        .success()
        .then(|| String::from_utf8(o.stdout).unwrap())
}

fn remove_the_sockets(h: &Harness) {
    let mut folder = h.state.file_name().unwrap().to_os_string();
    folder.push("-broker");
    let folder = std::fs::read_dir(h.state.with_file_name(folder)).unwrap();
    let paths = folder.map(|entry| entry.unwrap().path());
    let sockets: Vec<_> = paths
        .filter(|path| path.extension().is_some_and(|e| e == "sock"))
        .collect();
    assert_eq!(sockets.len(), 1, "{sockets:?}");
    std::fs::remove_file(&sockets[0]).unwrap();
}

#[test]
fn a_finish_goes_on_without_the_socket_of_its_pane_and_mails_the_result() {
    let gate = tempfile::tempdir().unwrap();
    let go = gate.path().join("go");
    let h = finish_world("pane-fin", &until(&go));
    let commands = ["horch ledger finish"; 2];

    let (results, mail) = finish_in_an_open_pane(&h, &commands, || {
        wait_for_the_commands(&h, WORK.len() + commands.len());
        assert_eq!(landed_file(&h), None, "the check still runs");
        remove_the_sockets(&h);
        std::fs::write(&go, "").unwrap();
    });

    let (first, second) = (&results[0], &results[1]);
    assert_eq!(first.0, "0", "{}", first.1);
    assert!(first.1.contains("finish runs (PID "), "{}", first.1);
    assert_eq!(first, second, "a second request starts no second finish");
    assert!(mail.contains("every finish step passed"), "{mail}");
    assert_eq!(landed_file(&h).as_deref(), Some("work\n"));
}

fn finish_lands_after(name: &str, meanwhile: &str, kind: &str, part: &str) {
    let gate = tempfile::tempdir().unwrap();
    let go = gate.path().join("go");
    let h = finish_world(name, &until(&go));
    std::fs::write(h.project.join("next.md"), "# Next\nread a.rs\n").unwrap();

    let commands = ["horch ledger finish", meanwhile];
    let (results, mail) = finish_in_an_open_pane(&h, &commands, || {
        wait_for_the_commands(&h, WORK.len() + commands.len());
        assert_eq!(landed_file(&h), None, "the check still runs");
        std::fs::write(&go, "").unwrap();
    });

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    assert_eq!(results[1].0, "0", "{}", results[1].1);
    let events = events(&h);
    assert!(recorded(&events, kind, part), "{events:?}");
    assert!(mail.contains("every finish step passed"), "{mail}");
    assert_eq!(landed_file(&h).as_deref(), Some("work\n"));
}

#[test]
fn a_finish_of_a_pane_that_waits_goes_on_and_lands() {
    let wait = "horch ledger progress 'waiting: the finish'";
    finish_lands_after("pane-wait", wait, "progress", "waiting: the finish");
}

#[test]
fn a_finish_of_a_pane_that_compacts_goes_on_and_lands() {
    let ready = "horch tell orchestrator \"[boxed-1] NOTE: COMPACT-READY $FILES/next.md\"";
    finish_lands_after("pane-comp", ready, "note", "Compaction 1 of boxed-1 ready");
}

fn git_that_waits_in_the_finish(h: &Harness, waits: &Path, go: &Path) -> String {
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
         case \"$(/bin/ps -o args= -p $PPID)\" in *--run-steps*) : > '{}'; {};; esac\n\
         exec '{}' \"$@\"\n",
        waits.display(),
        until(go),
        h.git_bin().unwrap().display()
    );
    let git = h.write_warmed("git-that-waits", script.as_bytes());
    git.to_string_lossy().into_owned()
}

fn task_status(h: &Harness) -> String {
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT status FROM tasks";
    store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

fn wait_until_the_check_runs(h: &Harness) {
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT count(*) FROM task_steps WHERE name = 'check' AND status = 'running'";
    wait_for("the check of the finish", || {
        let running: i64 = store.conn().query_row(sql, [], |r| r.get(0)).unwrap();
        (running == 1).then_some(())
    });
}

fn assert_tells_the_worker_to_stop(mail: &str) {
    let advice = "T-1 is no longer this worker's (queued); stop work and end your turn";
    assert!(mail.contains(advice), "{mail}");
    for other in ["horch ledger finish", "horch done"] {
        assert!(!mail.contains(other), "{mail}");
    }
}

#[test]
fn a_finish_that_starts_after_its_pane_ended_mails_its_result_and_lands_nothing() {
    let mut h = finish_world("pane-end", "true");
    let (waits, go) = (h.root.join("waits"), h.root.join("go"));
    let git = git_that_waits_in_the_finish(&h, &waits, &go);
    h.set("HORCH_GIT_BIN", git);

    let results = work_then(&h, &["horch ledger finish", &until(&waits)]);
    assert_eq!(task_status(&h), "queued");
    std::fs::write(&go, "").unwrap();

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    let mail = finish_mail(&h.state);
    assert_tells_the_worker_to_stop(&mail);
    assert_eq!(landed_file(&h), None);
}

#[test]
fn a_finish_whose_pane_ends_during_its_check_mails_its_result_and_lands_nothing() {
    let gate = tempfile::tempdir().unwrap();
    let go = gate.path().join("go");
    let h = finish_world("pane-mid", &until(&go));
    let checks = h.root.join("checks");

    let results = std::thread::scope(|scope| {
        scope.spawn(|| {
            wait_until_the_check_runs(&h);
            std::fs::write(&checks, "").unwrap();
        });
        work_then(&h, &["horch ledger finish", &until(&checks)])
    });
    assert_eq!(task_status(&h), "queued");
    std::fs::write(&go, "").unwrap();

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    let mail = finish_mail(&h.state);
    assert!(mail.contains("check passed, land failed"), "{mail}");
    assert_tells_the_worker_to_stop(&mail);
    assert_eq!(landed_file(&h), None);
}

#[test]
fn a_finish_in_the_parent_pushes_the_run_branch_and_opens_the_pull_request() {
    let mut h = fleet("pane-pr");
    add_remote_and_gh(&mut h, "fleet/boxed-run");
    queue_the_feature(&h, &["--steps", "check,land,pr", "--check", "true"]);
    let note = "## What changes\nA.\n\n## Why\nB.\n\n## Gotchas\nnone\n";
    std::fs::write(h.project.join("note.md"), note).unwrap();
    let pr_note = "horch ledger pr-note \"$FILES/note.md\"";

    let (results, mail) = finish_in_an_open_pane(&h, &[pr_note, "horch ledger finish"], || {});

    assert_eq!(results[1].0, "0", "{}", results[1].1);
    assert!(mail.contains("every finish step passed"), "{mail}");
    let show = ["show", "fleet/boxed-run:worker.txt"];
    assert_eq!(git_in(&h, &h.root.join("remote.git"), &show), "work");
    let calls = std::fs::read_to_string(h.root.join("gh/calls")).unwrap();
    assert!(calls.contains("pr create "), "{calls}");
    let body = std::fs::read_to_string(h.root.join("gh/body")).unwrap();
    assert!(body.contains("<!-- horch:task T-1 -->"), "{body}");
}

fn queue_a_group_of_2(h: &Harness) {
    let tickets = h.root.join("tickets");
    std::fs::create_dir(&tickets).unwrap();
    let map = "# Map\n\n| # | Title | Blocked by | Wave |\n|---|---|---|---|\n\
         | 01 | [A](worker.md) | | 1 |\n| 02 | [B](sibling.md) | | 1 |\n";
    std::fs::write(tickets.join("MAP.md"), map).unwrap();
    for name in ["worker", "sibling"] {
        let ticket = format!(
            "# Write {name}\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `boxed`\n\
             **Kind:** feature\n**Category:** rust\n**Check:** `test -f worker.txt`\n\
             **Own:** `{name}.txt`\n**Worktree:** pair\n\n## Goal\n\nWrite {name}.\n"
        );
        std::fs::write(tickets.join(format!("{name}.md")), ticket).unwrap();
    }
    let new = ["ledger", "run", "new", "boxed-run", "--steps", "check,land"];
    ok(h, &new);
    let map = tickets.join("MAP.md");
    ok(h, &["ledger", "add-map", &map.to_string_lossy()]);
}

const JOIN: &str = "{ set -- $(horch ledger worktree new pair); cd \"$2\" && pwd; }";

#[test]
fn the_finish_of_the_last_member_in_the_parent_lands_the_group() {
    let h = fleet("pane-group");
    queue_a_group_of_2(&h);
    let cancelled = h.root.join("cancelled");
    let wait = until(&cancelled);
    let work = [WORK[0], JOIN, WORK[1], WORK[2], &wait];
    let commands = [&work[..], &["horch ledger finish"]].concat();

    let (results, mail) = in_an_open_pane(&h, &commands, || {
        wait_for_the_commands(&h, work.len() - 1);
        ok(&h, &["ledger", "cancel", "T-2", "not needed"]);
        std::fs::write(&cancelled, "").unwrap();
    });

    assert!(results[1].1.trim().ends_with("/G-pair"), "{results:?}");
    let finish = &after(&work, results)[0];
    assert_eq!(finish.0, "0", "{}", finish.1);
    assert!(mail.contains("land passed"), "{mail}");
    assert_eq!(landed_file(&h).as_deref(), Some("work\n"));
}

#[cfg(target_os = "macos")]
#[test]
fn the_check_of_a_finish_in_the_parent_writes_only_what_the_pane_may_write() {
    let tmp = tempfile::tempdir().unwrap();
    let outside = tmp.path().canonicalize().unwrap().join("outside.txt");
    let check = format!("echo in > inside.txt && echo out > '{}'", outside.display());
    let h = finish_world("pane-chk", &check);

    let (results, mail) = finish_in_an_open_pane(&h, &["horch ledger finish"], || {});

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    assert!(mail.contains("failed in the codex sandbox"), "{mail}");
    assert!(mail.contains("folders that its pane may write"), "{mail}");
    assert!(!outside.exists());
    assert_eq!(landed_file(&h), None);
    let codex = h.calls_of("codex");
    let check = codex.iter().find(|call| call["argv"][0] == "sandbox");
    let argv = check.unwrap()["argv"].as_array().unwrap();
    assert!(argv.iter().any(|arg| arg == "pane-check"), "{argv:?}");
}

#[test]
fn a_finish_without_codex_runs_no_check_and_says_what_is_missing() {
    let marker = tempfile::tempdir().unwrap();
    let ran = marker.path().join("ran");
    let mut h = finish_world("pane-nocx", &format!("echo x > '{}'", ran.display()));
    h.set("HORCH_CODEX_BIN", "/nonexistent/codex");

    let (results, mail) = finish_in_an_open_pane(&h, &["horch ledger finish"], || {});

    assert_eq!(results[0].0, "0", "{}", results[0].1);
    assert!(mail.contains("/nonexistent/codex does not start"), "{mail}");
    assert!(!ran.exists());
    assert_eq!(landed_file(&h), None);
}

#[test]
fn a_finish_of_the_pane_starts_no_program_of_its_worktree() {
    let h = finish_world("pane-fown", "true");
    let marker = h.root.join("marker");
    let own_git = own_git(&h, &marker);

    let (results, mail) = finish_in_an_open_pane(&h, &[&own_git, "horch ledger finish"], || {});

    assert_eq!(results[1].0, "0", "{}", results[1].1);
    assert!(mail.contains("does not point at"), "{mail}");
    let ran = std::fs::read_to_string(&marker);
    assert!(ran.is_err(), "{ran:?}: {mail}");
    assert_eq!(landed_file(&h), None);
}

#[test]
fn a_file_over_the_limit_is_refused_before_it_is_sent() {
    let h = world("pane-big");
    let note = h.root.join("note.md");
    std::fs::write(&note, "a".repeat(1024 * 1024 + 1)).unwrap();
    let mut pr_note = h.horch(&["ledger", "pr-note", &note.to_string_lossy()]);
    let o = pr_note
        .env("HORCH_BROKER_SOCKET", "/nonexistent/r1.sock")
        .output()
        .unwrap();

    assert!(!o.status.success(), "{}", text(&o));
    let why = String::from_utf8_lossy(&o.stderr);
    assert!(
        why.contains("has 1048577 bytes, and the limit is 1048576 bytes"),
        "{why}"
    );
    assert!(!why.contains("the parent process of this pane"), "{why}");
}

fn older_parent(socket: &Path) -> std::thread::JoinHandle<String> {
    let listener = UnixListener::bind(socket).unwrap();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let why = "not a broker request (unknown variant `horch`, expected one of `commit`)";
        let refusal = serde_json::json!({"ok": false, "error": why});
        writeln!(stream, "{refusal}").unwrap();
        line
    })
}

#[test]
fn a_pane_with_an_older_parent_runs_its_command_itself() {
    let h = world("pane-older");
    let worker = ok(&h, &["ledger", "worker", "new", "--persona", "boxed"]);
    let as_worker = |args: &[&str], socket: Option<&Path>| {
        let mut command = h.horch(args);
        command.env("HORCH_WORKER_ID", worker.trim());
        command.envs(socket.map(|socket| ("HORCH_BROKER_SOCKET", socket)));
        let o = command.output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", text(&o));
    };
    as_worker(&["ledger", "claim"], None);
    let folder = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let socket = folder.path().join("r1.sock");
    let parent = older_parent(&socket);

    as_worker(&["ledger", "progress", "milestone one"], Some(&socket));

    let asked = parent.join().unwrap();
    assert!(asked.contains("\"verb\":\"horch\""), "{asked}");
    assert!(recorded(&events(&h), "progress", "milestone one"));
}

#[test]
fn a_pane_without_its_parent_runs_nothing_and_says_so() {
    let h = world("pane-alone");
    let mut progress = h.horch(&["ledger", "progress", "x"]);
    let o = progress
        .env("HORCH_BROKER_SOCKET", "/nonexistent/r1.sock")
        .output()
        .unwrap();

    assert!(!o.status.success(), "{}", text(&o));
    let why = String::from_utf8_lossy(&o.stderr);
    assert!(why.contains("the parent process of this pane"), "{why}");
    assert!(why.contains("nothing ran"), "{why}");
    assert!(!recorded(&events(&h), "progress", "x"));
}
