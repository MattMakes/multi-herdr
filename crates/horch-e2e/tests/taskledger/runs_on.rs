use std::process::Output;

use horch_core::runtime::machine::{self, Known};
use horch_e2e::harness::{wait_for, Harness};

use super::support::*;

const RUNS_ON: &str =
    "primary harness `codex` model `gpt-6.2-sol` effort `high`, fallback model `sonnet`";

fn add(h: &Harness, runs_on: &str) -> Output {
    let body = format!(
        "# 01: A\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `opus`, fallback `opus` · **Parallel:** yes\n\
         **Runs on:** {runs_on}\n**Kind:** docs\n**Own:** `docs/a.md`\n"
    );
    let file = ticket(h, "01-a", &body);
    let file = file.to_string_lossy();
    h.run(&[
        "ledger",
        "add",
        "--file",
        &file,
        "--primary",
        "opus",
        "--fallback",
        "opus",
    ])
}

fn run_with_a_ticket_on(name: &str, runs_on: &str) -> Harness {
    let h = fleet(name, "exec,stay");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    let added = add(&h, runs_on);
    assert!(added.status.success(), "{}", text(&added));
    h
}

fn let_the_watchdog_spawn(h: &mut Harness) {
    let mut idle = machine::probe(&h.root, &Default::default(), None);
    (idle.cpus, idle.load_average_1m) = (Known::Known(16), Some(0.0));
    let file = h.root.join("machine.json");
    std::fs::write(&file, serde_json::to_string(&idle).unwrap()).unwrap();
    h.set("HORCH_MACHINE_FILE", file.to_string_lossy());
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
}

fn assert_agent_starts(h: &Harness, fake: &str, words: &[&str]) {
    wait_for(&format!("{fake} with {words:?}"), || {
        h.calls_of(fake).into_iter().find(|call| {
            let argv = call["argv"].to_string();
            words.iter().all(|word| argv.contains(word))
        })
    });
}

#[test]
fn a_spawn_by_hand_starts_the_harness_the_model_and_the_effort_of_the_ticket() {
    let h = run_with_a_ticket_on("tl-on-hand", RUNS_ON);
    let spawned = h.run(&spawn_args("w1:p1", &["opus"]));
    assert!(spawned.status.success(), "{}", text(&spawned));
    let said = text(&spawned);
    assert!(
        said.contains("NOTE: opus runs on codex for T-1, without: "),
        "{said}"
    );
    assert_agent_starts(&h, "codex", &["gpt-6.2-sol", "reasoning_effort", "high"]);
    assert_eq!(h.calls_of("claude").len(), 0, "claude does not start");
}

#[test]
fn the_watchdog_spawns_what_the_ticket_names_and_then_its_fallback() {
    let mut h = run_with_a_ticket_on("tl-on-auto", RUNS_ON);
    let_the_watchdog_spawn(&mut h);

    ok(&h, &["ledger", "watch", "--once", "--force"]);
    assert_agent_starts(&h, "codex", &["gpt-6.2-sol", "reasoning_effort", "high"]);

    ok(&h, &["ledger", "stop", "opus-1", "codex is slow"]);
    ok(&h, &["ledger", "fallback", "T-1", "codex is slow"]);
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    assert_agent_starts(&h, "claude", &["--model", "sonnet"]);
    let events = ok(&h, &["ledger", "events"]);
    assert!(!events.contains("substitutes for"), "{events}");
    assert!(events.contains("On codex it runs without: "), "{events}");
}

#[test]
fn a_ticket_that_cannot_spawn_is_refused_when_it_is_queued() {
    let h = fleet("tl-on-bad", "exec,stay");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    refused(
        &add(&h, "primary model `opus-9`"),
        "tickets/01-a.md:5: Runs on, primary opus: claude has no model 'opus-9'",
    );
    refused(&add(&h, "primary harness `codx` model `sol`"), "codx");
    std::fs::remove_file(h.bin.join("codex")).unwrap();
    refused(
        &add(&h, RUNS_ON),
        "codex is not on this computer; install it, or choose another harness",
    );
}

#[test]
fn a_spawn_with_an_approval_that_no_workflow_shows_says_so() {
    let h = run_with_a_ticket_on(
        "tl-on-appr",
        "primary model `fable`, fallback model `sonnet` · **Approved:** `fable`",
    );
    let note = "no workflow of the operator shows it: T-1 (fable)";
    let status = out(&h.run(&["ledger", "status"]));
    assert!(status.contains(note), "{status}");
    let spawned = h.run(&spawn_args("w1:p1", &["opus"]));
    assert!(text(&spawned).contains(note), "{}", text(&spawned));
}

#[test]
fn a_queued_ticket_that_spawns_on_another_harness_names_what_falls_away() {
    let h = fleet("tl-on-lost", "exec,stay");
    ok(&h, &["ledger", "run", "new", "alpha"]);
    let added = add(&h, RUNS_ON);
    let note = "NOTE: T-1 runs its primary opus on codex without: ";
    assert!(out(&added).contains(note), "{}", text(&added));
}

#[test]
fn a_refresh_asks_codex_for_its_models_only_when_the_ticket_can_spawn_on_a_choice() {
    let h = fleet("tl-on-probe", "exec,stay");
    let asked = h.root.join("asked");
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = warm ] || echo \"$@\" >> '{}'\necho '{{\"models\":[]}}'\n",
        asked.display()
    );
    h.write_warmed("codex", script.as_bytes());
    ok(&h, &["ledger", "run", "new", "alpha"]);
    let plain = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `opus`\n\
                 **Kind:** docs\n**Own:** `docs/a.md`\n";
    let file = ticket(&h, "01-a", plain);
    ok(
        &h,
        &[
            "ledger",
            "add",
            "--file",
            &file.to_string_lossy(),
            "--primary",
            "opus",
        ],
    );
    ok(&h, &["ledger", "refresh", "T-1"]);
    assert!(!asked.exists(), "{:?}", std::fs::read_to_string(&asked));
    let chosen = plain.replace(
        "**Kind:**",
        "**Runs on:** primary model `sonnet`\n**Kind:**",
    );
    std::fs::write(&file, chosen).unwrap();
    ok(&h, &["ledger", "refresh", "T-1"]);
    let calls = std::fs::read_to_string(&asked).unwrap();
    assert!(calls.contains("debug models"), "{calls}");
}

fn session_that_stopped_on_a_choice(name: &str) -> (Harness, String) {
    let mut h = run_with_a_ticket_on(name, "primary model `sonnet`");
    let_the_watchdog_spawn(&mut h);
    let stays_open = format!(
        "#!/bin/sh\ncase \" $* \" in *\" --settings \"*) exec /bin/sleep 300;; esac\nexec '{}' \"$@\"\n",
        horch_e2e::bin_dir().join("fake-claude").display()
    );
    h.write_warmed("claude", stays_open.as_bytes());
    let spawned = h.run(&spawn_args("w1:p1", &["opus"]));
    assert!(spawned.status.success(), "{}", text(&spawned));
    let first = worker_of(&h, "opus-1");
    ok_as(&h, &first, &["ledger", "claim"]);
    let session = worker_json(&h, &first)["legacy_record_id"].clone();
    ok(&h, &["ledger", "stop", "opus-1", "the pane is needed"]);
    queue(&h, "02-default", "opus", &[]);
    (h, session.as_str().unwrap().to_string())
}

fn worker_of(h: &Harness, role: &str) -> String {
    let status = json_of(h, &["ledger", "status", "--json"]);
    let workers = status["workers"].as_array().unwrap();
    let found = workers.iter().find(|w| w["worker"]["role"] == role);
    let worker = &found.unwrap_or_else(|| panic!("no {role}: {status}"))["worker"];
    worker["worker_id"].as_str().unwrap().to_string()
}

#[test]
fn a_resume_by_spawn_keeps_its_ticket_from_the_watchdog_and_claims_it() {
    let (h, session) = session_that_stopped_on_a_choice("tl-on-back");
    let back = ["--resume", session.as_str(), "--role", "back"];
    let resumed = h.run(&spawn_args("w1:p1", &back));
    assert!(resumed.status.success(), "{}", text(&resumed));
    ok(&h, &["ledger", "watch", "--once", "--force"]);
    let events = ok(&h, &["ledger", "events"]);
    assert!(events.contains("for T-2."), "{events}");
    assert!(!events.contains("for T-1."), "{events}");
    let claim = ok_as(&h, &worker_of(&h, "back"), &["ledger", "claim"]);
    assert!(claim.contains("T-1"), "{claim}");
}

#[test]
fn a_resume_by_spawn_that_cannot_get_its_ticket_takes_no_other() {
    let (h, session) = session_that_stopped_on_a_choice("tl-on-gone");
    let spawned = h.run(&spawn_args("w1:p1", &["opus", "--role", "second"]));
    assert!(spawned.status.success(), "{}", text(&spawned));
    let back = ["--resume", session.as_str(), "--role", "back"];
    let resumed = h.run(&spawn_args("w1:p1", &back));
    refused(&resumed, "worked on T-1");
}
