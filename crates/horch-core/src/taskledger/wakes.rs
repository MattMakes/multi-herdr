use anyhow::{Context, Result};
use rusqlite::{Connection, Transaction};

use super::debug;
use super::finish::group::with_no_open_task;
use super::gates::{self, Gate};
use super::model::{EventKind, OutboxEvent, TaskStatus};
use super::orchestrator_steps;
use super::outbox::{self, Wake};
use super::runs::Run;
use super::safeguard;
use super::sql_words;
use super::status;
use super::stop::ReapReport;
use super::tasks::{self, GateAnswer, Task, ONE_OFF_TICKET};
use super::teams;
use super::util;
use super::watchdog::{self, Checked};
use super::workers::{self, Preclaim};
use crate::workspace::paneshell::shell_word;

pub enum Cause<'a> {
    Settled,
    Stuck,
    Dependents {
        blocker: &'a str,
    },
    ReviewsIn {
        parent: &'a str,
        author: &'a str,
    },
    HeldAfterAttempts {
        task_id: &'a str,
    },
    Reaped(&'a ReapReport),
    NoProgress(&'a Checked),
    Suspect(&'a Checked),
    TriageQueued {
        task: &'a str,
    },
    ErrorReported {
        task_id: &'a str,
    },
    SlowClaim {
        preclaim: &'a Preclaim,
        pane_status: &'a str,
    },
    EndedBeforeClaim(&'a [Preclaim]),
}

pub fn decide(tx: &Transaction, run: &Run, cause: &Cause) -> Result<Option<Wake>> {
    match *cause {
        Cause::Settled => settled(tx, run),
        Cause::Stuck => stuck(tx, run),
        Cause::Dependents { blocker } => dependents(tx, run, blocker),
        Cause::ReviewsIn { parent, author } => reviews_in(tx, run, parent, author).map(Some),
        Cause::HeldAfterAttempts { task_id } => {
            Ok(held_after_attempts(tx, &tasks::get(tx, task_id)?))
        }
        Cause::Reaped(report) => Ok(Some(reaped(tx, run, report))),
        Cause::NoProgress(checked) => Ok(Some(no_progress(run, checked))),
        Cause::Suspect(checked) => Ok(Some(suspect(checked))),
        Cause::TriageQueued { task } => Ok(Some(triage_queued(task))),
        Cause::ErrorReported { task_id } => error_reported(tx, run, task_id).map(Some),
        Cause::SlowClaim {
            preclaim,
            pane_status,
        } => Ok(Some(slow_claim(preclaim, pane_status))),
        Cause::EndedBeforeClaim(swept) => Ok(ended_before_claim(tx, run, swept)),
    }
}

fn tagged(text: &str) -> String {
    format!("[horch] {text}")
}

fn settled(conn: &Connection, run: &Run) -> Result<Option<Wake>> {
    let Some(line) = settled_line(conn, run)? else {
        return Ok(None);
    };
    let board = outbox::board(conn, &run.run_id, false)?;
    Ok(Some(
        Wake::new(OutboxEvent::Settled, "run", tagged(&line)).on_board(board),
    ))
}

fn settled_line(conn: &Connection, run: &Run) -> Result<Option<String>> {
    if !status::unsettled(conn, &run.run_id)?.is_empty() {
        return Ok(None);
    }
    let all = tasks::of_run(conn, &run.run_id)?;
    let cancelled = TaskStatus::Cancelled.as_str();
    if !all.is_empty() && all.iter().all(|t| t.status == cancelled) {
        return Ok(Some(format!(
            "NOTE: All {} tasks were cancelled and nothing landed. Run horch ledger status, then close the run with horch ledger run close --run {} and report to the operator.",
            all.len(),
            shell_word(&run.slug)
        )));
    }
    Ok(Some(format!(
        "NOTE: All tasks are done. Run horch ledger status, verify the run, then close it with horch ledger run close --run {} and report to the operator.",
        shell_word(&run.slug)
    )))
}

fn stuck(conn: &Connection, run: &Run) -> Result<Option<Wake>> {
    let Some(text) = stuck_line(conn, run) else {
        return Ok(None);
    };
    let line = tagged(&text);
    let subject = format!("stuck:{}", last_state_change(conn, run)?);
    let prefix = format!("{}:{}:{subject}:", run.run_id, OutboxEvent::Held.as_str());
    if outbox::last_text(conn, &run.run_id, &prefix)?.as_deref() == Some(line.as_str()) {
        return Ok(None);
    }
    let board = outbox::board(conn, &run.run_id, true)?;
    Ok(Some(
        Wake::new(OutboxEvent::Held, subject, line).on_board(board),
    ))
}

fn last_state_change(conn: &Connection, run: &Run) -> Result<i64> {
    let kinds = sql_words::list(&[
        EventKind::Claimed,
        EventKind::Done,
        EventKind::Unlanded,
        EventKind::Requeued,
        EventKind::Cancelled,
        EventKind::Blocked,
    ]);
    Ok(conn.query_row(
        &format!(
            "SELECT coalesce(max(event_id), 0) FROM events
              WHERE run_id = ?1 AND task_id IS NOT NULL AND mail_id IS NULL AND kind IN ({kinds})"
        ),
        [&run.run_id],
        |r| r.get(0),
    )?)
}

fn stuck_line(conn: &Connection, run: &Run) -> Option<String> {
    let open: Vec<Task> = tasks::of_run(conn, &run.run_id)
        .ok()?
        .into_iter()
        .filter(|t| matches!(t.status.as_str(), "queued" | "running" | "landing"))
        .collect();
    if open.is_empty() || !tasks::startable(conn, &run.run_id).ok()?.is_empty() {
        return None;
    }
    if !gates::pending(conn, run).ok()?.is_empty() {
        return None;
    }
    let is_for_the_orchestrator = !orchestrator_steps::open(conn, run).ok()?.is_empty()
        || !with_no_open_task(conn, &run.run_id).ok()?.is_empty();
    if is_for_the_orchestrator {
        return None;
    }
    let now = util::now();
    let live = workers::of_run(conn, &run.run_id).ok()?.iter().any(|w| {
        w.kind == "worker"
            && w.status().is_ok_and(|s| s.is_live())
            && !workers::is_stale(w, run.heartbeat_stale_s, &now)
    });
    if live {
        return None;
    }
    let waits = tasks::waits(conn, &run.run_id).ok()?;
    let parts: Vec<String> = open
        .iter()
        .map(|t| {
            match (
                &t.held_reason,
                waits.iter().find(|(w, _)| w.task_id == t.task_id),
            ) {
                (Some(r), _) => format!("{} is held ({r})", t.short()),
                (None, Some((_, w))) => format!("{}: {w}", t.short()),
                (None, None) => format!("{} is {}", t.short(), t.status),
            }
        })
        .collect();
    Some(format!(
        "NOTE: the run is stuck: {}. No worker is live and no task can start.",
        parts.join("; ")
    ))
}

fn dependents(conn: &Connection, run: &Run, blocker: &str) -> Result<Option<Wake>> {
    let t = tasks::resolve(conn, &run.run_id, blocker)?;
    let waiting = tasks::dependents(conn, &t.task_id)?;
    let Some(first) = waiting.first() else {
        return Ok(None);
    };
    let task = t.short();
    let names: Vec<String> = waiting.iter().map(|t| t.short()).collect();
    let (event, text) = if t.is_parked() {
        let text = format!(
            "NOTE: {} {}: {task} is parked unlanded. Run horch ledger requeue {task} to resume it.",
            names.join(", "),
            if names.len() == 1 { "waits" } else { "wait" }
        );
        (OutboxEvent::Held, text)
    } else {
        let text = format!(
            "NOTE: {task} was cancelled. {} wait for it. Run horch ledger unblock {} --from {task}, or cancel them, or requeue {task}.",
            names.join(", "),
            first.short()
        );
        (OutboxEvent::Cancelled, text)
    };
    Ok(Some(
        Wake::new(event, task, tagged(&text)).on_board(watchdog::blocker_state(&t)),
    ))
}

fn reviews_in(conn: &Connection, run: &Run, parent: &str, author: &str) -> Result<Wake> {
    let parent = tasks::resolve(conn, &run.run_id, parent)?;
    let p = parent.short();
    let text = format!(
        "NOTE: The reviews of {p} are in. Make sure {author} runs horch ledger finish: horch tell {} \"[orchestrator] NOTE: The reviews of {p} are in. Run horch ledger finish.\"",
        shell_word(author)
    );
    Ok(Wake::new(OutboxEvent::ReviewsIn, p, tagged(&text))
        .on_board(watchdog::review_round(conn, &parent.task_id)?))
}

pub(super) fn gate_question(task: &Task, question: &str, with_default: Option<&Gate>) -> Wake {
    let asks = format!(
        "QUESTION: {t} waits at an operator gate: {question}. Its blockers are done.",
        t = task.short()
    );
    let (next, board) = match with_default {
        None => (gate_release(task), watchdog::GATE_READY.to_string()),
        Some(gate) => (
            question_with_default(gate),
            format!(
                "{}:{}",
                watchdog::GATE_READY,
                gate.ready_at.as_deref().unwrap_or_default()
            ),
        ),
    };
    let subject = format!("gate:{}", task.task_id);
    Wake::new(
        OutboxEvent::Held,
        subject,
        tagged(&format!("{asks} {next}")),
    )
    .on_board(board)
}

pub(super) fn gate_release(task: &Task) -> String {
    let t = task.short();
    match gates::fan_out_map(task) {
        Some(map) => format!(
            "Ask the operator, then queue the tickets of its map (write a ' in the answer as '\\'') with {}.",
            gates::expansion_command(task, &map)
        ),
        None => format!(
            "Ask the operator, then open the gate with horch ledger requeue {t} \"<reason>\"."
        ),
    }
}

fn question_with_default(gate: &Gate) -> String {
    format!(
        "With no answer in {s} s, the default {default} applies. Run horch ledger gate ask {t}, print the question, the default and the time, and end your turn. Do not use a question tool. On an answer, run horch ledger gate answer {t} yes|no. horch ledger requeue {t} \"<reason>\" also says yes, and horch ledger cancel {t} \"<reason>\" also says no.",
        s = gate.timeout_s,
        default = gate.default.as_str(),
        t = gate.task.short()
    )
}

pub(super) fn gate_default_applied(gate: &Gate) -> Wake {
    let t = gate.task.short();
    let (result, other) = match gate.default {
        GateAnswer::Yes => ("is queued", GateAnswer::No),
        GateAnswer::No => ("is cancelled", GateAnswer::Yes),
    };
    let text = format!(
        "NOTE: The gate of {t} got no answer in {} s, so its default {} applies: {}. {t} {result}. To change that, run horch ledger gate answer {t} {}.",
        gate.timeout_s,
        gate.default.as_str(),
        gate.task.gate_question().unwrap_or_default(),
        other.as_str()
    );
    never_repeated(OutboxEvent::Held, &text)
}

fn held_after_attempts(conn: &Connection, task: &Task) -> Option<Wake> {
    let held = task.held_reason.as_deref()?;
    if task.is_parked() || task.is_operator_hold() || task.is_gate_hold() {
        return None;
    }
    let ends = tasks::attempt_ends(conn, task).unwrap_or_default();
    let team = teams::members_done(conn, task).ok().flatten();
    let repair = match task.task_file.as_deref() {
        Some(ONE_OFF_TICKET) => format!(
            "repeat it with the same ticket (horch ledger requeue {} --same \"<why>\"), because it has no ticket file to change",
            task.short()
        ),
        _ => format!(
            "change the ticket and refresh it (horch ledger refresh {})",
            task.short()
        ),
    };
    let question = format!(
        "QUESTION: {t} is held: {held} ({}). {}Decide: send the evidence to a researcher (horch ledger add --file <ticket> --primary researcher), {repair}, {}or cancel it (horch ledger cancel {t} \"<reason>\"). After a change, the last step is horch ledger requeue {t} \"<reason>\". Spawn no replacement.",
        ends.join("; "),
        team.map(|team| format!("{team}. ")).unwrap_or_default(),
        fallback_choice(task).unwrap_or_default(),
        t = task.short()
    );
    Some(
        Wake::new(OutboxEvent::Held, task.task_id.clone(), tagged(&question))
            .on_board(watchdog::held_state(task)),
    )
}

fn fallback_choice(task: &Task) -> Option<String> {
    let fallback = task.fallback_persona.as_deref()?;
    task.has_unused_fallback().then(|| {
        format!(
            "move it to its fallback {fallback} (horch ledger fallback {} \"<reason>\"), ",
            task.short()
        )
    })
}

fn reaped(conn: &Connection, run: &Run, report: &ReapReport) -> Wake {
    let worker_id = report.stop.worker_id.as_str();
    if let Some(question) = held_question(conn, worker_id) {
        return question;
    }
    let who = report.stop.role.as_deref().unwrap_or(worker_id);
    let persona = report.persona.as_deref().unwrap_or("the same persona");
    let next = if run.auto_spawn_paused {
        let persona = shell_word(persona);
        format!("Spawn: horch spawn {persona} --replaces {worker_id}")
    } else {
        "horch spawns its next worker.".to_string()
    };
    let text = format!("NOTE: {who} was reaped and its task is queued again. {next}");
    Wake::new(OutboxEvent::Reaped, worker_id, tagged(&text))
}

fn held_question(conn: &Connection, worker_id: &str) -> Option<Wake> {
    let w = workers::get(conn, worker_id).ok()?;
    let task = tasks::get(conn, w.task_id.as_deref()?).ok()?;
    safeguard::held_question(&task).or_else(|| held_after_attempts(conn, &task))
}

fn no_progress(run: &Run, c: &Checked) -> Wake {
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    let on = c.task.as_deref().unwrap_or("its task");
    let text = format!(
        "NOTE: {who} on {on} shows no progress ({}). The watchdog reaps it in about {} min if nothing moves. \
         Ask it for an update: horch tell {} \"[orchestrator] QUESTION: What is your status?\"",
        c.note,
        (run.stall_rounds - c.round) * run.check_every_s / 60,
        shell_word(who)
    );
    never_repeated(OutboxEvent::Held, &text)
}

fn suspect(c: &Checked) -> Wake {
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    let on = c.task.as_deref().unwrap_or("its task");
    let text = format!(
        "NOTE: {who} on {on} may be stuck in pane {}: {}. The watchdog reaps it at the next check unless something else moves.",
        c.pane_id.as_deref().unwrap_or("unknown"),
        c.note
    );
    never_repeated(OutboxEvent::Held, &text)
}

fn triage_queued(task: &str) -> Wake {
    let text = format!(
        "NOTE: worktree triage queued {task} (FINISH). It inherits its worktree. Spawn a worker for it."
    );
    never_repeated(OutboxEvent::Startable, &text)
}

fn error_reported(conn: &Connection, run: &Run, task_id: &str) -> Result<Wake> {
    let task = tasks::get(conn, task_id)?;
    let reporter = task
        .parent_task_id
        .as_deref()
        .context("the task names no reporter")?;
    let next = if run.auto_spawn_paused {
        format!("Spawn: horch spawn {}", debug::PERSONA)
    } else {
        "horch spawns its worker.".to_string()
    };
    let text = format!(
        "NOTE: {} reported an error outside its task. {} is queued for {}: {}. {next}",
        tasks::get(conn, reporter)?.short(),
        task.short(),
        debug::PERSONA,
        task.title
    );
    let subject = format!("debug:{task_id}");
    Ok(Wake::new(OutboxEvent::Startable, subject, tagged(&text)))
}

fn never_repeated(event: OutboxEvent, text: &str) -> Wake {
    Wake::new(event, util::new_id(), tagged(text))
}

fn slow_claim(p: &Preclaim, pane_status: &str) -> Wake {
    let text = format!(
        "NOTE: {}. Look at its pane {} (herdr status {pane_status}): it may wait at a login, trust or quota prompt.",
        p.note,
        p.worker.pane_id.as_deref().unwrap_or("(none)")
    );
    let subject = format!("asked:{}", p.worker.worker_id);
    Wake::new(OutboxEvent::UnclaimedSpawn, subject, tagged(&text))
}

fn ended_before_claim(conn: &Connection, run: &Run, swept: &[Preclaim]) -> Option<Wake> {
    let (names, ids): (Vec<String>, Vec<&str>) = swept
        .iter()
        .filter_map(|p| {
            let status = p.ended.as_deref()?;
            let name = format!("{} ({status}: {})", p.worker.label(), p.note);
            Some((name, p.worker.worker_id.as_str()))
        })
        .unzip();
    if ids.is_empty() {
        return None;
    }
    let text = format!(
        "NOTE: These workers ended before they claimed a task: {}. {}",
        names.join(", "),
        spawn_advice(conn, run).unwrap_or_default()
    );
    let subject = format!("ended:{}", ids.join(","));
    Some(Wake::new(
        OutboxEvent::UnclaimedSpawn,
        subject,
        tagged(text.trim_end()),
    ))
}

fn spawn_advice(conn: &Connection, run: &Run) -> Option<String> {
    if !run.auto_spawn_paused {
        return None;
    }
    let plan = tasks::plan_workers(conn, &run.run_id).ok()?;
    let spawn: Vec<String> = plan
        .iter()
        .filter(|p| p.spawn > 0)
        .map(|p| {
            if p.replaces.is_empty() {
                format!("{} x{}", p.persona, p.spawn)
            } else {
                format!(
                    "{} x{} (--replaces {})",
                    p.persona,
                    p.spawn,
                    p.replaces.join(", ")
                )
            }
        })
        .collect();
    if spawn.is_empty() {
        return None;
    }
    let ready: Vec<String> = tasks::startable(conn, &run.run_id)
        .map(|v| v.iter().map(|t| t.short()).collect())
        .unwrap_or_default();
    Some(format!(
        "Tasks can start: {}. Spawn: {}.",
        ready.join(", "),
        spawn.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::taskledger::model::{Actor, WorkerStatus};
    use crate::taskledger::outbox::Written;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::stop::StopReport;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::{MessageEvent, NewWorker, Subject};
    use crate::taskledger::Store;

    fn world() -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, Path::new("/repo"), &new))
            .unwrap();
        (dir, store, run)
    }

    fn add(store: &mut Store, run: &Run, name: &str) -> Task {
        let t = NewTask::work(name, &format!("tickets/{name}.md"), "dev");
        store
            .immediate(|tx| tasks::add(tx, run, &t, Actor::Orchestrator))
            .unwrap()
    }

    fn set_status(store: &Store, task: &Task, status: &str) {
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                [task.task_id.as_str(), status],
            )
            .unwrap();
    }

    fn decided(store: &mut Store, run: &Run, cause: Cause) -> Option<Wake> {
        store.immediate(|tx| decide(tx, run, &cause)).unwrap()
    }

    fn settled_note(store: &mut Store, run: &Run) -> Option<String> {
        decided(store, run, Cause::Settled).map(|w| w.text)
    }

    const CASES: &[(&str, bool, Option<&str>, bool)] = &[
        ("open", true, None, false),
        ("landing", true, None, false),
        ("landed", true, None, false),
        ("cleanup_failed", true, None, false),
        ("unlanded", true, None, false),
        ("unlanded", true, Some("KEEP"), true),
        ("unlanded", false, None, true),
        ("abandoned", true, None, false),
        ("abandoned", false, None, true),
        ("cleaned", false, None, true),
        ("archived", false, None, true),
        ("trashed", false, None, true),
    ];

    #[test]
    fn trf_15_settled_wake_agrees_with_status_and_run_close() {
        for &(status, on_disk, decision, settled) in CASES {
            let (dir, mut store, run) = world();
            let task = add(&mut store, &run, "alpha");
            let wt = dir.path().join("wt");
            if on_disk {
                std::fs::create_dir(&wt).unwrap();
            }
            set_status(&store, &task, "done");
            store
                .conn()
                .execute(
                    "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, decision, origin, created_at)
                     VALUES ('wt1', ?1, '/repo', ?2, 'fleet/a', 'main', ?3, ?4, 'native', '2000-01-01T00:00:00Z')",
                    (&task.task_id, wt.to_string_lossy().to_string(), status, decision),
                )
                .unwrap();
            let case = (status, on_disk, decision);
            let note = settled_note(&mut store, &run);
            assert_eq!(note.is_some(), settled, "{case:?}");
            let board = status::report(store.conn(), &run).unwrap();
            assert_eq!(board.complete, settled, "{case:?}");
            let closed = runs::close_run(store.conn(), &run, None);
            assert_eq!(closed.is_ok(), settled, "{case:?}: {closed:?}");
        }
    }

    fn run_with_statuses(statuses: &[&str]) -> (tempfile::TempDir, Store, Run) {
        let (dir, mut store, run) = world();
        for (n, status) in statuses.iter().enumerate() {
            let task = add(&mut store, &run, &format!("t{n}"));
            set_status(&store, &task, status);
        }
        (dir, store, run)
    }

    #[test]
    fn fu_a32_an_all_cancelled_run_says_nothing_landed() {
        let (_dir, mut store, run) = run_with_statuses(&["cancelled", "cancelled"]);
        let note = settled_note(&mut store, &run).unwrap();
        assert!(!note.contains("All tasks are done"), "{note}");
        assert!(note.contains("All 2 tasks were cancelled"), "{note}");
        assert!(note.contains("nothing landed"), "{note}");
        assert!(note.contains("horch ledger run close --run r1"), "{note}");
    }

    #[test]
    fn fu_a32_a_run_with_a_done_task_still_says_all_tasks_are_done() {
        let (_dir, mut store, run) = run_with_statuses(&["done", "cancelled"]);
        let note = settled_note(&mut store, &run).unwrap();
        assert!(note.contains("All tasks are done"), "{note}");
    }

    fn stalled() -> Checked {
        Checked {
            worker_id: "w-1".into(),
            role: Some("dev-1".into()),
            task: Some("T-1".into()),
            verdict: "no_progress".into(),
            round: 1,
            note: "its helper was reaped after a Spawn".into(),
            changed: false,
            first_stall: true,
            pane_id: Some("p-4".into()),
            nudge: false,
            permission: None,
            notice: None,
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_of_a_wake_quote_the_value() {
        const VALUE: &str = "a $(b) `c` d'e";
        const WORD: &str = "'a $(b) `c` d'\\''e'";
        let has = |wake: Wake, command: String| {
            assert!(wake.text.contains(&command), "{command}\n{}", wake.text);
        };
        for status in ["done", "cancelled"] {
            let (_dir, mut store, mut run) = run_with_statuses(&[status]);
            run.slug = VALUE.into();
            let wake = decided(&mut store, &run, Cause::Settled).unwrap();
            has(wake, format!("run close --run {WORD} and"));
        }
        let (_dir, mut store, mut run) = run_with_statuses(&["running"]);
        let wake = reviews_in(store.conn(), &run, "T-1", VALUE).unwrap();
        has(wake, format!("horch tell {WORD} \"[orchestrator] NOTE"));
        let mut checked = stalled();
        checked.role = Some(VALUE.into());
        let wake = decided(&mut store, &run, Cause::NoProgress(&checked)).unwrap();
        has(wake, format!("horch tell {WORD} \"[orchestrator] QUESTION"));
        run.auto_spawn_paused = true;
        let report = ReapReport {
            stop: StopReport {
                worker_id: "w-1".into(),
                role: Some("dev-1".into()),
                steps: Vec::new(),
                requeued: None,
            },
            persona: Some(VALUE.into()),
        };
        let wake = decided(&mut store, &run, Cause::Reaped(&report)).unwrap();
        has(wake, format!("horch spawn {WORD} --replaces w-1"));
    }

    #[test]
    fn the_event_of_a_stall_does_not_depend_on_the_words_of_its_note() {
        let (_dir, mut store, run) = world();
        let checked = stalled();
        for cause in [Cause::NoProgress(&checked), Cause::Suspect(&checked)] {
            let wake = decided(&mut store, &run, cause).unwrap();
            assert_eq!(wake.event, OutboxEvent::Held, "{}", wake.text);
        }
    }

    #[test]
    fn trf_21_stall_and_triage_wakes_are_never_deduplicated() {
        let (_dir, store, run) = world();
        let checked = stalled();
        for cause in [
            Cause::NoProgress(&checked),
            Cause::Suspect(&checked),
            Cause::TriageQueued { task: "T-1" },
        ] {
            for _ in 0..2 {
                let written =
                    outbox::write_now(&store, &run.run_id, |tx| decide(tx, &run, &cause)).unwrap();
                assert!(matches!(written, Written::New(_)), "{written:?}");
            }
        }
    }

    #[test]
    fn a_blocker_that_nothing_waits_for_wakes_nobody() {
        let (_dir, mut store, run) = run_with_statuses(&["cancelled"]);
        let cause = Cause::Dependents { blocker: "T-1" };
        assert_eq!(decided(&mut store, &run, cause), None);
    }

    #[test]
    fn a_reaped_worker_names_its_replacement_only_while_automatic_spawning_is_paused() {
        let (_dir, mut store, mut run) = world();
        let report = ReapReport {
            stop: StopReport {
                worker_id: "w-1".into(),
                role: Some("dev-1".into()),
                steps: Vec::new(),
                requeued: None,
            },
            persona: Some("dev".into()),
        };
        for (paused, next) in [
            (false, "horch spawns its next worker."),
            (true, "Spawn: horch spawn dev --replaces w-1"),
        ] {
            run.auto_spawn_paused = paused;
            let wake = decided(&mut store, &run, Cause::Reaped(&report)).unwrap();
            assert_eq!(wake.event, OutboxEvent::Reaped);
            assert_eq!(
                wake.text,
                format!("[horch] NOTE: dev-1 was reaped and its task is queued again. {next}")
            );
        }
    }

    #[test]
    fn fu_a04_an_operator_hold_gets_no_held_question() {
        let (_dir, mut store, run) = world();
        let t = add(&mut store, &run, "a");
        let held = store.immediate(|tx| tasks::hold(tx, &t, "wait")).unwrap();
        let cause = || Cause::HeldAfterAttempts {
            task_id: &held.task_id,
        };
        assert_eq!(decided(&mut store, &run, cause()), None);
        store
            .conn()
            .execute("UPDATE tasks SET held_reason = '2 attempts failed'", [])
            .unwrap();
        assert!(decided(&mut store, &run, cause()).is_some());
    }

    fn held_text(store: &mut Store, run: &Run, task: &Task) -> String {
        store
            .conn()
            .execute(
                "UPDATE tasks SET held_reason = '3 attempts failed' WHERE task_id = ?1",
                [&task.task_id],
            )
            .unwrap();
        let cause = Cause::HeldAfterAttempts {
            task_id: &task.task_id,
        };
        decided(store, run, cause).unwrap().text
    }

    #[test]
    fn a_held_question_offers_research_a_new_ticket_and_cancel_then_names_requeue() {
        let (_dir, mut store, run) = world();
        let t = add(&mut store, &run, "a");
        assert_eq!(
            held_text(&mut store, &run, &t),
            "[horch] QUESTION: T-1 is held: 3 attempts failed (). Decide: \
             send the evidence to a researcher (horch ledger add --file <ticket> --primary researcher), \
             change the ticket and refresh it (horch ledger refresh T-1), \
             or cancel it (horch ledger cancel T-1 \"<reason>\"). \
             After a change, the last step is horch ledger requeue T-1 \"<reason>\". \
             Spawn no replacement."
        );
    }

    #[test]
    fn a_held_question_offers_the_fallback_only_while_it_is_not_in_use() {
        let (_dir, mut store, run) = world();
        let mut new = NewTask::work("a", "a.md", "dev");
        new.fallback = Some("opus".into());
        let t = store
            .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        let offer = "refresh it (horch ledger refresh T-1), \
                     move it to its fallback opus (horch ledger fallback T-1 \"<reason>\"), \
                     or cancel it";
        let before = held_text(&mut store, &run, &t);
        assert!(before.contains(offer), "{before}");

        let moved = store
            .immediate(|tx| tasks::fallback(tx, &t, "2 stalls"))
            .unwrap();
        let after = held_text(&mut store, &run, &moved);
        assert!(!after.contains("fallback"), "{after}");
    }

    fn stuck_notice(store: &Store, run: &Run) -> Written {
        outbox::write_now(store, &run.run_id, |tx| decide(tx, run, &Cause::Stuck)).unwrap()
    }

    fn stuck_run() -> (tempfile::TempDir, Store, Run) {
        let (dir, mut store, run) = world();
        let held = add(&mut store, &run, "held");
        store
            .immediate(|tx| tasks::hold(tx, &held, "wait"))
            .unwrap();
        let first = stuck_notice(&store, &run);
        assert!(matches!(first, Written::New(_)), "{first:?}");
        (dir, store, run)
    }

    #[test]
    fn a_run_stuck_again_after_a_task_ended_gets_the_same_notice_again() {
        let (_dir, mut store, run) = stuck_run();
        let extra = add(&mut store, &run, "extra");
        store
            .immediate(|tx| tasks::cancel(tx, &extra, "not needed"))
            .unwrap();
        let again = stuck_notice(&store, &run);
        assert!(matches!(again, Written::New(_)), "{again:?}");
        let texts: Vec<String> = outbox::of_run(store.conn(), &run.run_id)
            .unwrap()
            .into_iter()
            .map(|row| row.text)
            .collect();
        assert_eq!(texts.len(), 2);
        assert_eq!(texts[0], texts[1]);
    }

    #[test]
    fn a_stuck_run_stays_silent_while_only_workers_and_messages_change() {
        let (_dir, mut store, run) = stuck_run();
        let task = tasks::resolve(store.conn(), &run.run_id, "T-1").unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        store
            .immediate(|tx| {
                let id = workers::insert(tx, &worker)?;
                workers::end(tx, &id, WorkerStatus::Stopped, "not needed", None)?;
                workers::record_message(
                    tx,
                    &MessageEvent {
                        subject: &Subject {
                            run_id: run.run_id.clone(),
                            task_id: Some(task.task_id.clone()),
                            worker_id: Some(id),
                        },
                        actor: Actor::Worker,
                        kind: EventKind::Blocked,
                        mail_id: "m1",
                        from: "dev-1",
                        to: "orchestrator",
                        text: "BLOCKED: T-1 waits",
                        ref_path: None,
                    },
                )
            })
            .unwrap();
        assert_eq!(stuck_notice(&store, &run), Written::Nothing);
    }
}
