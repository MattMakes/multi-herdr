use super::compile::{category_of, choice_of, quoted, Compiler};
use super::{Decision, Helper, Node, Planner, TeamMember, TeamNode};
use crate::taskledger::teams::{Member, Team, Way, MEMBER_NUMBER};
use crate::workflows::schema::{Edits, FanOut, Phase, Review, Teammates};
use crate::workflows::slug::QUESTION;
use crate::workflows::work::{landed, Work};

const ORCHESTRATOR: &str = "orchestrator";
const TEAM: &str = "team";

const MAX_TITLE: usize = 70;
const CUT: &str = "...";

fn title_of(kind: &str, text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    let line = line.trim_start_matches(['#', '>', '-', '*', ' ']);
    let plain = line.replace(['|', '`', '[', ']', '{', '}'], " ");
    let words: Vec<&str> = plain.split_whitespace().collect();
    if words.is_empty() {
        return kind.to_string();
    }
    let title = format!("{kind}: {}", words.join(" ").trim_end_matches('.'));
    if title.chars().count() <= MAX_TITLE {
        return title;
    }
    let head: String = title.chars().take(MAX_TITLE - CUT.len()).collect();
    let at_a_word = head
        .rfind(' ')
        .filter(|end| *end > kind.len() + 1)
        .map_or(head.as_str(), |end| &head[..end]);
    format!("{at_a_word}{CUT}")
}

pub(super) fn count_of_phases(node: &Node) -> u32 {
    let helpers = node.team.iter().flat_map(TeamNode::helpers).count();
    1 + u32::try_from(helpers).unwrap_or_default()
}

fn ledger_member(member: &TeamMember) -> Member {
    let fewest = usize::from(member.count);
    Member {
        count: fewest..=member.up_to.map_or(fewest, usize::from),
        persona: member.teammate.clone(),
        choice: member.runs_on.choice().unwrap_or_default(),
        skills: member.skills.clone(),
    }
}

impl TeamNode {
    pub(super) fn choices_to_make(&self) -> Vec<String> {
        let mut texts = Vec::new();
        if self.goal.trim().is_empty() {
            texts.push("write the goal of the team".to_string());
        }
        if self.members.is_empty() {
            texts.push("add a member to the team".to_string());
        }
        for (at, member) in self.members.iter().enumerate() {
            let number = at + 1;
            if member.teammate.is_empty() {
                texts.push(format!("choose a teammate for member {number}"));
            }
            let count = member.count;
            if count == 0 || member.up_to.is_some_and(|most| most < count) {
                texts.push(format!(
                    "member {number} has the number {count}{}: start with 1 or more, and end with the same number or more",
                    member.up_to.map_or(String::new(), |most| format!(" to {most}"))
                ));
            }
            texts.extend(member.runs_on.unknown_harness());
        }
        if matches!(&self.planner, Planner::Lead(lead) if lead.teammate.is_empty()) {
            texts.push("choose a teammate for the lead".to_string());
        }
        if self.combine.as_ref().is_some_and(|c| c.teammate.is_empty()) {
            texts.push("choose a teammate that combines the reports".to_string());
        }
        for helper in self.helpers() {
            texts.extend(helper.runs_on.unknown_harness());
            texts.extend(helper.fallback.runs_on.unknown_harness());
        }
        texts
    }

    fn as_work(&self) -> Work {
        Work::Team {
            team: Team {
                members: self.members.iter().map(ledger_member).collect(),
                way: self.way,
                at_least: self.at_least.map(usize::from),
            },
            is_planned_by_the_orchestrator: matches!(self.planner, Planner::Orchestrator { .. }),
        }
    }

    fn members_text(&self) -> String {
        let members = self.members.iter().map(|m| ledger_member(m).to_string());
        members.collect::<Vec<_>>().join(", ")
    }

    fn way_text(&self) -> &'static str {
        match self.way {
            Way::Split => "Each member does its own part of the goal.",
            Way::Same => {
                "Each member does the whole goal alone, and reads no report of another member."
            }
            Way::Together => {
                "The members work on the goal together and tell each other what they find."
            }
        }
    }
}

struct Place {
    after: Vec<String>,
    inputs: Vec<String>,
}

impl Place {
    fn after_the_last_of(phases: &[Phase]) -> Option<Place> {
        let last = phases.last()?;
        Some(Place {
            after: vec![last.id.clone()],
            inputs: last.outputs(),
        })
    }
}

impl Compiler<'_> {
    pub(super) fn decision(&self, node: &Node, step: &Decision) -> Phase {
        let phase = self.blank(node, 0, self.place_of(node), Work::Decide);
        Phase {
            title: title_of("Orchestrator", &step.prompt),
            goal: self.with_quote("Make a decision.", &step.prompt),
            rule: "Read each input of this ticket. Then write the decision and its reasons to a file, because the next steps read only that file.".into(),
            done_when: "The ledger has the file with the decision.".into(),
            ..phase
        }
    }

    pub(super) fn outputs_of_a_team(&self, node: &Node, team: &TeamNode) -> Vec<String> {
        if team.combine.is_some() {
            return vec![combined_report(node)];
        }
        match team.is_reports_only() {
            true => {
                let reports = [report_of_a_member(node)];
                team.as_work().report_of_each_member(&reports)
            }
            false => self
                .last_number(&node.id)
                .iter()
                .map(|id| landed(id))
                .collect(),
        }
    }

    pub(super) fn phases_of_a_team(&self, node: &Node, team: &TeamNode) -> Vec<Phase> {
        let mut phases = Vec::new();
        let place = |phases: &[Phase]| {
            Place::after_the_last_of(phases).unwrap_or_else(|| self.place_of(node))
        };
        if let Planner::Lead(lead) = &team.planner {
            phases.push(self.plan_of_a_lead(node, team, lead, place(&phases)));
        }
        phases.push(self.work_of_a_team(node, team, phases.len(), place(&phases)));
        if let Some(helper) = &team.combine {
            phases.push(self.combined(node, team, helper, phases.len(), place(&phases)));
        }
        phases
    }

    fn plan_of_a_lead(&self, node: &Node, team: &TeamNode, lead: &Helper, place: Place) -> Phase {
        let folder = folder_of_the_map(node);
        let goal = format!(
            "Plan the work of a team for this goal of the operator. The team is {}.\n\n{}",
            team.members_text(),
            quote(&team.goal)
        );
        Phase {
            title: title_of("Plan", &team.goal),
            goal: with_instructions(goal, &lead.instructions),
            rule: format!("Read each report that step 1 names before you start. Write `{folder}MAP.md` and 1 ticket for each part of the work. The primary of each ticket is a member of the team, and each member has the number of tickets that the team permits. 2 tickets that can run together own no common file. A member sees only its own ticket, so the ticket has all that it needs."),
            done_when: format!("The check of `{folder}MAP.md` passes, and its tickets reach the goal together."),
            artifact: vec![folder],
            checks: vec!["artifacts".into(), "tickets".into()],
            ..self.of_a_helper(node, lead, 0, place)
        }
    }

    fn work_of_a_team(&self, node: &Node, team: &TeamNode, at: usize, place: Place) -> Phase {
        let phase = self.blank(node, at, place, team.as_work());
        let title = title_of("Team", &team.goal);
        let goal = self.with_quote(team.way_text(), &team.goal);
        if team.is_reports_only() {
            let report = report_of_a_member(node);
            return Phase {
                title,
                goal,
                rule: "Read each report that step 1 names before you start. Change no file of the project, because other members have this same ticket. Your report says what you found and what it rests on.".into(),
                done_when: format!("`{report}` reports the complete work of this member."),
                artifact: vec![report],
                checks: vec!["artifacts".into()],
                ..phase
            };
        }
        let prompt = match &team.planner {
            Planner::Orchestrator { prompt } => prompt.as_str(),
            Planner::Lead(_) | Planner::Nobody {} => "",
        };
        Phase {
            title,
            goal: with_instructions(goal, prompt),
            rule: "The primary of each ticket of the map is a member of the team, and each member has the number of tickets that the team permits. 2 tickets that can run together own no common file.".into(),
            done_when: "The tickets of the map are done.".into(),
            edits: Edits::Map,
            fan_out: Some(FanOut {
                map: format!("{}MAP.md", folder_of_the_map(node)),
                team: Vec::new(),
            }),
            review: Some(Review::Full),
            ..phase
        }
    }

    fn combined(
        &self,
        node: &Node,
        team: &TeamNode,
        helper: &Helper,
        at: usize,
        place: Place,
    ) -> Phase {
        let report = combined_report(node);
        let goal = self.with_quote(
            "Make 1 report of the work of a team. This was its goal.",
            &team.goal,
        );
        let some_can_lack = match team.at_least {
            Some(least) => format!(" The team goes on when {least} members are done, so work of the others can be absent. Say whose work you did not have."),
            None => String::new(),
        };
        Phase {
            title: title_of("Combine", &team.goal),
            goal: with_instructions(goal, &helper.instructions),
            rule: format!("Read the work of each member that step 1 names. Say where the members agree, where they do not, and what the next steps need to know.{some_can_lack}"),
            done_when: format!("`{report}` has the result of the whole team."),
            artifact: vec![report],
            checks: vec!["artifacts".into()],
            ..self.of_a_helper(node, helper, at, place)
        }
    }

    fn of_a_helper(&self, node: &Node, helper: &Helper, at: usize, place: Place) -> Phase {
        Phase {
            teammate: self.teammates(&helper.teammate, &helper.fallback, &[]),
            skills: helper.skills.clone(),
            runs_on: choice_of(&helper.runs_on, &helper.fallback),
            ..self.blank(node, at, place, Work::Helper)
        }
    }

    fn blank(&self, node: &Node, at: usize, place: Place, work: Work) -> Phase {
        let nobody = match work {
            Work::Decide => ORCHESTRATOR,
            Work::Step | Work::Helper | Work::Team { .. } => TEAM,
        };
        Phase {
            id: self.numbers(&node.id).get(at).cloned().unwrap_or_default(),
            title: String::new(),
            category: category_of(node, self.around).as_str().to_string(),
            teammate: Teammates {
                primary: nobody.to_string(),
                fallback: nobody.to_string(),
            },
            skills: Vec::new(),
            after: place.after,
            when: None,
            inputs: place.inputs,
            artifact: Vec::new(),
            edits: Edits::Artifact,
            fan_out: None,
            checks: Vec::new(),
            review: None,
            reviewers: Vec::new(),
            review_loop: None,
            gate: None,
            hooks: Default::default(),
            goal: String::new(),
            rule: String::new(),
            done_when: String::new(),
            runs_on: Default::default(),
            work,
            node: Some(node.id.clone()),
        }
    }

    fn place_of(&self, node: &Node) -> Place {
        let earlier = self.nodes_before(node);
        let numbers = earlier.iter().filter_map(|n| self.last_number(&n.id));
        Place {
            after: numbers.collect(),
            inputs: earlier.iter().flat_map(|n| self.outputs(n)).collect(),
        }
    }

    fn with_quote(&self, what: &str, text: &str) -> String {
        let name = &self.graph.name;
        let quote = quote(text);
        format!("{what} This is 1 step of the workflow \"{name}\". The operator wrote:\n\n{quote}")
    }
}

fn with_instructions(goal: String, instructions: &str) -> String {
    match quoted(instructions, "> ") {
        Some(quote) => {
            format!("{goal}\n\nFollow these instructions of the operator:\n\n{quote}")
        }
        None => goal,
    }
}

fn quote(text: &str) -> String {
    quoted(text, "> ").unwrap_or_default()
}

fn folder_of_the_map(node: &Node) -> String {
    format!("ai_docs/plans/{{{QUESTION}}}/{}/", node.id)
}

fn report_of_a_member(node: &Node) -> String {
    format!(
        "ai_docs/plans/{{{QUESTION}}}/{}-{MEMBER_NUMBER}.md",
        node.id
    )
}

fn combined_report(node: &Node) -> String {
    format!("ai_docs/plans/{{{QUESTION}}}/{}-combined.md", node.id)
}

#[cfg(test)]
mod tests;
