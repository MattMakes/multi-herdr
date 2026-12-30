use std::path::Path;

use horch_core::roster::{ExecRule, Roster};
use horch_core::routing::runs_on::Computer;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::auto_spawn;
use horch_core::taskledger::catch_up;
use horch_core::taskledger::gates::{self, Asked};
use horch_core::taskledger::map;
use horch_core::taskledger::model::{Actor, OutboxEvent};
use horch_core::taskledger::orchestrator_heartbeat::Lists;
use horch_core::taskledger::outbox::{self, Wake};
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::status;
use horch_core::taskledger::tasks::{self, GateAnswer, NewTask, Task};
use horch_core::taskledger::watchdog;
use horch_core::taskledger::Store;

const FIELDS: &str = "<!-- horch-ticket: 1 -->\n**Persona:** primary `rust-developer` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

fn ledger() -> (tempfile::TempDir, Store, Run) {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let run = store
        .immediate(|tx| {
            runs::create(
                tx,
                Path::new("/repo"),
                &NewRun {
                    slug: "r1".into(),
                    ..Default::default()
                },
            )
        })
        .unwrap();
    (dir, store, run)
}

fn write_map(dir: &Path, rows: &str) -> map::Map {
    for name in ["a", "b"] {
        std::fs::write(
            dir.join(format!("{name}.md")),
            format!("# 01: {name}\n\n{FIELDS}\n"),
        )
        .unwrap();
    }
    let path = dir.join("MAP.md");
    std::fs::write(
        &path,
        format!("# Map\n\n| # | Title | Blocked by | Gate |\n|---|---|---|---|\n{rows}"),
    )
    .unwrap();
    let selector = map::Selector::new(
        SkillCatalog::bundled().unwrap(),
        Roster::builtin().unwrap(),
        None,
        Computer::with_every_harness(),
    )
    .unwrap();
    map::read(&path, dir, &selector).unwrap()
}

fn add_map(store: &mut Store, run: &Run, parsed: map::Map) -> Vec<Task> {
    let items: Vec<(String, NewTask)> = parsed.items.into_iter().map(|i| (i.key, i.task)).collect();
    store
        .immediate(|tx| tasks::add_many(tx, run, &items, Actor::Orchestrator))
        .unwrap()
}

fn gated_world(rows: &str) -> (tempfile::TempDir, Store, Run, Vec<Task>) {
    let (dir, mut store, run) = ledger();
    let parsed = write_map(dir.path(), rows);
    let added = add_map(&mut store, &run, parsed);
    (dir, store, run, added)
}

fn task(store: &Store, run: &Run, name: &str) -> Task {
    tasks::resolve(store.conn(), &run.run_id, name).unwrap()
}

fn mark_done(store: &Store, run: &Run, name: &str) {
    let t = task(store, run, name);
    store
        .conn()
        .execute(
            "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
            [&t.task_id],
        )
        .unwrap();
}

fn send_gate_wakes(store: &Store, run: &Run) -> usize {
    let wakes = watchdog::gate_wakes(store.conn(), run).unwrap();
    let mut written = 0;
    for wake in wakes {
        let sent = outbox::write_now(store, &run.run_id, |_| Ok(Some(wake)));
        if matches!(sent.unwrap(), outbox::Written::New(_)) {
            written += 1;
        }
    }
    written
}

fn gate_rows(store: &Store, run: &Run) -> Vec<String> {
    let mut stmt = store
        .conn()
        .prepare("SELECT text FROM outbox WHERE run_id = ?1 AND key LIKE ?2 ORDER BY rowid")
        .unwrap();
    stmt.query_map(
        [run.run_id.as_str(), &format!("{}:held:gate:%", run.run_id)],
        |r| r.get(0),
    )
    .unwrap()
    .collect::<rusqlite::Result<Vec<String>>>()
    .unwrap()
}

#[test]
fn fu_c11_a_gate_cell_queues_the_task_held_at_the_gate() {
    let (_dir, store, run, _) = gated_world(
        "| 01 | [A](a.md) | | none |\n| 02 | [B](b.md) | 01 | Operator:  Ship the \t beta? |\n",
    );
    let a = task(&store, &run, "T-1");
    let b = task(&store, &run, "T-2");
    assert_eq!(a.held_reason, None);
    assert!(!a.is_gate_hold());
    assert_eq!(b.status, "queued");
    assert_eq!(b.held_reason.as_deref(), Some("gate: Ship the beta?"));
    assert!(b.is_gate_hold() && !b.is_operator_hold() && !b.is_parked());
}

#[test]
fn fu_c11_a_blank_gate_cell_queues_an_open_task() {
    let (_dir, store, run, _) = gated_world("| 01 | [A](a.md) | | |\n");
    assert_eq!(task(&store, &run, "T-1").held_reason, None);
}

#[test]
fn fu_c12_a_gate_hold_never_starts_and_keeps_the_run_unsettled() {
    let (_dir, store, run, _) = gated_world("| 01 | [A](a.md) | | operator: Go? |\n");
    let conn = store.conn();
    assert!(tasks::startable(conn, &run.run_id).unwrap().is_empty());
    assert!(tasks::plan_workers(conn, &run.run_id)
        .unwrap()
        .iter()
        .all(|p| p.spawn == 0));
    assert!(watchdog::attempt_held(conn, &run).unwrap().is_empty());
    let lists = Lists::read(conn, &run, "2026-12-15T00:00:00Z", &|_| None).unwrap();
    assert!(
        lists.startable.is_empty() && lists.operator.is_empty(),
        "{lists:?}"
    );
    assert!(!status::unsettled(conn, &run.run_id).unwrap().is_empty());
}

#[test]
fn fu_c12_status_keeps_queued_and_names_the_gate_and_the_release() {
    let (_dir, store, run, _) = gated_world("| 01 | [A](a.md) | | operator: Go? |\n");
    let report = status::report(store.conn(), &run).unwrap();
    let line = &report.tasks[0];
    assert_eq!(line.task.status, "queued");
    assert_eq!(
        line.waits.as_deref(),
        Some("waits at an operator gate: Go?. Open it with horch ledger requeue T-1 \"<reason>\"")
    );
    assert!(!report.complete);
}

#[test]
fn fu_c12_a_blocked_gate_stays_silent() {
    let (_dir, store, run, _) =
        gated_world("| 01 | [A](a.md) | | |\n| 02 | [B](b.md) | 01 | operator: Go? |\n");
    assert!(watchdog::gate_wakes(store.conn(), &run).unwrap().is_empty());
    assert_eq!(send_gate_wakes(&store, &run), 0);
}

#[test]
fn fu_c12_blocker_done_fires_exactly_one_gate_question() {
    let (_dir, store, run, _) =
        gated_world("| 01 | [A](a.md) | | |\n| 02 | [B](b.md) | 01 | operator: Go? |\n");
    mark_done(&store, &run, "T-1");
    let b = task(&store, &run, "T-2");
    let wakes = watchdog::gate_wakes(store.conn(), &run).unwrap();
    assert_eq!(
        wakes,
        vec![Wake::new(
            OutboxEvent::Held,
            format!("gate:{}", b.task_id),
            "[horch] QUESTION: T-2 waits at an operator gate: Go?. Its blockers are done. Ask the operator, then open the gate with horch ledger requeue T-2 \"<reason>\".",
        )
        .on_board("gate-ready".into())]
    );
    assert_eq!(send_gate_wakes(&store, &run), 1);
    assert_eq!(send_gate_wakes(&store, &run), 0);
    assert_eq!(gate_rows(&store, &run).len(), 1);
}

#[test]
fn fu_c12_a_phase_01_gate_fires_once_after_add_map() {
    let (_dir, store, run, _) = gated_world("| 01 | [A](a.md) | | operator: Go? |\n");
    assert_eq!(send_gate_wakes(&store, &run), 1);
    assert_eq!(send_gate_wakes(&store, &run), 0);
    let rows = gate_rows(&store, &run);
    assert!(
        rows[0].contains("Go?") && rows[0].contains("horch ledger requeue T-1 \"<reason>\""),
        "{rows:?}"
    );
}

#[test]
fn fu_c12_requeue_opens_the_gate() {
    let (_dir, mut store, run, _) = gated_world("| 01 | [A](a.md) | | operator: Go? |\n");
    let t = task(&store, &run, "T-1");
    let opened = store
        .immediate(|tx| tasks::requeue_by_operator(tx, &t, "operator said yes"))
        .unwrap();
    assert_eq!(opened.held_reason, None);
    assert_eq!(opened.status, "queued");
    let ready: Vec<String> = tasks::startable(store.conn(), &run.run_id)
        .unwrap()
        .iter()
        .map(Task::short)
        .collect();
    assert_eq!(ready, ["T-1"]);
    assert!(watchdog::gate_wakes(store.conn(), &run).unwrap().is_empty());
}

const DEFAULT_GATE: &str =
    "| 01 | [A](a.md) | | |\n| 02 | [B](b.md) | 01 | operator (default yes after 30s): Go? |\n";
const T0: &str = "2031-01-01T10:00:00Z";
const T0_DEADLINE: &str = "2031-01-01T10:00:30Z";
const LATER: &str = "2031-01-01T11:00:00Z";

fn opened_default_gate() -> (tempfile::TempDir, Store, Run) {
    let (dir, store, run, _) = gated_world(DEFAULT_GATE);
    mark_done(&store, &run, "T-1");
    assert_eq!(gates::open_ready(&store, &run, T0).unwrap().len(), 1);
    (dir, store, run)
}

fn set_status(store: &Store, run: &Run, name: &str, status: &str) {
    store
        .conn()
        .execute(
            "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
            [task(store, run, name).task_id.as_str(), status],
        )
        .unwrap();
}

fn wait_text(store: &Store, run: &Run, name: &str) -> String {
    let report = status::report(store.conn(), run).unwrap();
    let mut lines = report.tasks.into_iter();
    lines
        .find(|l| l.task.short() == name)
        .and_then(|l| l.waits)
        .unwrap()
}

#[test]
fn a_gate_cell_with_a_default_opens_with_its_time() {
    let (_dir, store, run) = opened_default_gate();
    let open = gates::pending(store.conn(), &run).unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].default, GateAnswer::Yes);
    assert_eq!(open[0].deadline_at.as_deref(), Some(T0_DEADLINE));
    let next = gates::next_deadline(store.conn(), &run).unwrap();
    assert_eq!(next.as_deref(), Some(T0_DEADLINE));
}

#[test]
fn an_open_default_gate_asks_1_question_with_its_default_and_its_commands() {
    let (_dir, store, run) = opened_default_gate();
    assert_eq!(send_gate_wakes(&store, &run), 1);
    assert_eq!(send_gate_wakes(&store, &run), 0);
    let rows = gate_rows(&store, &run);
    for part in [
        "[horch] QUESTION: T-2 waits at an operator gate: Go?",
        "no answer in 30 s, the default yes applies",
        "horch ledger gate ask T-2",
        "horch ledger gate answer T-2 yes|no",
        "Do not use a question tool",
    ] {
        assert!(rows[0].contains(part), "{part}: {rows:?}");
    }
}

#[test]
fn a_default_gate_asks_nothing_before_it_opens() {
    let (_dir, store, run, _) = gated_world(DEFAULT_GATE);
    assert_eq!(send_gate_wakes(&store, &run), 0);
    mark_done(&store, &run, "T-1");
    assert_eq!(send_gate_wakes(&store, &run), 0);
}

#[test]
fn a_reopened_default_gate_asks_again() {
    let (_dir, store, run) = opened_default_gate();
    assert_eq!(send_gate_wakes(&store, &run), 1);
    set_status(&store, &run, "T-1", "running");
    assert!(gates::open_ready(&store, &run, T0).unwrap().is_empty());
    assert_eq!(send_gate_wakes(&store, &run), 0);
    mark_done(&store, &run, "T-1");
    assert_eq!(gates::open_ready(&store, &run, LATER).unwrap().len(), 1);
    assert_eq!(send_gate_wakes(&store, &run), 1);
    assert_eq!(gate_rows(&store, &run).len(), 2);
}

#[test]
fn an_applied_default_writes_1_note_with_the_way_to_change_it() {
    let (_dir, store, run) = opened_default_gate();
    for _ in 0..2 {
        gates::settle_due(&store, &run, LATER).unwrap();
    }
    let rows = outbox::of_run(store.conn(), &run.run_id).unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let note = &rows[0].text;
    assert!(
        note.starts_with("[horch] NOTE: The gate of T-2 got no answer in 30 s"),
        "{note}"
    );
    assert!(note.contains("horch ledger gate answer T-2 no"), "{note}");
}

#[test]
fn a_default_yes_releases_the_task_while_automatic_spawning_is_paused() {
    let (_dir, mut store, run) = opened_default_gate();
    store
        .immediate(|tx| auto_spawn::pause(tx, &run.run_id, Actor::Orchestrator, None))
        .unwrap();
    assert_eq!(
        gates::settle_due(&store, &run, T0_DEADLINE).unwrap().len(),
        1
    );
    let ready = tasks::startable(store.conn(), &run.run_id).unwrap();
    assert_eq!(ready.iter().map(Task::short).collect::<Vec<_>>(), ["T-2"]);
}

#[test]
fn an_open_default_gate_restarts_a_dead_watchdog() {
    let (_dir, store, run, _) = gated_world(DEFAULT_GATE);
    assert!(!watchdog::needs_restart(store.conn(), &run).unwrap());
    mark_done(&store, &run, "T-1");
    assert!(watchdog::needs_restart(store.conn(), &run).unwrap());
    gates::open_ready(&store, &run, T0).unwrap();
    assert!(watchdog::needs_restart(store.conn(), &run).unwrap());
    gates::settle_due(&store, &run, LATER).unwrap();
    assert!(!watchdog::needs_restart(store.conn(), &run).unwrap());
}

#[test]
fn status_names_the_blocker_and_then_the_deadline_of_a_default_gate() {
    let (_dir, store, run, _) = gated_world(DEFAULT_GATE);
    assert_eq!(
        wait_text(&store, &run, "T-2"),
        "waits at an operator gate: Go?. It opens when T-1 is done. The default yes applies 30 s after that"
    );
    mark_done(&store, &run, "T-1");
    gates::open_ready(&store, &run, T0).unwrap();
    assert_eq!(
        wait_text(&store, &run, "T-2"),
        format!("waits at an operator gate: Go?. The default yes applies at {T0_DEADLINE}. Answer it with horch ledger gate answer T-2 yes|no")
    );
}

#[test]
fn a_fan_out_gate_names_add_map_into_and_not_requeue() {
    let (_dir, store, run, _) = gated_world("| 01 | [A](a.md) | | operator: Go? |\n");
    let ticket = format!("# 01: a\n\n{FIELDS}\n**Fan-out:** `x/MAP.md`\n**Team:** `dev`\n");
    store
        .conn()
        .execute("UPDATE tasks SET ticket_snapshot = ?1", [&ticket])
        .unwrap();
    assert_eq!(send_gate_wakes(&store, &run), 1);
    let question = gate_rows(&store, &run).remove(0);
    for text in [question, wait_text(&store, &run, "T-1")] {
        assert!(
            text.contains("horch ledger add-map x/MAP.md --into T-1") && !text.contains("requeue"),
            "{text}"
        );
    }
}

#[test]
fn a_digest_leaves_out_the_question_of_a_gate_that_waits_again() {
    let digest_of = |store: &mut Store, run: &Run, dir: &Path| {
        store
            .immediate(|tx| catch_up::collect(tx, run, None, dir))
            .unwrap()
            .unwrap();
        outbox::undelivered(store.conn(), outbox::Scope::Run(&run.run_id))
            .unwrap()
            .remove(0)
            .text
    };
    let (dir, mut store, run) = opened_default_gate();
    send_gate_wakes(&store, &run);
    set_status(&store, &run, "T-1", "running");
    let digest = digest_of(&mut store, &run, dir.path());
    assert!(digest.contains("0 still hold"), "{digest}");

    let (dir, mut store, run) = opened_default_gate();
    send_gate_wakes(&store, &run);
    let digest = digest_of(&mut store, &run, dir.path());
    assert!(digest.contains("1 still hold"), "{digest}");
}

#[test]
fn an_ask_before_the_deadline_gives_the_operator_the_full_time_again() {
    let (_dir, store, run) = opened_default_gate();
    let id = task(&store, &run, "T-2").task_id;
    let (gate, asked) = gates::ask(&store, &run, &id, "2031-01-01T10:00:29Z").unwrap();
    assert_eq!(asked, Asked::TimeRestarted);
    assert_eq!(gate.deadline_at.as_deref(), Some("2031-01-01T10:00:59Z"));
    assert!(gates::settle_due(&store, &run, T0_DEADLINE)
        .unwrap()
        .is_empty());
}

#[test]
fn a_codex_orchestrator_may_run_the_gate_commands_and_a_codex_worker_may_not() {
    let roster = Roster::builtin().unwrap();
    let allows = |rules: &[ExecRule], command: &str| {
        let quoted: Vec<String> = command.split(' ').map(|w| format!("\"{w}\"")).collect();
        let command = quoted.join(", ");
        rules.iter().any(|r| {
            command
                .strip_prefix(&r.pattern)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(", "))
        })
    };
    for command in ["horch ledger gate ask", "horch ledger gate answer"] {
        assert!(allows(roster.orchestrator_exec_rules(), command));
        assert!(!allows(roster.exec_rules(), command));
    }
}
