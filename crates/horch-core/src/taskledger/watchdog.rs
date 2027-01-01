use std::collections::BTreeMap;
use std::path::Path;

use crate::clock::civil::Utc;
use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

use super::auto_spawn::{DecisionNeeded, TaskRefusal};
use super::background::{self, BackgroundProgram};
use super::evidence;
use super::finish::detach::{self, Detached};
use super::gates;
use super::idle_nudge;
use super::model::{
    EventKind, OutboxEvent, ProgressSource, RunStatus, SpawnRefusalReason, Verdict,
};
use super::orchestrator_heartbeat::{self, Lists};
use super::orchestrator_steps;
use super::outbox::Wake;
use super::run_state::{self, Observed};
use super::runs::Run;
use super::safeguard;
use super::sql_words::{self, word};
use super::store::{begin_write, optional, Store};
use super::tasks;
use super::teams;
use super::timer;
use super::util;
use super::wait_reason::{self, SpawnRefusal};
use super::wakes;
use super::workers::{self, Worker};
use crate::browser::endpoint;
use crate::browser::guard::Guard;
use crate::browser::BrowserRuntime;
use crate::exeid::ExeIdentity;
use crate::runtime::RuntimeContext;
use crate::workspace::paneshell::shell_word;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Observation {
    pub agent_alive: bool,
    pub herdr_status: Option<String>,
    pub herdr_seq: Option<i64>,
    pub transcript_bytes: Option<i64>,
    pub transcript_mtime: Option<String>,
    pub screen: Option<String>,
    pub no_answer: bool,
    pub background_programs: Vec<BackgroundProgram>,
}

pub trait Observer {
    fn observe(&self, w: &Worker) -> Observation;
}

#[derive(Debug, Clone, PartialEq)]
struct Prev {
    at: String,
    herdr_seq: Option<i64>,
    transcript_bytes: Option<i64>,
    transcript_mtime: Option<String>,
    screen_timer_s: Option<i64>,
    verdict: String,
}

fn prev(conn: &Connection, worker_id: &str) -> Result<Option<Prev>> {
    optional(conn.query_row(
        "SELECT at, herdr_seq, transcript_bytes, transcript_mtime, screen_timer_s, verdict
         FROM checks WHERE worker_id = ?1 ORDER BY check_id DESC LIMIT 1",
        [worker_id],
        |r| {
            Ok(Prev {
                at: r.get(0)?,
                herdr_seq: r.get(1)?,
                transcript_bytes: r.get(2)?,
                transcript_mtime: r.get(3)?,
                screen_timer_s: r.get(4)?,
                verdict: r.get(5)?,
            })
        },
    ))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checked {
    pub worker_id: String,
    pub role: Option<String>,
    pub task: Option<String>,
    pub verdict: String,
    pub round: i64,
    pub note: String,
    pub changed: bool,
    pub first_stall: bool,
    pub pane_id: Option<String>,
    pub nudge: bool,
    pub permission: Option<String>,
    pub notice: Option<Notice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    UsageLimit { since: String },
    NoAnswer { since: String },
    LongWait { since: String, reason: String },
    SilentFinish { since: String, pid: u32 },
    BackgroundProgram(ProgramHold),
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProgramHold {
    pub since: String,
    pub until: String,
    pub reap_at: String,
    pub programs: String,
}

pub const USAGE_LIMIT_HOLD_S: i64 = 6 * 3600;

pub const PROGRAM_HOLD_S: i64 = 6 * 3600;

pub const LONG_WAIT_S: i64 = 2 * 3600;

const SILENT_FINISH_S: i64 = 3600;

const NO_ANSWER: &str = "the pane host did not answer in time";

enum Hold {
    UsageLimit { since: String },
    NoAnswer { since: String },
    NudgeAnswer,
    BackgroundProgram(ProgramHold),
}

impl Hold {
    fn judged(&self) -> Judged {
        let note = match self {
            Hold::UsageLimit { .. } => "the pane shows a usage limit",
            Hold::NoAnswer { .. } => NO_ANSWER,
            Hold::NudgeAnswer => "the worker only answered the idle nudge",
            Hold::BackgroundProgram(_) => "a background program runs",
        };
        (Verdict::NoProgress, note.to_string(), None)
    }

    fn round(&self, w: &Worker) -> i64 {
        match self {
            Hold::UsageLimit { .. } | Hold::BackgroundProgram(_) => 0,
            Hold::NoAnswer { .. } | Hold::NudgeAnswer => w.stall_rounds,
        }
    }

    fn notice(&self) -> Option<Notice> {
        match self {
            Hold::UsageLimit { since } => Some(Notice::UsageLimit {
                since: since.clone(),
            }),
            Hold::NoAnswer { since } => Some(Notice::NoAnswer {
                since: since.clone(),
            }),
            Hold::NudgeAnswer => None,
            Hold::BackgroundProgram(hold) => Some(Notice::BackgroundProgram(hold.clone())),
        }
    }
}

const HERDR_ONLY: &str = "herdr shows working";

fn missing_signals(w: &Worker, o: &Observation, timer_s: Option<i64>) -> String {
    let mut out = Vec::new();
    match w.harness.as_deref() {
        Some(h) if timer::Agent::of_harness(h).is_none() => {
            out.push(format!("no timer format for harness {h}"))
        }
        _ if timer_s.is_none() => out.push("no running timer".to_string()),
        _ => {}
    }
    if o.transcript_bytes.is_none() {
        out.push("no transcript".to_string());
    }
    if out.is_empty() {
        String::new()
    } else {
        format!(" ({})", out.join("; "))
    }
}

fn herdr_only_streak(conn: &Connection, worker_id: &str, cap: i64) -> Result<i64> {
    let mut stmt = conn
        .prepare("SELECT note FROM checks WHERE worker_id = ?1 ORDER BY check_id DESC LIMIT ?2")?;
    let notes = stmt
        .query_map(params![worker_id, cap + 1], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(notes
        .iter()
        .take_while(|n| n.starts_with(HERDR_ONLY))
        .count() as i64)
}

fn herdr_fallback(
    conn: &Connection,
    w: &Worker,
    run: &Run,
    prev_verdict: Option<&str>,
    detail: &str,
    missing: &str,
) -> Result<(Verdict, String, Option<ProgressSource>)> {
    let cap = 2 * run.stall_rounds.max(1);
    let streak = herdr_only_streak(conn, &w.worker_id, cap)?;
    let after_herdr_suspect = streak > 0 && prev_verdict == Some(Verdict::Suspect.as_str());
    Ok(if after_herdr_suspect {
        (
            Verdict::Dead,
            format!(
                "{HERDR_ONLY}, but nothing else moved for {} checks in a row{missing}",
                streak + 1
            ),
            None,
        )
    } else if streak >= cap {
        let pane = w.pane_id.as_deref().unwrap_or("unknown");
        (
                Verdict::Suspect,
                format!(
                    "{HERDR_ONLY}, but nothing else moved for {cap} checks in a row{missing}; pane {pane}"
                ),
                None,
            )
    } else {
        (
            Verdict::ProxyCheckin,
            format!("{HERDR_ONLY}, {detail}{missing}"),
            Some(ProgressSource::HerdrState),
        )
    })
}

fn timer_agent(harness: Option<&str>) -> timer::Agent {
    harness
        .and_then(timer::Agent::of_harness)
        .unwrap_or(timer::Agent::Any)
}

pub fn check_run(
    store: &mut Store,
    run: &Run,
    observer: &dyn Observer,
    force: bool,
) -> Result<Vec<Checked>> {
    if let Err(e) = store.trim_log() {
        eprintln!("horch ledger watch: {e:#}");
    }
    check_run_at(store, run, observer, force, util::now())
}

fn check_run_at(
    store: &mut Store,
    run: &Run,
    observer: &dyn Observer,
    force: bool,
    now: String,
) -> Result<Vec<Checked>> {
    workers::of_run(store.conn(), &run.run_id)?
        .iter()
        .filter(|w| w.kind == "worker" && w.status == "working")
        .filter_map(|w| check_worker(store, run, observer, w, force, &now).transpose())
        .collect()
}

struct Look<'a> {
    w: &'a Worker,
    run: &'a Run,
    o: &'a Observation,
    now: &'a str,
    prev_verdict: Option<&'a str>,
    waits: &'a [workers::Wait],
    finish: Option<&'a RunningFinish>,
    elapsed: i64,
    timer_s: Option<i64>,
    timer_delta: Option<i64>,
    hold: Option<Hold>,
}

fn check_worker(
    store: &mut Store,
    run: &Run,
    observer: &dyn Observer,
    w: &Worker,
    force: bool,
    now: &str,
) -> Result<Option<Checked>> {
    let p = prev(store.conn(), &w.worker_id)?;
    let since = since(w, p.as_ref(), now);
    let elapsed = util::seconds_between(&since, now).unwrap_or(0);
    let interval = Interval {
        p: p.as_ref(),
        since: &since,
        now,
    };
    if safeguard::is_left_stopped(w, now) {
        let stopped = check_interval(store, run, observer, w, &interval, &|_, look, _| {
            Ok(safeguard_stop(look))
        })?;
        if stopped.is_some() {
            return Ok(stopped);
        }
    }
    if !force && elapsed < run.check_every_s {
        return Ok(None);
    }
    check_interval(store, run, observer, w, &interval, &|conn, look, s| {
        judge(conn, look, &s).map(Some)
    })
}

fn safeguard_stop(look: &Look) -> Option<Judged> {
    let is_working = look.o.herdr_status.as_deref() == Some("working");
    let may_go_on = is_working || look.o.no_answer || look.finish.is_some();
    (!may_go_on).then(|| (Verdict::Dead, safeguard::REASON.to_string(), None))
}

pub fn recheck_dead(
    store: &mut Store,
    run: &Run,
    observer: &dyn Observer,
    worker_id: &str,
) -> Result<Option<Checked>> {
    let w = workers::get(store.conn(), worker_id)?;
    let p = prev(store.conn(), worker_id)?;
    let now = util::now();
    if safeguard::is_left_stopped(&w, &now) {
        return Ok(None);
    }
    let since = just_before(&since(&w, p.as_ref(), &now));
    let interval = Interval {
        p: p.as_ref(),
        since: &since,
        now: &now,
    };
    check_interval(store, run, observer, &w, &interval, &|_, look, s| {
        let too_short_for_the_timer = Signals {
            timer_ran: false,
            ..s
        };
        let judged =
            proof(look, &too_short_for_the_timer).or_else(|| look.hold.as_ref().map(Hold::judged));
        Ok(judged.filter(|(verdict, ..)| *verdict != Verdict::Dead))
    })
}

fn just_before(stamp: &str) -> String {
    crate::clock::parse(stamp).map_or_else(
        || stamp.to_string(),
        |at| crate::clock::stamp(at - crate::clock::civil::TimeDelta::seconds(1)),
    )
}

struct Interval<'a> {
    p: Option<&'a Prev>,
    since: &'a str,
    now: &'a str,
}

type Decide<'a> = &'a dyn Fn(&Connection, &Look, Signals) -> Result<Option<Judged>>;

fn check_interval(
    store: &mut Store,
    run: &Run,
    observer: &dyn Observer,
    w: &Worker,
    interval: &Interval,
    decide: Decide,
) -> Result<Option<Checked>> {
    let Interval { p, since, now } = *interval;
    let elapsed = util::seconds_between(since, now).unwrap_or(0);
    let o = observer.observe(w);
    let waits = workers::waiting(store.conn(), &w.worker_id)?;
    let finish = running_finish(store.path(), w);
    let timer_s = timer_seconds(w, &o);
    let mut s = signals(w, &o, p, since, elapsed, run.timer_tolerance_s, timer_s);
    let hold = hold(store.conn(), w, run, &o, &s, since, now)?;
    if matches!(hold, Some(Hold::NudgeAnswer)) {
        s.transcript_moved = false;
        s.seq_moved = false;
    }
    let look = Look {
        w,
        run,
        o: &o,
        now,
        prev_verdict: p.map(|p| p.verdict.as_str()),
        waits: &waits,
        finish: finish.as_ref(),
        elapsed,
        timer_s,
        timer_delta: s.timer_delta,
        hold,
    };
    let Some((verdict, note, source)) = decide(store.conn(), &look, s)? else {
        return Ok(None);
    };
    let held = look
        .hold
        .as_ref()
        .filter(|_| verdict == Verdict::NoProgress);
    let (verdict, note, round) = match held {
        Some(hold) => (verdict, note, hold.round(w)),
        None => stall_round(store.conn(), verdict, note, w, run)?,
    };
    let task = task_short(store.conn(), w);
    let nudge = record_check(store, &look, verdict, &note, source, round)?;
    let mut c = checked(w, p, task, verdict, note, round);
    c.nudge = nudge;
    c.permission = o.screen.as_deref().and_then(permission_prompt);
    c.first_stall &= held.is_none();
    c.notice = match held {
        Some(hold) => hold.notice(),
        None => finish
            .and_then(|finish| finish.silent(now))
            .or_else(|| long_wait(&waits, now)),
    };
    Ok(Some(c))
}

struct RunningFinish {
    pid: u32,
    last_write: Option<String>,
}

impl RunningFinish {
    fn silent(self, now: &str) -> Option<Notice> {
        let since = self.last_write?;
        let silent_s = util::seconds_between(&since, now)?;
        (silent_s >= SILENT_FINISH_S).then_some(Notice::SilentFinish {
            since,
            pid: self.pid,
        })
    }
}

fn running_finish(ledger_db: &Path, w: &Worker) -> Option<RunningFinish> {
    let evidence = evidence::evidence_root(ledger_db);
    let run = detach::run_path(&evidence, w.task_id.as_deref()?, &w.worker_id);
    let Detached::Running(finish) = detach::state(&run) else {
        return None;
    };
    Some(RunningFinish {
        pid: finish.pid,
        last_write: run.parent().and_then(last_write_in),
    })
}

fn last_write_in(folder: &Path) -> Option<String> {
    std::fs::read_dir(folder)
        .ok()?
        .filter_map(|file| file.ok()?.metadata().ok()?.modified().ok())
        .max()
        .map(|at| crate::clock::stamp(at.into()))
}

fn hold(
    conn: &Connection,
    w: &Worker,
    run: &Run,
    o: &Observation,
    s: &Signals,
    since: &str,
    now: &str,
) -> Result<Option<Hold>> {
    if o.no_answer {
        let since = no_answer_since(conn, &w.worker_id)?.unwrap_or_else(|| now.to_string());
        return Ok(Some(Hold::NoAnswer { since }));
    }
    if let Some(since) = usage_limit_since(w, o, now) {
        return Ok(Some(Hold::UsageLimit {
            since: since.to_string(),
        }));
    }
    let answered = (s.transcript_moved || s.seq_moved)
        && idle_nudge::is_idle(o)
        && idle_nudge::nudged_since(conn, &w.worker_id, since)?;
    if answered {
        return Ok(Some(Hold::NudgeAnswer));
    }
    Ok(program_hold(w, run, o, now).map(Hold::BackgroundProgram))
}

fn program_hold(w: &Worker, run: &Run, o: &Observation, now: &str) -> Option<ProgramHold> {
    if o.background_programs.is_empty() {
        return None;
    }
    let since = quiet_for_less_than(PROGRAM_HOLD_S, w, now)?;
    let after = |seconds: i64| {
        let at = crate::clock::parse(since)? + crate::clock::civil::TimeDelta::seconds(seconds);
        Some(crate::clock::stamp(at))
    };
    Some(ProgramHold {
        since: since.to_string(),
        until: after(PROGRAM_HOLD_S)?,
        reap_at: after(PROGRAM_HOLD_S + run.stall_rounds * run.check_every_s)?,
        programs: background::describe(&o.background_programs, now),
    })
}

fn no_answer_since(conn: &Connection, worker_id: &str) -> Result<Option<String>> {
    Ok(conn.query_row(
        "SELECT min(at) FROM checks WHERE worker_id = ?1 AND note = ?2 AND check_id >
            (SELECT COALESCE(max(check_id), 0) FROM checks WHERE worker_id = ?1 AND note <> ?2)",
        params![worker_id, NO_ANSWER],
        |r| r.get(0),
    )?)
}

fn long_wait(waits: &[workers::Wait], now: &str) -> Option<Notice> {
    let wait = waits.iter().find(|wait| {
        wait.kind == "background"
            && util::seconds_between(&wait.started_at, now).is_some_and(|age| age >= LONG_WAIT_S)
    })?;
    Some(Notice::LongWait {
        since: wait.started_at.clone(),
        reason: wait.reason.clone(),
    })
}

fn usage_limit_since<'a>(w: &'a Worker, o: &Observation, now: &str) -> Option<&'a str> {
    quiet_for_less_than(USAGE_LIMIT_HOLD_S, w, now)
        .filter(|_| idle_nudge::usage_limited(o.screen.as_deref()))
}

fn quiet_for_less_than<'a>(limit_s: i64, w: &'a Worker, now: &str) -> Option<&'a str> {
    let since = w.last_progress_at.as_deref().or(w.claimed_at.as_deref())?;
    (util::seconds_between(since, now)? < limit_s).then_some(since)
}

fn checked(
    w: &Worker,
    p: Option<&Prev>,
    task: Option<String>,
    verdict: Verdict,
    note: String,
    round: i64,
) -> Checked {
    Checked {
        worker_id: w.worker_id.clone(),
        role: w.role.clone(),
        task,
        verdict: verdict.as_str().to_string(),
        round,
        first_stall: verdict == Verdict::NoProgress && round == 1,
        note,
        changed: p.is_none_or(|p| p.verdict != verdict.as_str()),
        pane_id: w.pane_id.clone(),
        nudge: false,
        permission: None,
        notice: None,
    }
}

const PERMISSION_QUESTIONS: [&str; 2] = [
    "Do you want to proceed?",
    "Would you like to run the following command?",
];

pub fn permission_prompt(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().map(bare).collect();
    let asked = lines
        .iter()
        .rposition(|l| PERMISSION_QUESTIONS.iter().any(|q| l.contains(q)))?;
    let after = &lines[asked + 1..];
    if !after.iter().any(|l| is_first_choice(l)) {
        return None;
    }
    let command = after
        .iter()
        .find_map(|l| l.strip_prefix("$ "))
        .or_else(|| bash_command(&lines[..asked]))
        .unwrap_or(lines[asked]);
    Some(command.trim().to_string())
}

fn bare(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || "│┃╭╮╰╯─".contains(c))
}

fn is_first_choice(line: &str) -> bool {
    line.trim_start_matches(['❯', '›', '>', ' '])
        .starts_with("1. Yes")
}

fn bash_command<'a>(before: &[&'a str]) -> Option<&'a str> {
    let header = before.iter().rposition(|l| *l == "Bash command")?;
    before[header + 1..].iter().find(|l| !l.is_empty()).copied()
}

pub fn permission_wake(c: &Checked) -> Option<Wake> {
    let command = c.permission.as_deref()?;
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    let text = format!(
        "[horch] NOTE: {who} on {} waits at a permission prompt in pane {}: {command}. \
         Answer it in the pane, or tell {who} what to do instead.",
        c.task.as_deref().unwrap_or("its task"),
        c.pane_id.as_deref().unwrap_or("(none)"),
    );
    let subject = format!("permission:{}", c.worker_id);
    Some(Wake::new(OutboxEvent::Question, subject, text).on_board(command.to_string()))
}

pub fn notice_wake(c: &Checked) -> Option<Wake> {
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    let role = shell_word(who);
    let task = c.task.as_deref().unwrap_or("its task");
    let pane = c.pane_id.as_deref().unwrap_or("(none)");
    let (kind, board, text) = match c.notice.as_ref()? {
        Notice::UsageLimit { since } => (
            "usage-limit",
            since,
            format!(
                "[horch] NOTE: {who} on {task} is at a usage limit in pane {pane}. The watchdog keeps it for {} h after its last progress ({since}). \
                 When the limit resets, tell it to continue: horch tell {role} \"[orchestrator] NOTE: Continue your task.\" \
                 To give its task to another worker now: horch ledger reap {role} \"usage limit\".",
                USAGE_LIMIT_HOLD_S / 3600
            ),
        ),
        Notice::NoAnswer { since } => (
            "no-answer",
            since,
            format!(
                "[horch] NOTE: The pane host does not answer for {who} on {task} (pane {pane}) since {since}. \
                 The watchdog does not reap {who} while its process runs. Look at the pane host."
            ),
        ),
        Notice::LongWait { since, reason } => (
            "long-wait",
            since,
            format!(
                "[horch] NOTE: {who} on {task} waits since {since}, more than {} h: {reason}. The watchdog keeps it for 24 h. \
                 Look at pane {pane}, or ask it: horch tell {role} \"[orchestrator] QUESTION: Does your command still run?\"",
                LONG_WAIT_S / 3600
            ),
        ),
        Notice::SilentFinish { since, pid } => (
            "silent-finish",
            since,
            format!(
                "[horch] NOTE: The horch ledger finish of {who} on {task} (PID {pid}) runs, but its logs did not grow since {since}, more than {} min. \
                 The watchdog stops nobody for it. Look at its steps: horch ledger steps {task}.",
                SILENT_FINISH_S / 60
            ),
        ),
        Notice::BackgroundProgram(ProgramHold {
            since,
            until,
            reap_at,
            programs,
        }) => (
            "background-program",
            since,
            format!(
                "[horch] NOTE: {who} on {task} is quiet since {since} in pane {pane}, and its background program runs: {programs}. \
                 A reap of {who} ends the program too. The watchdog keeps {who} until {until} and reaps it at about {reap_at} if nothing moves. \
                 If the program needs longer, let {who} record its wait: horch tell {role} \"[orchestrator] QUESTION: Does your program still work? If yes, run horch ledger progress with waiting: and what you wait for.\" \
                 If the program hangs: horch ledger reap {role} \"its program hangs\"."
            ),
        ),
    };
    let subject = format!("{kind}:{}", c.worker_id);
    Some(Wake::new(OutboxEvent::Held, subject, text).on_board(board.clone()))
}

fn since(w: &Worker, p: Option<&Prev>, now: &str) -> String {
    p.map(|p| p.at.clone())
        .or(w.claimed_at.clone())
        .unwrap_or_else(|| now.to_string())
}

fn timer_seconds(w: &Worker, o: &Observation) -> Option<i64> {
    o.screen
        .as_deref()
        .and_then(|s| timer::working_seconds(s, timer_agent(w.harness.as_deref())))
        .map(|s| s as i64)
}

struct Signals {
    agent_moved: bool,
    transcript_moved: bool,
    seq_moved: bool,
    timer_ran: bool,
    timer_short: bool,
    timer_delta: Option<i64>,
}

fn signals(
    w: &Worker,
    o: &Observation,
    p: Option<&Prev>,
    since: &str,
    elapsed: i64,
    tol: i64,
    timer_s: Option<i64>,
) -> Signals {
    let timer_delta = match (timer_s, p.and_then(|p| p.screen_timer_s)) {
        (Some(now_t), Some(before)) => Some(now_t - before),
        _ => None,
    };
    Signals {
        agent_moved: agent_moved(w, since),
        transcript_moved: transcript_moved(o, p, since),
        seq_moved: seq_moved(o, p),
        timer_ran: timer_ran(timer_delta, timer_s, p.is_none(), elapsed - tol),
        timer_short: timer_delta.is_some_and(|d| d < elapsed - tol),
        timer_delta,
    }
}

fn seq_moved(o: &Observation, p: Option<&Prev>) -> bool {
    matches!((o.herdr_seq, p.and_then(|p| p.herdr_seq)), (Some(a), Some(b)) if a != b)
}

fn timer_ran(delta: Option<i64>, timer_s: Option<i64>, first: bool, need: i64) -> bool {
    match (delta, timer_s) {
        (Some(d), _) => d >= need,
        (None, Some(t)) if first => t >= need,
        _ => false,
    }
}

fn agent_moved(w: &Worker, since: &str) -> bool {
    w.last_progress_at.as_deref().is_some_and(|t| t > since)
        && w.last_progress_source.as_deref() == Some(ProgressSource::Agent.as_str())
}

fn transcript_moved(o: &Observation, p: Option<&Prev>, since: &str) -> bool {
    let grew = match (&o.transcript_bytes, p.and_then(|p| p.transcript_bytes)) {
        (Some(b), Some(before)) => *b > before,
        _ => false,
    };
    grew || o
        .transcript_mtime
        .as_deref()
        .is_some_and(|m| m > since && p.is_none_or(|p| p.transcript_mtime.as_deref() != Some(m)))
}

type Judged = (Verdict, String, Option<ProgressSource>);

fn judge(conn: &Connection, look: &Look, s: &Signals) -> Result<Judged> {
    match proof(look, s) {
        Some(judged) => Ok(judged),
        None => match &look.hold {
            Some(Hold::BackgroundProgram(_)) | None => quiet(conn, look, s),
            Some(hold) => Ok(hold.judged()),
        },
    }
}

fn quiet(conn: &Connection, look: &Look, s: &Signals) -> Result<Judged> {
    let (verdict, note, source) = stalled(conn, look, s)?;
    let programs = &look.o.background_programs;
    if source.is_some() || programs.is_empty() {
        return Ok((verdict, note, source));
    }
    let verdict = match look.hold {
        Some(_) => Verdict::NoProgress,
        None => verdict,
    };
    let programs = background::describe(programs, look.now);
    let note = format!("{note}; a reap ends its background program: {programs}");
    Ok((verdict, note, None))
}

fn proof(look: &Look, s: &Signals) -> Option<Judged> {
    Some(if !look.o.agent_alive {
        (Verdict::Dead, "the agent process is gone".to_string(), None)
    } else if !look.waits.is_empty() {
        (Verdict::Progress, waiting_note(look.waits), None)
    } else if let Some(finish) = look.finish {
        (
            Verdict::Progress,
            format!("horch ledger finish runs (PID {})", finish.pid),
            None,
        )
    } else if s.agent_moved {
        (
            Verdict::Progress,
            "the agent recorded progress".to_string(),
            None,
        )
    } else if s.transcript_moved {
        (
            Verdict::ProxyCheckin,
            "the transcript grew".to_string(),
            Some(ProgressSource::Transcript),
        )
    } else if s.seq_moved {
        (
            Verdict::ProxyCheckin,
            "herdr's state changed".to_string(),
            Some(ProgressSource::HerdrState),
        )
    } else if s.timer_ran {
        (
            Verdict::ProxyCheckin,
            format!(
                "the working timer ran the whole interval ({}s)",
                look.timer_s.unwrap_or(0)
            ),
            Some(ProgressSource::ScreenTimer),
        )
    } else {
        return None;
    })
}

fn waiting_note(waits: &[workers::Wait]) -> String {
    let reasons: Vec<&str> = waits.iter().map(|w| w.reason.as_str()).collect();
    format!("waiting: {}", reasons.join("; "))
}

fn stalled(conn: &Connection, look: &Look, s: &Signals) -> Result<Judged> {
    let herdr_working = look.o.herdr_status.as_deref() == Some("working");
    let delta = look.timer_delta.unwrap_or(0);
    let missing = missing_signals(look.w, look.o, look.timer_s);
    let fallback = |detail: String| {
        herdr_fallback(conn, look.w, look.run, look.prev_verdict, &detail, &missing)
    };
    if s.timer_short && herdr_working {
        return fallback(format!("but the timer moved {delta}s in {}s", look.elapsed));
    }
    if s.timer_short {
        return Ok((
            Verdict::NoProgress,
            format!(
                "suspect: the timer moved {delta}s in {}s (it stopped about {}s ago), herdr shows {}",
                look.elapsed,
                look.elapsed - delta,
                look.o.herdr_status.as_deref().unwrap_or("unknown")
            ),
            None,
        ));
    }
    if herdr_working {
        return fallback(format!("and nothing else moved in {}s", look.elapsed));
    }
    Ok((
        Verdict::NoProgress,
        format!(
            "no ledger call, no transcript growth, no state change, no running timer in {}s{missing}",
            look.elapsed
        ),
        None,
    ))
}

fn stall_round(
    conn: &Connection,
    verdict: Verdict,
    note: String,
    w: &Worker,
    run: &Run,
) -> Result<(Verdict, String, i64)> {
    let round = match verdict {
        Verdict::NoProgress => workers::get(conn, &w.worker_id)?.stall_rounds + 1,
        Verdict::Dead => w.stall_rounds,
        _ => 0,
    };
    if verdict == Verdict::NoProgress && round >= run.stall_rounds {
        let note = format!("{note}; {round} checks in a row without progress");
        return Ok((Verdict::Dead, note, w.stall_rounds + 1));
    }
    Ok((verdict, note, round))
}

fn task_short(conn: &Connection, w: &Worker) -> Option<String> {
    let task = w.task_id.as_ref()?;
    super::tasks::get(conn, task).ok().map(|t| t.short())
}

fn record_check(
    store: &mut Store,
    look: &Look,
    verdict: Verdict,
    note: &str,
    source: Option<ProgressSource>,
    round: i64,
) -> Result<bool> {
    store.immediate(|tx| {
        insert_check(tx, look, verdict, note, round)?;
        update_worker(tx, &look.w.worker_id, verdict, note, source, round)?;
        let idle = idle_nudge::Idle {
            w: look.w,
            run: look.run,
            o: look.o,
            waiting: !look.waits.is_empty() || look.finish.is_some(),
            verdict,
            now: look.now,
        };
        idle_nudge::nudge_due(tx, &idle)
    })
}

fn insert_check(
    tx: &Connection,
    look: &Look,
    verdict: Verdict,
    note: &str,
    round: i64,
) -> Result<()> {
    let (w, o) = (look.w, look.o);
    let checkin_age = w
        .last_checkin_at
        .as_deref()
        .and_then(|t| util::seconds_between(t, look.now));
    tx.execute(
        "INSERT INTO checks (worker_id, at, elapsed_s, checkin_age_s, pid_alive, herdr_status,
            herdr_seq, transcript_bytes, transcript_mtime, screen_timer_s, timer_delta_s,
            verdict, round, note)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            w.worker_id,
            look.now,
            look.elapsed,
            checkin_age,
            o.agent_alive as i64,
            o.herdr_status,
            o.herdr_seq,
            o.transcript_bytes,
            o.transcript_mtime,
            look.timer_s,
            look.timer_delta,
            verdict.as_str(),
            round,
            note
        ],
    )?;
    Ok(())
}

fn update_worker(
    tx: &Connection,
    worker_id: &str,
    verdict: Verdict,
    note: &str,
    source: Option<ProgressSource>,
    round: i64,
) -> Result<()> {
    if matches!(verdict, Verdict::NoProgress | Verdict::Dead) {
        tx.execute(
            "UPDATE workers SET stall_rounds = ?2 WHERE worker_id = ?1",
            params![worker_id, round],
        )?;
    }
    if let Some(src) = source {
        workers::progress(
            tx,
            worker_id,
            src,
            EventKind::Verdict,
            &format!("Proxy checkin: {note}."),
        )?;
    } else if verdict == Verdict::Progress {
        tx.execute(
            "UPDATE workers SET stall_rounds = 0 WHERE worker_id = ?1",
            [worker_id],
        )?;
    }
    Ok(())
}

pub fn lock(dir: &std::path::Path, run_id: &str) -> Result<Option<crate::fsx::DirLockGuard>> {
    match crate::fsx::DirLock::acquire(
        dir,
        &format!("watchdog-{run_id}"),
        std::time::Duration::from_secs(365 * 24 * 3600),
        std::time::Duration::ZERO,
    ) {
        Ok(g) => Ok(Some(g)),
        Err(crate::fsx::FsxError::LockTimeout { .. }) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

const EXE_FILE: &str = "exe";

const EXE_RECORD_GRACE_S: i64 = 10;

pub fn record_exe(guard: &crate::fsx::DirLockGuard, exe: Option<&ExeIdentity>) -> Result<()> {
    if let Some(exe) = exe {
        crate::fsx::write_atomic(
            &guard.path().join(EXE_FILE),
            &serde_json::to_vec(exe)?,
            crate::fsx::PRIVATE_FILE,
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq)]
pub struct LockHolder {
    pub pid: u32,
    pub started: Option<u64>,
    pub exe: Option<ExeIdentity>,
    pub recent: bool,
}

impl LockHolder {
    fn unrecorded(&self) -> bool {
        self.exe.is_none() && !self.recent
    }

    pub fn runs_other_binary(&self, current: Option<&ExeIdentity>) -> bool {
        current.is_some_and(|want| match &self.exe {
            Some(exe) => exe != want,
            None => self.unrecorded(),
        })
    }

    pub fn binary_replaced(&self) -> bool {
        match &self.exe {
            Some(exe) => {
                crate::exeid::exe_identity(std::path::Path::new(&exe.path)).as_ref() != Some(exe)
            }
            None => self.unrecorded(),
        }
    }

    #[cfg(unix)]
    pub fn stop(&self, wait: std::time::Duration) -> Result<()> {
        let Some(started) = self.started else {
            anyhow::bail!(
                "watchdog PID {} recorded no start time, so horch cannot prove it is the watchdog",
                self.pid
            );
        };
        if !crate::procid::signal_same(self.pid, started, libc::SIGTERM) {
            anyhow::bail!(
                "watchdog PID {} no longer runs with its recorded start time; nothing was signalled",
                self.pid
            );
        }
        let until = std::time::Instant::now() + wait;
        while std::time::Instant::now() < until {
            if !crate::procid::alive(self.pid, Some(started)) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        anyhow::bail!(
            "watchdog PID {} did not stop within {}s of SIGTERM",
            self.pid,
            wait.as_secs()
        )
    }

    #[cfg(not(unix))]
    pub fn stop(&self, _wait: std::time::Duration) -> Result<()> {
        anyhow::bail!(
            "watchdog PID {} runs another binary; stop it by hand on this platform",
            self.pid
        )
    }
}

pub fn holder(dir: &std::path::Path, run_id: &str) -> Option<LockHolder> {
    let lock = dir.join(format!("watchdog-{run_id}.lock"));
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(lock.join("owner")).ok()?).ok()?;
    let pid = u32::try_from(v["pid"].as_u64()?).ok()?;
    let started = v["started"].as_u64();
    if !crate::procid::alive(pid, started) {
        return None;
    }
    let exe = std::fs::read(lock.join(EXE_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let recent = v["acquired_at"]
        .as_str()
        .and_then(crate::clock::parse)
        .is_some_and(|t| (Utc::now() - t).num_seconds() < EXE_RECORD_GRACE_S);
    Some(LockHolder {
        pid,
        started,
        exe,
        recent,
    })
}

pub fn checkin(conn: &Connection, run_id: &str, pid: u32, started: Option<u64>) -> Result<()> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| crate::exeid::exe_identity(&p))
        .and_then(|e| serde_json::to_string(&e).ok());
    conn.execute(
        "UPDATE runs SET watchdog_pid = ?2, watchdog_started = ?3, watchdog_checkin_at = ?4,
            watchdog_version = ?5, watchdog_exe = ?6
         WHERE run_id = ?1",
        params![
            run_id,
            pid as i64,
            started.map(|s| s as i64),
            util::now(),
            env!("CARGO_PKG_VERSION"),
            exe
        ],
    )?;
    Ok(())
}

pub fn record_start(conn: &Connection, run_id: &str, pid: u32, started: Option<u64>) -> Result<()> {
    conn.execute(
        "UPDATE runs SET watchdog_pid = ?2, watchdog_started = ?3 WHERE run_id = ?1",
        params![run_id, pid as i64, started.map(|s| s as i64)],
    )?;
    Ok(())
}

pub fn active_runs(conn: &Connection) -> Result<Vec<Run>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT run_id FROM runs WHERE status = {active}",
        active = word(RunStatus::Active)
    ))?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.iter().map(|id| super::runs::get(conn, id)).collect()
}

pub fn needs_restart(conn: &Connection, run: &Run) -> Result<bool> {
    let running: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM tasks WHERE run_id = ?1 AND status IN ({in_flight})",
            in_flight = sql_words::list(sql_words::TASKS_IN_FLIGHT)
        ),
        [&run.run_id],
        |r| r.get(0),
    )?;
    let alive = run
        .watchdog_pid
        .is_some_and(|p| crate::procid::alive(p as u32, run.watchdog_started.map(|s| s as u64)));
    if waits_for_a_spawn(conn, run)?
        || !gates::pending(conn, run)?.is_empty()
        || !orchestrator_steps::open(conn, run)?.is_empty()
        || !teams::ready(conn, run)?.is_empty()
    {
        return Ok(!alive);
    }
    if running == 0 {
        return Ok(false);
    }
    let stale = match &run.watchdog_checkin_at {
        None => true,
        Some(t) => {
            util::seconds_between(t, &util::now()).is_none_or(|age| age > 2 * run.check_every_s)
        }
    };
    Ok(stale && !alive)
}

fn waits_for_a_spawn(conn: &Connection, run: &Run) -> Result<bool> {
    Ok(run.workspace_id.is_some()
        && !run.auto_spawn_paused
        && !tasks::startable(conn, &run.run_id)?.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnDemand {
    paused: bool,
    startable: Vec<(String, Option<String>)>,
}

pub fn spawn_demand(conn: &Connection, run_id: &str) -> Result<SpawnDemand> {
    Ok(SpawnDemand {
        paused: super::runs::get(conn, run_id)?.auto_spawn_paused,
        startable: tasks::startable(conn, run_id)?
            .into_iter()
            .map(|t| (t.task_id, t.claimable_by))
            .collect(),
    })
}

const FINISH_SPAWNS_REVIEWERS_S: i64 = 60;

pub fn finish_spawns_reviewers(conn: &Connection, run: &Run, now: &str) -> Result<bool> {
    let tasks = tasks::of_run(conn, &run.run_id)?;
    let workers = workers::of_run(conn, &run.run_id)?;
    let workers_for = |task: &tasks::Task| {
        workers
            .iter()
            .filter(|w| w.target_task_id.as_ref() == Some(&task.task_id))
            .collect::<Vec<_>>()
    };
    let last_spawn_of_round = |review: &tasks::Task| {
        tasks
            .iter()
            .filter(|t| t.is_review() && t.parent_task_id == review.parent_task_id)
            .flat_map(workers_for)
            .filter_map(|w| w.spawned_at.clone())
            .fold(review.created_at.clone(), Ord::max)
    };
    Ok(tasks::startable(conn, &run.run_id)?
        .iter()
        .filter(|t| t.is_review() && workers_for(t).is_empty())
        .filter_map(|review| util::seconds_between(&last_spawn_of_round(review), now))
        .any(|age| age < FINISH_SPAWNS_REVIEWERS_S))
}

pub fn decision_wakes(conn: &Connection, decisions: &[DecisionNeeded]) -> Result<Vec<Wake>> {
    decisions
        .iter()
        .map(|decision| {
            let (task_id, text) = match decision {
                DecisionNeeded::MoveToFallback {
                    task_id,
                    task,
                    fallback_persona,
                } => (
                    task_id,
                    format!(
                        "[horch] NOTE: {task} gets no worker: the pools of its persona are exhausted. \
                         Let {fallback_persona} claim it with horch ledger fallback {task} \"<reason>\", \
                         or leave it queued until a pool resets."
                    ),
                ),
                DecisionNeeded::RepeatedLaunchFailure {
                    task_id,
                    task,
                    reason,
                } => (
                    task_id,
                    format!(
                        "[horch] NOTE: {task} gets no worker: horch stopped its launch tries: {reason}. \
                         Fix the cause and run horch ledger auto-spawn resume. \
                         Or move the task to its fallback with horch ledger fallback {task} \"<reason>\", \
                         or drop it with horch ledger cancel {task} \"<reason>\"."
                    ),
                ),
            };
            let wake = Wake::new(OutboxEvent::Held, format!("auto-spawn:{task_id}"), text);
            Ok(wake.on_board(refusal_streak(conn, task_id)?))
        })
        .collect()
}

fn refusal_streak(conn: &Connection, task_id: &str) -> Result<String> {
    let first: Option<i64> = conn.query_row(
        &format!(
            "SELECT max(event_id) FROM events WHERE task_id = ?1 AND kind = {refused}",
            refused = word(EventKind::AutoSpawnRefused)
        ),
        [task_id],
        |r| r.get(0),
    )?;
    Ok(first.map_or_else(String::new, |id| id.to_string()))
}

pub fn reconcile_spans(
    conn: &Connection,
    run_id: &str,
    refusals: &[TaskRefusal],
    observed: &Observed<'_>,
) -> Result<()> {
    let tx = begin_write(conn)?;
    let now = util::now();
    let mut waits = wait_reason::load(&tx, run_id, refusals_by_task(refusals), &now)?;
    if super::runs::get(&tx, run_id)?.status != RunStatus::Active.as_str() {
        waits.tasks.clear();
    }
    wait_reason::reconcile(&tx, run_id, &waits, &now)?;
    let state = run_state::load(&tx, run_id, waits, observed, &now)?;
    run_state::reconcile(&tx, run_id, &state, &now)?;
    tx.commit()?;
    Ok(())
}

fn refusals_by_task(refusals: &[TaskRefusal]) -> BTreeMap<String, Vec<SpawnRefusal>> {
    let mut by_task: BTreeMap<String, Vec<SpawnRefusal>> = BTreeMap::new();
    let measured = refusals
        .iter()
        .filter(|r| r.reason != SpawnRefusalReason::AutoSpawnPaused);
    for refusal in measured {
        by_task
            .entry(refusal.task_id.clone())
            .or_default()
            .push(SpawnRefusal {
                reason: refusal.reason,
                cause_ref: Some(refusal.cause_ref.clone()),
            });
    }
    by_task
}

pub const RECONCILE_S: u64 = 30;

pub const REWAKE_AFTER_S: i64 = 120;

pub const UNCLAIMED_AFTER_S: i64 = 180;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sighting {
    board: String,
    since: String,
    heartbeat_checked: Option<String>,
}

impl Sighting {
    fn of(board: String, since: String, seen: Option<&Sighting>) -> Sighting {
        Sighting {
            board,
            since,
            heartbeat_checked: seen.and_then(|s| s.heartbeat_checked.clone()),
        }
    }
}

pub fn heartbeat(
    conn: &Connection,
    run: &Run,
    now: &str,
    setting: Option<&str>,
    pane_status: &dyn Fn(&str) -> Option<String>,
    seen: &mut Option<Sighting>,
) -> Result<Option<Wake>> {
    let checked = &mut seen.get_or_insert_default().heartbeat_checked;
    let every_s = orchestrator_heartbeat::every(setting);
    if !orchestrator_heartbeat::due(checked, every_s, now)
        || orchestrator_heartbeat::orchestrator_works(conn, run, pane_status)?
    {
        return Ok(None);
    }
    *checked = Some(now.to_string());
    let written_at = orchestrator_heartbeat::transcript_written_at;
    let lists = Lists::read(conn, run, now, &written_at)?;
    orchestrator_heartbeat::decide(conn, run, now, &lists)
}

pub fn startable_rewake(
    conn: &Connection,
    run: &Run,
    now: &str,
    seen: &mut Option<Sighting>,
) -> Result<Option<Wake>> {
    let Some(set) = ReadySet::for_orchestrator(conn, run)? else {
        *seen = seen
            .take()
            .filter(|s| s.heartbeat_checked.is_some())
            .map(|s| Sighting::of(String::new(), String::new(), Some(&s)));
        return Ok(None);
    };
    let wake = set.wake(
        now,
        format!(
            "[horch] NOTE: Tasks can start, and no worker is on its way to them for {REWAKE_AFTER_S} s: {}. Spawn: {}.",
            set.ready.join(", "),
            set.spawn.join(", ")
        ),
    );
    let state = set.fingerprint();
    if seen.as_ref().is_none_or(|s| s.board != state) {
        *seen = Some(Sighting::of(state, now.to_string(), seen.as_ref()));
    }
    let since = seen.as_ref().map(|s| s.since.as_str()).unwrap_or_default();
    if util::seconds_between(since, now).is_none_or(|age| age < REWAKE_AFTER_S) {
        return Ok(None);
    }
    let due =
        orchestrator_heartbeat::repeat_due(conn, run, &can_start_prefix(run), &wake, now, false)?;
    Ok(due.then_some(wake))
}

pub fn startable_nudge(conn: &Connection, run: &Run, now: &str) -> Result<Option<Wake>> {
    let Some(set) = ReadySet::for_orchestrator(conn, run)? else {
        return Ok(None);
    };
    let wake = set.wake(now, format!("[horch] {}", set.line()));
    let due =
        orchestrator_heartbeat::repeat_due(conn, run, &can_start_prefix(run), &wake, now, false)?;
    Ok(due.then_some(wake))
}

const CAN_START: &str = "can-start:";

fn can_start_prefix(run: &Run) -> String {
    format!(
        "{}:{}:{CAN_START}",
        run.run_id,
        OutboxEvent::Startable.as_str()
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadySet {
    pub ready: Vec<String>,
    pub spawn: Vec<String>,
}

impl ReadySet {
    fn for_orchestrator(conn: &Connection, run: &Run) -> Result<Option<ReadySet>> {
        if !run.auto_spawn_paused {
            return Ok(None);
        }
        Ok(Some(ReadySet::now(conn, run)?).filter(|set| !set.spawn.is_empty()))
    }

    pub fn now(conn: &Connection, run: &Run) -> Result<ReadySet> {
        Ok(ReadySet {
            ready: tasks::startable(conn, &run.run_id)?
                .iter()
                .map(tasks::Task::short)
                .collect(),
            spawn: tasks::plan_workers(conn, &run.run_id)?
                .iter()
                .filter(|p| p.spawn > 0)
                .map(spawn_line)
                .collect(),
        })
    }

    pub fn line(&self) -> String {
        let mut line = format!("NOTE: Tasks can start: {}.", self.ready.join(", "));
        if !self.spawn.is_empty() {
            line.push_str(&format!(" Spawn: {}.", self.spawn.join(", ")));
        }
        line
    }

    fn fingerprint(&self) -> String {
        format!("{:?}", (&self.ready, &self.spawn))
    }

    fn wake(&self, at: &str, text: String) -> Wake {
        Wake::new(OutboxEvent::Startable, format!("{CAN_START}{at}"), text)
            .on_board(self.fingerprint())
    }
}

fn spawn_line(p: &tasks::PersonaPlan) -> String {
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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unclaimed {
    pub worker: Worker,
    pub waited_s: i64,
}

pub fn unclaimed_spawns(conn: &Connection, run: &Run, now: &str) -> Result<Vec<Unclaimed>> {
    let mut out = Vec::new();
    for w in workers::of_run(conn, &run.run_id)? {
        if w.kind != "worker"
            || !matches!(w.status.as_str(), "spawning" | "starting" | "claiming")
            || workers::is_stale(&w, run.heartbeat_stale_s, now)
        {
            continue;
        }
        let waited_s = w
            .spawned_at
            .as_deref()
            .or(w.started_at.as_deref())
            .and_then(|t| util::seconds_between(t, now))
            .unwrap_or(0);
        if waited_s < UNCLAIMED_AFTER_S || workers::no_claim_flagged(conn, &w.worker_id)? {
            continue;
        }
        out.push(Unclaimed {
            worker: w,
            waited_s,
        });
    }
    Ok(out)
}

pub fn flag_unclaimed(
    conn: &Connection,
    run: &Run,
    u: &Unclaimed,
    herdr_status: Option<&str>,
) -> Result<Option<Wake>> {
    let w = &u.worker;
    if workers::no_claim_flagged(conn, &w.worker_id)? {
        return Ok(None);
    }
    let note = format!("{} has not claimed a task in {}s", w.label(), u.waited_s);
    util::event(
        conn,
        &util::About {
            run: Some(&run.run_id),
            task: None,
            worker: Some(&w.worker_id),
        },
        super::model::Actor::Watchdog,
        EventKind::Verdict,
        &format!("{} {note}.", workers::NO_CLAIM),
    )?;
    let text = format!(
        "[horch] NOTE: {note}. Look at its pane {} (herdr status {}): it may wait at a login, trust or quota prompt.",
        w.pane_id.as_deref().unwrap_or("(none)"),
        herdr_status.unwrap_or("unknown")
    );
    Ok(Some(Wake::new(
        OutboxEvent::UnclaimedSpawn,
        format!("asked:{}", w.worker_id),
        text,
    )))
}

pub const REVIEWS_IN_AFTER_S: i64 = 60;

pub fn stalled_blockers(conn: &Connection, run: &Run) -> Result<Vec<tasks::Task>> {
    let mut out = Vec::new();
    for t in tasks::of_run(conn, &run.run_id)? {
        let blocker = t.status == super::model::TaskStatus::Cancelled.as_str() || t.is_parked();
        if blocker && !tasks::dependents(conn, &t.task_id)?.is_empty() {
            out.push(t);
        }
    }
    Ok(out)
}

pub fn blocker_state(t: &tasks::Task) -> String {
    if t.is_parked() {
        format!("parked:{}", t.attempts)
    } else {
        format!(
            "{}:{}",
            t.status,
            t.finished_at.as_deref().unwrap_or_default()
        )
    }
}

pub fn attempt_held(conn: &Connection, run: &Run) -> Result<Vec<tasks::Task>> {
    Ok(tasks::of_run(conn, &run.run_id)?
        .into_iter()
        .filter(|t| {
            t.status == super::model::TaskStatus::Queued.as_str()
                && t.held_reason.is_some()
                && !t.is_parked()
                && !t.is_operator_hold()
                && !t.is_gate_hold()
        })
        .collect())
}

pub const GATE_READY: &str = "gate-ready";

pub fn gate_wakes(conn: &Connection, run: &Run) -> Result<Vec<Wake>> {
    let with_default = gates::held(conn, run)?;
    let mut out = Vec::new();
    for t in tasks::of_run(conn, &run.run_id)? {
        let Some(question) = t.gate_question() else {
            continue;
        };
        let done = super::model::TaskStatus::Done.as_str();
        if tasks::blockers(conn, &t.task_id)?
            .iter()
            .any(|b| b.status != done)
        {
            continue;
        }
        let gate = with_default.iter().find(|g| g.task.task_id == t.task_id);
        if gate.is_none_or(|g| g.ready_at.is_some()) {
            out.push(wakes::gate_question(&t, question, gate));
        }
    }
    Ok(out)
}

pub fn held_state(t: &tasks::Task) -> String {
    format!("held:{}", t.attempts)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReviewsIn {
    pub parent: tasks::Task,
    pub author: Worker,
}

pub fn reviews_waiting(conn: &Connection, run: &Run, now: &str) -> Result<Vec<ReviewsIn>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT t.task_id, t.current_worker_id, max(r.finished_at)
           FROM tasks t
           JOIN task_steps s ON s.task_id = t.task_id AND s.worker_id = t.current_worker_id
           JOIN tasks r ON r.parent_task_id = t.task_id AND r.kind = 'review'
          WHERE t.run_id = ?1 AND t.status IN ({in_flight})
            AND s.name IN ({sweeps}) AND s.status = {running}
          GROUP BY t.task_id, t.current_worker_id
         HAVING sum(r.status NOT IN ({ended})) = 0",
        in_flight = sql_words::list(sql_words::TASKS_IN_FLIGHT),
        sweeps = sql_words::list(&[
            super::model::StepName::CodeSweep,
            super::model::StepName::CommentSweep,
        ]),
        running = word(super::model::StepStatus::Running),
        ended = sql_words::list(sql_words::TASKS_ENDED),
    ))?;
    let rows = stmt
        .query_map([&run.run_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = Vec::new();
    for (task_id, worker_id, last) in rows {
        let settled = last
            .as_deref()
            .and_then(|t| util::seconds_between(t, now))
            .is_some_and(|age| age >= REVIEWS_IN_AFTER_S);
        let author = workers::get(conn, &worker_id)?;
        if settled && author.status().is_ok_and(|s| s.is_live()) {
            out.push(ReviewsIn {
                parent: tasks::get(conn, &task_id)?,
                author,
            });
        }
    }
    Ok(out)
}

pub fn review_round(conn: &Connection, parent_id: &str) -> Result<String> {
    Ok(conn.query_row(
        "SELECT coalesce(group_concat(task_id, ','), '') FROM (
           SELECT task_id FROM tasks WHERE parent_task_id = ?1 AND kind = 'review'
            ORDER BY task_id)",
        [parent_id],
        |r| r.get(0),
    )?)
}

pub fn browser_pass(
    ctx: &RuntimeContext,
    runtime: &dyn BrowserRuntime,
    guard: &mut Guard,
) -> Option<Wake> {
    if let Err(e) = endpoint::adopt(ctx, runtime) {
        eprintln!("horch ledger watch: adopting the shared Chrome failed: {e:#}");
    }
    let found = endpoint::fleet_chromes(ctx, runtime)?;
    let text = guard.observe(&found, ctx.settings.browser.guard_limit)?;
    let subject = format!("browser-guard:{}", util::new_id());
    Some(Wake::new(OutboxEvent::Held, subject, text))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    use super::*;
    use crate::clock::civil::TimeDelta;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::{self, NewTask};
    use crate::taskledger::workers::NewWorker;

    struct Script(RefCell<Vec<Observation>>);
    impl Observer for Script {
        fn observe(&self, _: &Worker) -> Observation {
            self.0.borrow_mut().remove(0)
        }
    }

    fn setup() -> (tempfile::TempDir, Store, Run, String) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let (run, w) = s
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "s".into(),
                        ..Default::default()
                    },
                )?;
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("a", "a.md", "codex-terra"),
                    Actor::Orchestrator,
                )?;
                let w = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "codex-terra".into(),
                        harness: Some("codex".into()),
                        ..Default::default()
                    },
                )?;
                workers::supervisor_started(tx, &w, 1, Some(1))?;
                workers::agent_started(tx, &w, 2, Some(2))?;
                tasks::claim(tx, &w)?;
                Ok((run, w))
            })
            .unwrap();
        (dir, s, run, w)
    }

    #[test]
    fn a_pass_of_the_watchdog_empties_a_large_log() {
        let (dir, mut s, run, _) = setup();
        s.conn()
            .execute(
                "INSERT INTO projects VALUES ('large', hex(zeroblob(?1)), 'now')",
                [crate::taskledger::store::LOG_LIMIT],
            )
            .unwrap();
        let log = dir.path().join("l.sqlite3-wal");
        let len = || std::fs::metadata(&log).unwrap().len();
        assert!(len() > crate::taskledger::store::LOG_LIMIT);
        check_run(&mut s, &run, &Script(RefCell::new(Vec::new())), false).unwrap();
        assert_eq!(len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn the_commands_of_a_notice_quote_the_role() {
        const WORD: &str = "'a $(b) `c` d'\\''e'";
        let (_dir, mut s, run, w) = setup();
        let mut checked = one_check(&mut s, &run, &w, live(screen(1), "working"));
        checked.role = Some("a $(b) `c` d'e".into());
        let mut text = |notice: Notice| {
            checked.notice = Some(notice);
            notice_wake(&checked).unwrap().text
        };
        let since = "2031-01-01T10:00:00Z".to_string();
        let limit = text(Notice::UsageLimit {
            since: since.clone(),
        });
        assert!(limit.contains(&format!("horch tell {WORD} \"")), "{limit}");
        assert!(limit.contains(&format!("horch ledger reap {WORD} \"")));
        let reason = "a check".to_string();
        let wait = text(Notice::LongWait { since, reason });
        assert!(wait.contains(&format!("horch tell {WORD} \"")), "{wait}");
    }

    fn screen(mins: u64) -> Option<String> {
        Some(format!("• Working ({mins}m 00s • esc to interrupt)\n"))
    }

    fn live(timer: Option<String>, status: &str) -> Observation {
        Observation {
            agent_alive: true,
            herdr_status: Some(status.into()),
            screen: timer,
            ..Default::default()
        }
    }

    fn pass_time(s: &Store, w: &str, secs: i64) -> String {
        let now: String = s
            .conn()
            .query_row(
                "SELECT max(t) FROM (SELECT claimed_at AS t FROM workers WHERE worker_id = ?1
                 UNION ALL SELECT at FROM checks WHERE worker_id = ?1)",
                [w],
                |row| row.get(0),
            )
            .unwrap();
        let t = |col: &str| {
            format!(
            "UPDATE {col} SET at = strftime('%Y-%m-%dT%H:%M:%SZ', at, '-{secs} seconds') WHERE worker_id = ?1"
        )
        };
        s.conn().execute(&t("checks"), [w]).unwrap();
        s.conn()
            .execute(
                &format!("UPDATE workers SET claimed_at = strftime('%Y-%m-%dT%H:%M:%SZ', claimed_at, '-{secs} seconds'), last_progress_at = strftime('%Y-%m-%dT%H:%M:%SZ', last_progress_at, '-{secs} seconds') WHERE worker_id = ?1"),
                [w],
            )
            .unwrap();
        now
    }

    #[test]
    fn a_timer_that_ran_the_whole_interval_is_a_proxy_checkin() {
        let (_d, mut s, run, w) = setup();
        let now = pass_time(&s, &w, 600);
        let obs = Script(RefCell::new(vec![
            live(screen(10), "working"),
            live(screen(20), "working"),
        ]));
        let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
        assert_eq!(r[0].verdict, "proxy_checkin", "{r:?}");
        let now = pass_time(&s, &w, 600);
        let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
        assert_eq!(r[0].verdict, "proxy_checkin", "{r:?}");
        assert_eq!(workers::get(s.conn(), &w).unwrap().stall_rounds, 0);
    }

    #[test]
    fn a_timer_that_ran_less_than_the_clock_and_an_idle_pane_is_no_progress() {
        let (_d, mut s, run, w) = setup();
        let now = pass_time(&s, &w, 600);
        let obs = Script(RefCell::new(vec![
            live(screen(10), "working"),
            live(screen(15), "idle"),
        ]));
        check_run_at(&mut s, &run, &obs, false, now).unwrap();
        let now = pass_time(&s, &w, 600);
        let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
        assert_eq!(r[0].verdict, "no_progress", "{r:?}");
        assert!(
            r[0].note.contains("stopped about 300s ago"),
            "{}",
            r[0].note
        );
        assert!(r[0].first_stall);
    }

    #[test]
    fn a_gone_process_is_dead_at_once() {
        let (_d, mut s, run, w) = setup();
        let now = pass_time(&s, &w, 600);
        let obs = Script(RefCell::new(vec![Observation::default()]));
        let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
        assert_eq!(r[0].verdict, "dead");
    }

    #[test]
    fn three_stalled_checks_are_dead_and_progress_resets_the_count() {
        let (_d, mut s, run, w) = setup();
        let idle = || live(None, "idle");
        let obs = Script(RefCell::new(vec![idle(), idle(), idle(), idle(), idle()]));
        for want in ["no_progress", "no_progress"] {
            let now = pass_time(&s, &w, 600);
            assert_eq!(
                check_run_at(&mut s, &run, &obs, false, now).unwrap()[0].verdict,
                want
            );
        }
        s.immediate(|tx| {
            workers::progress(tx, &w, ProgressSource::Agent, EventKind::Progress, "x")
        })
        .unwrap();
        let now = pass_time(&s, &w, 600);
        s.conn().execute("UPDATE workers SET last_progress_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-10 seconds') WHERE worker_id = ?1", [&w]).unwrap();
        let obs2 = Script(RefCell::new(vec![idle()]));
        assert_eq!(
            check_run_at(&mut s, &run, &obs2, false, now).unwrap()[0].verdict,
            "progress"
        );
        for want in ["no_progress", "no_progress", "dead"] {
            let now = pass_time(&s, &w, 600);
            assert_eq!(
                check_run_at(&mut s, &run, &obs, false, now).unwrap()[0].verdict,
                want
            );
        }
    }

    #[test]
    fn herdr_working_with_no_timer_and_no_transcript_is_a_proxy_checkin() {
        let (_d, mut s, run, w) = setup();
        let busy = || live(None, "working");
        let obs = Script(RefCell::new(vec![busy(), busy(), busy()]));
        for _ in 0..3 {
            let now = pass_time(&s, &w, 600);
            let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
            assert_eq!(r[0].verdict, "proxy_checkin", "{r:?}");
            assert!(r[0].note.contains("herdr shows working"), "{}", r[0].note);
            assert!(r[0].note.contains("no transcript"), "{}", r[0].note);
        }
        let worker = workers::get(s.conn(), &w).unwrap();
        assert_eq!(worker.status, "working");
        assert_eq!(worker.stall_rounds, 0);
        assert_eq!(worker.last_progress_source.as_deref(), Some("herdr_state"));
    }

    #[test]
    fn herdr_working_past_the_cap_is_one_suspect_then_dead() {
        let (_d, mut s, run, w) = setup();
        assert_eq!(run.stall_rounds, 3);
        let busy = || live(None, "working");
        let obs = Script(RefCell::new((0..8).map(|_| busy()).collect()));
        let mut got = Vec::new();
        for _ in 0..8 {
            let now = pass_time(&s, &w, 600);
            got.push(
                check_run_at(&mut s, &run, &obs, false, now)
                    .unwrap()
                    .remove(0),
            );
        }
        let verdicts: Vec<&str> = got.iter().map(|c| c.verdict.as_str()).collect();
        assert_eq!(
            verdicts,
            [
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "suspect",
                "dead"
            ]
        );
        assert!(got[6].changed, "the suspect check is a change: 1 wake");
        assert!(got[6].note.contains("6 checks"), "{}", got[6].note);
        assert!(
            got[7].note.contains("herdr shows working"),
            "{}",
            got[7].note
        );
    }

    #[test]
    fn a_frozen_timer_under_a_working_spinner_is_capped_too() {
        let (_d, mut s, run, w) = setup();
        let frozen = || live(screen(10), "working");
        let obs = Script(RefCell::new((0..9).map(|_| frozen()).collect()));
        let mut got = Vec::new();
        for _ in 0..9 {
            let now = pass_time(&s, &w, 600);
            got.push(
                check_run_at(&mut s, &run, &obs, false, now)
                    .unwrap()
                    .remove(0),
            );
        }
        let verdicts: Vec<&str> = got.iter().map(|c| c.verdict.as_str()).collect();
        assert_eq!(
            verdicts,
            [
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "proxy_checkin",
                "suspect",
                "dead"
            ]
        );
        assert!(
            got[1]
                .note
                .starts_with("herdr shows working, but the timer moved 0s in "),
            "{}",
            got[1].note
        );
        assert!(got[7].note.contains("6 checks"), "{}", got[7].note);
    }

    #[test]
    fn a_run_with_no_stall_rounds_still_gets_one_round_of_herdr_checkins() {
        let (_d, mut s, mut run, w) = setup();
        s.conn()
            .execute(
                "UPDATE runs SET stall_rounds = 0 WHERE run_id = ?1",
                [&run.run_id],
            )
            .unwrap();
        run.stall_rounds = 0;
        let busy = || live(None, "working");
        let obs = Script(RefCell::new((0..4).map(|_| busy()).collect()));
        let mut verdicts = Vec::new();
        for _ in 0..4 {
            let now = pass_time(&s, &w, 600);
            verdicts.push(
                check_run_at(&mut s, &run, &obs, false, now)
                    .unwrap()
                    .remove(0)
                    .verdict,
            );
        }
        assert_eq!(
            verdicts,
            ["proxy_checkin", "proxy_checkin", "suspect", "dead"]
        );
    }

    #[test]
    fn a_check_with_progress_ends_the_herdr_streak() {
        let (_d, mut s, run, w) = setup();
        let busy = || live(None, "working");
        let mut script: Vec<Observation> = (0..5).map(|_| busy()).collect();
        script.push(Observation {
            transcript_bytes: Some(10),
            ..busy()
        });
        script.push(Observation {
            transcript_bytes: Some(20),
            ..busy()
        });
        script.extend((0..6).map(|_| busy()));
        let obs = Script(RefCell::new(script));
        let mut verdicts = Vec::new();
        for _ in 0..13 {
            let now = pass_time(&s, &w, 600);
            verdicts.push(
                check_run_at(&mut s, &run, &obs, false, now)
                    .unwrap()
                    .remove(0)
                    .verdict,
            );
        }
        assert!(
            verdicts.iter().all(|v| v == "proxy_checkin"),
            "{verdicts:?}"
        );
    }

    #[test]
    fn a_harness_with_no_timer_format_is_named_in_the_note() {
        let (_d, mut s, run, w) = setup();
        s.conn()
            .execute(
                "UPDATE workers SET harness = 'pi' WHERE worker_id = ?1",
                [&w],
            )
            .unwrap();
        let now = pass_time(&s, &w, 600);
        let obs = Script(RefCell::new(vec![live(None, "idle")]));
        let r = check_run_at(&mut s, &run, &obs, false, now).unwrap();
        assert_eq!(r[0].verdict, "no_progress");
        assert!(
            r[0].note
                .contains("no timer format for harness pi; no transcript"),
            "{}",
            r[0].note
        );
    }

    #[test]
    fn the_lock_holder_names_the_binary_it_recorded() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(holder(dir.path(), "r1"), None, "no lock: no holder");
        let guard = lock(dir.path(), "r1").unwrap().unwrap();
        let me = std::process::id();
        let new = holder(dir.path(), "r1").unwrap();
        assert_eq!(new.pid, me);
        assert_eq!(new.exe, None);
        let current = crate::exeid::exe_identity(&std::env::current_exe().unwrap()).unwrap();
        assert!(new.recent);
        assert!(!new.runs_other_binary(Some(&current)));
        assert!(!new.binary_replaced());
        let owner = guard.path().join("owner");
        let mut v: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&owner).unwrap()).unwrap();
        v["acquired_at"] = crate::clock::stamp(Utc::now() - TimeDelta::seconds(60)).into();
        std::fs::write(&owner, serde_json::to_vec(&v).unwrap()).unwrap();
        let old = holder(dir.path(), "r1").unwrap();
        assert!(!old.recent);
        assert!(old.runs_other_binary(Some(&current)));
        assert!(!old.runs_other_binary(None));
        assert!(old.binary_replaced());
        record_exe(&guard, Some(&current)).unwrap();
        let now = holder(dir.path(), "r1").unwrap();
        assert_eq!(now.exe.as_ref(), Some(&current));
        assert!(!now.runs_other_binary(Some(&current)));
        assert!(!now.binary_replaced(), "its binary file is unchanged");
        let rebuilt = ExeIdentity {
            len: current.len + 1,
            ..current.clone()
        };
        assert!(now.runs_other_binary(Some(&rebuilt)));
        let other = dir.path().join("other-horch");
        std::fs::write(&other, b"v1").unwrap();
        record_exe(&guard, crate::exeid::exe_identity(&other).as_ref()).unwrap();
        let elsewhere = holder(dir.path(), "r1").unwrap();
        assert!(elsewhere.runs_other_binary(Some(&current)));
        assert!(!elsewhere.binary_replaced());
        std::fs::write(&other, b"v2 updated").unwrap();
        assert!(elsewhere.binary_replaced(), "the file it runs was replaced");
        drop(guard);
        assert_eq!(
            holder(dir.path(), "r1"),
            None,
            "a released lock has no holder"
        );
    }

    #[test]
    fn a_recorded_start_holds_off_a_restart_while_that_process_runs() {
        let (_d, s, run, _w) = setup();
        let get = || runs::get(s.conn(), &run.run_id).unwrap();
        assert!(needs_restart(s.conn(), &get()).unwrap(), "never checked in");
        let me = std::process::id();
        record_start(s.conn(), &run.run_id, me, crate::procid::start_time(me)).unwrap();
        assert!(!needs_restart(s.conn(), &get()).unwrap(), "it is starting");
        assert_eq!(get().watchdog_checkin_at, None, "a start is no checkin");
        let Some(started) = crate::procid::start_time(me) else {
            return;
        };
        record_start(s.conn(), &run.run_id, me, Some(started + 1)).unwrap();
        assert!(needs_restart(s.conn(), &get()).unwrap(), "it has gone");
    }

    #[cfg(unix)]
    #[test]
    fn stop_ends_only_the_process_with_the_recorded_start_time() {
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let pid = child.id();
        let Some(started) = crate::procid::start_time(pid) else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        let reaper = std::thread::spawn(move || child.wait().unwrap());
        let wrong = LockHolder {
            pid,
            started: Some(started + 1),
            exe: None,
            recent: false,
        };
        let e = wrong.stop(std::time::Duration::from_secs(1)).unwrap_err();
        assert!(format!("{e:#}").contains("nothing was signalled"), "{e:#}");
        assert!(crate::procid::alive(pid, Some(started)));
        let unknown = LockHolder {
            pid,
            started: None,
            exe: None,
            recent: false,
        };
        assert!(unknown.stop(std::time::Duration::from_secs(1)).is_err());
        assert!(crate::procid::alive(pid, Some(started)));
        let right = LockHolder {
            pid,
            started: Some(started),
            exe: None,
            recent: false,
        };
        right.stop(std::time::Duration::from_secs(60)).unwrap();
        assert!(!reaper.join().unwrap().success(), "ended by SIGTERM");
    }

    fn one_check(s: &mut Store, run: &Run, w: &str, o: Observation) -> Checked {
        let now = pass_time(s, w, 600);
        let obs = Script(RefCell::new(vec![o]));
        check_run_at(s, run, &obs, false, now).unwrap().remove(0)
    }

    const CLAUDE_PROMPT: &str = "\
╭──────────────────────────────────────────────╮
│ Bash command                                 │
│                                              │
│   cargo build --workspace                    │
│   Build every crate                          │
│                                              │
│ Do you want to proceed?                      │
│ ❯ 1. Yes                                     │
│   2. No, and tell Claude what to do (esc)    │
╰──────────────────────────────────────────────╯
";

    const CODEX_PROMPT: &str = "\
Would you like to run the following command?

  Reason: run the tests

  $ cargo test -p horch-core

› 1. Yes, proceed (y)
  2. No, and tell Codex what to do differently (esc)
";

    #[test]
    fn fu_a29_a_permission_prompt_names_its_command() {
        assert_eq!(
            permission_prompt(CLAUDE_PROMPT).as_deref(),
            Some("cargo build --workspace")
        );
        assert_eq!(
            permission_prompt(CODEX_PROMPT).as_deref(),
            Some("cargo test -p horch-core")
        );
        let unnamed = "Reads outside the working directories are blocked. Do you want to proceed?\n❯ 1. Yes\n  2. No\n";
        assert_eq!(
            permission_prompt(unnamed).as_deref(),
            Some("Reads outside the working directories are blocked. Do you want to proceed?")
        );
    }

    #[test]
    fn fu_a29_a_screen_without_a_choice_is_not_a_permission_prompt() {
        for screen in [
            "• Working (3m 00s • esc to interrupt)\n",
            "The doc asks: Do you want to proceed?\n› \n",
            "",
        ] {
            assert_eq!(permission_prompt(screen), None, "{screen}");
        }
    }

    #[test]
    fn fu_a29_the_permission_wake_names_the_worker_task_and_command_once() {
        let (_d, mut s, run, w) = setup();
        s.conn()
            .execute(
                "UPDATE workers SET role = 'builder', pane_id = 'p-7' WHERE worker_id = ?1",
                [&w],
            )
            .unwrap();
        let c = one_check(&mut s, &run, &w, pane("blocked", 1, CLAUDE_PROMPT));
        assert_eq!(c.permission.as_deref(), Some("cargo build --workspace"));

        let wake = permission_wake(&c).expect("a wake for the prompt");
        assert_eq!(
            wake.text,
            "[horch] NOTE: builder on T-1 waits at a permission prompt in pane p-7: \
             cargo build --workspace. Answer it in the pane, or tell builder what to do instead."
        );
        let written = |s: &mut Store, wake: &Wake| {
            s.immediate(|tx| crate::taskledger::outbox::write(tx, &run.run_id, wake))
                .unwrap()
                .is_some()
        };
        assert!(written(&mut s, &wake));
        assert!(!written(&mut s, &permission_wake(&c).unwrap()));
        let mut other = c.clone();
        other.permission = Some("cargo test".into());
        assert!(written(&mut s, &permission_wake(&other).unwrap()));
        other.permission = None;
        assert_eq!(permission_wake(&other), None);
    }

    #[test]
    fn a_check_names_the_workers_task_role_and_pane() {
        let (_d, mut s, run, w) = setup();
        s.conn()
            .execute(
                "UPDATE workers SET role = 'builder', pane_id = 'p-7' WHERE worker_id = ?1",
                [&w],
            )
            .unwrap();
        let c = one_check(&mut s, &run, &w, live(None, "idle"));
        assert_eq!(c.task.as_deref(), Some("T-1"));
        assert_eq!(c.role.as_deref(), Some("builder"));
        assert_eq!(c.pane_id.as_deref(), Some("p-7"));
        assert_eq!(c.worker_id, w);
        assert!(c.changed);
        assert_eq!(
            c.note,
            "no ledger call, no transcript growth, no state change, no running timer in 600s (no running timer; no transcript)"
        );
    }

    #[test]
    fn a_worker_that_waits_is_progress_and_names_the_reasons() {
        let (_d, mut s, run, w) = setup();
        workers::set_wait(s.conn(), &w, "question", "reason b", &[], 3600).unwrap();
        workers::set_wait(s.conn(), &w, "background", "reason a", &[], 3600).unwrap();
        let c = one_check(&mut s, &run, &w, live(None, "idle"));
        assert_eq!(c.verdict, "progress");
        assert_eq!(c.note, "waiting: reason a; reason b");
        assert_eq!(c.round, 0);
    }

    #[test]
    fn an_agent_that_recorded_progress_since_the_last_check_is_progress() {
        let (_d, mut s, run, w) = setup();
        let now = pass_time(&s, &w, 600);
        s.immediate(|tx| {
            workers::progress(tx, &w, ProgressSource::Agent, EventKind::Progress, "x")
        })
        .unwrap();
        let obs = Script(RefCell::new(vec![live(None, "idle")]));
        let c = check_run_at(&mut s, &run, &obs, false, now)
            .unwrap()
            .remove(0);
        assert_eq!(c.verdict, "progress");
        assert_eq!(c.note, "the agent recorded progress");
    }

    #[test]
    fn transcript_growth_is_a_proxy_checkin_and_records_the_source() {
        let (_d, mut s, run, w) = setup();
        let grown = |bytes| Observation {
            transcript_bytes: Some(bytes),
            ..live(None, "idle")
        };
        let first = one_check(&mut s, &run, &w, grown(10));
        assert_eq!(first.verdict, "no_progress", "{first:?}");
        let c = one_check(&mut s, &run, &w, grown(20));
        assert_eq!(c.verdict, "proxy_checkin");
        assert_eq!(c.note, "the transcript grew");
        let src: String = s
            .conn()
            .query_row(
                "SELECT last_progress_source FROM workers WHERE worker_id = ?1",
                [&w],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(src, ProgressSource::Transcript.as_str());
        let same = one_check(&mut s, &run, &w, grown(20));
        assert_eq!(same.verdict, "no_progress", "{same:?}");
    }

    #[test]
    fn a_transcript_written_since_the_check_is_a_proxy_checkin_once() {
        let (_d, mut s, run, w) = setup();
        let written = || Observation {
            transcript_mtime: Some("2999-01-01T00:00:00Z".into()),
            ..live(None, "idle")
        };
        let c = one_check(&mut s, &run, &w, written());
        assert_eq!(c.verdict, "proxy_checkin", "{c:?}");
        assert_eq!(c.note, "the transcript grew");
        let again = one_check(&mut s, &run, &w, written());
        assert_eq!(again.verdict, "no_progress", "{again:?}");
    }

    #[test]
    fn a_moved_herdr_counter_is_a_proxy_checkin() {
        let (_d, mut s, run, w) = setup();
        let seq = |n| Observation {
            herdr_seq: Some(n),
            ..live(None, "idle")
        };
        let first = one_check(&mut s, &run, &w, seq(1));
        assert_eq!(first.verdict, "no_progress", "{first:?}");
        let c = one_check(&mut s, &run, &w, seq(2));
        assert_eq!(c.verdict, "proxy_checkin");
        assert_eq!(c.note, "herdr's state changed");
        let same = one_check(&mut s, &run, &w, seq(2));
        assert_eq!(same.verdict, "no_progress", "{same:?}");
    }

    #[test]
    fn a_timer_that_ran_names_its_seconds_in_the_note() {
        let (_d, mut s, run, w) = setup();
        let c = one_check(&mut s, &run, &w, live(screen(10), "idle"));
        assert_eq!(c.verdict, "proxy_checkin", "{c:?}");
        assert_eq!(c.note, "the working timer ran the whole interval (600s)");
    }

    #[test]
    fn a_short_timer_under_an_idle_pane_names_what_herdr_shows() {
        let (_d, mut s, run, w) = setup();
        one_check(&mut s, &run, &w, live(screen(10), "working"));
        let c = one_check(&mut s, &run, &w, live(screen(12), "blocked"));
        assert_eq!(c.verdict, "no_progress");
        assert_eq!(
            c.note,
            "suspect: the timer moved 120s in 600s (it stopped about 480s ago), herdr shows blocked"
        );
    }

    #[test]
    fn a_worker_not_due_is_not_checked() {
        let (_d, mut s, run, _w) = setup();
        let obs = Script(RefCell::new(vec![]));
        assert!(check_run(&mut s, &run, &obs, false).unwrap().is_empty());
    }

    const NUDGE_EVENT: &str = "Idle nudge: talk to the orch, let him know where you are, and see what he wants you to do next";

    fn pane(status: &str, seq: i64, screen: &str) -> Observation {
        Observation {
            agent_alive: true,
            herdr_status: Some(status.into()),
            herdr_seq: Some(seq),
            screen: Some(screen.into()),
            ..Default::default()
        }
    }

    fn idle(seq: i64) -> Observation {
        pane("idle", seq, "› \n")
    }

    fn busy(seq: i64) -> Observation {
        pane("working", seq, "› \n")
    }

    fn checks_after(s: &mut Store, run: &Run, steps: Vec<(i64, Observation)>) -> Vec<bool> {
        let mut now = crate::clock::now();
        steps
            .into_iter()
            .map(|(gap, o)| {
                now += TimeDelta::seconds(gap);
                let obs = Script(RefCell::new(vec![o]));
                check_run_at(s, run, &obs, true, crate::clock::stamp(now)).unwrap()[0].nudge
            })
            .collect()
    }

    fn nudge_events(s: &Store, w: &str) -> Vec<String> {
        let mut stmt = s
            .conn()
            .prepare("SELECT text FROM events WHERE worker_id = ?1 AND actor = ?2 AND text LIKE 'Idle nudge%'")
            .unwrap();
        stmt.query_map(params![w, Actor::Watchdog.as_str()], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap()
    }

    fn patient(mut run: Run) -> Run {
        run.stall_rounds = 20;
        run
    }

    #[test]
    fn in_03_idle_for_9_min_59_s_is_not_nudged() {
        let (_d, mut s, run, w) = setup();
        let sent = checks_after(&mut s, &run, vec![(0, idle(1)), (599, idle(1))]);
        assert_eq!(sent, [false, false]);
        assert!(nudge_events(&s, &w).is_empty());
    }

    #[test]
    fn in_01_idle_for_10_min_is_nudged_once_with_the_exact_text() {
        let (_d, mut s, run, w) = setup();
        let sent = checks_after(&mut s, &run, vec![(0, idle(1)), (600, idle(1))]);
        assert_eq!(sent, [false, true]);
        assert_eq!(nudge_events(&s, &w), [NUDGE_EVENT]);
        assert_eq!(
            idle_nudge::IDLE_NUDGE_TEXT,
            "talk to the orch, let him know where you are, and see what he wants you to do next"
        );
    }

    #[test]
    fn in_04_idle_for_25_min_in_1_stretch_is_nudged_once() {
        let (_d, mut s, run, w) = setup();
        let run = patient(run);
        let steps = vec![(0, idle(1)), (600, idle(1)), (600, idle(1)), (300, idle(1))];
        let sent = checks_after(&mut s, &run, steps);
        assert_eq!(sent, [false, true, false, false]);
        assert_eq!(nudge_events(&s, &w).len(), 1);
    }

    #[test]
    fn in_04_idle_then_busy_then_idle_again_is_nudged_twice() {
        let (_d, mut s, run, w) = setup();
        let run = patient(run);
        let steps = vec![
            (0, idle(1)),
            (600, idle(1)),
            (600, busy(2)),
            (600, idle(3)),
            (600, idle(3)),
        ];
        let sent = checks_after(&mut s, &run, steps);
        assert_eq!(sent, [false, true, false, false, true]);
        assert_eq!(nudge_events(&s, &w).len(), 2);
    }

    #[test]
    fn in_04_a_state_change_between_2_idle_checks_starts_a_new_stretch() {
        let (_d, mut s, run, _w) = setup();
        let sent = checks_after(&mut s, &run, vec![(0, idle(1)), (600, idle(4))]);
        assert_eq!(sent, [false, false]);
    }

    #[test]
    fn in_05_a_worker_with_an_open_question_is_not_nudged() {
        let (_d, mut s, run, w) = setup();
        workers::set_wait(s.conn(), &w, "question", "which file", &[], 3600).unwrap();
        let sent = checks_after(&mut s, &run, vec![(0, idle(1)), (600, idle(1))]);
        assert_eq!(sent, [false, false]);
        assert!(nudge_events(&s, &w).is_empty());
    }

    #[test]
    fn in_05_the_orchestrator_is_not_nudged() {
        let (_d, mut s, mut run, w) = setup();
        runs::set_orchestrator(s.conn(), &run.run_id, &w).unwrap();
        run.orchestrator_worker_id = Some(w.clone());
        let sent = checks_after(&mut s, &run, vec![(0, idle(1)), (600, idle(1))]);
        assert_eq!(sent, [false, false]);
        assert!(nudge_events(&s, &w).is_empty());
    }

    #[test]
    fn in_05_a_pane_that_shows_a_claude_usage_limit_is_not_nudged() {
        let (_d, mut s, run, w) = setup();
        let limit = "⎿  You've hit your limit · resets 3pm (Europe/Berlin)\n› \n";
        let steps = vec![(0, pane("idle", 1, limit)), (600, pane("idle", 1, limit))];
        let sent = checks_after(&mut s, &run, steps);
        assert_eq!(sent, [false, false]);
        assert!(nudge_events(&s, &w).is_empty());
    }

    const AT_A_LIMIT: &str = "⎿  You've hit your limit · resets 3pm (Europe/Berlin)\n› \n";

    fn verdicts_every_10_min(
        s: &mut Store,
        run: &Run,
        w: &str,
        looks: &[Observation],
    ) -> Vec<String> {
        looks
            .iter()
            .map(|o| one_check(s, run, w, o.clone()).verdict)
            .collect()
    }

    #[test]
    fn a_worker_at_a_usage_limit_is_reaped_only_6_hours_after_its_last_progress() {
        let (_d, mut s, run, w) = setup();
        let looks = vec![pane("idle", 1, AT_A_LIMIT); 39];
        let verdicts = verdicts_every_10_min(&mut s, &run, &w, &looks);
        let dead = verdicts.iter().position(|v| v == "dead");
        assert_eq!(dead, Some(37), "36 checks are 6 h: {verdicts:?}");
    }

    #[test]
    fn a_worker_at_a_usage_limit_that_was_healthy_all_day_is_not_near_its_reap() {
        let (_d, mut s, run, w) = setup();
        let looks = vec![idle(1), idle(1), pane("idle", 1, AT_A_LIMIT), idle(1)];
        let rounds: Vec<i64> = looks
            .into_iter()
            .map(|o| one_check(&mut s, &run, &w, o).round)
            .collect();
        assert_eq!(rounds, [1, 2, 0, 1]);
    }

    fn verdict_after_each_10_min(
        s: &mut Store,
        run: &Run,
        looks: Vec<Observation>,
    ) -> Vec<Checked> {
        let mut now = crate::clock::now();
        looks
            .into_iter()
            .map(|o| {
                now += TimeDelta::seconds(600);
                let obs = Script(RefCell::new(vec![o]));
                check_run_at(s, run, &obs, true, crate::clock::stamp(now))
                    .unwrap()
                    .remove(0)
            })
            .collect()
    }

    #[test]
    fn a_worker_that_only_answers_the_idle_nudges_is_dead_in_the_end() {
        let (_d, mut s, run, w) = setup();
        let answers_each_nudge = (1..=2).flat_map(|n| {
            let quiet = Observation {
                transcript_bytes: Some(100 * n),
                ..idle(n)
            };
            [quiet.clone(), quiet]
        });
        let got = verdict_after_each_10_min(&mut s, &run, answers_each_nudge.collect());
        let verdicts: Vec<_> = got.iter().map(|c| c.verdict.as_str()).collect();
        assert_eq!(
            verdicts[..4],
            ["no_progress", "no_progress", "no_progress", "dead"],
            "{got:?}"
        );
        assert_eq!(got[2].round, 2, "the answer adds no round: {got:?}");
        assert_eq!(nudge_events(&s, &w).len(), 1);
    }

    #[test]
    fn a_worker_that_records_progress_after_a_nudge_starts_at_round_0() {
        let (_d, mut s, run, w) = setup();
        verdict_after_each_10_min(&mut s, &run, vec![idle(1), idle(1)]);
        assert_eq!(nudge_events(&s, &w).len(), 1);
        s.conn()
            .execute(
                "UPDATE workers SET last_progress_at = '2999-01-01T00:00:00Z',
                    last_progress_source = 'agent' WHERE worker_id = ?1",
                [&w],
            )
            .unwrap();
        let now = crate::clock::stamp(crate::clock::now() + TimeDelta::seconds(1800));
        let obs = Script(RefCell::new(vec![idle(2)]));
        let c = check_run_at(&mut s, &run, &obs, true, now)
            .unwrap()
            .remove(0);
        assert_eq!((c.verdict.as_str(), c.round), ("progress", 0), "{c:?}");
    }

    #[test]
    fn a_background_wait_of_2_hours_is_told_once_and_still_protects_the_worker() {
        let (_d, mut s, run, w) = setup();
        workers::set_wait(s.conn(), &w, "background", "cargo mutants", &[], 86_400).unwrap();
        let got = verdict_after_each_10_min(&mut s, &run, vec![busy(1); 13]);
        assert!(got.iter().all(|c| c.verdict == "progress"), "{got:?}");
        let told: Vec<_> = got.iter().map(notice_wake).collect();
        assert_eq!(told[..11], vec![None; 11], "under 2 h");
        let first = told[11].as_ref().expect("a wake at 2 h");
        assert!(first.text.contains("cargo mutants"), "{}", first.text);
        assert_eq!(told[12].as_ref(), Some(first), "the outbox keeps 1 of them");
    }

    fn beside_a_program(look: Observation) -> Observation {
        let started = crate::clock::now() - TimeDelta::seconds(2 * 3600);
        Observation {
            background_programs: vec![BackgroundProgram {
                pid: 42,
                name: "just gate".into(),
                started: crate::clock::stamp(started),
            }],
            ..look
        }
    }

    #[test]
    fn a_background_program_keeps_a_quiet_worker_only_for_6_hours() {
        let (_d, mut s, run, w) = setup();
        let looks = vec![beside_a_program(idle(1)); 39];
        let verdicts = verdicts_every_10_min(&mut s, &run, &w, &looks);
        let dead = verdicts.iter().position(|v| v == "dead");
        assert_eq!(dead, Some(37), "36 checks are 6 h: {verdicts:?}");
    }

    #[test]
    fn a_working_pane_beside_a_background_program_is_kept_and_then_dead() {
        let (_d, mut s, run, w) = setup();
        let looks = vec![beside_a_program(live(None, "working")); 50];
        let checkins = verdicts_every_10_min(&mut s, &run, &w, &looks[..6]);
        assert_eq!(checkins, ["proxy_checkin"; 6]);
        let at_the_last_check = "UPDATE workers SET last_progress_at =
             (SELECT max(at) FROM checks WHERE worker_id = ?1) WHERE worker_id = ?1";
        s.conn().execute(at_the_last_check, [&w]).unwrap();
        let verdicts = verdicts_every_10_min(&mut s, &run, &w, &looks[6..]);
        assert_eq!(verdicts[..35], vec!["no_progress"; 35]);
        assert_eq!(verdicts[35..37], ["suspect", "dead"]);
    }

    #[test]
    fn a_background_program_that_ends_gives_the_worker_the_normal_rounds() {
        let (_d, mut s, run, w) = setup();
        let mut looks = vec![beside_a_program(idle(1)); 5];
        looks.extend(vec![idle(1); 3]);
        let verdicts = verdicts_every_10_min(&mut s, &run, &w, &looks);
        assert_eq!(verdicts[..7], ["no_progress"; 7]);
        assert_eq!(verdicts[7], "dead");
    }

    #[test]
    fn the_orchestrator_hears_once_which_program_a_reap_ends_and_when() {
        let (_d, mut s, run, w) = setup();
        let claimed = "UPDATE workers SET claimed_at = ?2, last_progress_at = ?2,
             role = 'qa-1', pane_id = 'p-4' WHERE worker_id = ?1";
        s.conn()
            .execute(claimed, [w.as_str(), "2031-01-01T10:00:00Z"])
            .unwrap();
        let mut look = beside_a_program(idle(1));
        look.background_programs[0].started = "2031-01-01T10:00:00Z".into();
        let mut wake_at = |at: &str| {
            let obs = Script(RefCell::new(vec![look.clone()]));
            let checked = check_run_at(&mut s, &run, &obs, true, at.into()).unwrap();
            assert!(!checked[0].first_stall, "no second wake: {checked:?}");
            notice_wake(&checked[0]).unwrap()
        };
        let first = wake_at("2031-01-01T12:31:00Z");
        for part in [
            "qa-1 on T-1 is quiet since 2031-01-01T10:00:00Z in pane p-4",
            "just gate (PID 42, runs for 2 h 31)",
            "A reap of qa-1 ends the program too",
            "until 2031-01-01T16:00:00Z and reaps it at about 2031-01-01T16:30:00Z",
        ] {
            assert!(first.text.contains(part), "{part}\n{}", first.text);
        }
        let second = wake_at("2031-01-01T12:41:00Z");
        assert_eq!(second.board, first.board, "the outbox keeps 1 of them");
    }

    #[test]
    fn after_the_limit_the_note_of_the_stall_names_the_program() {
        let (_d, mut s, run, w) = setup();
        let looks = vec![beside_a_program(idle(1)); 35];
        verdicts_every_10_min(&mut s, &run, &w, &looks);
        let stall = one_check(&mut s, &run, &w, beside_a_program(idle(1)));
        assert!(stall.first_stall, "{stall:?}");
        let named = "a reap ends its background program: just gate (PID 42, runs for ";
        assert!(stall.note.contains(named), "{}", stall.note);
    }

    fn record_finish(s: &Store, w: &str, pid: u32) -> std::path::PathBuf {
        let task = workers::get(s.conn(), w).unwrap().task_id.unwrap();
        let run = detach::run_path(&evidence::evidence_root(s.path()), &task, w);
        detach::record(&run, pid).unwrap();
        run
    }

    fn write_step_log(run: &Path, minutes_from_now: i64) {
        let log = std::fs::File::create(run.with_file_name("1-check.log")).unwrap();
        let at = crate::clock::now() + TimeDelta::minutes(minutes_from_now);
        log.set_modified(at.into()).unwrap();
    }

    #[test]
    fn a_worker_whose_finish_runs_is_not_dead_and_not_nudged() {
        let (_d, mut s, run, w) = setup();
        record_finish(&s, &w, std::process::id());
        let got = verdict_after_each_10_min(&mut s, &run, vec![idle(1); 5]);
        assert!(got.iter().all(|c| c.verdict == "progress"), "{got:?}");
        assert!(nudge_events(&s, &w).is_empty());
    }

    #[test]
    fn a_working_pane_whose_finish_runs_is_not_dead_at_the_cap_of_herdr_checkins() {
        let (_d, mut s, run, w) = setup();
        record_finish(&s, &w, std::process::id());
        let got = verdict_after_each_10_min(&mut s, &run, vec![busy(1); 9]);
        assert!(got.iter().all(|c| c.verdict == "progress"), "{got:?}");
    }

    #[test]
    fn a_finish_whose_process_is_gone_does_not_protect_its_worker() {
        let (_d, mut s, run, w) = setup();
        let mut gone = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        record_finish(&s, &w, gone.id());
        gone.kill().unwrap();
        gone.wait().unwrap();
        let got = verdict_after_each_10_min(&mut s, &run, vec![idle(1); 3]);
        let verdicts: Vec<_> = got.iter().map(|c| c.verdict.as_str()).collect();
        assert_eq!(verdicts, ["no_progress", "no_progress", "dead"]);
    }

    #[test]
    fn a_finish_that_starts_before_the_second_look_saves_its_worker() {
        let (_d, mut s, run, w) = setup();
        let looks = verdict_after_each_10_min(&mut s, &run, vec![idle(1); 3]);
        assert_eq!(looks[2].verdict, "dead");
        record_finish(&s, &w, std::process::id());
        let obs = Script(RefCell::new(vec![idle(1)]));
        let second = recheck_dead(&mut s, &run, &obs, &w).unwrap();
        assert_eq!(second.map(|c| c.verdict).as_deref(), Some("progress"));
    }

    #[test]
    fn a_finish_that_writes_nothing_for_60_minutes_is_told_once_and_stops_nobody() {
        let (_d, mut s, run, w) = setup();
        let finish = record_finish(&s, &w, std::process::id());
        write_step_log(&finish, 5);
        let got = verdict_after_each_10_min(&mut s, &run, vec![idle(1); 8]);
        assert!(got.iter().all(|c| c.verdict == "progress"), "{got:?}");
        let told: Vec<_> = got.iter().map(notice_wake).collect();
        assert_eq!(told[..6], vec![None; 6], "the log is 55 minutes old");
        let first = told[6].as_ref().expect("a wake at 65 minutes");
        let pid = std::process::id().to_string();
        assert!(first.text.contains(&pid), "{}", first.text);
        assert_eq!(told[7].as_ref(), Some(first), "the outbox keeps 1 of them");
    }

    #[test]
    fn a_finish_whose_log_grows_is_not_told_about() {
        let (_d, mut s, run, w) = setup();
        let finish = record_finish(&s, &w, std::process::id());
        write_step_log(&finish, 60);
        let got = verdict_after_each_10_min(&mut s, &run, vec![idle(1); 11]);
        assert!(got.iter().all(|c| notice_wake(c).is_none()), "{got:?}");
    }

    #[test]
    fn in_05_a_normal_line_with_the_word_limit_does_not_block_the_nudge() {
        let (_d, mut s, run, _w) = setup();
        let normal = "● I set the retry limit to 3 in src/net.rs.\n› \n";
        let steps = vec![(0, pane("idle", 1, normal)), (600, pane("idle", 1, normal))];
        let sent = checks_after(&mut s, &run, steps);
        assert_eq!(sent, [false, true]);
    }

    #[test]
    fn in_05_a_limit_line_above_the_last_10_lines_does_not_block_the_nudge() {
        let (_d, mut s, run, _w) = setup();
        let old = format!(
            "⎿  You've hit your limit · resets 3pm\n{}› \n",
            "● ok\n".repeat(10)
        );
        let steps = vec![(0, pane("idle", 1, &old)), (600, pane("idle", 1, &old))];
        let sent = checks_after(&mut s, &run, steps);
        assert_eq!(sent, [false, true]);
    }
}

#[cfg(test)]
mod reconcile_tests {
    use std::path::Path;

    use super::*;
    use crate::clock::civil::{DateTime, TimeDelta};
    use crate::taskledger::auto_spawn;
    use crate::taskledger::model::{Actor, TaskKind};
    use crate::taskledger::outbox;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::tasks::NewTask;
    use crate::taskledger::workers::NewWorker;

    fn world() -> (tempfile::TempDir, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("l.sqlite3")).unwrap();
        let run = s
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/r"),
                    &NewRun {
                        slug: "s".into(),
                        ..Default::default()
                    },
                )?;
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("a", "a.md", "dev"),
                    Actor::Orchestrator,
                )?;
                Ok(run)
            })
            .unwrap();
        (dir, s, run)
    }

    fn paused_world() -> (tempfile::TempDir, Store, Run) {
        let (dir, mut s, run) = world();
        let run = s
            .immediate(|tx| auto_spawn::pause(tx, &run.run_id, Actor::Operator, None))
            .unwrap();
        (dir, s, run)
    }

    fn queue(s: &mut Store, run: &Run, title: &str, change: impl FnOnce(&mut NewTask)) -> String {
        let mut new = NewTask::work(title, &format!("{title}.md"), "dev");
        change(&mut new);
        s.immediate(|tx| tasks::add(tx, run, &new, Actor::Orchestrator))
            .unwrap()
            .task_id
    }

    #[test]
    fn a_startable_task_wakes_nobody_while_horch_spawns_its_worker() {
        let (_dir, s, run) = world();
        let t0 = crate::clock::now();
        let mut seen = None;
        for secs in [0, 120, 600] {
            let now = at(&t0, secs);
            assert_eq!(startable_nudge(s.conn(), &run, &now).unwrap(), None);
            assert_eq!(
                startable_rewake(s.conn(), &run, &now, &mut seen).unwrap(),
                None
            );
        }
    }

    #[test]
    fn a_gate_question_wakes_the_orchestrator_while_horch_spawns_workers() {
        let (_dir, mut s, run) = world();
        queue(&mut s, &run, "ship", |t| t.gate = Some("Ship it?".into()));
        let wakes = gate_wakes(s.conn(), &run).unwrap();
        assert_eq!(wakes.len(), 1);
        assert!(wakes[0].text.contains("Ship it?"), "{}", wakes[0].text);
    }

    #[test]
    fn a_workspace_run_with_a_startable_task_needs_a_watchdog_unless_it_is_paused() {
        let (_dir, mut s, run) = world();
        let needs = |run: &Run| needs_restart(s.conn(), run).unwrap();
        assert!(!needs(&run), "a run with no workspace has no pane");
        let run = Run {
            workspace_id: Some("w1".into()),
            watchdog_checkin_at: Some(util::now()),
            ..run
        };
        assert!(needs(&run), "a finished --once pass does not hold it off");
        assert!(!needs(&Run {
            auto_spawn_paused: true,
            ..run.clone()
        }));
        s.conn()
            .execute("UPDATE tasks SET held_reason = 'operator: wait'", [])
            .unwrap();
        assert!(!needs(&run));
        queue(&mut s, &run, "b", |_| {});
        assert!(needs_restart(s.conn(), &run).unwrap());
    }

    #[test]
    fn a_new_task_a_claim_and_a_pause_change_the_spawn_demand() {
        let (_dir, mut s, run) = world();
        let demand = |s: &Store| spawn_demand(s.conn(), &run.run_id).unwrap();
        let first = demand(&s);
        assert_eq!(demand(&s), first);
        queue(&mut s, &run, "b", |_| {});
        let queued = demand(&s);
        assert_ne!(queued, first);
        let w = worker(&mut s, &run, "claiming");
        s.immediate(|tx| tasks::claim(tx, &w)).unwrap();
        let claimed = demand(&s);
        assert_ne!(claimed, queued);
        s.immediate(|tx| auto_spawn::pause(tx, &run.run_id, Actor::Operator, None))
            .unwrap();
        assert_ne!(demand(&s), claimed);
    }

    #[test]
    fn finish_spawns_the_reviewers_until_no_review_moves_for_a_minute() {
        let (_dir, mut s, run) = world();
        let t0 = crate::clock::now();
        let parent = tasks::resolve(s.conn(), &run.run_id, "T-1")
            .unwrap()
            .task_id;
        let ids = ["r1", "r2"].map(|title| {
            queue(&mut s, &run, title, |t| {
                t.kind = TaskKind::Review;
                t.parent_task_id = Some(parent.clone());
            })
        });
        s.conn()
            .execute("UPDATE tasks SET created_at = ?1", [at(&t0, 0)])
            .unwrap();
        let spawns =
            |s: &Store, secs| finish_spawns_reviewers(s.conn(), &run, &at(&t0, secs)).unwrap();
        assert!(spawns(&s, 59));
        assert!(!spawns(&s, 60), "finish spawned none");
        let staff = |s: &mut Store, task: &str| {
            let w = worker(s, &run, "claiming");
            s.conn()
                .execute(
                    "UPDATE workers SET target_task_id = ?2, spawned_at = ?3 WHERE worker_id = ?1",
                    [&w, task, &at(&t0, 40)],
                )
                .unwrap();
        };
        staff(&mut s, &ids[0]);
        assert!(spawns(&s, 99), "the round goes on after its last spawn");
        assert!(!spawns(&s, 100));
        staff(&mut s, &ids[1]);
        assert!(!spawns(&s, 41), "every review has its worker");
    }

    #[test]
    fn a_spawn_decision_is_sent_once_per_row_of_refusals() {
        let (_dir, mut s, run) = world();
        let task_id = tasks::resolve(s.conn(), &run.run_id, "T-1")
            .unwrap()
            .task_id;
        let refuse = |s: &Store| {
            let about = util::About {
                run: Some(&run.run_id),
                task: Some(&task_id),
                worker: None,
            };
            util::event(
                s.conn(),
                &about,
                Actor::Horch,
                EventKind::AutoSpawnRefused,
                "x",
            )
            .unwrap();
        };
        let failure = |reason: &str| DecisionNeeded::RepeatedLaunchFailure {
            task_id: task_id.clone(),
            task: "T-1".into(),
            reason: reason.into(),
        };
        let send = |s: &mut Store, reason: &str| {
            let wake = decision_wakes(s.conn(), &[failure(reason)])
                .unwrap()
                .remove(0);
            assert!(wake.text.contains(reason), "{}", wake.text);
            write(s, &run, &wake).is_some()
        };
        refuse(&s);
        assert!(send(&mut s, "no pane 4"));
        assert!(!send(&mut s, "no pane 5"), "the same row of failures");
        refuse(&s);
        assert!(send(&mut s, "no pane 6"), "it failed again after a change");
    }

    #[test]
    fn a_stopped_launch_names_its_reason_and_a_command_for_each_choice() {
        let (_dir, s, _run) = world();
        let decision = DecisionNeeded::RepeatedLaunchFailure {
            task_id: "t".into(),
            task: "T-1".into(),
            reason: "no pane 4".into(),
        };
        let text = decision_wakes(s.conn(), &[decision])
            .unwrap()
            .remove(0)
            .text;
        for part in [
            "no pane 4",
            "horch ledger auto-spawn resume",
            "horch ledger fallback T-1 \"<reason>\"",
            "horch ledger cancel T-1 \"<reason>\"",
        ] {
            assert!(text.contains(part), "{text:?} lacks {part:?}");
        }
    }

    #[test]
    fn a_fallback_decision_names_the_command_that_moves_the_task() {
        let (_dir, s, _run) = world();
        let wakes = decision_wakes(
            s.conn(),
            &[DecisionNeeded::MoveToFallback {
                task_id: "t".into(),
                task: "T-1".into(),
                fallback_persona: "dev-codex".into(),
            }],
        )
        .unwrap();
        assert!(
            wakes[0]
                .text
                .contains("Let dev-codex claim it with horch ledger fallback T-1 \"<reason>\""),
            "{}",
            wakes[0].text
        );
    }

    fn at(t0: &DateTime<Utc>, secs: i64) -> String {
        crate::clock::stamp(*t0 + TimeDelta::seconds(secs))
    }

    fn write(s: &mut Store, run: &Run, wake: &Wake) -> Option<String> {
        s.immediate(|tx| outbox::write(tx, &run.run_id, wake))
            .unwrap()
    }

    fn rows(s: &Store, run: &Run, event: &str) -> i64 {
        s.conn()
            .query_row(
                "SELECT count(*) FROM outbox WHERE run_id = ?1 AND event = ?2",
                [&run.run_id, event],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn worker(s: &mut Store, run: &Run, status: &str) -> String {
        let id = s
            .immediate(|tx| {
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "dev".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        s.conn()
            .execute(
                "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                [&id, status],
            )
            .unwrap();
        id
    }

    #[test]
    fn trf_22_a_task_startable_for_2_min_gets_a_rewake_that_backs_off() {
        let (_dir, mut s, run) = paused_world();
        let t0 = crate::clock::now();
        let mut seen = None;
        let rewake = |s: &Store, secs, seen: &mut Option<Sighting>| {
            startable_rewake(s.conn(), &run, &at(&t0, secs), seen).unwrap()
        };

        assert_eq!(rewake(&s, 0, &mut seen), None);
        assert_eq!(rewake(&s, 90, &mut seen), None, "under 2 min");
        let first = rewake(&s, 120, &mut seen).expect("2 min with no worker on its way");
        assert_eq!(first.event, OutboxEvent::Startable);
        assert!(first.text.contains("Spawn: dev x1."), "{}", first.text);
        assert!(
            outbox::key(&run.run_id, &first)
                .starts_with(&format!("{}:startable:can-start:", run.run_id)),
            "{first:?}"
        );
        assert!(write(&mut s, &run, &first).is_some());

        for secs in [150, 180, 600, 1919] {
            assert_eq!(rewake(&s, secs, &mut seen), None, "{secs} s: back-off");
        }
        let again = rewake(&s, 1920, &mut seen).expect("30 min after the first");
        assert!(write(&mut s, &run, &again).is_some());
        assert_eq!(rewake(&s, 5519, &mut seen), None, "1 h after the second");
        assert!(rewake(&s, 5520, &mut seen).is_some());
        assert_eq!(rows(&s, &run, "startable"), 2);

        s.immediate(|tx| {
            tasks::add(
                tx,
                &run,
                &NewTask::work("b", "b.md", "dev"),
                Actor::Orchestrator,
            )
        })
        .unwrap();
        assert_eq!(rewake(&s, 5530, &mut seen), None, "the ready set changed");
        let second = rewake(&s, 5650, &mut seen).expect("2 min in the new ready set");
        assert!(second.text.contains("Spawn: dev x2."), "{}", second.text);
        assert!(write(&mut s, &run, &second).is_some());
        assert_eq!(rows(&s, &run, "startable"), 3);
    }

    #[test]
    fn fu_a07_a_change_outside_the_ready_set_sends_no_new_startable_wake() {
        let (_dir, mut s, run) = paused_world();
        let t0 = crate::clock::now();
        let nudge = |s: &Store, secs| startable_nudge(s.conn(), &run, &at(&t0, secs)).unwrap();
        let first = nudge(&s, 0).expect("T-1 can start");
        assert_eq!(
            first.text,
            "[horch] NOTE: Tasks can start: T-1. Spawn: dev x1."
        );
        assert!(write(&mut s, &run, &first).is_some());
        let other = s
            .immediate(|tx| {
                let mut b = NewTask::work("b", "b.md", "dev");
                b.blocked_by = vec!["T-1".into()];
                tasks::add(tx, &run, &b, Actor::Orchestrator)
            })
            .unwrap();
        s.immediate(|tx| tasks::cancel(tx, &other, "not needed"))
            .unwrap();
        assert_eq!(nudge(&s, 60), None, "the ready set is the same");
        assert_eq!(nudge(&s, 1799), None);
        assert!(nudge(&s, 1800).is_some(), "30 min later");
        s.immediate(|tx| {
            tasks::add(
                tx,
                &run,
                &NewTask::work("c", "c.md", "dev"),
                Actor::Orchestrator,
            )
        })
        .unwrap();
        let changed = nudge(&s, 61).expect("a new ready set sends at once");
        assert!(changed.text.contains("T-1, T-3"), "{}", changed.text);
    }

    #[test]
    fn trf_22_a_starting_or_claiming_worker_holds_the_rewake() {
        for status in ["spawning", "starting", "claiming"] {
            let (_dir, mut s, run) = paused_world();
            let t0 = crate::clock::now();
            let mut seen = None;
            worker(&mut s, &run, status);
            for secs in [0, 120, 300] {
                assert_eq!(
                    startable_rewake(s.conn(), &run, &at(&t0, secs), &mut seen).unwrap(),
                    None,
                    "a {status} worker is on its way"
                );
            }
            assert_eq!(seen, None);
        }
    }

    fn beat(
        s: &Store,
        run: &Run,
        at: &str,
        pane: &str,
        seen: &mut Option<Sighting>,
    ) -> Option<String> {
        let pane_status = |_: &str| Some(pane.to_string());
        let wake = heartbeat(s.conn(), run, at, None, &pane_status, seen).unwrap()?;
        let text = wake.text.clone();
        outbox::write_now(s, &run.run_id, |_| Ok(Some(wake))).unwrap();
        let sent = outbox::drain(s, outbox::Scope::Run(&run.run_id), |_| {
            Ok(outbox::Sent::Delivered)
        })
        .unwrap();
        assert_eq!(sent.delivered.len(), 1);
        Some(text)
    }

    fn with_orchestrator(s: &mut Store, run: &Run) -> Run {
        let w = worker(s, run, "working");
        for sql in [
            "UPDATE workers SET kind = 'orchestrator', pane_id = 'p1' WHERE worker_id = ?1",
            "UPDATE runs SET orchestrator_worker_id = ?1",
        ] {
            s.conn().execute(sql, [&w]).unwrap();
        }
        runs::get(s.conn(), &run.run_id).unwrap()
    }

    #[test]
    fn passes_every_30_s_send_1_heartbeat_per_period_and_hold_it_during_a_turn() {
        let (_dir, mut s, run) = paused_world();
        let run = with_orchestrator(&mut s, &run);
        let t0 = crate::clock::now();
        let mut seen = None;
        let mut sent = Vec::new();
        for secs in (0..=4200).step_by(RECONCILE_S as usize) {
            let pane = if secs < 720 { "working" } else { "idle" };
            let now = at(&t0, secs);
            startable_rewake(s.conn(), &run, &now, &mut seen).unwrap();
            if let Some(text) = beat(&s, &run, &now, pane, &mut seen) {
                sent.push((secs, text));
            }
        }
        let line = "[horch] NOTE: heartbeat: startable T-1".to_string();
        assert_eq!(sent, [(720, line.clone()), (2520, line)]);
    }

    #[test]
    fn a_pass_with_nothing_startable_keeps_the_heartbeat_period() {
        let (_dir, mut s, run) = world();
        s.conn()
            .execute("UPDATE tasks SET held_reason = 'x'", [])
            .unwrap();
        worker(&mut s, &run, "done");
        let t0 = crate::clock::now();
        let mut seen = None;
        for secs in (0..600).step_by(RECONCILE_S as usize) {
            startable_rewake(s.conn(), &run, &at(&t0, secs), &mut seen).unwrap();
            assert_eq!(beat(&s, &run, &at(&t0, secs), "idle", &mut seen), None);
        }
        assert_eq!(
            beat(&s, &run, &at(&t0, 600), "idle", &mut seen).as_deref(),
            Some("[horch] NOTE: heartbeat: operator T-1 held")
        );
    }

    #[test]
    fn trf_22_the_sent_startable_wake_keeps_the_back_off_after_a_restart() {
        let (_dir, mut s, run) = paused_world();
        let t0 = crate::clock::now();
        let first = startable_nudge(s.conn(), &run, &at(&t0, -100))
            .unwrap()
            .unwrap();
        write(&mut s, &run, &first).unwrap();

        let mut seen = None;
        for secs in [0, 120, 1699] {
            assert_eq!(
                startable_rewake(s.conn(), &run, &at(&t0, secs), &mut seen).unwrap(),
                None,
                "{secs} s"
            );
        }
        assert!(startable_rewake(s.conn(), &run, &at(&t0, 1700), &mut seen)
            .unwrap()
            .is_some());
    }

    #[test]
    fn fu_a04_an_operator_hold_is_not_an_attempt_hold() {
        let (_dir, s, run) = paused_world();
        let t = tasks::resolve(s.conn(), &run.run_id, "T-1").unwrap();
        tasks::hold(s.conn(), &t, "wait").unwrap();
        assert!(attempt_held(s.conn(), &run).unwrap().is_empty());
        let mut seen = None;
        assert_eq!(
            startable_rewake(s.conn(), &run, &crate::clock::now_stamp(), &mut seen).unwrap(),
            None
        );
        s.conn()
            .execute("UPDATE tasks SET held_reason = '2 attempts failed'", [])
            .unwrap();
        assert_eq!(attempt_held(s.conn(), &run).unwrap().len(), 1);
    }

    fn spawned(s: &mut Store, run: &Run, t0: &DateTime<Utc>, checkin: i64) -> String {
        let id = worker(s, run, "claiming");
        s.conn()
            .execute(
                "UPDATE workers SET spawned_at = ?2, last_checkin_at = ?3 WHERE worker_id = ?1",
                [&id, &at(t0, 0), &at(t0, checkin)],
            )
            .unwrap();
        id
    }

    #[test]
    fn trf_23_a_spawned_worker_with_no_claim_after_3_min_is_flagged_once() {
        let (_dir, mut s, run) = world();
        let t0 = crate::clock::now() - TimeDelta::seconds(1_000);
        let id = spawned(&mut s, &run, &t0, 170);

        assert!(unclaimed_spawns(s.conn(), &run, &at(&t0, 175))
            .unwrap()
            .is_empty());
        let late = unclaimed_spawns(s.conn(), &run, &at(&t0, 180)).unwrap();
        assert_eq!(late.len(), 1, "{late:?}");
        assert_eq!(late[0].worker.worker_id, id);
        assert_eq!(late[0].waited_s, 180);

        let wake = s
            .immediate(|tx| flag_unclaimed(tx, &run, &late[0], Some("idle")))
            .unwrap()
            .expect("the first flag");
        assert_eq!(wake.event, OutboxEvent::UnclaimedSpawn);
        assert_eq!(
            outbox::key(&run.run_id, &wake),
            format!("{}:unclaimed-spawn:asked:{id}", run.run_id)
        );
        assert!(
            wake.text.contains("has not claimed a task in 180s"),
            "{}",
            wake.text
        );
        assert!(wake.text.contains("herdr status idle"), "{}", wake.text);
        assert!(write(&mut s, &run, &wake).is_some());

        assert!(unclaimed_spawns(s.conn(), &run, &at(&t0, 200))
            .unwrap()
            .is_empty());
        assert_eq!(
            s.immediate(|tx| flag_unclaimed(tx, &run, &late[0], None))
                .unwrap(),
            None
        );
        s.conn()
            .execute(
                "UPDATE workers SET last_checkin_at = ?2 WHERE worker_id = ?1",
                [&id, &util::now()],
            )
            .unwrap();
        let swept = workers::sweep_preclaim(s.conn(), &run, &|_| true).unwrap();
        assert!(swept.is_empty(), "{swept:?}");
        assert_eq!(rows(&s, &run, "unclaimed-spawn"), 1);
    }

    #[test]
    fn trf_23_a_stale_or_claimed_worker_is_not_flagged() {
        let (_dir, mut s, run) = world();
        let t0 = crate::clock::now();
        spawned(&mut s, &run, &t0, 10);
        assert!(unclaimed_spawns(s.conn(), &run, &at(&t0, 300))
            .unwrap()
            .is_empty());
        let id = spawned(&mut s, &run, &t0, 290);
        s.conn()
            .execute(
                "UPDATE workers SET status = 'working' WHERE worker_id = ?1",
                [&id],
            )
            .unwrap();
        assert!(unclaimed_spawns(s.conn(), &run, &at(&t0, 300))
            .unwrap()
            .is_empty());
    }
}
