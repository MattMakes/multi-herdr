use std::process::ExitCode;

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::gates::{
    self, Answered, AnsweredBy, Asked, Gate, GivenAnswer, Outcome,
};
use horch_core::taskledger::tasks::{self, GateAnswer};
use horch_core::taskledger::{util, Store};

use super::finish_cmd::{stop_holders, Stopper};
use super::{orchestrator_only, HerdrPanes, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::taskledger_wake;
use crate::output;

const EXIT_NOT_CHANGED: u8 = 1;

#[derive(Clone, Copy, ValueEnum)]
pub enum Word {
    Yes,
    No,
}

impl From<Word> for GateAnswer {
    fn from(word: Word) -> GateAnswer {
        match word {
            Word::Yes => GateAnswer::Yes,
            Word::No => GateAnswer::No,
        }
    }
}

#[derive(Subcommand)]
pub enum GateCommand {
    /// (orchestrator) Print the question of a gate and restart its time. The
    /// time restarts 1 time only.
    Ask {
        task: String,
        #[command(flatten)]
        run: RunArg,
    },
    /// (orchestrator) Record the operator's answer. It also replaces a
    /// default that was applied.
    Answer {
        task: String,
        answer: Word,
        #[command(flatten)]
        run: RunArg,
    },
}

pub(super) fn run_gate(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: GateCommand,
) -> Result<ExitCode> {
    match command {
        GateCommand::Ask { task, run } => ask(ctx, store, &task, &run),
        GateCommand::Answer { task, answer, run } => {
            record_answer(ctx, store, &task, answer.into(), &run)
        }
    }
}

fn ask(ctx: &RuntimeContext, store: &mut Store, task: &str, run: &RunArg) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "gate ask")?;
    let run = run_to_change(ctx, store, run)?;
    let task = tasks::resolve(store.conn(), &run.run_id, task)?;
    let (gate, asked) = gates::ask(store, &run, &task.task_id, &util::now())?;
    output::println(&asked_text(&gate, asked));
    taskledger_wake::after_done(ctx, store, &run);
    Ok(ExitCode::SUCCESS)
}

fn asked_text(gate: &Gate, asked: Asked) -> String {
    let t = gate.task.short();
    let default = gate.default.as_str();
    let deadline = gate.deadline_at.as_deref().unwrap_or("-");
    let time = match asked {
        Asked::TimeRestarted => format!(
            "With no answer in {} s, the default applies at {deadline}.",
            gate.timeout_s
        ),
        Asked::AlreadyAsked => {
            format!("The question was asked before. The default applies at {deadline}.")
        }
        Asked::DefaultStartsNow => {
            format!("The time ended at {deadline}. The default starts now.")
        }
    };
    format!(
        "{t} asks: {}\nDefault: {default}. {time}\nAnswer: horch ledger gate answer {t} yes|no",
        gate.task.gate_question().unwrap_or_default()
    )
}

fn record_answer(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    answer: GateAnswer,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "gate answer")?;
    let run = run_to_change(ctx, store, run)?;
    let task = tasks::resolve(store.conn(), &run.run_id, task)?;
    let answered = gates::answer(store, &run, &task.task_id, answer, &util::now())?;
    output::println(&answered_text(&answered));
    if let Outcome::Skipped {
        holder: Some(holder),
    } = &answered.outcome
    {
        let herdr = HerdrPanes::new(ctx);
        let holders = std::slice::from_ref(holder);
        stop_holders(store, holders, "operator: no", &Stopper::real(&herdr))?;
    }
    taskledger_wake::after_done(ctx, store, &run);
    Ok(match answered.outcome {
        Outcome::Released | Outcome::Skipped { .. } | Outcome::Repeated => ExitCode::SUCCESS,
        Outcome::WorkExists { .. } | Outcome::RunClosed | Outcome::WaitsFor { .. } => {
            ExitCode::from(EXIT_NOT_CHANGED)
        }
    })
}

fn answered_text(answered: &Answered) -> String {
    let t = answered.task.short();
    let result = match &answered.outcome {
        Outcome::Released => format!("{t} is queued: the operator said yes."),
        Outcome::Skipped { .. } => format!("{t} is cancelled: the operator said no."),
        Outcome::Repeated => format!("{t} already has this answer. Nothing changed."),
        Outcome::WorkExists { files } => format!(
            "Nothing changed: the work of {t} is {}. Its files: {}.",
            answered.task.status,
            files.join(", ")
        ),
        Outcome::RunClosed => format!("Nothing changed: the run of {t} is closed."),
        Outcome::WaitsFor { blocker } => {
            format!("Nothing changed: the gate of {t} is not open. It waits for {blocker}.")
        }
    };
    match answered.earlier {
        Some(earlier) => format!("{result}\n{}", earlier_text(earlier)),
        None => result,
    }
}

fn earlier_text(earlier: GivenAnswer) -> String {
    let by = match earlier.by {
        AnsweredBy::Operator => "the operator",
        AnsweredBy::Default => "the default, after no answer",
    };
    format!(
        "The earlier answer was {}, from {by}.",
        earlier.answer.as_str()
    )
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["gate answer", "gate ask"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];
