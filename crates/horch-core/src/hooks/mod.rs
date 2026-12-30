pub mod adapter;
mod branch;
pub mod builtin;
mod check_ran_tests;
mod command;
mod keep_landed_work;
mod landed_lines;
mod levels;
mod matching;
mod rust_format;
pub mod spec;
pub mod switch;
pub(crate) mod task_levels;
mod text;
mod turn_gate;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{ensure, Context, Result};

use crate::harness::pane_check::PaneCheck;
use crate::roster::hooks::{BuiltinHook, HookAction, HookEntry, HookEvent, HookTool, OnFail};
use crate::roster::Roster;
use crate::runtime::RuntimeContext;
use crate::taskledger::workers::Worker;
use crate::telemetry::hook_runs::{self, HookOutcome, HookRun};

pub use levels::{of_teammate, unsupported, Level, LeveledHook};
use spec::{Session, TaskFile};
use switch::Switch;

const NATIVE_EVENT_LIMIT: Duration = Duration::from_secs(10);
const INPUT_LIMIT: u64 = 1024 * 1024;

pub fn answer_native(
    host: &Host,
    spec_path: &Path,
    event: HookEvent,
    stdin: impl Read,
) -> Option<String> {
    let session = match Session::read(spec_path) {
        Ok(session) => session,
        Err(e) => {
            report_fault(host, event, None, "spec", &e);
            return None;
        }
    };
    let harness = session.spec.harness;
    let read = read_bounded(stdin).and_then(|bytes| adapter::read_input(harness, event, &bytes));
    let input = match read {
        Ok(input) => input,
        Err(e) => {
            report_fault(host, event, Some(&session), "input", &e);
            return None;
        }
    };
    if let Some(name) = &input.unknown_tool {
        let run = HookRun::new(
            event,
            &format!("unknown-tool:{name}"),
            Some(&session),
            HookOutcome::Error,
        );
        record(host, &run);
    }
    adapter::answer(harness, event, &run_event(host, event, &session, &input))
}

pub fn run_ledger_event(
    host: &Host,
    roster: &Roster,
    event: HookEvent,
    worker: &Worker,
    task: TaskFile,
    input: &HookInput,
) -> Verdict {
    match Session::of_worker(host, roster, worker) {
        Ok(Some(session)) => run_event(host, event, &session.on_task(task), input),
        Ok(None) => Verdict::default(),
        Err(e) => Verdict {
            messages: vec![fault(host, event, None, "spec", &e)],
            block: None,
        },
    }
}

pub fn run_event(host: &Host, event: HookEvent, session: &Session, input: &HookInput) -> Verdict {
    let mut verdict = Verdict::default();
    let call = Call {
        host,
        event,
        session,
        input,
        ends_at: event
            .is_native()
            .then(|| Instant::now() + NATIVE_EVENT_LIMIT),
    };
    let hooks: Vec<LeveledHook> = levels::merged(&session.levels())
        .into_iter()
        .filter(|hook| hook.event == event && call.starts(&hook.entry))
        .collect();
    if hooks.is_empty() {
        return verdict;
    }
    let switch = Switch::read(&host.config_root).unwrap_or_else(|e| {
        let line = format!("no hook is off, because {e:#}");
        verdict.messages.push(text::line("switch", &line));
        Switch::default()
    });
    for hook in &hooks {
        let started = Instant::now();
        let (outcome, said) = call.judge(&hook.entry, &switch);
        let said = said.map(|said| text::line(&hook.entry.id, &said));
        record(
            host,
            &HookRun {
                level: Some(hook.level),
                ms: started.elapsed().as_millis() as u64,
                ..HookRun::new(event, &hook.entry.id, Some(session), outcome)
            },
        );
        if outcome == HookOutcome::Block {
            verdict.block = Some(Block {
                hook: hook.entry.id.clone(),
                reason: said.unwrap_or_default(),
            });
            break;
        }
        verdict.messages.extend(said);
    }
    verdict
}

#[derive(Debug, Clone)]
pub struct Host {
    pub data_root: PathBuf,
    pub state_root: PathBuf,
    pub config_root: PathBuf,
    pub ledger: PathBuf,
    pub workdir: PathBuf,
    pub codex: PathBuf,
    pub git: PathBuf,
    pub rustfmt: PathBuf,
    pub pane_check: Option<PaneCheck>,
}

impl Host {
    pub fn from_context(ctx: &RuntimeContext) -> Host {
        Host {
            data_root: ctx.paths.data_root.clone(),
            state_root: ctx.paths.state_root.clone(),
            config_root: ctx.paths.config_root.clone(),
            ledger: ctx.paths.ledger_db.clone(),
            workdir: ctx.paths.cwd.clone().unwrap_or_default(),
            codex: ctx.bins.harness.codex.clone(),
            git: ctx.bins.harness.git.clone(),
            rustfmt: "rustfmt".into(),
            pane_check: None,
        }
    }

    fn sandboxed(&self, dir: &Path, command: Command) -> Result<Command> {
        match &self.pane_check {
            Some(check) => check.sandboxed(dir, &command),
            None => Ok(command),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookInput {
    pub tool: Option<HookTool>,
    pub unknown_tool: Option<String>,
    pub command: Option<String>,
    pub paths: Vec<String>,
    pub already_refused_stop: bool,
    pub check_log: Option<PathBuf>,
    pub member_files: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    pub block: Option<Block>,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub hook: String,
    pub reason: String,
}

enum Ended {
    Passed(Option<String>),
    Found(String),
    Broken(String),
}

struct Call<'a> {
    host: &'a Host,
    event: HookEvent,
    session: &'a Session,
    input: &'a HookInput,
    ends_at: Option<Instant>,
}

impl Call<'_> {
    fn starts(&self, entry: &HookEntry) -> bool {
        let is_turn_gate = matches!(entry.action, HookAction::Builtin(BuiltinHook::TurnGate));
        matching::applies(entry.matcher.as_ref(), self.input)
            && (is_turn_gate || !self.must_let_the_turn_end())
    }

    fn must_let_the_turn_end(&self) -> bool {
        self.event == HookEvent::TurnEnd && self.input.already_refused_stop
    }

    fn judge(&self, entry: &HookEntry, switch: &Switch) -> (HookOutcome, Option<String>) {
        if switch.turns_off(&entry.id, self.session.task_id()) {
            return (HookOutcome::Off, None);
        }
        let spec = &self.session.spec;
        if let Some(reason) = unsupported(spec.harness, spec.run_limit, self.event, entry) {
            return (
                HookOutcome::Unsupported,
                Some(format!("did not run: {reason}")),
            );
        }
        let (outcome, said) = self.judge_supported(entry);
        let old_entry = switch.old_entry_for(&entry.id, self.session.task_name());
        match old_entry {
            Some(note) if outcome != HookOutcome::Pass => {
                let said = said.map_or(note.clone(), |said| format!("{note}\n{said}"));
                (outcome, Some(said))
            }
            _ => (outcome, said),
        }
    }

    fn judge_supported(&self, entry: &HookEntry) -> (HookOutcome, Option<String>) {
        let blocks = entry.on_fail == OnFail::Block && !self.must_let_the_turn_end();
        match self.run(entry) {
            Ended::Passed(said) => (HookOutcome::Pass, said),
            Ended::Found(reason) if blocks => (HookOutcome::Block, Some(reason)),
            Ended::Found(reason) => (HookOutcome::Warn, Some(reason)),
            Ended::Broken(cause) => (HookOutcome::Error, Some(format!("did not run: {cause}"))),
        }
    }

    fn run(&self, entry: &HookEntry) -> Ended {
        match &entry.action {
            HookAction::Builtin(hook) => builtin::run(*hook, self, entry),
            HookAction::Run(words) => command::run(self, entry, words),
            HookAction::Skip(_) => Ended::Passed(None),
        }
    }
}

fn read_bounded(stdin: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    stdin
        .take(INPUT_LIMIT + 1)
        .read_to_end(&mut bytes)
        .context("reading the input of the harness")?;
    ensure!(
        bytes.len() as u64 <= INPUT_LIMIT,
        "the input of the harness is over {INPUT_LIMIT} bytes"
    );
    Ok(bytes)
}

fn report_fault(
    host: &Host,
    event: HookEvent,
    session: Option<&Session>,
    id: &str,
    e: &anyhow::Error,
) {
    eprintln!("{}", fault(host, event, session, id, e));
}

pub(crate) fn fault(
    host: &Host,
    event: HookEvent,
    session: Option<&Session>,
    id: &str,
    e: &anyhow::Error,
) -> String {
    record(host, &HookRun::new(event, id, session, HookOutcome::Error));
    text::line(id, &format!("no hook ran: {e:#}"))
}

fn record(host: &Host, run: &HookRun) {
    if let Err(e) = hook_runs::append(&host.state_root, run) {
        eprintln!("horch: the hook run was not recorded: {e:#}");
    }
}
