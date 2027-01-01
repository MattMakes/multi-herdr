use std::collections::BTreeMap;
use std::fmt;

use super::{runs_on_of, NewTask, Task};
use crate::routing::runs_on::RunChoice;
use crate::taskledger::map::runs_on::RunsOn;
use crate::taskledger::teams;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub persona: String,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShownApprovals(BTreeMap<String, Vec<Approval>>);

impl ShownApprovals {
    pub fn add(&mut self, workflow: &str, approvals: impl IntoIterator<Item = Approval>) {
        let known = self.0.entry(workflow.to_string()).or_default();
        known.extend(approvals);
    }

    pub(super) fn shows(&self, phase: Option<&str>, approval: &Approval) -> bool {
        let workflow = phase.and_then(|phase| phase.split_once('/'));
        let approvals = workflow.and_then(|(workflow, _)| self.0.get(workflow));
        approvals.is_some_and(|approvals| approvals.contains(approval))
    }
}

impl fmt::Display for Approval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "approves the model {} for {}, which only the operator can do",
            self.model, self.persona
        )
    }
}

impl Approval {
    pub fn of_a_new_task(new: &NewTask) -> Vec<Approval> {
        Approval::all_in(
            new.ticket_snapshot.as_deref(),
            Some(&new.primary),
            new.fallback.as_deref(),
        )
    }

    pub fn is_in(tasks: &[&Task]) -> bool {
        tasks.iter().any(|task| !Approval::all_of(task).is_empty())
    }

    pub(super) fn all_of(task: &Task) -> Vec<Approval> {
        Approval::all_in(
            task.ticket_snapshot.as_deref(),
            task.primary_persona.as_deref(),
            task.fallback_persona.as_deref(),
        )
    }

    pub(super) fn all_in(
        ticket: Option<&str>,
        primary: Option<&str>,
        fallback: Option<&str>,
    ) -> Vec<Approval> {
        let RunsOn {
            primary: first,
            fallback: second,
        } = runs_on_of(ticket);
        let name = |persona: Option<&str>| persona.unwrap_or_default().to_string();
        let team = teams::read(ticket.unwrap_or_default()).ok().flatten();
        let members = team.into_iter().flat_map(|team| team.members);
        [(name(primary), first), (name(fallback), second)]
            .into_iter()
            .chain(members.map(|member| (member.persona, member.choice)))
            .filter_map(|(persona, choice)| approved(persona, choice))
            .collect()
    }
}

fn approved(persona: String, choice: RunChoice) -> Option<Approval> {
    let model = choice.model.filter(|_| choice.is_approved)?;
    Some(Approval { persona, model })
}
