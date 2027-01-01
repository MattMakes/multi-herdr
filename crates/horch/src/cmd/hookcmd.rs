use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Subcommand;
use horch_core::execution::store::ExecutionStore;
use horch_core::hooks::builtin;
use horch_core::hooks::spec::RunLimit;
use horch_core::hooks::switch::{no_effect, Switch, ALL};
use horch_core::hooks::{self, Host, LeveledHook};
use horch_core::roster::hooks::{BuiltinHook, HookEvent};
use horch_core::roster::{Roster, Teammate};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::workers;
use horch_core::taskledger::{self, Store};
use horch_core::telemetry::hook_runs::{self, HookOutcome, HookSummary};
use serde_json::Value;

use super::taskledger::{refuse_a_worker, resolve_run, RunArg};
use crate::output;

const SESSION_START_LOCK_WAIT: Duration = Duration::from_secs(3);

#[derive(Subcommand)]
pub enum HookCommand {
    /// Run the hooks of 1 event of a session. The harness of a worker pane
    /// starts it, with its own JSON on stdin. It always exits 0.
    Run {
        /// The spec.json that horch wrote at the launch of the pane.
        #[arg(long, value_name = "FILE")]
        spec: PathBuf,
        /// pre_tool, post_tool or turn_end.
        #[arg(long, value_parser = native_event)]
        event: HookEvent,
    },
    SessionStart {
        #[arg(long, value_name = "ID")]
        worker_id: Option<String>,
        #[arg(long, value_name = "ID")]
        record_id: Option<String>,
    },
    /// The built-in hooks, the hooks of 1 teammate, or the counts of past runs.
    List {
        /// The merged hooks of this teammate, with the level that declares each.
        #[arg(long, value_name = "NAME")]
        teammate: Option<String>,
        /// Count the outcomes of each hook, with its median time.
        #[arg(long, conflicts_with = "teammate")]
        runs: bool,
    },
    /// Turn a hook off, also in the panes that run now. Only the orchestrator
    /// and the operator can.
    Off(SwitchArgs),
    /// Turn a hook on again. Only the orchestrator and the operator can.
    On(SwitchArgs),
}

#[derive(clap::Args)]
pub struct SwitchArgs {
    /// The id of a hook, or `all`.
    id: String,
    /// Only for the worker of this task.
    #[arg(long, value_name = "T-<n>", value_parser = task_key)]
    task: Option<String>,
    /// The run of the task: an id or a slug. Default: the 1 active run of this
    /// project.
    #[arg(long, value_name = "RUN", requires = "task")]
    run: Option<String>,
}

pub fn run(ctx: &RuntimeContext, command: HookCommand) -> Result<ExitCode> {
    match command {
        HookCommand::Run { spec, event } => {
            let host = Host::from_context(ctx);
            if let Some(answer) = hooks::answer_native(&host, &spec, event, std::io::stdin()) {
                output::println(&answer);
            }
        }
        HookCommand::SessionStart {
            worker_id,
            record_id,
        } => {
            let _ = handle_session_start(
                ctx,
                worker_id.as_deref(),
                record_id.as_deref(),
                std::io::stdin(),
            );
        }
        HookCommand::List { runs: true, .. } => list_runs(ctx)?,
        HookCommand::List {
            teammate: Some(name),
            ..
        } => list_of_teammate(ctx, &name)?,
        HookCommand::List { .. } => list_builtins(ctx),
        HookCommand::Off(args) => turn_off(ctx, &args)?,
        HookCommand::On(args) => turn_on(ctx, &args)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn handle_session_start(
    ctx: &RuntimeContext,
    worker_id: Option<&str>,
    record_id: Option<&str>,
    stdin: impl Read,
) -> Result<()> {
    let Some(input) = session_start_input(stdin) else {
        return Ok(());
    };
    let Some(session_id) = session_start_text(&input, ["session_id", "sessionId"]) else {
        return Ok(());
    };
    let transcript = session_start_text(&input, ["transcript_path", "transcriptPath"]);
    let env = ctx.worker.as_ref();
    let worker_id = worker_id.or_else(|| env.and_then(|e| e.worker_id.as_deref()));
    let record_id = record_id.or_else(|| env.and_then(|e| e.record_id.as_deref()));
    record_session_start(ctx, worker_id, record_id, session_id, transcript)
}

fn session_start_input(stdin: impl Read) -> Option<Value> {
    const LIMIT: usize = 64 * 1024;
    let mut bytes = Vec::new();
    stdin
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > LIMIT {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn session_start_text<'a>(input: &'a Value, keys: [&str; 2]) -> Option<&'a str> {
    keys.into_iter()
        .filter_map(|key| input[key].as_str())
        .map(str::trim)
        .find(|text| !text.is_empty())
}

fn record_session_start(
    ctx: &RuntimeContext,
    worker_id: Option<&str>,
    record_id: Option<&str>,
    session_id: &str,
    transcript: Option<&str>,
) -> Result<()> {
    if worker_id.is_none() && record_id.is_none() {
        return Ok(());
    }
    let mut ctx = ctx.clone();
    ctx.settings.ledger_wait = Some(SESSION_START_LOCK_WAIT);
    let deadline = Instant::now() + SESSION_START_LOCK_WAIT;
    let Some(store) = taskledger::open_existing(&ctx)? else {
        return Ok(());
    };
    let worker = match (worker_id, record_id) {
        (Some(id), _) => Some(workers::get(store.conn(), id)?),
        (None, Some(id)) => workers::find_by_record(store.conn(), id)?,
        (None, None) => None,
    };
    let Some(worker) = worker else {
        return Ok(());
    };
    let updated = workers::update_session(
        store.conn(),
        &worker.worker_id,
        Some(session_id),
        transcript,
    );
    if let Some(record_id) = worker.legacy_record_id.as_deref().or(record_id) {
        ctx.settings.ledger_wait = Some(deadline.saturating_duration_since(Instant::now()));
        let _ = ExecutionStore::open_in(&ctx)
            .and_then(|store| store.set_session(record_id, session_id));
    }
    updated?;
    Ok(())
}

fn native_event(text: &str) -> Result<HookEvent, String> {
    [HookEvent::PreTool, HookEvent::PostTool, HookEvent::TurnEnd]
        .into_iter()
        .find(|event| event.as_str() == text)
        .ok_or_else(|| "expected pre_tool, post_tool or turn_end".to_string())
}

fn task_key(text: &str) -> Result<String, String> {
    let is_key = text
        .strip_prefix("T-")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    is_key
        .then(|| text.to_string())
        .ok_or_else(|| "expected T-<n>".to_string())
}

fn list_builtins(ctx: &RuntimeContext) {
    let switch = switch_or_warn(ctx);
    for hook in BuiltinHook::ALL {
        let (event, about) = builtin::about(hook);
        output::println(&format!(
            "{}  {}  {}  {}  {about}",
            hook.id(),
            event.as_str(),
            hook.default_on_fail().as_str(),
            switched(ctx, &switch, hook.id())
        ));
    }
}

fn list_of_teammate(ctx: &RuntimeContext, name: &str) -> Result<()> {
    let roster = super::load_roster(ctx, None)?;
    let teammate = roster.require(name)?;
    let hooks = hooks::of_teammate(&roster, teammate);
    if hooks.is_empty() {
        output::println(&format!("{name} has no hooks"));
    }
    let switch = switch_or_warn(ctx);
    for hook in &hooks {
        output::println(&format!(
            "{}  {}  {}  {}  {} s  {}",
            hook.event.as_str(),
            hook.entry.id,
            hook.level.as_str(),
            hook.entry.on_fail.as_str(),
            hook.entry.timeout_s,
            state(ctx, &switch, teammate, hook)
        ));
    }
    Ok(())
}

fn state(ctx: &RuntimeContext, switch: &Switch, teammate: &Teammate, hook: &LeveledHook) -> String {
    let limit = RunLimit::of(teammate);
    match hooks::unsupported(teammate.agent, limit, hook.event, &hook.entry) {
        Some(reason) if !switch.turns_off(&hook.entry.id, None) => {
            format!("not supported: {reason}")
        }
        _ => switched(ctx, switch, &hook.entry.id),
    }
}

fn switched(ctx: &RuntimeContext, switch: &Switch, id: &str) -> String {
    let tasks = switch.tasks_without(id);
    if switch.turns_off(id, None) {
        "off".to_string()
    } else if tasks.is_empty() {
        "on".to_string()
    } else {
        let names: Vec<String> = tasks.iter().map(|id| task_name(ctx, id)).collect();
        format!("off for {}", names.join(", "))
    }
}

fn task_name(ctx: &RuntimeContext, task_id: &str) -> String {
    let named = || -> Result<String> {
        let store = Store::open_read_only(&ctx.paths.ledger_db)?;
        let task = tasks::get(store.conn(), task_id)?;
        Ok(name_in(&runs::get(store.conn(), &task.run_id)?, &task))
    };
    named().unwrap_or_else(|_| format!("the task {task_id}"))
}

fn name_in(run: &Run, task: &Task) -> String {
    format!("{} of run {}", task.short(), run.slug)
}

fn switch_or_warn(ctx: &RuntimeContext) -> Switch {
    let switch = Switch::read(&ctx.paths.config_root).unwrap_or_else(|e| {
        eprintln!("warning: no hook is off, because {e:#}");
        Switch::default()
    });
    for entry in switch.old_entries() {
        eprintln!("warning: {}", no_effect(entry));
    }
    switch
}

fn list_runs(ctx: &RuntimeContext) -> Result<()> {
    let runs = hook_runs::read_all(&ctx.paths.state_root)?;
    if runs.is_empty() {
        output::println("no hook runs");
    }
    for (hook, summary) in hook_runs::summarize(&runs) {
        output::println(&format!("{hook}{}", counts(&summary)));
    }
    Ok(())
}

fn counts(summary: &HookSummary) -> String {
    let mut text: String = HookOutcome::ALL
        .iter()
        .filter_map(|outcome| {
            let count = summary.counts.get(outcome)?;
            Some(format!("  {} {count}", outcome.as_str()))
        })
        .collect();
    if let Some(ms) = summary.median_ms {
        text += &format!("  median {ms} ms");
    }
    text
}

fn turn_off(ctx: &RuntimeContext, args: &SwitchArgs) -> Result<()> {
    let store = taskledger::open(ctx)?;
    refuse_a_worker(ctx, &store, "horch hook off")?;
    let scope = Scope::of(ctx, &store, args)?;
    change(ctx, |switch| switch.turn_off(&args.id, scope.task_id()))?;
    output::println(&format!("{} is off{}", args.id, scope.words()));
    if !is_known(ctx, &args.id) {
        eprintln!(
            "warning: no built-in hook and no teammate has the id '{}'",
            args.id
        );
    }
    Ok(())
}

fn turn_on(ctx: &RuntimeContext, args: &SwitchArgs) -> Result<()> {
    let store = taskledger::open(ctx)?;
    refuse_a_worker(ctx, &store, "horch hook on")?;
    let scope = Scope::of(ctx, &store, args)?;
    let switch = change(ctx, |switch| switch.turn_on(&args.id, scope.task_id()))?;
    let still = if switch.turns_off(&args.id, scope.task_id()) {
        "still off"
    } else {
        "on"
    };
    output::println(&format!("{} is {still}{}", args.id, scope.words()));
    if still != "on" {
        output::println(&format!(
            "another line of {} turns it off",
            ctx.paths.config_root.join("hooks.yaml").display()
        ));
    }
    Ok(())
}

fn change(ctx: &RuntimeContext, edit: impl FnOnce(&mut Switch)) -> Result<Switch> {
    let changed = Switch::change(&ctx.paths.config_root, edit)?;
    for entry in &changed.removed {
        eprintln!(
            "removed the old entry {entry} from hooks.yaml: {}",
            no_effect(entry)
        );
    }
    Ok(changed.switch)
}

struct Scope(Option<(Run, Task)>);

impl Scope {
    fn of(ctx: &RuntimeContext, store: &Store, args: &SwitchArgs) -> Result<Scope> {
        let Some(task) = &args.task else {
            return Ok(Scope(None));
        };
        let run = args.run.clone();
        let run = resolve_run(ctx, store, &RunArg { run })?;
        let task = tasks::resolve(store.conn(), &run.run_id, task)?;
        Ok(Scope(Some((run, task))))
    }

    fn task_id(&self) -> Option<&str> {
        self.0.as_ref().map(|(_, task)| task.task_id.as_str())
    }

    fn words(&self) -> String {
        self.0.as_ref().map_or_else(String::new, |(run, task)| {
            format!(" for {}", name_in(run, task))
        })
    }
}

fn is_known(ctx: &RuntimeContext, id: &str) -> bool {
    id == ALL
        || BuiltinHook::ALL.iter().any(|hook| hook.id() == id)
        || super::load_roster_unwarned(ctx, None).is_ok_and(|roster| is_in_the_roster(&roster, id))
}

fn is_in_the_roster(roster: &Roster, id: &str) -> bool {
    let teammates = roster
        .names()
        .into_iter()
        .filter_map(|name| roster.get(name));
    teammates
        .flat_map(|teammate| hooks::of_teammate(roster, teammate))
        .any(|hook| hook.entry.id == id)
}
