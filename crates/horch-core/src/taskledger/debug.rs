use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::evidence::{self, NewRunFile};
use super::finish::{self, check, WorktreeRow};
use super::group::ownable_path;
use super::model::{Actor, RunFileKind, TaskStatus};
use super::runs::{self, Run};
use super::sql_words::{TASKS_ENDED, TASKS_IN_FLIGHT};
use super::store::Store;
use super::tasks::{self, NewTask, Task, ONE_OFF_TICKET};
use super::workers::{self, Worker};
use crate::digest;

pub const PERSONA: &str = "debugger";

pub const MAX_OPEN: usize = 3;

pub struct Report<'a> {
    pub title: &'a str,
    pub evidence: &'a Path,
    pub own: &'a [String],
    pub blocks_me: bool,
}

#[derive(Debug)]
pub struct Reported {
    pub task: Task,
    pub reporter: Task,
    pub already: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FixNote {
    pub role: String,
    pub text: String,
}

struct ErrorLog<'a> {
    source: &'a Path,
    bytes: Vec<u8>,
    sha256: String,
}

impl<'a> ErrorLog<'a> {
    fn read(source: &'a Path) -> Result<ErrorLog<'a>> {
        let bytes = evidence::read_source(source)?;
        let sha256 = digest::sha256_bytes(&bytes).hex();
        Ok(ErrorLog {
            source,
            bytes,
            sha256,
        })
    }

    fn place(&self, reporter: &Task) -> PathBuf {
        let name = self.source.file_name().unwrap_or_default();
        let name = format!("{}-{}", &self.sha256[..12], name.to_string_lossy());
        Path::new(&reporter.task_id).join("errors").join(name)
    }
}

pub fn report(store: &mut Store, worker_id: &str, new: &Report<'_>) -> Result<Reported> {
    let title = new.title.trim();
    if title.is_empty() || title.contains(char::is_control) {
        bail!("give the error a title of 1 line");
    }
    let log = ErrorLog::read(new.evidence)?;
    store.immediate(|tx| {
        let (worker, reporter) = finish::held_task(tx, worker_id)?;
        require_reporter(&worker, &reporter, new.blocks_me)?;
        let run = runs::get(tx, &reporter.run_id)?;
        let known = same_report(tx, &run, title, &log.sha256)?;
        let already = known.is_some();
        let task = match known {
            Some(task) => task,
            None => queue(tx, &run, &worker, &reporter, (title, new.own), &log)?,
        };
        if new.blocks_me {
            block_landing(tx, &reporter, &task)?;
        }
        Ok(Reported {
            task,
            reporter,
            already,
        })
    })
}

fn require_reporter(worker: &Worker, task: &Task, blocks_me: bool) -> Result<()> {
    let short = task.short();
    if !TASKS_IN_FLIGHT.contains(&task.status()?) {
        bail!(
            "{short} is {}: only a worker with a running task reports an error",
            task.status
        );
    }
    if worker.persona.as_deref() == Some(PERSONA) || task.is_error_report() {
        bail!(
            "{short} is the work of a {PERSONA}, and a {PERSONA} reports no error to another one. \
             Fix the cause, or send a QUESTION to the orchestrator"
        );
    }
    if blocks_me && task.is_review() {
        bail!("{short} is a review task: it lands nothing, so --blocks-me has no effect. Leave the flag out");
    }
    Ok(())
}

fn same_report(conn: &Connection, run: &Run, title: &str, sha256: &str) -> Result<Option<Task>> {
    let mut recorded =
        conn.prepare("SELECT 1 FROM run_files WHERE task_id = ?1 AND kind = ?2 AND sha256 = ?3")?;
    for task in tasks::of_run(conn, &run.run_id)? {
        if task.is_error_report()
            && task.title == title
            && task.status()? != TaskStatus::Cancelled
            && recorded.exists(params![task.task_id, RunFileKind::Other.as_str(), sha256])?
        {
            return Ok(Some(task));
        }
    }
    Ok(None)
}

fn queue(
    conn: &Connection,
    run: &Run,
    worker: &Worker,
    reporter: &Task,
    (title, own): (&str, &[String]),
    log: &ErrorLog<'_>,
) -> Result<Task> {
    require_room(conn, reporter)?;
    let default_check = require_default_check(conn, run)?;
    let root = Path::new(&run.project_root);
    let own = own
        .iter()
        .map(|path| ownable_path(root, path))
        .collect::<Result<Vec<_>>>()?;
    let evidence_root = evidence::root_of(conn)?;
    let place = log.place(reporter);
    let mut new = NewTask::work(title, ONE_OFF_TICKET, PERSONA);
    new.parent_task_id = Some(reporter.task_id.clone());
    new.own = own;
    new.ticket_snapshot = Some(ticket(
        title,
        reporter,
        &evidence_root.join(&place),
        &default_check,
    ));
    let task = tasks::add(conn, run, &new, Actor::Worker)?;
    check::set_check_timeout(&evidence_root, &task.task_id, check::MAX_CHECK_TIMEOUT)?;
    let copy = evidence::write_evidence(&evidence_root, &place, &log.bytes)?;
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &run.run_id,
            task_id: Some(&task.task_id),
            worker_id: Some(&worker.worker_id),
            kind: RunFileKind::Other,
            original_path: log.source,
            evidence_path: Some(&copy.path),
            sha256: &log.sha256,
        },
    )?;
    Ok(task)
}

fn require_room(conn: &Connection, reporter: &Task) -> Result<()> {
    let mut open = Vec::new();
    for task in tasks::of_run(conn, &reporter.run_id)? {
        if task.is_error_report()
            && task.parent_task_id.as_deref() == Some(&reporter.task_id)
            && !TASKS_ENDED.contains(&task.status()?)
        {
            open.push(task.short());
        }
    }
    if open.len() >= MAX_OPEN {
        bail!(
            "{} has {} open error reports ({}). Wait until 1 of them ends",
            reporter.short(),
            open.len(),
            open.join(", ")
        );
    }
    Ok(())
}

fn require_default_check(conn: &Connection, run: &Run) -> Result<String> {
    finish::default_check(conn, &run.run_id)?.with_context(|| {
        format!(
            "run {} has no default check, so a fix has no check to pass. Nothing was queued. \
             Send the error to the orchestrator: horch tell orchestrator \"[<role>] QUESTION: \
             <the error, the path of the evidence and your recommendation>\"",
            run.slug
        )
    })
}

fn ticket(title: &str, reporter: &Task, evidence: &Path, default_check: &str) -> String {
    format!(
        "# {title}\n\n\
         The worker of {short} ({name}) met this error outside its task and reported it.\n\n\
         Evidence: {evidence}\n\n\
         1. Read the evidence. Reproduce the error before you change a file.\n\
         2. Fix the cause, not the symptom.\n\
         3. Prove the fix with the command that showed the error.\n\n\
         horch ledger finish runs the default check of the run, with a limit of {hours} hours:\n\n\
         {default_check}\n\n\
         Do not do the work of {short}.\n",
        short = reporter.short(),
        name = reporter.title,
        evidence = evidence.display(),
        hours = check::MAX_CHECK_TIMEOUT.as_secs() / 3600
    )
}

fn block_landing(conn: &Connection, reporter: &Task, fix: &Task) -> Result<()> {
    if tasks::waits_on(conn, fix, reporter)? {
        bail!(
            "{r} cannot wait for this fix: the fix starts only after {r} ends, because their Own \
             paths overlap, or 1 of them runs alone, or a task between them waits. Leave \
             --blocks-me out, or name other --own paths",
            r = reporter.short()
        );
    }
    conn.execute(
        "INSERT OR IGNORE INTO task_deps (task_id, blocked_by) VALUES (?1, ?2)",
        params![reporter.task_id, fix.task_id],
    )?;
    Ok(())
}

pub(crate) fn open_blockers<'t>(
    conn: &Connection,
    landing: impl IntoIterator<Item = &'t Task>,
) -> Result<Vec<Task>> {
    let mut open: Vec<Task> = Vec::new();
    for task in landing {
        for fix in tasks::blockers(conn, &task.task_id)? {
            if fix.is_error_report()
                && !TASKS_ENDED.contains(&fix.status()?)
                && !open.contains(&fix)
            {
                open.push(fix);
            }
        }
    }
    Ok(open)
}

pub fn fix_notes(conn: &Connection, task_id: &str) -> Result<Vec<FixNote>> {
    let fix = tasks::get(conn, task_id)?;
    if !fix.is_error_report() {
        return Ok(Vec::new());
    }
    let ended = match fix.status()? {
        TaskStatus::Done => {
            let run = runs::get(conn, &fix.run_id)?;
            let landed = landed_text(conn, &run, &fix)?;
            format!("{} is done: {}. {landed}", fix.short(), fix.title)
        }
        TaskStatus::Cancelled => format!(
            "{} was cancelled: {}. No fix comes, and no landing waits for it.",
            fix.short(),
            fix.title
        ),
        _ => return Ok(Vec::new()),
    };
    let all = tasks::of_run(conn, &fix.run_id)?;
    let mut waiting = Vec::new();
    for task in &all {
        if tasks::blockers(conn, &task.task_id)?
            .iter()
            .any(|blocker| blocker.task_id == fix.task_id)
        {
            waiting.push(task);
        }
    }
    let mut notes = Vec::new();
    for task in &all {
        let waits = waiting.iter().any(|w| w.lands_with(task));
        let reported = fix.parent_task_id.as_deref() == Some(&task.task_id);
        if !waits && !reported {
            continue;
        }
        if let Some(role) = live_role(conn, task)? {
            let next = if waits {
                "Run horch ledger finish when your work is complete."
            } else {
                "Continue your task."
            };
            let text = format!("NOTE: {ended} {next}");
            notes.push(FixNote { role, text });
        }
    }
    Ok(notes)
}

fn landed_text(conn: &Connection, run: &Run, fix: &Task) -> Result<String> {
    let live = finish::worktree_of(conn, &fix.task_id)?;
    let landed = |row: Option<WorktreeRow>| row.and_then(|w| w.landed_commit);
    let commit = match landed(live) {
        Some(commit) => Some(commit),
        None => landed(finish::cleaned_worktree_of(conn, &fix.task_id)?),
    };
    Ok(match (commit, run.run_branch.as_deref()) {
        (Some(commit), Some(branch)) => format!("The fix is commit {commit} on {branch}."),
        (Some(commit), None) => format!("The fix is commit {commit}."),
        (None, _) => format!(
            "It landed no commit. Read its result with horch ledger show {}.",
            fix.short()
        ),
    })
}

fn live_role(conn: &Connection, task: &Task) -> Result<Option<String>> {
    if !TASKS_IN_FLIGHT.contains(&task.status()?) {
        return Ok(None);
    }
    let Some(worker) = &task.current_worker_id else {
        return Ok(None);
    };
    let worker = workers::get(conn, worker)?;
    Ok(worker
        .role
        .clone()
        .filter(|_| worker.status().is_ok_and(|s| s.is_live())))
}
