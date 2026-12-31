mod autospawn_cmd;
mod claim_cmd;
mod debug_cmd;
mod finish_cmd;
mod gate_cmd;
mod group_cmd;
mod map_cmd;
mod orchestrator_step_cmd;
mod queue_cmd;
mod read_cmd;
mod run_cmd;
mod step_back_cmd;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{EventKind, WorkerKind};
use horch_core::taskledger::orchestrator;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::stop;
use horch_core::taskledger::workers;
use horch_core::taskledger::{self, Store};

use super::sessionscmd::LegacyCommand;
use super::taskledger_broker::{CommitArgs, ResolvedArgs};
use crate::output;

use autospawn_cmd::{auto_spawn_cmd, AutoSpawnCommand};
use claim_cmd::{claim, progress, step_cmd, worker_cmd, StepReport, WorkerCommand};
use debug_cmd::{debug_cmd, DebugArgs};
use finish_cmd::{
    deliver_findings, done_exit, reap_cmd, steps_cmd, stop_cmd, stop_targets, worktree_cmd,
};
use gate_cmd::{run_gate, GateCommand};
use group_cmd::{run_group, run_task_own, GroupCommand, TaskOwnCommand};
pub(in crate::cmd) use map_cmd::this_computer;
use map_cmd::{add_map, answer_dry_run, AddMapArgs};
use orchestrator_step_cmd::{run_orchestrator_step, OrchestratorStepCommand};
use queue_cmd::{
    add, cancel_cmd, fallback_cmd, hold_cmd, plan_workers_cmd, refresh_cmd, requeue_cmd,
    set_check_cmd, task_cmd, unblock_cmd, waive_cmd, AddArgs, CheckChange, RequeueWhy,
};
use read_cmd::{
    dismiss_cmd, events_cmd, import_cmd, reopen_cmd, show, status_cmd, unfinished_cmd, ReopenTicket,
};
use run_cmd::{run_cmd, RunCommand};
use step_back_cmd::step_back_cmd;

pub(super) use claim_cmd::{add_ticket_skills, note_handoff_warning, progress_from_worker};
pub(super) use finish_cmd::{
    codex_personas, done_cmd, evidence_root, handoff_cmd, is_ledger_worker, print_created,
    reviewers_down, tools, tools_with_hooks, WorktreeCommand,
};
pub(super) use queue_cmd::{queue_one_off, slug, TaskArgs};

pub const EXIT_NOT_COMPLETE: u8 = 1;

#[derive(Subcommand)]
pub enum LedgerCommand {
    /// The board of a run. Exits 0 only when every task is done or cancelled
    /// and every worktree is cleaned or unlanded; 1 while work remains.
    Status {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// 1 task (`T-<n>`) or worker (id or role) with its history.
    Show {
        key: String,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Runs: `run new <slug>` creates a run and its run branch; `run close`
    /// ends it.
    Run {
        #[command(subcommand)]
        command: RunCommand,
    },
    /// Queue 1 task from a ticket file.
    Add(AddArgs),
    /// Queue 1 one-off task in this workspace's solo run
    /// (`solo-<title>`, from the title of its first task). Creates that run
    /// with the minimal profile when it is absent. Prints the spawn line to
    /// run next.
    Task(TaskArgs),
    /// Queue every ticket of a ticket map (MAP.md) in 1 transaction.
    /// `--dry-run` checks the map and every ticket against the ticket
    /// format (C1) and writes nothing.
    AddMap(AddMapArgs),
    /// The files that a task may change.
    TaskOwn {
        #[command(subcommand)]
        command: TaskOwnCommand,
    },
    /// The groups of tasks that share 1 worktree.
    Group {
        #[command(subcommand)]
        command: GroupCommand,
    },
    /// The operator gates that have a default answer.
    Gate {
        #[command(subcommand)]
        command: GateCommand,
    },
    /// The steps of a run that the orchestrator does itself.
    OrchestratorStep {
        #[command(subcommand)]
        command: OrchestratorStepCommand,
    },
    /// Per persona: how many workers to spawn now.
    PlanWorkers {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Pause, resume or read the automatic spawning of workers for the tasks
    /// of a run that can start.
    AutoSpawn {
        #[command(subcommand)]
        command: AutoSpawnCommand,
    },
    /// Let a queued task's fallback persona claim it.
    Fallback {
        task: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// Drop a task. Its worker lets go of it at once and is stopped by its
    /// recorded PIDs and pane, as `horch ledger stop` does.
    Cancel {
        task: String,
        reason: String,
        #[arg(long, hide = true)]
        stop: bool,
        #[command(flatten)]
        run: RunArg,
    },
    /// Drop 1 dependency: TASK no longer waits for --from (orchestrator).
    Unblock {
        task: String,
        #[arg(long = "from", value_name = "BLOCKER")]
        from: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Hold a queued or running task until horch ledger
    /// requeue releases it. It leaves startable, plan-workers and the
    /// heartbeat. A running task's worker is stopped by its recorded PIDs.
    Hold {
        task: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// Queue a held or cancelled task again (orchestrator). It keeps its
    /// attempt history and gets the run's attempt limit anew: attempt_floor
    /// is set to its attempt count. It also releases an operator hold. A task
    /// held for failed attempts needs a change first: another ticket text
    /// (horch ledger refresh), another persona (horch ledger fallback), or
    /// --same.
    Requeue {
        task: String,
        #[arg(required_unless_present = "same")]
        reason: Option<String>,
        /// Repeat the task with no change, and say why, for example after a
        /// restart of the host. It replaces REASON.
        #[arg(long, value_name = "WHY", conflicts_with = "reason")]
        same: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Replace the check command of a task, or set it to none
    /// (orchestrator). The check and recheck steps run again.
    SetCheck {
        task: String,
        /// The new check command, or the word none.
        command: String,
        #[arg(long)]
        reason: String,
        /// The check timeout in seconds.
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Read the edited ticket file of a queued or held task again
    /// (orchestrator).
    Refresh {
        task: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Rule that 1 code-sweep finding of a task's current
    /// round does not block. Never the author.
    Waive {
        task: String,
        /// The finding id in the code-sweep report, e.g. F1.
        finding: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (worker) Take the next task meant for this worker's persona.
    Claim {
        #[arg(long)]
        json: bool,
    },
    /// (worker) Your worktree, on a branch from the run branch.
    Worktree {
        #[command(subcommand)]
        command: WorktreeCommand,
    },
    #[command(
        about = "(worker) Commit paths of your worktree. No hook runs. In a sandboxed pane the parent process makes the commit."
    )]
    Commit(CommitArgs),
    #[command(
        about = "(sandboxed worker) Continue the rebase that stopped with conflicts in horch ledger finish."
    )]
    RebaseContinue(ResolvedArgs),
    #[command(
        about = "(sandboxed worker) Undo the rebase that stopped with conflicts in horch ledger finish."
    )]
    RebaseAbort,
    /// (worker) Run the run's finish steps in order (under `--verify full`:
    /// check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr,
    /// cleanup).
    /// Stops at the first that does not pass; fix it and run finish again.
    Finish {
        #[arg(long)]
        json: bool,
        /// Start a new code-sweep round for the same tree.
        #[arg(long)]
        rereview: bool,
        /// Run the steps in this process and wait for them, also in a
        /// pane where finish would run detached.
        #[arg(long)]
        wait: bool,
        #[arg(long, hide = true)]
        run_steps: bool,
    },
    /// (worker) Queue an error outside your task for a debugger, then
    /// continue your task. horch sends you a NOTE when the fix is done.
    Debug(DebugArgs),
    /// (worker) Give the text of your task's section in the run's pull
    /// request, before the pr step. FILE holds 3 parts: `## What changes`
    /// (the final state), `## Why` and `## Gotchas` (or none).
    PrNote {
        #[arg(required_unless_present = "no_section")]
        file: Option<PathBuf>,
        /// The task only repairs an earlier task of the run: it gets no
        /// section, and the ledger records the reason.
        #[arg(long, value_name = "REASON", conflicts_with = "file")]
        no_section: Option<String>,
    },
    /// (worker) Print every complexity-sweep finding of your change, before
    /// finish. Exit 0: none. Exit 1: findings. Exit 2: no analysable file.
    /// Without a claimed task, it judges this git worktree against main.
    Complexity {
        #[arg(long)]
        json: bool,
    },
    /// The finish steps of a task (default: this worker's) with evidence.
    Steps {
        task: Option<String>,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// (worker) Finish the task. Refuses until every finish step passed.
    Done {
        summary: Vec<String>,
        /// Last resort: the work cannot land. Keeps the branch and worktree.
        #[arg(long, value_name = "REASON")]
        unlanded: Option<String>,
        /// A file this task produced outside git, such as a report under
        /// `ai_docs/`. horch keeps a copy. Repeat it for each file.
        #[arg(long, value_name = "PATH")]
        output: Vec<PathBuf>,
        /// (code-sweep reviewer) Read the findings from stdin and write the
        /// findings file. The summary is `Critical <n>, Important <n>, Minor <n>`.
        #[arg(long, conflicts_with = "unlanded")]
        findings: bool,
    },
    /// (worker) Hand the running task off: this worker ends `handed_off`,
    /// the task is queued again first with its worktree, and the next claim
    /// reads the handoff file first. Write the file before you run it.
    Handoff { path: PathBuf },
    /// (worker) Record a milestone; it counts as progress.
    Progress { text: String },
    /// (worker) Record a note; it counts as progress.
    Note { text: String },
    /// (worker) Report 1 step of a skill: done, skipped or blocked. It counts
    /// as progress. A later report of the same step replaces the earlier one.
    Step {
        /// The skill id; a `horch:` prefix is allowed.
        skill: String,
        /// A step or topic id from the skill's logic graph.
        step_id: String,
        #[arg(long, default_value = "done")]
        status: String,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Stop workers by the PIDs and pane each row records. Takes only
    /// worker ids or roles: never a PID, a name or a pattern. The last
    /// argument is the reason, unless --reason gives it.
    Stop {
        #[arg(required = true, num_args = 1.., value_name = "WORKER")]
        targets: Vec<String>,
        #[arg(long)]
        reason: Option<String>,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Reap a dead worker: stop it by its recorded PIDs, end its attempt
    /// incomplete, and queue its task again, first in line.
    Reap {
        worker: String,
        reason: String,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// The watchdog: check every working worker every check interval, reap
    /// the dead, wake the orchestrator on a verdict change. `--once` runs 1
    /// pass (every worker, due or not, with `--force`).
    Watch {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        once: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Import every old JSON session ledger and worktree registry (raw first,
    /// typed after), and record what never landed.
    Import {
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Past work that did not finish as intended: worktrees that never
    /// landed, work marked done that did not land, workers that ended
    /// without done. Newest first.
    Unfinished {
        /// Only this project (default: the current one; `all` for every one).
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Delete the worktree triage trash refs (`refs/horch/trash/...`) of
    /// this project that are older than 30 days (#308).
    Gc,
    /// Queue a task for an unfinished finding; its claim gets the old
    /// branch, worktree and transcript.
    Reopen {
        finding: i64,
        #[arg(long = "file")]
        file: PathBuf,
        #[arg(long)]
        primary: String,
        #[arg(long)]
        fallback: Option<String>,
        #[arg(long)]
        check: Option<String>,
        #[command(flatten)]
        run: RunArg,
    },
    /// Close a finding with a reason. `--cleanup` removes its 1 recorded
    /// worktree, only when no work can be lost.
    Dismiss {
        finding: i64,
        reason: String,
        #[arg(long)]
        cleanup: bool,
    },
    /// Worker rows (plumbing for tests and debugging).
    #[command(hide = true)]
    Worker {
        #[command(subcommand)]
        command: WorkerCommand,
    },
    /// The old session-ledger plumbing.
    Legacy {
        #[command(subcommand)]
        command: LegacyCommand,
    },
    /// The run's history: every event, oldest first (wakes included).
    Events {
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Print the task ledger's file path.
    Path,
    /// (operator) Set the ledger from schema 16 back to 15, so that horch
    /// 0.7.16 can use it again. Every record stays. It refuses while a
    /// process of this horch runs. The order of the commands is in
    /// docs/ledger-schema-change.md.
    StepBack,
    /// The run board: the Check-in headline line first, then the stage
    /// line, the time to land and the run summary. With --records, the
    /// recorded facts of the run instead. Read-only.
    Facts(super::taskledger_facts::FactsArgs),
}

impl LedgerCommand {
    pub fn starts_a_quiet_watchdog(&self) -> bool {
        use LedgerCommand as C;
        !matches!(
            self,
            C::Watch { .. }
                | C::Status { .. }
                | C::Show { .. }
                | C::Events { .. }
                | C::Facts(_)
                | C::Path
                | C::StepBack
                | C::PlanWorkers { .. }
                | C::Steps { .. }
                | C::Complexity { .. }
                | C::Unfinished { .. }
                | C::AddMap(AddMapArgs { dry_run: true, .. })
                | C::Import { dry_run: true, .. }
                | C::AutoSpawn {
                    command: AutoSpawnCommand::Status { .. }
                }
                | C::Run {
                    command: RunCommand::List { .. } | RunCommand::Notices { .. }
                }
                | C::Legacy {
                    command: LegacyCommand::Get { .. }
                        | LegacyCommand::HasSession { .. }
                        | LegacyCommand::List { .. }
                        | LegacyCommand::Path
                }
        )
    }
}

pub fn report_request(command: &LedgerCommand) -> Option<horch_core::messaging::report::Request> {
    match command {
        LedgerCommand::Progress { text } => {
            Some(horch_core::messaging::report::Request::Progress { text: text.clone() })
        }
        _ => None,
    }
}

pub(crate) fn words_and_files(command: &LedgerCommand) -> Option<(Vec<String>, Vec<PathBuf>)> {
    let words = |name: &str| vec!["ledger".to_string(), name.to_string()];
    match command {
        LedgerCommand::Debug(args) => Some(args.words_and_files()),
        LedgerCommand::Handoff { path } => Some((words("handoff"), vec![path.clone()])),
        LedgerCommand::PrNote { file, no_section } => {
            let mut words = words("pr-note");
            words.extend(no_section.iter().map(|why| format!("--no-section={why}")));
            Some((words, file.iter().cloned().collect()))
        }
        LedgerCommand::Done {
            summary,
            unlanded,
            output,
            findings: false,
        } => {
            let mut words = words("done");
            words.extend(unlanded.iter().map(|why| format!("--unlanded={why}")));
            words.push("--".into());
            words.extend(summary.iter().cloned());
            Some((words, output.clone()))
        }
        _ => None,
    }
}

#[derive(Args, Clone, Default)]
pub struct RunArg {
    /// The run: an id or a slug. Default: the 1 active run of this project.
    #[arg(long = "run", value_name = "RUN")]
    pub run: Option<String>,
}

impl RunArg {
    pub fn named(&self, ctx: &RuntimeContext) -> Option<String> {
        self.run.clone().or_else(|| ctx.settings.run_id.clone())
    }
}

pub fn project_root(ctx: &RuntimeContext) -> Result<PathBuf> {
    let dir = ctx.paths.project()?;
    let git = Git::new(&ctx.bins.harness.git);
    Ok(git
        .main_root(&dir)
        .unwrap_or_else(|| dir.canonicalize().unwrap_or(dir)))
}

pub fn resolve_run(ctx: &RuntimeContext, store: &Store, arg: &RunArg) -> Result<Run> {
    let explicit = arg.named(ctx);
    if explicit.is_none() {
        if let Some(run) = worker_run(ctx, store)? {
            return Ok(run);
        }
    }
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string());
    let (run, note) = runs::resolve(
        store.conn(),
        &project_root(ctx)?,
        explicit.as_deref(),
        workspace.as_deref(),
    )?;
    if let Some(note) = note {
        eprintln!("horch: {note}");
    }
    Ok(run)
}

fn worker_run(ctx: &RuntimeContext, store: &Store) -> Result<Option<Run>> {
    let Some(wid) = worker_id_opt(ctx) else {
        return Ok(None);
    };
    let Some(w) = workers::find(store.conn(), &wid)? else {
        return Ok(None);
    };
    w.run_id.map(|r| runs::get(store.conn(), &r)).transpose()
}

fn orchestrator_only(ctx: &RuntimeContext, store: &Store, what: &str) -> Result<()> {
    refuse_a_worker(ctx, store, &format!("horch ledger {what}"))
}

pub(crate) fn refuse_a_worker(ctx: &RuntimeContext, store: &Store, command: &str) -> Result<()> {
    if let Some(wid) = ctx.worker.as_ref().and_then(|w| w.worker_id.as_deref()) {
        if let Some(w) = workers::find(store.conn(), wid)? {
            if w.kind == WorkerKind::Worker.as_str() {
                bail!("{command} is for the orchestrator, not a worker");
            }
        }
    }
    Ok(())
}

pub(crate) fn worker_id_opt(ctx: &RuntimeContext) -> Option<String> {
    let caller = ctx.worker.as_ref()?;
    let id = caller.worker_id.as_deref()?;
    let is_orchestrator = match caller.role.as_deref() {
        Some(role) => role == orchestrator::ROLE,
        None => Store::read_closed(&ctx.paths.ledger_db, |store| {
            let row = workers::find(store.conn(), id)?;
            Ok(row.is_some_and(|w| w.kind == WorkerKind::Orchestrator.as_str()))
        })
        .unwrap_or(false),
    };
    (!is_orchestrator).then(|| id.to_owned())
}

pub fn worker_id(ctx: &RuntimeContext) -> Result<String> {
    worker_id_opt(ctx)
        .context("HORCH_WORKER_ID is not set: run this from a worker pane that horch spawn opened")
}

pub(super) fn json(v: &impl serde::Serialize) -> Result<()> {
    output::println(&serde_json::to_string_pretty(v)?);
    Ok(())
}

enum Group {
    Board,
    Control,
    Worker,
    Admin,
}

fn group_of(command: &LedgerCommand) -> Group {
    use LedgerCommand as C;
    if matches!(
        command,
        C::Status { .. }
            | C::Show { .. }
            | C::Run { .. }
            | C::Add(_)
            | C::Task(_)
            | C::AddMap(_)
            | C::PlanWorkers { .. }
            | C::Events { .. }
    ) {
        Group::Board
    } else if matches!(
        command,
        C::AutoSpawn { .. }
            | C::Fallback { .. }
            | C::Cancel { .. }
            | C::Unblock { .. }
            | C::Requeue { .. }
            | C::SetCheck { .. }
            | C::Refresh { .. }
            | C::Hold { .. }
            | C::Waive { .. }
            | C::Stop { .. }
            | C::Reap { .. }
            | C::TaskOwn { .. }
            | C::Group { .. }
            | C::Gate { .. }
            | C::OrchestratorStep { .. }
    ) {
        Group::Control
    } else if matches!(
        command,
        C::Claim { .. }
            | C::Worktree { .. }
            | C::Debug(_)
            | C::Finish { .. }
            | C::PrNote { .. }
            | C::Steps { .. }
            | C::Done { .. }
            | C::Handoff { .. }
            | C::Progress { .. }
            | C::Note { .. }
            | C::Step { .. }
    ) {
        Group::Worker
    } else {
        Group::Admin
    }
}

pub fn run(ctx: &RuntimeContext, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Legacy { command } = command {
        return super::sessionscmd::run(ctx, command);
    }
    if let LedgerCommand::Gc = command {
        return super::worktree::gc(ctx).map(|()| ExitCode::SUCCESS);
    }
    if let LedgerCommand::StepBack = command {
        return step_back_cmd(ctx);
    }
    if let LedgerCommand::Path = command {
        output::println(&ctx.paths.ledger_db.display().to_string());
        return Ok(ExitCode::SUCCESS);
    }
    if let LedgerCommand::Facts(args) = &command {
        return super::taskledger_facts::facts_cmd(ctx, args);
    }
    if let LedgerCommand::Complexity { json: as_json } = command {
        return super::taskledger_complexity::complexity_cmd(ctx, as_json);
    }
    if let LedgerCommand::AddMap(args) = &command {
        if let Some(checked) = answer_dry_run(ctx, args)? {
            return Ok(checked);
        }
    }
    if let Some(done) = super::taskledger_broker::run(ctx, &command)? {
        return Ok(done);
    }
    let store = taskledger::open(ctx)?;
    let before = match changes_waits(&command) {
        true => Some(last_event(&store)?),
        false => None,
    };
    let result = match group_of(&command) {
        Group::Board => board_cmd(ctx, store, command),
        Group::Control => control_cmd(ctx, store, command),
        Group::Worker => worker_side_cmd(ctx, store, command),
        Group::Admin => admin_cmd(ctx, store, command),
    };
    if let Some(event_id) = before {
        if let Err(e) = reconcile_changed_runs(ctx, event_id) {
            eprintln!("horch ledger: the changed runs were not read: {e:#}");
        }
    }
    result
}

fn changes_waits(command: &LedgerCommand) -> bool {
    use LedgerCommand as C;
    matches!(
        command,
        C::Add(_)
            | C::AddMap(_)
            | C::Task(_)
            | C::Run { .. }
            | C::AutoSpawn { .. }
            | C::Cancel { .. }
            | C::Fallback { .. }
            | C::Hold { .. }
            | C::Reap { .. }
            | C::Refresh { .. }
            | C::Requeue { .. }
            | C::Stop { .. }
            | C::Unblock { .. }
            | C::Claim { .. }
            | C::Debug(_)
            | C::Finish { .. }
            | C::Handoff { .. }
            | C::Reopen { .. }
            | C::TaskOwn { .. }
            | C::Group { .. }
            | C::Gate { .. }
            | C::OrchestratorStep { .. }
    )
}

fn last_event(store: &Store) -> Result<i64> {
    let newest = "SELECT COALESCE(max(event_id), 0) FROM events";
    Ok(store.conn().query_row(newest, [], |r| r.get(0))?)
}

fn reconcile_changed_runs(ctx: &RuntimeContext, after_event: i64) -> Result<()> {
    let store = taskledger::open(ctx)?;
    let mut changed = store
        .conn()
        .prepare("SELECT DISTINCT run_id FROM events WHERE event_id > ?1 AND run_id IS NOT NULL")?;
    let runs = changed
        .query_map([after_event], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    for run_id in runs {
        super::taskledger_watch::reconcile_run(ctx, &store, &run_id);
    }
    Ok(())
}

fn board_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Status { run, json: as_json } = command {
        return status_cmd(ctx, &store, &run, as_json);
    }
    if let LedgerCommand::Show {
        key,
        run,
        json: as_json,
    } = command
    {
        return show(ctx, &store, &key, &run, as_json);
    }
    if let LedgerCommand::Run { command } = command {
        return run_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Add(args) = command {
        return add(ctx, &mut store, args);
    }
    if let LedgerCommand::Task(args) = command {
        return task_cmd(ctx, &mut store, args);
    }
    if let LedgerCommand::AddMap(args) = command {
        return add_map(ctx, &mut store, &args);
    }
    if let LedgerCommand::PlanWorkers { run, json: as_json } = command {
        return plan_workers_cmd(ctx, &store, &run, as_json);
    }
    if let LedgerCommand::Events { run, json: as_json } = command {
        return events_cmd(ctx, &store, &run, as_json);
    }
    unreachable!("not a board command")
}

fn control_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::AutoSpawn { command } = command {
        return auto_spawn_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Gate { command } = command {
        return run_gate(ctx, &mut store, command);
    }
    if let LedgerCommand::OrchestratorStep { command } = command {
        return run_orchestrator_step(ctx, &mut store, command);
    }
    if let LedgerCommand::Fallback { task, reason, run } = command {
        return fallback_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Cancel {
        task, reason, run, ..
    } = command
    {
        return cancel_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Unblock { task, from, run } = command {
        return unblock_cmd(ctx, &mut store, &task, &from, &run);
    }
    if let LedgerCommand::Requeue {
        task,
        reason,
        same,
        run,
    } = command
    {
        let why = match same {
            Some(why) => RequeueWhy::Same(why),
            None => RequeueWhy::Reason(reason.unwrap_or_default()),
        };
        return requeue_cmd(ctx, &mut store, &task, &why, &run);
    }
    if let LedgerCommand::SetCheck {
        task,
        command,
        reason,
        timeout,
        run,
    } = command
    {
        let change = CheckChange {
            command: &command,
            reason: &reason,
            timeout,
        };
        return set_check_cmd(ctx, &mut store, &task, &change, &run);
    }
    if let LedgerCommand::Refresh { task, run } = command {
        return refresh_cmd(ctx, &mut store, &task, &run);
    }
    if let LedgerCommand::Hold { task, reason, run } = command {
        return hold_cmd(ctx, &mut store, &task, &reason, &run);
    }
    if let LedgerCommand::Waive {
        task,
        finding,
        reason,
        run,
    } = command
    {
        return waive_cmd(ctx, &mut store, &task, &finding, &reason, &run);
    }
    if let LedgerCommand::Stop {
        targets,
        reason,
        run,
        json: as_json,
    } = command
    {
        let (workers, reason) = stop_targets(targets, reason)?;
        return stop_cmd(ctx, &mut store, &workers, &reason, &run, as_json);
    }
    if let LedgerCommand::Reap {
        worker,
        reason,
        run,
        json: as_json,
    } = command
    {
        return reap_cmd(ctx, &mut store, &worker, &reason, &run, as_json);
    }
    if let LedgerCommand::TaskOwn { command } = command {
        return run_task_own(ctx, &mut store, command);
    }
    if let LedgerCommand::Group { command } = command {
        return run_group(ctx, &mut store, command);
    }
    unreachable!("not a control command")
}

fn worker_side_cmd(
    ctx: &RuntimeContext,
    mut store: Store,
    command: LedgerCommand,
) -> Result<ExitCode> {
    if let LedgerCommand::Claim { json: as_json } = command {
        return claim(ctx, &mut store, as_json);
    }
    if let LedgerCommand::Worktree { command } = command {
        return worktree_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Debug(args) = command {
        return debug_cmd(ctx, &mut store, &args);
    }
    if let LedgerCommand::Finish {
        json: as_json,
        rereview,
        wait,
        run_steps,
    } = command
    {
        let how = super::taskledger_finish::How {
            as_json,
            rereview,
            wait,
            run_steps,
        };
        return super::taskledger_finish::finish_cmd(ctx, &mut store, how);
    }
    if let LedgerCommand::PrNote { file, no_section } = command {
        return super::taskledger_finish::pr_note_cmd(
            ctx,
            &store,
            file.as_deref(),
            no_section.as_deref(),
        );
    }
    if let LedgerCommand::Steps {
        task,
        run,
        json: as_json,
    } = command
    {
        return steps_cmd(ctx, &store, task, &run, as_json);
    }
    if let LedgerCommand::Done {
        summary,
        unlanded,
        output,
        findings,
    } = command
    {
        let summary = summary.join(" ");
        if findings {
            deliver_findings(ctx, &store, &summary)?;
        }
        drop(store);
        return done_exit(ctx, &summary, unlanded.as_deref(), &output);
    }
    if let LedgerCommand::Handoff { path } = command {
        return handoff_cmd(ctx, store, &path).map(|()| ExitCode::SUCCESS);
    }
    if let LedgerCommand::Progress { text } = command {
        return progress(ctx, EventKind::Progress, &text);
    }
    if let LedgerCommand::Note { text } = command {
        return progress(ctx, EventKind::Note, &text);
    }
    if let LedgerCommand::Step {
        skill,
        step_id,
        status,
        note,
        json: as_json,
    } = command
    {
        let report = StepReport {
            skill,
            step_id,
            status,
            note,
        };
        return step_cmd(ctx, &mut store, &report, as_json);
    }
    unreachable!("not a worker command")
}

fn admin_cmd(ctx: &RuntimeContext, mut store: Store, command: LedgerCommand) -> Result<ExitCode> {
    if let LedgerCommand::Import {
        dry_run,
        json: as_json,
    } = command
    {
        return import_cmd(ctx, &mut store, dry_run, as_json);
    }
    if let LedgerCommand::Unfinished {
        project,
        json: as_json,
    } = command
    {
        return unfinished_cmd(ctx, &mut store, project.as_deref(), as_json);
    }
    if let LedgerCommand::Reopen {
        finding,
        file,
        primary,
        fallback,
        check,
        run,
    } = command
    {
        return {
            let ticket = ReopenTicket {
                file,
                primary,
                fallback,
                check,
            };
            reopen_cmd(ctx, &mut store, finding, ticket, &run)
        };
    }
    if let LedgerCommand::Dismiss {
        finding,
        reason,
        cleanup,
    } = command
    {
        return dismiss_cmd(ctx, &store, finding, &reason, cleanup);
    }
    if let LedgerCommand::Worker { command } = command {
        return worker_cmd(ctx, &mut store, command);
    }
    if let LedgerCommand::Watch {
        run,
        once,
        force,
        json: as_json,
    } = command
    {
        return {
            let r = resolve_run(ctx, &store, &run)?;
            super::taskledger_watch::watch(ctx, store, &r, once, force, as_json)
        };
    }
    unreachable!("not a admin command")
}

pub(super) fn exit_of(complete: bool) -> ExitCode {
    if complete {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(EXIT_NOT_COMPLETE)
    }
}

pub fn stop_grace(ctx: &RuntimeContext) -> std::time::Duration {
    ctx.settings
        .stop_grace
        .unwrap_or(std::time::Duration::from_secs(10))
}

pub struct HerdrPanes(RuntimeContext);

impl HerdrPanes {
    pub fn new(ctx: &RuntimeContext) -> HerdrPanes {
        HerdrPanes(ctx.clone())
    }

    pub fn host(&self, backend: horch_core::runtime::Backend) -> horch_core::workspace::PaneHost {
        let host = horch_core::workspace::PaneHost::for_backend(&self.0, backend);
        within_the_answer_limit(&self.0, host)
    }
}

const PANE_ANSWERS_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

pub fn within_the_answer_limit(
    ctx: &RuntimeContext,
    host: horch_core::workspace::PaneHost,
) -> horch_core::workspace::PaneHost {
    let limit = ctx.settings.faults.indexed("pane-answer-ms");
    host.with_timeout(
        limit
            .and_then(|ms| ms.parse().ok())
            .map_or(PANE_ANSWERS_WITHIN, std::time::Duration::from_millis),
    )
}

pub fn is_timeout(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|cause| cause.downcast_ref::<std::io::Error>())
        .any(|io| io.kind() == std::io::ErrorKind::TimedOut)
}

impl stop::Panes for HerdrPanes {
    fn exists(&self, pane: &str) -> bool {
        self.exists_on(self.0.herdr.backend, pane)
    }
    fn close(&self, pane: &str) -> Result<()> {
        self.close_on(self.0.herdr.backend, pane)
    }
    fn exists_on(&self, backend: horch_core::runtime::Backend, pane: &str) -> bool {
        match self.host(backend).pane_get(pane) {
            Ok(_) => true,
            Err(e) => is_timeout(&e),
        }
    }
    fn close_on(&self, backend: horch_core::runtime::Backend, pane: &str) -> Result<()> {
        horch_core::workspace::arrange::close_worker_pane(&self.0, &self.host(backend), pane)
    }
}

#[cfg(test)]
mod tests {
    use super::finish_cmd::Stopper;
    use super::{
        autospawn_cmd, claim_cmd, debug_cmd, finish_cmd, gate_cmd, group_cmd, map_cmd,
        orchestrator_step_cmd, queue_cmd, read_cmd, run_cmd, step_back_cmd, Git, LedgerCommand,
        Run,
    };
    use clap::{FromArgMatches, Subcommand};
    use horch_core::roster::{ExecDecision, Roster};
    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::taskledger::finish;
    use horch_core::taskledger::model::Actor;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::stop;
    use horch_core::taskledger::tasks::{self, ClaimOutcome, Claimed, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};
    use horch_core::taskledger::Store;
    use std::path::Path;

    #[test]
    fn orchestrator_resolves_the_new_run_after_its_first_run_closes() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, worker_id) = orchestrator_with_worker_id(dir.path());
        let next = store
            .immediate(|tx| {
                let first = runs::create(tx, dir.path(), &workspace_run("first"))?;
                workers::bind_run(tx, &worker_id, &first.run_id)?;
                runs::set_orchestrator(tx, &first.run_id, &worker_id)?;
                runs::close(tx, &first.run_id, super::taskledger::model::RunStatus::Done)?;
                runs::create(tx, dir.path(), &workspace_run("next"))
            })
            .unwrap();
        let resolved = super::resolve_run(&ctx, &store, &super::RunArg::default()).unwrap();
        assert_eq!(resolved.run_id, next.run_id);
    }

    pub(super) fn orchestrator_with_worker_id(root: &Path) -> (RuntimeContext, Store, String) {
        let ledger = root.join("ledger.sqlite3");
        let store = Store::open(&ledger).unwrap();
        let worker_id = workers::insert_orchestrator(
            store.conn(),
            &workers::NewOrchestrator {
                project_root: root.display().to_string(),
                persona: "orchestrator".into(),
                harness: Some("claude".into()),
                model: Some("opus".into()),
                effort: None,
                workspace_id: Some("w1".into()),
                pane_id: Some("p1".into()),
                legacy_record_id: Some("rec-1".into()),
                session_id: Some("mint-1".into()),
                transcript_path: None,
                resumed_from_session: None,
                previous_worker_id: None,
                backend: horch_core::runtime::Backend::Herdr,
            },
        )
        .unwrap();
        let env = MapEnv::new(root)
            .with("HORCH_STATE_DIR", root.join("state").to_str().unwrap())
            .with("HORCH_LEDGER_DB", ledger.to_str().unwrap())
            .with("HORCH_WORKSPACE_ID", "w1")
            .with("HORCH_WORKER_ID", &worker_id);
        (RuntimeContext::from_env(&env).unwrap(), store, worker_id)
    }

    fn workspace_run(slug: &str) -> NewRun {
        NewRun {
            slug: slug.into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        }
    }

    pub(super) fn claimed(
        dir: &Path,
        root: &Path,
        branch: Option<&str>,
        shape: impl FnOnce(&mut NewTask),
    ) -> (RuntimeContext, Store, Claimed) {
        let ctx = RuntimeContext::from_env(&MapEnv::new(dir).with("HOME", &dir.to_string_lossy()))
            .unwrap();
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            run_branch: branch.map(str::to_string),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, root, &new_run))
            .unwrap();
        let mut task = NewTask::work("t", "tickets/t.md", "dev");
        shape(&mut task);
        store
            .immediate(|tx| tasks::add(tx, &run, &task, Actor::Orchestrator))
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| tasks::claim(tx, &worker)).unwrap()
        else {
            panic!("the worker claims the task");
        };
        (ctx, store, *c)
    }

    pub(super) fn project(dir: &Path, ticket: bool) -> std::path::PathBuf {
        let root = dir.join("project");
        std::fs::create_dir_all(root.join("tickets")).unwrap();
        if ticket {
            std::fs::write(root.join("tickets/t.md"), "# t\n").unwrap();
        }
        root.canonicalize().unwrap()
    }

    fn leaves(command: &clap::Command, above: &str) -> Vec<String> {
        let below = command.get_subcommands().flat_map(|c| {
            let name = format!("{above} {}", c.get_name());
            let name = name.trim().to_string();
            if c.has_subcommands() {
                leaves(c, &name)
            } else {
                vec![name]
            }
        });
        below.collect()
    }

    #[test]
    fn rb_f03_every_ledger_command_says_whether_it_writes_and_claims() {
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let mut commands = leaves(&ledger, "");
        commands.sort();
        let mut listed = [
            autospawn_cmd::CLAIMS,
            autospawn_cmd::READS,
            run_cmd::CLAIMS,
            run_cmd::WRITES_WITHOUT_A_CLAIM,
            run_cmd::READS,
            queue_cmd::CLAIMS,
            queue_cmd::WRITES_WITHOUT_A_CLAIM,
            queue_cmd::READS,
            map_cmd::CLAIMS,
            map_cmd::WRITES_WITHOUT_A_CLAIM,
            map_cmd::READS,
            group_cmd::CLAIMS,
            group_cmd::WRITES_WITHOUT_A_CLAIM,
            group_cmd::READS,
            gate_cmd::CLAIMS,
            gate_cmd::WRITES_WITHOUT_A_CLAIM,
            gate_cmd::READS,
            orchestrator_step_cmd::CLAIMS,
            orchestrator_step_cmd::WRITES_WITHOUT_A_CLAIM,
            orchestrator_step_cmd::READS,
            claim_cmd::CLAIMS,
            claim_cmd::WRITES_WITHOUT_A_CLAIM,
            claim_cmd::READS,
            debug_cmd::CLAIMS,
            debug_cmd::WRITES_WITHOUT_A_CLAIM,
            debug_cmd::READS,
            finish_cmd::CLAIMS,
            finish_cmd::WRITES_WITHOUT_A_CLAIM,
            finish_cmd::READS,
            read_cmd::CLAIMS,
            read_cmd::WRITES_WITHOUT_A_CLAIM,
            read_cmd::READS,
            step_back_cmd::WRITES_WITHOUT_A_CLAIM,
        ]
        .concat();
        listed.sort();
        assert_eq!(
            commands, listed,
            "put a new ledger command in 1 of the 3 lists of its module. A command that changes a run \
             resolves it with run_to_change and goes in CLAIMS"
        );
    }

    fn argv_of(command: &str) -> Vec<String> {
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let mut leaf = &ledger;
        for name in command.split(' ') {
            leaf = leaf.find_subcommand(name).unwrap();
        }
        let mut argv = vec!["ledger".to_string()];
        argv.extend(command.split(' ').map(String::from));
        let options = leaf.get_opts().filter(|arg| arg.is_required_set());
        argv.extend(options.flat_map(|arg| [format!("--{}", arg.get_long().unwrap()), "1".into()]));
        for arg in leaf.get_positionals() {
            argv.extend(arg.is_last_set().then(|| "--".to_string()));
            let words = arg.get_possible_values();
            argv.push(words.first().map_or("1", |w| w.get_name()).into());
        }
        argv
    }

    fn parsed(argv: &[String]) -> LedgerCommand {
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let matches = ledger.try_get_matches_from(argv);
        let matches = matches.unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        LedgerCommand::from_arg_matches(&matches).unwrap()
    }

    #[test]
    fn only_a_command_that_changes_the_ledger_starts_a_quiet_watchdog() {
        let starts_none: Vec<&str> = [
            autospawn_cmd::READS,
            run_cmd::READS,
            queue_cmd::READS,
            claim_cmd::READS,
            finish_cmd::READS,
            read_cmd::READS,
            &["unfinished", "watch", "step-back"],
        ]
        .concat();
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        for command in leaves(&ledger, "") {
            assert_eq!(
                parsed(&argv_of(&command)).starts_a_quiet_watchdog(),
                !starts_none.contains(&command.as_str()),
                "{command}"
            );
        }
        for command in ["add-map", "import"] {
            let mut dry_run = argv_of(command);
            dry_run.push("--dry-run".into());
            assert!(!parsed(&dry_run).starts_a_quiet_watchdog(), "{command}");
        }
    }

    fn takes_check(cmd: &clap::Command) -> bool {
        cmd.get_arguments().any(|a| a.get_long() == Some("check"))
            || cmd.get_subcommands().any(takes_check)
    }

    #[test]
    fn no_allowed_ledger_subcommand_takes_a_check_command() {
        let roster = Roster::builtin().unwrap();
        let ledger = LedgerCommand::augment_subcommands(clap::Command::new("ledger"));
        let tokens = |pattern: &str| -> Vec<String> {
            pattern
                .split(',')
                .map(|t| t.trim().trim_matches('"').to_string())
                .collect()
        };
        let allowed = |sub: &str| {
            let argv = ["horch", "ledger", sub];
            let matching: Vec<ExecDecision> = roster
                .exec_rules()
                .iter()
                .filter(|r| {
                    let p = tokens(&r.pattern);
                    p.len() <= argv.len() && p.iter().zip(argv).all(|(t, a)| t == a)
                })
                .map(|r| r.decision)
                .collect();
            !matching.is_empty() && !matching.contains(&ExecDecision::Forbidden)
        };
        let with_check: Vec<&str> = ledger
            .get_subcommands()
            .filter(|c| takes_check(c))
            .map(|c| c.get_name())
            .collect();
        assert!(with_check.contains(&"add"), "{with_check:?}");
        assert!(with_check.contains(&"reopen"), "{with_check:?}");
        for sub in &with_check {
            assert!(
                !allowed(sub),
                "'horch ledger {sub}' takes --check and is allowed"
            );
        }
        for rule in roster.exec_rules() {
            let p = tokens(&rule.pattern);
            if p.len() > 2 && p[..2] == ["horch", "ledger"] {
                assert!(
                    ledger.find_subcommand(&p[2]).is_some(),
                    "the rule {:?} names no ledger subcommand",
                    rule.pattern
                );
            }
        }
    }

    pub(super) fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[derive(Default)]
    pub(super) struct FakeProcs {
        gone: std::cell::RefCell<Vec<u32>>,
        pub(super) sent: std::cell::RefCell<Vec<(u32, horch_core::procid::Stop)>>,
    }

    impl stop::Processes for FakeProcs {
        fn is_same(&self, pid: u32, started: u64) -> bool {
            started == 7 && !self.gone.borrow().contains(&pid)
        }
        fn exists(&self, pid: u32) -> bool {
            !self.gone.borrow().contains(&pid)
        }
        fn stop_same(&self, pid: u32, started: u64, how: horch_core::procid::Stop) -> bool {
            if !self.is_same(pid, started) {
                return false;
            }
            self.sent.borrow_mut().push((pid, how));
            self.gone.borrow_mut().push(pid);
            true
        }
    }

    struct Nothing;

    impl stop::Processes for Nothing {
        fn is_same(&self, _: u32, _: u64) -> bool {
            false
        }
        fn exists(&self, _: u32) -> bool {
            false
        }
        fn stop_same(&self, _: u32, _: u64, _: horch_core::procid::Stop) -> bool {
            false
        }
    }

    impl stop::Panes for Nothing {
        fn exists(&self, _: &str) -> bool {
            false
        }
        fn close(&self, _: &str) -> anyhow::Result<()> {
            Ok(())
        }
    }

    fn fast() -> stop::StopOptions {
        stop::StopOptions {
            grace: std::time::Duration::from_millis(30),
            poll: std::time::Duration::from_millis(5),
            ..Default::default()
        }
    }

    pub(super) fn no_stops() -> Stopper<'static> {
        Stopper {
            panes: &Nothing,
            procs: &Nothing,
            opts: fast(),
        }
    }

    pub(super) fn stopper(procs: &FakeProcs) -> Stopper<'_> {
        Stopper {
            panes: &Nothing,
            procs,
            opts: fast(),
        }
    }

    pub(super) fn running(dir: &Path) -> (RuntimeContext, Store, Run, Claimed) {
        let root = dir.join("project");
        std::fs::create_dir_all(&root).unwrap();
        let (ctx, store, c) = claimed(dir, &root, None, |_| {});
        store
            .conn()
            .execute(
                "UPDATE workers SET agent_pid = 4000, agent_started = 7,
                    supervisor_pid = 4001, supervisor_started = 7",
                [],
            )
            .unwrap();
        let run = runs::get(store.conn(), &c.task.run_id).unwrap();
        (ctx, store, run, c)
    }

    pub(super) fn requeues(store: &Store) -> i64 {
        store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE kind = 'requeued'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    pub(super) fn term_to_both() -> Vec<(u32, horch_core::procid::Stop)> {
        use horch_core::procid::Stop;
        vec![(4000, Stop::Term), (4001, Stop::Term)]
    }

    pub(super) fn task_world(
        dir: &Path,
        root: &Path,
        workspace: Option<&str>,
    ) -> (RuntimeContext, Store) {
        let mut env = MapEnv::new(root)
            .with("HOME", &dir.to_string_lossy())
            .with("HORCH_PROJECT_DIR", root.to_str().unwrap());
        if let Some(ws) = workspace {
            env = env.with("HORCH_WORKSPACE_ID", ws);
        }
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        (ctx, store)
    }

    pub(super) fn task_args(
        title: &str,
        file: Option<&Path>,
        check: Option<&str>,
    ) -> super::TaskArgs {
        super::TaskArgs {
            title: title.into(),
            persona: "opus".into(),
            file: file.map(Path::to_path_buf),
            check: check.map(str::to_string),
            skills: Vec::new(),
            supersedes: None,
        }
    }

    pub(super) const HC_WORKSPACE: &str = "sp5465b3798dd0df521adb0ec7c4a3692d";

    pub(super) fn git_project(dir: &Path) -> std::path::PathBuf {
        let root = dir.join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        root.canonicalize().unwrap()
    }

    pub(super) fn one_off(ctx: &RuntimeContext, store: &mut Store, title: &str) -> Run {
        queue_cmd::queue_one_off_in(ctx, store, task_args(title, None, None))
            .unwrap()
            .0
    }

    pub(super) fn claimed_one_off(store: &mut Store, run: &Run) -> String {
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let id = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let claim = store.immediate(|tx| tasks::claim(tx, &id)).unwrap();
        assert!(matches!(claim, ClaimOutcome::Claimed(_)));
        id
    }

    pub(super) fn new_worktree(
        store: &mut Store,
        worker: &str,
        name: &str,
        from: Option<&str>,
        scratch: bool,
    ) -> anyhow::Result<finish::WorktreeRow> {
        let git = Git::new("git");
        horch_core::taskledger::worktree_ops::create(store, &git, worker, name, from, scratch, None)
    }
}
