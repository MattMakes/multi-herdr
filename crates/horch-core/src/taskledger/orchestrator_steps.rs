use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};

use super::evidence::{self, Evidence, NewRunFile};
use super::finish::group::{self, LeftBehind, Unlanded};
use super::gates;
use super::git::Git;
use super::map::team_fields;
use super::model::{Actor, EventKind, OutboxEvent, RunFileKind, TaskStatus};
use super::outbox::Wake;
use super::runs::Run;
use super::sql_words::word;
use super::store::optional;
use super::tasks::{self, Task};
use super::teams::{self, Missing};
use super::util::{self, About};

const FIELD: &str = "Orchestrator";
const RESULT_FILE: &str = "orchestrator-result.md";
const PATHS_IN_A_WAKE: usize = 6;
const SUMMARY_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrchestratorWork {
    Decide,
    Plan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub task: String,
    pub title: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub task: Task,
    pub prompt: String,
    pub reports: Vec<Report>,
    pub missing: Vec<Missing>,
    pub waits_for: Vec<Task>,
    pub next: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    Now { task: Task, copy: PathBuf },
    Before { task: Task },
}

impl OrchestratorWork {
    pub fn parse(word: &str) -> Option<OrchestratorWork> {
        match word {
            "decide" => Some(OrchestratorWork::Decide),
            "plan" => Some(OrchestratorWork::Plan),
            _ => None,
        }
    }

    pub fn of(task: &Task) -> Option<OrchestratorWork> {
        let ticket = task.ticket_snapshot.as_deref()?;
        if team_fields::problem(ticket).is_some() {
            return None;
        }
        OrchestratorWork::parse(teams::values(ticket, FIELD).first()?)
    }
}

pub(super) fn next_action(task: &Task) -> Option<String> {
    let t = task.short();
    if let Some(repair) = repair_of_the_ticket(task) {
        return Some(repair);
    }
    let read =
        format!("Read the prompt and the reports with horch ledger orchestrator-step show {t}");
    match (OrchestratorWork::of(task), gates::fan_out_map(task)) {
        (Some(OrchestratorWork::Decide), _) => Some(format!(
            "{read}. Write the result to a file, then run horch ledger orchestrator-step done {t} --result <file>"
        )),
        (Some(OrchestratorWork::Plan), Some(map)) => Some(format!(
            "{read}. Write the map of the team, then queue it with {}",
            gates::expansion_command(task, &map)
        )),
        (_, Some(map)) => Some(format!(
            "Queue the tickets of its map with {}",
            gates::expansion_command(task, &map)
        )),
        (_, None) => teams::is_made_by_horch(task)
            .then(|| "horch makes the tickets of this team at its next check".to_string()),
    }
}

fn repair_of_the_ticket(task: &Task) -> Option<String> {
    let (line, problem) = team_fields::problem(task.ticket_snapshot.as_deref()?)?;
    Some(format!(
        "Its ticket is wrong in line {line}, so nobody works on it: {problem}. Correct the ticket, then run horch ledger refresh {}",
        task.short()
    ))
}

pub fn open(conn: &Connection, run: &Run) -> Result<Vec<Task>> {
    let mut open = Vec::new();
    for task in tasks::of_run(conn, &run.run_id)? {
        let is_free = task.status == TaskStatus::Queued.as_str()
            && task.held_reason.is_none()
            && !teams::is_made_by_horch(&task);
        if is_free && next_action(&task).is_some() && unfinished_blockers(conn, &task)?.is_empty() {
            open.push(task);
        }
    }
    Ok(open)
}

fn unfinished_blockers(conn: &Connection, task: &Task) -> Result<Vec<Task>> {
    let mut blockers = tasks::blockers(conn, &task.task_id)?;
    blockers.retain(|b| b.status != TaskStatus::Done.as_str());
    Ok(blockers)
}

pub fn wakes(conn: &Connection, git: &Git, run: &Run) -> Result<Vec<Wake>> {
    let steps = open(conn, run)?;
    let steps = steps
        .iter()
        .map(|task| Ok(wake(task, &reports_before(conn, &task.task_id)?)));
    let groups = group::with_no_open_task(conn, &run.run_id)?;
    steps
        .chain(groups.iter().map(|unlanded| {
            let left = LeftBehind::of(conn, git, run, &unlanded.group).unwrap_or_default();
            Ok(group_wake(unlanded, &left))
        }))
        .collect()
}

fn group_wake(unlanded: &Unlanded, left: &LeftBehind) -> Wake {
    let next = if left.is_empty() {
        format!("Run {}.", unlanded.command())
    } else {
        left.text(PATHS_IN_A_WAKE)
    };
    let text = format!(
        "[horch] NOTE: No open task is left to land group {}. {} are finished and wait for it. {next}",
        unlanded.group,
        unlanded.finished.join(", ")
    );
    Wake::new(OutboxEvent::Held, format!("group:{}", unlanded.group), text)
        .on_board(format!("group-open:{}", unlanded.finished.join(",")))
}

fn wake(task: &Task, reports: &[Report]) -> Wake {
    let text = format!(
        "[horch] NOTE: {} is your own step: {}. Its blockers are done.{} {}.",
        task.short(),
        task.title,
        paths_text(reports),
        next_action(task).unwrap_or_default()
    );
    Wake::new(OutboxEvent::Held, format!("step:{}", task.task_id), text)
        .on_board(format!("step-open:{}", task.updated_at))
}

fn paths_text(reports: &[Report]) -> String {
    if reports.is_empty() {
        return String::new();
    }
    let named: Vec<String> = reports
        .iter()
        .take(PATHS_IN_A_WAKE)
        .map(|r| format!("{} {}", r.task, r.path))
        .collect();
    let more = match reports.len().saturating_sub(PATHS_IN_A_WAKE) {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    format!(" Reports: {}{more}.", named.join(", "))
}

pub fn reports_before(conn: &Connection, task_id: &str) -> Result<Vec<Report>> {
    files_before(
        conn,
        task_id,
        &[RunFileKind::Report, RunFileKind::Decisions],
    )
}

pub fn decisions_before(conn: &Connection, task_id: &str) -> Result<Vec<Report>> {
    files_before(conn, task_id, &[RunFileKind::Decisions])
}

fn files_before(conn: &Connection, task_id: &str, kinds: &[RunFileKind]) -> Result<Vec<Report>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.seq, t.title, coalesce(f.evidence_path, f.original_path)
           FROM task_deps d
           JOIN tasks t ON t.task_id = d.blocked_by
           JOIN run_files f ON f.task_id = t.task_id
          WHERE d.task_id = ?1 AND t.status = {done} AND f.kind IN ({kinds})
          ORDER BY t.seq, f.rowid",
        done = word(TaskStatus::Done),
        kinds = super::sql_words::list(kinds)
    ))?;
    let reports = stmt
        .query_map([task_id], |r| {
            Ok(Report {
                task: format!("T-{}", r.get::<_, i64>(0)?),
                title: r.get(1)?,
                path: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(reports)
}

pub fn show(conn: &Connection, task: &Task) -> Result<Shown> {
    let next = next_action(task).with_context(|| not_a_step(task))?;
    Ok(Shown {
        task: task.clone(),
        prompt: task.ticket_snapshot.clone().unwrap_or_default(),
        reports: reports_before(conn, &task.task_id)?,
        missing: teams::missing_before(conn, task)?,
        waits_for: unfinished_blockers(conn, task)?,
        next,
    })
}

fn not_a_step(task: &Task) -> String {
    format!(
        "{} is no orchestrator step: its ticket has no **Orchestrator:** field",
        task.short()
    )
}

pub fn end(conn: &Connection, task: &Task, result: &Path) -> Result<Ended> {
    let task = &tasks::get(conn, &task.task_id)?;
    refuse_other_work(task)?;
    let sha256 = checked_result(result)?;
    match task.status()? {
        TaskStatus::Done => return ended_before(conn, task, &sha256),
        TaskStatus::Queued => {}
        other => bail!("{} is {other}, so it takes no result", task.short()),
    }
    refuse_closed_step(conn, task)?;
    let copy = keep_result(conn, task, result)?;
    let summary = summary_of(result)?;
    let ended = conn.execute(
        &format!(
            "UPDATE tasks SET status = {done}, summary = ?2, updated_at = ?3, finished_at = ?3
             WHERE task_id = ?1 AND status = {queued}",
            done = word(TaskStatus::Done),
            queued = word(TaskStatus::Queued)
        ),
        params![task.task_id, summary, util::now()],
    )?;
    if ended == 0 {
        bail!("{} is no longer queued. Nothing changed.", task.short());
    }
    util::event(
        conn,
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Orchestrator,
        EventKind::Done,
        &format!("{} is done by the orchestrator: {summary}", task.short()),
    )?;
    Ok(Ended::Now {
        task: tasks::get(conn, &task.task_id)?,
        copy: copy.path,
    })
}

fn refuse_other_work(task: &Task) -> Result<()> {
    if let Some(repair) = repair_of_the_ticket(task) {
        bail!("{}: {repair}. Nothing changed.", task.short());
    }
    match OrchestratorWork::of(task) {
        Some(OrchestratorWork::Decide) => Ok(()),
        Some(OrchestratorWork::Plan) => bail!(
            "{} plans a team, so a map ends it and not a result. {}. Nothing changed.",
            task.short(),
            next_action(task).unwrap_or_default()
        ),
        None => bail!("{}. Nothing changed.", not_a_step(task)),
    }
}

fn refuse_closed_step(conn: &Connection, task: &Task) -> Result<()> {
    let t = task.short();
    if let Some(held) = &task.held_reason {
        bail!("{t} is held: {held}. Release it first with horch ledger requeue {t} \"<reason>\". Nothing changed.");
    }
    let open: Vec<String> = unfinished_blockers(conn, task)?
        .iter()
        .map(|b| format!("{} ({})", b.short(), b.status))
        .collect();
    if !open.is_empty() {
        bail!("{t} still waits for {}. Nothing changed.", open.join(", "));
    }
    Ok(())
}

fn checked_result(result: &Path) -> Result<String> {
    let bytes = std::fs::read(result)
        .with_context(|| format!("reading the result {}", result.display()))?;
    if bytes.iter().all(u8::is_ascii_whitespace) {
        bail!("the result {} is empty. Nothing changed.", result.display());
    }
    Ok(crate::digest::sha256_bytes(&bytes).hex())
}

fn ended_before(conn: &Connection, task: &Task, sha256: &str) -> Result<Ended> {
    let kept: Option<String> = optional(conn.query_row(
        "SELECT sha256 FROM run_files WHERE task_id = ?1 AND kind = ?2 ORDER BY rowid DESC LIMIT 1",
        [task.task_id.as_str(), RunFileKind::Decisions.as_str()],
        |r| r.get(0),
    ))?;
    if kept.as_deref() == Some(sha256) {
        return Ok(Ended::Before { task: task.clone() });
    }
    bail!(
        "{} is already done with another result ({}). Nothing changed.",
        task.short(),
        task.summary.as_deref().unwrap_or("no summary")
    )
}

fn keep_result(conn: &Connection, task: &Task, result: &Path) -> Result<Evidence> {
    let relative = Path::new(&task.task_id).join(RESULT_FILE);
    let copy = evidence::archive_file(&evidence::root_of(conn)?, &relative, result)
        .with_context(|| format!("keeping the result {}", result.display()))?;
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &task.run_id,
            task_id: Some(&task.task_id),
            worker_id: None,
            kind: RunFileKind::Decisions,
            original_path: result,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(copy)
}

fn summary_of(result: &Path) -> Result<String> {
    let text = String::from_utf8_lossy(&std::fs::read(result)?).into_owned();
    let line = text
        .lines()
        .map(|l| l.trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    Ok(line.chars().take(SUMMARY_CHARS).collect())
}

#[cfg(test)]
mod tests;
