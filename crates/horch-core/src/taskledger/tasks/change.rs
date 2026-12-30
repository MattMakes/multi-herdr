use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::approval::Approval;
use super::claim::reservations;
use super::expand::{as_member, refuse_requeue};
use super::{get, ticket_sha, GateAnswer, Task, ONE_OFF_TICKET};
use crate::skills::SkillCatalog;
use crate::taskledger::finish;
use crate::taskledger::gates::{self, AnsweredBy, Release};
use crate::taskledger::map;
use crate::taskledger::model::{
    Actor, EndReason, EventKind, FileMode, FindingStatus, HeldReason, ReviewMode, RunFileKind,
    TaskStatus, WorkKind, WorkerStatus, WorktreeStatus,
};
use crate::taskledger::runs;
use crate::taskledger::safeguard;
use crate::taskledger::sql_words::{self, word};
use crate::taskledger::store::optional;
use crate::taskledger::teams;
use crate::taskledger::util::{self, About};
use crate::taskledger::workers::{self, Worker};

const RETRY_PRIORITY_BOOST: i64 = 1000;

const TRIES_WITH_THE_SAME_PERSONA: usize = 2;

const REFRESHED_FROM: &str = "ticket refreshed by horch ledger refresh: sha256 ";

pub fn fallback(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    let moved = move_to_fallback(conn, task, reason, Actor::Orchestrator)?;
    refuse_change_during_a_start(conn, task, &moved)?;
    Ok(moved)
}

fn refuse_change_during_a_start(conn: &Connection, old: &Task, new: &Task) -> Result<()> {
    if old.run_choice() == new.run_choice() && old.claimable_by == new.claimable_by {
        return Ok(());
    }
    let started = reservations(conn, &old.run_id, None)?
        .into_iter()
        .find(|(_, task)| *task == old.task_id);
    let Some((worker, _)) = started else {
        return Ok(());
    };
    let worker = workers::get(conn, &worker)?;
    bail!(
        "{task} has the worker {name} on its way, which started with the present teammate, \
         harness, model and effort of {task}. Nothing changed. Wait until it claims {task}, or stop it with horch \
         ledger stop {name} \"<reason>\", and run this command again",
        task = old.short(),
        name = worker.label()
    )
}

fn move_to_fallback(conn: &Connection, task: &Task, reason: &str, by: Actor) -> Result<Task> {
    let Some(fb) = &task.fallback_persona else {
        bail!("{} has no fallback persona", task.short());
    };
    if task.status != TaskStatus::Queued.as_str() {
        bail!(
            "{} is {}; only a queued task moves to its fallback",
            task.short(),
            task.status
        );
    }
    conn.execute(
        "UPDATE tasks SET claimable_by = ?2, fallback_reason = ?3, updated_at = ?4 WHERE task_id = ?1",
        params![task.task_id, fb, reason, util::now()],
    )?;
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        by,
        EventKind::Fallback,
        &format!("{} moves to fallback {fb}: {reason}", task.short()),
    )?;
    get(conn, &task.task_id)
}

pub fn cancel(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    cancel_by(conn, task, reason, Actor::Orchestrator)
}

pub(in crate::taskledger) fn cancel_for_team(
    conn: &Connection,
    member: &Task,
    reason: &str,
) -> Result<Task> {
    cancel_by(conn, member, reason, Actor::Horch)
}

impl Task {
    pub(in crate::taskledger) fn apply_gate_default(
        &self,
        conn: &Connection,
        default: GateAnswer,
        timeout_s: i64,
    ) -> Result<Task> {
        let reason = format!(
            "no answer in {timeout_s} s, so the default {} applies",
            default.as_str()
        );
        match default {
            GateAnswer::Yes => {
                if let Some(question) = self.gate_question() {
                    let opened = Release {
                        question: question.to_string(),
                        answer: format!("no answer in {timeout_s} s, default yes"),
                        by: AnsweredBy::Default,
                    };
                    gates::record_release(conn, self, &opened)?;
                }
                release(
                    conn,
                    self,
                    &format!("by its gate: {reason}"),
                    &reason,
                    Actor::Watchdog,
                )
            }
            GateAnswer::No => cancel_by(conn, self, &reason, Actor::Watchdog),
        }
    }
}

fn cancel_by(conn: &Connection, task: &Task, reason: &str, by: Actor) -> Result<Task> {
    if matches!(task.status.as_str(), "done" | "cancelled") {
        bail!("{} is already {}", task.short(), task.status);
    }
    let why = format!("task cancelled: {reason}");
    gates::record_refusal(conn, task, reason, by)?;
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {cancelled}, summary = COALESCE(summary, ?2), updated_at = ?3,
                finished_at = ?3, current_worker_id = NULL, held_reason = NULL
             WHERE task_id = ?1",
            cancelled = word(TaskStatus::Cancelled)
        ),
        params![task.task_id, format!("cancelled: {reason}"), util::now()],
    )?;
    if let Some(w) = &task.current_worker_id {
        workers::end(conn, w, WorkerStatus::Stopped, &why, None)?;
    }
    let open: Vec<String> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT worktree_id FROM worktrees WHERE task_id = ?1 AND status IN ({open})",
            open = sql_words::list(sql_words::WORKTREES_OPEN)
        ))?;
        let ids = stmt
            .query_map([&task.task_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        ids
    };
    for id in open {
        finish::set_worktree(conn, &id, WorktreeStatus::Abandoned, Some(&why))?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        by,
        EventKind::Cancelled,
        &format!("{} cancelled: {reason}", task.short()),
    )?;
    get(conn, &task.task_id)
}

fn orchestrator_note(conn: &Connection, task: &Task, text: &str) -> Result<()> {
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        Actor::Orchestrator,
        EventKind::Note,
        text,
    )
}

pub fn set_check(
    conn: &Connection,
    task: &Task,
    command: Option<&str>,
    reason: &str,
) -> Result<Task> {
    if matches!(task.status()?, TaskStatus::Done | TaskStatus::Cancelled) {
        bail!(
            "{} is {}; set-check changes only an open task. Requeue it first with horch ledger requeue {} \"<reason>\"",
            task.short(),
            task.status,
            task.short()
        );
    }
    if command.is_some_and(|c| c.trim().is_empty()) {
        bail!("the check command is empty; give a command or the word none");
    }
    finish::reset_checks(conn, task)?;
    conn.execute(
        "UPDATE tasks SET land_check = ?2, check_none = ?3, updated_at = ?4 WHERE task_id = ?1",
        params![task.task_id, command, command.is_none() as i64, util::now()],
    )?;
    let new = get(conn, &task.task_id)?;
    orchestrator_note(
        conn,
        task,
        &format!(
            "{} check changed by horch ledger set-check from {} to {}: {reason}",
            task.short(),
            task.check_label(),
            new.check_label()
        ),
    )?;
    Ok(new)
}

fn ticket_path(conn: &Connection, task: &Task) -> Result<std::path::PathBuf> {
    let file = task
        .task_file
        .as_deref()
        .filter(|f| *f != ONE_OFF_TICKET)
        .with_context(|| format!("{} has no ticket file to read", task.short()))?;
    let root = runs::get(conn, &task.run_id)?.project_root;
    let path = std::path::Path::new(&root).join(file);
    if !path.is_file() {
        bail!(
            "the ticket file {} of {} does not exist",
            path.display(),
            task.short()
        );
    }
    Ok(path)
}

fn require_refreshable(task: &Task) -> Result<()> {
    match task.status()? {
        TaskStatus::Queued => Ok(()),
        TaskStatus::Running | TaskStatus::Landing => bail!(
            "{} is {}; its worker reads the old ticket. Stop the worker first with horch ledger stop <worker> \"<reason>\", then run horch ledger refresh {} again",
            task.short(),
            task.status,
            task.short()
        ),
        TaskStatus::Done | TaskStatus::Cancelled => bail!(
            "{} is {}; refresh changes only a queued or held task. Requeue it first with horch ledger requeue {} \"<reason>\"",
            task.short(),
            task.status,
            task.short()
        ),
    }
}

fn require_ticket_format(
    task: &Task,
    text: &str,
    catalog: &SkillCatalog,
    root: &Path,
) -> Result<()> {
    let file = task.task_file.as_deref().unwrap_or_default();
    let problems: Vec<String> = map::ticket_problems_in(text, catalog, Some(root))
        .into_iter()
        .map(|(line, p)| format!("{file}:{line}: {p}"))
        .collect();
    if !problems.is_empty() {
        bail!(
            "the ticket of {} breaks the ticket format; nothing changed:\n{}",
            task.short(),
            problems.join("\n")
        );
    }
    Ok(())
}

fn claimable_after(task: &Task, primary: &str, fallback: Option<&str>) -> String {
    match fallback.filter(|_| task.is_on_fallback()) {
        Some(f) => f.to_string(),
        None => primary.to_string(),
    }
}

fn still_in_its_team(conn: &Connection, task: &Task, text: &str) -> Result<String> {
    let Some(placeholder) = teams::placeholder_of(conn, task)? else {
        return Ok(text.to_string());
    };
    let team = teams::team_of(&placeholder)?
        .with_context(|| format!("{} has no Member line", placeholder.short()))?;
    let facts = map::ticket_facts(text);
    let persona = facts.primary.unwrap_or_default();
    let approved = Approval::all_of(&placeholder);
    let own = Approval::all_in(Some(text), Some(&persona), facts.fallback.as_deref());
    if let Some(approval) = own.iter().find(|a| !approved.contains(a)) {
        bail!(
            "the ticket of {t} {approval}, and its team {} does not. Ask the operator. After a yes, cancel {t} and queue the work as a new ticket with horch ledger add",
            placeholder.short(),
            t = task.short()
        );
    }
    as_member(text, &persona, &placeholder, &team)
}

fn store_ticket(conn: &Connection, task: &Task, text: &str) -> Result<()> {
    let f = map::ticket_facts(text);
    let primary = f
        .primary
        .clone()
        .context("the ticket names no primary persona")?;
    conn.execute(
        "UPDATE tasks SET title = ?2, primary_persona = ?3, fallback_persona = ?4,
            claimable_by = ?5, parallel = ?6, land_check = ?7, check_none = ?8, work_kind = ?9,
            review_mode = ?10, skills = ?11, ticket_snapshot = ?12, ticket_sha = ?13,
            updated_at = ?14, phase = COALESCE(?15, phase)
         WHERE task_id = ?1",
        params![
            task.task_id,
            f.title.clone().unwrap_or_else(|| task.title.clone()),
            primary,
            f.fallback,
            claimable_after(task, &primary, f.fallback.as_deref()),
            f.parallel.unwrap_or(task.parallel) as i64,
            f.check,
            f.check_none as i64,
            f.kind.map(WorkKind::as_str),
            f.review_mode().map(ReviewMode::as_str),
            util::json_list(&f.skills),
            text,
            ticket_sha(text),
            util::now(),
            f.workflow_phase
        ],
    )?;
    conn.execute("DELETE FROM task_files WHERE task_id = ?1", [&task.task_id])?;
    for (paths, mode) in [(&f.own, FileMode::Own), (&f.no_touch, FileMode::DoNotTouch)] {
        for p in paths {
            conn.execute(
                "INSERT OR IGNORE INTO task_files (task_id, path, mode) VALUES (?1, ?2, ?3)",
                params![task.task_id, p.trim(), mode.as_str()],
            )?;
        }
    }
    Ok(())
}

pub fn ticket_text(conn: &Connection, task: &Task) -> Result<String> {
    require_refreshable(task)?;
    let path = ticket_path(conn, task)?;
    std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
}

pub fn refresh(conn: &Connection, task: &Task, catalog: &SkillCatalog) -> Result<Task> {
    let text = ticket_text(conn, task)?;
    let root = runs::get(conn, &task.run_id)?.project_root;
    task.refresh_with(conn, catalog, &text, Path::new(&root))
}

impl Task {
    pub fn refresh_with(
        &self,
        conn: &Connection,
        catalog: &SkillCatalog,
        text: &str,
        root: &Path,
    ) -> Result<Task> {
        require_refreshable(self)?;
        require_ticket_format(self, text, catalog, root)?;
        store_ticket(conn, self, &still_in_its_team(conn, self, text)?)?;
        let new = get(conn, &self.task_id)?;
        refuse_change_during_a_start(conn, self, &new)?;
        orchestrator_note(
            conn,
            self,
            &format!(
                "{} {REFRESHED_FROM}{} -> {}",
                self.short(),
                short_ticket_sha(self),
                short_ticket_sha(&new)
            ),
        )?;
        Ok(new)
    }

    pub fn reads_run_branch(&self, conn: &Connection) -> Result<bool> {
        let kept_copies: i64 = conn.query_row(
            "SELECT count(*) FROM run_files
             WHERE task_id = ?1 AND kind IN (?2, ?3) AND evidence_path IS NOT NULL",
            [
                self.task_id.as_str(),
                RunFileKind::Ticket.as_str(),
                RunFileKind::Brief.as_str(),
            ],
            |r| r.get(0),
        )?;
        Ok(kept_copies > 0)
    }
}

fn short_ticket_sha(task: &Task) -> &str {
    task.ticket_sha
        .as_deref()
        .map_or("none", |sha| &sha[..sha.len().min(12)])
}

pub fn hold(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    if reason.is_empty() {
        bail!("horch ledger hold needs a reason");
    }
    if let Some(held) = &task.held_reason {
        bail!("{} is already held: {held}", task.short());
    }
    if !matches!(task.status()?, TaskStatus::Queued | TaskStatus::Running) {
        bail!(
            "{} is {}; only a queued or running task is held",
            task.short(),
            task.status
        );
    }
    set_held(
        conn,
        task,
        &format!("{}{reason}", HeldReason::OPERATOR_PREFIX),
    )?;
    if let Some(w) = &task.current_worker_id {
        let why = format!("task held by the operator: {reason}");
        workers::end(conn, w, WorkerStatus::Stopped, &why, None)?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: task.current_worker_id.as_deref(),
        },
        Actor::Orchestrator,
        EventKind::Blocked,
        &format!(
            "{t} is held by the operator: {reason}. Release it with horch ledger requeue {t} \"<reason>\".",
            t = task.short()
        ),
    )?;
    get(conn, &task.task_id)
}

fn set_held(conn: &Connection, task: &Task, held_reason: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL, held_reason = ?2,
                updated_at = ?3
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, held_reason, util::now()],
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requeue {
    Skipped,
    Queued,
    Held,
    SafeguardStop,
}

pub fn requeue(conn: &Connection, task_id: &str, why: &str) -> Result<Requeue> {
    let task = get(conn, task_id)?;
    if !matches!(task.status.as_str(), "running" | "landing") {
        return Ok(Requeue::Skipped);
    }
    if safeguard::stopped_the_holder_of(conn, &task)? {
        hold_after_a_safeguard_stop(conn, &task)?;
        return Ok(Requeue::SafeguardStop);
    }
    let max = runs::get(conn, &task.run_id)?.max_attempts;
    let failed = failed_attempts(conn, &task)?;
    let claimed = claimed_after_the_move(conn, &task)?;
    let is_of_this_try = |w: &Worker| {
        w.persona == task.claimable_by && (!task.is_on_fallback() || claimed.contains(&w.worker_id))
    };
    let of_this_try: Vec<&Worker> = failed.iter().filter(|w| is_of_this_try(w)).collect();
    match next_try(&task, failed.len(), &of_this_try, max) {
        NextTry::None => {
            hold_after_failures(conn, &task, &failed)?;
            return Ok(Requeue::Held);
        }
        NextTry::SamePersona => queue_first_in_line(conn, &task, why)?,
        NextTry::Fallback { reason } => {
            queue_first_in_line(conn, &task, why)?;
            move_to_fallback(conn, &get(conn, task_id)?, &reason, Actor::Horch)?;
        }
    }
    Ok(Requeue::Queued)
}

enum NextTry {
    SamePersona,
    Fallback { reason: String },
    None,
}

fn next_try(task: &Task, failed: usize, of_this_try: &[&Worker], max_attempts: i64) -> NextTry {
    if failed as i64 >= max_attempts {
        return NextTry::None;
    }
    if of_this_try.len() < TRIES_WITH_THE_SAME_PERSONA {
        return NextTry::SamePersona;
    }
    if !task.has_unused_fallback() {
        return NextTry::None;
    }
    NextTry::Fallback {
        reason: format!(
            "{} attempts of {} failed: {}",
            of_this_try.len(),
            task.claimable_by.as_deref().unwrap_or("?"),
            ends_of(of_this_try.iter().copied()).join("; ")
        ),
    }
}

fn claimed_after_the_move(conn: &Connection, task: &Task) -> Result<BTreeSet<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT worker_id FROM events
         WHERE task_id = ?1 AND kind = {claimed} AND worker_id IS NOT NULL
           AND event_id > (SELECT min(event_id) FROM events
                           WHERE task_id = ?1 AND kind = {fallback})",
        claimed = word(EventKind::Claimed),
        fallback = word(EventKind::Fallback)
    ))?;
    let workers = stmt
        .query_map([&task.task_id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(workers)
}

fn failed_attempts(conn: &Connection, task: &Task) -> Result<Vec<Worker>> {
    let mut attempts = counted_attempts(conn, task)?;
    attempts.retain(|w| w.end_reason.as_deref() != Some(EndReason::HandedOff.as_str()));
    Ok(attempts)
}

fn hold_after_a_safeguard_stop(conn: &Connection, task: &Task) -> Result<()> {
    let reason = safeguard::REASON;
    set_held(
        conn,
        task,
        &format!("{}{reason}", HeldReason::OPERATOR_PREFIX),
    )?;
    util::event(
        conn,
        &about_holder(task),
        Actor::Horch,
        EventKind::Blocked,
        &format!(
            "{t} is held for the operator: {reason}. Release it with horch ledger requeue {t} \"<reason>\".",
            t = task.short()
        ),
    )
}

fn hold_after_failures(conn: &Connection, task: &Task, failed: &[Worker]) -> Result<()> {
    let held = format!("{} attempts failed", failed.len());
    set_held(conn, task, &held)?;
    util::event(
        conn,
        &about_holder(task),
        Actor::Horch,
        EventKind::Blocked,
        &format!(
            "{t} is held for the operator: {held} ({}). Release it with horch ledger requeue {t} \"<reason>\".",
            ends_of(failed).join("; "),
            t = task.short()
        ),
    )
}

fn queue_first_in_line(conn: &Connection, task: &Task, why: &str) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, current_worker_id = NULL,
                priority = priority - ?2, updated_at = ?3
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, RETRY_PRIORITY_BOOST, util::now()],
    )?;
    util::event(
        conn,
        &about_holder(task),
        Actor::Horch,
        EventKind::Requeued,
        &format!("{} is queued again, first in line: {why}", task.short()),
    )
}

fn about_holder(task: &Task) -> About<'_> {
    About {
        run: Some(&task.run_id),
        task: Some(&task.task_id),
        worker: task.current_worker_id.as_deref(),
    }
}

pub fn attempt_ends(conn: &Connection, task: &Task) -> Result<Vec<String>> {
    Ok(ends_of(&counted_attempts(conn, task)?))
}

fn counted_attempts(conn: &Connection, task: &Task) -> Result<Vec<Worker>> {
    let mut attempts = workers::attempts_at(conn, &task.task_id)?;
    attempts.retain(|w| w.attempt.is_some_and(|a| a > task.attempt_floor));
    Ok(attempts)
}

fn ends_of<'a>(attempts: impl IntoIterator<Item = &'a Worker>) -> Vec<String> {
    attempts
        .into_iter()
        .map(|w| w.end_reason.as_ref().unwrap_or(&w.status).clone())
        .collect()
}

pub fn requeue_by_operator(conn: &Connection, task: &Task, reason: &str) -> Result<Task> {
    refuse_requeue(conn, task)?;
    if task.is_held_for_failed_attempts() && !changed_since_last_attempt(conn, task)? {
        bail!(needs_a_change(task, task.reads_run_branch(conn)?));
    }
    release_by_operator(conn, task, &format!("by the operator: {reason}"), reason)
}

pub fn repeat_by_operator(conn: &Connection, task: &Task, why: &str) -> Result<Task> {
    refuse_requeue(conn, task)?;
    if why.trim().is_empty() {
        bail!("horch ledger requeue --same needs a reason");
    }
    release_by_operator(
        conn,
        task,
        &format!("by the operator with no change: {why}"),
        why,
    )
}

fn release_by_operator(conn: &Connection, task: &Task, how: &str, reason: &str) -> Result<Task> {
    let question = gates::question_to_release(conn, task)?;
    let released = release(conn, task, how, reason, Actor::Orchestrator)?;
    if let Some(question) = question {
        let answered = Release {
            question,
            answer: reason.to_string(),
            by: AnsweredBy::Operator,
        };
        gates::record_release(conn, task, &answered)?;
    }
    gates::record_operator_answer(conn, &task.task_id, GateAnswer::Yes, &util::now())?;
    Ok(released)
}

fn changed_since_last_attempt(conn: &Connection, task: &Task) -> Result<bool> {
    let attempts = counted_attempts(conn, task)?;
    let Some(last) = attempts.last() else {
        return Ok(true);
    };
    let moved_since =
        task.is_on_fallback() && !claimed_after_the_move(conn, task)?.contains(&last.worker_id);
    if moved_since || last.persona != task.claimable_by {
        return Ok(true);
    }
    let sha_then = ticket_sha_before_refreshes(conn, task, last)?;
    Ok(sha_then.is_some_and(|sha| sha != short_ticket_sha(task)))
}

fn ticket_sha_before_refreshes(
    conn: &Connection,
    task: &Task,
    attempt: &Worker,
) -> Result<Option<String>> {
    let first_refresh: Option<String> = optional(conn.query_row(
        &format!(
            "SELECT text FROM events
             WHERE task_id = ?1 AND kind = {note} AND actor = {orchestrator}
               AND instr(text, ?3) > 0
               AND event_id > (SELECT max(event_id) FROM events
                               WHERE task_id = ?1 AND worker_id = ?2 AND kind = {claimed})
             ORDER BY event_id LIMIT 1",
            note = word(EventKind::Note),
            orchestrator = word(Actor::Orchestrator),
            claimed = word(EventKind::Claimed)
        ),
        params![task.task_id, attempt.worker_id, REFRESHED_FROM],
        |r| r.get(0),
    ))?;
    Ok(first_refresh.and_then(|text| {
        let (_, shas) = text.split_once(REFRESHED_FROM)?;
        shas.split_once(" -> ").map(|(old, _)| old.to_string())
    }))
}

fn needs_a_change(task: &Task, reads_run_branch: bool) -> String {
    let t = task.short();
    let requeue = format!("then horch ledger requeue {t} \"<reason>\"");
    let ticket = task.task_file.as_deref().filter(|f| *f != ONE_OFF_TICKET);
    let fallback = task
        .fallback_persona
        .as_deref()
        .filter(|_| task.has_unused_fallback());
    let choices = [
        Some("find the cause: horch ledger add --file <ticket> --primary researcher".to_string()),
        ticket.map(|file| {
            let edit = match reads_run_branch {
                true => format!("land the new {file} on the run branch"),
                false => format!("edit {file}"),
            };
            format!("change the ticket: {edit}, then horch ledger refresh {t}, {requeue}")
        }),
        fallback.map(|f| {
            format!(
                "move it to its fallback {f}: horch ledger fallback {t} \"<reason>\", {requeue}"
            )
        }),
        Some(format!("cancel it: horch ledger cancel {t} \"<reason>\"")),
        Some(format!(
            "repeat it with no change: horch ledger requeue {t} --same \"<why>\""
        )),
    ];
    let choices: Vec<String> = choices
        .into_iter()
        .flatten()
        .map(|choice| format!("- {choice}"))
        .collect();
    format!(
        "{t} is held: {}. Its ticket and its persona are those of the last attempt, so a requeue repeats the same try. Choose 1:\n{}",
        task.held_reason.as_deref().unwrap_or_default(),
        choices.join("\n")
    )
}

fn release(conn: &Connection, task: &Task, how: &str, reason: &str, by: Actor) -> Result<Task> {
    let held = task.status == TaskStatus::Queued.as_str() && task.held_reason.is_some();
    if !held && task.status != TaskStatus::Cancelled.as_str() {
        bail!(
            "{} is {}; only a held or cancelled task is requeued",
            task.short(),
            task.status
        );
    }
    let now = util::now();
    if task.is_parked() {
        resume_parked_worktree(conn, task)?;
    }
    conn.execute(
        &format!(
            "UPDATE tasks SET status = {queued}, held_reason = NULL, attempt_floor = attempts,
                current_worker_id = NULL, summary = CASE WHEN status = {cancelled} THEN NULL ELSE summary END,
                finished_at = NULL, updated_at = ?2
             WHERE task_id = ?1",
            queued = word(TaskStatus::Queued),
            cancelled = word(TaskStatus::Cancelled)
        ),
        params![task.task_id, now],
    )?;
    let kept: Option<(String, String)> = optional(conn.query_row(
        &format!(
            "SELECT worktree_id, path FROM worktrees WHERE task_id = ?1 AND status = {abandoned}
             ORDER BY created_at DESC, rowid DESC LIMIT 1",
            abandoned = word(WorktreeStatus::Abandoned)
        ),
        [&task.task_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    if let Some((id, _)) = kept.filter(|(_, p)| std::path::Path::new(p).exists()) {
        conn.execute(
            &format!(
                "UPDATE worktrees SET status = {open}, worker_id = NULL, reason = NULL WHERE worktree_id = ?1",
                open = word(WorktreeStatus::Open)
            ),
            [&id],
        )?;
        conn.execute(
            &format!(
                "UPDATE import_findings SET status = {requeued}, decided_by = 'orchestrator',
                    decided_at = ?2, decision_note = ?3
                 WHERE task_id = ?1 AND status = {open} AND kind = 'task_cancelled_open_worktree'",
                requeued = word(FindingStatus::Requeued),
                open = word(FindingStatus::Open)
            ),
            params![task.task_id, now, reason],
        )?;
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        by,
        EventKind::Requeued,
        &format!("{} is queued again {how}", task.short()),
    )?;
    get(conn, &task.task_id)
}

fn resume_parked_worktree(conn: &Connection, task: &Task) -> Result<()> {
    conn.execute(
        &format!(
            "UPDATE worktrees SET status = {open}, worker_id = NULL, reason = NULL
             WHERE task_id = ?1 AND status = {unlanded}",
            open = word(WorktreeStatus::Open),
            unlanded = word(WorktreeStatus::Unlanded)
        ),
        [&task.task_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
