#![cfg(unix)]

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_core::clock;
use horch_core::clock::civil::TimeDelta;
use horch_core::taskledger::Store;
use horch_e2e::harness::Harness;
use serde_json::Value;

use crate::mail_courier::{idle_orchestrator, REFUSED_HERDR};

const NO_APP_HERDR: &str = "#!/bin/sh\n\
     [ \"$1\" = warm ] && exit 0\n\
     echo 'Error: the app is not open' >&2\n\
     exit 1\n";

const REFUSED_HC: &str = "#!/bin/sh\n\
     [ \"$1\" = warm ] && exit 0\n\
     echo '{\"error\":{\"kind\":\"unavailable\",\"message\":\"core did not stop or start within 15 s\"}}' >&2\n\
     exit 5\n";

#[test]
fn a_finish_in_a_sandbox_leaves_the_reviewer_to_the_watchdog_and_says_so_1_time() {
    let task = Task::with_a_commit("closed-pane");

    let finish = task.finish_behind_a_closed_herdr_socket();

    let notes = task.events("woke");
    assert_eq!(notes.len(), 1, "{notes:?}\n{}", text(&finish));
    for part in [
        "waits for T-2",
        "sonnet-1 cannot start panes from its sandbox",
        "The watchdog of the run starts the workers",
    ] {
        assert!(notes[0].contains(part), "{part}: {}", notes[0]);
    }
    assert_eq!(task.workers_of("comment-remover"), 0, "a spawn was tried");

    task.watchdog_passes_after_the_wait_for_the_finish();

    assert_eq!(task.events("auto_spawn_refused"), Vec::<String>::new());
    let mut started = task.events("auto_spawned");
    started.retain(|event| event.ends_with("for T-2."));
    assert_eq!(started.len(), 1, "{started:?}");
    assert_eq!(task.workers_of("comment-remover"), 1);
}

#[test]
fn a_finish_in_a_sandbox_of_a_paused_run_asks_the_orchestrator_to_start_the_reviewer() {
    let task = Task::with_a_commit("paused-pane");
    passes(&task.h.run(&["ledger", "auto-spawn", "pause"]));

    task.finish_behind_a_closed_herdr_socket();

    let notes = task.events("woke");
    let of_the_finish: Vec<_> = notes
        .iter()
        .filter(|note| note.contains("from its sandbox"))
        .collect();
    assert_eq!(of_the_finish.len(), 1, "{notes:?}");
    let note = of_the_finish[0];
    assert!(note.contains("Automatic spawning is paused"), "{note}");
    assert!(!note.contains("watchdog"), "{note}");
}

#[test]
fn a_finish_in_a_sandbox_on_hc_leaves_the_reviewer_to_the_watchdog() {
    let task = Task::with_a_commit("closed-hc-pane");

    let finish = task.finish_behind_a_closed_hc_socket();

    let notes = task.events("woke");
    assert_eq!(notes.len(), 1, "{notes:?}\n{}", text(&finish));
    let sandbox = "sonnet-1 cannot start panes from its sandbox";
    assert!(notes[0].contains(sandbox), "{}", notes[0]);
    assert_eq!(task.workers_of("comment-remover"), 0, "a spawn was tried");
}

#[test]
fn a_finish_that_reaches_no_pane_for_another_reason_names_that_reason() {
    let task = Task::with_a_commit("no-app-pane");

    task.finish_with(NO_APP_HERDR);

    let notes = task.events("woke");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("the app is not open"), "{}", notes[0]);
    assert!(!notes[0].contains("sandbox"), "{}", notes[0]);
}

struct Task {
    h: Harness,
    worker: String,
}

impl Task {
    fn with_a_commit(name: &str) -> Task {
        let mut h = idle_orchestrator(name).with_git();
        let db = h.root.join("ledger.sqlite3");
        h.set("HORCH_LEDGER_DB", db.to_string_lossy());
        h.set("HORCH_NO_WAKE", "1");
        h.set("HORCH_NO_WATCHDOG", "1");
        let machine = h.root.join("machine.json");
        std::fs::write(&machine, IDLE_MACHINE).unwrap();
        h.set("HORCH_MACHINE_FILE", machine.to_string_lossy());

        let ticket = h.project.join("feature.md");
        std::fs::write(&ticket, "# 01: Feature\n\n**Check:** none\n").unwrap();
        let new_run = ["ledger", "run", "new", "alpha", "--steps", "comment-sweep"];
        passes(&h.run(&new_run));
        let ticket = ticket.to_string_lossy();
        let add = ["ledger", "add", "--file", &ticket, "--primary", "sonnet"];
        passes(&h.run(&add));
        let persona = ["--persona", "sonnet", "--role", "sonnet-1"];
        let new_worker = [&["ledger", "worker", "new"][..], &persona].concat();
        let worker = passes(&h.run(&new_worker)).trim().to_string();
        let task = Task { h, worker };
        task.commit_a_code_file();
        task
    }

    fn commit_a_code_file(&self) {
        self.as_worker(&["ledger", "claim"]);
        let made = self.as_worker(&["ledger", "worktree", "new", "feature"]);
        let folder = made.lines().find_map(|line| line.strip_prefix("path: "));
        let folder = PathBuf::from(folder.unwrap());
        std::fs::write(folder.join("lib.rs"), "fn one() {}\n").unwrap();
        self.git(&folder, &["add", "lib.rs"]);
        self.git(&folder, &["commit", "--quiet", "-m", "Add one"]);
    }

    fn as_worker(&self, args: &[&str]) -> String {
        let mut command = self.h.horch(args);
        passes(
            &command
                .env("HORCH_WORKER_ID", &self.worker)
                .output()
                .unwrap(),
        )
    }

    fn git(&self, folder: &Path, args: &[&str]) {
        passes(&self.h.git_cmd(args).current_dir(folder).output().unwrap());
    }

    fn finish_with(&self, herdr: &str) -> Output {
        let herdr = self.h.write_warmed("herdr-of-the-pane", herdr.as_bytes());
        self.finish(|finish| {
            finish
                .env("HERDR_PANE_ID", "w1:p1")
                .env("HORCH_HERDR_BIN", herdr);
        })
    }

    fn finish_behind_a_closed_herdr_socket(&self) -> Output {
        let herdr = self
            .h
            .write_warmed("herdr-of-the-pane", REFUSED_HERDR.as_bytes());
        let (socket, _listener) = self.closed_socket();
        self.finish(|finish| {
            finish
                .env("HERDR_PANE_ID", "w1:p1")
                .env("HERDR_SOCKET_PATH", socket)
                .env("HORCH_HERDR_BIN", herdr);
        })
    }

    fn finish_behind_a_closed_hc_socket(&self) -> Output {
        let hc = self.h.write_warmed("hc-of-the-pane", REFUSED_HC.as_bytes());
        let (socket, _listener) = self.closed_socket();
        self.finish(|finish| {
            finish
                .env("HORCH_BACKEND", "hc")
                .env("HC_TERMINAL_ID", "t1")
                .env("HC_TERMINAL_SOCKET", socket)
                .env("HORCH_HC_BIN", hc);
        })
    }

    fn closed_socket(&self) -> (PathBuf, UnixListener) {
        let socket = self.h.root.join("host.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        std::fs::set_permissions(&socket, Permissions::from_mode(0o000)).unwrap();
        (socket, listener)
    }

    fn finish(&self, in_the_pane: impl FnOnce(&mut Command)) -> Output {
        let mut finish = self.h.horch(&["ledger", "finish", "--json"]);
        finish.env("HORCH_WORKER_ID", &self.worker);
        in_the_pane(&mut finish);
        let output = finish.output().unwrap();
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", text(&output)));
        let queued = report["queued_reviews"].as_array().unwrap();
        assert_eq!(queued.len(), 1, "{report}");
        output
    }

    fn watchdog_passes_after_the_wait_for_the_finish(&self) {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let queued_at = clock::stamp(clock::now() - TimeDelta::seconds(120));
        let sql = "UPDATE tasks SET created_at = ?1 WHERE kind = 'review'";
        assert_eq!(store.conn().execute(sql, [queued_at]).unwrap(), 1);
        passes(&self.h.run(&["ledger", "watch", "--once", "--force"]));
    }

    fn events(&self, kind: &str) -> Vec<String> {
        let events = passes(&self.h.run(&["ledger", "events", "--json"]));
        let events: Vec<Value> = serde_json::from_str(&events).unwrap();
        let of_kind = events.iter().filter(|event| event["kind"] == kind);
        of_kind
            .map(|event| event["text"].as_str().unwrap().to_string())
            .collect()
    }

    fn workers_of(&self, persona: &str) -> i64 {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let sql = "SELECT count(*) FROM workers WHERE persona = ?1";
        let count = store.conn().query_row(sql, [persona], |row| row.get(0));
        count.unwrap()
    }
}

const IDLE_MACHINE: &str = r#"{"os": "linux", "arch": "x86_64", "cpus": 8, "load_average_1m": 0.5,
    "mem_total_bytes": null, "mem_available_bytes": null, "disk_free_bytes": null,
    "disk_total_bytes": null, "gpu": "unknown", "max_open_files": null, "max_processes": null}"#;

fn passes(output: &Output) -> String {
    assert!(output.status.success(), "{}", text(output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn text(output: &Output) -> String {
    format!(
        "status: {}\nstdout: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
