#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output};

use horch_core::runtime::process::make_executable;
use horch_core::taskledger::Store;
use horch_e2e::bin_dir;
use horch_e2e::harness::{fixtures, repo_root, Harness};

const BOXED: &str = "---\nname: boxed\nbrief_description: Test-only boxed.\noffered: false\n\
     base: fleet-worker\nagent: claude\nmodel: opus\nsandbox: {}\n---\nTest-only teammate.\n";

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

fn world(name: &str) -> Harness {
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
    std::fs::write(teammates.join("boxed.md"), BOXED).unwrap();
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
    let ticket = h.root.join("ticket.md");
    std::fs::write(&ticket, "# Feature\n").unwrap();
    let ticket = ticket.to_string_lossy().into_owned();
    ok(
        &h,
        &["ledger", "run", "new", "boxed-run", "--check", "true"],
    );
    let add = ["ledger", "add", "--file", &ticket, "--primary", "boxed"];
    ok(&h, &add);
    h
}

const PANE: &str = "export HORCH_LEDGER_DB=/nonexistent/ledger.sqlite3\n\
     export HORCH_STATE_DIR=/nonexistent/state\n\
     export HORCH_WORKER_ID=another-worker\n\
     export HORCH_ROLE=orchestrator\n";

fn commands_in_a_pane(h: &Harness, commands: &[&str]) -> Vec<(String, String)> {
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
        "boxed",
        "--exact",
        "--from-pane",
        "w1:p1",
        "--no-tile",
    ];
    let pane = ok(h, &spawn);
    let mut launch = h.spawned_worker("boxed-1");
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

fn events(h: &Harness) -> Vec<(String, String)> {
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let sql = "SELECT kind, text FROM events ORDER BY event_id";
    let mut found = store.conn().prepare(sql).unwrap();
    let rows = found.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn recorded(events: &[(String, String)], kind: &str, part: &str) -> bool {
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
