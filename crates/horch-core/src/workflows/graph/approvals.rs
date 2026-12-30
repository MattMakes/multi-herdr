use std::collections::BTreeSet;

use super::compile::Compiler;
use super::{Fallback, Graph, Node, Problem, Seat};
use crate::routing::runs_on::carry;
use crate::workflows::validate::Surroundings;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Approved {
    pub node: String,
    pub teammate: String,
    pub harness: Option<String>,
    pub model: String,
}

impl Graph {
    pub fn approvals(&self, around: &Surroundings) -> BTreeSet<Approved> {
        let original = self.original();
        let compiler = Compiler::of(self, original.as_ref(), around);
        let of_node = |node| {
            let seats = seats_of(node, &compiler).into_iter();
            seats.filter_map(|(teammate, seat)| {
                Some(Approved {
                    node: node.id.clone(),
                    teammate,
                    harness: seat.harness.clone(),
                    model: seat.model.clone().filter(|_| seat.approved)?,
                })
            })
        };
        self.nodes.iter().flat_map(of_node).collect()
    }

    pub(in crate::workflows) fn take_approvals(&mut self, around: &Surroundings) -> Vec<Problem> {
        let taken = self.approvals(around);
        for node in &mut self.nodes {
            node.runs_on.approved = false;
            node.fallback.runs_on.approved = false;
            let Some(team) = &mut node.team else { continue };
            for member in &mut team.members {
                member.runs_on.approved = false;
            }
            for helper in team.helpers_mut() {
                helper.runs_on.approved = false;
                helper.fallback.runs_on.approved = false;
            }
        }
        let told = |approved: Approved| {
            let Approved {
                teammate, model, ..
            } = &approved;
            let text = format!(
                "the approval of the model {model} for {teammate} is not in this copy: only the operator gives it"
            );
            Problem::of_node(&approved.node, text)
        };
        taken.into_iter().map(told).collect()
    }

    pub(super) fn hints_of_the_choices(&self, around: &Surroundings) -> Vec<Problem> {
        let original = self.original();
        let compiler = Compiler::of(self, original.as_ref(), around);
        let mut found = Vec::new();
        for node in &self.nodes {
            if node
                .team
                .as_ref()
                .is_some_and(|team| team.is_reports_only())
            {
                let text = "reports only: nobody plans this team, so each member gets the same task and changes no file of the project. For code, choose a planner";
                found.push(Problem::of_node(&node.id, text));
            }
            for (name, seat) in seats_of(node, &compiler) {
                let teammate = around.roster.get(&name);
                let choice = seat.choice().ok().filter(|choice| choice.harness.is_some());
                let (Some(teammate), Some(choice)) = (teammate, choice) else {
                    continue;
                };
                let carried = carry(around.roster, teammate, &choice);
                if !carried.falls_away.is_empty() {
                    let harness = carried.teammate.agent;
                    let lost = carried.falls_away.join("; ");
                    let text = format!("{name} on {harness} runs without {lost}");
                    found.push(Problem::of_node(&node.id, text));
                }
            }
        }
        found
    }
}

fn seats_of<'n>(node: &'n Node, compiler: &Compiler) -> Vec<(String, &'n Seat)> {
    let Some(team) = &node.team else {
        let teammates = compiler.teammates_of_a_step(node);
        return vec![
            (teammates.primary, &node.runs_on),
            (teammates.fallback, &node.fallback.runs_on),
        ];
    };
    let members = team
        .members
        .iter()
        .map(|m| (m.teammate.clone(), &m.runs_on));
    let of_a_helper = |primary: &str, seat: &'n Seat, fallback: &'n Fallback| {
        let teammates = compiler.teammates(primary, fallback, &[]);
        [
            (primary.to_string(), seat),
            (teammates.fallback, &fallback.runs_on),
        ]
    };
    let helpers = team
        .helpers()
        .flat_map(|h| of_a_helper(&h.teammate, &h.runs_on, &h.fallback));
    members.chain(helpers).collect()
}
