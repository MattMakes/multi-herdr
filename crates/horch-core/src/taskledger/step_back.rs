use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OpenFlags, Transaction};

use super::evidence;
use super::finish::detach::{self, Detached};
use super::map;
use super::model::RunStatus;
use super::runs;
use super::schema;
use super::sql_words::{self, word};
use super::store::{begin_write, optional, ALLOW_MIGRATE_ENV, BUSY_TIMEOUT};
use super::tasks::{self, Task};
use crate::exeid::ExeIdentity;
use crate::procid::{self, Identity};
use crate::runtime::{EnvSource, ProcessEnv};
use crate::telemetry::lock::{self, Holder};
use crate::workspace::paneshell::shell_word;

pub const TO_VERSION: i64 = 15;

const ORDER_DOC: &str =
    "https://github.com/MattMakes/multi-herdr/blob/main/docs/ledger-schema-change.md";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveProcess {
    pub pid: u32,
    pub what: String,
    pub worker: Option<WorkerOf>,
    started: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkerOf {
    pub worker_id: String,
    pub run_slug: String,
    pub project_root: PathBuf,
}

pub struct StepBack {
    conn: Connection,
}

pub enum Outcome {
    Applied { parked_records: usize },
    Blocked(Vec<LiveProcess>),
}

impl StepBack {
    pub fn open(ledger: &Path) -> Result<StepBack> {
        let conn = Connection::open_with_flags(ledger, OpenFlags::SQLITE_OPEN_READ_WRITE)
            .with_context(|| format!("opening the task ledger {}", ledger.display()))?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        require_current_version(&conn)?;
        Ok(StepBack { conn })
    }

    pub fn tasks_to_settle(&self) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        for task in open_tasks(&self.conn)? {
            let run = runs::get(&self.conn, &task.run_id)?;
            let place = format!(
                "{} of run {} in {}",
                task.short(),
                run.slug,
                run.project_root
            );
            if let Some(advice) = gate_advice(&self.conn, &task, &run.slug)? {
                lines.push(format!("{place}: {advice}"));
            }
            if let Some(advice) = loop_advice(&self.conn, &task, &run.slug)? {
                lines.push(format!("{place}: {advice}"));
            }
        }
        lines.extend(ended_tasks(&self.conn)?);
        Ok(lines)
    }

    pub fn apply(&mut self, state_root: &Path, installed: Option<&ExeIdentity>) -> Result<Outcome> {
        let tx = begin_write(&self.conn)?;
        require_current_version(&tx)?;
        let mut live = started_after_the_upgrade(&tx)?;
        live.extend(collector_of_another_horch(state_root, installed));
        if !live.is_empty() {
            return Ok(Outcome::Blocked(live));
        }
        let parked_records = tx.execute(
            "UPDATE workers SET step_back_record_id = legacy_record_id, legacy_record_id = NULL
             WHERE kind = ?1 AND run_id IS NULL AND legacy_record_id IS NOT NULL",
            [super::model::WorkerKind::Orchestrator.as_str()],
        )?;
        record_move(&tx, schema::VERSION, TO_VERSION, &[])?;
        tx.pragma_update(None, "user_version", TO_VERSION)?;
        tx.pragma_update(None, "application_id", schema::NO_FLOOR)?;
        tx.commit()?;
        std::thread::sleep(procid::START_CLOCK_PAUSE);
        Ok(Outcome::Applied { parked_records })
    }
}

fn require_current_version(conn: &Connection) -> Result<()> {
    let version = version_of(conn)?;
    ensure!(
        version == schema::VERSION,
        "the task ledger is schema version {version}, and this horch takes only schema version {} \
         back to {TO_VERSION}. Nothing changed",
        schema::VERSION
    );
    Ok(())
}

fn version_of(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

fn open_tasks(conn: &Connection) -> Result<Vec<Task>> {
    let ids = strings(
        conn,
        &format!(
            "SELECT t.task_id FROM tasks t JOIN runs r USING (run_id)
             WHERE r.status = {active} AND t.status NOT IN ({ended})
             ORDER BY r.started_at, t.seq",
            active = word(RunStatus::Active),
            ended = sql_words::list(sql_words::TASKS_ENDED)
        ),
    )?;
    ids.iter().map(|id| tasks::get(conn, id)).collect()
}

fn gate_advice(conn: &Connection, task: &Task, run: &str) -> Result<Option<String>> {
    let default: Option<String> = optional(conn.query_row(
        "SELECT default_ans FROM task_gates WHERE task_id = ?1",
        [&task.task_id],
        |r| r.get(0),
    ))?;
    let (t, run) = (task.short(), shell_word(run));
    Ok(default.map(|default| match task.gate_question() {
        Some(question) => format!(
            "the gate \"{question}\" loses its default answer {default}, and it waits until the \
             operator answers. For yes, run horch ledger requeue {t} \"yes\" --run {run}. \
             For no, run horch ledger cancel {t} \"no\" --run {run}."
        ),
        None => "its gate is answered. Do nothing.".to_string(),
    }))
}

fn loop_advice(conn: &Connection, task: &Task, run: &str) -> Result<Option<String>> {
    let round: Option<i64> = optional(conn.query_row(
        "SELECT round FROM task_loops WHERE review_task_id = ?1",
        [&task.task_id],
        |r| r.get(0),
    ))?;
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    if round.is_none() && map::ticket_facts(ticket).review_loop.is_none() {
        return Ok(None);
    }
    let (t, run) = (task.short(), shell_word(run));
    let holds: Vec<String> = task
        .direct_dependents(conn)?
        .iter()
        .filter(|waiting| waiting.held_reason.is_none())
        .map(|waiting| {
            let w = waiting.short();
            format!("horch ledger hold {w} \"waits for the review loop of {t}\" --run {run}")
        })
        .collect();
    let todo = match holds.is_empty() {
        true => "No task can start too early.".to_string(),
        false => format!("Before the review ends, run {}.", holds.join(" and ")),
    };
    Ok(Some(format!(
        "the old horch ignores its review loop (round {}). After \"Verdict: changes\" it adds no \
         fix task, and it starts the tasks that wait for {t}. {todo}",
        round.unwrap_or(1)
    )))
}

fn ended_tasks(conn: &Connection) -> Result<Option<String>> {
    let ended = strings(
        conn,
        &format!(
            "SELECT 'T-' || t.seq || ' of run ' || r.slug FROM tasks t JOIN runs r USING (run_id)
             WHERE (r.status <> {active} OR t.status IN ({ended}))
               AND (t.task_id IN (SELECT task_id FROM task_gates)
                 OR t.task_id IN (SELECT review_task_id FROM task_loops))
             ORDER BY r.started_at, t.seq",
            active = word(RunStatus::Active),
            ended = sql_words::list(sql_words::TASKS_ENDED)
        ),
    )?;
    Ok((!ended.is_empty()).then(|| format!("Ended, do nothing: {}.", ended.join(", "))))
}

fn strings(conn: &Connection, sql: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn update_refusal(ledger: &Path) -> Result<Option<String>> {
    if migration_is_allowed() || !ledger.exists() {
        return Ok(None);
    }
    let blocked = blocked_update(ledger).with_context(|| {
        format!(
            "horch cannot read which fleets use the task ledger {}, so nothing was installed. \
             Set {ALLOW_MIGRATE_ENV}=1 to install without this check",
            ledger.display()
        )
    })?;
    Ok(blocked)
}

fn blocked_update(ledger: &Path) -> Result<Option<String>> {
    let conn = Connection::open_with_flags(ledger, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    let from = version_of(&conn)?;
    let Some(processes) = locked_out(&conn, from)? else {
        return Ok(None);
    };
    Ok(Some(format!(
        "the update waits. It changes the task ledger {ledger} from schema version {from} to {to}, \
         and these processes of running fleets still use the old schema:\n{processes}\n\
         Nothing was installed, and the installed horch works as before.\n\
         The update installs when none of them runs. To update while the fleets run, follow the \
         order in docs/ledger-schema-change.md ({ORDER_DOC}). \
         {ALLOW_MIGRATE_ENV}=1 skips this check.",
        ledger = ledger.display(),
        to = schema::VERSION,
    )))
}

fn locked_out(conn: &Connection, from: i64) -> Result<Option<String>> {
    if !schema::locks_its_users_out(conn, from)? {
        return Ok(None);
    }
    let lines: Vec<String> = recorded_live(conn)?.iter().map(LiveProcess::line).collect();
    Ok((!lines.is_empty()).then(|| lines.join("\n")))
}

pub(super) fn refuse_a_lockout(conn: &Connection, ledger: &Path, from: i64) -> Result<()> {
    let Some(processes) = locked_out(conn, from)? else {
        return Ok(());
    };
    bail!(
        "this horch does not migrate the task ledger {ledger} from schema version {from} to {to} \
         now: these processes of running fleets could not use the ledger after that.\n{processes}\n\
         Run the command again when they have ended, \
         or set {ALLOW_MIGRATE_ENV}=1 to migrate the ledger now.",
        ledger = ledger.display(),
        to = schema::VERSION,
    )
}

pub fn is_idle(ledger: &Path) -> Result<bool> {
    if !ledger.exists() {
        return Ok(true);
    }
    let conn = Connection::open_with_flags(ledger, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(recorded_live(&conn)?.is_empty())
}

impl LiveProcess {
    pub fn line(&self) -> String {
        format!("  PID {}: {}", self.pid, self.what)
    }

    fn identity(&self) -> (u32, Option<u64>) {
        (self.pid, self.started)
    }
}

fn started_after_the_upgrade(conn: &Connection) -> Result<Vec<LiveProcess>> {
    let old: String = conn
        .query_row(
            "SELECT live_processes FROM schema_moves
             WHERE to_version = ?1 AND from_version < ?1 ORDER BY rowid DESC LIMIT 1",
            [schema::VERSION],
            |r| r.get(0),
        )
        .context("reading which processes lived at the upgrade")?;
    let old: Vec<(u32, Option<u64>)> = serde_json::from_str(&old)?;
    let mut live = recorded_live(conn)?;
    live.retain(|process| !old.contains(&process.identity()));
    Ok(live)
}

fn collector_of_another_horch(
    state_root: &Path,
    installed: Option<&ExeIdentity>,
) -> Option<LiveProcess> {
    match lock::holder(state_root) {
        Holder::Live(info) if info.exe.is_none() || info.exe.as_ref() != installed => {
            Some(LiveProcess {
                pid: info.pid,
                what: "the telemetry collector".to_string(),
                worker: None,
                started: info.pid_start,
            })
        }
        _ => None,
    }
}

fn recorded_live(conn: &Connection) -> Result<Vec<LiveProcess>> {
    let mut found = workers_and_their_finishes(conn)?;
    found.extend(watchdogs(conn)?);
    found.retain(|p| procid::identity(p.pid, p.started) != Identity::Gone);
    Ok(found)
}

fn workers_and_their_finishes(conn: &Connection) -> Result<Vec<LiveProcess>> {
    let evidence = evidence::root_of(conn).ok();
    let mut stmt = conn.prepare(&format!(
        "SELECT w.worker_id, w.role, w.supervisor_pid, w.supervisor_started, w.task_id, r.slug, p.root
         FROM workers w JOIN runs r USING (run_id) JOIN projects p USING (project_id)
         WHERE w.supervisor_pid IS NOT NULL
           AND (w.supervisor_started IS NOT NULL OR w.status IN ({live}))
         ORDER BY w.rowid",
        live = sql_words::list(sql_words::WORKERS_LIVE)
    ))?;
    let mut rows = stmt.query([])?;
    let mut found = Vec::new();
    while let Some(r) = rows.next()? {
        let worker_id: String = r.get(0)?;
        let role: Option<String> = r.get(1)?;
        let task_id: Option<String> = r.get(4)?;
        let worker = WorkerOf {
            run_slug: r.get(5)?,
            project_root: PathBuf::from(r.get::<_, String>(6)?),
            worker_id,
        };
        let what = format!(
            "worker {} of run {} in {}",
            role.as_deref().unwrap_or(&worker.worker_id),
            worker.run_slug,
            worker.project_root.display()
        );
        if let Some(finish) = running_finish(evidence.as_deref(), task_id.as_deref(), &worker) {
            found.push(LiveProcess {
                pid: finish.pid,
                what: format!("the finish run of {what}"),
                worker: None,
                started: Some(finish.started),
            });
        }
        found.push(LiveProcess {
            pid: r.get(2)?,
            what,
            worker: Some(worker),
            started: r.get::<_, Option<i64>>(3)?.map(|started| started as u64),
        });
    }
    Ok(found)
}

fn running_finish(
    evidence: Option<&Path>,
    task_id: Option<&str>,
    worker: &WorkerOf,
) -> Option<detach::RunFile> {
    match detach::state(&detach::run_path(evidence?, task_id?, &worker.worker_id)) {
        Detached::Running(run) => Some(run),
        Detached::Idle | Detached::Lost(_) => None,
    }
}

fn watchdogs(conn: &Connection) -> Result<Vec<LiveProcess>> {
    let mut stmt = conn.prepare(
        "SELECT r.watchdog_pid, r.watchdog_started, r.slug, p.root
         FROM runs r JOIN projects p USING (project_id)
         WHERE r.watchdog_pid IS NOT NULL AND r.watchdog_started IS NOT NULL
         ORDER BY r.started_at",
    )?;
    let rows = stmt.query_map([], |r| {
        let (slug, root): (String, String) = (r.get(2)?, r.get(3)?);
        Ok(LiveProcess {
            pid: r.get(0)?,
            what: format!("the watchdog of run {slug} in {root}"),
            worker: None,
            started: Some(r.get::<_, i64>(1)? as u64),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn record_upgrade(tx: &Transaction, from: i64) -> Result<()> {
    record_move(tx, from, schema::VERSION, &recorded_live(tx)?)
}

fn record_move(tx: &Transaction, from: i64, to: i64, live: &[LiveProcess]) -> Result<()> {
    let live: Vec<_> = live.iter().map(LiveProcess::identity).collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    tx.execute(
        "INSERT INTO schema_moves (from_version, to_version, at_us, live_processes)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            from,
            to,
            i64::try_from(now.as_micros())?,
            serde_json::to_string(&live)?
        ],
    )?;
    Ok(())
}

pub(super) fn refuse_a_leftover_process(tx: &Transaction, current: i64) -> Result<()> {
    let Some(stepped_back) = last_step_back_to(tx, current)? else {
        return Ok(());
    };
    ensure!(
        migration_is_allowed() || !procid::started_by(std::process::id(), stepped_back),
        "the task ledger went back to schema version {current} after this horch process started, \
         so this process does not upgrade it again. Stop this process. A horch that starts now can \
         upgrade the ledger. If this horch started after the step back, the clock of this computer \
         was set back: correct the clock, or set {ALLOW_MIGRATE_ENV}=1"
    );
    Ok(())
}

fn last_step_back_to(conn: &Connection, version: i64) -> Result<Option<SystemTime>> {
    let has_moves: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_moves')",
        [],
        |r| r.get(0),
    )?;
    if !has_moves {
        return Ok(None);
    }
    let at_us: Option<u64> = optional(conn.query_row(
        "SELECT at_us FROM schema_moves
         WHERE to_version = ?1 AND from_version > ?1 ORDER BY rowid DESC LIMIT 1",
        [version],
        |r| r.get(0),
    ))?;
    Ok(at_us.map(|us| UNIX_EPOCH + Duration::from_micros(us)))
}

fn migration_is_allowed() -> bool {
    ProcessEnv.var(ALLOW_MIGRATE_ENV).as_deref() == Some("1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::model::{Actor, TaskStatus};
    use crate::taskledger::runs::{NewRun, Run};
    use crate::taskledger::tasks::{GateAnswer, GateSpec, NewTask};
    use crate::taskledger::workers::{self, NewWorker};
    use crate::taskledger::Store;

    const TO_A_REAL_VERSION_15: &str = "DROP TABLE task_loops; DROP TABLE task_gates;
        DROP TABLE schema_moves; PRAGMA user_version = 15; PRAGMA application_id = 0;";

    struct World {
        dir: tempfile::TempDir,
        run: Run,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let run = run_in(&dir.path().join("ledger.sqlite3"), "/project-a", "alpha");
            World { dir, run }
        }

        fn ledger(&self) -> PathBuf {
            self.dir.path().join("ledger.sqlite3")
        }

        fn conn(&self) -> Connection {
            Connection::open(self.ledger()).unwrap()
        }

        fn add(&self, title: &str, edit: impl Fn(&mut NewTask)) -> Task {
            let mut new = NewTask::work(title, &format!("t/{title}.md"), "dev");
            edit(&mut new);
            Store::open(&self.ledger())
                .unwrap()
                .immediate(|tx| tasks::add(tx, &self.run, &new, Actor::Orchestrator))
                .unwrap()
        }

        fn add_worker(&self, run: &Run, pid: u32, started: u64) {
            let new = NewWorker {
                run_id: run.run_id.clone(),
                persona: "dev".into(),
                role: Some("dev-1".into()),
                ..Default::default()
            };
            let conn = self.conn();
            let id = workers::insert(&conn, &new).unwrap();
            conn.execute(
                "UPDATE workers SET supervisor_pid = ?2, supervisor_started = ?3 WHERE worker_id = ?1",
                params![id, pid, started as i64],
            )
            .unwrap();
        }

        fn make_it_version_15(&self) {
            self.conn().execute_batch(TO_A_REAL_VERSION_15).unwrap();
        }

        fn apply(&self) -> Vec<String> {
            let outcome = StepBack::open(&self.ledger())
                .unwrap()
                .apply(self.dir.path(), None)
                .unwrap();
            match outcome {
                Outcome::Applied { .. } => Vec::new(),
                Outcome::Blocked(live) => live.into_iter().map(|process| process.what).collect(),
            }
        }

        fn version(&self) -> i64 {
            version_of(&self.conn()).unwrap()
        }
    }

    fn run_in(ledger: &Path, root: &str, slug: &str) -> Run {
        let new = NewRun {
            slug: slug.into(),
            ..Default::default()
        };
        Store::open(ledger)
            .unwrap()
            .immediate(|tx| runs::create(tx, Path::new(root), &new))
            .unwrap()
    }

    fn this_process() -> (u32, u64) {
        let pid = std::process::id();
        (pid, procid::start_time(pid).unwrap())
    }

    fn with_a_loop(new: &mut NewTask) {
        let ticket = "# 02: review\n\n<!-- horch-ticket: 1 -->\n**Loop:** fix `04` · max 3\n";
        new.ticket_snapshot = Some(ticket.into());
    }

    fn with_a_gate(new: &mut NewTask) {
        new.gate = Some(GateSpec {
            question: "Create a video?".into(),
            default: Some(GateAnswer::Yes),
            timeout_s: Some(30),
        });
    }

    #[test]
    fn a_step_back_keeps_every_row_and_both_tables() {
        let w = World::new();
        w.add("video", with_a_gate);
        let review = w.add("review", with_a_loop);
        w.conn()
            .execute(
                "INSERT INTO task_loops VALUES (?1, '[\"04\"]', 3, 2)",
                [&review.task_id],
            )
            .unwrap();
        let counts = || {
            ["tasks", "events", "task_gates", "task_loops"].map(|table| {
                let sql = format!("SELECT count(*) FROM {table}");
                let rows: i64 = w.conn().query_row(&sql, [], |r| r.get(0)).unwrap();
                rows
            })
        };
        let before = counts();

        assert_eq!(w.apply(), Vec::<String>::new());

        assert_eq!(w.version(), TO_VERSION);
        assert_eq!(counts(), before);
        assert_eq!(before[2..], [1, 1]);
    }

    #[test]
    fn a_process_from_before_the_step_back_cannot_upgrade_the_ledger_again() {
        let w = World::new();
        w.apply();

        let refused = format!("{:#}", Store::open(&w.ledger()).err().unwrap());

        assert!(
            refused.contains("after this horch process started"),
            "{refused}"
        );
        assert!(Store::open_read_only(&w.ledger()).is_err());
        assert_eq!(w.version(), TO_VERSION);
        assert!(schema::backups_in(w.dir.path()).is_empty());

        w.conn()
            .execute("UPDATE schema_moves SET at_us = 1", [])
            .unwrap();
        Store::open(&w.ledger()).unwrap();
        assert_eq!(w.version(), schema::VERSION);
    }

    #[test]
    fn a_step_back_ends_only_when_a_new_process_gets_a_later_start_time() {
        let w = World::new();
        let begun = std::time::Instant::now();

        w.apply();

        assert!(begun.elapsed() >= procid::START_CLOCK_PAUSE);
    }

    #[test]
    fn a_worker_that_started_after_the_upgrade_blocks_the_step_back() {
        let w = World::new();
        let (pid, started) = this_process();
        w.add_worker(&w.run, pid, started);

        assert_eq!(w.apply(), ["worker dev-1 of run alpha in /project-a"]);

        assert_eq!(w.version(), schema::VERSION);
    }

    #[test]
    fn a_watchdog_that_started_after_the_upgrade_blocks_the_step_back() {
        let w = World::new();
        let (pid, started) = this_process();
        crate::taskledger::watchdog::record_start(&w.conn(), &w.run.run_id, pid, Some(started))
            .unwrap();

        assert_eq!(w.apply(), ["the watchdog of run alpha in /project-a"]);

        assert_eq!(w.version(), schema::VERSION);
    }

    #[test]
    fn a_worker_from_before_the_upgrade_does_not_block_the_step_back() {
        let w = World::new();
        let (pid, started) = this_process();
        w.add_worker(&w.run, pid, started);
        w.make_it_version_15();
        schema::migrate(&mut w.conn()).unwrap();

        assert_eq!(w.apply(), Vec::<String>::new());

        assert_eq!(w.version(), TO_VERSION);
    }

    #[test]
    fn an_upgrade_after_a_step_back_waits_for_the_workers_of_the_old_horch() {
        let w = World::new();
        assert_eq!(w.apply(), Vec::<String>::new());
        let (pid, started) = this_process();
        w.add_worker(&w.run, pid, started);
        w.conn()
            .execute("UPDATE schema_moves SET at_us = 1", [])
            .unwrap();

        let refused = format!("{:#}", Store::open(&w.ledger()).err().unwrap());

        assert!(refused.contains("worker dev-1 of run alpha"), "{refused}");
        assert!(update_refusal(&w.ledger()).unwrap().is_some());
        assert_eq!(w.version(), TO_VERSION);
    }

    #[test]
    fn a_dead_worker_and_a_pid_that_was_used_again_block_nothing() {
        let w = World::new();
        let (pid, started) = this_process();
        w.add_worker(&w.run, pid, started - 1);

        assert_eq!(w.apply(), Vec::<String>::new());

        w.make_it_version_15();
        assert_eq!(update_refusal(&w.ledger()).unwrap(), None);
    }

    #[test]
    fn an_update_waits_for_the_live_workers_of_every_project() {
        let w = World::new();
        let (pid, started) = this_process();
        let other = run_in(&w.ledger(), "/project-b", "beta");
        w.add_worker(&w.run, pid, started);
        w.add_worker(&other, pid, started);
        assert_eq!(update_refusal(&w.ledger()).unwrap(), None);
        w.make_it_version_15();

        let refusal = update_refusal(&w.ledger()).unwrap().unwrap();

        for part in [
            "the update waits",
            "worker dev-1 of run alpha in /project-a",
            "worker dev-1 of run beta in /project-b",
            "docs/ledger-schema-change.md",
        ] {
            assert!(refusal.contains(part), "{part}: {refusal}");
        }
        assert_eq!(w.version(), 15);
    }

    #[test]
    fn a_step_back_names_each_open_gate_and_each_open_loop() {
        let w = World::new();
        w.add("video", with_a_gate);
        w.add("review", with_a_loop);
        w.add("release", |new| new.blocked_by = vec!["T-2".into()]);
        w.add("plain", |_| {});

        let lines = StepBack::open(&w.ledger())
            .unwrap()
            .tasks_to_settle()
            .unwrap();

        assert_eq!(lines.len(), 2, "{lines:#?}");
        assert!(lines[0].starts_with("T-1 of run alpha in /project-a: the gate"));
        assert!(lines[0].contains("horch ledger requeue T-1 \"yes\" --run alpha"));
        assert!(lines[1].starts_with("T-2 of run alpha in /project-a: the old horch ignores"));
        assert!(lines[1].contains("horch ledger hold T-3 "), "{lines:#?}");
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_to_settle_a_task_quote_the_run() {
        let mut w = World::new();
        w.run = run_in(&w.ledger(), "/project-b", "a $(b) `c` d'e\nf");
        w.add("video", with_a_gate);
        w.add("review", with_a_loop);
        w.add("release", |new| new.blocked_by = vec!["T-2".into()]);

        let step_back = StepBack::open(&w.ledger()).unwrap();
        let lines = step_back.tasks_to_settle().unwrap();

        let quoted = "--run 'a $(b) `c` d'\\''e\nf'.";
        assert_eq!(lines[0].matches(quoted).count(), 2, "{lines:#?}");
        assert!(lines[1].ends_with(quoted), "{lines:#?}");
    }

    #[test]
    fn an_ended_gate_needs_nothing() {
        let w = World::new();
        let task = w.add("video", with_a_gate);
        let end = format!(
            "UPDATE tasks SET status = {} WHERE task_id = ?1",
            word(TaskStatus::Done)
        );
        w.conn().execute(&end, [&task.task_id]).unwrap();

        let lines = StepBack::open(&w.ledger())
            .unwrap()
            .tasks_to_settle()
            .unwrap();

        assert_eq!(lines, ["Ended, do nothing: T-1 of run alpha."]);
    }

    #[test]
    fn a_ledger_of_another_version_is_not_changed() {
        let w = World::new();
        w.make_it_version_15();
        let refused = StepBack::open(&w.ledger()).err().unwrap().to_string();
        assert!(refused.contains("Nothing changed"), "{refused}");
        assert_eq!(w.version(), 15);
    }
}
