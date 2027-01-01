use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::finish::{self, cleanup};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::import;
use horch_core::taskledger::model::{Actor, FindingStatus, SkillStepReport, WorktreeStatus};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::sql_words::word;
use horch_core::taskledger::status;
use horch_core::taskledger::tasks::{self, NewTask};
use horch_core::taskledger::teams;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;

use super::queue_cmd::{ticket_path, ticket_title};
use super::{exit_of, json, project_root, resolve_run, worker_id_opt, RunArg};
use crate::cmd::taskledger_claim::{self, run_to_change};
use crate::cmd::workflow::shown_approvals;
use crate::output;

pub(super) fn events_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = resolve_run(ctx, store, run)?;
    let ev = status::events(store.conn(), "run_id", &r.run_id)?;
    if as_json {
        json(&ev)?;
    } else {
        for e in ev {
            output::println(&format!(
                "{} {:<12} {:<13} {}",
                e.at, e.actor, e.kind, e.text
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn import_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    dry_run: bool,
    as_json: bool,
) -> Result<ExitCode> {
    let git = Git::new(&ctx.bins.harness.git);
    let r = import::import(store, &git, &ctx.paths.state_root, dry_run)?;
    if as_json {
        json(&r)?;
        return Ok(ExitCode::SUCCESS);
    }
    output::println(&format!(
        "{}{} files: {} records copied ({} already there); {} workers, {} tasks, {} worktrees mapped; {} could not be mapped.",
        if r.dry_run { "Dry run, nothing kept. " } else { "" },
        r.files.len(),
        r.raw_added,
        r.raw_skipped,
        r.workers,
        r.tasks,
        r.worktrees,
        r.map_errors
    ));
    for (k, n) in &r.findings {
        output::println(&format!("  {k}: {n}"));
    }
    if !r.findings.is_empty() {
        output::println("Read them with: horch ledger unfinished");
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn unfinished_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    project: Option<&str>,
    as_json: bool,
) -> Result<ExitCode> {
    let root = match project {
        Some("all") => None,
        Some(p) => Some(PathBuf::from(p)),
        None => Some(project_root(ctx)?),
    };
    let list = store.immediate(|tx| import::unfinished(tx, root.as_deref()))?;
    if as_json {
        json(&list)?;
    } else {
        print_unfinished(&list);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_unfinished(list: &[import::Unfinished]) {
    if list.is_empty() {
        output::println("No unfinished work.");
        return;
    }
    for f in list {
        output::println(&format!(
            "F{} {} [{}]: {}",
            f.finding_id,
            f.kind,
            f.run.as_deref().unwrap_or("-"),
            f.detail
        ));
    }
    output::println("Reopen 1: horch ledger reopen <id> --file <ticket> --primary <persona>. Close 1: horch ledger dismiss <id> \"<reason>\"");
}

pub(super) struct ReopenTicket {
    pub(super) file: PathBuf,
    pub(super) primary: String,
    pub(super) fallback: Option<String>,
    pub(super) check: Option<String>,
}

fn reopen_plan(
    ctx: &RuntimeContext,
    store: &mut Store,
    finding: i64,
    ticket: ReopenTicket,
    run: &RunArg,
) -> Result<(Run, NewTask, import::Unfinished)> {
    let root = project_root(ctx)?;
    let cwd = ctx.paths.current_dir().unwrap_or_else(|_| root.clone());
    let path = ticket_path(&root, &ticket.file, &cwd)?;
    let r = run_to_change(ctx, store, run)?;
    let f = import::get_finding(store.conn(), finding)?;
    let mut t = NewTask::work(&ticket_title(&root.join(&path)), &path, &ticket.primary);
    t.fallback = ticket.fallback;
    t.land_check = ticket.check;
    t.spec_ref = Some(format!("finding F{finding}"));
    Ok((r, t, f))
}

fn queue_reopened(
    store: &mut Store,
    run: &Run,
    new: &NewTask,
    finding: &import::Unfinished,
) -> Result<tasks::Task> {
    store.immediate(|tx| {
        let task = tasks::add(tx, run, new, Actor::Orchestrator)?;
        import::decide(
            tx,
            finding.finding_id,
            FindingStatus::Requeued,
            "orchestrator",
            &task.task_id,
        )?;
        if let Some(wt) = &finding.worktree_id {
            if reusable(&finish::worktree(tx, wt)?) {
                tx.execute(
                    &format!(
                        "UPDATE worktrees SET task_id = ?2, worker_id = NULL, status = {open} WHERE worktree_id = ?1",
                        open = word(WorktreeStatus::Open)
                    ),
                    [wt, &task.task_id],
                )?;
            }
        }
        Ok(task)
    })
}

pub(super) fn reopen_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    finding: i64,
    ticket: ReopenTicket,
    run: &RunArg,
) -> Result<ExitCode> {
    let primary = ticket.primary.clone();
    let (r, t, f) = reopen_plan(ctx, store, finding, ticket, run)?;
    let task = queue_reopened(store, &r, &t, &f)?;
    output::println(&format!(
        "{} queued for {} from finding F{finding}.",
        task.short(),
        primary
    ));
    Ok(ExitCode::SUCCESS)
}

fn reusable(w: &finish::WorktreeRow) -> bool {
    Path::new(&w.path).exists() && w.status != "cleaned"
}

pub(super) fn dismiss_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    finding: i64,
    reason: &str,
    cleanup: bool,
) -> Result<ExitCode> {
    let f = import::get_finding(store.conn(), finding)?;
    if cleanup {
        let Some(wt) = &f.worktree_id else {
            bail!("finding F{finding} has no recorded worktree; --cleanup removes only a recorded path");
        };
        let w = finish::worktree(store.conn(), wt)?;
        let git = Git::new(&ctx.bins.harness.git);
        let o = cleanup::remove(store, &git, &w, &w.base, None)?;
        if !o.status.is_through() {
            bail!("{}", o.note);
        }
        output::println(&o.note);
    }
    import::decide(
        store.conn(),
        finding,
        FindingStatus::Dismissed,
        "orchestrator",
        reason,
    )?;
    output::println(&format!("Finding F{finding} dismissed."));
    Ok(ExitCode::SUCCESS)
}

fn no_runs_to_show(ctx: &RuntimeContext, store: &Store, arg: &RunArg) -> Result<bool> {
    let all = runs::of_project(store.conn(), &project_root(ctx)?)?;
    Ok(all.is_empty() && arg.named(ctx).is_none() && worker_id_opt(ctx).is_none())
}

fn print_no_runs(as_json: bool) -> Result<ExitCode> {
    if as_json {
        json(&serde_json::json!({ "runs": [] }))?;
    } else {
        output::println("No runs.");
    }
    Ok(ExitCode::SUCCESS)
}

fn print_status(report: &status::Report, as_json: bool) -> Result<ExitCode> {
    if as_json {
        json(report)?;
    } else {
        output::print(&status::render(report));
    }
    Ok(exit_of(report.complete))
}

pub(super) fn status_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    arg: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    if no_runs_to_show(ctx, store, arg)? {
        return print_no_runs(as_json);
    }
    let run = resolve_run(ctx, store, arg)?;
    let mut report = status::report(store.conn(), &run)?;
    report.seat = taskledger_claim::status_line(ctx, store, &run)?;
    let tasks: Vec<&tasks::Task> = report.tasks.iter().map(|line| &line.task).collect();
    let shown = shown_approvals(ctx, &tasks);
    report.shown_approvals = shown;
    print_status(&report, as_json)
}

pub(super) fn show(
    ctx: &RuntimeContext,
    store: &Store,
    key: &str,
    arg: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let run = resolve_run(ctx, store, arg)?;
    let conn = store.conn();
    if let Ok(t) = tasks::resolve(conn, &run.run_id, key) {
        return show_task(store, &t, as_json);
    }
    show_worker(store, &run, key, as_json)
}

fn show_worker(store: &Store, run: &Run, key: &str, as_json: bool) -> Result<ExitCode> {
    let conn = store.conn();
    let w = workers::resolve(conn, &run.run_id, key)
        .with_context(|| format!("'{key}' is neither a task nor a worker of run {}", run.slug))?;
    let events = status::events(conn, "worker_id", &w.worker_id)?;
    if as_json {
        let stops = status::stops(conn, &w.worker_id)?;
        json(&serde_json::json!({ "worker": w, "events": events, "stops": stops }))?;
    } else {
        print_worker(&w, &events);
    }
    Ok(ExitCode::SUCCESS)
}

fn show_task(store: &Store, t: &tasks::Task, as_json: bool) -> Result<ExitCode> {
    let conn = store.conn();
    let events = status::events(conn, "task_id", &t.task_id)?;
    let attempts = workers::attempts_at(conn, &t.task_id)?;
    let blockers = tasks::blockers(conn, &t.task_id)?;
    let skill_steps = status::list_skill_steps(conn, &t.task_id)?;
    let team = teams::view(conn, t)?;
    if as_json {
        let own = tasks::files(
            conn,
            &t.task_id,
            horch_core::taskledger::model::FileMode::Own,
        )?;
        let mut shown = serde_json::json!({
            "task": t, "events": events, "attempts": attempts,
            "blocked_by": blockers.iter().map(|b| b.short()).collect::<Vec<_>>(),
            "own": own, "skill_steps": skill_steps,
        });
        if let Some(team) = team {
            shown["team"] = serde_json::to_value(team)?;
        }
        json(&shown)?;
    } else {
        print_task(t, &blockers, &attempts, &events);
        print_skill_steps(&skill_steps);
        if let Some(team) = team {
            output::print(&team.to_string());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn print_skill_steps(steps: &[SkillStepReport]) {
    for s in steps {
        let note = s
            .note
            .as_deref()
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        output::println(&format!(
            "Step {} {}: {}{note}. Attempt {}, {}.",
            s.skill_id, s.step_id, s.status, s.attempt, s.recorded_at
        ));
    }
}

fn print_task(
    t: &tasks::Task,
    blockers: &[tasks::Task],
    attempts: &[workers::Worker],
    events: &[status::EventLine],
) {
    output::println(&format!("{} {}: {}", t.short(), t.status, t.title));
    output::println(&format!(
        "Ticket: {}",
        t.task_file.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Persona: {} (primary {}, fallback {}).",
        t.claimable_by.as_deref().unwrap_or("-"),
        t.primary_persona.as_deref().unwrap_or("-"),
        t.fallback_persona.as_deref().unwrap_or("-")
    ));
    if !blockers.is_empty() {
        output::println(&format!(
            "Blocked by: {}",
            blockers
                .iter()
                .map(|b| format!("{} ({})", b.short(), b.status))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for a in attempts {
        output::println(&format!(
            "Attempt {}: {} {}{}",
            a.attempt.unwrap_or(0),
            a.label(),
            a.status,
            a.end_reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default()
        ));
    }
    print_events(events);
}

fn print_events(events: &[status::EventLine]) {
    for e in events {
        output::println(&format!(
            "  {} {:<10} {:<13} {}",
            e.at, e.actor, e.kind, e.text
        ));
    }
}

fn print_worker(w: &workers::Worker, events: &[status::EventLine]) {
    output::println(&format!(
        "{} {} ({}), persona {}.",
        w.label(),
        w.status,
        w.worker_id,
        w.persona.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Supervisor PID {} (start {}), agent PID {} (start {}), pane {}, host {}.",
        opt(w.supervisor_pid),
        opt(w.supervisor_started),
        opt(w.agent_pid),
        opt(w.agent_started),
        w.pane_id.as_deref().unwrap_or("-"),
        w.host.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Session {}. Transcript {}.",
        w.session_id.as_deref().unwrap_or("-"),
        w.transcript_path.as_deref().unwrap_or("-")
    ));
    output::println(&format!(
        "Last checkin {}. Last progress {} ({}). Stall rounds {}.",
        w.last_checkin_at.as_deref().unwrap_or("-"),
        w.last_progress_at.as_deref().unwrap_or("-"),
        w.last_progress_source.as_deref().unwrap_or("-"),
        w.stall_rounds
    ));
    print_events(events);
}

fn opt(v: Option<i64>) -> String {
    v.map(|v| v.to_string()).unwrap_or_else(|| "-".into())
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["reopen"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[
    "dismiss",
    "gc",
    "import",
    "legacy add",
    "legacy assign",
    "legacy done",
    "legacy note",
    "legacy resume",
    "legacy set-session",
    "unfinished",
];

#[cfg(test)]
pub(super) const READS: &[&str] = &[
    "events",
    "facts",
    "legacy get",
    "legacy has-session",
    "legacy list",
    "legacy path",
    "path",
    "show",
    "status",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::taskledger::tests::orchestrator_with_worker_id;

    #[test]
    fn orchestrator_with_worker_id_can_read_status_without_a_run() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, store, _) = orchestrator_with_worker_id(dir.path());
        let status = status_cmd(&ctx, &store, &RunArg::default(), false).unwrap();
        assert_eq!(status, ExitCode::SUCCESS);
    }
}
