use std::collections::HashMap;

use horch_core::execution::lifecycle::ReportStatus;
use horch_core::ids::WorkspaceId;
use horch_core::messaging::mail::{self, Kept, Mail};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::catch_up;
use horch_core::taskledger::model::{Actor, EventKind, OutboxEvent, TaskStatus};
use horch_core::taskledger::orchestrator;
use horch_core::taskledger::outbox::{self, Row, Scope, Sent, Wake, Written};
use horch_core::taskledger::presence::{self, Presence};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::status;
use horch_core::taskledger::stop::Panes;
use horch_core::taskledger::tasks;
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::watchdog;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;
use horch_core::workspace::PaneHost;
use rusqlite::{Connection, Transaction};

fn disabled() -> bool {
    std::env::var("HORCH_NO_WAKE").is_ok_and(|v| v == "1")
}

pub fn wake(ctx: &RuntimeContext, store: &Store, run: &Run, text: &str) {
    let wake = Wake::new(event_of(text), util::new_id(), tagged(text));
    wake_as(ctx, store, run, |_| Ok(Some(wake)));
}

fn event_of(text: &str) -> OutboxEvent {
    if text.contains("was reaped") {
        OutboxEvent::Reaped
    } else if text.contains("Spawn") {
        OutboxEvent::Startable
    } else {
        OutboxEvent::Held
    }
}

pub fn wake_as(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    decide: impl FnOnce(&Transaction) -> anyhow::Result<Option<Wake>>,
) -> Written {
    let written = match outbox::write_now(store, &run.run_id, decide) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("horch ledger: the wake was not written: {e:#}");
            return Written::Nothing;
        }
    };
    let new = match &written {
        Written::New(id) => Some(id.as_str()),
        _ => None,
    };
    drain_run(ctx, store, run, new);
    written
}

pub fn drain_run(ctx: &RuntimeContext, store: &Store, run: &Run, new: Option<&str>) {
    let mut sender = Sender::new(ctx, store, Push::Now);
    sender.drain(Scope::Run(&run.run_id), new);
}

pub fn queue_run(ctx: &RuntimeContext, store: &Store, run: &Run) {
    let mut sender = Sender::new(ctx, store, Push::ByCourier);
    sender.drain(Scope::Run(&run.run_id), None);
}

pub fn drain_workspace(ctx: &RuntimeContext, workspace: &str) -> bool {
    let store = match horch_core::taskledger::open_existing(ctx) {
        Ok(Some(store)) => store,
        Ok(None) => return false,
        Err(e) => {
            eprintln!("horch courier: the ledger did not open: {e:#}");
            return false;
        }
    };
    let mut sender = Sender::new(ctx, &store, Push::Now);
    sender.drain(Scope::Workspace(workspace), None)
}

#[derive(Clone, Copy)]
enum Push {
    Now,
    ByCourier,
}

struct Target {
    run: Run,
    presence: Presence,
}

struct Attempt {
    sent: anyhow::Result<Sent>,
    note: String,
    news: bool,
}

struct Sender<'a> {
    ctx: &'a RuntimeContext,
    store: &'a Store,
    push: Push,
    targets: HashMap<String, Target>,
}

impl<'a> Sender<'a> {
    fn new(ctx: &'a RuntimeContext, store: &'a Store, push: Push) -> Self {
        Sender {
            ctx,
            store,
            push,
            targets: HashMap::new(),
        }
    }

    fn drain(&mut self, scope: Scope, new: Option<&str>) -> bool {
        let store = self.store;
        let drained = outbox::drain(store, scope, |row| {
            self.send(row, new == Some(row.id.as_str()))
        });
        match drained {
            Ok(d) if d.busy => {
                self.drain_later(scope);
                true
            }
            Ok(_) => false,
            Err(e) => {
                eprintln!("horch ledger: the outbox drain failed: {e:#}");
                false
            }
        }
    }

    fn drain_later(&self, scope: Scope) {
        let Scope::Run(run_id) = scope else {
            return;
        };
        let started = runs::get(self.store.conn(), run_id).and_then(|run| {
            let workspace = run.workspace_id.filter(|_| !disabled());
            workspace.map_or(Ok(()), |ws| super::mail::start_courier(self.ctx, &ws))
        });
        if let Err(e) = started {
            eprintln!("horch ledger: another drain runs, and the courier did not start: {e:#}");
        }
    }

    fn target(&mut self, run_id: &str) -> anyhow::Result<&Target> {
        if !self.targets.contains_key(run_id) {
            let run = runs::get(self.store.conn(), run_id)?;
            let presence = super::taskledger_claim::with_evidence(self.ctx, |e| {
                presence::of(self.store.conn(), &run, e)
            })?;
            self.targets
                .insert(run_id.to_string(), Target { run, presence });
        }
        Ok(&self.targets[run_id])
    }

    fn send(&mut self, row: &Row, first: bool) -> anyhow::Result<Sent> {
        let (ctx, store, push) = (self.ctx, self.store, self.push);
        let target = self.target(&row.run_id)?;
        let Attempt { sent, note, news } = attempt(ctx, store.conn(), target, row, push)?;
        if news || first {
            if let Err(e) = &sent {
                eprintln!("horch ledger: the orchestrator was not woken: {e:#}");
            }
            let _ = util::event(
                store.conn(),
                &About {
                    run: Some(&row.run_id),
                    ..Default::default()
                },
                Actor::Horch,
                EventKind::Woke,
                &note,
            );
        }
        sent
    }
}

fn attempt(
    ctx: &RuntimeContext,
    conn: &Connection,
    target: &Target,
    row: &Row,
    push: Push,
) -> anyhow::Result<Attempt> {
    let Target { run, presence } = target;
    let workspace = run.workspace_id.as_deref().unwrap_or("(none)");
    let not_sent = |why: String, until: &str| {
        let note = format!(
            "Wake not delivered ({why}), for the run's workspace {workspace}; it stays in the outbox{until}: {}",
            row.text
        );
        Ok(Attempt {
            sent: Err(anyhow::anyhow!(why)),
            note,
            news: false,
        })
    };
    if let Presence::Gone(why) = presence {
        let until = format!(
            " until an orchestrator runs horch ledger run claim {}",
            run.slug
        );
        return not_sent(
            format!("the orchestrator of run {} is gone: {why}", run.slug),
            &until,
        );
    }
    if disabled() {
        return not_sent("wakes are off (HORCH_NO_WAKE=1)".into(), "");
    }
    let root = &ctx.paths.state_root;
    let kept = Mail::for_role(root, workspace, orchestrator::ROLE).of_key(&row.id)?;
    let news = !matches!(kept, Some(Kept::Unread(_)));
    let status = match kept {
        Some(Kept::Read(_)) => ReportStatus::Delivered,
        Some(Kept::Unread(_)) => ReportStatus::Queued("the orchestrator did not read it".into()),
        None => {
            catch_up::ask_again(conn, run, row, root)?;
            match mail::keyed(&row.id, || publish(ctx, workspace, &row.text, push)) {
                Ok(status) => status,
                Err(e) => return not_sent(format!("{e:#}"), ""),
            }
        }
    };
    catch_up::settle(conn, run, row, root)?;
    let live = matches!(presence, Presence::Live(_));
    Ok(match status {
        ReportStatus::Delivered => Attempt {
            sent: Ok(Sent::Delivered),
            note: format!(
                "Wake delivered to the run's workspace {workspace}: {}",
                row.text
            ),
            news: true,
        },
        ReportStatus::Queued(reason) => Attempt {
            sent: Ok(if live { Sent::Delivered } else { Sent::Waits }),
            note: format!(
                "Wake queued, not yet acknowledged ({reason}), for the run's workspace {workspace}: {}",
                row.text
            ),
            news: news || live,
        },
    })
}

fn publish(
    ctx: &RuntimeContext,
    workspace: &str,
    line: &str,
    push: Push,
) -> anyhow::Result<ReportStatus> {
    let ctx = ctx.in_workspace(Some(WorkspaceId::new(workspace)?));
    match push {
        Push::Now => {
            super::messaging::tell_as(&ctx, Some("horch".into()), orchestrator::ROLE, line)
        }
        Push::ByCourier => super::messaging::queue_for_orchestrator(&ctx, line),
    }
}

fn tagged(text: &str) -> String {
    if text.starts_with("[horch]") {
        text.to_string()
    } else {
        format!("[horch] {text}")
    }
}

#[cfg(test)]
pub(crate) fn settled_note(store: &Store, run: &Run) -> anyhow::Result<Option<String>> {
    settled_line(store.conn(), run)
}

fn settled_line(conn: &Connection, run: &Run) -> anyhow::Result<Option<String>> {
    if !status::unsettled(conn, &run.run_id)?.is_empty() {
        return Ok(None);
    }
    let all = tasks::of_run(conn, &run.run_id)?;
    let cancelled = TaskStatus::Cancelled.as_str();
    if !all.is_empty() && all.iter().all(|t| t.status == cancelled) {
        return Ok(Some(format!(
            "NOTE: All {} tasks were cancelled and nothing landed. Run horch ledger status, then close the run with horch ledger run close --run {} and report to the operator.",
            all.len(),
            run.slug
        )));
    }
    Ok(Some(format!(
        "NOTE: All tasks are done. Run horch ledger status, verify the run, then close it with horch ledger run close --run {} and report to the operator.",
        run.slug
    )))
}

fn settled_wake(conn: &Connection, run: &Run) -> anyhow::Result<Option<Wake>> {
    let Some(line) = settled_line(conn, run)? else {
        return Ok(None);
    };
    let board = outbox::board(conn, &run.run_id, false)?;
    Ok(Some(
        Wake::new(OutboxEvent::Settled, "run", tagged(&line)).on_board(board),
    ))
}

pub fn gate_ready_wake(ctx: &RuntimeContext, store: &Store, run: &Run) {
    let wakes = match watchdog::gate_wakes(store.conn(), run) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("horch ledger: the gate check failed: {e:#}");
            return;
        }
    };
    for wake in wakes {
        wake_as(ctx, store, run, |_| Ok(Some(wake)));
    }
}

pub fn after_done(ctx: &RuntimeContext, store: &Store, run: &Run) {
    super::taskledger_watch::reconcile_run(ctx, store, &run.run_id);
    gate_ready_wake(ctx, store, run);
    if wake_as(ctx, store, run, |tx| settled_wake(tx, run)) != Written::Nothing {
        return;
    }
    nudge_startable(ctx, store, run);
    nudge_stuck(ctx, store, run);
}

pub fn stalled_dependents(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    task: &str,
    dependents: &[tasks::Task],
) {
    if dependents.is_empty() {
        return;
    }
    wake_as(ctx, store, run, |tx| {
        let t = tasks::resolve(tx, &run.run_id, task)?;
        Ok(dependents_wake(&t, dependents))
    });
}

fn dependents_wake(t: &tasks::Task, dependents: &[tasks::Task]) -> Option<Wake> {
    let first = dependents.first()?;
    let task = t.short();
    let names: Vec<String> = dependents.iter().map(|t| t.short()).collect();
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
    Some(Wake::new(event, task, tagged(&text)).on_board(watchdog::blocker_state(t)))
}

pub fn reviews_in(ctx: &RuntimeContext, store: &Store, run: &Run, parent: &str, role: &str) {
    let written = outbox::write_now(store, &run.run_id, |tx| {
        let p = tasks::resolve(tx, &run.run_id, parent)?;
        reviews_in_wake(tx, &p, role).map(Some)
    });
    let id = match written {
        Ok(Written::New(id)) => id,
        Ok(_) => return drain_run(ctx, store, run, None),
        Err(e) => {
            eprintln!("horch ledger: the reviews-in wake was not written: {e:#}");
            return;
        }
    };
    let line = format!("[horch] NOTE: The reviews of {parent} are in. Run horch ledger finish.");
    let mut sender = Sender::new(ctx, store, Push::Now);
    let drained = outbox::drain(store, Scope::Run(&run.run_id), |row| {
        if row.id != id {
            return sender.send(row, false);
        }
        match tell_author(ctx, role, &line) {
            Ok(()) => Ok(Sent::Delivered),
            Err(e) => {
                eprintln!("horch ledger: could not tell {role}: {e:#}");
                sender.send(row, true)
            }
        }
    });
    match drained {
        Ok(d) if d.busy => eprintln!(
            "horch ledger: another drain sends the reviews-in wake of {parent} to the orchestrator"
        ),
        Ok(_) => {}
        Err(e) => eprintln!("horch ledger: the outbox drain failed: {e:#}"),
    }
}

pub fn nudge_idle(ctx: &RuntimeContext, run: &Run, role: &str) {
    let fleet = run.workspace_id.as_deref().map(WorkspaceId::new);
    let fleet = fleet.and_then(Result::ok).or(ctx.herdr.workspace.clone());
    let text = horch_core::taskledger::idle_nudge::IDLE_NUDGE_TEXT;
    if let Err(e) = tell_author(&ctx.in_workspace(fleet), role, text) {
        eprintln!("horch ledger watch: the idle nudge to {role} is not delivered yet: {e:#}");
    }
}

fn tell_author(ctx: &RuntimeContext, role: &str, line: &str) -> anyhow::Result<()> {
    match super::messaging::tell_as(ctx, Some("horch".into()), role, line)? {
        ReportStatus::Delivered => Ok(()),
        ReportStatus::Queued(cause) => Err(anyhow::anyhow!(
            "{cause}; the courier types it when the pane is idle"
        )),
    }
}

fn reviews_in_wake(conn: &Connection, parent: &tasks::Task, role: &str) -> anyhow::Result<Wake> {
    let p = parent.short();
    let text = format!(
        "NOTE: The reviews of {p} are in. Make sure {role} runs horch ledger finish: horch tell {role} \"[orchestrator] NOTE: The reviews of {p} are in. Run horch ledger finish.\""
    );
    Ok(Wake::new(OutboxEvent::ReviewsIn, p, tagged(&text))
        .on_board(watchdog::review_round(conn, &parent.task_id)?))
}

pub fn nudge_stuck(ctx: &RuntimeContext, store: &Store, run: &Run) {
    wake_as(ctx, store, run, |tx| {
        let Some(text) = stuck_line(tx, run) else {
            return Ok(None);
        };
        let line = tagged(&text);
        let prefix = format!("{}:{}:stuck", run.run_id, OutboxEvent::Held.as_str());
        if outbox::last_text(tx, &run.run_id, &prefix)?.as_deref() == Some(line.as_str()) {
            return Ok(None);
        }
        let board = outbox::board(tx, &run.run_id, true)?;
        Ok(Some(
            Wake::new(OutboxEvent::Held, "stuck", line).on_board(board),
        ))
    });
}

fn stuck_line(conn: &Connection, run: &Run) -> Option<String> {
    let open: Vec<tasks::Task> = tasks::of_run(conn, &run.run_id)
        .ok()?
        .into_iter()
        .filter(|t| matches!(t.status.as_str(), "queued" | "running" | "landing"))
        .collect();
    if open.is_empty() || !tasks::startable(conn, &run.run_id).ok()?.is_empty() {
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

pub fn after_watch(ctx: &RuntimeContext, store: &mut Store, run: &Run) {
    sweep_preclaim(ctx, store, run);
    nudge_stuck(ctx, store, run);
}

pub fn reconcile_lost(ctx: &RuntimeContext, store: &Store, run: &Run, now: &str) {
    if let Err(e) = try_reconcile_lost(ctx, store, run, now) {
        eprintln!("horch ledger watch: the lost-wake read failed: {e:#}");
    }
}

fn try_reconcile_lost(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    now: &str,
) -> anyhow::Result<()> {
    wake_as(ctx, store, run, |tx| settled_wake(tx, run));
    for r in watchdog::reviews_waiting(store.conn(), run, now)? {
        let role = r
            .author
            .role
            .clone()
            .unwrap_or_else(|| r.author.label().to_string());
        wake_as(ctx, store, run, |tx| {
            reviews_in_wake(tx, &r.parent, &role).map(Some)
        });
    }
    for t in watchdog::stalled_blockers(store.conn(), run)? {
        wake_as(ctx, store, run, |tx| {
            let t = tasks::get(tx, &t.task_id)?;
            Ok(dependents_wake(&t, &tasks::dependents(tx, &t.task_id)?))
        });
    }
    for t in watchdog::attempt_held(store.conn(), run)? {
        wake_as(ctx, store, run, |tx| {
            Ok(held_wake(tx, &tasks::get(tx, &t.task_id)?))
        });
    }
    Ok(())
}

pub fn nudge_startable(ctx: &RuntimeContext, store: &Store, run: &Run) {
    wake_as(ctx, store, run, |tx| startable_wake(tx, run));
}

fn startable_wake(conn: &Connection, run: &Run) -> anyhow::Result<Option<Wake>> {
    watchdog::startable_nudge(conn, run, &util::now())
}

fn spawn_advice(conn: &Connection, run: &Run) -> Option<(String, String)> {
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
    Some((
        ready.join(","),
        format!(
            "Tasks can start: {}. Spawn: {}.",
            ready.join(", "),
            spawn.join(", ")
        ),
    ))
}

pub fn sweep_preclaim(ctx: &RuntimeContext, store: &mut Store, run: &Run) {
    let swept =
        match store.immediate(|tx| workers::sweep_preclaim(tx, run, &workers::supervisor_alive)) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("horch ledger watch: the pre-claim sweep failed: {e:#}");
                return;
            }
        };
    let panes = super::taskledger::HerdrPanes::new(ctx);
    let mut ended = Vec::new();
    let mut ended_ids = Vec::new();
    for p in &swept {
        let pane = p.worker.pane_id.as_deref();
        match &p.ended {
            Some(status) => {
                if let Some(pane) = pane.filter(|id| panes.exists_on(p.worker.backend, id)) {
                    if let Err(e) = panes.close_on(p.worker.backend, pane) {
                        eprintln!("horch ledger watch: closing pane {pane} failed: {e:#}");
                    }
                }
                ended.push(format!("{} ({status}: {})", p.worker.label(), p.note));
                ended_ids.push(p.worker.worker_id.clone());
            }
            None => {
                let herdr = PaneHost::for_backend(ctx, p.worker.backend);
                let state = pane
                    .and_then(|id| herdr.pane_get(id).ok())
                    .and_then(|p| p.agent_status)
                    .unwrap_or_else(|| "unknown".into());
                let text = format!(
                    "NOTE: {}. Look at its pane {} (herdr status {state}): it may wait at a login, trust or quota prompt.",
                    p.note,
                    pane.unwrap_or("(none)")
                );
                let subject = format!("asked:{}", p.worker.worker_id);
                wake_as(ctx, store, run, |_| {
                    Ok(Some(Wake::new(
                        OutboxEvent::UnclaimedSpawn,
                        subject,
                        tagged(&text),
                    )))
                });
            }
        }
    }
    if !ended.is_empty() {
        let names = ended.join(", ");
        let subject = format!("ended:{}", ended_ids.join(","));
        wake_as(ctx, store, run, |tx| {
            let advice = spawn_advice(tx, run).map(|(_, a)| a).unwrap_or_default();
            let text =
                format!("NOTE: These workers ended before they claimed a task: {names}. {advice}");
            Ok(Some(Wake::new(
                OutboxEvent::UnclaimedSpawn,
                subject,
                tagged(text.trim_end()),
            )))
        });
    }
}

fn held_question(conn: &Connection, worker_id: &str) -> Option<Wake> {
    let w = workers::get(conn, worker_id).ok()?;
    held_wake(conn, &tasks::get(conn, w.task_id.as_deref()?).ok()?)
}

fn held_wake(conn: &Connection, task: &tasks::Task) -> Option<Wake> {
    let held = task.held_reason.as_deref()?;
    if task.is_parked() || task.is_operator_hold() || task.is_gate_hold() {
        return None;
    }
    let ends = tasks::attempt_ends(conn, task).unwrap_or_default();
    let question = format!(
        "QUESTION: {t} is held: {held} ({}). Decide: send the evidence to a researcher (horch ledger add --file <ticket> --primary researcher), change the ticket and refresh it (horch ledger refresh {t}), {}or cancel it (horch ledger cancel {t} \"<reason>\"). After a change, the last step is horch ledger requeue {t} \"<reason>\". Spawn no replacement.",
        ends.join("; "),
        fallback_choice(task).unwrap_or_default(),
        t = task.short()
    );
    Some(
        Wake::new(OutboxEvent::Held, task.task_id.clone(), tagged(&question))
            .on_board(watchdog::held_state(task)),
    )
}

fn fallback_choice(task: &tasks::Task) -> Option<String> {
    let fallback = task.fallback_persona.as_deref()?;
    let in_use = task.claimable_by.as_deref() == Some(fallback);
    (!in_use).then(|| {
        format!(
            "move it to its fallback {fallback} (horch ledger fallback {} \"<reason>\"), ",
            task.short()
        )
    })
}

pub fn after_reap(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    report: &horch_core::taskledger::stop::ReapReport,
) {
    let who = report
        .stop
        .role
        .as_deref()
        .unwrap_or(&report.stop.worker_id);
    let worker_id = report.stop.worker_id.as_str();
    let persona = report.persona.as_deref().unwrap_or("the same persona");
    let next = if run.auto_spawn_paused {
        format!("Spawn: horch spawn {persona} --replaces {worker_id}")
    } else {
        "horch spawns its next worker.".to_string()
    };
    let reaped = format!("NOTE: {who} was reaped and its task is queued again. {next}");
    wake_as(ctx, store, run, |tx| {
        if let Some(wake) = held_question(tx, worker_id) {
            return Ok(Some(wake));
        }
        Ok(Some(Wake::new(
            OutboxEvent::Reaped,
            worker_id,
            tagged(&reaped),
        )))
    });
}

#[cfg(test)]
mod trf_15_tests {
    use std::path::Path;

    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::tasks::NewTask;

    use super::*;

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
            let t = NewTask::work("alpha", "tickets/alpha.md", "dev");
            let task = store
                .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
                .unwrap();
            let wt = dir.path().join("wt");
            if on_disk {
                std::fs::create_dir(&wt).unwrap();
            }
            store
                .conn()
                .execute(
                    "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
                    [&task.task_id],
                )
                .unwrap();
            store
                .conn()
                .execute(
                    "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, decision, origin, created_at)
                     VALUES ('wt1', ?1, '/repo', ?2, 'fleet/a', 'main', ?3, ?4, 'native', '2000-01-01T00:00:00Z')",
                    (&task.task_id, wt.to_string_lossy().to_string(), status, decision),
                )
                .unwrap();
            let case = (status, on_disk, decision);
            let note = settled_note(&store, &run).unwrap();
            assert_eq!(note.is_some(), settled, "{case:?}");
            let board = status::report(store.conn(), &run).unwrap();
            assert_eq!(board.complete, settled, "{case:?}");
            let closed = runs::close_run(
                store.conn(),
                &horch_core::taskledger::git::Git::new("git"),
                &run,
                None,
            );
            assert_eq!(closed.is_ok(), settled, "{case:?}: {closed:?}");
        }
    }

    fn run_with_statuses(statuses: &[&str]) -> (tempfile::TempDir, Store, Run) {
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
        for (n, s) in statuses.iter().enumerate() {
            let t = NewTask::work(&format!("t{n}"), &format!("tickets/t{n}.md"), "dev");
            let task = store
                .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
                .unwrap();
            store
                .conn()
                .execute(
                    "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                    [&task.task_id, &s.to_string()],
                )
                .unwrap();
        }
        (dir, store, run)
    }

    #[test]
    fn fu_a32_an_all_cancelled_run_says_nothing_landed() {
        let (_dir, store, run) = run_with_statuses(&["cancelled", "cancelled"]);
        let note = settled_note(&store, &run).unwrap().unwrap();
        assert!(!note.contains("All tasks are done"), "{note}");
        assert!(note.contains("All 2 tasks were cancelled"), "{note}");
        assert!(note.contains("nothing landed"), "{note}");
        assert!(note.contains("horch ledger run close --run r1"), "{note}");
    }

    #[test]
    fn fu_a32_a_run_with_a_done_task_still_says_all_tasks_are_done() {
        let (_dir, store, run) = run_with_statuses(&["done", "cancelled"]);
        let note = settled_note(&store, &run).unwrap().unwrap();
        assert!(note.contains("All tasks are done"), "{note}");
    }
}

#[cfg(test)]
mod trf_21_tests {
    use std::path::Path;

    use horch_core::messaging::mail::Mail;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::auto_spawn;
    use horch_core::taskledger::orchestrator;
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::tasks::NewTask;

    use super::*;

    fn world() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap()),
        )
        .unwrap();
        let mut store = Store::open(&db).unwrap();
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
        (dir, ctx, store, run)
    }

    fn rows(store: &Store, run: &Run) -> Vec<(String, Option<String>)> {
        let mut stmt = store
            .conn()
            .prepare("SELECT text, delivered_at FROM outbox WHERE run_id = ?1 ORDER BY rowid")
            .unwrap();
        stmt.query_map([&run.run_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn woke(store: &Store, run: &Run) -> Vec<String> {
        let mut stmt = store
            .conn()
            .prepare(
                "SELECT text FROM events WHERE run_id = ?1 AND kind = 'woke' ORDER BY event_id",
            )
            .unwrap();
        stmt.query_map([&run.run_id], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn give_workspace(store: &Store, run: &Run) -> Run {
        store
            .conn()
            .execute(
                "UPDATE runs SET workspace_id = 'w1' WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        runs::get(store.conn(), &run.run_id).unwrap()
    }

    fn orchestrator_mail(ctx: &RuntimeContext) -> Vec<String> {
        let mail = Mail::for_role(&ctx.paths.state_root, "w1", "orchestrator");
        if !mail.dir().is_dir() {
            return Vec::new();
        }
        mail.pending()
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect()
    }

    fn running_in(ctx: &RuntimeContext, workspace: &str) -> horch_core::fsx::DirLockGuard {
        let dir = orchestrator::lock_dir(&ctx.paths.ledger_db);
        orchestrator::lock(&dir, workspace).unwrap().unwrap()
    }

    fn take_over(ctx: &RuntimeContext, store: &mut Store, run: &Run, workspace: &str) -> Row {
        let run = runs::get(store.conn(), &run.run_id).unwrap();
        match &run.orchestrator_worker_id {
            Some(id) => {
                workers::agent_started(store.conn(), id, std::process::id(), Some(1)).unwrap();
            }
            None => {
                orchestrator::record_stop(store.conn(), &run.run_id).unwrap();
            }
        }
        let seat = orchestrator::Seat {
            workspace,
            pane: Some("p9"),
            backend: ctx.herdr.backend,
            state_root: &ctx.paths.state_root,
            by: orchestrator::By::Command,
        };
        let claim = super::super::taskledger_claim::with_evidence(ctx, |e| {
            store.immediate(|tx| orchestrator::claim_on(tx, &run.run_id, &seat, e))
        });
        let digest = claim.unwrap().digest.expect("something was missed");
        let left = outbox::undelivered(store.conn(), Scope::Run(&run.run_id)).unwrap();
        assert_eq!(left.len(), 1, "only the digest waits: {left:?}");
        let row = left.into_iter().find(|r| r.id == digest);
        row.expect("the digest waits")
    }

    fn stop_after(steps: usize, ctx: &RuntimeContext, store: &Store, row: &Row, workspace: &str) {
        let (conn, root) = (store.conn(), &ctx.paths.state_root);
        let run = runs::get(conn, &row.run_id).unwrap();
        if steps > 0 {
            catch_up::ask_again(conn, &run, row, root).unwrap();
        }
        if steps > 1 {
            let new = Mail::for_role(root, workspace, orchestrator::ROLE);
            mail::keyed(&row.id, || new.enqueue("horch", &row.text)).unwrap();
        }
        if steps > 2 {
            catch_up::settle(conn, &run, row, root).unwrap();
        }
    }

    fn assert_only_in(ctx: &RuntimeContext, owner: &str, case: &str) {
        for workspace in ["w1", "w2", "w3"] {
            let mail = Mail::for_role(&ctx.paths.state_root, workspace, orchestrator::ROLE);
            let asked = mail.open_questions().unwrap();
            let unread = match mail.dir().is_dir() {
                true => mail.pending().unwrap(),
                false => Vec::new(),
            };
            let want = usize::from(workspace == owner);
            let case = format!("{case}, in {workspace}: {unread:#?} {asked:#?}");
            assert_eq!((unread.len(), asked.len()), (want, want), "{case}");
            assert!(unread.iter().all(|m| m.text.contains("Ship it?")), "{case}");
            assert!(unread.iter().all(|m| m.text.contains("the note")), "{case}");
            assert!(
                asked.iter().all(|q| q.closes_on == ["requeue T-1"]),
                "{case}"
            );
        }
    }

    fn a_run_with_a_question_and_a_note() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let (dir, ctx, mut store, run) = world();
        let run = give_workspace(&store, &run);
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some("Ship it?".into());
        store
            .immediate(|tx| tasks::add(tx, &run, &gated, Actor::Orchestrator))
            .unwrap();
        let _live = running_in(&ctx, "w1");
        gate_ready_wake(&ctx, &store, &run);
        wake(&ctx, &store, &run, "NOTE: T-1 gets the note.");
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        (dir, ctx, store, run)
    }

    #[test]
    fn rb_f06_a_takeover_that_stops_after_any_step_is_finished_by_the_next_drain() {
        for steps in 0..=3 {
            let (_dir, ctx, mut store, run) = a_run_with_a_question_and_a_note();
            let _live = running_in(&ctx, "w2");
            let row = take_over(&ctx, &mut store, &run, "w2");
            stop_after(steps, &ctx, &store, &row, "w2");
            drain_run(&ctx, &store, &run, None);
            drain_run(&ctx, &store, &run, None);
            assert_only_in(&ctx, "w2", &format!("stopped after step {steps}"));
            assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        }
    }

    #[test]
    fn rb_f06_a_second_takeover_takes_over_a_first_one_that_stopped_after_any_step() {
        for steps in 0..=4 {
            let (_dir, ctx, mut store, run) = a_run_with_a_question_and_a_note();
            {
                let _live = running_in(&ctx, "w2");
                let row = take_over(&ctx, &mut store, &run, "w2");
                stop_after(steps, &ctx, &store, &row, "w2");
                if steps > 3 {
                    drain_run(&ctx, &store, &run, None);
                }
            }
            let _live = running_in(&ctx, "w3");
            take_over(&ctx, &mut store, &run, "w3");
            drain_run(&ctx, &store, &run, None);
            assert_only_in(&ctx, "w3", &format!("stopped after step {steps}"));
        }
    }

    #[test]
    fn rb_f06_a_run_that_comes_back_to_its_first_workspace_shows_1_digest() {
        let (_dir, ctx, mut store, run) = a_run_with_a_question_and_a_note();
        take_over(&ctx, &mut store, &run, "w2");
        let _live = running_in(&ctx, "w1");
        take_over(&ctx, &mut store, &run, "w1");
        drain_run(&ctx, &store, &run, None);
        assert_only_in(&ctx, "w1", "back in w1");
    }

    #[test]
    fn rb_f08_a_question_that_was_read_moves_and_its_note_does_not() {
        let (_dir, ctx, mut store, run) = a_run_with_a_question_and_a_note();
        let old = Mail::for_role(&ctx.paths.state_root, "w1", orchestrator::ROLE);
        old.ack_all().unwrap();
        let _live = running_in(&ctx, "w2");
        let row = take_over(&ctx, &mut store, &run, "w2");
        assert!(row.text.contains("Ship it?"), "{}", row.text);
        assert!(!row.text.contains("the note"), "{}", row.text);
        drain_run(&ctx, &store, &run, None);
        assert!(old.open_questions().unwrap().is_empty());
        let new = Mail::for_role(&ctx.paths.state_root, "w2", orchestrator::ROLE);
        assert_eq!(new.open_questions().unwrap().len(), 1);
        new.ack_all().unwrap();

        store
            .immediate(|tx| {
                let gate = tasks::resolve(tx, &run.run_id, "T-1")?;
                tasks::requeue_by_operator(tx, &gate, "yes")
            })
            .unwrap();
        workers::sync_questions(store.conn(), &ctx.paths.state_root, "w2").unwrap();
        assert!(new.open_questions().unwrap().is_empty());
    }

    #[test]
    fn trf_21_a_failed_first_send_leaves_the_row_and_the_next_drain_delivers_it() {
        let (_dir, ctx, store, run) = world();
        wake(&ctx, &store, &run, "NOTE: T-1 needs you.");

        let r = rows(&store, &run);
        assert_eq!(r.len(), 1, "{r:?}");
        assert_eq!(r[0].0, "[horch] NOTE: T-1 needs you.");
        assert_eq!(r[0].1, None, "a failed send leaves the row undelivered");
        let w = woke(&store, &run);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].starts_with("Wake not delivered ("), "{w:?}");
        assert!(w[0].contains("it stays in the outbox"), "{w:?}");
        assert!(orchestrator_mail(&ctx).is_empty());

        drain_run(&ctx, &store, &run, None);
        assert_eq!(woke(&store, &run).len(), 1);

        let run = give_workspace(&store, &run);
        let _live = running_in(&ctx, "w1");
        drain_run(&ctx, &store, &run, None);
        let r = rows(&store, &run);
        assert!(r[0].1.is_some(), "the drain set delivered_at: {r:?}");
        let mail = orchestrator_mail(&ctx);
        assert_eq!(mail.len(), 1, "{mail:?}");
        assert!(mail[0].contains("NOTE: T-1 needs you."), "{mail:?}");
        let w = woke(&store, &run);
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[1].contains("the run's workspace w1"), "{w:?}");

        drain_run(&ctx, &store, &run, None);
        assert_eq!(orchestrator_mail(&ctx).len(), 1);
    }

    #[test]
    fn trf_21_replayed_row_reuses_its_mail() {
        let (_dir, ctx, store, run) = world();
        let run = give_workspace(&store, &run);
        let _live = running_in(&ctx, "w1");
        wake(&ctx, &store, &run, "NOTE: T-1 needs you.");
        let mail = Mail::for_role(&ctx.paths.state_root, "w1", "orchestrator");
        let first = mail.pending().unwrap();
        assert_eq!(first.len(), 1, "{first:?}");

        store
            .conn()
            .execute(
                "UPDATE outbox SET delivered_at = NULL WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        drain_run(&ctx, &store, &run, None);
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        let files = std::fs::read_dir(mail.dir().join("pending"))
            .unwrap()
            .filter(|e| {
                let path = e.as_ref().unwrap().path();
                path.extension().is_some_and(|x| x == "json")
            })
            .count();
        assert_eq!(files, 1, "1 row makes 1 pending file");
        let again = mail.pending().unwrap();
        assert_eq!(again[0].id, first[0].id, "the replay reuses the mail id");

        mail.ack_all().unwrap();
        store
            .conn()
            .execute(
                "UPDATE outbox SET delivered_at = NULL WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        drain_run(&ctx, &store, &run, None);
        assert!(mail.pending().unwrap().is_empty());
    }

    #[test]
    fn trf_21_the_courier_drain_delivers_the_rows_of_its_workspace() {
        let (_dir, ctx, store, run) = world();
        wake(&ctx, &store, &run, "NOTE: first.");
        wake(&ctx, &store, &run, "NOTE: second.");
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_none()));

        give_workspace(&store, &run);
        let _live = running_in(&ctx, "w1");
        drain_workspace(&ctx, "w2");
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_none()));

        drain_workspace(&ctx, "w1");
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        let mail = orchestrator_mail(&ctx);
        assert_eq!(mail.len(), 2, "{mail:?}");
        assert!(mail[0].contains("NOTE: first."), "oldest first: {mail:?}");
        assert!(mail[1].contains("NOTE: second."), "{mail:?}");
    }

    #[test]
    fn trf_21_a_repeat_of_the_same_settled_state_writes_no_new_row() {
        let (_dir, ctx, mut store, run) = world();
        let settled = |store: &Store| {
            rows(store, &run)
                .into_iter()
                .filter(|(t, _)| t.contains("All tasks are done"))
                .count()
        };
        let done = |store: &mut Store, slug: &str| {
            let t = NewTask::work(slug, &format!("tickets/{slug}.md"), "dev");
            let task = store
                .immediate(|tx| tasks::add(tx, &run, &t, Actor::Orchestrator))
                .unwrap();
            store
                .conn()
                .execute(
                    "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
                    [&task.task_id],
                )
                .unwrap();
        };
        done(&mut store, "alpha");
        after_done(&ctx, &store, &run);
        after_done(&ctx, &store, &run);
        assert_eq!(settled(&store), 1, "1 row per settle");

        done(&mut store, "beta");
        after_done(&ctx, &store, &run);
        after_done(&ctx, &store, &run);
        assert_eq!(settled(&store), 2);
    }

    #[test]
    fn fu_c12_after_done_asks_the_gate_question_once_when_its_blocker_is_done() {
        let (_dir, ctx, mut store, run) = world();
        let questions = |store: &Store| {
            rows(store, &run)
                .into_iter()
                .filter(|(t, _)| t.contains("QUESTION: T-2 waits at an operator gate: Go?"))
                .count()
        };
        let blocker = store
            .immediate(|tx| {
                let a = tasks::add(
                    tx,
                    &run,
                    &NewTask::work("a", "tickets/a.md", "dev"),
                    Actor::Orchestrator,
                )?;
                let mut gated = NewTask::work("b", "tickets/b.md", "dev");
                gated.blocked_by = vec![a.short()];
                gated.gate = Some("Go?".into());
                tasks::add(tx, &run, &gated, Actor::Orchestrator)?;
                Ok(a)
            })
            .unwrap();
        after_done(&ctx, &store, &run);
        assert_eq!(questions(&store), 0, "the blocker is not done");
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = 'done' WHERE task_id = ?1",
                [&blocker.task_id],
            )
            .unwrap();
        after_done(&ctx, &store, &run);
        after_done(&ctx, &store, &run);
        assert_eq!(questions(&store), 1);
        assert!(rows(&store, &run)
            .iter()
            .all(|(t, _)| !t.contains("All tasks are done")));
    }

    #[test]
    fn rb_08_a_long_gate_question_stays_a_question_in_the_mail() {
        let (_dir, ctx, mut store, run) = world();
        let run = give_workspace(&store, &run);
        let mut gated = NewTask::work("a", "tickets/a.md", "dev");
        gated.gate = Some(format!("Ship it? {}", "Weigh the cost. ".repeat(50)));
        store
            .immediate(|tx| tasks::add(tx, &run, &gated, Actor::Orchestrator))
            .unwrap();
        gate_ready_wake(&ctx, &store, &run);
        let mail = orchestrator_mail(&ctx);
        assert_eq!(mail.len(), 1, "{mail:?}");
        assert!(
            mail[0].starts_with("[horch] QUESTION: T-1 waits at an operator gate"),
            "{mail:?}"
        );
        assert!(!horch_core::messaging::mail::is_note(&mail[0]), "{mail:?}");
        let mailbox = Mail::for_role(&ctx.paths.state_root, "w1", "orchestrator");
        let open = mailbox.open_questions().unwrap();
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].closes_on, ["requeue T-1"]);
    }

    #[test]
    fn rb_05_a_notice_for_a_gone_orchestrator_waits_with_1_event_and_no_push() {
        let (_dir, ctx, store, run) = world();
        let run = give_workspace(&store, &run);
        orchestrator::record_stop(store.conn(), &run.run_id).unwrap();
        wake(&ctx, &store, &run, "NOTE: T-1 needs you.");
        drain_run(&ctx, &store, &run, None);
        drain_workspace(&ctx, "w1");
        let w = woke(&store, &run);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].starts_with("Wake not delivered (the orchestrator of run r1 is gone"),
            "{w:?}"
        );
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_none()));
        assert!(orchestrator_mail(&ctx).is_empty());

        let _live = running_in(&ctx, "w1");
        drain_run(&ctx, &store, &run, None);
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        assert_eq!(orchestrator_mail(&ctx).len(), 1);
    }

    #[test]
    fn rb_f07_mail_that_nobody_proved_to_read_keeps_its_row_waiting_with_1_push() {
        let (_dir, ctx, store, run) = world();
        let run = give_workspace(&store, &run);
        wake(&ctx, &store, &run, "NOTE: T-1 needs you.");
        for _ in 0..3 {
            drain_run(&ctx, &store, &run, None);
            drain_workspace(&ctx, "w1");
        }
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_none()));
        assert_eq!(orchestrator_mail(&ctx).len(), 1, "1 mail");
        let w = woke(&store, &run);
        assert_eq!(w.len(), 1, "1 push: {w:?}");
        assert!(w[0].starts_with("Wake queued"), "{w:?}");

        let mail = Mail::for_role(&ctx.paths.state_root, "w1", "orchestrator");
        mail.ack_all().unwrap();
        drain_run(&ctx, &store, &run, None);
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        let w = woke(&store, &run);
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[1].starts_with("Wake delivered"), "{w:?}");
    }

    #[test]
    fn trf_51_replayed_published_row_pushes_nothing() {
        let (_dir, ctx, store, run) = world();
        let run = give_workspace(&store, &run);
        let _live = running_in(&ctx, "w1");
        wake(&ctx, &store, &run, "NOTE: T-1 needs you.");
        let w = woke(&store, &run);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].starts_with("Wake queued"),
            "the first send pushes, and no pane takes it: {w:?}"
        );

        store
            .conn()
            .execute(
                "UPDATE outbox SET delivered_at = NULL WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        drain_run(&ctx, &store, &run, None);
        let w = woke(&store, &run);
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(
            w[1].starts_with(
                "Wake queued, not yet acknowledged (the orchestrator did not read it)"
            ),
            "the replay tries no push: {w:?}"
        );
        assert!(rows(&store, &run).iter().all(|(_, d)| d.is_some()));
        assert_eq!(orchestrator_mail(&ctx).len(), 1, "1 mail");
    }

    #[test]
    fn trf_21_free_text_wakes_get_an_event_and_are_never_deduplicated() {
        let (_dir, ctx, store, run) = world();
        wake(&ctx, &store, &run, "NOTE: same.");
        wake(&ctx, &store, &run, "NOTE: same.");
        assert_eq!(rows(&store, &run).len(), 2);
        assert_eq!(
            event_of("NOTE: w was reaped. Spawn: x"),
            OutboxEvent::Reaped
        );
        assert_eq!(
            event_of("NOTE: worktree triage queued T-1 (FINISH). Spawn a worker for it."),
            OutboxEvent::Startable
        );
        assert_eq!(
            event_of("NOTE: w on T-1 shows no progress"),
            OutboxEvent::Held
        );
    }

    fn add(store: &mut Store, run: &Run, name: &str, after: &[&str]) -> tasks::Task {
        let mut t = NewTask::work(name, &format!("{name}.md"), "dev");
        t.blocked_by = after.iter().map(|a| a.to_string()).collect();
        store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    run,
                    &t,
                    horch_core::taskledger::model::Actor::Orchestrator,
                )
            })
            .unwrap()
    }

    #[test]
    fn fu_a07_a_task_that_ends_outside_the_ready_set_does_not_refire_tasks_can_start() {
        let (_dir, ctx, mut store, run) = world();
        add(&mut store, &run, "a", &[]);
        let other = add(&mut store, &run, "b", &["T-1"]);
        nudge_startable(&ctx, &store, &run);
        assert_eq!(rows(&store, &run), [], "horch spawns the worker of T-1");
        let run = store
            .immediate(|tx| auto_spawn::pause(tx, &run.run_id, Actor::Operator, None))
            .unwrap();
        nudge_startable(&ctx, &store, &run);
        store
            .immediate(|tx| tasks::cancel(tx, &other, "not needed"))
            .unwrap();
        nudge_startable(&ctx, &store, &run);
        let texts = |store: &Store| -> Vec<String> {
            rows(store, &run)
                .into_iter()
                .map(|(text, _)| text)
                .collect()
        };
        assert_eq!(
            texts(&store),
            ["[horch] NOTE: Tasks can start: T-1. Spawn: dev x1."]
        );
        add(&mut store, &run, "c", &[]);
        nudge_startable(&ctx, &store, &run);
        assert_eq!(texts(&store).len(), 2, "the ready set changed");
    }

    #[test]
    fn fu_a04_an_operator_hold_gets_no_held_question() {
        let (_dir, _ctx, mut store, run) = world();
        let t = add(&mut store, &run, "a", &[]);
        let held = store.immediate(|tx| tasks::hold(tx, &t, "wait")).unwrap();
        assert_eq!(held_wake(store.conn(), &held), None);
        store
            .conn()
            .execute("UPDATE tasks SET held_reason = '2 attempts failed'", [])
            .unwrap();
        let attempt = tasks::get(store.conn(), &t.task_id).unwrap();
        assert!(held_wake(store.conn(), &attempt).is_some());
    }

    fn held_text(store: &Store, task: &tasks::Task) -> String {
        store
            .conn()
            .execute(
                "UPDATE tasks SET held_reason = '3 attempts failed' WHERE task_id = ?1",
                [&task.task_id],
            )
            .unwrap();
        let held = tasks::get(store.conn(), &task.task_id).unwrap();
        held_wake(store.conn(), &held).unwrap().text
    }

    #[test]
    fn a_held_question_offers_research_a_new_ticket_and_cancel_then_names_requeue() {
        let (_dir, _ctx, mut store, run) = world();
        let t = add(&mut store, &run, "a", &[]);
        assert_eq!(
            held_text(&store, &t),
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
        let (_dir, _ctx, mut store, run) = world();
        let mut new = NewTask::work("a", "a.md", "dev");
        new.fallback = Some("opus".into());
        let t = store
            .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
            .unwrap();
        let offer = "refresh it (horch ledger refresh T-1), \
                     move it to its fallback opus (horch ledger fallback T-1 \"<reason>\"), \
                     or cancel it";
        let before = held_text(&store, &t);
        assert!(before.contains(offer), "{before}");

        let moved = store
            .immediate(|tx| tasks::fallback(tx, &t, "2 stalls"))
            .unwrap();
        let after = held_text(&store, &moved);
        assert!(!after.contains("fallback"), "{after}");
    }
}
