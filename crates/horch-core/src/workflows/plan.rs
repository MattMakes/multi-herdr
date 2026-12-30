use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;

use super::answers::{resolve, AnswerError, Answers, Resolved};
use super::checks::{self, CheckError, VERDICT};
use super::flow::{holds, Cycle, Flow};
use super::schema::{
    Edits, FanOut, FinalStep, FinalSteps, Gate, Phase, Review, ReviewLoop, Workflow, REPO_CHECK,
};
use super::shell::{self, ShellError};
use super::slug as folder_name;
use super::text::{dedup, named_phases, names_path, normalize, slug};
use super::toolchain;
use super::when::WhenError;
use super::work::Work;
use crate::taskledger::map::runs_on::RunsOn;

mod earlier_reports;
mod progress;
mod render;
#[cfg(test)]
mod tests;

pub use earlier_reports::{earlier_reports, EarlierReports};
pub use progress::{progress, MemberProgress, PhaseKind, PhaseProgress, RunGraph, RunPhase};
pub use render::{
    is_of_a_plan, is_unchanged_since_the_plan, recorded_choice, render_map, render_ticket,
};

#[derive(Debug, Clone, Default)]
pub struct PlanOptions {
    pub include: Vec<String>,
    pub skip: Vec<String>,
    pub scope: Vec<String>,
    pub keep_reports: Vec<String>,
    pub repo_check: Option<String>,
    pub answers: Answers,
    pub allow_missing_answers: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    UnknownPhase { flag: &'static str, id: String },
    UnknownStep { step: String },
    NoRepoCheck { phase: String },
    RepoCheck { command: String, source: ShellError },
    Scope { path: String },
    Cycle(Cycle),
    When { source: WhenError },
    Answer(AnswerError),
    Check { phase: String, source: CheckError },
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::UnknownPhase { flag, id } => {
                write!(f, "{flag} names '{id}', which is not a phase id of the workflow")
            }
            PlanError::UnknownStep { step } => {
                write!(f, "final names '{step}', which is not a step of _final.yaml")
            }
            PlanError::NoRepoCheck { phase } => write!(
                f,
                "phase {phase} uses {REPO_CHECK}, and this repository has no stack check: pass --check <cmd>"
            ),
            PlanError::RepoCheck { command, source } => write!(
                f,
                "the repository check '{command}' cannot go into a ticket: {source}; pass --check <cmd> with another command"
            ),
            PlanError::Scope { path } => write!(
                f,
                "--scope '{path}' is not a path inside the project: write it from the root of the project, with no '..', no backtick and no line break"
            ),
            PlanError::Cycle(cycle) => cycle.fmt(f),
            PlanError::When { source } => source.fmt(f),
            PlanError::Answer(error) => error.fmt(f),
            PlanError::Check { phase, source } => write!(f, "phase {phase}: {source}"),
        }
    }
}

impl std::error::Error for PlanError {}

impl From<Cycle> for PlanError {
    fn from(cycle: Cycle) -> Self {
        PlanError::Cycle(cycle)
    }
}

impl From<WhenError> for PlanError {
    fn from(source: WhenError) -> Self {
        PlanError::When { source }
    }
}

impl From<AnswerError> for PlanError {
    fn from(error: AnswerError) -> Self {
        PlanError::Answer(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    pub id: String,
    pub answers: Answers,
    pub defaulted: Vec<String>,
    #[serde(rename = "phases")]
    pub tickets: Vec<PlannedPhase>,
    pub closing: Vec<ClosingStep>,
    pub dropped_gates: Vec<DroppedGate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub closing_gates: Vec<String>,
    #[serde(flatten)]
    pub choice: PhaseChoice,
    pub toolchain: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PhaseChoice {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClosingStep {
    pub step: String,
    pub title: String,
    pub goal: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DroppedGate {
    pub phase: String,
    pub step: Option<String>,
    pub ask: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedPhase {
    pub id: String,
    pub step: Option<String>,
    pub title: String,
    pub category: String,
    pub primary: String,
    pub fallback: String,
    pub skills: Vec<String>,
    pub inputs: Vec<String>,
    pub artifacts: Vec<String>,
    pub edits: Edits,
    pub fan_out: Option<FanOut>,
    pub check: Option<String>,
    pub review: Review,
    pub reviewers: Vec<String>,
    #[serde(rename = "loop")]
    pub review_loop: Option<ReviewLoop>,
    pub blocked_by: Vec<String>,
    pub gate: Option<Gate>,
    pub goal: String,
    pub rule: String,
    pub done_when: String,
    pub answers: Answers,
    pub parallel: bool,
    pub own: Vec<String>,
    pub wave: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(skip)]
    pub runs_on: RunsOn,
    #[serde(skip)]
    pub work: Work,
}

impl PlannedPhase {
    pub(super) fn written_paths(&self) -> Vec<String> {
        self.work
            .written_paths(&self.artifacts, self.fan_out.as_ref())
    }

    pub fn ticket_name(&self) -> String {
        format!("{}-{}.md", self.id, slug(&self.title))
    }
}

impl Plan {
    pub fn gates(&self) -> usize {
        self.tickets.iter().filter(|t| t.gate.is_some()).count()
    }
}

pub fn plan(
    workflow: &Workflow,
    steps: &FinalSteps,
    options: &PlanOptions,
) -> Result<Plan, PlanError> {
    known_ids(workflow, "--include", &options.include)?;
    known_ids(workflow, "--skip", &options.skip)?;
    let Resolved {
        answers,
        defaulted,
        missing,
    } = resolve(&workflow.questions, &options.answers)?;
    if !missing.is_empty() && !options.allow_missing_answers {
        return Err(AnswerError::Missing { questions: missing }.into());
    }
    let workflow = &folder_name::in_workflow(workflow, &answers);
    let tail = Tail::of(workflow, steps, &answers)?;
    let mut phases = workflow.phases.clone();
    phases.extend(tail.tickets.iter().map(|t| t.phase.clone()));
    let flow = Flow::of(&phases)?;
    let states = states(&flow, options, &answers)?;
    let planner = Planner {
        workflow,
        options,
        answers: &answers,
        tail: &tail,
        active: states
            .iter()
            .filter(|(_, state)| **state == State::Active)
            .map(|(id, _)| *id)
            .collect(),
        flow: &flow,
        scope: Scope::of(&options.scope)?,
    };
    let Questioned {
        tickets,
        dropped_gates,
        closing_gates,
    } = planner.tickets(&states)?;
    Ok(Plan {
        id: workflow.id.clone(),
        toolchain: needed_tools(workflow, &tail, &planner.active),
        answers,
        defaulted,
        tickets,
        closing: tail.closing,
        dropped_gates,
        closing_gates,
        choice: PhaseChoice {
            include: options.include.clone(),
            skip: options.skip.clone(),
        },
    })
}

fn known_ids(workflow: &Workflow, flag: &'static str, ids: &[String]) -> Result<(), PlanError> {
    let is_known = |id: &&String| workflow.phases.iter().any(|p| p.id == **id);
    match ids.iter().find(|id| !is_known(id)) {
        Some(id) => Err(PlanError::UnknownPhase {
            flag,
            id: id.clone(),
        }),
        None => Ok(()),
    }
}

struct TailTicket {
    step: String,
    toolchain: Vec<String>,
    reads_reviews: bool,
    phase: Phase,
}

struct Tail {
    tickets: Vec<TailTicket>,
    closing: Vec<ClosingStep>,
}

impl Tail {
    fn of(workflow: &Workflow, steps: &FinalSteps, answers: &Answers) -> Result<Tail, PlanError> {
        let mut after = ends(&workflow.phases);
        let mut next_id = 1 + highest_id(&workflow.phases);
        let mut tail = Tail {
            tickets: Vec::new(),
            closing: Vec::new(),
        };
        for step in &workflow.final_steps {
            let found = steps.get(&step.step);
            match found.ok_or_else(|| PlanError::UnknownStep {
                step: step.step.clone(),
            })? {
                FinalStep::Ticket(ticket) => {
                    let mut phase = ticket.phase.clone();
                    phase.id = format!("{next_id:02}");
                    phase.category = workflow.category.clone();
                    phase.when = step.when.clone();
                    phase.after = after.clone();
                    next_id += 1;
                    after.push(phase.id.clone());
                    tail.tickets.push(TailTicket {
                        step: step.step.clone(),
                        toolchain: ticket.toolchain.clone(),
                        reads_reviews: ticket.reads_reviews,
                        phase,
                    });
                }
                FinalStep::Orchestrator { title, goal } => {
                    if holds(step.when.as_deref(), answers)? {
                        tail.closing.push(ClosingStep {
                            step: step.step.clone(),
                            title: title.clone(),
                            goal: goal.clone(),
                        });
                    }
                }
            }
        }
        Ok(tail)
    }

    fn ticket(&self, id: &str) -> Option<&TailTicket> {
        self.tickets.iter().find(|t| t.phase.id == id)
    }

    fn step_of(&self, id: &str) -> Option<String> {
        self.ticket(id).map(|t| t.step.clone())
    }
}

fn ends(phases: &[Phase]) -> Vec<String> {
    phases
        .iter()
        .filter(|end| !phases.iter().any(|p| p.after.contains(&end.id)))
        .map(|end| end.id.clone())
        .collect()
}

pub(super) fn highest_id(phases: &[Phase]) -> u32 {
    phases
        .iter()
        .filter_map(|p| p.id.parse().ok())
        .max()
        .unwrap_or(0)
}

fn needed_tools(workflow: &Workflow, tail: &Tail, active: &BTreeSet<&str>) -> Vec<String> {
    let of_phases = workflow
        .phases
        .iter()
        .filter(|p| active.contains(p.id.as_str()))
        .filter_map(toolchain::of_phase);
    let of_steps = tail
        .tickets
        .iter()
        .filter(|t| active.contains(t.phase.id.as_str()))
        .flat_map(|t| &t.toolchain);
    let mut tools = workflow.toolchain.clone();
    tools.extend(of_phases);
    tools.extend(of_steps.cloned());
    dedup(tools)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Active,
    Skipped,
    Off,
}

fn states<'a>(
    flow: &Flow<'a>,
    options: &PlanOptions,
    answers: &Answers,
) -> Result<BTreeMap<&'a str, State>, PlanError> {
    let state = |phase: &Phase| -> Result<State, PlanError> {
        Ok(if options.skip.contains(&phase.id) {
            State::Skipped
        } else if options.include.contains(&phase.id) || holds(phase.when.as_deref(), answers)? {
            State::Active
        } else {
            State::Off
        })
    };
    flow.order
        .iter()
        .map(|phase| Ok((phase.id.as_str(), state(phase)?)))
        .collect()
}

enum Scope {
    Whole,
    Paths(Vec<String>),
}

impl Scope {
    fn of(paths: &[String]) -> Result<Scope, PlanError> {
        if let Some(path) = paths.iter().find(|p| !is_inside_the_project(p)) {
            return Err(PlanError::Scope { path: path.clone() });
        }
        let norm: Vec<String> = paths.iter().map(|p| normalize(p)).collect();
        if norm.is_empty() || norm.iter().any(|p| p.is_empty() || p == ".") {
            return Ok(Scope::Whole);
        }
        Ok(Scope::Paths(dedup(norm)))
    }

    fn ownership(&self, phase: &Phase) -> (bool, Vec<String>) {
        match (phase.edits, self) {
            (Edits::Artifact, _) => (true, phase.artifact.clone()),
            (Edits::Map, _) => {
                let map = phase.fan_out.iter().map(|f| f.map.clone());
                (true, map.collect())
            }
            (Edits::Scope, Scope::Whole) => (false, phase.artifact.clone()),
            (Edits::Scope, Scope::Paths(paths)) => (
                true,
                dedup(phase.artifact.iter().chain(paths).cloned().collect()),
            ),
        }
    }
}

fn is_inside_the_project(path: &str) -> bool {
    let path = normalize(path);
    !path.starts_with('/')
        && !path.split('/').any(|part| part == "..")
        && !path.contains(|c: char| c == '`' || c.is_control())
}

struct Questioned {
    tickets: Vec<PlannedPhase>,
    dropped_gates: Vec<DroppedGate>,
    closing_gates: Vec<String>,
}

struct Planner<'a> {
    workflow: &'a Workflow,
    options: &'a PlanOptions,
    answers: &'a Answers,
    tail: &'a Tail,
    active: BTreeSet<&'a str>,
    flow: &'a Flow<'a>,
    scope: Scope,
}

impl Planner<'_> {
    fn tickets(&self, states: &BTreeMap<&str, State>) -> Result<Questioned, PlanError> {
        let mut walk = Walk::default();
        let mut tickets: Vec<PlannedPhase> = Vec::new();
        let mut dropped_gates = Vec::new();
        for phase in &self.flow.order {
            let step = self.tail.step_of(&phase.id);
            let mut blockers = walk.blockers(phase);
            if step.is_some() {
                blockers.retain(|id| !tickets.iter().any(|t| t.blocked_by.contains(id)));
            }
            match states.get(phase.id.as_str()) {
                Some(State::Active) => {
                    let (wave, gate) = walk.enter(phase, &blockers);
                    let ticket = self.ticket(phase, blockers, step)?;
                    if phase.review_loop.is_some() && ticket.review_loop.is_none() {
                        walk.ask_after(phase, verdict_question(phase));
                    }
                    tickets.push(PlannedPhase {
                        wave,
                        gate,
                        ..ticket
                    });
                }
                Some(State::Skipped) => walk.pass(phase, blockers, phase.gate.as_ref()),
                Some(State::Off) | None => {
                    walk.pass(phase, blockers, None);
                    dropped_gates.extend(phase.gate.iter().map(|gate| DroppedGate {
                        phase: phase.id.clone(),
                        step: step.clone(),
                        ask: gate.ask.clone(),
                    }));
                }
            }
        }
        Ok(Questioned {
            tickets,
            dropped_gates,
            closing_gates: walk.never_asked(&self.flow.order),
        })
    }

    fn ticket(
        &self,
        phase: &Phase,
        blocked_by: Vec<String>,
        step: Option<String>,
    ) -> Result<PlannedPhase, PlanError> {
        let (parallel, own) = self.scope.ownership(phase);
        Ok(PlannedPhase {
            id: phase.id.clone(),
            step,
            title: phase.title.clone(),
            category: phase.category.clone(),
            primary: phase.teammate.primary.clone(),
            fallback: phase.teammate.fallback.clone(),
            skills: phase.skills.clone(),
            inputs: self.inputs(phase),
            artifacts: phase.artifact.clone(),
            edits: phase.edits,
            fan_out: phase.fan_out.clone(),
            check: self.check(phase)?,
            review: phase.review.unwrap_or(Review::None),
            reviewers: phase.reviewers.clone(),
            review_loop: self.review_loop(phase),
            blocked_by,
            gate: None,
            goal: phase.goal.clone(),
            rule: phase.rule.clone(),
            done_when: self.with_repo_check(&phase.done_when, phase)?,
            answers: self.informed_by(phase),
            parallel,
            own,
            wave: 0,
            node: phase.node.clone(),
            runs_on: phase.runs_on.clone(),
            work: phase.work.clone(),
        })
    }

    fn inputs(&self, phase: &Phase) -> Vec<String> {
        let mut inputs = self.flow.inputs(phase, &self.active);
        if self.tail.ticket(&phase.id).is_some_and(|t| t.reads_reviews) {
            inputs.extend(self.review_reports());
        }
        inputs
    }

    fn review_reports(&self) -> impl Iterator<Item = String> + '_ {
        self.workflow
            .phases
            .iter()
            .filter(|p| self.active.contains(p.id.as_str()))
            .filter(|p| p.checks.iter().any(|check| check == VERDICT))
            .flat_map(|p| p.artifact.iter().cloned())
    }

    fn check(&self, phase: &Phase) -> Result<Option<String>, PlanError> {
        let commands = checks::commands(phase, &self.workflow.checks)
            .into_iter()
            .map(|command| {
                let command = command.map_err(|source| PlanError::Check {
                    phase: phase.id.clone(),
                    source,
                })?;
                self.with_repo_check(&command, phase)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(checks::join(&commands))
    }

    fn with_repo_check(&self, text: &str, phase: &Phase) -> Result<String, PlanError> {
        if !text.contains(REPO_CHECK) {
            return Ok(text.to_string());
        }
        let Some(check) = &self.options.repo_check else {
            return Err(PlanError::NoRepoCheck {
                phase: phase.id.clone(),
            });
        };
        shell::read(check).map_err(|source| PlanError::RepoCheck {
            command: check.clone(),
            source,
        })?;
        Ok(text.replace(REPO_CHECK, check))
    }

    fn review_loop(&self, phase: &Phase) -> Option<ReviewLoop> {
        let mut review_loop = phase.review_loop.clone()?;
        review_loop
            .fix
            .retain(|id| self.active.contains(id.as_str()));
        (!review_loop.fix.is_empty()).then_some(review_loop)
    }

    fn informed_by(&self, phase: &Phase) -> Answers {
        self.workflow
            .questions
            .iter()
            .filter(|q| q.informs.contains(&phase.id))
            .filter_map(|q| self.answers.get_key_value(&q.id))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

#[derive(Default)]
struct Walk<'a> {
    through: BTreeMap<&'a str, Vec<String>>,
    waves: BTreeMap<&'a str, usize>,
    carried: BTreeMap<&'a str, Vec<String>>,
    held: BTreeMap<&'a str, BTreeSet<String>>,
}

impl<'a> Walk<'a> {
    fn blockers(&self, phase: &Phase) -> Vec<String> {
        let through = phase
            .after
            .iter()
            .filter_map(|id| self.through.get(id.as_str()));
        dedup(through.flatten().cloned().collect())
    }

    fn incoming(&self, phase: &Phase) -> Vec<String> {
        let carried = phase
            .after
            .iter()
            .filter_map(|id| self.carried.get(id.as_str()));
        dedup(carried.flatten().cloned().collect())
    }

    fn pass(&mut self, phase: &'a Phase, blockers: Vec<String>, gate: Option<&Gate>) {
        let mut carried = self.incoming(phase);
        carried.extend(gate.map(|g| g.ask.clone()));
        self.carried.insert(&phase.id, dedup(carried));
        self.through.insert(&phase.id, blockers);
    }

    fn enter(&mut self, phase: &'a Phase, blockers: &[String]) -> (usize, Option<Gate>) {
        let waves = blockers.iter().filter_map(|b| self.waves.get(b.as_str()));
        let wave = 1 + waves.max().unwrap_or(&0);
        let mut held: BTreeSet<String> = blockers
            .iter()
            .filter_map(|b| self.held.get(b.as_str()))
            .flatten()
            .cloned()
            .collect();
        let mut moved = self.incoming(phase);
        moved.retain(|ask| !held.contains(ask));
        let gate = joined(moved, phase.gate.as_ref());
        held.extend(self.incoming(phase));
        held.extend(phase.gate.iter().map(|g| g.ask.clone()));
        self.held.insert(&phase.id, held);
        self.through.insert(&phase.id, vec![phase.id.clone()]);
        self.waves.insert(&phase.id, wave);
        (wave, gate)
    }

    fn ask_after(&mut self, phase: &'a Phase, question: String) {
        self.carried.insert(&phase.id, vec![question]);
    }

    fn never_asked(&self, order: &[&Phase]) -> Vec<String> {
        let carried = order.iter().filter_map(|p| self.carried.get(p.id.as_str()));
        let mut questions = dedup(carried.flatten().cloned().collect());
        questions.retain(|ask| !self.held.values().any(|held| held.contains(ask)));
        questions
    }
}

fn verdict_question(review: &Phase) -> String {
    format!(
        "Phase {} has no fix phase in this plan, so horch queues no fix. Does {} accept the work?",
        review.id,
        review.artifact.join(", ")
    )
}

fn joined(moved: Vec<String>, own: Option<&Gate>) -> Option<Gate> {
    if moved.is_empty() {
        return own.cloned();
    }
    let asks = moved.into_iter().chain(own.map(|g| g.ask.clone()));
    Some(Gate {
        ask: dedup(asks.collect()).join(" "),
        default: None,
        timeout_s: None,
    })
}

pub fn gate_warnings(workflow: &Workflow, plan: &Plan) -> Vec<String> {
    let workflow = folder_name::in_workflow(workflow, &plan.answers);
    let absent: Vec<&Phase> = workflow
        .phases
        .iter()
        .filter(|p| !plan.tickets.iter().any(|t| t.id == p.id))
        .collect();
    let is_written = |path: &String| plan.tickets.iter().any(|t| t.artifacts.contains(path));
    let mut warnings = Vec::new();
    for gate in workflow.phases.iter().filter_map(|p| p.gate.as_ref()) {
        let ask = &gate.ask;
        let is_held = plan
            .tickets
            .iter()
            .any(|t| t.gate.as_ref().is_some_and(|g| g.ask.contains(ask)));
        if !is_held && !plan.closing_gates.contains(ask) {
            continue;
        }
        for phase in &absent {
            let id = &phase.id;
            let lost = phase
                .artifact
                .iter()
                .filter(|a| !is_written(a) && names_path(ask, a));
            warnings.extend(lost.map(|path| {
                format!("the gate '{ask}' names {path}, which phase {id} writes, and phase {id} is not in the plan")
            }));
            if named_phases(ask).contains(id) {
                warnings.push(format!(
                    "the gate '{ask}' names phase {id}, and phase {id} is not in the plan"
                ));
            }
        }
    }
    dedup(warnings)
}
