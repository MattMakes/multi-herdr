#[path = "w3_ledger_cli_pins/claim.rs"]
mod claim;
#[path = "w3_ledger_cli_pins/queue.rs"]
mod queue;
#[path = "w3_ledger_cli_pins/run.rs"]
mod run;
#[path = "w3_ledger_cli_pins/spawn.rs"]
mod spawn;
#[path = "w3_ledger_cli_pins/watch.rs"]
mod watch;

use std::path::PathBuf;
use std::process::Command;

struct Out {
    code: i32,
    out: String,
    err: String,
}

struct World {
    tmp: tempfile::TempDir,
    now: Option<&'static str>,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let git = |args: &[&str]| {
            let st = Command::new("git")
                .args(args)
                .current_dir(&proj)
                .env_clear()
                .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
                .env("HOME", tmp.path().join("home"))
                .env("GIT_AUTHOR_NAME", "n")
                .env("GIT_AUTHOR_EMAIL", "a@b")
                .env("GIT_COMMITTER_NAME", "n")
                .env("GIT_COMMITTER_EMAIL", "a@b")
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?}");
        };
        std::fs::create_dir_all(&proj).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        for (n, title) in [("t1", "One"), ("t2", "Two")] {
            std::fs::write(proj.join(format!("{n}.md")), format!("# Ticket {title}\n")).unwrap();
        }
        World { tmp, now: None }
    }

    fn at(now: &'static str) -> World {
        World {
            now: Some(now),
            ..World::new()
        }
    }

    fn proj(&self) -> PathBuf {
        self.tmp.path().join("proj")
    }

    fn run_as(&self, worker: Option<&str>, args: &[&str]) -> Out {
        self.run_env(worker, true, args)
    }

    fn run_env(&self, worker: Option<&str>, watchdog_off: bool, args: &[&str]) -> Out {
        let root = self.tmp.path();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_horch"));
        cmd.args(args)
            .current_dir(self.proj())
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin")
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_PROJECT_DIR", self.proj());
        if watchdog_off {
            cmd.env("HORCH_NO_WATCHDOG", "1");
        }
        if let Some(w) = worker {
            cmd.env("HORCH_WORKER_ID", w);
        }
        if let Some(now) = self.now {
            cmd.env("HORCH_NOW", now);
        }
        let o = cmd.output().unwrap();
        Out {
            code: o.status.code().unwrap(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_as(None, args)
    }

    fn ok(&self, args: &[&str]) -> String {
        let o = self.run(args);
        assert_eq!(o.code, 0, "{args:?}: {}", o.err);
        o.out
    }
}

fn untimed(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim_start().split_once(' ').unwrap().1.to_string())
        .collect()
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn the_board_commands_print_their_pinned_text() {
    let w = World::new();
    run::assert_fresh_run(&w);
    queue::assert_queued_board(&w);
    queue::assert_control_commands(&w);
    assert_show_output(&w);
    assert_board_events(&w);
    run::assert_run_close(&w);
}

fn assert_show_output(w: &World) {
    assert_eq!(
        w.ok(&["ledger", "show", "T-2"])
            .lines()
            .take(3)
            .collect::<Vec<_>>(),
        [
            "T-2 queued: Ticket Two",
            "Ticket: t2.md",
            "Persona: dev (primary dev, fallback -)."
        ]
    );
    let shown = json(&w.ok(&["ledger", "show", "T-2", "--json"]));
    let mut keys: Vec<&str> = shown
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "attempts",
            "blocked_by",
            "events",
            "own",
            "skill_steps",
            "task"
        ]
    );
    assert_eq!(shown["task"]["title"], "Ticket Two");
    let unknown = w.run(&["ledger", "show", "T-9"]);
    assert_eq!(unknown.code, 1);
    assert_eq!(
        unknown.err,
        "horch: 'T-9' is neither a task nor a worker of run r1: no worker 'T-9' in this run\n"
    );
}

fn assert_board_events(w: &World) {
    let events = untimed(&w.ok(&["ledger", "events"]));
    let base = Command::new("git")
        .args(["rev-parse", "main"])
        .current_dir(w.proj())
        .output()
        .unwrap();
    assert_eq!(
        events[0],
        format!(
            "orchestrator run_created   Run r1 created. Run branch: fleet/r1. Base commit: {}.",
            String::from_utf8_lossy(&base.stdout).trim()
        )
    );
    assert_eq!(
        events[1],
        "orchestrator added         T-1 queued for dev: Ticket One."
    );
    assert_eq!(
        events[3],
        "orchestrator fallback      T-1 moves to fallback dev2: because"
    );
    assert_eq!(
        events[4],
        "orchestrator note          T-2 no longer waits for T-1."
    );
    assert_eq!(events[5], "orchestrator cancelled     T-2 cancelled: nope");
    assert_eq!(
        events[6],
        "orchestrator requeued      T-2 is queued again by the operator: again"
    );
    assert_eq!(events.len(), 7, "{events:?}");
}
