use std::process::{Child, Stdio};

use horch_core::messaging::mail::Mail;
use horch_core::taskledger::auto_spawn;
use horch_core::taskledger::model::Actor;
use horch_core::taskledger::runs::{self, NewRun};
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::Store;
use horch_e2e::harness::{wait_for, Harness};

struct Watch(Child);

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn fake(h: &Harness, args: &[&str]) {
    let mut cmd = std::process::Command::new(h.bin.join("herdr"));
    h.seal(&mut cmd);
    assert!(cmd.args(args).output().unwrap().status.success());
}

fn pane_status(h: &Harness, status: &str) {
    fake(
        h,
        &[
            "pane",
            "test-state",
            "w1:p1",
            "--text",
            "Ready",
            "--status",
            status,
            "--agent",
            "claude",
        ],
    );
}

fn idle_orchestrator(name: &str) -> Harness {
    let mut h = Harness::new(name);
    h.set("HORCH_WORKSPACE_ID", "w1");
    h.set("HORCH_NO_WATCHDOG", "1");
    h.set("HORCH_HEARTBEAT_SECS", "1");
    let db = h.root.join("ledger.sqlite3");
    h.set("HORCH_LEDGER_DB", db.to_string_lossy());
    fake(&h, &["workspace", "create", "--label", "orchestrator"]);
    pane_status(&h, "idle");
    let mailbox = h.state.join("herdr-orchestration-w1");
    std::fs::create_dir_all(&mailbox).unwrap();
    std::fs::write(mailbox.join("orchestrator.id"), "w1:p1").unwrap();
    h
}

fn run_with_1_startable_task(h: &Harness) -> Store {
    let mut store = Store::open(&h.root.join("ledger.sqlite3")).unwrap();
    let new = NewRun {
        slug: "beat".into(),
        workspace_id: Some("w1".into()),
        ..Default::default()
    };
    store
        .immediate(|tx| {
            let run = runs::create(tx, &h.project, &new)?;
            let task = NewTask::work("a", "a.md", "opus");
            tasks::add(tx, &run, &task, Actor::Orchestrator)?;
            auto_spawn::pause(tx, &run.run_id, Actor::Orchestrator, None)?;
            tx.execute("UPDATE runs SET check_every_s = 10", [])?;
            Ok(())
        })
        .unwrap();
    store
}

fn watch(h: &Harness) -> Watch {
    Watch(
        h.horch(&["ledger", "watch", "--run", "beat"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

fn woken(store: &Store) -> Vec<String> {
    let mut stmt = store
        .conn()
        .prepare("SELECT text FROM events WHERE kind = 'woke' AND text LIKE '%heartbeat%'")
        .unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

fn typed(h: &Harness) -> usize {
    h.calls_of("herdr")
        .iter()
        .filter(|c| c["argv"].to_string().contains("NOTE: heartbeat: "))
        .count()
}

fn passes(store: &Store) -> Option<String> {
    store
        .conn()
        .query_row("SELECT watchdog_checkin_at FROM runs", [], |r| r.get(0))
        .unwrap()
}

fn wait_for_3_more_passes(store: &Store) {
    let mut last = passes(store);
    for _ in 0..3 {
        last = wait_for("a watchdog pass", || {
            let now = passes(store);
            (now != last).then_some(now)
        });
    }
}

#[test]
fn the_watchdog_types_1_heartbeat_that_needs_no_acknowledgement() {
    let h = idle_orchestrator("heartbeat-watch");
    let store = run_with_1_startable_task(&h);
    let _watch = watch(&h);
    let first = wait_for("the heartbeat", || woken(&store).first().cloned());
    assert!(
        first.starts_with("Wake delivered to ")
            && first.ends_with("[horch] NOTE: heartbeat: startable T-1"),
        "{first}"
    );
    assert_eq!(typed(&h), 1);
    wait_for_3_more_passes(&store);
    assert_eq!(woken(&store).len(), 1, "the same lists wait 1800 s");
    assert_eq!(typed(&h), 1);
    let pending = Mail::under(&h.state, "w1").pending().unwrap();
    assert!(pending.is_empty(), "{pending:?}");
}
