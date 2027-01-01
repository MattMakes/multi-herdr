use std::process::{Child, Stdio};

use horch_core::runtime::machine::{self, Known};
use horch_e2e::harness::{wait_for, Harness};
use serde_json::Value;

use super::support::*;

const STEP: &str =
    "**Persona:** primary `codex-terra` · **Parallel:** yes\n**Kind:** report\n**Check:** none";

const TEAM: &str = "**Kind:** report\n**Check:** none\n**Member:** 1 x `codex-terra`\n**Member:** 1 x `codex-luna` · effort `high`\n**Teamwork:** together · at least 1";

const MAP: &str = "# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n| 01 | [Read](01.md) | |\n| 02 | [Measure](02.md) | 01 |\n| 03 | [Compare](03.md) | 02 |\n| 04 | [Pick](04.md) | 03 |\n| 05 | [Try](05.md) | 04 |\n| 06 | [Guide](06.md) | 05 |\n";

struct Watchdog(Child);

impl Watchdog {
    fn start(h: &Harness) -> Watchdog {
        let mut watch = h.horch(&["ledger", "watch"]);
        watch.stdout(Stdio::null()).stderr(Stdio::null());
        Watchdog(watch.spawn().unwrap())
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn story() -> Harness {
    let mut h = fleet("tl-steps", "exec,stay");
    let mut idle = machine::probe(&h.root, &Default::default(), None);
    (idle.cpus, idle.load_average_1m) = (Known::Known(16), Some(0.0));
    let file = h.root.join("machine.json");
    std::fs::write(&file, serde_json::to_string(&idle).unwrap()).unwrap();
    h.set("HORCH_MACHINE_FILE", file.to_string_lossy());
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
    for (name, fields) in [
        ("01", STEP),
        ("02", STEP),
        ("03", STEP),
        ("04", "**Orchestrator:** decide"),
        ("05", TEAM),
        ("06", STEP),
    ] {
        let body = format!(
            "# {name}: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\nWrite `{name}-{{member}}.md`.\n"
        );
        ticket(&h, name, &body);
    }
    ticket(&h, "MAP", MAP);
    let run = ["ledger", "run", "new", "alpha", "--check-every", "1"];
    ok(
        &h,
        &[&run[..], &["--max-attempts", "1", "--stall-rounds", "1000"]].concat(),
    );
    ok(&h, &["ledger", "add-map", "tickets/MAP.md"]);
    h
}

fn workers(h: &Harness) -> Vec<Value> {
    let status = json_of(h, &["ledger", "status", "--json"]);
    let workers = status["workers"].as_array().unwrap();
    workers.iter().map(|w| w["worker"].clone()).collect()
}

fn free_worker(h: &Harness, persona: &str) -> Value {
    wait_for(&format!("a new {persona}"), || {
        workers(h).into_iter().find(|w| {
            w["persona"] == persona && w["task_id"].is_null() && w["agent_pid"].is_number()
        })
    })
}

fn claim(h: &Harness, persona: &str, key: &str) -> (Value, String) {
    let worker = free_worker(h, persona);
    let claim = act(h, &worker, &["claim"]);
    assert!(claim.contains(&format!("Claimed {key} ")), "{claim}");
    (worker, claim)
}

fn act(h: &Harness, worker: &Value, args: &[&str]) -> String {
    let id = worker["worker_id"].as_str().unwrap();
    let o = as_worker(h, id, &[&["ledger"], args].concat());
    let events = || ok(h, &["ledger", "events"]);
    assert!(o.status.success(), "{args:?}: {}\n{}", text(&o), events());
    out(&o)
}

fn finish(h: &Harness, worker: &Value) {
    act(h, worker, &["finish"]);
    act(h, worker, &["done", "the report is written"]);
}

fn the_first_3_steps_run(h: &Harness) {
    for key in ["T-1", "T-2", "T-3"] {
        let (worker, _) = claim(h, "codex-terra", key);
        finish(h, &worker);
    }
}

fn assert_only_the_orchestrator_can_go_on(h: &Harness) {
    let step = "# 07: A\n\n<!-- horch-ticket: 1 -->\n**Orchestrator:** decide\n\nPick 1.\n";
    ticket(h, "07", step);
    let add = ["ledger", "add", "--file", "tickets/07.md", "--primary"];
    let said = ok(h, &[&add[..], &["codex-terra"]].concat());
    assert!(said.contains("T-7 queued for codex-terra"), "{said}");
    let before = workers(h).len();
    for _ in 0..2 {
        ok(h, &["ledger", "watch", "--once", "--force"]);
    }
    assert_eq!(workers(h).len(), before, "no worker starts for the step");
    let status = out(&h.run(&["ledger", "status"]));
    let command = "horch ledger orchestrator-step show T-4";
    assert!(status.contains(command), "{status}");
    ok(h, &["ledger", "cancel", "T-7", "not needed"]);
}

fn the_orchestrator_decides(h: &Harness) {
    let shown = ok(h, &["ledger", "orchestrator-step", "show", "T-4"]);
    assert!(shown.contains("Write `04-"), "{shown}");
    project_file(h, "choice.md", "Try design B.\n");
    let done = ["ledger", "orchestrator-step", "done", "T-4", "--result"];
    ok(h, &[&done[..], &["choice.md"]].concat());
}

fn the_agent_dies(worker: &Value) {
    let pid = worker["agent_pid"].as_u64().unwrap() as u32;
    let started = worker["agent_started"].as_u64().unwrap();
    assert!(horch_core::procid::signal_same(pid, started, 9));
}

#[test]
fn a_run_goes_through_a_step_of_the_orchestrator_and_a_team_after_a_restart() {
    let h = story();
    let before = Watchdog::start(&h);
    the_first_3_steps_run(&h);
    drop(before);
    assert_only_the_orchestrator_can_go_on(&h);

    let _after = Watchdog::start(&h);
    the_orchestrator_decides(&h);
    let (first, told) = claim(&h, "codex-terra", "T-8");
    assert!(told.contains("05-1.md"), "{told}");
    let (second, told) = claim(&h, "codex-luna", "T-9");
    let mate = format!(
        "T-8 running: Try (1 of 2). {}",
        first["role"].as_str().unwrap()
    );
    assert!(told.contains(&mate), "{told}");

    the_agent_dies(&second);
    finish(&h, &first);
    let (last, told) = claim(&h, "codex-terra", "T-6");
    for part in ["The team T-5 has no result of T-9", "1 attempts failed"] {
        assert!(told.contains(part), "{part}: {told}");
    }
    finish(&h, &last);
    ok(&h, &["ledger", "status"]);
}
