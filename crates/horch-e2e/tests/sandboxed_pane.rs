#![cfg(target_os = "macos")]

use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use horch_core::taskledger::{runs, tasks, Store};
use horch_e2e::harness::{wait_for, Harness};
use serde_json::Value;

use crate::pane_commands::{commands_in_a_pane, events, recorded, until, world};

const SETTINGS: &str = "{ while test \"$1\" != --settings; do shift; done; printf '%s' \"$2\"; }";

const CONNECT: &str = "IO::Socket::UNIX->new(Peer => $ARGV[0]) or exit 1";

fn paths(settings: &Value, pointer: &str, form: &str) -> String {
    let listed = settings.pointer(pointer).and_then(Value::as_array);
    let paths = listed.into_iter().flatten().map(|path| {
        let path = Path::new(path.as_str().unwrap());
        let parent = path.parent().and_then(|dir| dir.canonicalize().ok());
        let real = parent.map(|dir| dir.join(path.file_name().unwrap()));
        real.unwrap_or_else(|| path.to_path_buf())
    });
    paths
        .map(|path| format!("({form} {:?})", path.to_string_lossy()))
        .collect()
}

fn profile(settings: &Value, project: &Path) -> String {
    let project = project.canonicalize().unwrap();
    let writes = paths(settings, "/sandbox/filesystem/allowWrite", "subpath");
    let closed = paths(settings, "/sandbox/filesystem/denyWrite", "subpath");
    let sockets = paths(settings, "/sandbox/network/allowUnixSockets", "literal");
    format!(
        "(version 1)(allow default)(deny file-write*)\
         (allow file-write* (subpath \"/dev\")(subpath {project:?}){writes})\
         (deny file-write* {closed})\
         (deny network-outbound (remote unix-socket))\
         (allow network-outbound {sockets})"
    )
}

fn in_the_sandbox_of_the_pane(h: &Harness, commands: &[&str]) -> Vec<(String, String)> {
    let rules = h.root.join("rules.sb");
    let boxed = commands
        .iter()
        .map(|command| format!("/usr/bin/sandbox-exec -f '{}' {command}", rules.display()));
    let mut all = vec![SETTINGS.to_string(), until(&rules)];
    all.extend(boxed);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut results = std::thread::scope(|scope| {
        scope.spawn(|| {
            let printed = h.root.join("out/0");
            let done = h.root.join("out/0.code");
            wait_for("the launch settings", || done.exists().then_some(()));
            let settings = std::fs::read_to_string(printed).unwrap();
            let settings: Value = serde_json::from_str(&settings).unwrap();
            let draft = h.root.join("rules.draft");
            std::fs::write(&draft, profile(&settings, &h.project)).unwrap();
            std::fs::rename(&draft, &rules).unwrap();
        });
        commands_in_a_pane(h, &all)
    });
    results.split_off(2)
}

fn touch(path: &Path) -> String {
    format!("/usr/bin/touch '{}'", path.display())
}

fn connect(socket: &Path) -> String {
    let socket = socket.display();
    format!("/usr/bin/perl -MIO::Socket::UNIX -e '{CONNECT}' '{socket}'")
}

fn broker_folder(h: &Harness) -> PathBuf {
    let mut name = h.state.file_name().unwrap().to_os_string();
    name.push("-broker");
    h.state.with_file_name(name)
}

#[test]
fn a_sandboxed_pane_writes_no_folder_of_horch_and_no_git_folder() {
    let h = world("box-write");
    let worktrees = h.project.join(".worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    let closed = [
        h.root.join("ledger/x"),
        h.root.join("ledger/ledger.sqlite3-x"),
        h.state.join("x"),
        h.state.join("herdr-orchestration-w1/x"),
        h.state.join("skill-bundles/x"),
        h.project.join(".git/x"),
        worktrees.join("x"),
        broker_folder(&h).join("x"),
    ];
    let open = [
        h.project.join("x"),
        h.state.join("handoffs/w1/boxed-1-whats-next.md"),
    ];
    let commands: Vec<String> = closed.iter().chain(&open).map(|p| touch(p)).collect();
    let commands: Vec<&str> = commands.iter().map(String::as_str).collect();

    let results = in_the_sandbox_of_the_pane(&h, &commands);

    let (refused, written) = results.split_at(closed.len());
    for (path, (code, out)) in closed.iter().zip(refused) {
        assert_ne!(code, "0", "{}: {out}", path.display());
        assert!(out.contains("Operation not permitted"), "{out}");
        assert!(!path.exists(), "{}", path.display());
    }
    for (path, (code, out)) in open.iter().zip(written) {
        assert_eq!(code, "0", "{}: {out}", path.display());
        assert!(path.exists(), "{}", path.display());
    }
}

#[test]
fn a_sandboxed_pane_connects_to_no_host_socket_and_to_no_socket_of_the_state_root() {
    let mut h = world("box-sock");
    let host = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
    let host = host.path().join("host.sock");
    h.set("HERDR_SOCKET_PATH", host.to_string_lossy());
    let of_state = h.state.join("s.sock");
    std::fs::create_dir_all(&h.state).unwrap();
    let sockets = [&host, &of_state];
    let _listeners = sockets.map(|socket| UnixListener::bind(socket).unwrap());
    let commands = sockets.map(|socket| connect(socket));
    for command in &commands {
        let open = Command::new("/bin/sh").args(["-c", command]).status();
        assert!(open.unwrap().success(), "outside the sandbox: {command}");
    }

    let commands = commands.each_ref().map(String::as_str);
    let results = in_the_sandbox_of_the_pane(&h, &commands);

    for (command, (code, out)) in commands.iter().zip(&results) {
        assert_eq!(code, "1", "{command}: {out}");
    }
}

#[test]
fn the_ledger_commands_of_a_sandboxed_pane_work_through_its_parent() {
    let h = world("box-horch");
    std::fs::write(h.project.join("error.log"), "panicked at parse.rs:7\n").unwrap();
    let commands = [
        "horch ledger claim",
        "horch ledger progress 'milestone one'",
        "horch ledger debug 'parser panics' --evidence \"$FILES/error.log\"",
        "horch tell orchestrator '[boxed-1] NOTE: hello'",
    ];

    let results = in_the_sandbox_of_the_pane(&h, &commands);

    for (command, (code, out)) in commands.iter().zip(&results) {
        assert_eq!(code, "0", "{command}: {out}");
    }
    let events = events(&h);
    assert!(recorded(&events, "claimed", "boxed-1"), "{events:?}");
    assert!(recorded(&events, "progress", "milestone one"), "{events:?}");
    let store = Store::open(&h.root.join("ledger/ledger.sqlite3")).unwrap();
    let run = runs::active_in(store.conn(), "w1").unwrap().remove(0);
    let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
    assert_eq!(queued.len(), 2);
    assert_eq!(queued[1].primary_persona.as_deref(), Some("debugger"));
    assert_eq!(queued[1].parent_task_id.as_ref(), Some(&queued[0].task_id));
}
