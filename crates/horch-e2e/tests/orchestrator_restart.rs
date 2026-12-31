use std::process::Output;

use horch_core::execution::store::{ExecutionStore, STATE_DB};
use horch_core::fsx::DirLockGuard;
use horch_core::messaging::mail::Mail;
use horch_core::runtime::Backend;
use horch_core::taskledger::workers::{self, Worker};
use horch_core::taskledger::{orchestrator, outbox, runs, Store};
use horch_e2e::harness::{fixtures, wait_for_or, Harness};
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
        write_orchestrator_transcript(&w.h, &session_of(&w.h, &w.old));
        passes(w.in_pane(&w.old, &["ledger", "run", "new", "alpha", "--no-push"]));
        passes(w.in_pane(&w.old, &["ledger", "auto-spawn", "pause", "--run", "alpha"]));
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
                let refuse = b"#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\nexit 1\n";
                self.h.write_warmed("herdr", refuse);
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
        self.leave_a_lock_in(seat, |mut owner| {
            owner["started"] = 1.into();
            owner.to_string()
        });
    }

    fn leave_a_lock_in(&self, seat: &Seat, owner_text: impl Fn(Value) -> String) {
        let held = self.running_in(seat);
        let dir = orchestrator::lock_dir(&self.h.root.join("ledger.sqlite3"));
        let owner = dir
            .join(format!("orchestrator-{}.lock", seat.workspace))
            .join("owner");
        let held_by = std::fs::read(&owner).unwrap();
        let held_by: Value = serde_json::from_slice(&held_by).unwrap();
        std::fs::write(owner, owner_text(held_by)).unwrap();
        std::mem::forget(held);
    }

    fn hc(&self, args: &[&str]) -> String {
        let mut hc = std::process::Command::new(self.h.bin.join("hc"));
        self.h.seal(&mut hc);
        passes(hc.args(args).output().unwrap())
    }

    fn second_pane_of(&self, seat: &Seat) -> Seat {
        let labels = self.h.hc_state()["terminals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["address"] == *seat.terminal)
            .unwrap()["labels"]
            .clone();
        let label = |key: &str| format!("{key}={}", labels[key].as_str().unwrap());
        let (space, tab) = (label("herdr.space"), label("herdr.tab"));
        let started = self.hc(&[
            "run", "--bg", "--json", "--label", &space, "--label", &tab, "zsh",
        ]);
        let started: Value = serde_json::from_str(started.trim()).unwrap();
        Seat {
            workspace: seat.workspace.clone(),
            terminal: started["address"].as_str().unwrap().to_string(),
        }
    }

    fn launch_line_of(&self, launched: &Seat, pane: &Seat) -> Output {
        let mut launch = std::process::Command::new("/bin/sh");
        self.h.seal(&mut launch);
        let line = pane_launch_line(&self.h, self.host, &launched.terminal);
        launch
            .args(["-c", &line])
            .env(pane_var(self.host), &pane.terminal);
        launch.output().unwrap()
    }

    fn gated_map(&self) -> String {
        let dir = self.h.project.join("gated");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("01-ship.md"),
            "# 01: Ship\n\n**Persona:** primary `opus`\n**Kind:** report\n**Check:** none\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("MAP.md"),
            "# Map: gated\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n\
             | [01](01-ship.md) | Ship | - | 1 | operator: Ship it? |\n",
        )
        .unwrap();
        dir.join("MAP.md").to_string_lossy().into_owned()
    }

    fn a_gate_asks_the_operator(&self) {
        let map = self.gated_map();
        passes(self.in_pane(&self.old, &["ledger", "add-map", &map, "--run", "alpha"]));
    }

    fn questions_in(&self, seat: &Seat) -> Vec<String> {
        let mail = Mail::for_role(&self.h.state, &seat.workspace, "orchestrator");
        let open = mail.open_questions().unwrap();
        open.into_iter().map(|q| q.text).collect()
    }

    fn waiting_rows(&self) -> Vec<String> {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let all = runs::of_project(store.conn(), &self.h.project).unwrap();
        let alpha = all.into_iter().find(|r| r.slug == "alpha").unwrap();
        outbox::undelivered(store.conn(), outbox::Scope::Run(&alpha.run_id))
            .unwrap()
            .into_iter()
            .map(|r| r.text)
            .collect()
    }

    fn workspace_of(&self, slug: &str) -> Option<String> {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let all = runs::of_project(store.conn(), &self.h.project).unwrap();
        let run = all.into_iter().find(|r| r.slug == slug).unwrap();
        run.workspace_id
    }

    fn bind_alpha_to(&self, seat: &Seat) {
        let store = Store::open(&self.h.root.join("ledger.sqlite3")).unwrap();
        let bind = "UPDATE runs SET workspace_id = ?1 WHERE slug = 'alpha'";
        store.conn().execute(bind, [&seat.workspace]).unwrap();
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

    fn wait_for_notice(&self, seat: &Seat, part: &str) -> Vec<String> {
        wait_for_or(
            &format!("a notice with {part:?} in workspace {}", seat.workspace),
            || {
                let mail = self.notices_in(seat);
                mail.iter().any(|m| m.contains(part)).then_some(mail)
            },
            || format!("{:#?}\n{:#?}", self.notices_in(seat), self.waiting_rows()),
        )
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
        let mail = self.wait_for_notice(seat, "can start: T-2");
        assert_eq!(mail.len(), 1, "{mail:#?}");
        assert!(mail[0].contains("are unread or still open"), "{mail:#?}");
        let _live = self.running_in(seat);
        self.a_worker_finishes_the_next_task();
        self.wait_for_notice(seat, "can start: T-3");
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
        .filter_map(|s| {
            Some(Seat {
                workspace: s[id].as_str()?.to_string(),
                terminal: s.pointer(first)?.as_str()?.to_string(),
            })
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
    ExecutionStore::in_db(
        &h.state,
        &h.state.join(STATE_DB),
        &h.project.to_string_lossy(),
    )
    .read()
    .unwrap()
    .into_iter()
    .find(|r| r.is_orchestrator() && r.workspace_id.as_deref() == Some(&seat.workspace))
    .and_then(|r| r.session_id)
    .unwrap()
}

fn write_orchestrator_transcript(h: &Harness, session: &str) {
    let dir = h.home.join(".claude/projects/alpha");
    std::fs::create_dir_all(&dir).unwrap();
    let message = serde_json::json!({
        "type": "user",
        "sessionId": session,
        "message": { "role": "user", "content": "Continue the run." },
    });
    std::fs::write(dir.join(format!("{session}.jsonl")), format!("{message}\n")).unwrap();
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

#[test]
fn rb_f01_a_lock_of_another_host_keeps_the_run_until_the_operator_says_so() {
    let w = World::new("rb-f01");
    w.leave_a_lock_in(&w.old, |mut owner| {
        owner["host"] = "other-mac".into();
        owner["started"] = 1.into();
        owner.to_string()
    });
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    let claim = ["ledger", "run", "claim", "alpha"];
    let refused = w.in_pane(&new, &claim);
    assert!(!refused.status.success(), "{}", text(&refused));
    let said = text(&refused);
    assert!(said.contains("other-mac"), "the evidence is named: {said}");
    assert!(said.contains("Ask the operator"), "{said}");
    assert_eq!(w.workspace_of_alpha(), w.old.workspace);

    let by_operator = [&claim[..], &["--operator-says-gone"]].concat();
    let said = passes(w.in_pane(&new, &by_operator));
    assert!(said.contains("claims run alpha"), "{said}");
    assert!(said.contains("the operator says"), "{said}");
    assert_eq!(w.workspace_of_alpha(), new.workspace);
}

#[test]
fn rb_f01_the_operator_flag_never_takes_a_run_from_a_live_orchestrator() {
    let w = World::new("rb-f01-live");
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    let _live = w.running_in(&w.old);
    let claim = ["ledger", "run", "claim", "alpha", "--operator-says-gone"];
    let refused = w.in_pane(&new, &claim);
    assert!(!refused.status.success(), "{}", text(&refused));
    assert_eq!(w.workspace_of_alpha(), w.old.workspace);
}

#[test]
fn rb_f02_a_read_leaves_a_run_without_a_workspace_unbound() {
    let w = World::new("rb-f02");
    passes(w.h.run(&["ledger", "run", "new", "delta", "--no-push"]));
    assert_eq!(w.workspace_of("delta"), None);
    let new = start_fleet(&w.h, w.host, &[]);
    for read in ["status", "plan-workers"] {
        let mut cmd = w.h.horch(&["ledger", read, "--run", "delta"]);
        cmd.env("HC_TERMINAL_ID", &new.terminal)
            .env("HORCH_WORKSPACE_ID", &new.workspace);
        cmd.output().unwrap();
        assert_eq!(w.workspace_of("delta"), None, "{read} wrote the workspace");
    }
    w.launch(&new);
    let shown = text(&w.in_pane(&new, &["ledger", "status", "--run", "delta"]));
    let claim = "Take the run: horch ledger run claim delta";
    assert!(shown.contains(claim), "{shown}");
    passes(w.in_pane(&new, &["ledger", "run", "claim", "delta"]));
    assert_eq!(w.workspace_of("delta"), Some(new.workspace));
}

#[test]
fn rb_f03_worker_new_takes_the_run_of_a_gone_orchestrator() {
    let w = World::new("rb-f03");
    w.reboot_reuses_the_pid_of(&w.old);
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    let add = ["ledger", "worker", "new", "--persona", "opus"];
    passes(w.in_pane(&new, &[&add[..], &["--run", "alpha"]].concat()));
    assert_eq!(w.workspace_of_alpha(), new.workspace);
}

#[test]
fn rb_f03_every_command_that_changes_a_run_takes_it_from_a_gone_orchestrator() {
    let w = World::new("rb-f03-all");
    w.reboot_reuses_the_pid_of(&w.old);
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    let ticket = w.h.project.join("tickets/1.md");
    let (ticket, map) = (ticket.to_string_lossy().into_owned(), w.gated_map());
    let reopen = ["reopen", "1", "--file", &ticket, "--primary", "opus"];
    let set_check = ["set-check", "T-3", "true", "--reason", "x"];
    let commands: [&[&str]; 18] = [
        &["add", "--file", &ticket, "--primary", "opus"],
        &["add-map", &map],
        &["fallback", "T-3", "x"],
        &["hold", "T-3", "x"],
        &["requeue", "T-3", "x"],
        &set_check,
        &["refresh", "T-3"],
        &["waive", "T-3", "F-1", "x"],
        &["unblock", "T-3", "--from", "T-2"],
        &["stop", "nobody", "--reason", "x"],
        &["reap", "nobody", "x"],
        &reopen,
        &["worker", "new", "--persona", "opus"],
        &["cancel", "T-3", "x"],
        &["run", "gate", "--check", "true"],
        &["run", "close"],
        &["run", "claim"],
        &["spawn"],
    ];
    for command in commands {
        w.bind_alpha_to(&w.old);
        let line = match command {
            ["run", "claim"] => vec!["ledger", "run", "claim", "alpha"],
            ["spawn"] => vec!["spawn", "opus", "--run", "alpha"],
            _ => [&["ledger"], command, &["--run", "alpha"]].concat(),
        };
        let said = text(&w.in_pane(&new, &line));
        assert!(said.contains("claims run alpha"), "{line:?}: {said}");
        assert_eq!(w.workspace_of_alpha(), new.workspace, "{line:?}: {said}");
    }
}

#[test]
fn rb_f03_a_one_off_task_takes_its_solo_run_back_from_a_gone_orchestrator() {
    let w = World::new("rb-f03-task");
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    let one_off = |title: &str| {
        let line = ["ledger", "task", title, "--persona", "opus"];
        let o = w.in_pane(&new, &line);
        assert!(o.status.success(), "{}", text(&o));
        text(&o)
    };
    assert!(!one_off("first").contains("claims run"));
    let store = Store::open(&w.h.root.join("ledger.sqlite3")).unwrap();
    let solo = runs::active_solo(store.conn(), &w.h.project, &new.workspace).unwrap();
    let owner = solo.unwrap().orchestrator_worker_id.unwrap();
    workers::agent_started(store.conn(), &owner, std::process::id(), Some(1)).unwrap();
    let said = one_off("second");
    assert!(
        said.contains("claims run solo-first: the recorded orchestrator is gone"),
        "{said}"
    );
}

#[test]
fn rb_f04_a_closed_pane_with_a_torn_lock_keeps_the_notices_and_frees_the_run() {
    let w = World::new("rb-f04");
    w.leave_a_lock_in(&w.old, |_| "{".into());
    w.hc(&["rm", &w.old.terminal]);
    w.a_worker_finishes_the_next_task();
    w.watchdog_checks_the_run(Some(Backend::Hc));
    let waiting = w.waiting_rows();
    assert!(
        waiting.iter().any(|t| t.contains("can start: T-2")),
        "no pane took the notice: {waiting:#?}"
    );
    w.assert_the_notice_waits();

    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    passes(w.in_pane(&new, &["ledger", "run", "claim", "alpha"]));
    w.assert_caught_up(&new);
}

#[test]
fn rb_f05_a_launch_in_a_second_pane_leaves_the_live_orchestrator_in_its_pane() {
    let w = World::new("rb-f05");
    let me = std::process::id();
    let record = |started| {
        let store = Store::open(&w.h.root.join("ledger.sqlite3")).unwrap();
        let old = w.orchestrator_of_alpha().worker_id;
        workers::agent_started(store.conn(), &old, me, started).unwrap();
    };
    record(horch_core::procid::start_time(me));
    let second = w.second_pane_of(&w.old);
    let refused = w.launch_line_of(&w.old, &second);
    assert!(!refused.status.success(), "{}", text(&refused));
    let said = text(&refused);
    assert!(said.contains(&format!("PID {me}")), "{said}");
    let kept = w.orchestrator_of_alpha();
    assert_eq!(kept.pane_id.as_deref(), Some(&*w.old.terminal));
    assert_eq!(kept.agent_pid, Some(i64::from(me)));

    record(Some(1));
    passes(w.launch_line_of(&w.old, &second));
    let taken = w.orchestrator_of_alpha();
    assert_eq!(taken.pane_id.as_deref(), Some(&*second.terminal));
}

#[test]
fn rb_f06_a_claim_during_another_drain_loses_no_notice() {
    let w = World::new("rb-f06");
    {
        let _live = w.running_in(&w.old);
        w.a_gate_asks_the_operator();
    }
    let sent = w.wait_for_notice(&w.old, "Ship it?");
    w.reboot_reuses_the_pid_of(&w.old);
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);

    let drain = std::fs::File::create(w.h.root.join("ledger.sqlite3.outbox.lock")).unwrap();
    drain.lock().unwrap();
    passes(w.in_pane(&new, &["ledger", "run", "claim", "alpha"]));
    assert_eq!(
        (w.notices_in(&w.old), w.notices_in(&new)),
        (sent, vec![]),
        "the old mail stays unread until its digest is in the new mailbox"
    );
    drain.unlock().unwrap();
    let mail = w.wait_for_notice(&new, "Ship it?");
    assert_eq!(mail.len(), 1, "{mail:#?}");
    wait_for_or(
        "the old mail to be settled",
        || w.notices_in(&w.old).is_empty().then_some(()),
        || format!("{:#?}", w.notices_in(&w.old)),
    );
}

#[test]
fn rb_f08_an_open_question_moves_with_its_run_and_closes_in_both_places() {
    let w = World::new("rb-f08");
    {
        let _live = w.running_in(&w.old);
        w.a_gate_asks_the_operator();
        w.wait_for_notice(&w.old, "Ship it?");
        passes(w.in_pane(&w.old, &["inbox"]));
    }
    let asked = w.questions_in(&w.old);
    assert_eq!(asked.len(), 1, "read, and not answered: {asked:#?}");
    w.reboot_reuses_the_pid_of(&w.old);
    let new = start_fleet(&w.h, w.host, &[]);
    w.launch(&new);
    passes(w.in_pane(&new, &["ledger", "run", "claim", "alpha"]));

    let questions = || (w.questions_in(&new), w.questions_in(&w.old));
    wait_for_or(
        "the question to move to the new workspace",
        || (questions() == (asked.clone(), vec![])).then_some(()),
        || format!("{:#?}", questions()),
    );
    let listed = passes(w.in_pane(&new, &["inbox", "--roles"]));
    assert!(
        listed.contains("open (") && listed.contains("Ship it?"),
        "{listed}"
    );

    let _live = w.running_in(&new);
    passes(w.in_pane(&new, &["ledger", "requeue", "T-4", "yes", "--run", "alpha"]));
    let listed = passes(w.in_pane(&new, &["inbox", "--roles"]));
    assert!(!listed.contains("Ship it?"), "{listed}");
    assert_eq!(w.questions_in(&new), Vec::<String>::new());
    assert_eq!(w.questions_in(&w.old), Vec::<String>::new());
}

#[test]
fn rb_f04_of_2_claim_commands_at_once_1_takes_the_run() {
    let w = World::new("rb-race");
    w.reboot_reuses_the_pid_of(&w.old);
    let seats = [(); 2].map(|()| {
        let seat = start_fleet(&w.h, w.host, &[]);
        w.launch(&seat);
        seat
    });
    let _live = seats.each_ref().map(|s| w.running_in(s));
    let racers = seats.each_ref().map(|seat| {
        let mut claim = w.h.horch(&["ledger", "run", "claim", "alpha"]);
        claim.env("HC_TERMINAL_ID", &seat.terminal);
        claim
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    });
    let said = racers.map(|r| r.wait_with_output().unwrap());
    let winners: Vec<&Seat> = seats
        .iter()
        .zip(&said)
        .filter(|(_, o)| o.status.success())
        .map(|(seat, _)| seat)
        .collect();
    let all = said.each_ref().map(text);
    assert_eq!(winners.len(), 1, "{all:#?}");
    assert_eq!(w.workspace_of_alpha(), winners[0].workspace);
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
    w.wait_for_notice(&w.old, "can start: T-2");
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
