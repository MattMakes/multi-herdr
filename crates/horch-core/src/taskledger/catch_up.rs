use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, Transaction};

use super::model::{OutboxEvent, TaskStatus};
use super::orchestrator::ROLE;
use super::outbox::{self, Row, Wake};
use super::runs::Run;
use super::sql_words::TASKS_ENDED;
use super::status;
use super::tasks::{self, Task};
use super::util;
use super::workers::{self, Worker};
use crate::messaging::mail::{Id, Mail};

pub const NOTES_IN_FULL: usize = 5;

const SUBJECT: &str = "missed:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missed {
    pub wake_id: String,
    pub old_mail: Option<(String, Vec<Id>)>,
}

impl Missed {
    pub fn settle_old_mail(&self, state_root: &Path) -> Result<()> {
        let Some((workspace, ids)) = &self.old_mail else {
            return Ok(());
        };
        let mail = Mail::for_role(state_root, workspace, ROLE);
        ids.iter().try_for_each(|id| mail.ack(id))
    }
}

pub fn collect(
    tx: &Transaction,
    run: &Run,
    moved_from: Option<&str>,
    state_root: &Path,
) -> Result<Option<Missed>> {
    let old = moved_from.map(|ws| Mail::for_role(state_root, ws, ROLE));
    let all = outbox::of_run(tx, &run.run_id)?;
    let mut mails = Vec::new();
    let mut unread = HashSet::new();
    for row in &all {
        let mail = old.as_ref().and_then(|m| unread_mail(m, row));
        if mail.is_some() || waits(row, moved_from.is_some()) {
            unread.insert(row.id.clone());
        }
        mails.extend(mail);
    }
    if unread.is_empty() {
        return Ok(None);
    }
    let missed = without_digests(run, &all, &unread);
    let holding = still_holding(tx, run, &missed)?;
    let since = missed
        .first()
        .map_or_else(util::now, |r| r.created_at.clone());
    let wake = Wake::new(
        OutboxEvent::Held,
        format!("{SUBJECT}{since}"),
        digest(run, &missed, &holding, &since),
    )
    .on_board(util::new_id());
    for id in &unread {
        outbox::mark_delivered(tx, id)?;
    }
    let wake_id = outbox::write(tx, &run.run_id, &wake)?;
    Ok(wake_id.map(|wake_id| Missed {
        wake_id,
        old_mail: moved_from.map(|ws| (ws.to_string(), mails)),
    }))
}

fn unread_mail(mail: &Mail, row: &Row) -> Option<Id> {
    mail.unread_of_key(&row.id).unwrap_or_else(|e| {
        eprintln!("horch ledger: the old mail of a notice is not read: {e:#}");
        None
    })
}

fn waits(row: &Row, moved: bool) -> bool {
    row.delivered_at.is_none()
        && (moved || row.event != OutboxEvent::OrchestratorRespawned.as_str())
}

fn subject<'a>(run: &Run, row: &'a Row) -> &'a str {
    row.key
        .strip_prefix(&format!("{}:{}:", run.run_id, row.event))
        .unwrap_or(&row.key)
}

pub fn digest_since<'a>(run: &Run, row: &'a Row) -> Option<&'a str> {
    let (since, _) = subject(run, row).strip_prefix(SUBJECT)?.rsplit_once(':')?;
    Some(since)
}

fn without_digests<'a>(run: &Run, all: &'a [Row], unread: &HashSet<String>) -> Vec<&'a Row> {
    let spans: Vec<(&str, &str)> = all
        .iter()
        .filter(|r| unread.contains(&r.id))
        .filter_map(|r| Some((digest_since(run, r)?, r.created_at.as_str())))
        .collect();
    all.iter()
        .filter(|r| digest_since(run, r).is_none())
        .filter(|r| {
            let at = r.created_at.as_str();
            unread.contains(&r.id) || spans.iter().any(|(from, to)| *from <= at && at <= *to)
        })
        .collect()
}

struct Now {
    tasks: Vec<Task>,
    workers: Vec<Worker>,
    startable: HashSet<String>,
    settled: bool,
}

impl Now {
    fn read(conn: &Connection, run: &Run) -> Result<Now> {
        Ok(Now {
            tasks: tasks::of_run(conn, &run.run_id)?,
            workers: workers::of_run(conn, &run.run_id)?
                .into_iter()
                .filter(|w| w.kind == super::model::WorkerKind::Worker.as_str())
                .collect(),
            startable: tasks::startable(conn, &run.run_id)?
                .iter()
                .map(Task::short)
                .collect(),
            settled: status::unsettled(conn, &run.run_id)?.is_empty(),
        })
    }

    fn task(&self, key: &str) -> Option<&Task> {
        self.tasks
            .iter()
            .find(|t| t.task_id == key || t.short() == key)
    }

    fn names_something_open(&self, text: &str) -> bool {
        let words: HashSet<&str> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .collect();
        let mut tasks = self
            .tasks
            .iter()
            .filter(|t| words.contains(t.short().as_str()))
            .peekable();
        let mut workers = self
            .workers
            .iter()
            .filter(|w| words.contains(w.label()))
            .peekable();
        (tasks.peek().is_none() || tasks.any(is_open))
            && (workers.peek().is_none() || workers.any(is_live))
    }

    fn is_stuck(&self) -> bool {
        !self.settled && self.startable.is_empty() && !self.workers.iter().any(is_live)
    }
}

fn is_open(task: &Task) -> bool {
    task.status().is_ok_and(|s| !TASKS_ENDED.contains(&s))
}

fn is_live(worker: &Worker) -> bool {
    worker.status().is_ok_and(|s| s.is_live())
}

fn still_holding<'a>(conn: &Connection, run: &Run, missed: &[&'a Row]) -> Result<Vec<&'a Row>> {
    let now = Now::read(conn, run)?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in missed.iter().rev() {
        if seen.insert(topic(run, row)) && holds(conn, &now, run, row)? {
            out.push(*row);
        }
    }
    out.reverse();
    Ok(out)
}

fn topic<'a>(run: &Run, row: &'a Row) -> &'a str {
    let head = subject(run, row).split(':').next().unwrap_or_default();
    match head {
        "can-start" | "heartbeat" | "stuck" | "run" => head,
        _ => &row.text,
    }
}

fn holds(conn: &Connection, now: &Now, run: &Run, row: &Row) -> Result<bool> {
    let subject = subject(run, row);
    let (head, rest) = subject.split_once(':').unwrap_or((subject, ""));
    Ok(match OutboxEvent::parse(&row.event)? {
        OutboxEvent::Reaped | OutboxEvent::NoTask | OutboxEvent::OrchestratorRespawned => false,
        OutboxEvent::Settled => now.settled,
        OutboxEvent::UnclaimedSpawn => now
            .workers
            .iter()
            .any(|w| head == "asked" && w.worker_id == rest && is_live(w)),
        OutboxEvent::Cancelled => match now.task(head) {
            Some(t) if t.status == TaskStatus::Cancelled.as_str() => {
                !tasks::dependents(conn, &t.task_id)?.is_empty()
            }
            _ => false,
        },
        OutboxEvent::Startable if head == "can-start" => {
            now.startable.iter().any(|t| names(&row.text, t))
        }
        OutboxEvent::Held => held(now, head, rest, &row.text),
        OutboxEvent::Startable | OutboxEvent::ReviewsIn | OutboxEvent::Question => {
            now.names_something_open(&row.text)
        }
    })
}

fn names(text: &str, task: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .any(|w| w == task)
}

fn held(now: &Now, head: &str, rest: &str, text: &str) -> bool {
    let id = rest.split(':').next().unwrap_or_default();
    match (head, now.task(head)) {
        ("heartbeat", _) => false,
        ("stuck", _) => now.is_stuck(),
        ("gate", _) => now.task(id).is_some_and(Task::is_gate_hold),
        (_, Some(t)) => t.held_reason.is_some() && is_open(t),
        _ => now.names_something_open(text),
    }
}

fn body(row: &Row) -> &str {
    row.text.strip_prefix("[horch] ").unwrap_or(&row.text)
}

fn starts(row: &Row, keyword: &str) -> bool {
    body(row).starts_with(keyword)
}

fn is_ask(row: &Row) -> bool {
    starts(row, "QUESTION") || starts(row, "BLOCKED")
}

fn digest(run: &Run, missed: &[&Row], holding: &[&Row], since: &str) -> String {
    let count = |keyword: &str| missed.iter().filter(|r| starts(r, keyword)).count();
    let (questions, blocks) = (count("QUESTION"), count("BLOCKED"));
    let (asks, notes): (Vec<&Row>, Vec<&Row>) = holding.iter().partition(|r| is_ask(r));
    let hidden = notes.len().saturating_sub(NOTES_IN_FULL);
    let keyword = if asks.is_empty() { "NOTE" } else { "QUESTION" };
    let mut out = format!(
        "[horch] {keyword}: No orchestrator read {total} notices of run {slug} from {since} on: \
         {questions} QUESTION, {blocks} BLOCKED, {others} NOTE. {holds} still hold.",
        total = missed.len(),
        slug = run.slug,
        others = missed.len() - questions - blocks,
        holds = holding.len(),
    );
    for row in asks.iter().chain(&notes[hidden..]) {
        out.push_str(&format!("\n- {}", body(row)));
    }
    if hidden > 0 {
        out.push_str(&format!("\n{hidden} older NOTE lines also hold."));
    }
    out.push_str(&format!(
        "\nRead all of them: horch ledger run notices {} --since {since}",
        run.slug
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messaging::mail::keyed;
    use crate::taskledger::model::{Actor, WorkerStatus};
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::Store;

    struct World {
        dir: tempfile::TempDir,
        store: Store,
        run: Run,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
            let run = create(&mut store, dir.path(), "r1");
            World { dir, store, run }
        }

        fn task(&mut self, name: &str, status: &str) -> Task {
            let new = NewTask::work(name, &format!("{name}.md"), "dev");
            let run = self.run.clone();
            let task = self
                .store
                .immediate(|tx| tasks::add(tx, &run, &new, Actor::Orchestrator))
                .unwrap();
            self.set(&task, "status", status);
            task
        }

        fn set(&self, task: &Task, column: &str, value: &str) {
            self.store
                .conn()
                .execute(
                    &format!("UPDATE tasks SET {column} = ?2 WHERE task_id = ?1"),
                    [&task.task_id, value],
                )
                .unwrap();
        }

        fn worker(&self, role: &str, status: WorkerStatus) {
            let new = workers::NewWorker {
                run_id: self.run.run_id.clone(),
                persona: "dev".into(),
                role: Some(role.into()),
                ..Default::default()
            };
            let id = workers::insert(self.store.conn(), &new).unwrap();
            self.store
                .conn()
                .execute(
                    "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                    [&id, status.as_str()],
                )
                .unwrap();
        }

        fn wake(&mut self, event: OutboxEvent, subject: &str, text: &str) -> String {
            let (run_id, wake) = (self.run.run_id.clone(), Wake::new(event, subject, text));
            self.store
                .immediate(|tx| outbox::write(tx, &run_id, &wake))
                .unwrap()
                .unwrap()
        }

        fn mailbox(&self) -> Mail {
            Mail::for_role(self.dir.path(), "w1", ROLE)
        }

        fn sent_unread(&mut self, event: OutboxEvent, subject: &str, text: &str) -> String {
            let id = self.wake(event, subject, text);
            keyed(&id, || self.mailbox().enqueue("horch", text)).unwrap();
            outbox::mark_delivered(self.store.conn(), &id).unwrap();
            id
        }

        fn collect(&mut self, moved_from: Option<&str>) -> Option<Missed> {
            let (run, root) = (self.run.clone(), self.dir.path().to_path_buf());
            self.store
                .immediate(|tx| collect(tx, &run, moved_from, &root))
                .unwrap()
        }

        fn digest(&mut self, moved_from: Option<&str>) -> String {
            let missed = self.collect(moved_from).expect("something was missed");
            missed.settle_old_mail(self.dir.path()).unwrap();
            let left = outbox::undelivered(self.store.conn(), outbox::Scope::Run(&self.run.run_id))
                .unwrap();
            assert_eq!(left.len(), 1, "only the digest waits: {left:?}");
            assert_eq!(left[0].id, missed.wake_id);
            left[0].text.clone()
        }
    }

    fn create(store: &mut Store, root: &Path, slug: &str) -> Run {
        store
            .immediate(|tx| {
                runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: slug.into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap()
    }

    #[test]
    fn rb_06_249_notices_become_1_short_digest_with_the_question_in_full() {
        let mut w = World::new();
        let held = w.task("a", "queued");
        w.set(&held, "held_reason", "3 attempts failed");
        for n in 0..248 {
            w.sent_unread(
                OutboxEvent::Held,
                &format!("note-{n}"),
                &format!("[horch] NOTE: T-1 note {n}."),
            );
        }
        let question = format!("QUESTION: T-1 is held: {}.", "why ".repeat(300));
        w.sent_unread(
            OutboxEvent::Held,
            &held.task_id,
            &format!("[horch] {question}"),
        );
        let text = w.digest(Some("w1"));
        assert!(text.contains("No orchestrator read 249 notices"), "{text}");
        assert!(text.contains("1 QUESTION, 0 BLOCKED, 248 NOTE"), "{text}");
        assert!(text.contains(&question), "{text}");
        assert!(
            text.contains("note 247.") && !text.contains("note 242."),
            "{text}"
        );
        assert!(text.contains("243 older NOTE lines also hold."), "{text}");
        assert!(
            text.contains("horch ledger run notices r1 --since "),
            "{text}"
        );
        assert_eq!(text.lines().count(), 1 + 1 + NOTES_IN_FULL + 2, "{text}");
        assert!(w.mailbox().pending().unwrap().is_empty());
        assert_eq!(
            w.collect(Some("w1")).map(|m| m.old_mail),
            Some(Some(("w1".into(), vec![])))
        );
    }

    #[test]
    fn rb_06_what_no_longer_holds_is_counted_and_not_shown() {
        use OutboxEvent as E;
        let mut w = World::new();
        w.task("done", "done");
        w.task("open", "running");
        let gate = w.task("gate", "queued");
        w.set(&gate, "held_reason", "gate: Ship?");
        let opened = w.task("opened", "done");
        w.worker("dev-1", WorkerStatus::Done);
        w.worker("dev-2", WorkerStatus::Working);
        let gone = [
            (E::Held, "u1".to_string(), "dev-9 on T-1 shows no progress"),
            (E::Held, "u2".into(), "dev-1 on T-2 shows no progress"),
            (E::ReviewsIn, "T-1".into(), "The reviews of T-1 are in"),
            (E::Reaped, "x".into(), "dev-1 was reaped, T-2 is queued"),
            (E::Startable, "can-start:t".into(), "Tasks can start: T-2"),
            (E::Settled, "run".into(), "All tasks are done"),
            (E::Held, "heartbeat:t".into(), "heartbeat: stalled T-2"),
            (E::Held, "stuck".into(), "the run is stuck: T-2"),
            (E::Cancelled, "T-1".into(), "T-1 was cancelled. T-2 waits"),
            (
                E::Held,
                format!("gate:{}", opened.task_id),
                "T-4 waits at a gate",
            ),
            (
                E::UnclaimedSpawn,
                "asked:none".into(),
                "a spawn claimed nothing",
            ),
        ];
        for (event, subject, text) in &gone {
            w.wake(*event, subject, &format!("[horch] NOTE: {text}."));
        }
        let holds = [
            (E::Held, "u3".to_string(), "QUESTION: dev-2 on T-2 waits"),
            (
                E::ReviewsIn,
                "T-2".into(),
                "NOTE: The reviews of T-2 are in",
            ),
            (
                E::Held,
                format!("gate:{}", gate.task_id),
                "QUESTION: T-3 waits at a gate",
            ),
        ];
        for (event, subject, text) in &holds {
            w.wake(*event, subject, &format!("[horch] {text}."));
        }
        let digest = w.digest(None);
        assert!(digest.contains("read 14 notices"), "{digest}");
        assert!(digest.contains("3 still hold."), "{digest}");
        for (_, _, text) in &gone {
            assert!(!digest.contains(text), "{text} is stale: {digest}");
        }
        for (_, _, text) in &holds {
            assert!(digest.contains(text), "{text} holds: {digest}");
        }
    }

    #[test]
    fn rb_06_only_the_newest_list_of_startable_tasks_is_shown() {
        let mut w = World::new();
        w.task("a", "queued");
        w.task("b", "queued");
        for (at, list) in [("1", "T-1"), ("2", "T-1, T-2")] {
            w.wake(
                OutboxEvent::Startable,
                &format!("can-start:{at}"),
                &format!("[horch] NOTE: Tasks can start: {list}."),
            );
        }
        let digest = w.digest(None);
        assert!(
            digest.contains("- NOTE: Tasks can start: T-1, T-2."),
            "{digest}"
        );
        assert!(digest.contains("1 still hold."), "{digest}");
        assert!(!digest.contains("start: T-1."), "{digest}");
    }

    #[test]
    fn rb_06_the_mail_of_other_runs_and_of_workers_stays() {
        let mut w = World::new();
        w.sent_unread(OutboxEvent::Held, "u1", "[horch] NOTE: mine.");
        let mine = w.run.clone();
        w.run = create(&mut w.store, w.dir.path(), "solo-x");
        w.sent_unread(OutboxEvent::Held, "u2", "[horch] NOTE: other run.");
        w.wake(OutboxEvent::Held, "u3", "[horch] NOTE: other run waits.");
        let other = std::mem::replace(&mut w.run, mine);
        w.mailbox()
            .enqueue("dev-1", "[dev-1] QUESTION: which?")
            .unwrap();
        w.mailbox()
            .enqueue("horch", "[horch] NOTE: compacted.")
            .unwrap();
        let digest = w.digest(Some("w1"));
        assert!(
            digest.contains("read 1 notices") && digest.contains("mine."),
            "{digest}"
        );
        let left: Vec<String> = w
            .mailbox()
            .pending()
            .unwrap()
            .into_iter()
            .map(|m| m.text)
            .collect();
        assert_eq!(
            left,
            [
                "[horch] NOTE: other run.",
                "[dev-1] QUESTION: which?",
                "[horch] NOTE: compacted."
            ]
        );
        assert_eq!(w.mailbox().open_questions().unwrap().len(), 1);
        let scope = outbox::Scope::Run(&other.run_id);
        assert_eq!(outbox::undelivered(w.store.conn(), scope).unwrap().len(), 1);
    }

    #[test]
    fn rb_06_a_digest_that_nobody_read_is_opened_again() {
        let mut w = World::new();
        w.task("a", "running");
        w.wake(OutboxEvent::Held, "u1", "[horch] NOTE: T-1 first.");
        w.digest(None);
        w.wake(OutboxEvent::Held, "u2", "[horch] NOTE: T-1 second.");
        let again = w.digest(None);
        assert!(again.contains("read 2 notices"), "{again}");
        assert!(again.contains("- NOTE: T-1 first."), "{again}");
        assert!(again.contains("- NOTE: T-1 second."), "{again}");
        assert!(!again.contains("- NOTE: No orchestrator"), "{again}");
    }

    #[test]
    fn rb_06_nothing_missed_sends_nothing() {
        let mut w = World::new();
        assert_eq!(w.collect(Some("w1")), None);
        let id = w.wake(OutboxEvent::Held, "u1", "[horch] NOTE: read.");
        outbox::mark_delivered(w.store.conn(), &id).unwrap();
        assert_eq!(w.collect(Some("w1")), None);
        w.wake(OutboxEvent::OrchestratorRespawned, "o1", "NOTE: respawned");
        assert_eq!(w.collect(None), None, "its own drain delivers it");
    }
}
