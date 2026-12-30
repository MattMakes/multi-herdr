use anyhow::{bail, Context, Result};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};
use rusqlite::{params, Connection, Row};

use super::loops;
use super::map;
use super::model::{Actor, EventKind, FileMode, RunStatus, TaskStatus};
use super::outbox;
use super::runs::{self, Run};
use super::sql_words::word;
use super::store::{begin_write, optional, Store};
use super::tasks::{self, GateAnswer, Task};
use super::util::{self, About};
use super::wakes;
use crate::workspace::paneshell::shell_word;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnsweredBy {
    Operator,
    Default,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GivenAnswer {
    pub answer: GateAnswer,
    pub by: AnsweredBy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub task: Task,
    pub default: GateAnswer,
    pub timeout_s: i64,
    pub ready_at: Option<String>,
    pub deadline_at: Option<String>,
    pub given: Option<GivenAnswer>,
    blockers: Vec<Task>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    TimeRestarted,
    AlreadyAsked,
    DefaultStartsNow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Released,
    Skipped { holder: Option<String> },
    Repeated,
    WorkExists { files: Vec<String> },
    RunClosed,
    WaitsFor { blocker: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Answered {
    pub task: Task,
    pub earlier: Option<GivenAnswer>,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub question: String,
    pub answer: String,
    pub by: AnsweredBy,
}

const ANSWERED: &str = "The operator answered the gate: ";
const NOT_ANSWERED: &str = "The gate opened with no answer of the operator: ";
const REFUSED: &str = "The gate was refused: ";

pub fn open_ready(store: &Store, run: &Run, now: &str) -> Result<Vec<Gate>> {
    if !held(store.conn(), run)?
        .iter()
        .any(Gate::must_open_or_close)
    {
        return Ok(Vec::new());
    }
    let tx = begin_write(store.conn())?;
    let mut opened = Vec::new();
    for gate in held(&tx, run)?.into_iter().filter(|g| !g.is_open()) {
        close(&tx, &gate)?;
        if let Some(ready_at) = gate.ready_from(now) {
            open(&tx, &gate, &ready_at)?;
            opened.push(reread(&tx, &gate.task.task_id)?);
        }
    }
    tx.commit()?;
    Ok(opened)
}

pub fn settle_due(store: &Store, run: &Run, now: &str) -> Result<Vec<Gate>> {
    if next_deadline(store.conn(), run)?.is_none_or(|deadline| deadline.as_str() > now) {
        return Ok(Vec::new());
    }
    let tx = begin_write(store.conn())?;
    let mut settled = Vec::new();
    for gate in held(&tx, run)?.into_iter().filter(Gate::is_open) {
        if !record_default(&tx, &gate, now)? {
            continue;
        }
        gate.task
            .apply_gate_default(&tx, gate.default, gate.timeout_s)?;
        outbox::write(&tx, &run.run_id, &wakes::gate_default_applied(&gate))?;
        settled.push(reread(&tx, &gate.task.task_id)?);
    }
    tx.commit()?;
    Ok(settled)
}

pub fn next_deadline(conn: &Connection, run: &Run) -> Result<Option<String>> {
    Ok(held(conn, run)?
        .into_iter()
        .filter(Gate::is_open)
        .filter_map(|g| g.deadline_at)
        .min())
}

pub fn pending(conn: &Connection, run: &Run) -> Result<Vec<Gate>> {
    let mut gates = held(conn, run)?;
    gates.retain(|g| g.waits_for().is_none());
    Ok(gates)
}

pub fn ask(store: &Store, run: &Run, task_id: &str, now: &str) -> Result<(Gate, Asked)> {
    let tx = begin_write(store.conn())?;
    let mut gate = with_default(&tx, task_id)?;
    let t = gate.task.short();
    if !gate.task.is_gate_hold() || !is_active(&tx, run)? {
        bail!("the gate of {t} is closed: {t} is {}", gate.task.status);
    }
    if let Some(blocker) = gate.waits_for() {
        bail!(
            "the gate of {t} is not open: it waits for {} ({})",
            blocker.short(),
            blocker.status
        );
    }
    if !gate.is_open() {
        let ready_at = gate.ready_from(now).unwrap_or_else(|| now.to_string());
        close(&tx, &gate)?;
        open(&tx, &gate, &ready_at)?;
        gate = reread(&tx, task_id)?;
    }
    let asked = if gate.deadline_at.as_deref().is_some_and(|d| d <= now) {
        Asked::DefaultStartsNow
    } else if restart_time(&tx, &gate, now)? {
        Asked::TimeRestarted
    } else {
        Asked::AlreadyAsked
    };
    let gate = reread(&tx, task_id)?;
    tx.commit()?;
    Ok((gate, asked))
}

pub fn answer(
    store: &Store,
    run: &Run,
    task_id: &str,
    answer: GateAnswer,
    now: &str,
) -> Result<Answered> {
    let tx = begin_write(store.conn())?;
    let gate = with_default(&tx, task_id)?;
    let outcome = match answer {
        GateAnswer::Yes => answer_yes(&tx, run, &gate, now)?,
        GateAnswer::No => answer_no(&tx, &gate, now)?,
    };
    let task = tasks::get(&tx, task_id)?;
    tx.commit()?;
    Ok(Answered {
        task,
        earlier: gate.given,
        outcome,
    })
}

fn answer_yes(conn: &Connection, run: &Run, gate: &Gate, now: &str) -> Result<Outcome> {
    let is_cancelled = gate.task.status()? == TaskStatus::Cancelled;
    if is_cancelled && !is_active(conn, run)? {
        return Ok(Outcome::RunClosed);
    }
    if let Some(waits) = gate.not_open_yet() {
        return Ok(waits);
    }
    if !is_cancelled && !gate.task.is_gate_hold() {
        return Ok(Outcome::Repeated);
    }
    record_operator_answer(conn, &gate.task.task_id, GateAnswer::Yes, now)?;
    tasks::requeue_by_operator(conn, &gate.task, "yes")?;
    Ok(Outcome::Released)
}

fn answer_no(conn: &Connection, gate: &Gate, now: &str) -> Result<Outcome> {
    if let Some(waits) = gate.not_open_yet() {
        return Ok(waits);
    }
    match gate.task.status()? {
        TaskStatus::Cancelled => Ok(Outcome::Repeated),
        TaskStatus::Landing | TaskStatus::Done => Ok(Outcome::WorkExists {
            files: tasks::files(conn, &gate.task.task_id, FileMode::Own)?,
        }),
        TaskStatus::Queued | TaskStatus::Running => {
            record_operator_answer(conn, &gate.task.task_id, GateAnswer::No, now)?;
            tasks::cancel(conn, &gate.task, "operator: no")?;
            Ok(Outcome::Skipped {
                holder: gate.task.current_worker_id.clone(),
            })
        }
    }
}

impl Gate {
    pub fn waits_for(&self) -> Option<&Task> {
        self.blockers
            .iter()
            .find(|b| b.status != TaskStatus::Done.as_str())
    }

    fn not_open_yet(&self) -> Option<Outcome> {
        let blocker = self.waits_for().filter(|_| self.task.is_gate_hold())?;
        Some(Outcome::WaitsFor {
            blocker: blocker.short(),
        })
    }

    fn last_blocker_end(&self) -> Option<&str> {
        self.blockers
            .iter()
            .filter_map(|b| b.finished_at.as_deref())
            .max()
    }

    fn is_open(&self) -> bool {
        self.waits_for().is_none()
            && self
                .ready_at
                .as_deref()
                .is_some_and(|ready| self.last_blocker_end().is_none_or(|end| end <= ready))
    }

    fn must_open_or_close(&self) -> bool {
        !self.is_open() && (self.waits_for().is_none() || self.ready_at.is_some())
    }

    fn ready_from(&self, now: &str) -> Option<String> {
        self.waits_for().is_none().then(|| {
            self.last_blocker_end()
                .map_or(now, |end| end.max(now))
                .to_string()
        })
    }
}

pub(super) fn is_active(conn: &Connection, run: &Run) -> Result<bool> {
    Ok(runs::get(conn, &run.run_id)?.status == RunStatus::Active.as_str())
}

fn open(conn: &Connection, gate: &Gate, ready_at: &str) -> Result<()> {
    conn.execute(
        "UPDATE task_gates SET ready_at = ?2, deadline_at = ?3
         WHERE task_id = ?1 AND ready_at IS NULL",
        params![
            gate.task.task_id,
            ready_at,
            seconds_after(ready_at, gate.timeout_s)?
        ],
    )?;
    Ok(())
}

fn close(conn: &Connection, gate: &Gate) -> Result<()> {
    conn.execute(
        "UPDATE task_gates SET ready_at = NULL, asked_at = NULL, deadline_at = NULL
         WHERE task_id = ?1 AND ready_at IS NOT NULL",
        [&gate.task.task_id],
    )?;
    Ok(())
}

fn restart_time(conn: &Connection, gate: &Gate, now: &str) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE task_gates SET asked_at = ?2, deadline_at = ?3
         WHERE task_id = ?1 AND asked_at IS NULL AND answer IS NULL AND deadline_at > ?2",
        params![gate.task.task_id, now, seconds_after(now, gate.timeout_s)?],
    )?;
    Ok(changed == 1)
}

fn record_default(conn: &Connection, gate: &Gate, now: &str) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE task_gates SET answer = default_ans, answered_by = 'default', answered_at = ?2
         WHERE task_id = ?1 AND answer IS NULL AND deadline_at <= ?2",
        params![gate.task.task_id, now],
    )?;
    Ok(changed == 1)
}

pub(super) fn record_operator_answer(
    conn: &Connection,
    task_id: &str,
    answer: GateAnswer,
    now: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE task_gates SET answer = ?2, answered_by = 'operator', answered_at = ?3
         WHERE task_id = ?1 AND (answer IS NULL OR answer <> ?2)",
        params![task_id, answer.as_str(), now],
    )?;
    Ok(())
}

pub fn releases(conn: &Connection, task_id: &str) -> Result<Vec<Release>> {
    let mut notes = match loops::fix_before_review(conn, task_id)? {
        Some(fix) => gate_notes(conn, &fix)?,
        None => Vec::new(),
    };
    notes.extend(gate_notes(conn, task_id)?);
    Ok(notes
        .iter()
        .filter_map(|note| {
            let read = |start, by| {
                let (question, answer) = note.strip_prefix(start)?.split_once('\n')?;
                Some(Release {
                    question: question.to_string(),
                    answer: answer.to_string(),
                    by,
                })
            };
            read(ANSWERED, AnsweredBy::Operator).or_else(|| read(NOT_ANSWERED, AnsweredBy::Default))
        })
        .collect())
}

pub(super) fn question_to_release(conn: &Connection, task: &Task) -> Result<Option<String>> {
    if task.status()? != TaskStatus::Cancelled {
        return Ok(task.gate_question().map(str::to_string));
    }
    let notes = gate_notes(conn, &task.task_id)?;
    let refused = notes.last().and_then(|note| note.strip_prefix(REFUSED));
    Ok(refused.and_then(|text| Some(text.split_once('\n')?.0.to_string())))
}

pub(super) fn record_release(conn: &Connection, task: &Task, release: &Release) -> Result<()> {
    let (start, actor) = match release.by {
        AnsweredBy::Operator => (ANSWERED, Actor::Orchestrator),
        AnsweredBy::Default => (NOT_ANSWERED, Actor::Watchdog),
    };
    let text = format!("{start}{}\n{}", release.question, release.answer);
    note(conn, task, actor, &text)
}

pub(super) fn record_refusal(
    conn: &Connection,
    task: &Task,
    reason: &str,
    by: Actor,
) -> Result<()> {
    let Some(question) = task.gate_question() else {
        return Ok(());
    };
    note(conn, task, by, &format!("{REFUSED}{question}\n{reason}"))
}

fn note(conn: &Connection, task: &Task, actor: Actor, text: &str) -> Result<()> {
    let about = About {
        run: Some(&task.run_id),
        task: Some(&task.task_id),
        worker: None,
    };
    util::event(conn, &about, actor, EventKind::Note, text)
}

fn gate_notes(conn: &Connection, task_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT text FROM events
         WHERE task_id = ?1 AND kind = {note} AND mail_id IS NULL
           AND actor IN ({orchestrator}, {watchdog})
         ORDER BY event_id",
        note = word(EventKind::Note),
        orchestrator = word(Actor::Orchestrator),
        watchdog = word(Actor::Watchdog)
    ))?;
    let texts = stmt
        .query_map([task_id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(texts
        .into_iter()
        .filter(|text| {
            [ANSWERED, NOT_ANSWERED, REFUSED]
                .iter()
                .any(|start| text.starts_with(start))
        })
        .collect())
}

fn seconds_after(at: &str, seconds: i64) -> Result<String> {
    let at = crate::clock::parse(at).with_context(|| format!("'{at}' is not a time"))?;
    Ok(crate::clock::stamp(
        at + crate::clock::civil::TimeDelta::seconds(seconds),
    ))
}

fn with_default(conn: &Connection, task_id: &str) -> Result<Gate> {
    if let Some(gate) = of_task(conn, task_id)? {
        return Ok(gate);
    }
    let task = tasks::get(conn, task_id)?;
    let t = task.short();
    if task.is_gate_hold() {
        bail!(
            "the gate of {t} has no default answer. {}",
            wakes::gate_release(&task)
        );
    }
    bail!("{t} has no gate with a default answer")
}

pub(super) fn held(conn: &Connection, run: &Run) -> Result<Vec<Gate>> {
    if !is_active(conn, run)? {
        return Ok(Vec::new());
    }
    let mut gates = Vec::new();
    for task in tasks::of_run(conn, &run.run_id)? {
        if task.is_gate_hold() {
            gates.extend(of_task(conn, &task.task_id)?);
        }
    }
    Ok(gates)
}

pub(super) fn fan_out_map(task: &Task) -> Option<String> {
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    map::ticket_facts(ticket).fan_out
}

pub(super) fn expansion_command(task: &Task, map: &str) -> String {
    match task.is_gate_hold() {
        true => answered_expansion_command(task, map),
        false => format!(
            "horch ledger add-map {} --into {}",
            shell_word(map),
            task.short()
        ),
    }
}

pub(super) fn answered_expansion_command(task: &Task, map: &str) -> String {
    let (t, map) = (task.short(), shell_word(map));
    format!("horch ledger add-map {map} --into {t} --answer '<the words of the operator>'")
}

fn reread(conn: &Connection, task_id: &str) -> Result<Gate> {
    of_task(conn, task_id)?.with_context(|| format!("no gate row of task {task_id}"))
}

fn of_task(conn: &Connection, task_id: &str) -> Result<Option<Gate>> {
    let task = tasks::get(conn, task_id)?;
    if fan_out_map(&task).is_some() {
        return Ok(None);
    }
    let blockers = tasks::blockers(conn, task_id)?;
    let read = |r: &Row<'_>| {
        Ok(Gate {
            default: r.get("default_ans")?,
            timeout_s: r.get("timeout_s")?,
            ready_at: r.get("ready_at")?,
            deadline_at: r.get("deadline_at")?,
            given: given(r)?,
            task,
            blockers,
        })
    };
    optional(conn.query_row(
        "SELECT * FROM task_gates WHERE task_id = ?1",
        [task_id],
        read,
    ))
}

fn given(r: &Row<'_>) -> rusqlite::Result<Option<GivenAnswer>> {
    let answer: Option<GateAnswer> = r.get("answer")?;
    let by: Option<AnsweredBy> = r.get("answered_by")?;
    Ok(answer
        .zip(by)
        .map(|(answer, by)| GivenAnswer { answer, by }))
}

impl FromSql for AnsweredBy {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "operator" => Ok(AnsweredBy::Operator),
            "default" => Ok(AnsweredBy::Default),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::taskledger::model::{Actor, WorkerStatus};
    use crate::taskledger::runs::NewRun;
    use crate::taskledger::tasks::{GateSpec, NewTask};
    use crate::taskledger::workers::{self, NewWorker};

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        run: Run,
        gated: String,
    }

    fn at(seconds: i64) -> String {
        seconds_after("2031-01-01T10:00:00Z", seconds).unwrap()
    }

    impl World {
        fn new(default: GateAnswer) -> World {
            let gate = GateSpec {
                question: "Create a video?".into(),
                default: Some(default),
                timeout_s: Some(30),
            };
            World::with(gate, None)
        }

        fn with(gate: GateSpec, ticket: Option<&str>) -> World {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let new_run = NewRun {
                slug: "r1".into(),
                ..Default::default()
            };
            let mut demo = NewTask::work("demo", "tickets/demo.md", "dev");
            demo.gate = Some(gate);
            demo.blocked_by = vec!["T-1".into()];
            demo.own = vec!["docs/demo/README.md".into()];
            demo.ticket_snapshot = ticket.map(String::from);
            let build = NewTask::work("build", "tickets/build.md", "dev");
            let (run, gated) = store
                .immediate(|tx| {
                    let run = runs::create(tx, Path::new("/repo"), &new_run)?;
                    tasks::add(tx, &run, &build, Actor::Orchestrator)?;
                    let gated = tasks::add(tx, &run, &demo, Actor::Orchestrator)?;
                    Ok((run, gated.task_id))
                })
                .unwrap();
            World {
                dir,
                store,
                run,
                gated,
            }
        }

        fn opened(default: GateAnswer) -> World {
            let w = World::new(default);
            w.finish_blocker(0);
            assert_eq!(w.open_ready(0), 1);
            w
        }

        fn set(&self, task: &str, values: &str) {
            let task = tasks::resolve(self.store.conn(), &self.run.run_id, task).unwrap();
            let sql = format!("UPDATE tasks SET {values} WHERE task_id = ?1");
            self.store.conn().execute(&sql, [&task.task_id]).unwrap();
        }

        fn finish_blocker(&self, seconds: i64) {
            let end = at(seconds);
            self.set("T-1", &format!("status = 'done', finished_at = '{end}'"));
        }

        fn reopen_blocker(&self) {
            self.set("T-1", "status = 'running', finished_at = NULL");
        }

        fn open_ready(&self, seconds: i64) -> usize {
            open_ready(&self.store, &self.run, &at(seconds))
                .unwrap()
                .len()
        }

        fn settle(&self, seconds: i64) -> usize {
            settle_due(&self.store, &self.run, &at(seconds))
                .unwrap()
                .len()
        }

        fn ask(&self, seconds: i64) -> Asked {
            ask(&self.store, &self.run, &self.gated, &at(seconds))
                .unwrap()
                .1
        }

        fn answer(&self, word: GateAnswer, seconds: i64) -> Answered {
            answer(&self.store, &self.run, &self.gated, word, &at(seconds)).unwrap()
        }

        fn gate(&self) -> Gate {
            reread(self.store.conn(), &self.gated).unwrap()
        }

        fn times(&self) -> (Option<String>, Option<String>) {
            let gate = self.gate();
            (gate.ready_at, gate.deadline_at)
        }

        fn deadline(&self) -> Option<String> {
            self.gate().deadline_at
        }

        fn given(&self) -> Option<(GateAnswer, AnsweredBy)> {
            self.gate().given.map(|g| (g.answer, g.by))
        }

        fn status(&self) -> String {
            self.gate().task.status
        }

        fn is_released(&self) -> bool {
            tasks::startable(self.store.conn(), &self.run.run_id)
                .unwrap()
                .iter()
                .any(|t| t.task_id == self.gated)
        }

        fn events(&self) -> Vec<(String, String)> {
            let sql = "SELECT actor, text FROM events WHERE task_id = ?1 ORDER BY event_id";
            let mut stmt = self.store.conn().prepare(sql).unwrap();
            stmt.query_map([&self.gated], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        }

        fn claimed_by_a_worker(&mut self) -> String {
            let new = NewWorker {
                run_id: self.run.run_id.clone(),
                persona: "dev".into(),
                ..Default::default()
            };
            self.store
                .immediate(|tx| {
                    let worker = workers::insert(tx, &new)?;
                    tasks::claim(tx, &worker)?;
                    Ok(worker)
                })
                .unwrap()
        }
    }

    const YES: GateAnswer = GateAnswer::Yes;
    const NO: GateAnswer = GateAnswer::No;

    #[cfg(unix)]
    #[test]
    fn the_expansion_commands_quote_the_map() {
        let mut task = World::new(YES).gate().task;
        let map = "a $(b) `c`/d'e\nf";
        let quoted = "horch ledger add-map 'a $(b) `c`/d'\\''e\nf' --into T-2";
        assert_eq!(
            expansion_command(&task, map),
            format!("{quoted} --answer '<the words of the operator>'")
        );
        task.held_reason = None;
        assert_eq!(expansion_command(&task, map), quoted);
    }

    #[test]
    fn the_last_blocker_done_opens_the_gate_and_starts_its_time() {
        let w = World::new(YES);
        assert_eq!(w.open_ready(0), 0);
        assert_eq!(w.times(), (None, None));
        w.finish_blocker(5);
        assert_eq!(w.open_ready(5), 1);
        assert_eq!(w.times(), (Some(at(5)), Some(at(35))));
    }

    #[test]
    fn a_gate_that_waits_for_its_blocker_needs_no_write_lock() {
        let w = World::new(YES);
        let mut other = Store::open(&w.dir.path().join("ledger.sqlite3")).unwrap();
        w.store
            .conn()
            .busy_timeout(std::time::Duration::ZERO)
            .unwrap();
        let opened = other
            .immediate(|_| Ok(open_ready(&w.store, &w.run, &at(0)).map(|gates| gates.len())))
            .unwrap();
        assert_eq!(opened.unwrap(), 0);
    }

    #[test]
    fn a_second_opener_does_not_move_the_deadline() {
        let w = World::opened(YES);
        assert_eq!(w.open_ready(20), 0);
        assert_eq!(w.times(), (Some(at(0)), Some(at(30))));
    }

    #[test]
    fn a_reopened_blocker_returns_the_gate_to_waiting() {
        let w = World::opened(YES);
        w.ask(5);
        w.reopen_blocker();
        assert_eq!(w.open_ready(10), 0);
        assert_eq!(w.times(), (None, None));
        w.finish_blocker(50);
        assert_eq!(w.open_ready(50), 1);
        assert_eq!(w.deadline(), Some(at(80)));
        assert_eq!(w.ask(60), Asked::TimeRestarted);
    }

    #[test]
    fn a_reopened_blocker_stops_the_default_before_the_gate_is_closed() {
        let w = World::opened(YES);
        w.reopen_blocker();
        assert_eq!(w.settle(40), 0);
        assert_eq!(w.given(), None);
        assert_eq!(next_deadline(w.store.conn(), &w.run).unwrap(), None);
    }

    #[test]
    fn a_blocker_that_reopened_and_ended_between_2_passes_restarts_the_time() {
        let w = World::opened(YES);
        w.finish_blocker(25);
        assert_eq!(w.settle(40), 0);
        assert_eq!(w.open_ready(40), 1);
        assert_eq!(w.times(), (Some(at(40)), Some(at(70))));
    }

    #[test]
    fn the_first_ask_restarts_the_time_1_time() {
        let w = World::opened(YES);
        assert_eq!(w.ask(29), Asked::TimeRestarted);
        assert_eq!(w.deadline(), Some(at(59)));
        assert_eq!(w.ask(40), Asked::AlreadyAsked);
        assert_eq!(w.deadline(), Some(at(59)));
    }

    #[test]
    fn an_ask_at_the_deadline_changes_nothing() {
        let w = World::opened(YES);
        assert_eq!(w.ask(30), Asked::DefaultStartsNow);
        assert_eq!(w.deadline(), Some(at(30)));
        assert_eq!(w.settle(30), 1);
    }

    #[test]
    fn an_ask_opens_a_gate_that_no_pass_opened() {
        let w = World::new(YES);
        w.finish_blocker(0);
        assert_eq!(w.ask(10), Asked::TimeRestarted);
        assert_eq!(w.times(), (Some(at(10)), Some(at(40))));
    }

    #[test]
    fn an_ask_of_a_waiting_or_an_answered_gate_is_refused() {
        let w = World::new(YES);
        let ask = || ask(&w.store, &w.run, &w.gated, &at(1)).unwrap_err();
        let waiting = ask().to_string();
        assert!(waiting.contains("waits for T-1"), "{waiting}");
        w.finish_blocker(0);
        w.answer(NO, 0);
        let closed = ask().to_string();
        assert!(closed.contains("T-2 is cancelled"), "{closed}");
    }

    #[test]
    fn yes_releases_an_open_gate() {
        let w = World::opened(NO);
        let answered = w.answer(YES, 3);
        assert_eq!(answered.outcome, Outcome::Released);
        assert_eq!(answered.earlier, None);
        assert_eq!(w.given(), Some((YES, AnsweredBy::Operator)));
        assert!(w.is_released());
        assert_eq!(w.settle(60), 0);
    }

    #[test]
    fn no_cancels_the_task_of_an_open_gate() {
        let w = World::opened(YES);
        let answered = w.answer(NO, 3);
        assert_eq!(answered.outcome, Outcome::Skipped { holder: None });
        assert_eq!(w.given(), Some((NO, AnsweredBy::Operator)));
        assert_eq!(answered.task.status, "cancelled");
        assert_eq!(
            answered.task.summary.as_deref(),
            Some("cancelled: operator: no")
        );
    }

    #[test]
    fn the_default_yes_releases_the_task_at_the_deadline_and_not_before() {
        let w = World::opened(YES);
        assert_eq!(w.settle(29), 0);
        assert!(!w.is_released());
        assert_eq!(w.settle(30), 1);
        assert_eq!(w.given(), Some((YES, AnsweredBy::Default)));
        assert!(w.is_released());
        assert_eq!(w.settle(31), 0);
        let (actor, text) = w.events().pop().unwrap();
        assert_eq!(actor, "watchdog");
        assert!(text.contains("no answer in 30 s"), "{text}");
    }

    #[test]
    fn the_default_no_cancels_the_task_at_the_deadline() {
        let w = World::opened(NO);
        assert_eq!(w.settle(30), 1);
        assert_eq!(w.given(), Some((NO, AnsweredBy::Default)));
        assert_eq!(w.status(), "cancelled");
        assert_eq!(w.events().pop().unwrap().0, "watchdog");
    }

    #[test]
    fn a_late_no_stops_the_running_task_that_the_default_started() {
        let mut w = World::opened(YES);
        w.settle(30);
        let holder = w.claimed_by_a_worker();
        assert_eq!(w.status(), "running");
        let answered = w.answer(NO, 40);
        assert_eq!(
            answered.outcome,
            Outcome::Skipped {
                holder: Some(holder.clone())
            }
        );
        let earlier = answered.earlier.unwrap();
        assert_eq!((earlier.answer, earlier.by), (YES, AnsweredBy::Default));
        assert_eq!(w.given(), Some((NO, AnsweredBy::Operator)));
        assert_eq!(w.status(), "cancelled");
        let worker = workers::get(w.store.conn(), &holder).unwrap();
        assert_eq!(worker.status().unwrap(), WorkerStatus::Stopped);
    }

    #[test]
    fn a_late_no_cancels_a_released_task_that_still_waits_for_a_worker() {
        let w = World::opened(YES);
        w.settle(30);
        let answered = w.answer(NO, 40);
        assert_eq!(answered.outcome, Outcome::Skipped { holder: None });
        assert_eq!(w.status(), "cancelled");
    }

    #[test]
    fn a_no_after_the_work_exists_names_its_files_and_changes_nothing() {
        for status in ["landing", "done"] {
            let w = World::opened(YES);
            w.settle(30);
            w.set("T-2", &format!("status = '{status}'"));
            let files = vec!["docs/demo/README.md".to_string()];
            assert_eq!(w.answer(NO, 40).outcome, Outcome::WorkExists { files });
            assert_eq!(w.status(), status);
            assert_eq!(w.given(), Some((YES, AnsweredBy::Default)));
        }
    }

    #[test]
    fn a_late_yes_queues_a_skipped_task_again() {
        let w = World::opened(NO);
        w.settle(30);
        let answered = w.answer(YES, 90);
        assert_eq!(answered.outcome, Outcome::Released);
        assert_eq!(answered.earlier.unwrap().answer, NO);
        assert_eq!(w.given(), Some((YES, AnsweredBy::Operator)));
        assert!(w.is_released());
    }

    #[test]
    fn a_yes_after_the_run_closed_changes_nothing() {
        let w = World::opened(YES);
        w.answer(NO, 3);
        runs::close(w.store.conn(), &w.run.run_id, RunStatus::Done).unwrap();
        assert_eq!(w.answer(YES, 90).outcome, Outcome::RunClosed);
        assert_eq!(w.status(), "cancelled");
        assert_eq!(w.given(), Some((NO, AnsweredBy::Operator)));
    }

    #[test]
    fn an_answer_to_a_waiting_gate_names_the_blocker_and_changes_nothing() {
        let w = World::new(YES);
        for word in [YES, NO] {
            let blocker = "T-1".to_string();
            assert_eq!(w.answer(word, 0).outcome, Outcome::WaitsFor { blocker });
        }
        assert_eq!(w.given(), None);
        assert!(w.gate().task.is_gate_hold());
    }

    #[test]
    fn the_last_of_2_different_answers_counts() {
        let w = World::opened(YES);
        w.answer(NO, 3);
        let second = w.answer(YES, 5);
        let earlier = second.earlier.unwrap();
        assert_eq!((earlier.answer, earlier.by), (NO, AnsweredBy::Operator));
        assert!(w.is_released());
    }

    #[test]
    fn the_same_answer_again_changes_nothing() {
        for word in [YES, NO] {
            let w = World::opened(YES);
            w.answer(word, 3);
            let before = (w.status(), w.given(), w.events());
            assert_eq!(w.answer(word, 5).outcome, Outcome::Repeated);
            assert_eq!((w.status(), w.given(), w.events()), before);
        }
    }

    #[test]
    fn an_answer_after_the_deadline_and_before_the_settle_counts() {
        let w = World::opened(YES);
        w.answer(NO, 45);
        assert_eq!(w.settle(46), 0);
        assert_eq!(w.given(), Some((NO, AnsweredBy::Operator)));
        assert_eq!(w.status(), "cancelled");
    }

    #[test]
    fn a_requeue_by_the_operator_records_yes() {
        let mut w = World::opened(NO);
        let task = w.gate().task;
        w.store
            .immediate(|tx| tasks::requeue_by_operator(tx, &task, "go"))
            .unwrap();
        assert_eq!(w.given(), Some((YES, AnsweredBy::Operator)));
        assert!(w.is_released());
    }

    #[test]
    fn a_due_gate_settles_at_the_first_pass_after_a_long_sleep() {
        let w = World::opened(YES);
        assert_eq!(w.settle(8 * 3600), 1);
        assert_eq!(w.settle(9 * 3600), 0);
    }

    #[test]
    fn a_clock_that_goes_back_lengthens_the_wait_and_settles_1_time() {
        let w = World::new(YES);
        w.finish_blocker(100);
        assert_eq!(w.open_ready(60), 1);
        assert_eq!(w.times(), (Some(at(100)), Some(at(130))));
        assert_eq!(w.open_ready(61), 0);
        assert_eq!(w.settle(90), 0);
        assert_eq!(w.settle(130), 1);
        assert_eq!(w.settle(50), 0);
        assert_eq!(w.settle(130), 0);
    }

    #[test]
    fn a_closed_run_opens_and_settles_no_gate() {
        let w = World::opened(YES);
        runs::close(w.store.conn(), &w.run.run_id, RunStatus::Done).unwrap();
        assert_eq!(w.settle(60), 0);
        assert_eq!(w.open_ready(60), 0);
        assert_eq!(w.given(), None);
        assert!(pending(w.store.conn(), &w.run).unwrap().is_empty());
    }

    #[test]
    fn a_failed_blocker_never_opens_the_gate() {
        let w = World::new(YES);
        for status in ["running", "cancelled", "queued"] {
            w.set("T-1", &format!("status = '{status}'"));
            assert_eq!(w.open_ready(0) + w.settle(600), 0, "{status}");
        }
        assert_eq!(w.times(), (None, None));
    }

    #[test]
    fn a_gate_without_a_default_never_settles_and_names_its_release() {
        let w = World::with("Go?".into(), None);
        w.finish_blocker(0);
        assert_eq!(w.open_ready(0) + w.settle(86_400), 0);
        let refused = answer(&w.store, &w.run, &w.gated, YES, &at(1)).unwrap_err();
        let refused = refused.to_string();
        assert!(refused.contains("horch ledger requeue T-2"), "{refused}");
    }

    #[test]
    fn a_fan_out_with_a_default_never_releases_its_placeholder() {
        let gate = GateSpec {
            question: "Build?".into(),
            default: Some(YES),
            timeout_s: Some(5),
        };
        let ticket = "# 01: A\n\n<!-- horch-ticket: 1 -->\n**Persona:** primary `dev`\n**Fan-out:** `x/MAP.md`\n**Team:** `dev`\n";
        let w = World::with(gate, Some(ticket));
        w.finish_blocker(0);
        assert_eq!(w.open_ready(0) + w.settle(600), 0);
        let refused = answer(&w.store, &w.run, &w.gated, YES, &at(1)).unwrap_err();
        let refused = refused.to_string();
        assert!(
            refused.contains("horch ledger add-map x/MAP.md --into T-2"),
            "{refused}"
        );
    }
}
