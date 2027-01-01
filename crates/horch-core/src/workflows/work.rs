use super::schema::{Edits, FanOut, Phase};
use super::validate::Surroundings;
use crate::taskledger::map::runs_on::{self, RunsOn};
use crate::taskledger::map::team_fields;
use crate::taskledger::teams::{Member, Team, MEMBER_NUMBER};

const TOP_OF_A_TICKET: &str = "# 01: A phase\n\n<!-- horch-ticket: 1 -->";
const DECIDED: &str = "decided/";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Work {
    #[default]
    Step,
    Helper,
    Decide,
    Team {
        team: Team,
        is_planned_by_the_orchestrator: bool,
    },
}

impl Work {
    pub fn has_a_teammate(&self) -> bool {
        matches!(self, Work::Step | Work::Helper)
    }

    pub(super) fn members(&self) -> &[Member] {
        match self {
            Work::Team { team, .. } => &team.members,
            Work::Step | Work::Helper | Work::Decide => &[],
        }
    }

    pub(super) fn is_done_by_the_orchestrator(&self) -> bool {
        match self {
            Work::Step | Work::Helper => false,
            Work::Decide => true,
            Work::Team {
                is_planned_by_the_orchestrator,
                ..
            } => *is_planned_by_the_orchestrator,
        }
    }

    pub(super) fn kind(&self, fan_out: Option<&FanOut>) -> Option<&'static str> {
        match self {
            Work::Step | Work::Helper | Work::Decide => None,
            Work::Team { .. } if fan_out.is_some() => Some("feature"),
            Work::Team { .. } => Some("report"),
        }
    }

    pub(super) fn orchestrator_line(&self) -> Option<String> {
        let word = match self {
            Work::Decide => "decide",
            _ => "plan",
        };
        self.is_done_by_the_orchestrator()
            .then(|| format!("**Orchestrator:** {word}"))
    }

    pub(super) fn team_lines(&self) -> Vec<String> {
        match self {
            Work::Team { team, .. } => team.lines(),
            Work::Step | Work::Helper | Work::Decide => Vec::new(),
        }
    }

    pub(super) fn written_paths(&self, paths: &[String], fan_out: Option<&FanOut>) -> Vec<String> {
        let maps = fan_out.filter(|_| self.is_done_by_the_orchestrator());
        let mut written = self.report_of_each_member(paths);
        written.extend(maps.map(|fan_out| fan_out.map.clone()));
        written
    }

    pub(super) fn report_of_each_member(&self, paths: &[String]) -> Vec<String> {
        let Work::Team { team, .. } = self else {
            return paths.to_vec();
        };
        let of_each = |path: &String| {
            (1..=team.most())
                .map(|number| path.replace(MEMBER_NUMBER, &number.to_string()))
                .collect::<Vec<_>>()
        };
        paths.iter().flat_map(of_each).collect()
    }
}

pub(super) fn decided(phase: &str) -> String {
    format!("{DECIDED}{phase}")
}

pub(super) fn text_of_a_decision(input: &str) -> Option<String> {
    let phase = input.strip_prefix(DECIDED)?;
    Some(format!("the decision of phase {phase}"))
}

pub(super) fn line_of_the_choice(choice: &RunsOn) -> Option<String> {
    (!choice.is_default()).then(|| choice.to_string())
}

pub(super) fn problems_of_the_ledger(phase: &Phase, around: &Surroundings) -> Vec<String> {
    let ticket = fields_for_the_ledger(phase);
    let of_the_team = team_fields::problem(&ticket).map(|(_, text)| text);
    let of_the_choice = runs_on::problem(
        &ticket,
        &phase.teammate.primary,
        Some(&phase.teammate.fallback),
        around.roster,
        around.computer,
    );
    let mut found: Vec<String> = of_the_team
        .into_iter()
        .chain(of_the_choice.map(|(_, text)| text))
        .collect();
    if phase.work.members().iter().any(|m| !m.choice.is_default()) {
        let of_members = team_fields::member_problems(&ticket, around.roster, around.computer);
        found.extend(of_members.into_iter().map(|(_, text)| text));
    }
    found
}

fn fields_for_the_ledger(phase: &Phase) -> String {
    let fan_out = phase.fan_out.as_ref();
    let mut lines = vec![TOP_OF_A_TICKET.to_string()];
    lines.extend(line_of_the_choice(&phase.runs_on));
    let kind = phase.work.kind(fan_out);
    lines.extend(kind.map(|kind| format!("**Kind:** {kind}")));
    lines.extend(phase.work.orchestrator_line());
    lines.extend(fan_out.map(|f| format!("**Fan-out:** `{}`", f.map)));
    lines.extend(phase.work.team_lines());
    lines.push(format!("\nWrite `{}`.\n", phase.artifact.join("`, `")));
    lines.join("\n")
}

impl Phase {
    pub fn outputs(&self) -> Vec<String> {
        match (&self.work, self.edits) {
            (Work::Decide, _) => vec![decided(&self.id)],
            (_, Edits::Map) => vec![landed(&self.id)],
            (work, _) => work.report_of_each_member(&self.artifact),
        }
    }

    pub(super) fn written_paths(&self) -> Vec<String> {
        self.work
            .written_paths(&self.artifact, self.fan_out.as_ref())
    }

    pub(super) fn changes_the_product(&self) -> bool {
        self.edits.changes_the_product() && self.work == Work::Step
    }
}

pub(super) fn landed(phase: &str) -> String {
    format!("landed/{phase}")
}
