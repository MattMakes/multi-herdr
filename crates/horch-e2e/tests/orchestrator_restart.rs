use std::process::Output;

use horch_core::execution::records::SessionLedger;
use horch_core::fsx::DirLockGuard;
use horch_core::messaging::mail::Mail;
use horch_core::taskledger::orchestrator;
use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

struct Seat {
    workspace: String,
    terminal: String,
}

struct World {
    h: Harness,
    old: Seat,
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn passes(o: Output) -> String {
    assert!(o.status.success(), "{}", text(&o));
    text(&o)
}

impl World {
    fn new(name: &str) -> World {
        let mut h = Harness::new(name).with_git();
        let db = h.root.join("ledger.sqlite3");
        h.set("HORCH_LEDGER_DB", db.to_string_lossy());
        h.set("HORCH_BACKEND", "hc");
        h.set("HORCH_NO_WATCHDOG", "1");
        let quota = fixtures().join("quota/all-ok.json");
        h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
        let old = start_fleet(&h, &[]);
        let w = World { h, old };
        w.launch(&w.old);
        passes(w.in_pane(&w.old, &["ledger", "run", "new", "alpha", "--no-push"]));
        for slug in ["beta", "gamma"] {
            let mut other = w.h.horch(&["ledger", "run", "new", slug, "--no-push"]);
            other.env("HORCH_WORKSPACE_ID", format!("sp-{slug}"));
            passes(other.output().unwrap());
        }
        w.chain_of_3_tasks();
        w
    }

    fn chain_of_3_tasks(&self) {
        let dir = self.h.project.join("tickets");
        std::fs::create_dir_all(&dir).unwrap();
        for (n, before) in [(1, None), (2, Some("T-1")), (3, Some("T-2"))] {
            let file = dir.join(format!("{n}.md"));
            std::fs::write(
                &file,
                format!(
                    "# Step {n}\n\n<!-- horch-ticket: 1 -->\n**Kind:** report\n**Check:** none\n"
                ),
            )
            .unwrap();
            let file = file.to_string_lossy().into_owned();
            let mut args = vec!["ledger", "add", "--run", "alpha", "--file", &file];
            args.extend(["--primary", "opus"]);
            args.extend(before.iter().flat_map(|b| ["--blocked-by", *b]));
            passes(self.in_pane(&self.old, &args));
        }
    }

    fn in_pane(&self, seat: &Seat, args: &[&str]) -> Output {
        let mut cmd = self.h.horch(args);
        cmd.env("HC_TERMINAL_ID", &seat.terminal);
        cmd.output().unwrap()
    }

    fn launch(&self, seat: &Seat) -> String {
        let mut launch = std::process::Command::new("/bin/sh");
        self.h.seal(&mut launch);
        launch
            .args(["-c", &pane_launch_line(&self.h, &seat.terminal)])
            .env("HC_TERMINAL_ID", &seat.terminal);
        passes(launch.output().unwrap())
    }

    fn running_in(&self, seat: &Seat) -> DirLockGuard {
        let dir = orchestrator::lock_dir(&self.h.root.join("ledger.sqlite3"));
        orchestrator::lock(&dir, &seat.workspace).unwrap().unwrap()
    }

    fn reboot_reuses_the_pid_of(&self, seat: &Seat) {
        let held = self.running_in(seat);
        let dir = orchestrator::lock_dir(&self.h.root.join("ledger.sqlite3"));
        let owner = dir
            .join(format!("orchestrator-{}.lock", seat.workspace))
            .join("owner");
        let me = std::process::id();
        std::fs::write(owner, format!("{{\"pid\":{me},\"started\":1}}")).unwrap();
        std::mem::forget(held);
    }

    fn a_worker_finishes_the_next_task(&self) {
        let as_worker = |id: &str, args: &[&str]| {
            let mut cmd = self.h.horch(args);
            cmd.env("HORCH_WORKER_ID", id);
            passes(cmd.output().unwrap())
        };
        let new = ["ledger", "worker", "new", "--persona", "opus", "--run"];
        let o = self.h.run(&[&new[..], &["alpha"]].concat());
        assert!(o.status.success(), "{}", text(&o));
        let id = String::from_utf8_lossy(&o.stdout).trim().to_string();
        as_worker(&id, &["ledger", "claim"]);
        as_worker(&id, &["ledger", "finish"]);
        as_worker(&id, &["ledger", "done", "finished"]);
    }

    fn notices_in(&self, seat: &Seat) -> Vec<String> {
        Mail::for_role(&self.h.state, &seat.workspace, "orchestrator")
            .pending()
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .filter(|t| !t.contains("to confirm delivery"))
            .collect()
    }

    fn workspace_of_alpha(&self) -> String {
        let o = self
            .h
            .run(&["ledger", "status", "--run", "alpha", "--json"]);
        let report: Value = serde_json::from_slice(&o.stdout).unwrap();
        report["run"]["workspace_id"].as_str().unwrap().to_string()
    }

    fn assert_the_notice_waits(&self) {
        assert_eq!(self.notices_in(&self.old), Vec::<String>::new());
        let events = passes(self.h.run(&["ledger", "events", "--run", "alpha"]));
        assert!(
            events.contains("Wake not delivered (the orchestrator of run alpha is gone"),
            "{events}"
        );
    }

    fn assert_caught_up(&self, seat: &Seat) {
        assert_eq!(self.workspace_of_alpha(), seat.workspace);
        let mail = self.notices_in(seat);
        assert_eq!(mail.len(), 1, "{mail:#?}");
        assert!(mail[0].contains("No orchestrator read"), "{mail:#?}");
        assert!(mail[0].contains("can start: T-2"), "{mail:#?}");
        let _live = self.running_in(seat);
        self.a_worker_finishes_the_next_task();
        let mail = self.notices_in(seat);
        assert!(
            mail.iter().any(|m| m.contains("can start: T-3")),
            "a live notice reaches the new orchestrator: {mail:#?}"
        );
        assert_eq!(self.notices_in(&self.old), Vec::<String>::new());
    }
}

fn start_fleet(h: &Harness, more: &[&str]) -> Seat {
    let known = spaces(h);
    let cwd = h.project.to_string_lossy().into_owned();
    let args = [&["fleet", "opus", "--no-update", "--cwd", &cwd][..], more].concat();
    passes(h.run(&args));
    let space = spaces(h)
        .into_iter()
        .find(|s| known.iter().all(|k| k["id"] != s["id"]))
        .expect("the fleet opened a space");
    let terminal = &space["tabs"][0]["terminals"][0]["terminal"];
    Seat {
        workspace: space["id"].as_str().unwrap().to_string(),
        terminal: terminal.as_str().unwrap().to_string(),
    }
}

fn spaces(h: &Harness) -> Vec<Value> {
    let state = h.hc_state();
    let all = state["spaces"].as_array().cloned().unwrap_or_default();
    all.into_iter()
        .filter(|s| s["name"].as_str() != Some("horch telemetry"))
        .collect()
}

fn pane_launch_line(h: &Harness, terminal: &str) -> String {
    h.hc_calls()
        .into_iter()
        .filter_map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).ok())
        .filter(|argv| argv.first().is_some_and(|a| a == "send"))
        .filter(|argv| argv.iter().any(|a| a == terminal))
        .filter_map(|argv| argv.last().cloned())
        .find(|line| line.contains("pane-launch"))
        .expect("the fleet sent a pane-launch line")
}

fn session_of(h: &Harness, seat: &Seat) -> String {
    SessionLedger::for_project(&h.state, &h.project.to_string_lossy())
        .read()
        .unwrap()
        .into_iter()
        .find(|r| r.is_orchestrator() && r.workspace_id.as_deref() == Some(&seat.workspace))
        .and_then(|r| r.session_id)
        .unwrap()
}

#[test]
fn rb_a_resumed_session_in_a_new_workspace_gets_its_run_and_its_notices() {
    let w = World::new("rb-resume");
    w.reboot_reuses_the_pid_of(&w.old);
    w.a_worker_finishes_the_next_task();
    w.assert_the_notice_waits();

    let session = session_of(&w.h, &w.old);
    let new = start_fleet(&w.h, &["--resume", &session]);
    assert_ne!(new.workspace, w.old.workspace);
    let said = w.launch(&new);
    assert!(
        said.contains("An orchestrator launch claims run alpha"),
        "{said}"
    );
    w.assert_caught_up(&new);
}

#[test]
fn rb_a_fresh_session_names_the_runs_and_run_claim_takes_1() {
    let w = World::new("rb-fresh");
    w.reboot_reuses_the_pid_of(&w.old);
    w.a_worker_finishes_the_next_task();

    let new = start_fleet(&w.h, &[]);
    let said = w.launch(&new);
    assert!(
        said.contains("takes no run, because 3 runs are active"),
        "{said}"
    );
    assert!(said.contains("is gone: gamma, beta, alpha"), "{said}");
    assert!(said.contains("horch ledger run claim <slug>"), "{said}");
    let status = text(&w.in_pane(&new, &["ledger", "status", "--run", "alpha"]));
    assert!(status.contains("horch ledger run claim alpha"), "{status}");
    assert_eq!(
        w.workspace_of_alpha(),
        w.old.workspace,
        "a read never claims"
    );

    let said = passes(w.in_pane(&new, &["ledger", "run", "claim", "alpha"]));
    assert!(said.contains("claims run alpha"), "{said}");
    w.assert_caught_up(&new);
}

#[test]
fn rb_a_command_that_changes_the_run_takes_it_only_when_its_orchestrator_is_gone() {
    let w = World::new("rb-command");
    let new = start_fleet(&w.h, &[]);
    w.launch(&new);
    let hold = ["ledger", "hold", "T-3", "wait", "--run", "alpha"];
    let requeue = ["ledger", "requeue", "T-3", "go", "--run", "alpha"];
    {
        let _live = w.running_in(&w.old);
        let refused = w.in_pane(&new, &["ledger", "run", "claim", "alpha"]);
        assert!(!refused.status.success(), "{}", text(&refused));
        let pid = format!("PID {}", std::process::id());
        assert!(text(&refused).contains(&pid), "{}", text(&refused));
        passes(w.in_pane(&new, &hold));
        assert_eq!(w.workspace_of_alpha(), w.old.workspace);
    }
    w.reboot_reuses_the_pid_of(&w.old);
    let mut worker = w.h.horch(&["ledger", "run", "claim", "alpha"]);
    worker
        .env("HC_TERMINAL_ID", &new.terminal)
        .env("HORCH_ROLE", "opus-1");
    assert!(!worker.output().unwrap().status.success());
    assert_eq!(w.workspace_of_alpha(), w.old.workspace);

    let said = passes(w.in_pane(&new, &requeue));
    assert!(
        said.contains("An orchestrator command claims run alpha"),
        "{said}"
    );
    assert_eq!(w.workspace_of_alpha(), new.workspace);
}
