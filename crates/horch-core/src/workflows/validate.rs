use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use super::catalog::{final_path, guide_path, spec_path, LoadError, WorkflowCatalog};
use super::flow::writes;
use super::schema::{FinalStep, FinalSteps, FinalTicket, Phase, Workflow, DEMO_STEP};
use crate::roster::Roster;
use crate::routing::runs_on::ThisComputer;
use crate::skills::SkillCatalog;

mod document;
mod every_answer;
mod hooks;
mod links;
pub mod task;
#[cfg(test)]
mod tests;

pub(super) use links::used_questions;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Problem {
    pub rule: String,
    pub file: String,
    pub at: String,
    pub key: String,
    pub text: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file, self.rule)?;
        for part in [&self.at, &self.key] {
            if !part.is_empty() {
                write!(f, " {part}")?;
            }
        }
        write!(f, ": {}", self.text)
    }
}

pub struct Surroundings<'a> {
    pub roster: &'a Roster,
    pub skills: &'a SkillCatalog,
    pub computer: &'a ThisComputer,
}

struct Subject<'a> {
    workflow: &'a Workflow,
    guide: Option<&'a str>,
    steps: &'a FinalSteps,
    around: &'a Surroundings<'a>,
    left_out: &'a [Phase],
}

impl<'a> Subject<'a> {
    fn is_left_out(&self, phase: &str) -> bool {
        self.left_out.iter().any(|p| p.id == phase)
    }

    fn writer_left_out(&self, path: &str) -> Option<&'a Phase> {
        self.left_out.iter().find(|p| writes(p, path))
    }

    fn tickets(&self) -> impl Iterator<Item = (&'a str, &'a FinalTicket)> + '_ {
        self.workflow.final_steps.iter().filter_map(|step| {
            match self.steps.get_key_value(&step.step)? {
                (name, FinalStep::Ticket(ticket)) => Some((name.as_str(), ticket.as_ref())),
                (_, FinalStep::Orchestrator { .. }) => None,
            }
        })
    }

    fn spot(&self) -> Spot {
        Spot {
            file: spec_path(&self.workflow.id),
            at: String::new(),
        }
    }

    fn phase_spot(&self, id: &str) -> Spot {
        Spot {
            at: format!("phase {id}"),
            ..self.spot()
        }
    }
}

struct Spot {
    file: String,
    at: String,
}

impl Spot {
    fn problem(&self, rule: &str, key: impl Into<String>, text: impl Into<String>) -> Problem {
        Problem {
            rule: rule.to_string(),
            file: self.file.clone(),
            at: self.at.clone(),
            key: key.into(),
            text: text.into(),
        }
    }
}

pub fn check(catalog: &WorkflowCatalog, id: &str, around: &Surroundings) -> Vec<Problem> {
    let workflow = match catalog.load(id) {
        Ok(workflow) => workflow,
        Err(error) => return vec![unreadable(error)],
    };
    if workflow.id != id {
        let spot = Spot {
            file: spec_path(id),
            at: String::new(),
        };
        let text = format!("'{}' is not the name of the folder '{id}'", workflow.id);
        return vec![spot.problem("V1", "id", text)];
    }
    let steps = match catalog.final_steps() {
        Ok(steps) => steps,
        Err(error) => return vec![unreadable(error)],
    };
    problems(&Subject {
        workflow: &workflow,
        guide: catalog.guide(id),
        steps: &steps,
        around,
        left_out: &[],
    })
}

pub(super) fn problems_of_a_copy(
    workflow: &Workflow,
    left_out: &[Phase],
    steps: &FinalSteps,
    around: &Surroundings,
) -> Vec<Problem> {
    let subject = &Subject {
        workflow,
        guide: None,
        steps,
        around,
        left_out,
    };
    let mut found = of_each_task(subject);
    found.extend(of_the_whole(subject));
    found
}

pub(super) fn phase_texts(phase: &Phase, around: &Surroundings) -> Vec<String> {
    let spot = Spot {
        file: String::new(),
        at: String::new(),
    };
    task::problems(&spot, phase, &BTreeMap::new(), around)
        .into_iter()
        .map(|problem| problem.text)
        .collect()
}

fn unreadable(error: LoadError) -> Problem {
    let (file, text) = match error {
        LoadError::Unreadable { file, source } => (file, source.to_string()),
        LoadError::NotAWorkflow { ref id } => (spec_path(id), error.to_string()),
    };
    let spot = Spot {
        file,
        at: String::new(),
    };
    spot.problem("V1", "", text)
}

fn problems(subject: &Subject) -> Vec<Problem> {
    let mut found = document::problems(subject);
    found.extend(of_each_task(subject));
    found.extend(of_the_whole(subject));
    let guide = guide_path(&subject.workflow.id);
    found.extend(document::guide_problems(subject, &guide));
    found
}

fn of_each_task(subject: &Subject) -> Vec<Problem> {
    let workflow = subject.workflow;
    let mut found = Vec::new();
    for phase in &workflow.phases {
        let spot = subject.phase_spot(&phase.id);
        found.extend(task::problems(
            &spot,
            phase,
            &workflow.checks,
            subject.around,
        ));
    }
    for (name, ticket) in subject.tickets() {
        let spot = Spot {
            file: final_path(),
            at: format!("step {name}"),
        };
        found.extend(task::problems(
            &spot,
            &ticket.phase,
            &workflow.checks,
            subject.around,
        ));
        let gate = ticket.phase.gate.as_ref();
        if name == DEMO_STEP && gate.is_none_or(|g| g.default.is_none() && g.timeout_s.is_none()) {
            let text = "the step 'demo' needs a gate with a default and a time limit";
            found.push(spot.problem("V15", "gate.default", text));
        }
    }
    found
}

fn of_the_whole(subject: &Subject) -> Vec<Problem> {
    let mut found = hooks::problems(subject);
    let (links, is_sound) = links::problems(subject);
    found.extend(links);
    if is_sound {
        found.extend(every_answer::problems(subject));
    }
    found
}
