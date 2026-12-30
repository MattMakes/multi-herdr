use std::collections::BTreeSet;

use crate::clock::civil::{DateTime, Utc};
use anyhow::Result;
use rusqlite::{params, Connection};

use super::finish::group::{with_no_open_task, Unlanded};
use super::model::{EventKind, OutboxEvent, TaskStatus, WorkerStatus};
use super::orchestrator_steps;
use super::outbox::{self, Wake};
use super::runs::Run;
use super::status::{self, Unsettled};
use super::tasks::{self, Task};
use super::util;
use super::workers::{self, Worker};

pub const EVERY_S: i64 = 600;

pub const STALLED_AFTER_S: i64 = 600;

pub const REPEAT_AFTER_S: [i64; 4] = [1800, 3600, 7200, 14400];

pub const MAX_CHARS: usize = 600;

const LEAD: &str = "[horch] NOTE: heartbeat: ";

const SUBJECT: &str = "heartbeat:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aged {
    pub name: String,
    pub age_s: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lists {
    pub stalled: Vec<Aged>,
    pub startable: Vec<String>,
    pub landing: Vec<Aged>,
    pub operator: Vec<String>,
    pub orchestrator: Vec<String>,
}

pub type WrittenAt<'a> = &'a dyn Fn(&Worker) -> Option<String>;

pub fn every(setting: Option<&str>) -> i64 {
    setting
        .and_then(|s| s.trim().parse().ok())
        .filter(|s| *s >= 0)
        .unwrap_or(EVERY_S)
}

pub fn is_heartbeat(line: &str) -> bool {
    line.starts_with(LEAD)
}

impl Lists {
    pub fn read(conn: &Connection, run: &Run, now: &str, written_at: WrittenAt) -> Result<Lists> {
        let tasks = tasks::of_run(conn, &run.run_id)?;
        let live: Vec<Worker> = workers::of_run(conn, &run.run_id)?
            .into_iter()
            .filter(|w| w.kind == "worker" && w.status().is_ok_and(WorkerStatus::is_live))
            .filter(|w| !workers::is_stale(w, run.heartbeat_stale_s, now))
            .collect();
        Ok(Lists {
            stalled: stalled(conn, &tasks, &live, now, written_at)?,
            startable: startable(conn, run)?,
            landing: landing(&tasks, now),
            operator: operator(conn, run, &tasks, &live)?,
            orchestrator: own_steps(conn, run)?,
        })
    }

    pub fn is_empty(&self) -> bool {
        *self == Lists::default()
    }

    pub fn line(&self) -> String {
        let aged = |items: &[Aged]| -> Vec<String> {
            items
                .iter()
                .map(|i| format!("{} {} min", i.name, i.age_s / 60))
                .collect()
        };
        let parts: Vec<String> = [
            ("stalled", aged(&self.stalled)),
            ("startable", self.startable.clone()),
            ("landing", aged(&self.landing)),
            ("operator", self.operator.clone()),
            ("your own step", self.orchestrator.clone()),
        ]
        .into_iter()
        .filter(|(_, items)| !items.is_empty())
        .map(|(name, items)| format!("{name} {}", items.join(", ")))
        .collect();
        shortened(format!("{LEAD}{}", parts.join("; ")))
    }

    fn fingerprint(&self) -> String {
        let names = |items: &[Aged]| -> Vec<String> {
            let mut names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            names.sort();
            names
        };
        format!(
            "{:?}",
            (
                names(&self.stalled),
                &self.startable,
                names(&self.landing),
                &self.operator,
                &self.orchestrator
            )
        )
    }

    fn wake(&self, at: &str) -> Wake {
        Wake::new(OutboxEvent::Held, format!("{SUBJECT}{at}"), self.line())
            .on_board(self.fingerprint())
    }
}

fn shortened(line: String) -> String {
    if line.chars().count() <= MAX_CHARS {
        return line;
    }
    let head: String = line.chars().take(MAX_CHARS - 3).collect();
    format!("{head}...")
}

fn age_s(since: &str, now: &str) -> i64 {
    util::seconds_between(since, now).unwrap_or(0)
}

fn stalled(
    conn: &Connection,
    tasks: &[Task],
    live: &[Worker],
    now: &str,
    written_at: WrittenAt,
) -> Result<Vec<Aged>> {
    let mut out = Vec::new();
    for w in live {
        let task = tasks
            .iter()
            .find(|t| Some(&t.task_id) == w.task_id.as_ref());
        let lands = task.is_some_and(|t| t.status == TaskStatus::Landing.as_str());
        if lands || !workers::waiting(conn, &w.worker_id)?.is_empty() {
            continue;
        }
        let Some(moved) = last_move(conn, w, written_at)? else {
            continue;
        };
        let age_s = age_s(&moved, now);
        if age_s >= STALLED_AFTER_S {
            let name = match task {
                Some(t) => format!("{} {}", w.label(), t.short()),
                None => w.label().to_string(),
            };
            out.push(Aged { name, age_s });
        }
    }
    Ok(out)
}

fn last_move(conn: &Connection, w: &Worker, written_at: WrittenAt) -> Result<Option<String>> {
    let note: Option<String> = conn.query_row(
        "SELECT max(at) FROM events WHERE worker_id = ?1 AND kind = ?2",
        params![w.worker_id, EventKind::Progress.as_str()],
        |r| r.get(0),
    )?;
    let began = w
        .claimed_at
        .clone()
        .or(w.started_at.clone())
        .or(w.spawned_at.clone());
    Ok([began, note, written_at(w)].into_iter().flatten().max())
}

fn startable(conn: &Connection, run: &Run) -> Result<Vec<String>> {
    let reserved: BTreeSet<String> = workers::of_run(conn, &run.run_id)?
        .into_iter()
        .filter(|w| w.claimed_at.is_none() && w.status().is_ok_and(WorkerStatus::is_live))
        .filter_map(|w| w.target_task_id)
        .collect();
    let ready = tasks::startable(conn, &run.run_id)?;
    let mut out = Vec::new();
    for plan in tasks::plan_workers(conn, &run.run_id)? {
        out.extend(
            ready
                .iter()
                .filter(|t| t.claimable_by.as_deref() == Some(plan.persona.as_str()))
                .filter(|t| !reserved.contains(&t.task_id))
                .skip(plan.on_the_way as usize)
                .map(Task::short),
        );
    }
    Ok(out)
}

fn own_steps(conn: &Connection, run: &Run) -> Result<Vec<String>> {
    let steps = orchestrator_steps::open(conn, run)?;
    let groups = with_no_open_task(conn, &run.run_id)?;
    Ok(steps
        .iter()
        .map(Task::short)
        .chain(groups.iter().map(Unlanded::command))
        .collect())
}

fn landing(tasks: &[Task], now: &str) -> Vec<Aged> {
    tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Landing.as_str())
        .map(|t| Aged {
            name: t.short(),
            age_s: age_s(&t.updated_at, now),
        })
        .collect()
}

fn operator(conn: &Connection, run: &Run, tasks: &[Task], live: &[Worker]) -> Result<Vec<String>> {
    let mut out: Vec<String> = tasks
        .iter()
        .filter(|t| {
            t.status == TaskStatus::Queued.as_str()
                && t.held_reason.is_some()
                && !t.is_operator_hold()
                && !t.is_gate_hold()
        })
        .map(|t| format!("{} held", t.short()))
        .collect();
    out.extend(
        status::unsettled(conn, &run.run_id)?
            .iter()
            .filter_map(|u| match u {
                Unsettled::Parked { path, .. } => Some(parked(path)),
                _ => None,
            }),
    );
    for w in live {
        out.extend(
            workers::waiting(conn, &w.worker_id)?
                .iter()
                .filter(|wait| wait.kind == "question")
                .map(|wait| question(w, &wait.reason)),
        );
    }
    Ok(out)
}

fn parked(path: &str) -> String {
    let name = std::path::Path::new(path)
        .file_name()
        .map_or(path.into(), |n| n.to_string_lossy());
    format!("worktree {name} has no decision")
}

fn question(w: &Worker, reason: &str) -> String {
    let id = reason.split_whitespace().next().unwrap_or_default();
    format!("question {id} of {}", w.label())
}

pub fn decide(conn: &Connection, run: &Run, now: &str, lists: &Lists) -> Result<Option<Wake>> {
    if lists.is_empty() {
        return Ok(None);
    }
    let wake = lists.wake(now);
    let prefix = key_prefix(run);
    let due = match lists.orchestrator.is_empty() {
        true => repeat_due(conn, run, &prefix, &wake, now, true)?,
        false => trailing(conn, run, &prefix, &wake, true)?
            .first()
            .is_none_or(|last| age_s(last, now) >= REPEAT_AFTER_S[0]),
    };
    Ok(due.then_some(wake))
}

pub fn repeat_due(
    conn: &Connection,
    run: &Run,
    prefix: &str,
    wake: &Wake,
    now: &str,
    delivered_only: bool,
) -> Result<bool> {
    let sent = trailing(conn, run, prefix, wake, delivered_only)?;
    let Some(last) = sent.first() else {
        return Ok(true);
    };
    let step = (sent.len() - 1).min(REPEAT_AFTER_S.len() - 1);
    Ok(age_s(last, now) >= REPEAT_AFTER_S[step])
}

fn trailing(
    conn: &Connection,
    run: &Run,
    prefix: &str,
    wake: &Wake,
    delivered_only: bool,
) -> Result<Vec<String>> {
    let key = outbox::key(&run.run_id, wake);
    let hash = key.rsplit_once(':').map_or("", |(_, h)| h);
    let mut stmt = conn.prepare(
        "SELECT key FROM outbox
          WHERE run_id = ?1 AND substr(key, 1, length(?2)) = ?2
            AND (?3 = 0 OR delivered_at IS NOT NULL)
            AND dropped_at IS NULL
          ORDER BY rowid DESC",
    )?;
    let mut rows = stmt.query(params![run.run_id, prefix, delivered_only])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        match key.strip_prefix(prefix).and_then(|k| k.rsplit_once(':')) {
            Some((at, h)) if h == hash => out.push(at.to_string()),
            _ => break,
        }
    }
    Ok(out)
}

fn key_prefix(run: &Run) -> String {
    format!("{}:{}:{SUBJECT}", run.run_id, OutboxEvent::Held.as_str())
}

pub fn drop_unsent(conn: &Connection, run: &Run) -> Result<()> {
    conn.execute(
        "UPDATE outbox SET dropped_at = ?3
          WHERE run_id = ?1 AND substr(key, 1, length(?2)) = ?2
            AND delivered_at IS NULL AND dropped_at IS NULL",
        params![run.run_id, key_prefix(run), util::now()],
    )?;
    Ok(())
}

pub fn due(checked: &mut Option<String>, every_s: i64, now: &str) -> bool {
    match checked {
        _ if every_s == 0 => false,
        Some(at) => age_s(at, now) >= every_s,
        None => {
            *checked = Some(now.to_string());
            false
        }
    }
}

pub fn orchestrator_works(
    conn: &Connection,
    run: &Run,
    pane_status: &dyn Fn(&str) -> Option<String>,
) -> Result<bool> {
    let Some(id) = run.orchestrator_worker_id.as_deref() else {
        return Ok(false);
    };
    let pane = workers::find(conn, id)?.and_then(|w| w.pane_id);
    Ok(pane.and_then(|p| pane_status(&p)).as_deref() == Some("working"))
}

pub fn transcript_written_at(w: &Worker) -> Option<String> {
    let modified = std::fs::metadata(w.transcript_path.as_deref()?)
        .and_then(|m| m.modified())
        .ok()?;
    Some(crate::clock::stamp(DateTime::<Utc>::from(modified)))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::clock::civil::TimeDelta;
    use crate::taskledger::model::{Actor, ProgressSource};
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::store::Store;
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;

    const NOW: &str = "2031-01-01T10:00:00Z";
    const AGO_9_MIN: &str = "2031-01-01T09:51:00Z";
    const AGO_12_MIN: &str = "2031-01-01T09:48:00Z";

    fn world() -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let new = NewRun {
            slug: "s".into(),
            ..Default::default()
        };
        let run = s
            .immediate(|tx| runs::create(tx, Path::new("/r"), &new))
            .unwrap();
        (dir, s, run)
    }

    fn task(s: &Store, run: &Run, persona: &str) -> Task {
        let new = NewTask::work("a", "a.md", persona);
        tasks::add(s.conn(), run, &new, Actor::Orchestrator).unwrap()
    }

    fn worker(s: &Store, run: &Run, persona: &str) -> String {
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: persona.into(),
            ..Default::default()
        };
        let w = workers::insert(s.conn(), &new).unwrap();
        set(s, "workers", "role = 'dev-1'", &w);
        w
    }

    fn claimed(s: &Store, run: &Run) -> String {
        task(s, run, "dev");
        let w = worker(s, run, "dev");
        workers::supervisor_started(s.conn(), &w, 1, Some(1)).unwrap();
        workers::agent_started(s.conn(), &w, 2, Some(2)).unwrap();
        tasks::claim(s.conn(), &w).unwrap();
        set(
            s,
            "workers",
            &format!("role = 'dev-1', claimed_at = '{AGO_12_MIN}'"),
            &w,
        );
        w
    }

    fn set(s: &Store, table: &str, assign: &str, id: &str) {
        let key = table.trim_end_matches('s');
        let sql = format!("UPDATE {table} SET {assign} WHERE {key}_id = ?1");
        assert_eq!(s.conn().execute(&sql, [id]).unwrap(), 1, "{sql}");
    }

    fn read(s: &Store, run: &Run, written: Option<&str>) -> Lists {
        let written_at = |_: &Worker| written.map(str::to_string);
        Lists::read(s.conn(), run, NOW, &written_at).unwrap()
    }

    fn only_startable(names: &[&str]) -> Lists {
        Lists {
            startable: names.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }
    }

    fn sent(s: &mut Store, run: &Run, lists: &Lists, at: &str) -> bool {
        let Some(wake) = decide(s.conn(), run, at, lists).unwrap() else {
            return false;
        };
        let id = s
            .immediate(|tx| outbox::write(tx, &run.run_id, &wake))
            .unwrap()
            .unwrap();
        outbox::mark_delivered(s.conn(), &id).unwrap()
    }

    #[test]
    fn a_worker_with_no_note_and_no_transcript_change_for_10_min_is_stalled() {
        let (_dir, s, run) = world();
        let w = claimed(&s, &run);
        let lists = read(&s, &run, None);
        let want = Aged {
            name: "dev-1 T-1".into(),
            age_s: 720,
        };
        assert_eq!(lists.stalled, [want]);
        assert_eq!(
            lists.line(),
            "[horch] NOTE: heartbeat: stalled dev-1 T-1 12 min"
        );
        assert!(read(&s, &run, Some(AGO_9_MIN)).is_empty(), "transcript");
        workers::progress(
            s.conn(),
            &w,
            ProgressSource::HerdrState,
            EventKind::Verdict,
            "x",
        )
        .unwrap();
        assert_eq!(read(&s, &run, None).stalled.len(), 1, "a proxy is no note");
        workers::progress(
            s.conn(),
            &w,
            ProgressSource::Agent,
            EventKind::Progress,
            "x",
        )
        .unwrap();
        s.conn()
            .execute("UPDATE events SET at = ?1", [AGO_9_MIN])
            .unwrap();
        assert!(read(&s, &run, None).is_empty(), "progress note");
    }

    #[test]
    fn a_worker_with_a_recorded_wait_is_not_stalled() {
        let (_dir, s, run) = world();
        let w = claimed(&s, &run);
        workers::set_wait(
            s.conn(),
            &w,
            workers::REVIEWS_WAIT,
            "reviews",
            &["x".into()],
            3600,
        )
        .unwrap();
        assert!(read(&s, &run, None).is_empty());
        workers::clear_wait(s.conn(), &w, workers::REVIEWS_WAIT).unwrap();
        assert_eq!(read(&s, &run, None).stalled.len(), 1);
        set(&s, "workers", "status = 'stopped'", &w);
        assert!(read(&s, &run, None).stalled.is_empty(), "not live");
    }

    #[test]
    fn a_task_with_no_worker_on_the_way_is_startable() {
        let (_dir, s, run) = world();
        task(&s, &run, "dev");
        let second = task(&s, &run, "dev");
        assert_eq!(read(&s, &run, None).startable, ["T-1", "T-2"]);
        let lists = read(&s, &run, None);
        assert_eq!(lists.line(), "[horch] NOTE: heartbeat: startable T-1, T-2");
        let w = worker(&s, &run, "dev");
        set(&s, "workers", &format!("last_checkin_at = '{NOW}'"), &w);
        assert_eq!(read(&s, &run, None).startable, ["T-2"]);
        let target = format!("target_task_id = '{}'", second.task_id);
        set(&s, "workers", &target, &w);
        assert_eq!(read(&s, &run, None).startable, ["T-1"]);
    }

    #[test]
    fn a_task_in_landing_names_its_time_there_and_its_worker_is_not_stalled() {
        let (_dir, s, run) = world();
        claimed(&s, &run);
        let t = &tasks::of_run(s.conn(), &run.run_id).unwrap()[0];
        let landing = format!("status = 'landing', updated_at = '{AGO_9_MIN}'");
        set(&s, "tasks", &landing, &t.task_id);
        let lists = read(&s, &run, None);
        assert!(lists.stalled.is_empty());
        assert_eq!(lists.line(), "[horch] NOTE: heartbeat: landing T-1 9 min");
    }

    #[test]
    fn a_held_task_a_parked_worktree_and_an_open_question_wait_on_the_operator() {
        let (dir, s, run) = world();
        let w = claimed(&s, &run);
        let held = task(&s, &run, "dev");
        set(&s, "tasks", "held_reason = '3 failures'", &held.task_id);
        workers::set_wait(s.conn(), &w, "question", "#0a1b2c3d QUESTION: x?", &[], 60).unwrap();
        let tree = dir.path().join("T9-x");
        std::fs::create_dir(&tree).unwrap();
        s.conn()
            .execute(
                "INSERT INTO worktrees (worktree_id, task_id, repo_root, path, branch, base, status, origin, created_at)
                 VALUES ('wt', ?1, '/r', ?2, 'b', 'main', 'unlanded', 'native', ?3)",
                params![held.task_id, tree.to_string_lossy(), NOW],
            )
            .unwrap();
        let lists = read(&s, &run, None);
        assert_eq!(
            lists.operator,
            [
                "T-2 held",
                "worktree T9-x has no decision",
                "question #0a1b2c3d of dev-1"
            ]
        );
        assert!(lists.stalled.is_empty(), "the asker waits");
        set(&s, "worktrees", "decision = 'KEEP'", "wt");
        assert_eq!(read(&s, &run, None).operator.len(), 2);
    }

    #[test]
    fn all_empty_lists_send_nothing() {
        let (_dir, s, run) = world();
        let lists = read(&s, &run, None);
        assert!(lists.is_empty());
        assert_eq!(decide(s.conn(), &run, NOW, &lists).unwrap(), None);
    }

    #[test]
    fn the_same_lists_wait_1800_s_and_changed_lists_do_not() {
        let (_dir, mut s, run) = world();
        let aged = |age_s| Lists {
            landing: vec![Aged {
                name: "T-1".into(),
                age_s,
            }],
            ..Default::default()
        };
        assert!(sent(&mut s, &run, &aged(60), "2031-01-01T10:00:00Z"));
        assert!(!sent(&mut s, &run, &aged(660), "2031-01-01T10:10:00Z"));
        assert!(!sent(&mut s, &run, &aged(1859), "2031-01-01T10:29:59Z"));
        assert!(sent(&mut s, &run, &aged(1860), "2031-01-01T10:30:00Z"));
        let other = only_startable(&["T-2"]);
        assert!(sent(&mut s, &run, &other, "2031-01-01T10:40:00Z"));
        assert!(!sent(&mut s, &run, &other, "2031-01-01T10:50:00Z"));
    }

    fn sends_at(s: &mut Store, run: &Run, lists: &Lists, minutes: &[i64]) -> Vec<i64> {
        let t0 = crate::clock::parse(NOW).unwrap();
        minutes
            .iter()
            .copied()
            .filter(|m| {
                let at = crate::clock::stamp(t0 + TimeDelta::minutes(*m));
                sent(s, run, lists, &at)
            })
            .collect()
    }

    #[test]
    fn fu_a06_unchanged_lists_back_off_30_min_1_h_2_h_then_every_4_h() {
        let (_dir, mut s, run) = world();
        let lists = only_startable(&["T-1"]);
        let ticks: Vec<i64> = (0..=1200).step_by(10).collect();
        assert_eq!(
            sends_at(&mut s, &run, &lists, &ticks),
            [0, 30, 90, 210, 450, 690, 930, 1170]
        );
    }

    #[test]
    fn fu_a06_a_changed_list_resets_the_back_off_to_30_min() {
        let (_dir, mut s, run) = world();
        let one = only_startable(&["T-1"]);
        let two = only_startable(&["T-1", "T-2"]);
        assert_eq!(sends_at(&mut s, &run, &one, &[0, 30, 90, 150]), [0, 30, 90]);
        assert_eq!(sends_at(&mut s, &run, &two, &[160, 180, 190]), [160, 190]);
        assert_eq!(sends_at(&mut s, &run, &one, &[200, 220, 230]), [200, 230]);
    }

    #[test]
    fn an_operator_held_task_sends_no_heartbeat_in_3_ticks_31_min_apart() {
        let (_dir, mut s, run) = world();
        let t = task(&s, &run, "dev");
        tasks::hold(s.conn(), &t, "wait for the API").unwrap();
        let t0 = crate::clock::parse(NOW).unwrap();
        for tick in 0..3 {
            let at = crate::clock::stamp(t0 + TimeDelta::minutes(31 * tick));
            let written_at = |_: &Worker| None;
            let lists = Lists::read(s.conn(), &run, &at, &written_at).unwrap();
            assert!(lists.is_empty(), "tick {tick}: {lists:?}");
            assert!(!sent(&mut s, &run, &lists, &at), "tick {tick}");
        }
    }

    #[test]
    fn an_unsent_heartbeat_is_dropped_and_does_not_count() {
        let (_dir, mut s, run) = world();
        let lists = only_startable(&["T-1"]);
        let wake = decide(s.conn(), &run, NOW, &lists).unwrap().unwrap();
        let other = Wake::new(OutboxEvent::Held, "stuck", "[horch] NOTE: stuck");
        s.immediate(|tx| outbox::write(tx, &run.run_id, &wake))
            .unwrap();
        s.immediate(|tx| outbox::write(tx, &run.run_id, &other))
            .unwrap();
        drop_unsent(s.conn(), &run).unwrap();
        let left = outbox::undelivered(s.conn(), outbox::Scope::Run(&run.run_id)).unwrap();
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0].text, "[horch] NOTE: stuck");
        assert_eq!(outbox::of_run(s.conn(), &run.run_id).unwrap(), left);
        assert_eq!(dropped(&s), [wake.text]);
        assert!(sent(&mut s, &run, &lists, "2031-01-01T10:10:00Z"));
    }

    fn dropped(s: &Store) -> Vec<String> {
        s.conn()
            .prepare("SELECT text FROM outbox WHERE dropped_at IS NOT NULL ORDER BY rowid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    #[test]
    fn a_dropped_heartbeat_does_not_delay_a_repeat_that_counts_unsent_lines() {
        let (_dir, mut s, run) = world();
        let wake = only_startable(&["T-1"]).wake(NOW);
        let due = |s: &Store| {
            let at = "2031-01-01T10:10:00Z";
            repeat_due(s.conn(), &run, &key_prefix(&run), &wake, at, false).unwrap()
        };
        s.immediate(|tx| outbox::write(tx, &run.run_id, &wake))
            .unwrap();
        assert!(!due(&s), "the waiting line counts");
        drop_unsent(s.conn(), &run).unwrap();
        assert!(due(&s), "the dropped line does not");
    }

    #[test]
    fn a_second_drop_keeps_the_time_of_the_first_and_spares_a_delivered_heartbeat() {
        let (_dir, mut s, run) = world();
        let lists = only_startable(&["T-1"]);
        assert!(sent(&mut s, &run, &lists, NOW));
        drop_unsent(s.conn(), &run).unwrap();
        assert!(dropped(&s).is_empty(), "a delivered heartbeat stays");
        let unsent = lists.wake("2031-01-01T10:40:00Z");
        s.immediate(|tx| outbox::write(tx, &run.run_id, &unsent))
            .unwrap();
        s.conn()
            .execute(
                "UPDATE outbox SET dropped_at = 'first' WHERE delivered_at IS NULL",
                [],
            )
            .unwrap();
        drop_unsent(s.conn(), &run).unwrap();
        let at: String = s
            .conn()
            .query_row(
                "SELECT dropped_at FROM outbox WHERE delivered_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(at, "first");
    }

    #[test]
    fn the_line_names_each_list_once_and_holds_at_most_600_characters() {
        let aged = |name: &str, age_s| Aged {
            name: name.into(),
            age_s,
        };
        let lists = Lists {
            stalled: vec![aged("dev-1 T-1", 720), aged("dev-2", 660)],
            startable: vec!["T-2".into()],
            landing: vec![aged("T-3", 1500)],
            operator: vec!["T-4 held".into()],
            ..Default::default()
        };
        let line = lists.line();
        assert_eq!(
            line,
            "[horch] NOTE: heartbeat: stalled dev-1 T-1 12 min, dev-2 11 min; startable T-2; landing T-3 25 min; operator T-4 held"
        );
        assert!(is_heartbeat(&line));
        assert!(!is_heartbeat("[dev-1] NOTE: heartbeat: x"));
        let many: Vec<String> = (0..300).map(|n| format!("T-{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let long = only_startable(&many).line();
        assert_eq!(long.chars().count(), MAX_CHARS);
        assert!(long.ends_with("..."));
    }

    #[test]
    fn the_setting_changes_the_period_and_0_turns_it_off() {
        assert_eq!(every(None), 600);
        assert_eq!(every(Some("60")), 60);
        assert_eq!(every(Some("x")), 600);
        assert_eq!(every(Some("-5")), 600);
        let mut checked = None;
        assert!(!due(&mut checked, every(Some("0")), NOW));
        assert_eq!(checked, None);
        assert!(!due(&mut checked, 600, AGO_9_MIN), "the period starts");
        assert!(!due(&mut checked, 600, NOW));
        assert!(due(&mut checked, 540, NOW));
    }
}
