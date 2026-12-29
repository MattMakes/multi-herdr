use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::compaction::job::{self, JobFailure, JobOutcome, JobPlan, JobPorts, Step};
use horch_core::compaction::jobfile::{self, JobRecord, Started, JOB_FILE, LOG_FILE};
use horch_core::compaction::policy::{
    self, HandoffProblem, JobLiveness, LegacyWitness, RowState, EVENT_FAILED, EVENT_REQUESTED,
    EVENT_WARNED,
};
use horch_core::execution::legacy::Record;
use horch_core::execution::store::ExecutionStore;
use horch_core::harness::codex::PaneMode;
use horch_core::harness::HarnessKind;
use horch_core::ids::WorkspaceId;
use horch_core::messaging::delivery::{self, Readiness, Timing};
use horch_core::messaging::mail::{horch_line, is_note};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::messaging::post::{self, EventBy, Line, Sender};
use horch_core::prompts;
use horch_core::runtime::process::{spawn_detached, spawn_unattended};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::taskledger::compactions::{self, Finished};
use horch_core::taskledger::workers::{self, Worker};
use horch_core::telemetry::context::{read_current, CompactionMark, Reading};
use horch_core::telemetry::readers::Unreadable;
use horch_core::usage::Locations;
use horch_core::workspace::client::WorkspaceClient;
use horch_core::workspace::paneshell::shell_word;
use horch_core::workspace::PaneHost;
use rusqlite::Transaction;

use super::context::{self, build_row, record_kind, Row, Sources};
use super::mode;

pub const START_TIMEOUT: Duration = Duration::from_secs(30);

const START_POLL: Duration = Duration::from_millis(50);

pub const EXIT_REPORTED: u8 = 3;

const COMPACT_READY: &str = "COMPACT-READY";

const DECLINES: [&str; 3] = [
    "without the compaction",
    "without a compaction",
    "without compaction",
];

const EVENT_DECLINED: &str = "compact-declined";

const POLL: Duration = Duration::from_secs(2);
const IDLE_POLLS: u8 = 2;
const IDLE_TIMEOUT_S: u64 = 1800;
const RESEND_AFTER: Duration = Duration::from_secs(30);
const MARKER_TIMEOUT: Duration = Duration::from_secs(600);
const SETTLE_TIMEOUT: Duration = Duration::from_secs(600);
const READING_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactArgs {
    pub role: String,
    pub request: bool,
    pub force: bool,
    pub foreground: bool,
    pub timeout: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub code: u8,
    pub out: Vec<String>,
    pub err: Vec<String>,
}

impl Outcome {
    fn ok(line: String) -> Self {
        Outcome {
            code: 0,
            out: vec![line],
            err: vec![],
        }
    }

    fn refused(reason: impl std::fmt::Display) -> Self {
        Outcome {
            code: 1,
            out: vec![],
            err: vec![format!("horch compact: {reason}")],
        }
    }

    fn code(code: u8) -> Self {
        Outcome {
            code,
            ..Outcome::default()
        }
    }
}

fn why(e: anyhow::Error) -> String {
    format!("{e:#}")
}

pub(crate) struct Env<'a> {
    pub src: Sources<'a>,
    pub ws: &'a dyn WorkspaceClient,
    pub mailbox: &'a Mailbox,
    pub exe: PathBuf,
    pub start_timeout: Duration,
    pub mode_timing: mode::Timing,
}

impl Env<'_> {
    fn workspace(&self) -> &str {
        self.mailbox.workspace_id()
    }

    fn handoff(&self, role: &str) -> PathBuf {
        policy::handoff_path(&self.src.ctx.paths.state_root, self.workspace(), role)
    }

    fn job_dir(&self, role: &str) -> PathBuf {
        jobfile::job_dir(&self.src.ctx.paths.state_root, self.workspace(), role)
    }

    fn message(&self, key: &str, vars: &[(&str, &str)]) -> Result<String> {
        prompts::context_message(self.src.roster, key, &vars.iter().copied().collect())
    }

    fn failed_start_line(&self, role: &str, reason: &str, log: &Path) -> String {
        let role = shell_word(role);
        let log = log.display().to_string();
        self.message(
            "failed",
            &[
                ("role", &role),
                ("step", Step::Start.as_str()),
                ("reason", reason),
                ("log", &log),
            ],
        )
        .unwrap_or_else(|_| {
            format!(
                "[horch] BLOCKED: Compaction of {role} failed at step start: {reason}. Log: {log}. \
                 Run horch compact {role} --request, or use horch ledger handoff."
            )
        })
    }
}

pub fn compact(ctx: &RuntimeContext, args: &CompactArgs) -> Result<ExitCode> {
    let mailbox = match Mailbox::resolve_in(&PaneHost::of(ctx), ctx) {
        Ok(m) => m,
        Err(e) => return Ok(print(Outcome::refused(format!("{e:#}")))),
    };
    let herdr = PaneHost::for_workspace(ctx, mailbox.workspace_id());
    let ledger = ExecutionStore::open_in(ctx)?;
    let roster = match super::load_roster_unwarned(ctx, None) {
        Ok(r) => r,
        Err(_) => horch_core::roster::Roster::builtin()?,
    };
    let loc = Locations::from_context(ctx);
    let cache = context::cache_dir(ctx);
    let env = Env {
        src: Sources {
            ctx,
            ledger: &ledger,
            roster: &roster,
            loc: &loc,
            cache_dir: &cache,
        },
        ws: &herdr,
        mailbox: &mailbox,
        exe: ctx.bins.exe()?,
        start_timeout: START_TIMEOUT,
        mode_timing: mode::Timing::DEFAULT,
    };
    Ok(print(run(&env, args)))
}

pub fn worker_note_context(ctx: &RuntimeContext, text: &str) -> Result<()> {
    on_worker_row(ctx, |src, row| {
        if let Some(line) = super::messaging::note_check(src, &row.record.record_id)? {
            println!("{line}");
            return Ok(());
        }
        let names_handoff = text.contains(&policy::handoff_file_name(&row.record.role));
        if !names_handoff || !waits_for_horch(row) {
            return Ok(());
        }
        with_env(src, |env| {
            warn_unrecorded(handoff_file(src, &row.record).and_then(|(path, _)| {
                in_task_ledger(env, &row.record, |tx, worker| {
                    compactions::ready(tx, worker, &path)
                })
            }));
            start_for_ready_worker(env, row);
        })
    })
}

fn waits_for_horch(row: &Row) -> bool {
    let over = row.tokens().is_some_and(|tokens| tokens >= row.threshold);
    row.record.execution_status().is_live()
        && row.job != JobLiveness::Live
        && policy::open_ask(&row.record.history).is_some()
        && (over || compacted_by_harness(row))
}

fn compacted_by_harness(row: &Row) -> bool {
    row.reading.as_ref().is_ok_and(|reading| {
        policy::native_compaction_answers_ask(&row.record.history, reading, row.threshold)
    })
}

fn start_for_ready_worker(env: &Env, row: &Row) {
    let role = &row.record.role;
    let outcome = schedule(
        env,
        &CompactArgs {
            role: role.clone(),
            request: false,
            force: false,
            foreground: false,
            timeout: None,
        },
    );
    let scheduled = outcome.code == 0 && outcome.out.iter().any(|s| s.contains(" scheduled;"));
    if scheduled && !compacted_by_harness(row) {
        let line = format!("[horch] compaction started for {role}");
        if let Err(error) = report(env, &line) {
            eprintln!("horch: {line}; orchestrator notification failed: {error:#}");
        }
    }
    let _ = print(outcome);
}

fn on_worker_row(
    ctx: &RuntimeContext,
    act: impl FnOnce(&Sources, &Row) -> Result<()>,
) -> Result<()> {
    let Some(record_id) = ctx.worker.as_ref().and_then(|w| w.record_id.as_deref()) else {
        return Ok(());
    };
    let ledger = ExecutionStore::open_in(ctx)?;
    let record = ledger.get(record_id)?;
    let roster = super::load_roster_unwarned(ctx, None)
        .or_else(|_| horch_core::roster::Roster::builtin())?;
    let loc = Locations::from_context(ctx);
    let cache = context::cache_dir(ctx);
    let src = Sources {
        ctx,
        ledger: &ledger,
        roster: &roster,
        loc: &loc,
        cache_dir: &cache,
    };
    let row = build_row(
        &src,
        record,
        ctx.herdr.workspace.as_ref().map(|w| w.as_str()),
    );
    act(&src, &row)
}

fn with_env(src: &Sources, act: impl FnOnce(&Env)) -> Result<()> {
    let ctx = src.ctx;
    let herdr = PaneHost::of(ctx);
    let mailbox = Mailbox::resolve_in(&herdr, ctx)?;
    act(&Env {
        src: Sources { ..*src },
        ws: &herdr,
        mailbox: &mailbox,
        exe: ctx.bins.exe()?,
        start_timeout: START_TIMEOUT,
        mode_timing: mode::Timing::DEFAULT,
    });
    Ok(())
}

pub fn record_ready_line(ctx: &RuntimeContext, to_role: &str, line: &str) {
    if to_role != "orchestrator" {
        return;
    }
    if let Some((_, rest)) = line.split_once(COMPACT_READY) {
        warn_unrecorded(record_ready(ctx, rest));
        if let Err(error) = continue_ready_worker(ctx) {
            eprintln!("horch tell: context follow-up: {error:#}");
        }
    } else if declines_the_compaction(line) {
        if let Err(error) = record_declined(ctx, line) {
            eprintln!("horch tell: the declined compaction is not recorded: {error:#}");
        }
    }
}

fn declines_the_compaction(line: &str) -> bool {
    let line_lower = line.to_lowercase();
    is_note(line)
        && DECLINES
            .iter()
            .any(|declines| line_lower.contains(declines))
}

fn record_declined(ctx: &RuntimeContext, line: &str) -> Result<()> {
    on_worker_row(ctx, |src, row| {
        if row.job != JobLiveness::Live {
            return Ok(());
        }
        src.ledger
            .append(&row.record.record_id, EVENT_DECLINED, line)
    })
}

fn continue_ready_worker(ctx: &RuntimeContext) -> Result<()> {
    on_worker_row(ctx, |src, row| {
        if !waits_for_horch(row) {
            return Ok(());
        }
        with_env(src, |env| start_for_ready_worker(env, row))
    })
}

fn record_ready(ctx: &RuntimeContext, after_keyword: &str) -> Result<()> {
    let Some(worker_id) = super::taskledger::worker_id_opt(ctx) else {
        return Ok(());
    };
    let Some(mut store) = taskledger::open_existing(ctx)? else {
        return Ok(());
    };
    let Some(worker) = workers::find(store.conn(), &worker_id)? else {
        return Ok(());
    };
    let handoff = named_file(after_keyword).unwrap_or_else(|| {
        policy::handoff_path(
            &ctx.paths.state_root,
            worker.workspace_id.as_deref().unwrap_or_default(),
            worker.label(),
        )
    });
    store.immediate(|tx| compactions::ready(tx, &worker, &handoff))
}

fn named_file(text: &str) -> Option<PathBuf> {
    let name = text.split_whitespace().next()?;
    [name, name.trim_end_matches('.')]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

fn print(o: Outcome) -> ExitCode {
    for l in &o.out {
        println!("{l}");
    }
    for l in &o.err {
        eprintln!("{l}");
    }
    ExitCode::from(o.code)
}

pub(crate) fn run(env: &Env, args: &CompactArgs) -> Outcome {
    if args.request {
        request(env, &args.role)
    } else if args.foreground {
        foreground(env, args)
    } else {
        schedule(env, args)
    }
}

struct Target {
    row: Row,
    pane: String,
}

fn target(env: &Env, role: &str) -> Result<Target, String> {
    target_for(env, role, true)
}

fn repeat_refusal(t: &Target, role: &str, plan_override: bool) -> Option<String> {
    let history = &t.row.record.history;
    let last = t.row.last_compaction();
    if plan_override || !policy::already_asked(history, last) {
        return None;
    }
    if matches!(
        t.row.state,
        RowState::RequestStale | RowState::CompactFailed
    ) {
        let asks = policy::request_count(history, last);
        return (asks >= policy::MAX_REQUESTS)
            .then(|| format!("already asked {role} {asks} times; use the fresh route"));
    }
    let at = policy::asked_at(history)
        .map(|s| horch_core::clock::stamp(DateTime::<Utc>::from(s)))
        .unwrap_or_else(|| "an earlier time".into());
    Some(format!("already asked {role} at {at}"))
}

fn target_for(env: &Env, role: &str, need_command: bool) -> Result<Target, String> {
    let record = env
        .src
        .ledger
        .live_for_role(role, Some(env.workspace()))
        .map_err(|e| format!("{e:#}"))?
        .ok_or_else(|| {
            format!(
                "no live record for role {role} in workspace {}",
                env.workspace()
            )
        })?;
    let pane = mode::pane_of_record(env.mailbox, &record)?;
    let kind = record_kind(&record);
    let usable = if need_command {
        kind.capabilities().compaction.has_command()
    } else {
        kind != HarnessKind::None
    };
    if !usable {
        return Err(format!(
            "role {role} runs harness {}, which has no compact command",
            kind.as_str()
        ));
    }
    let row = build_row(&env.src, record, Some(env.workspace()));
    Ok(Target { row, pane })
}

fn route_and_handoff(env: &Env, t: &Target, force: bool) -> Result<(), String> {
    if force {
        Ok(())
    } else if let Some(reason) = handoff_route(env, t) {
        Err(reason)
    } else if !env.src.roster.compacts_in_place(t.row.kind) && !compacted_by_harness(&t.row) {
        Err(format!(
            "refused: {} uses the fresh route; tell {} to run horch done",
            t.row.kind.as_str(),
            t.row.record.role
        ))
    } else {
        check_handoff(env, t)
    }
}

fn handoff_route(env: &Env, t: &Target) -> Option<String> {
    (t.row.state == RowState::Handoff).then(|| {
        let role = &t.row.record.role;
        format!(
            "refused: {role} is still over its threshold after 1 compaction; \
             use the handoff route: {role} writes {} and runs horch ledger handoff",
            env.handoff(role).display()
        )
    })
}

fn check_handoff(env: &Env, t: &Target) -> Result<(), String> {
    let (path, mtime) = handoff_file(&env.src, &t.row.record).map_err(why)?;
    let asked = policy::asked_at(&t.row.record.history);
    policy::handoff_fresh(mtime, asked, SystemTime::now())
        .map_err(|p| handoff_problem_text(&path, p))
}

fn handoff_problem_text(path: &Path, p: HandoffProblem) -> String {
    let path = path.display();
    match p {
        HandoffProblem::Missing => format!("refused: handoff {path} is missing"),
        HandoffProblem::BeforeAsk { asked_at } => {
            format!("refused: handoff {path} is older than the request at {asked_at}")
        }
        HandoffProblem::Stale { minutes } => {
            format!("refused: handoff {path} is {minutes} minutes old (limit 60)")
        }
    }
}

fn handoff_file(src: &Sources, record: &Record) -> Result<(PathBuf, Option<SystemTime>)> {
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let current = context::record_handoff(src.ctx, record);
    let legacy = context::record_legacy_handoff(src.ctx, record);
    let (at, legacy_at) = (mtime(&current), mtime(&legacy));
    let witness = legacy_witness(src, record)?;
    Ok(if policy::legacy_counts(at, legacy_at, witness) {
        (legacy, legacy_at)
    } else {
        (current, at)
    })
}

fn legacy_witness(src: &Sources, record: &Record) -> Result<LegacyWitness> {
    let Some(started) = policy::session_start(Some(&record.created_at)) else {
        return Ok(LegacyWitness::default());
    };
    let workdir = context::record_workdir(src.ctx, record);
    let others = src
        .ledger
        .read()
        .context("reading the session ledger for other sessions of the role")?;
    let rival = others
        .iter()
        .filter(|o| o.record_id != record.record_id && o.role == record.role)
        .filter(|o| context::record_workdir(src.ctx, o) == workdir)
        .any(|o| {
            let other_started = policy::session_start(Some(&o.created_at));
            policy::is_rival(started, other_started, o.execution_status().is_live())
        });
    Ok(LegacyWitness {
        started: Some(started),
        rival,
    })
}

fn request(env: &Env, role: &str) -> Outcome {
    let t = match request_target(env, role) {
        Ok(t) => t,
        Err(reason) => return Outcome::refused(reason),
    };
    if let Some(reason) = handoff_route(env, &t) {
        return refuse(env, &t, reason);
    }
    let asked = already_asked_line(env, &t, role).map_or_else(|| send_request(env, &t, role), Ok);
    asked.map_or_else(Outcome::refused, Outcome::ok)
}

fn request_target(env: &Env, role: &str) -> Result<Target, String> {
    if role == "orchestrator" {
        Err(
            "refused: the orchestrator is not asked; it compacts itself at its stopping point"
                .into(),
        )
    } else {
        target_for(env, role, false)
    }
}

fn read_only(env: &Env, t: &Target) -> bool {
    mode::is_plan_pane(env.src.roster, &t.row.record)
        && mode::current_mode(&t.row.record.history) == PaneMode::Plan
}

fn already_asked_line(env: &Env, t: &Target, role: &str) -> Option<String> {
    let warned_only = t
        .row
        .record
        .history
        .iter()
        .rev()
        .find(|e| e.event == EVENT_REQUESTED || e.event == EVENT_WARNED)
        .is_some_and(|e| e.event == EVENT_WARNED);
    repeat_refusal(t, role, read_only(env, t) && warned_only)
}

fn send_request(env: &Env, t: &Target, role: &str) -> Result<String, String> {
    let record = &t.row.record;
    let tokens = t
        .row
        .tokens()
        .map_or_else(|| "unknown".to_string(), |n| n.to_string());
    let threshold = t.row.threshold.to_string();
    let handoff = env.handoff(role).display().to_string();
    let line = env
        .message(
            "request",
            &[
                ("role", role),
                ("tokens", &tokens),
                ("threshold", &threshold),
                ("handoff", &handoff),
            ],
        )
        .map_err(why)?;
    if read_only(env, t) {
        switch_mode(env, t, PaneMode::Write).map_err(|e| {
            let typed = matches!(e, mode::SwitchError::Failed(_));
            let reason = format!("switching {role} to write: {e}");
            if typed {
                back_in_plan_mode(env, t, reason)
            } else {
                reason
            }
        })?;
    }
    delivery::send_line_when_ready(
        env.ws,
        &t.pane,
        &line,
        Duration::ZERO,
        &Readiness::DEFAULT,
        &Timing::DEFAULT,
    )
    .map_err(|e| back_in_plan_mode(env, t, why(e)))?;
    env.src
        .ledger
        .append(
            &record.record_id,
            EVENT_REQUESTED,
            &format!("tokens {tokens} threshold {threshold}"),
        )
        .map_err(why)?;
    warn_unrecorded(in_task_ledger(env, record, |tx, worker| {
        compactions::requested(tx, worker, t.row.tokens(), t.row.threshold)
    }));
    Ok(format!("asked {role} to write {handoff}"))
}

fn switch_mode(env: &Env, t: &Target, mode: PaneMode) -> Result<(), mode::SwitchError> {
    mode::switch_record(
        env.src.ledger,
        env.ws,
        &t.row.record,
        &t.pane,
        mode,
        &env.mode_timing,
    )
}

fn back_in_plan_mode(env: &Env, t: &Target, reason: String) -> String {
    let record = &t.row.record;
    if !mode::is_plan_pane(env.src.roster, record) {
        return reason;
    }
    match switch_mode(env, t, PaneMode::Plan) {
        Ok(()) => reason,
        Err(e) => format!(
            "{reason}; switching back to plan: {e}; {}",
            plan_mode_by_hand(&record.role)
        ),
    }
}

fn plan_mode_by_hand(role: &str) -> String {
    format!("run horch mode {} plan", shell_word(role))
}

fn plan_pane_in_write_mode(src: &Sources, record: &Record) -> Option<Record> {
    let now = src
        .ledger
        .get(&record.record_id)
        .unwrap_or_else(|_| record.clone());
    let writes =
        mode::is_plan_pane(src.roster, &now) && mode::current_mode(&now.history) == PaneMode::Write;
    writes.then_some(now)
}

pub(crate) fn plan_mode_at_the_next_stop(
    src: &Sources,
    exe: &Path,
    record: &Record,
    workspace: &str,
    log_dir: &Path,
) -> Option<String> {
    let role = plan_pane_in_write_mode(src, record)?.role;
    let by_hand = plan_mode_by_hand(&role);
    let switching = horch_child(src.ctx, exe, workspace, log_dir).and_then(|mut cmd| {
        cmd.args(["mode", &role, "plan", "--timeout"])
            .arg(IDLE_TIMEOUT_S.to_string());
        spawn_unattended(&mut cmd).with_context(|| format!("starting {}", exe.display()))
    });
    Some(match switching {
        Ok(_) => format!(
            "horch puts the pane back in plan mode at its next stop. If the pane has no stop in {} min, {by_hand}",
            IDLE_TIMEOUT_S / 60
        ),
        Err(e) => format!("the pane is still in write mode ({e:#}): {by_hand}"),
    })
}

fn schedule(env: &Env, args: &CompactArgs) -> Outcome {
    let role = &args.role;
    let dir = env.job_dir(role);
    match target(env, role) {
        Err(reason) => Outcome::refused(reason),
        Ok(t) if t.row.job == JobLiveness::Live => {
            Outcome::ok(already_running(role, &dir.join(LOG_FILE)))
        }
        Ok(t) if !args.force && already_continued(env, &t.row) => Outcome::ok(format!(
            "{role} already continued from its handoff after its compaction"
        )),
        Ok(t) => match route_and_handoff(env, &t, args.force) {
            Ok(()) => start(env, args, &t.row.record, &dir),
            Err(reason) => refuse(env, &t, reason),
        },
    }
}

fn already_continued(env: &Env, row: &Row) -> bool {
    let under = row.tokens().is_none_or(|tokens| tokens < row.threshold);
    under
        && handoff_file(&env.src, &row.record)
            .is_ok_and(|(_, written)| policy::resumed_with_handoff(&row.record.history, written))
}

fn refuse(env: &Env, t: &Target, reason: String) -> Outcome {
    warn_unrecorded(in_task_ledger(env, &t.row.record, |tx, worker| {
        compactions::refused(tx, worker, &reason)
    }));
    Outcome::refused(reason)
}

fn note_failed_start(env: &Env, record: &Record, reason: &str) {
    warn_unrecorded(in_task_ledger(env, record, |tx, worker| {
        let reason = format!("step {}: {reason}", Step::Start);
        compactions::failed(tx, worker, None, &reason)
    }));
}

fn in_task_ledger(
    env: &Env,
    record: &Record,
    write: impl FnOnce(&Transaction, &Worker) -> Result<()>,
) -> Result<()> {
    let Some(mut store) = taskledger::open_existing(env.src.ctx)? else {
        return Ok(());
    };
    store.immediate(|tx| {
        compactions::worker_of_session(tx, &record.record_id, &record.role, env.workspace())?
            .map_or(Ok(()), |worker| write(tx, &worker))
    })
}

fn warn_unrecorded(recorded: Result<()>) {
    if let Err(error) = recorded {
        eprintln!("horch: the task ledger did not record the compaction: {error:#}");
    }
}

fn already_running(role: &str, log: &Path) -> String {
    format!(
        "compaction of {role} already running; log {}",
        log.display()
    )
}

fn start(env: &Env, args: &CompactArgs, record: &Record, dir: &Path) -> Outcome {
    let role = &args.role;
    let log = dir.join(LOG_FILE);
    let mut child: Option<Child> = None;
    let started = jobfile::start_locked(dir, || {
        let c = spawn_child(env, args, dir)?;
        let pid = c.id();
        child = Some(c);
        Ok(pid)
    });
    spawned(env, dir, role, &log, started, child)
        .unwrap_or_else(|reason| start_failed(env, role, record, dir, &log, &reason))
}

fn spawned(
    env: &Env,
    dir: &Path,
    role: &str,
    log: &Path,
    started: Result<Started>,
    child: Option<Child>,
) -> Result<Outcome, String> {
    match (started, child) {
        (Ok(Started::AlreadyRunning), _) => Ok(Outcome::ok(already_running(role, log))),
        (Ok(Started::Spawned { .. }), Some(child)) => match handshake(env, dir, child) {
            Handshake::Scheduled => Ok(Outcome::ok(format!(
                "compaction of {role} scheduled; log {}",
                log.display()
            ))),
            Handshake::AlreadyRunning => Ok(Outcome::ok(already_running(role, log))),
            Handshake::Reported(line) => Ok(Outcome {
                code: 1,
                out: vec![line],
                err: vec![],
            }),
            Handshake::Failed(reason) => Err(reason),
        },
        (Ok(Started::Spawned { .. }), None) => Err("the job was not spawned".to_string()),
        (Err(e), _) => Err(why(e)),
    }
}

fn start_failed(
    env: &Env,
    role: &str,
    record: &Record,
    dir: &Path,
    log: &Path,
    reason: &str,
) -> Outcome {
    jobfile::clear_on_exit(dir);
    let reason = &failed_start_reason(env, record, dir, reason);
    let text = format!("step {}: {reason}", Step::Start);
    let _ = env
        .src
        .ledger
        .append(&record.record_id, EVENT_FAILED, &text);
    note_failed_start(env, record, reason);
    let line = env.failed_start_line(role, reason, log);
    Outcome {
        code: 1,
        out: vec![line],
        err: vec![],
    }
}

fn failed_start_reason(env: &Env, record: &Record, dir: &Path, reason: &str) -> String {
    match plan_mode_at_the_next_stop(&env.src, &env.exe, record, env.workspace(), dir) {
        Some(follow_up) => format!("{reason}; {follow_up}"),
        None => reason.to_string(),
    }
}

fn spawn_child(env: &Env, args: &CompactArgs, dir: &Path) -> Result<Child> {
    let mut cmd = horch_child(env.src.ctx, &env.exe, env.workspace(), dir)?;
    cmd.args(["compact", &args.role, "--foreground"]);
    if args.force {
        cmd.arg("--force");
    }
    if let Some(n) = args.timeout {
        cmd.args(["--timeout", &n.to_string()]);
    }
    spawn_detached(&mut cmd).with_context(|| format!("starting {}", env.exe.display()))
}

fn horch_child(
    ctx: &RuntimeContext,
    exe: &Path,
    workspace: &str,
    log_dir: &Path,
) -> Result<Command> {
    let log = open_log(&log_dir.join(LOG_FILE))?;
    let mut cmd = Command::new(exe);
    cmd.current_dir(ctx.paths.project().unwrap_or_else(|_| PathBuf::from(".")))
        .stdin(Stdio::null())
        .stdout(log.try_clone().context("duplicating the job log")?)
        .stderr(log)
        .env("HORCH_STATE_DIR", &ctx.paths.state_root)
        .env("HORCH_WORKSPACE_ID", workspace);
    if let Ok(project) = ctx.paths.project() {
        cmd.env("HORCH_PROJECT_DIR", project);
    }
    Ok(cmd)
}

fn open_log(path: &Path) -> Result<std::fs::File> {
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, horch_core::fsx::PRIVATE_FILE);
    opts.open(path)
        .with_context(|| format!("opening {}", path.display()))
}

enum Handshake {
    Scheduled,
    AlreadyRunning,
    Reported(String),
    Failed(String),
}

fn handshake(env: &Env, dir: &Path, mut child: Child) -> Handshake {
    let begin = Instant::now();
    let h = loop {
        if let Some(h) = poll(env, dir, &mut child, begin) {
            break h;
        }
        std::thread::sleep(START_POLL);
    };
    if matches!(h, Handshake::Scheduled) {
        reap(child);
    }
    h
}

fn poll(env: &Env, dir: &Path, child: &mut Child, begin: Instant) -> Option<Handshake> {
    if job_started(dir) {
        return Some(Handshake::Scheduled);
    }
    match child.try_wait() {
        Ok(Some(status)) => Some(exited(dir, status)),
        Err(e) => Some(Handshake::Failed(format!("waiting for the job: {e}"))),
        Ok(None) if begin.elapsed() >= env.start_timeout => Some(timed_out(env, child)),
        Ok(None) => None,
    }
}

fn exited(dir: &Path, status: ExitStatus) -> Handshake {
    if job_started(dir) {
        return Handshake::Scheduled;
    }
    match status.code() {
        Some(0) => Handshake::AlreadyRunning,
        Some(c) if c == i32::from(EXIT_REPORTED) => last_blocked_line(&dir.join(LOG_FILE))
            .map_or_else(
                || Handshake::Failed(format!("the job exited with {c} and no report in its log")),
                Handshake::Reported,
            ),
        Some(c) => Handshake::Failed(format!("the job exited with {c} before it started")),
        None => Handshake::Failed("the job exited with a signal before it started".into()),
    }
}

fn timed_out(env: &Env, child: &mut Child) -> Handshake {
    let _ = child.kill();
    let _ = child.wait();
    Handshake::Failed(format!(
        "the job did not start in {} s",
        env.start_timeout.as_secs_f64()
    ))
}

fn reap(mut child: Child) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

fn job_started(dir: &Path) -> bool {
    std::fs::read(dir.join(JOB_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<JobRecord>(&b).ok())
        .is_some_and(|j| j.step != Step::Start.as_str())
}

fn last_blocked_line(log: &Path) -> Option<String> {
    let text = std::fs::read_to_string(log).ok()?;
    text.lines()
        .rev()
        .find_map(|l| l.find("[horch] BLOCKED:").map(|i| l[i..].to_string()))
}

enum Stop {
    Duplicate,
    Refused {
        record: Option<Box<Record>>,
        why: String,
        clear: bool,
    },
}

impl Stop {
    fn refused(record: Option<&Record>, why: String, clear: bool) -> Stop {
        Stop::Refused {
            record: record.cloned().map(Box::new),
            why,
            clear,
        }
    }
}

fn foreground(env: &Env, args: &CompactArgs) -> Outcome {
    let role = &args.role;
    let dir = env.job_dir(role);
    let log = dir.join(LOG_FILE);
    let record = env
        .src
        .ledger
        .live_for_role(role, Some(env.workspace()))
        .ok()
        .flatten();
    let mut job = new_job(role, record.as_ref());
    match prepare(env, args, &dir, record.as_ref(), &mut job) {
        Ok((t, plan)) => run_job(env, &t, &plan, &dir, args.force, job),
        Err(Stop::Duplicate) => Outcome::code(0),
        Err(Stop::Refused { record, why, clear }) => {
            if clear {
                jobfile::clear_on_exit(&dir);
            }
            refuse_child(env, role, record.as_deref(), &log, &why)
        }
    }
}

fn new_job(role: &str, record: Option<&Record>) -> JobRecord {
    JobRecord {
        v: jobfile::JOB_VERSION,
        role: role.into(),
        record_id: record.map(|r| r.record_id.clone()).unwrap_or_default(),
        started_at: horch_core::clock::stamp(Utc::now()),
        step: Step::Start.as_str().into(),
    }
}

fn prepare(
    env: &Env,
    args: &CompactArgs,
    dir: &Path,
    record: Option<&Record>,
    job: &mut JobRecord,
) -> Result<(Target, JobPlan), Stop> {
    create_job_file(dir, record, job)?;
    let (t, plan) = target(env, &args.role)
        .and_then(|t| {
            route_and_handoff(env, &t, args.force)?;
            let plan = plan_for(env, &t, args.timeout).map_err(why)?;
            Ok((t, plan))
        })
        .map_err(|reason| Stop::refused(record, reason, true))?;
    job.step = Step::WaitIdle.as_str().into();
    jobfile::write_step(dir, job).map_err(|e| Stop::refused(Some(&t.row.record), why(e), true))?;
    Ok((t, plan))
}

fn create_job_file(dir: &Path, record: Option<&Record>, job: &JobRecord) -> Result<(), Stop> {
    horch_core::fsx::ensure_private_dir(dir)
        .map_err(|e| Stop::refused(record, format!("{e:#}"), false))?;
    jobfile::create_job(dir, job).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            Stop::Duplicate
        } else {
            let reason = format!("creating {}: {e}", dir.join(JOB_FILE).display());
            Stop::refused(record, reason, false)
        }
    })
}

fn run_job(
    env: &Env,
    t: &Target,
    plan: &JobPlan,
    dir: &Path,
    forced: bool,
    job: JobRecord,
) -> Outcome {
    let beat = horch_core::heartbeat::start(dir);
    let ports = Ports {
        env,
        record: &t.row.record,
        threshold: t.row.threshold,
        forced,
        host: PaneHost::for_workspace(env.src.ctx, env.workspace()),
        pane: &t.pane,
        log: &dir.join(LOG_FILE),
        dir,
        job: RefCell::new(job),
        begin: Instant::now(),
    };
    let result = job::run(&ports, plan);
    if !ports.pane_ended() {
        let follow_up =
            plan_mode_at_the_next_stop(&env.src, &env.exe, ports.record, env.workspace(), dir);
        if let Some(text) = follow_up {
            append_log(ports.log, Step::RestoreMode, &text);
        }
    }
    beat.stop();
    jobfile::clear_on_exit(dir);
    match result {
        Ok(_) => Outcome::code(0),
        Err(_) => Outcome::code(EXIT_REPORTED),
    }
}

fn refuse_child(
    env: &Env,
    role: &str,
    record: Option<&Record>,
    log: &Path,
    reason: &str,
) -> Outcome {
    let reason = &record.map_or_else(
        || reason.to_string(),
        |r| failed_start_reason(env, r, &env.job_dir(role), reason),
    );
    if let Some(r) = record {
        let _ = env.src.ledger.append(
            &r.record_id,
            EVENT_FAILED,
            &format!("step {}: {reason}", Step::Start),
        );
        note_failed_start(env, r, reason);
    }
    let line = env.failed_start_line(role, reason, log);
    append_log(log, Step::Start, &line);
    if worker_is_gone(env, role) {
        append_log(log, Step::Start, "not sent: the worker is gone");
    } else if let Err(e) = report(env, &line) {
        append_log(log, Step::Start, &format!("not sent: {e:#}"));
    }
    Outcome::code(EXIT_REPORTED)
}

fn worker_is_gone(env: &Env, role: &str) -> bool {
    match env.src.ledger.live_for_role(role, Some(env.workspace())) {
        Err(_) => false,
        Ok(None) => true,
        Ok(Some(_)) => env.mailbox.pane_for(role).is_none_or(|pane| {
            PaneHost::for_workspace(env.src.ctx, env.workspace()).pane_ended(&pane)
        }),
    }
}

fn report(env: &Env, line: &str) -> Result<()> {
    let sent = mail_from_horch(env, "orchestrator", line);
    let pane = env
        .mailbox
        .pane_for("orchestrator")
        .context("no orchestrator is registered in this workspace; the line is queued as mail")?;
    let Err(error) = sent else {
        return Ok(());
    };
    eprintln!("horch: queueing the line as mail failed: {error:#}");
    delivery::send_line_when_ready(
        env.ws,
        &pane,
        &horch_line(line),
        Duration::ZERO,
        &Readiness::DEFAULT,
        &Timing::DEFAULT,
    )
}

fn mail_from_horch(env: &Env, role: &str, line: &str) -> Result<()> {
    let ctx = env
        .src
        .ctx
        .in_workspace(Some(WorkspaceId::new(env.workspace())?));
    let line = Line {
        from: Sender::Horch,
        to: role,
        text: line,
        event: EventBy::Post,
    };
    post::send(&ctx, &line).map(|_| ())
}

fn append_log(log: &Path, step: Step, text: &str) {
    if let Ok(mut f) = open_log(log) {
        let _ = writeln!(f, "{} {step} {text}", horch_core::clock::stamp(Utc::now()));
    }
}

fn plan_for(env: &Env, t: &Target, timeout: Option<u64>) -> Result<JobPlan> {
    let record = &t.row.record;
    let role = record.role.as_str();
    let handoff = env.handoff(role).display().to_string();
    let log = env.job_dir(role).join(LOG_FILE).display().to_string();
    let key = if record.is_orchestrator() {
        "instructions-orchestrator"
    } else {
        "instructions"
    };
    let caps = t.row.kind.capabilities().compaction;
    let instructions = env.message(key, &[("role", role), ("handoff", &handoff)])?;
    let compact_line = policy::compact_line(caps, &instructions)
        .with_context(|| format!("harness {} has no compact line", t.row.kind.as_str()))?;
    Ok(JobPlan {
        compact_line,
        max_sends: caps.max_sends,
        resume_line: env.message(
            if record.is_orchestrator() {
                "resume-orchestrator"
            } else {
                "resume"
            },
            &[("role", role), ("handoff", &handoff)],
        )?,
        reported_tmpl: env.message(
            "reported",
            &[
                ("role", role),
                ("pre", "{pre}"),
                ("post", "{post}"),
                ("handoff", &handoff),
            ],
        )?,
        failed_tmpl: env.message(
            "failed",
            &[
                ("role", role),
                ("step", "{step}"),
                ("reason", "{reason}"),
                ("log", &log),
            ],
        )?,
        handoff,
        role: role.into(),
        harness: t.row.kind.as_str().into(),
        failure_lines: caps.failure_lines.iter().map(|s| s.to_string()).collect(),
        log_path: log,
        poll: POLL,
        idle_polls: IDLE_POLLS,
        idle_timeout: Duration::from_secs(timeout.unwrap_or(IDLE_TIMEOUT_S)),
        resend_after: RESEND_AFTER,
        marker_timeout: MARKER_TIMEOUT,
        settle_timeout: SETTLE_TIMEOUT,
        reading_timeout: READING_TIMEOUT,
    })
}

struct Ports<'a> {
    env: &'a Env<'a>,
    record: &'a Record,
    threshold: u64,
    forced: bool,
    host: PaneHost,
    pane: &'a str,
    log: &'a Path,
    dir: &'a Path,
    job: RefCell<JobRecord>,
    begin: Instant,
}

impl Ports<'_> {
    fn declined(&self) -> Option<String> {
        let job = self.job.borrow();
        if job.step != Step::WaitIdle.as_str() {
            return None;
        }
        let started = horch_core::clock::parse(&job.started_at)?;
        let record = self.env.src.ledger.get(&self.record.record_id).ok()?;
        record
            .history
            .into_iter()
            .rev()
            .find(|e| e.event == EVENT_DECLINED)
            .filter(|e| horch_core::clock::parse(&e.at).is_some_and(|at| at >= started))
            .map(|e| e.text)
    }

    fn declined_line(&self, answer: &str) -> String {
        format!(
            "[horch] NOTE: {} declined the compaction and goes on with its task. \
             No action is necessary. It said: \"{answer}\". Log: {}.",
            self.record.role,
            self.log.display()
        )
    }
}

impl JobPorts for Ports<'_> {
    fn pane_status(&self) -> Result<Option<String>> {
        Ok(self.env.ws.pane_get(self.pane)?.agent_status)
    }

    fn pane_ended(&self) -> bool {
        self.host.pane_ended(self.pane)
    }

    fn send(&self, line: &str) -> Result<()> {
        delivery::send_line(self.env.ws, self.pane, line)
    }

    fn pane_text(&self) -> Result<String> {
        self.env.ws.pane_read(self.pane, "recent-unwrapped")
    }

    fn reading(&self) -> Result<Reading, Unreadable> {
        let sid = self
            .env
            .src
            .ledger
            .get(&self.record.record_id)
            .ok()
            .and_then(|r| r.session_id)
            .or_else(|| self.record.session_id.clone());
        read_current(
            self.env.src.loc,
            self.env.src.cache_dir,
            &self.record.agent,
            sid.as_deref(),
        )
    }

    fn native_compaction(&self) -> Option<CompactionMark> {
        let record = self.env.src.ledger.get(&self.record.record_id).ok()?;
        let reading = self.reading().ok()?;
        let asked = policy::open_ask(&record.history).filter(|_| !self.forced);
        let from = asked.or_else(|| horch_core::clock::parse(&self.job.borrow().started_at))?;
        policy::compacted_since(from, &reading, self.threshold)
            .then_some(reading.last_compaction)
            .flatten()
    }

    fn record_event(&self, event: &str, text: &str) -> Result<()> {
        self.env
            .src
            .ledger
            .append(&self.record.record_id, event, text)
    }

    fn record_result(
        &self,
        tokens_before: Option<u64>,
        result: &Result<JobOutcome, JobFailure>,
    ) -> Result<()> {
        let handoff = match handoff_file(&self.env.src, self.record) {
            Ok((path, _)) => path,
            Err(_) => self.env.handoff(&self.record.role),
        };
        in_task_ledger(self.env, self.record, |tx, worker| match result {
            Ok(done) => compactions::completed(
                tx,
                worker,
                &Finished {
                    tokens_before: done.pre,
                    tokens_after: done.post,
                    threshold: self.threshold,
                    handoff: &handoff,
                },
            ),
            Err(fail) => compactions::failed(
                tx,
                worker,
                tokens_before,
                &format!("step {}: {}", fail.step, fail.reason),
            ),
        })
    }

    fn report(&self, line: &str) -> Result<()> {
        let line = self
            .declined()
            .map_or_else(|| line.to_string(), |answer| self.declined_line(&answer));
        append_log(self.log, Step::Report, &line);
        report(self.env, &line)
    }

    fn tell_worker(&self, line: &str) -> Result<()> {
        mail_from_horch(self.env, &self.record.role, line)
    }

    fn restore_mode(&self) -> Option<Result<()>> {
        let record = plan_pane_in_write_mode(&self.env.src, self.record)?;
        Some(
            mode::switch_record(
                self.env.src.ledger,
                self.env.ws,
                &record,
                self.pane,
                PaneMode::Plan,
                &self.env.mode_timing,
            )
            .map_err(|e| {
                anyhow::anyhow!(
                    "switching back to plan: {e}. horch tries again at its next stop. \
                     If it stays in write mode, {}",
                    plan_mode_by_hand(&record.role)
                )
            }),
        )
    }

    fn log(&self, step: Step, text: &str) {
        append_log(self.log, step, text);
        let mut job = self.job.borrow_mut();
        if step != Step::Start && job.step != step.as_str() {
            job.step = step.as_str().into();
            let _ = jobfile::write_step(self.dir, &job);
        }
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }

    fn elapsed(&self) -> Duration {
        self.begin.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::super::context::testkit::*;
    use super::super::mode::sim::SimCodex;
    use super::*;
    use horch_core::messaging::mail::{Mail, Message};
    use horch_core::roster::{PermissionMode, Teammate};
    use horch_core::workspace::testing::FakeWorkspace;

    struct Fleet {
        w: World,
        ws: FakeWorkspace,
        mailbox: Mailbox,
        exe: PathBuf,
        start_timeout: Duration,
    }

    impl Fleet {
        fn new() -> Fleet {
            Self::in_world(World::new())
        }

        fn in_world(mut w: World) -> Fleet {
            w.ctx.bins.harness.herdr = w.tmp.path().join("herdr");
            let mailbox = Mailbox::under(&w.ctx.paths.state_root, "w1");
            std::fs::create_dir_all(mailbox.dir()).unwrap();
            Fleet {
                exe: PathBuf::from("/nonexistent/horch"),
                start_timeout: START_TIMEOUT,
                w,
                ws: FakeWorkspace::new(),
                mailbox,
            }
        }

        fn pane(&self, role: &str) -> String {
            let pane = self
                .ws
                .workspace_create(role, None, false)
                .unwrap()
                .root_pane_id;
            self.ws
                .set_agent_states(&pane, &[(Some("claude"), Some("idle"))]);
            std::fs::write(self.mailbox.dir().join(format!("{role}.id")), &pane).unwrap();
            pane
        }

        fn env(&self) -> Env<'_> {
            self.env_on(&self.ws)
        }

        fn env_on<'a>(&'a self, ws: &'a dyn WorkspaceClient) -> Env<'a> {
            Env {
                src: self.w.sources(),
                ws,
                mailbox: &self.mailbox,
                exe: self.exe.clone(),
                start_timeout: self.start_timeout,
                mode_timing: MODE_FAST,
            }
        }

        fn plan_pane(&mut self) {
            crate::test_support::insert_teammate(
                &mut self.w.roster,
                Teammate {
                    name: "codex-plan".into(),
                    agent: HarnessKind::Codex,
                    permission_mode: Some(PermissionMode::Plan),
                    ..Default::default()
                },
            );
            self.w
                .worker("r-1", "codex-plan-1", "codex", "codex-plan", None);
            std::fs::write(self.mailbox.dir().join("codex-plan-1.id"), "p1").unwrap();
        }

        fn request_on(&self, ws: &dyn WorkspaceClient) -> Outcome {
            let args = CompactArgs {
                role: "codex-plan-1".into(),
                request: true,
                force: false,
                foreground: false,
                timeout: None,
            };
            run(&self.env_on(ws), &args)
        }

        fn mode_events(&self, id: &str) -> Vec<String> {
            self.w
                .ledger
                .get(id)
                .unwrap()
                .history
                .into_iter()
                .map(|e| e.event)
                .filter(|e| e.starts_with("mode-") || e == EVENT_REQUESTED)
                .collect()
        }

        fn run(&self, role: &str, f: impl FnOnce(&mut CompactArgs)) -> Outcome {
            let mut args = CompactArgs {
                role: role.into(),
                request: false,
                force: false,
                foreground: false,
                timeout: None,
            };
            f(&mut args);
            run(&self.env(), &args)
        }

        fn typed(&self, pane: &str) -> Vec<String> {
            self.ws
                .calls()
                .into_iter()
                .filter(|c| c.method == "agent_prompt" && c.args[0] == pane)
                .map(|c| c.args[1].clone())
                .collect()
        }

        #[cfg(unix)]
        fn start_herdr(&self) {
            crate::test_support::write_warmed(
                &self.w.ctx.bins.harness.herdr,
                "#!/bin/sh\n\
                 case \"$1 $2\" in\n\
                 'pane get') echo '{\"result\":{\"pane\":{\"pane_id\":\"'\"$3\"'\",\"workspace_id\":\"w1\",\"agent\":\"claude\",\"agent_status\":\"idle\"}}}' ;;\n\
                 'agent prompt') printf '%s\\n' \"$4\" >> \"$0.$3\" ;;\n\
                 warm*) ;;\n\
                 *) exit 1 ;;\n\
                 esac\n",
                &["warm"],
            );
        }

        #[cfg(unix)]
        fn typed_by_herdr(&self, pane: &str) -> Vec<String> {
            let herdr = self.w.ctx.bins.harness.herdr.display();
            std::fs::read_to_string(format!("{herdr}.{pane}"))
                .unwrap_or_default()
                .lines()
                .map(Into::into)
                .collect()
        }

        fn mail(&self) -> Vec<Message> {
            Mail::under(&self.w.ctx.paths.state_root, "w1")
                .pending()
                .unwrap()
        }

        fn handoff(&self, role: &str) -> PathBuf {
            write_handoff(&self.env().handoff(role))
        }

        fn legacy_handoff(&self, dir: &Path, role: &str) -> PathBuf {
            write_handoff(&policy::legacy_handoff_path(dir, role))
        }

        fn message(&self, key: &str, vars: &[(&str, &str)]) -> String {
            self.env().message(key, vars).unwrap()
        }
    }

    fn write_handoff(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "# handoff\n").unwrap();
        path.to_path_buf()
    }

    const MODE_FAST: mode::Timing = mode::Timing {
        poll: Duration::ZERO,
        idle_polls: 6,
        screen_polls: 3,
    };

    #[test]
    fn x6_request_on_a_plan_pane_switches_to_write_first() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        let o = f.request_on(&sim);
        assert_eq!(o.code, 0, "{o:?}");
        let typed = sim.typed();
        assert_eq!(
            typed[..4],
            [
                "prompt /permissions",
                "key down",
                "key enter",
                "prompt /status"
            ]
        );
        assert_eq!(typed.len(), 5);
        assert!(typed[4].starts_with("prompt ") && typed[4].contains("codex-plan-1-whats-next.md"));
        assert_eq!(f.mode_events("r-1"), ["mode-changed", EVENT_REQUESTED]);
    }

    #[test]
    fn x6_a_failed_switch_types_no_request() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        sim.state.borrow_mut().write_status = "Workspace (Ask for approval)".into();
        let o = f.request_on(&sim);
        assert_eq!(o.code, 1, "{o:?}");
        assert!(o.err[0].contains("/status shows Permissions"), "{o:?}");
        assert!(sim
            .typed()
            .iter()
            .all(|t| t.starts_with("key ") || t.starts_with("prompt /")));
        assert_eq!(sim.state.borrow().mode, PaneMode::Plan);
        assert_eq!(f.mode_events("r-1"), ["mode-failed", "mode-changed"]);
    }

    #[test]
    fn x6_a_warned_plan_pane_is_switched_and_asked() {
        let mut f = Fleet::new();
        f.plan_pane();
        f.w.ledger
            .append("r-1", policy::EVENT_WARNED, "tokens 1 threshold 1")
            .unwrap();
        let sim = SimCodex::new(PaneMode::Plan);
        let o = f.request_on(&sim);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(f.mode_events("r-1"), ["mode-changed", EVENT_REQUESTED]);
        let again = f.request_on(&sim);
        assert!(again.out[0].starts_with("already asked"), "{again:?}");
        assert_eq!(sim.typed().len(), 5, "nothing more typed");
    }

    #[test]
    fn x6_a_plan_pane_in_write_mode_is_not_switched_again() {
        let mut f = Fleet::new();
        f.plan_pane();
        f.w.ledger
            .append("r-1", mode::EVENT_MODE_CHANGED, "write")
            .unwrap();
        let sim = SimCodex::new(PaneMode::Write);
        let o = f.request_on(&sim);
        assert_eq!(o.code, 0, "{o:?}");
        let typed = sim.typed();
        assert_eq!(typed.len(), 1);
        assert!(typed[0].contains("codex-plan-1-whats-next.md"));
    }

    fn ports_on<'a>(env: &'a Env<'a>, record: &'a Record, dir: &'a Path) -> Ports<'a> {
        Ports {
            env,
            record,
            threshold: 300_000,
            forced: false,
            host: PaneHost::for_workspace(env.src.ctx, env.workspace()),
            pane: "p1",
            log: dir,
            dir,
            job: RefCell::new(JobRecord {
                v: 1,
                role: record.role.clone(),
                record_id: record.record_id.clone(),
                started_at: String::new(),
                step: Step::WaitIdleAfter.as_str().into(),
            }),
            begin: Instant::now(),
        }
    }

    #[test]
    fn x6_the_job_port_restores_a_switched_plan_pane() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        assert_eq!(f.request_on(&sim).code, 0);
        let env = f.env_on(&sim);
        let record = f.w.ledger.get("r-1").unwrap();
        let dir = f.w.tmp.path().join("job");
        let ports = ports_on(&env, &record, &dir);
        assert!(ports.restore_mode().unwrap().is_ok());
        assert_eq!(sim.state.borrow().mode, PaneMode::Plan);
        assert_eq!(
            f.mode_events("r-1"),
            ["mode-changed", EVENT_REQUESTED, "mode-changed"]
        );
        assert_eq!(
            mode::current_mode(&f.w.ledger.get("r-1").unwrap().history),
            PaneMode::Plan
        );
    }

    fn end_a_wait_for_idle_after_the_worker_tells(line: &str) -> Vec<String> {
        let f = Fleet::in_world(World::with_env(&fixture_home(), |env| {
            env.with("HORCH_ROLE", "sonnet-1")
                .with("HORCH_RECORD_ID", "r-1")
        }));
        let pane = f.pane("sonnet-1");
        f.ws.set_agent_states(&pane, &[(Some("claude"), Some("working"))]);
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let env = f.env();
        let t = target(&env, "sonnet-1").ok().unwrap();
        let dir = env.job_dir("sonnet-1");
        let mut job = new_job("sonnet-1", Some(&t.row.record));
        job.step = Step::WaitIdle.as_str().into();
        std::fs::create_dir_all(&dir).unwrap();
        jobfile::create_job(&dir, &job).unwrap();
        let _beat = horch_core::heartbeat::start(&dir);
        record_ready_line(&f.w.ctx, "orchestrator", line);

        let log = dir.join(LOG_FILE);
        let ports = Ports {
            pane: &t.pane,
            log: &log,
            job: RefCell::new(job),
            ..ports_on(&env, &t.row.record, &dir)
        };
        let fail = job::run(&ports, &plan_for(&env, &t, Some(0)).unwrap()).unwrap_err();
        assert_eq!(fail.step, Step::WaitIdle);
        f.mail()
            .into_iter()
            .map(|m| m.text)
            .filter(|text| text.contains("sonnet-1"))
            .collect()
    }

    #[test]
    fn a_worker_that_declines_the_compaction_gives_a_note_and_not_an_alarm() {
        let reports = end_a_wait_for_idle_after_the_worker_tells(
            "[sonnet-1] NOTE: I need the background shell. I continue my task without the compaction.",
        );
        assert_eq!(reports.len(), 1, "{reports:?}");
        assert!(
            reports[0].starts_with("[horch] NOTE: sonnet-1 declined the compaction"),
            "{reports:?}"
        );
        assert!(
            reports[0].contains("I continue my task without the compaction."),
            "{reports:?}"
        );
    }

    #[test]
    fn a_busy_worker_that_did_not_decline_the_compaction_is_still_an_alarm() {
        for line in [
            "[sonnet-1] NOTE: The tests pass.",
            "[sonnet-1] BLOCKED: I cannot continue without the compaction.",
        ] {
            let reports = end_a_wait_for_idle_after_the_worker_tells(line);
            assert_eq!(reports.len(), 1, "{line}: {reports:?}");
            assert!(reports[0].starts_with("[horch] BLOCKED:"), "{reports:?}");
        }
    }

    struct RefusesText<'a>(&'a SimCodex);

    impl WorkspaceClient for RefusesText<'_> {
        fn pane_get(&self, pane: &str) -> Result<horch_core::workspace::model::Pane> {
            self.0.pane_get(pane)
        }
        fn pane_list(&self, workspace: &str) -> Result<Vec<horch_core::workspace::model::Pane>> {
            self.0.pane_list(workspace)
        }
        fn pane_split(
            &self,
            from: &str,
            direction: horch_core::workspace::model::Direction,
        ) -> Result<String> {
            self.0.pane_split(from, direction)
        }
        fn pane_run(&self, pane: &str, command: &str) -> Result<()> {
            self.0.pane_run(pane, command)
        }
        fn pane_close(&self, pane: &str) -> Result<()> {
            self.0.pane_close(pane)
        }
        fn agent_prompt(&self, pane: &str, text: &str) -> Result<()> {
            anyhow::ensure!(text.starts_with('/'), "the server is busy");
            self.0.agent_prompt(pane, text)
        }
        fn pane_send_text(&self, pane: &str, text: &str) -> Result<()> {
            self.0.pane_send_text(pane, text)
        }
        fn pane_send_keys(&self, pane: &str, keys: &str) -> Result<()> {
            self.0.pane_send_keys(pane, keys)
        }
        fn pane_read(&self, pane: &str, source: &str) -> Result<String> {
            self.0.pane_read(pane, source)
        }
        fn workspace_create(
            &self,
            label: &str,
            cwd: Option<&str>,
            focus: bool,
        ) -> Result<horch_core::workspace::model::NewWorkspace> {
            self.0.workspace_create(label, cwd, focus)
        }
        fn workspace_close(&self, workspace: &str) -> Result<()> {
            self.0.workspace_close(workspace)
        }
        fn server_reachable(&self) -> bool {
            self.0.server_reachable()
        }
    }

    #[test]
    fn a_request_that_is_not_typed_leaves_the_plan_pane_in_plan_mode() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        let o = f.request_on(&RefusesText(&sim));
        assert_eq!(o.code, 1, "{o:?}");
        assert_eq!(sim.state.borrow().mode, PaneMode::Plan);
        assert_eq!(f.mode_events("r-1"), ["mode-changed", "mode-changed"]);
    }

    #[cfg(unix)]
    fn a_plan_pane_in_write_mode() -> (Fleet, SimCodex) {
        let mut f = Fleet::new();
        f.plan_pane();
        f.start_herdr();
        let exe = f.w.tmp.path().join("child");
        let script =
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\necho \"$*\" >> \"$0.calls\"\nexit 7\n";
        let warm = crate::test_support::write_warmed(&exe, script, &["warm"]);
        assert!(warm.status.success());
        f.w.ctx.bins.current_exe = Some(exe.clone());
        f.exe = exe;
        f.w.ledger
            .append("r-1", mode::EVENT_MODE_CHANGED, "write")
            .unwrap();
        f.handoff("codex-plan-1");
        (f, SimCodex::new(PaneMode::Write))
    }

    #[cfg(unix)]
    fn compact_the_plan_pane(f: &Fleet, sim: &SimCodex, foreground: bool) -> Outcome {
        let args = CompactArgs {
            role: "codex-plan-1".into(),
            request: false,
            force: false,
            foreground,
            timeout: None,
        };
        run(&f.env_on(sim), &args)
    }

    #[cfg(unix)]
    fn assert_a_child_switches_the_pane_to_plan(f: &Fleet) {
        let calls = f.exe.with_extension("calls");
        let until = Instant::now() + Duration::from_secs(120);
        let called = || std::fs::read_to_string(&calls).unwrap_or_default();
        while !called().contains("mode codex-plan-1 plan --timeout 1800\n") {
            assert!(Instant::now() < until, "calls: {:?}", called());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_printed_commands_quote_the_role() {
        let (role, word) = ("a $(b) `c` d'e", "'a $(b) `c` d'\\''e'");
        assert_eq!(
            plan_mode_by_hand(role),
            format!("run horch mode {word} plan")
        );
        let f = Fleet::new();
        let line = f
            .env()
            .failed_start_line(role, "no pane", Path::new("/log"));
        let command = format!("Run horch compact {word} --request, or");
        assert!(line.contains(&command), "{line}");
    }

    #[cfg(unix)]
    #[test]
    fn a_job_that_does_not_start_switches_the_plan_pane_back() {
        let (f, sim) = a_plan_pane_in_write_mode();
        let o = compact_the_plan_pane(&f, &sim, false);
        assert_eq!(o.code, 1, "{o:?}");
        assert_a_child_switches_the_pane_to_plan(&f);
        assert!(
            o.out[0].contains("run horch mode codex-plan-1 plan"),
            "{o:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_job_that_refuses_to_start_switches_the_plan_pane_back() {
        let (f, sim) = a_plan_pane_in_write_mode();
        set_mtime(
            &f.env().handoff("codex-plan-1"),
            Duration::from_secs(90 * 60),
        );
        let o = compact_the_plan_pane(&f, &sim, true);
        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        assert_a_child_switches_the_pane_to_plan(&f);
    }

    #[cfg(unix)]
    #[test]
    fn a_job_that_fails_switches_an_idle_plan_pane_back_itself() {
        let (f, sim) = a_plan_pane_in_write_mode();
        let o = compact_the_plan_pane(&f, &sim, true);
        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        assert_eq!(sim.state.borrow().mode, PaneMode::Plan);
        let calls = std::fs::read_to_string(f.exe.with_extension("calls")).unwrap_or_default();
        assert!(!calls.contains("mode "), "{calls}");
    }

    #[cfg(unix)]
    #[test]
    fn a_job_that_fails_on_a_busy_plan_pane_leaves_the_switch_to_a_child() {
        let (f, sim) = a_plan_pane_in_write_mode();
        sim.state.borrow_mut().status = vec!["working"; 50];
        let o = compact_the_plan_pane(&f, &sim, true);
        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        assert_a_child_switches_the_pane_to_plan(&f);
    }

    #[cfg(unix)]
    #[test]
    fn a_lost_job_switches_the_plan_pane_back() {
        let (f, _) = a_plan_pane_in_write_mode();
        f.w.lost_job("r-1", "codex-plan-1", "wait-idle");
        let shown = context::context_text(&f.w.sources(), true).unwrap();
        assert!(shown.contains("compact-lost"), "{shown}");
        assert_a_child_switches_the_pane_to_plan(&f);
    }

    #[test]
    fn a_ledger_that_does_not_answer_does_not_stop_the_switch_back_to_plan() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        assert_eq!(f.request_on(&sim).code, 0);
        let env = f.env_on(&sim);
        let mut record = f.w.ledger.get("r-1").unwrap();
        record.record_id = "not-in-the-ledger".into();
        assert!(ports_on(&env, &record, f.w.tmp.path())
            .restore_mode()
            .is_some());
        assert_eq!(sim.state.borrow().mode, PaneMode::Plan);
    }

    #[test]
    fn a_second_compact_after_the_job_of_horch_types_nothing() {
        let f = Fleet::new();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.w.event_at("r-1", &minutes_ago(10), EVENT_REQUESTED, "tokens 1");
        set_mtime(&f.handoff("sonnet-1"), Duration::from_secs(8 * 60));
        f.w.event_at(
            "r-1",
            &minutes_ago(5),
            policy::EVENT_COMPACTED,
            &policy::compacted_text(Some(9), Some(1), "h.md"),
        );
        let o = f.run("sonnet-1", |_| {});
        assert_eq!(o.code, 0, "{o:?}");
        assert!(o.out[0].contains("already continued"), "{o:?}");
        assert!(f.w.events("r-1", EVENT_FAILED).is_empty());
    }

    #[test]
    fn a_native_compaction_since_the_job_start_answers_a_job_with_no_open_ask() {
        let f = Fleet::new();
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let env = f.env();
        let record = f.w.ledger.get("r-1").unwrap();
        let answered = |started_at: &str, forced: bool| {
            let mut ports = ports_on(&env, &record, f.w.tmp.path());
            ports.forced = forced;
            ports.job.borrow_mut().started_at = started_at.into();
            ports.native_compaction().is_some()
        };
        for forced in [false, true] {
            assert!(answered("2026-09-20T10:04:00Z", forced), "{forced}");
            assert!(!answered("2026-09-20T10:05:01Z", forced), "{forced}");
        }
    }

    fn herdr_fails_with(bin: &Path, stderr: &str) {
        let script =
            format!("#!/bin/sh\n[ \"$1\" = warm ] && exit 0\necho '{stderr}' >&2\nexit 1\n");
        let warm = crate::test_support::write_warmed(bin, &script, &["warm"]);
        assert!(warm.status.success());
    }

    fn the_job_port_reads_the_pane_as_closed(f: &mut Fleet) -> bool {
        f.plan_pane();
        let env = f.env();
        let record = f.w.ledger.get("r-1").unwrap();
        let dir = f.w.tmp.path().join("job");
        let closed = ports_on(&env, &record, &dir).pane_ended();
        closed
    }

    #[test]
    fn a_backend_that_does_not_answer_is_not_a_closed_pane() {
        let mut f = Fleet::new();
        herdr_fails_with(&f.w.ctx.bins.harness.herdr, "the server is busy");
        assert!(!the_job_port_reads_the_pane_as_closed(&mut f));
    }

    #[test]
    fn a_pane_that_the_backend_does_not_know_is_a_closed_pane() {
        let mut f = Fleet::new();
        herdr_fails_with(
            &f.w.ctx.bins.harness.herdr,
            r#"{"error":{"code":"pane_not_found"}}"#,
        );
        assert!(the_job_port_reads_the_pane_as_closed(&mut f));
    }

    #[test]
    fn x6_the_job_port_restores_nothing_for_an_unswitched_pane() {
        let mut f = Fleet::new();
        f.plan_pane();
        let sim = SimCodex::new(PaneMode::Plan);
        let env = f.env_on(&sim);
        let record = f.w.ledger.get("r-1").unwrap();
        let dir = f.w.tmp.path().join("job");
        assert!(ports_on(&env, &record, &dir).restore_mode().is_none());
        assert!(sim.typed().is_empty());
    }

    fn set_mtime(path: &Path, ago: Duration) {
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(SystemTime::now() - ago).unwrap();
    }

    #[test]
    fn ctx_11_request_types_message_and_records_event() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let o = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(o.code, 0, "{o:?}");
        let handoff = f.env().handoff("sonnet-1").display().to_string();
        assert!(handoff.ends_with("/handoffs/w1/sonnet-1-whats-next.md"));
        assert_eq!(o.out, [format!("asked sonnet-1 to write {handoff}")]);
        let want = f.message(
            "request",
            &[
                ("role", "sonnet-1"),
                ("tokens", "311225"),
                ("threshold", "300000"),
                ("handoff", &handoff),
            ],
        );
        assert_eq!(f.typed(&pane), [want]);
        assert_eq!(
            f.w.events("r-1", EVENT_REQUESTED),
            ["tokens 311225 threshold 300000"]
        );

        let again = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(again.code, 0);
        assert_eq!(again.out.len(), 1);
        assert!(
            again.out[0].starts_with("already asked sonnet-1 at 20"),
            "{again:?}"
        );
        assert_eq!(f.typed(&pane).len(), 1, "nothing typed the second time");
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 1);
    }

    fn fleet_with_a_ledger_worker() -> (Fleet, taskledger::Store, String) {
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::NewWorker;
        let mut f = Fleet::new();
        f.w.ctx.paths.ledger_db = f.w.tmp.path().join("ledger.sqlite3");
        let mut store = taskledger::open(&f.w.ctx).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let id = store
            .immediate(|tx| {
                let run = runs::create(tx, &f.w.project(), &new_run)?;
                let worker = NewWorker {
                    run_id: run.run_id,
                    persona: "sonnet".into(),
                    role: Some("sonnet-1".into()),
                    legacy_record_id: Some("r-1".into()),
                    ..Default::default()
                };
                workers::insert(tx, &worker)
            })
            .unwrap();
        (f, store, id)
    }

    fn compaction_rows(store: &taskledger::Store) -> Vec<(String, Option<u64>, Option<u64>)> {
        let mut rows = store
            .conn()
            .prepare("SELECT outcome, tokens_before, threshold FROM compactions ORDER BY 1")
            .unwrap();
        let read = rows
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        read.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn a_request_and_a_refusal_each_leave_a_compaction_row() {
        let (f, store, _) = fleet_with_a_ledger_worker();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        assert_eq!(f.run("sonnet-1", |a| a.request = true).code, 0);
        assert_eq!(f.run("sonnet-1", |_| {}).code, 1, "the handoff is missing");
        assert_eq!(
            compaction_rows(&store),
            [
                ("refused".to_string(), None, None),
                ("requested".to_string(), Some(311_225), Some(300_000)),
            ]
        );
    }

    #[test]
    fn a_job_that_fails_to_start_leaves_a_failed_compaction_row() {
        let (f, store, _) = fleet_with_a_ledger_worker();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let o = f.run("sonnet-1", |a| a.foreground = true);
        assert_eq!(o.code, EXIT_REPORTED);
        assert_eq!(
            compaction_rows(&store),
            [("failed".to_string(), None, None)]
        );
    }

    #[test]
    fn a_compacted_session_records_its_tokens_and_archives_its_handoff() {
        let (f, store, id) = fleet_with_a_ledger_worker();
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let live = f.handoff("sonnet-1");
        write_handoff(&live);
        let env = f.env();
        let record = f.w.ledger.get("r-1").unwrap();
        let dir = f.w.tmp.path().join("job");
        let done = JobOutcome {
            pre: Some(311_225),
            post: Some(9_000),
            mark: horch_core::telemetry::context::CompactionMark {
                at: String::new(),
                offset: 1,
                trigger: None,
                pre_tokens: None,
                post_tokens: None,
            },
            native: false,
        };
        ports_on(&env, &record, &dir)
            .record_result(done.pre, &Ok(done.clone()))
            .unwrap();
        assert_eq!(
            compaction_rows(&store),
            [("completed".to_string(), Some(311_225), Some(300_000))]
        );
        let (after, copy): (u64, String) = store
            .conn()
            .query_row(
                "SELECT tokens_after, handoff_evidence_path FROM compactions WHERE worker_id = ?1",
                [&id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(after, 9_000);
        assert!(
            copy.ends_with(&format!("{id}-compact-1-handoff.md")),
            "{copy}"
        );
        assert_eq!(std::fs::read(copy).unwrap(), std::fs::read(live).unwrap());
    }

    #[test]
    fn a_fresh_ask_inside_the_deadline_is_not_typed_again() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let ago = minutes_ago;
        f.w.event_at("r-1", &ago(5), EVENT_REQUESTED, "earlier");
        let fresh = f.run("sonnet-1", |a| a.request = true);
        assert!(
            fresh.out[0].starts_with("already asked sonnet-1 at"),
            "{fresh:?}"
        );
        assert!(f.typed(&pane).is_empty());
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 1);
    }

    #[test]
    fn a_stale_row_with_two_asks_is_not_asked_a_third_time() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        f.w.event_at("r-1", &minutes_ago(60), EVENT_REQUESTED, "first");
        f.w.event_at("r-1", &minutes_ago(25), EVENT_REQUESTED, "second");
        let o = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(
            o.out,
            ["already asked sonnet-1 2 times; use the fresh route"]
        );
        assert!(f.typed(&pane).is_empty());
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 2);
    }

    #[test]
    fn trf_09_a_row_still_over_after_1_compaction_is_sent_to_the_handoff_route() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        f.w.event_at("r-1", &minutes_ago(10), EVENT_REQUESTED, "first");
        f.w.event_at(
            "r-1",
            &minutes_ago(5),
            policy::EVENT_COMPACTED,
            &policy::compacted_text(Some(330_000), Some(305_000), "h.md"),
        );
        let want = format!(
            "horch compact: refused: sonnet-1 is still over its threshold after 1 \
             compaction; use the handoff route: sonnet-1 writes {} and runs horch ledger handoff",
            f.env().handoff("sonnet-1").display()
        );
        let asked = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(asked.code, 1, "{asked:?}");
        assert_eq!(asked.err, std::slice::from_ref(&want));
        assert!(f.typed(&pane).is_empty());
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 1);
        let scheduled = f.run("sonnet-1", |_| {});
        assert_eq!(scheduled.code, 1, "{scheduled:?}");
        assert_eq!(scheduled.err, [want]);
        assert!(!f.env().job_dir("sonnet-1").join(JOB_FILE).exists());
    }

    #[test]
    fn a_stale_ask_with_a_live_job_is_not_typed_again() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        f.w.event_at("r-1", &minutes_ago(25), EVENT_REQUESTED, "earlier");
        let dir = f.env().job_dir("sonnet-1");
        std::fs::create_dir_all(&dir).unwrap();
        let job = JobRecord {
            v: 1,
            role: "sonnet-1".into(),
            record_id: "r-1".into(),
            started_at: "2026-10-06T10:00:00Z".into(),
            step: "wait-idle".into(),
        };
        jobfile::create_job(&dir, &job).unwrap();
        let _beat = horch_core::heartbeat::start(&dir);
        let o = f.run("sonnet-1", |a| a.request = true);
        assert!(o.out[0].starts_with("already asked sonnet-1 at"), "{o:?}");
        assert!(f.typed(&pane).is_empty());
    }

    #[test]
    fn a_request_on_a_stale_row_types_and_records_again() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let ago = minutes_ago;
        f.w.event_at("r-1", &ago(25), EVENT_REQUESTED, "earlier");
        let o = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(
            o.out,
            [format!(
                "asked sonnet-1 to write {}",
                f.env().handoff("sonnet-1").display()
            )]
        );
        assert_eq!(f.typed(&pane).len(), 1);
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 2);
        let third = f.run("sonnet-1", |a| a.request = true);
        assert!(third.out[0].starts_with("already asked"), "{third:?}");
        assert_eq!(f.typed(&pane).len(), 1);
    }

    #[test]
    fn a_request_after_a_failed_job_types_and_records_again() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let ago = minutes_ago;
        f.w.event_at("r-1", &ago(4), EVENT_REQUESTED, "earlier");
        f.w.event_at("r-1", &ago(2), EVENT_FAILED, "step wait-idle: timed out");
        let o = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(o.code, 0, "{o:?}");
        assert_eq!(f.typed(&pane).len(), 1);
        assert_eq!(f.w.events("r-1", EVENT_REQUESTED).len(), 2);
    }

    #[test]
    fn ctx_22_request_and_warning_event_texts() {
        let f = Fleet::new();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        f.w.worker("r-2", "sonnet-2", "claude", "sonnet", Some(OVER));
        assert_eq!(f.run("sonnet-1", |a| a.request = true).code, 0);
        crate::cmd::messaging::note_check(&f.w.sources(), "r-2").unwrap();
        assert_eq!(
            f.w.history("r-1").last().unwrap(),
            &(
                "compact-requested".to_string(),
                "tokens 311225 threshold 300000".to_string()
            )
        );
        assert_eq!(
            f.w.history("r-2").last().unwrap(),
            &(
                "context-warned".to_string(),
                "tokens 311225 threshold 300000".to_string()
            )
        );
    }

    #[test]
    fn ctx_14_compact_refuses_missing_or_stale_handoff() {
        let f = Fleet::new();
        let pane = f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let path = f.env().handoff("sonnet-1");
        let job_dir = f.env().job_dir("sonnet-1");
        let check = |want: String| {
            let o = f.run("sonnet-1", |_| {});
            assert_eq!(o.code, 1, "{o:?}");
            assert_eq!(o.err, [want]);
            assert!(o.out.is_empty());
            assert!(f.typed(&pane).is_empty());
            assert!(!job_dir.exists(), "no job dir");
        };
        check(format!(
            "horch compact: refused: handoff {} is missing",
            path.display()
        ));

        f.handoff("sonnet-1");
        set_mtime(&path, Duration::from_secs(61 * 60));
        check(format!(
            "horch compact: refused: handoff {} is 61 minutes old (limit 60)",
            path.display()
        ));

        let asked = minutes_ago(5);
        f.w.event_at("r-1", &asked, EVENT_REQUESTED, "tokens 1 threshold 2");
        set_mtime(&path, Duration::from_secs(10 * 60));
        check(format!(
            "horch compact: refused: handoff {} is older than the request at {asked}",
            path.display()
        ));
    }

    fn worker_in(f: &Fleet, workdir: &Path) -> Target {
        f.pane("sonnet-1");
        f.w.ledger
            .start(Record {
                record_id: "r-1".into(),
                session_id: Some(SMALL.into()),
                agent: "claude".into(),
                tier: "sonnet".into(),
                model: "sonnet".into(),
                role: "sonnet-1".into(),
                task: "work".into(),
                workspace_id: Some("w1".into()),
                workdir: Some(workdir.to_string_lossy().into_owned()),
                ..Record::default()
            })
            .unwrap();
        target(&f.env(), "sonnet-1").ok().unwrap()
    }

    fn missing(f: &Fleet) -> Result<(), String> {
        let path = f.env().handoff("sonnet-1");
        Err(format!("refused: handoff {} is missing", path.display()))
    }

    #[test]
    fn fu_a17_a_legacy_handoff_in_the_record_workdir_still_counts() {
        let f = Fleet::new();
        let a = f.w.tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        let t = worker_in(&f, &a);
        f.legacy_handoff(&f.w.project(), "sonnet-1");
        assert_eq!(route_and_handoff(&f.env(), &t, false), missing(&f));
        f.legacy_handoff(&a, "sonnet-1");
        assert_eq!(route_and_handoff(&f.env(), &t, false), Ok(()));
    }

    #[test]
    fn fu_a17_the_newer_of_the_two_handoffs_counts() {
        let f = Fleet::new();
        let a = f.w.tmp.path().join("a");
        let t = worker_in(&f, &a);
        let current = f.handoff("sonnet-1");
        let legacy = f.legacy_handoff(&a, "sonnet-1");
        set_mtime(&current, Duration::from_secs(90 * 60));
        assert_eq!(route_and_handoff(&f.env(), &t, false), Ok(()));
        set_mtime(&legacy, Duration::from_secs(120 * 60));
        assert_eq!(
            route_and_handoff(&f.env(), &t, false),
            Err(format!(
                "refused: handoff {} is 90 minutes old (limit 60)",
                current.display()
            ))
        );
    }

    fn other_session(f: &Fleet, workdir: &Path, workspace: &str) {
        f.w.ledger
            .start(Record {
                record_id: "r-2".into(),
                agent: "claude".into(),
                tier: "sonnet".into(),
                model: "sonnet".into(),
                role: "sonnet-1".into(),
                task: "work".into(),
                workspace_id: Some(workspace.into()),
                workdir: Some(workdir.to_string_lossy().into_owned()),
                ..Record::default()
            })
            .unwrap();
    }

    fn workdir_a(f: &Fleet) -> PathBuf {
        let a = f.w.tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        a
    }

    #[test]
    fn a_legacy_handoff_from_before_the_session_does_not_count() {
        let f = Fleet::new();
        let a = workdir_a(&f);
        let t = worker_in(&f, &a);
        let legacy = f.legacy_handoff(&a, "sonnet-1");
        set_mtime(&legacy, Duration::from_secs(10 * 60));
        assert_eq!(route_and_handoff(&f.env(), &t, false), missing(&f));
    }

    #[test]
    fn a_legacy_handoff_older_than_the_session_loses_to_an_older_state_root_file() {
        let f = Fleet::new();
        let a = workdir_a(&f);
        let t = worker_in(&f, &a);
        let current = f.handoff("sonnet-1");
        let legacy = f.legacy_handoff(&a, "sonnet-1");
        set_mtime(&current, Duration::from_secs(90 * 60));
        set_mtime(&legacy, Duration::from_secs(80 * 60));
        assert_eq!(
            route_and_handoff(&f.env(), &t, false),
            Err(format!(
                "refused: handoff {} is 90 minutes old (limit 60)",
                current.display()
            ))
        );
    }

    #[test]
    fn a_live_session_of_the_role_in_another_workspace_blocks_the_legacy_handoff() {
        let f = Fleet::new();
        let a = workdir_a(&f);
        let t = worker_in(&f, &a);
        other_session(&f, &a, "w2");
        f.legacy_handoff(&a, "sonnet-1");
        assert_eq!(route_and_handoff(&f.env(), &t, false), missing(&f));
    }

    #[test]
    fn a_session_without_a_start_time_never_uses_the_legacy_handoff() {
        let f = Fleet::new();
        let a = workdir_a(&f);
        let mut t = worker_in(&f, &a);
        t.row.record.created_at = String::new();
        f.legacy_handoff(&a, "sonnet-1");
        assert_eq!(route_and_handoff(&f.env(), &t, false), missing(&f));
    }

    #[cfg(unix)]
    #[test]
    fn ctx_14_a_read_only_workdir_still_compacts() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fleet::new();
        let a = f.w.tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o555)).unwrap();
        let t = worker_in(&f, &a);
        let handoff = f.handoff("sonnet-1");
        let routed = route_and_handoff(&f.env(), &t, false);
        let plan = plan_for(&f.env(), &t, None).map(|p| p.handoff);
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(routed, Ok(()));
        assert_eq!(plan.unwrap(), handoff.display().to_string());
        assert!(!handoff.starts_with(&a), "{}", handoff.display());
        assert_eq!(std::fs::read_dir(&a).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn ctx_15_compact_start_handshake_fails_without_job_file() {
        let mut f = Fleet::new();
        let bin = f.w.tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("sleeper");
        let warm = crate::test_support::write_warmed(
            &exe,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\nexec sleep 30\n",
            &["warm"],
        );
        assert!(warm.status.success());
        f.exe = exe;
        f.start_timeout = Duration::from_millis(1500);
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.handoff("sonnet-1");

        let begin = Instant::now();
        let o = f.run("sonnet-1", |_| {});
        let took = begin.elapsed();
        assert!(took >= f.start_timeout, "{took:?}");
        assert_eq!(o.code, 1, "{o:?}");
        let log = f.env().job_dir("sonnet-1").join(LOG_FILE);
        let reason = "the job did not start in 1.5 s";
        assert_eq!(
            o.out,
            [f.message(
                "failed",
                &[
                    ("role", "sonnet-1"),
                    ("step", "start"),
                    ("reason", reason),
                    ("log", &log.display().to_string()),
                ],
            )]
        );
        assert_eq!(
            f.w.events("r-1", EVENT_FAILED),
            [format!("step start: {reason}")]
        );
        let dir = f.env().job_dir("sonnet-1");
        assert_eq!(
            jobfile::liveness(&dir, "r-1", Utc::now()),
            JobLiveness::None,
            "the dir does not block a retry"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_slow_child_within_the_default_start_timeout_is_scheduled() {
        let mut f = Fleet::new();
        let dir = f.env().job_dir("sonnet-1");
        let bin = f.w.tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("slow-starter");
        let warm = crate::test_support::write_warmed(
            &exe,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\nsleep 6\nprintf '%s' '{{\"v\":1,\"role\":\"sonnet-1\",\"record_id\":\"r-1\",\"started_at\":\"x\",\"step\":\"wait-idle\"}}' > '{}/job.json'\n",
                dir.display()
            ),
            &["warm"],
        );
        assert!(warm.status.success());
        f.exe = exe;
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.handoff("sonnet-1");

        let o = f.run("sonnet-1", |_| {});
        assert_eq!(o.code, 0, "{o:?}");
        assert!(
            o.out[0].starts_with("compaction of sonnet-1 scheduled"),
            "{o:?}"
        );
        assert!(f.w.events("r-1", EVENT_FAILED).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn ctx_15_compact_start_handshake_accepts_wait_idle() {
        let mut f = Fleet::new();
        let dir = f.env().job_dir("sonnet-1");
        let bin = f.w.tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("starter");
        let warm = crate::test_support::write_warmed(
            &exe,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\nsleep 0.2\nprintf '%s' '{{\"v\":1,\"role\":\"sonnet-1\",\"record_id\":\"r-1\",\"started_at\":\"x\",\"step\":\"wait-idle\"}}' > '{}/job.json'\n",
                dir.display()
            ),
            &["warm"],
        );
        assert!(warm.status.success());
        f.exe = exe;
        f.start_timeout = Duration::from_secs(60);
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.handoff("sonnet-1");

        let o = f.run("sonnet-1", |_| {});
        assert_eq!(
            o,
            Outcome::ok(format!(
                "compaction of sonnet-1 scheduled; log {}",
                dir.join(LOG_FILE).display()
            ))
        );
        assert!(f.w.events("r-1", EVENT_FAILED).is_empty());
        assert!(dir.join(jobfile::SPAWNED_FILE).exists());
    }

    #[cfg(unix)]
    #[test]
    fn ctx_15_exit_after_the_job_file_is_a_start_not_already_running() {
        let f = Fleet::new();
        let dir = f.env().job_dir("sonnet-1");
        std::fs::create_dir_all(&dir).unwrap();
        let status = Command::new("true").status().unwrap();
        assert!(matches!(exited(&dir, status), Handshake::AlreadyRunning));
        std::fs::write(
            dir.join(JOB_FILE),
            r#"{"v":1,"role":"sonnet-1","record_id":"r-1","started_at":"x","step":"wait-idle"}"#,
        )
        .unwrap();
        assert!(matches!(exited(&dir, status), Handshake::Scheduled));
    }

    #[cfg(unix)]
    #[test]
    fn ctx_15_foreground_refusal_records_failed_and_reports() {
        let f = Fleet::new();
        f.start_herdr();
        let orch = f.pane("orchestrator");
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let path = f.handoff("sonnet-1");
        set_mtime(&path, Duration::from_secs(90 * 60));

        let o = f.run("sonnet-1", |a| a.foreground = true);
        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        let failed = f.w.events("r-1", EVENT_FAILED);
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert!(
            failed[0].starts_with("step start: refused: handoff "),
            "{failed:?}"
        );
        let dir = f.env().job_dir("sonnet-1");
        let logged = last_blocked_line(&dir.join(LOG_FILE)).unwrap();
        assert!(logged.starts_with(
            "[horch] BLOCKED: Compaction of sonnet-1 failed at step start: refused: handoff "
        ));
        let mail = f.mail();
        assert_eq!(mail.len(), 1, "{mail:?}");
        assert_eq!(
            f.typed_by_herdr(&orch),
            [logged.replacen("[horch]", &format!("[horch #{}]", mail[0].id.short()), 1)]
        );
        assert!(!dir.join(JOB_FILE).exists());

        let job = JobRecord {
            v: 1,
            role: "sonnet-1".into(),
            record_id: "r-1".into(),
            started_at: "2026-10-06T10:00:00Z".into(),
            step: "wait-idle".into(),
        };
        jobfile::create_job(&dir, &job).unwrap();
        let second = f.run("sonnet-1", |a| a.foreground = true);
        assert_eq!(second, Outcome::code(0));
        assert_eq!(f.w.events("r-1", EVENT_FAILED).len(), 1);
        assert_eq!(f.typed_by_herdr(&orch).len(), 1);
    }

    #[cfg(unix)]
    fn live_relay(state_root: &Path) -> std::sync::mpsc::Receiver<String> {
        use std::io::{BufRead, BufReader};
        let socket = horch_core::messaging::channel::socket_path(state_root, "w1");
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let (tx, taken) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().map_while(Result::ok) {
                let mut request = String::new();
                let read = BufReader::new(&stream).read_line(&mut request);
                if read.is_err() || stream.write_all(b"ok\n").is_err() {
                    continue;
                }
                if !request.contains("\"ping\"") && tx.send(request).is_err() {
                    return;
                }
            }
        });
        taken
    }

    #[cfg(unix)]
    #[test]
    fn a_live_relay_gets_the_report_and_the_orchestrator_pane_gets_no_text() {
        let f = Fleet::new();
        f.start_herdr();
        let orch = f.pane("orchestrator");
        let taken = live_relay(&f.w.ctx.paths.state_root);

        report(
            &f.env(),
            "[horch] NOTE: sonnet-1 compacted. Context 9 -> 1 tokens.",
        )
        .unwrap();

        assert_eq!(f.typed(&orch), Vec::<String>::new());
        assert_eq!(f.typed_by_herdr(&orch), Vec::<String>::new());
        let request = taken.recv_timeout(Duration::from_secs(60)).unwrap();
        assert!(
            request.contains("NOTE: sonnet-1 compacted. Context 9 -> 1 tokens."),
            "{request}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_job_that_starts_after_its_worker_is_gone_sends_no_alarm() {
        let f = Fleet::new();
        f.start_herdr();
        let orch = f.pane("orchestrator");
        f.w.worker("r-1", "no-pane-1", "claude", "sonnet", Some(SMALL));
        for role in ["no-record-1", "no-pane-1"] {
            let o = f.run(role, |a| a.foreground = true);

            assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
            let dir = f.env().job_dir(role);
            assert!(!dir.join(JOB_FILE).exists(), "{role}");
            assert!(last_blocked_line(&dir.join(LOG_FILE)).is_some(), "{role}");
        }
        assert!(f.mail().is_empty(), "{:?}", f.mail());
        assert!(f.typed_by_herdr(&orch).is_empty());
    }

    #[test]
    fn a_failed_job_with_no_orchestrator_leaves_the_failed_line_as_mail() {
        let f = Fleet::new();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let path = f.handoff("sonnet-1");
        set_mtime(&path, Duration::from_secs(90 * 60));

        let o = f.run("sonnet-1", |a| a.foreground = true);
        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");

        let pending = horch_core::messaging::mail::Mail::under(&f.w.ctx.paths.state_root, "w1")
            .pending()
            .unwrap();
        assert_eq!(pending.len(), 1, "{pending:?}");
        assert_eq!(pending[0].from, "horch");
        assert!(
            pending[0].text.starts_with(
                "[horch] BLOCKED: Compaction of sonnet-1 failed at step start: refused: handoff "
            ),
            "{pending:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_refused_mail_dir_does_not_stop_the_typed_report() {
        use std::os::unix::fs::PermissionsExt;
        let f = Fleet::new();
        let orch = f.pane("orchestrator");
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let path = f.handoff("sonnet-1");
        set_mtime(&path, Duration::from_secs(90 * 60));
        let mail = horch_core::messaging::mail::Mail::under(&f.w.ctx.paths.state_root, "w1");
        std::fs::create_dir_all(mail.dir()).unwrap();
        std::fs::set_permissions(mail.dir(), std::fs::Permissions::from_mode(0o777)).unwrap();

        let o = f.run("sonnet-1", |a| a.foreground = true);

        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        let reported = f.typed(&orch);
        assert_eq!(reported.len(), 1, "{reported:?}");
        assert!(reported[0].starts_with("[horch] BLOCKED: Compaction of sonnet-1 failed"));
        assert!(!mail.dir().join("pending").exists(), "nothing was queued");
    }

    #[cfg(unix)]
    #[test]
    fn compact_dirs_are_0700_and_the_job_log_0600() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let f = Fleet::new();
        f.pane("orchestrator");
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let path = f.handoff("sonnet-1");
        set_mtime(&path, Duration::from_secs(90 * 60));

        let o = f.run("sonnet-1", |a| a.foreground = true);

        assert_eq!(o.code, EXIT_REPORTED, "{o:?}");
        let dir = f.env().job_dir("sonnet-1");
        assert_eq!(mode(dir.parent().unwrap()), 0o700);
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(LOG_FILE)), 0o600);
    }

    #[test]
    fn ctx_16_compact_refuses_fresh_route_harness() {
        let f = Fleet::new();
        f.pane("pi-1");
        f.w.worker("r-1", "pi-1", "pi", "pi", Some("s-pi"));
        let o = f.run("pi-1", |_| {});
        assert_eq!(o.code, 1);
        assert_eq!(
            o.err,
            ["horch compact: refused: pi uses the fresh route; tell pi-1 to run horch done"]
        );
        let t = target(&f.env(), "pi-1").ok().unwrap();
        assert_eq!(route_and_handoff(&f.env(), &t, true), Ok(()));
    }

    #[test]
    fn ctx_18_compact_targets_the_orchestrator_pane_and_record() {
        let f = Fleet::new();
        let orch = f.pane("orchestrator");
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.w.orchestrator("r-o", Some(OVER));
        let t = target(&f.env(), "orchestrator").ok().unwrap();
        assert_eq!(t.pane, orch);
        assert_eq!(t.row.record.record_id, "r-o");
        let plan = plan_for(&f.env(), &t, None).unwrap();
        let handoff = f.env().handoff("orchestrator").display().to_string();
        let keep = f.message(
            "instructions-orchestrator",
            &[("role", "orchestrator"), ("handoff", &handoff)],
        );
        assert_eq!(plan.compact_line, format!("/compact {keep}"));
        assert_eq!(plan.idle_timeout, Duration::from_secs(1800));

        let o = f.run("orchestrator", |a| a.request = true);
        assert_eq!(o.code, 1);
        assert_eq!(o.err.len(), 1);
        assert!(o.err[0].starts_with("horch compact: refused: "), "{o:?}");
        assert!(f.typed(&orch).is_empty());
    }

    fn fleet_with_records_and_task_ledger(dir: &Path) -> Fleet {
        let db = dir.join("ledger.sqlite3");
        let w = World::with_env(&fixture_home(), |e| {
            e.with("HORCH_LEDGER_DB", &db.to_string_lossy())
        });
        let mut f = Fleet::in_world(w);
        f.mailbox = Mailbox::in_context(&f.w.ctx, "w1");
        f
    }

    fn start_orchestrator_of(f: &Fleet, project: &str, id: &str) {
        ExecutionStore::in_db(&f.w.ctx.paths.state_root, f.w.ledger.db(), project)
            .start(Record {
                record_id: id.into(),
                role: "orchestrator".into(),
                agent: "claude".into(),
                kind: horch_core::execution::legacy::KIND_ORCHESTRATOR.into(),
                workspace_id: Some("w1".into()),
                ..Record::default()
            })
            .unwrap();
    }

    fn keep_orchestrator_row_live(f: &Fleet, record_id: &str) {
        let new_run = taskledger::runs::NewRun {
            slug: "a".into(),
            ..Default::default()
        };
        let mut store = taskledger::Store::open(&f.w.ctx.paths.ledger_db).unwrap();
        store
            .immediate(|tx| {
                let run = taskledger::runs::create(tx, &f.w.project(), &new_run)?;
                let row = workers::NewWorker {
                    run_id: run.run_id,
                    persona: "orchestrator".into(),
                    role: Some("orchestrator".into()),
                    kind: Some(taskledger::model::WorkerKind::Orchestrator),
                    workspace_id: Some("w1".into()),
                    ..Default::default()
                };
                let id = workers::insert(tx, &row)?;
                tx.execute(
                    "UPDATE workers SET status = 'working', legacy_record_id = ?2, pane_id = 'p-old'
                     WHERE worker_id = ?1",
                    [id.as_str(), record_id],
                )?;
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn compact_refuses_a_pane_that_the_orchestrator_of_another_project_has() {
        let dir = tempfile::tempdir().unwrap();
        let f = fleet_with_records_and_task_ledger(dir.path());
        f.w.orchestrator("r-a", Some(OVER));
        keep_orchestrator_row_live(&f, "r-a");
        let own = f.pane("orchestrator");
        assert_eq!(target(&f.env(), "orchestrator").ok().unwrap().pane, own);

        start_orchestrator_of(&f, "/project-b", "r-b");
        let pane_b = f.pane("orchestrator");
        horch_core::execution::records::place_orchestrator(f.w.ledger.db(), "w1", &pane_b, None)
            .unwrap();

        let o = f.run("orchestrator", |a| a.force = true);
        assert_eq!(
            o,
            Outcome::refused(format!(
                "role orchestrator has pane {pane_b} in workspace w1, but that pane belongs to project /project-b; run the command in that project"
            ))
        );
        assert!(f.typed(&pane_b).is_empty());
    }

    #[test]
    fn request_refuses_the_orchestrator_before_any_lookup() {
        let f = Fleet::new();
        let o = f.run("orchestrator", |a| a.request = true);
        assert_eq!(
            o,
            Outcome::refused(
                "refused: the orchestrator is not asked; it compacts itself at its stopping point"
            )
        );
    }

    #[test]
    fn request_and_schedule_refuse_a_role_with_no_record_or_no_pane() {
        let f = Fleet::new();
        let missing = Outcome::refused("no live record for role ghost-1 in workspace w1");
        assert_eq!(f.run("ghost-1", |a| a.request = true), missing);
        assert_eq!(f.run("ghost-1", |_| {}), missing);
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        let nopane = Outcome::refused("role sonnet-1 has no pane in workspace w1");
        assert_eq!(f.run("sonnet-1", |a| a.request = true), nopane);
        assert_eq!(f.run("sonnet-1", |_| {}), nopane);
    }

    #[test]
    fn a_failed_type_into_the_pane_refuses_and_records_nothing() {
        let f = Fleet::new();
        std::fs::write(f.mailbox.dir().join("sonnet-1.id"), "no-such-pane").unwrap();
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let o = f.run("sonnet-1", |a| a.request = true);
        assert_eq!(o.code, 1, "{o:?}");
        assert!(o.out.is_empty());
        assert!(f.w.events("r-1", EVENT_REQUESTED).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_live_job_is_reported_as_already_running_and_nothing_starts() {
        let f = Fleet::new();
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(OVER));
        let dir = f.env().job_dir("sonnet-1");
        std::fs::create_dir_all(&dir).unwrap();
        let beat = horch_core::heartbeat::start(&dir);
        let o = f.run("sonnet-1", |_| {});
        beat.stop();
        assert_eq!(
            o,
            Outcome::ok(format!(
                "compaction of sonnet-1 already running; log {}",
                dir.join(LOG_FILE).display()
            ))
        );
    }

    #[cfg(unix)]
    fn start_with_child(body: &str) -> (Fleet, Outcome) {
        let mut f = Fleet::new();
        let bin = f.w.tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("child");
        let warm = crate::test_support::write_warmed(
            &exe,
            &format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n"),
            &["warm"],
        );
        assert!(warm.status.success());
        f.exe = exe;
        f.start_timeout = Duration::from_secs(60);
        f.pane("sonnet-1");
        f.w.worker("r-1", "sonnet-1", "claude", "sonnet", Some(SMALL));
        f.handoff("sonnet-1");
        let o = f.run("sonnet-1", |_| {});
        (f, o)
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_exits_0_means_a_job_already_runs() {
        let (f, o) = start_with_child("exit 0");
        let log = f.env().job_dir("sonnet-1").join(LOG_FILE);
        assert_eq!(o, Outcome::ok(already_running("sonnet-1", &log)));
        assert!(f.w.events("r-1", EVENT_FAILED).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_reports_itself_returns_its_line_with_no_second_event() {
        let (f, o) = start_with_child("echo '2026 start [horch] BLOCKED: boom'\nexit 3");
        assert_eq!(
            o,
            Outcome {
                code: 1,
                out: vec!["[horch] BLOCKED: boom".into()],
                err: vec![],
            }
        );
        assert!(f.w.events("r-1", EVENT_FAILED).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_exits_3_with_no_report_fails_the_start() {
        let (f, o) = start_with_child("exit 3");
        assert_eq!(o.code, 1, "{o:?}");
        assert_eq!(
            f.w.events("r-1", EVENT_FAILED),
            ["step start: the job exited with 3 and no report in its log"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_exits_with_another_code_or_a_signal_fails_the_start() {
        let (f, o) = start_with_child("exit 7");
        assert_eq!(o.code, 1, "{o:?}");
        assert_eq!(
            f.w.events("r-1", EVENT_FAILED),
            ["step start: the job exited with 7 before it started"]
        );
        let (f, o) = start_with_child("kill -9 $$");
        assert_eq!(o.code, 1, "{o:?}");
        assert_eq!(
            f.w.events("r-1", EVENT_FAILED),
            ["step start: the job exited with a signal before it started"]
        );
    }
}
