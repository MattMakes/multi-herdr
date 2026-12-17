use std::process::Output;

use horch_core::execution::records::SessionLedger;
use horch_core::fsx::DirLockGuard;
use horch_core::messaging::mail::Mail;
use horch_core::runtime::Backend;
use horch_core::taskledger::workers::{self, Worker};
use horch_core::taskledger::{orchestrator, runs, Store};
use horch_e2e::harness::{fixtures, Harness};
use serde_json::Value;

struct Seat {
    workspace: String,
    terminal: String,
}

struct World {
    h: Harness,
    host: Backend,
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
        World::on(Backend::Hc, name)
    }

    fn on(host: Backend, name: &str) -> World {
        let mut h = Harness::new(name).with_git();
        let db = h.root.join("ledger.sqlite3");
        h.set("HORCH_LEDGER_DB", db.to_string_lossy());
        h.set("HORCH_BACKEND", host.as_str());
        h.set("HORCH_NO_WATCHDOG", "1");
        let quota = fixtures().join("quota/all-ok.json");
        h.set("HORCH_QUOTA_FILE", quota.to_string_lossy());
        let old = start_fleet(&h, host, &[]);
        let w = World { h, host, old };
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
        cmd.env(pane_var(self.host), &seat.terminal);
        cmd.output().unwrap()
    }

    fn launch(&self, seat: &Seat) -> String {
        let mut launch = std::process::Command::new("/bin/sh");
        self.h.seal(&mut launch);
        launch
            .args(["-c", &pane_launch_line(&self.h, self.host, &seat.terminal)])
            .env(pane_var(self.host), &seat.terminal);
        passes(launch.output().unwrap())
    }

    fn orchestrator_of_alpha(&self) -> Worker {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let all = runs::of_project(store.conn(), &self.h.project).unwrap();
        let alpha = all.into_iter().find(|r| r.slug == "alpha").unwrap();
        let id = alpha.orchestrator_worker_id.unwrap();
        workers::find(store.conn(), &id).unwrap().unwrap()
    }

    fn the_agent_of_the_orchestrator_exits(&self) {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let old = self.orchestrator_of_alpha().worker_id;
        workers::agent_started(store.conn(), &old, std::process::id(), Some(1)).unwrap();
    }

    fn only_its_own_host_answers(&mut self) {
        self.h.unset("HORCH_BACKEND");
        match self.host {
            Backend::Hc => {
                self.h.write_bin("herdr", b"#!/bin/sh\nexit 1\n");
            }
            Backend::Herdr => self.h.stop_hc_core(),
        }
    }

    fn watchdog_checks_the_run(&self, watchdog: Option<Backend>) -> String {
        let watch = ["ledger", "watch", "--run", "alpha", "--once", "--force"];
        let mut cmd = self.h.horch(&watch);
        cmd.envs(watchdog.map(|b| ("HORCH_BACKEND", b.as_str())));
        passes(cmd.output().unwrap())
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
        let held_by = std::fs::read(&owner).unwrap();
        let mut held_by: Value = serde_json::from_slice(&held_by).unwrap();
        held_by["started"] = 1.into();
        std::fs::write(owner, held_by.to_string()).unwrap();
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

fn pane_var(host: Backend) -> &'static str {
    match host {
        Backend::Herdr => "HERDR_PANE_ID",
        Backend::Hc => "HC_TERMINAL_ID",
    }
}

fn start_fleet(h: &Harness, host: Backend, more: &[&str]) -> Seat {
    let known = seats(h, host);
    let cwd = h.project.to_string_lossy().into_owned();
    let args = [&["fleet", "opus", "--no-update", "--cwd", &cwd][..], more].concat();
    passes(h.run(&args));
    seats(h, host)
        .into_iter()
        .find(|s| known.iter().all(|k| k.workspace != s.workspace))
        .expect("the fleet opened a workspace")
}

fn seats(h: &Harness, host: Backend) -> Vec<Seat> {
    let (state, all, name, id, first) = match host {
        Backend::Hc => {
            let terminal = "/tabs/0/terminals/0/terminal";
            (h.hc_state(), "spaces", "name", "id", terminal)
        }
        Backend::Herdr => {
            let pane = "/panes/0/pane_id";
            (herdr_state(h), "workspaces", "label", "workspace_id", pane)
        }
    };
    let all = state[all].as_array().cloned().unwrap_or_default();
    all.iter()
        .filter(|s| s[name].as_str() != Some("horch telemetry"))
        .map(|s| Seat {
            workspace: s[id].as_str().unwrap().to_string(),
            terminal: s.pointer(first).unwrap().as_str().unwrap().to_string(),
        })
        .collect()
}

fn herdr_state(h: &Harness) -> Value {
    let mut list = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut list);
    let o = list.args(["workspace", "list"]).output().unwrap();
    let listed: Value = serde_json::from_slice(&o.stdout).unwrap();
    listed["result"].clone()
}

fn pane_launch_line(h: &Harness, host: Backend, terminal: &str) -> String {
    let (calls, verb) = match host {
        Backend::Hc => (h.hc_calls(), "send"),
        Backend::Herdr => (h.calls_of("herdr"), "run"),
    };
    calls
        .into_iter()
        .filter_map(|c| serde_json::from_value::<Vec<String>>(c["argv"].clone()).ok())
        .filter(|argv| argv.iter().take(2).any(|a| a == verb))
        .filter(|argv| argv.iter().any(|a| a == terminal))
        .filter_map(|argv| argv.last().cloned())
        .rfind(|line| line.contains("pane-launch"))
        .expect("horch sent a pane-launch line")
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
    let new = start_fleet(&w.h, w.host, &["--resume", &session]);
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

    let new = start_fleet(&w.h, w.host, &[]);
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
    let new = start_fleet(&w.h, w.host, &[]);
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

fn a_respawn_stays_on_its_host(name: &str, host: Backend, watchdog: Option<Backend>) {
    let mut w = World::on(host, name);
    let before = w.orchestrator_of_alpha();
    assert_eq!(before.backend, host);
    w.reboot_reuses_the_pid_of(&w.old);
    w.a_worker_finishes_the_next_task();
    w.assert_the_notice_waits();
    w.the_agent_of_the_orchestrator_exits();
    w.only_its_own_host_answers();

    w.watchdog_checks_the_run(watchdog);
    let events = passes(w.h.run(&["ledger", "events", "--run", "alpha"]));
    assert!(
        !events.contains("Orchestrator respawn 1 did not start"),
        "{events}"
    );
    let line = pane_launch_line(&w.h, host, &w.old.terminal);
    assert!(line.contains("HORCH_ORCHESTRATOR_RESPAWN"), "{line}");
    assert_eq!(
        line.contains("HORCH_BACKEND=hc"),
        host == Backend::Hc,
        "{line}"
    );

    w.launch(&w.old);
    let after = w.orchestrator_of_alpha();
    assert_eq!(after.backend, host);
    assert_eq!(
        after.previous_worker_id.as_deref(),
        Some(&*before.worker_id)
    );
    assert_eq!(after.pane_id.as_deref(), Some(&*w.old.terminal));
    assert_eq!(after.status, "working");
    assert_eq!(w.workspace_of_alpha(), w.old.workspace);
    let mail = w.notices_in(&w.old);
    assert!(
        mail.iter().any(|m| m.contains("can start: T-2")),
        "the new orchestrator gets the notice that it missed: {mail:#?}"
    );
}

#[test]
fn rb_a_watchdog_with_no_backend_respawns_an_hc_orchestrator_on_hc() {
    a_respawn_stays_on_its_host("rb-wd-none", Backend::Hc, None);
}

#[test]
fn rb_a_herdr_watchdog_respawns_an_hc_orchestrator_on_hc() {
    a_respawn_stays_on_its_host("rb-wd-herdr", Backend::Hc, Some(Backend::Herdr));
}

#[test]
fn rb_an_hc_watchdog_respawns_a_herdr_orchestrator_on_herdr() {
    a_respawn_stays_on_its_host("rb-wd-hc", Backend::Herdr, Some(Backend::Hc));
}
