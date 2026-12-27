use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;
use horch_core::hooks::builtin;
use horch_core::hooks::spec::RunLimit;
use horch_core::hooks::switch::{Switch, ALL};
use horch_core::hooks::{self, Host, LeveledHook};
use horch_core::roster::hooks::{BuiltinHook, HookEvent};
use horch_core::roster::{Roster, Teammate};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger;
use horch_core::telemetry::hook_runs::{self, HookOutcome, HookSummary};

use super::taskledger::refuse_a_worker;
use crate::output;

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
}

pub fn run(ctx: &RuntimeContext, command: HookCommand) -> Result<ExitCode> {
    match command {
        HookCommand::Run { spec, event } => {
            let host = Host::from_context(ctx);
            if let Some(answer) = hooks::answer_native(&host, &spec, event, std::io::stdin()) {
                output::println(&answer);
            }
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
            switched(&switch, hook.id())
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
            state(&switch, teammate, hook)
        ));
    }
    Ok(())
}

fn state(switch: &Switch, teammate: &Teammate, hook: &LeveledHook) -> String {
    let limit = RunLimit::of(teammate);
    match hooks::unsupported(teammate.agent, limit, hook.event, &hook.entry) {
        Some(reason) if !switch.turns_off(&hook.entry.id, None) => {
            format!("not supported: {reason}")
        }
        _ => switched(switch, &hook.entry.id),
    }
}

fn switched(switch: &Switch, id: &str) -> String {
    let tasks = switch.tasks_without(id);
    if switch.turns_off(id, None) {
        "off".to_string()
    } else if tasks.is_empty() {
        "on".to_string()
    } else {
        format!("off for {}", tasks.join(", "))
    }
}

fn switch_or_warn(ctx: &RuntimeContext) -> Switch {
    Switch::read(&ctx.paths.config_root).unwrap_or_else(|e| {
        eprintln!("warning: no hook is off, because {e:#}");
        Switch::default()
    })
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
    refuse_a_worker(ctx, &taskledger::open(ctx)?, "horch hook off")?;
    let mut switch = Switch::read(&ctx.paths.config_root)?;
    switch.turn_off(&args.id, args.task.as_deref());
    switch.write(&ctx.paths.config_root)?;
    output::println(&format!("{} is off{}", args.id, scope(args)));
    if !is_known(ctx, &args.id) {
        eprintln!(
            "warning: no built-in hook and no teammate has the id '{}'",
            args.id
        );
    }
    Ok(())
}

fn turn_on(ctx: &RuntimeContext, args: &SwitchArgs) -> Result<()> {
    refuse_a_worker(ctx, &taskledger::open(ctx)?, "horch hook on")?;
    let mut switch = Switch::read(&ctx.paths.config_root)?;
    let task = args.task.as_deref();
    switch.turn_on(&args.id, task);
    switch.write(&ctx.paths.config_root)?;
    let still = if switch.turns_off(&args.id, task) {
        "still off"
    } else {
        "on"
    };
    output::println(&format!("{} is {still}{}", args.id, scope(args)));
    if still != "on" {
        output::println(&format!(
            "another line of {} turns it off",
            ctx.paths.config_root.join("hooks.yaml").display()
        ));
    }
    Ok(())
}

fn scope(args: &SwitchArgs) -> String {
    args.task
        .as_deref()
        .map_or_else(String::new, |task| format!(" for {task}"))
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
