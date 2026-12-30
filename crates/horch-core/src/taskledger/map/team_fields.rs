use super::{
    field_block, field_name, runs_on, skills_problem, strict_fields, ticket_facts, version_of,
    MapItem, TICKET_VERSION,
};
use crate::roster::Roster;
use crate::routing::runs_on::{choose, ThisComputer};
use crate::skills::SkillCatalog;
use crate::taskledger::orchestrator_steps::OrchestratorWork;
use crate::taskledger::teams::{self, Member, Team, Way};

pub(super) const NAMES: [&str; 3] = [ORCHESTRATOR, MEMBER, TEAMWORK];

pub(super) const ORCHESTRATOR: &str = "Orchestrator";
pub(super) const MEMBER: &str = "Member";
pub(super) const TEAMWORK: &str = "Teamwork";

pub const NO_TEAMMATE: &str = "orchestrator";

pub(super) const GATE_ON_A_DECISION: &str =
    "the ticket has Orchestrator: decide, and an orchestrator step is no approval; put the Gate on the ticket after it";

type Rule = Option<(usize, String)>;

struct Fields<'a>(Vec<(usize, &'a str, &'a str)>);

impl<'a> Fields<'a> {
    fn of(text: &'a str) -> Fields<'a> {
        let lines: Vec<&str> = text.lines().collect();
        let Ok((start, block)) = field_block(&lines) else {
            return Fields(Vec::new());
        };
        if version_of(lines[start]).as_deref() != Some(TICKET_VERSION) {
            return Fields(Vec::new());
        }
        let read = |i: usize| {
            let line = lines[i].trim();
            let (_, value) = line.split_once(":**")?;
            Some((i + 1, field_name(line)?, value.trim()))
        };
        Fields(block.into_iter().filter_map(read).collect())
    }

    fn first(&self, name: &str) -> Option<(usize, &'a str)> {
        self.all(name).next()
    }

    fn all<'b>(&'b self, name: &'b str) -> impl Iterator<Item = (usize, &'a str)> + 'b {
        self.0
            .iter()
            .filter(move |(_, written, _)| written.eq_ignore_ascii_case(name))
            .map(|(line, _, value)| (*line, *value))
    }

    fn work(&self) -> Option<OrchestratorWork> {
        OrchestratorWork::parse(self.first(ORCHESTRATOR)?.1)
    }
}

pub fn has_no_teammate(text: &str) -> bool {
    let fields = Fields::of(text);
    fields.first(ORCHESTRATOR).is_some() || fields.first(MEMBER).is_some()
}

pub(super) fn has_members(text: &str) -> bool {
    Fields::of(text).first(MEMBER).is_some()
}

pub(super) fn is_decision(text: &str) -> bool {
    Fields::of(text).work() == Some(OrchestratorWork::Decide)
}

pub(super) fn needs_a_kind(text: &str) -> bool {
    let fields = Fields::of(text);
    fields.first(ORCHESTRATOR).is_none() || fields.work() == Some(OrchestratorWork::Plan)
}

pub(super) fn value_problem(name: &str, value: &str, catalog: &SkillCatalog) -> Option<String> {
    form_problem(name, value).or_else(|| {
        let member = teams::member(value).ok().filter(|_| name == MEMBER)?;
        skills_problem(&member.skills, catalog)
    })
}

fn form_problem(name: &str, value: &str) -> Option<String> {
    match name {
        MEMBER => teams::member(value).err(),
        TEAMWORK => teams::way(value).err(),
        _ => OrchestratorWork::parse(value)
            .is_none()
            .then(|| format!("Orchestrator {value} is not decide or plan")),
    }
}

pub(in crate::taskledger) fn problem(text: &str) -> Rule {
    let misread = strict_fields::misread_among(text, |name| NAMES.contains(&name));
    misread
        .into_iter()
        .next()
        .or_else(|| wrong_value(&Fields::of(text)))
        .or_else(|| rule_problem(text))
}

fn wrong_value(fields: &Fields) -> Rule {
    fields.0.iter().find_map(|(line, written, value)| {
        let name = NAMES.iter().find(|n| n.eq_ignore_ascii_case(written))?;
        Some((*line, form_problem(name, value)?))
    })
}

pub(super) fn loops_that_nobody_can_fix(items: &[MapItem]) -> Vec<(usize, String)> {
    items
        .iter()
        .enumerate()
        .filter_map(|(at, review)| Some((at, only_decisions(review, items)?)))
        .collect()
}

fn only_decisions(review: &MapItem, items: &[MapItem]) -> Option<String> {
    let text = |item: &MapItem| item.task.ticket_snapshot.clone().unwrap_or_default();
    let review_loop = ticket_facts(&text(review)).review_loop?;
    let (workflow, _) = review.task.phase.as_deref()?.split_once('/')?;
    let phases: Vec<String> = review_loop
        .fix
        .iter()
        .map(|id| format!("{workflow}/{id}"))
        .collect();
    let mut fixers = items
        .iter()
        .filter(|item| item.task.phase.as_ref().is_some_and(|p| phases.contains(p)))
        .peekable();
    fixers.peek()?;
    fixers.all(|item| is_decision(&text(item))).then(|| {
        format!(
            "the Loop of ticket {} names only {}, which is Orchestrator: decide, so no teammate can fix a finding; name a phase that a teammate or a team does",
            review.key,
            phases.join(", ")
        )
    })
}

pub(super) fn rule_problem(text: &str) -> Rule {
    let fields = Fields::of(text);
    names_who_does_it(&fields)
        .or_else(|| step_problem(&fields))
        .or_else(|| team_problem(&fields, text))
}

fn names_who_does_it(fields: &Fields) -> Rule {
    let (step, member) = (fields.first(ORCHESTRATOR), fields.first(MEMBER));
    let why = match (step, member) {
        (_, Some(_)) => "each Member line names its teammate",
        (Some(_), None) => "the orchestrator does this ticket itself",
        (None, None) => return None,
    };
    let useless: &[&str] = match step {
        Some(_) => &["Persona", runs_on::NAME, "Check", "Own"],
        None => &["Persona", runs_on::NAME],
    };
    useless.iter().find_map(|name| {
        let (line, _) = fields.first(name)?;
        Some((
            line,
            format!("{why}, so {name} has no use here. Remove the {name} line"),
        ))
    })
}

fn step_problem(fields: &Fields) -> Rule {
    let (line, _) = fields.first(ORCHESTRATOR)?;
    let map = fields.first("Fan-out");
    let plans_a_team = map.or(fields.first("Team")).or(fields.first(MEMBER));
    match fields.work()? {
        OrchestratorWork::Decide => plans_a_team.map(|_| {
            let problem = "Orchestrator: decide ends with a file and plans no team; write Orchestrator: plan, or put the team in its own ticket";
            (line, problem.to_string())
        }),
        OrchestratorWork::Plan => map.is_none().then(|| {
            let problem = "Orchestrator: plan needs Fan-out, the path of the MAP.md that the orchestrator writes";
            (line, problem.to_string())
        }),
    }
}

fn team_problem(fields: &Fields, text: &str) -> Rule {
    let (line, _) = fields.first(MEMBER).or(fields.first(TEAMWORK))?;
    if let Some((line, _)) = fields.first("Team").filter(|_| has_members(text)) {
        let problem = "a ticket has Team or Member lines, not both; keep the Member lines";
        return Some((line, problem.to_string()));
    }
    let team = match teams::read(text) {
        Ok(team) => team?,
        Err(problem) => return Some((line, problem)),
    };
    let at = fields.first(TEAMWORK).map_or(line, |(line, _)| line);
    if fields.first("Fan-out").is_some() {
        return (team.way == Way::Same).then(|| {
            let problem =
                "Teamwork same gives each member this ticket, so there is no map; remove Fan-out";
            (at, problem.to_string())
        });
    }
    unplanned_problem(fields, &team)
        .map(|problem| (at, problem))
        .or_else(|| shared_report(fields, text).map(|(own, problem)| (own.unwrap_or(at), problem)))
}

fn shared_path(own: &[String]) -> Option<String> {
    let number = teams::MEMBER_NUMBER;
    let shared = own.iter().find(|path| !path.contains(number))?;
    Some(format!(
        "each member gets this same ticket, so all of them own {shared}; write {number} in each path of Own"
    ))
}

pub fn shared_own_problem(text: &str, own: &[String]) -> Option<String> {
    let fields = Fields::of(text);
    let is_unplanned = fields.first(MEMBER).is_some() && fields.first("Fan-out").is_none();
    shared_path(own).filter(|_| is_unplanned)
}

fn shared_report(fields: &Fields, text: &str) -> Option<(Option<usize>, String)> {
    let number = teams::MEMBER_NUMBER;
    let own = ticket_facts(text).own;
    if let Some(problem) = shared_path(&own) {
        return Some((fields.first("Own").map(|(line, _)| line), problem));
    }
    let names_a_file = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && !"{}/".contains(c));
        word.contains(number) && (word.contains('/') || word.contains('.'))
    };
    (own.is_empty() && !text.split_whitespace().any(names_a_file)).then(|| {
        let problem = format!(
            "each member gets this same ticket, so write {number} in the name of its report, as in docs/answer-{number}.md; horch puts 1, 2, 3 there"
        );
        (None, problem)
    })
}

fn unplanned_problem(fields: &Fields, team: &Team) -> Option<String> {
    if team.way == Way::Split {
        return Some(
            "Teamwork split needs Fan-out: its map gives each member its own part".to_string(),
        );
    }
    if let Some(member) = team.members.iter().find(|m| m.is_a_range()) {
        return Some(format!(
            "nobody plans this team, so nobody can choose a number from {}; write 1 number for {}, or add Fan-out",
            member.count_text(),
            member.persona
        ));
    }
    let kind = fields.first("Kind").map_or("", |(_, kind)| kind);
    (!kind.eq_ignore_ascii_case("report")).then(|| {
        "a team that nobody plans writes reports only, because each member gets the same ticket and code would land in the same files; write Kind: report, or add Fan-out"
            .to_string()
    })
}

pub fn member_problems(
    text: &str,
    roster: &Roster,
    computer: &ThisComputer,
) -> Vec<(usize, String)> {
    let fields = Fields::of(text);
    let read = |(line, value): (usize, &str)| Some((line, teams::member(value).ok()?));
    fields
        .all(MEMBER)
        .filter_map(read)
        .filter_map(|(line, member)| Some((line, cannot_start(&member, roster, computer)?)))
        .collect()
}

fn cannot_start(member: &Member, roster: &Roster, computer: &ThisComputer) -> Option<String> {
    let name = &member.persona;
    let Some(teammate) = roster.get(name) else {
        return Some(format!(
            "Member names '{name}', which is not in the roster; list the teammates with horch teammates"
        ));
    };
    let why = choose(roster, teammate, &member.choice, computer).err()?;
    Some(format!("Member {name}: {why}"))
}

#[cfg(test)]
mod tests;
