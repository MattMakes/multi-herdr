use std::fmt;
use std::ops::RangeInclusive;

use anyhow::{anyhow, Result};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::map::{
    self,
    runs_on::{parse_seat, seat_text},
    team_fields,
};
use super::tasks::{self, Task};
use crate::routing::runs_on::RunChoice;

mod progress;
mod tickets;
mod view;

pub use progress::{go_on, make_ready, missing_before, Missing};
pub(super) use progress::{members_done, placeholder_of, ready, with_members};
pub(super) use tickets::tickets;
pub use view::{view, view_for_member, TeamView};

pub const MOST_MEMBERS: usize = 12;

pub(crate) const MEMBER_NUMBER: &str = "{member}";

const MEMBER: &str = "Member";
const TEAMWORK: &str = "Teamwork";
pub(super) const IN_TEAM: &str = "In team";

type Read<T> = std::result::Result<T, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub count: RangeInclusive<usize>,
    pub persona: String,
    pub choice: RunChoice,
    pub skills: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    #[default]
    Split,
    Same,
    Together,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Team {
    pub members: Vec<Member>,
    pub way: Way,
    pub at_least: Option<usize>,
}

pub fn read(ticket: &str) -> Read<Option<Team>> {
    let lines = |name: &str| values(ticket, name);
    let members = lines(MEMBER)
        .iter()
        .map(|value| member(value))
        .collect::<Read<Vec<_>>>()?;
    let teamwork = lines(TEAMWORK);
    if members.is_empty() {
        return match teamwork.is_empty() {
            true => Ok(None),
            false => Err("Teamwork needs a Member line".into()),
        };
    }
    let (way, at_least) = match teamwork.first() {
        Some(value) => way(value)?,
        None => (Way::default(), None),
    };
    let team = Team {
        members,
        way,
        at_least,
    };
    match team.problem() {
        Some(problem) => Err(problem),
        None => Ok(Some(team)),
    }
}

pub(super) fn values(ticket: &str, name: &str) -> Vec<String> {
    let prefix = format!("**{}:**", name.to_lowercase());
    ticket
        .lines()
        .skip_while(|l| !l.contains("horch-ticket:"))
        .skip(1)
        .map(str::trim)
        .take_while(|l| !l.is_empty())
        .filter(|l| l.to_lowercase().starts_with(&prefix))
        .map(|l| l[prefix.len()..].trim().to_string())
        .collect()
}

pub(super) fn is_made_by_horch(task: &Task) -> bool {
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    has_no_planner(ticket)
}

fn has_no_planner(ticket: &str) -> bool {
    matches!(read(ticket), Ok(Some(_)))
        && map::ticket_facts(ticket).fan_out.is_none()
        && team_fields::problem(ticket).is_none()
}

pub(super) fn is_member(task: &Task) -> bool {
    let ticket = task.ticket_snapshot.as_deref().unwrap_or_default();
    !values(ticket, IN_TEAM).is_empty()
}

pub(crate) fn known_team(placeholder: &Task) -> Option<Team> {
    read(placeholder.ticket_snapshot.as_deref()?).ok().flatten()
}

pub(super) fn team_of(placeholder: &Task) -> Result<Option<Team>> {
    read(placeholder.ticket_snapshot.as_deref().unwrap_or_default())
        .map_err(|problem| anyhow!("{}: {problem}", placeholder.short()))
}

fn members_of(conn: &Connection, team: &Task) -> Result<Vec<Task>> {
    let name = format!("`{}`", team.short());
    let mut members = tasks::of_run(conn, &team.run_id)?;
    members.retain(|t| {
        let ticket = t.ticket_snapshot.as_deref().unwrap_or_default();
        values(ticket, IN_TEAM).contains(&name)
    });
    Ok(members)
}

pub(super) fn member(value: &str) -> Read<Member> {
    let mut parts = value.split('·').map(str::trim);
    let (count, persona) = parts
        .next()
        .and_then(|head| head.split_once(" x "))
        .and_then(|(count, persona)| range(count).zip(one_ticked(persona)))
        .ok_or_else(|| not_a_member(value))?;
    let mut member = Member {
        count,
        persona,
        choice: RunChoice::default(),
        skills: Vec::new(),
    };
    for part in parts {
        member
            .read_part(part)
            .map_err(|why| format!("Member {value}: {why}"))?;
    }
    Ok(member)
}

fn not_a_member(value: &str) -> String {
    format!(
        "Member {value} is not of the form 2 to 6 x `<teammate>` · harness `<harness>` model `<model>` effort `<effort>` · **Approved:** `<model>` · skills `<id>`, `<id>`; only the number and the teammate are needed"
    )
}

impl fmt::Display for Member {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} x `{}`", self.count_text(), self.persona)?;
        if !self.choice.is_default() {
            write!(f, " ·{}", seat_text(&self.choice))?;
        }
        if let Some(model) = self.choice.model.iter().find(|_| self.choice.is_approved) {
            write!(f, " · **Approved:** `{model}`")?;
        }
        if !self.skills.is_empty() {
            let skills: Vec<String> = self.skills.iter().map(|s| format!("`{s}`")).collect();
            write!(f, " · skills {}", skills.join(", "))?;
        }
        Ok(())
    }
}

impl Member {
    pub(super) fn is_a_range(&self) -> bool {
        self.count.start() != self.count.end()
    }

    pub(super) fn count_text(&self) -> String {
        match self.is_a_range() {
            true => format!("{} to {}", self.count.start(), self.count.end()),
            false => self.count.start().to_string(),
        }
    }

    fn read_part(&mut self, part: &str) -> Read<()> {
        if let Some(list) = part.strip_prefix("skills") {
            self.skills = ticked(list).ok_or("write skills `<id>`, `<id>`")?;
        } else if let Some(model) = part.strip_prefix("**Approved:**") {
            let model = one_ticked(model);
            if model.is_none() || self.choice.model != model {
                return Err("Approved names 1 model, the one of this line".into());
            }
            self.choice.is_approved = true;
        } else if self.choice.is_default() {
            self.choice = parse_seat(part)?;
        } else {
            return Err(format!(
                "'{part}' is a second choice of a harness and a model"
            ));
        }
        Ok(())
    }
}

fn range(text: &str) -> Option<RangeInclusive<usize>> {
    let number = |n: &str| n.trim().parse::<usize>().ok().filter(|n| *n > 0);
    let (low, high) = match text.split_once(" to ") {
        Some((low, high)) => (number(low)?, number(high)?),
        None => (number(text)?, number(text)?),
    };
    (low <= high).then_some(low..=high)
}

fn ticked(list: &str) -> Option<Vec<String>> {
    list.split(',').map(one_ticked).collect()
}

fn one_ticked(text: &str) -> Option<String> {
    let inside = text.trim().strip_prefix('`')?.strip_suffix('`')?.trim();
    (!inside.is_empty() && !inside.contains('`')).then(|| inside.to_string())
}

pub(super) fn way(value: &str) -> Read<(Way, Option<usize>)> {
    let wrong = || {
        format!(
            "Teamwork {value} is not split, same or together, with an optional · at least <number>"
        )
    };
    let mut parts = value.split('·').map(str::trim);
    let way = match parts.next() {
        Some("split") => Way::Split,
        Some("same") => Way::Same,
        Some("together") => Way::Together,
        _ => return Err(wrong()),
    };
    let at_least = match parts.next() {
        None => None,
        Some(rest) => {
            let number = rest.strip_prefix("at least ").and_then(|n| n.parse().ok());
            Some(number.filter(|n| *n > 0).ok_or_else(wrong)?)
        }
    };
    match parts.next() {
        None => Ok((way, at_least)),
        Some(_) => Err(wrong()),
    }
}

impl Way {
    fn word(self) -> &'static str {
        match self {
            Way::Split => "split",
            Way::Same => "same",
            Way::Together => "together",
        }
    }
}

impl Team {
    pub fn lines(&self) -> Vec<String> {
        let members = self.members.iter().map(|m| format!("**{MEMBER}:** {m}"));
        let at_least = self
            .at_least
            .map_or(String::new(), |least| format!(" · at least {least}"));
        members
            .chain([format!("**{TEAMWORK}:** {}{at_least}", self.way.word())])
            .collect()
    }

    pub fn personas(&self) -> Vec<String> {
        self.members.iter().map(|m| m.persona.clone()).collect()
    }

    fn fewest(&self) -> usize {
        self.members.iter().map(|m| m.count.start()).sum()
    }

    pub(crate) fn most(&self) -> usize {
        self.members.iter().map(|m| m.count.end()).sum()
    }

    fn problem(&self) -> Option<String> {
        let twice = self.members.iter().enumerate().find(|(at, member)| {
            self.members[..*at]
                .iter()
                .any(|m| m.persona == member.persona)
        });
        if let Some((_, member)) = twice {
            return Some(format!(
                "2 Member lines name {}; write 1 line for each teammate",
                member.persona
            ));
        }
        if self.most() > MOST_MEMBERS {
            return Some(format!(
                "the team can have {} members; a team has at most {MOST_MEMBERS}",
                self.most()
            ));
        }
        let wanted = self.at_least?;
        (wanted > self.fewest()).then(|| {
            format!(
                "Teamwork waits for at least {wanted} members, but the team can have only {}",
                self.fewest()
            )
        })
    }

    pub(super) fn count_problems(&self, primaries: &[&str]) -> Vec<String> {
        self.members
            .iter()
            .filter_map(|member| {
                let planned = primaries.iter().filter(|p| **p == member.persona).count();
                (!member.count.contains(&planned)).then(|| {
                    format!(
                        "the map has {planned} x {}, and the team takes {}",
                        member.persona,
                        member.count_text()
                    )
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ticket(fields: &str) -> String {
        format!("# 04: Build\n\n<!-- horch-ticket: 1 -->\n{fields}\n\nBuild it.\n**Member:** 9 x `body`\n")
    }

    fn refusal(fields: &str) -> String {
        read(&ticket(fields)).unwrap_err()
    }

    #[test]
    fn a_team_reads_its_kinds_its_way_and_its_smallest_result() {
        let fields = "**Member:** 2 to 6 x `researcher` · skills `tdd`, `research`\n**Member:** 1 x `opus`\n**Teamwork:** together · at least 2";
        let team = read(&ticket(fields)).unwrap().unwrap();
        let researcher = Member {
            count: 2..=6,
            persona: "researcher".into(),
            choice: RunChoice::default(),
            skills: vec!["tdd".into(), "research".into()],
        };
        let opus = Member {
            count: 1..=1,
            persona: "opus".into(),
            choice: RunChoice::default(),
            skills: Vec::new(),
        };
        assert_eq!(team.members, [researcher, opus]);
        assert_eq!((team.way, team.at_least), (Way::Together, Some(2)));
    }

    #[test]
    fn the_lines_of_a_team_read_back_as_the_same_team() {
        let fields = "**Member:** 2 to 6 x `researcher` · skills `tdd`, `research`\n**Member:** 1 x `opus` · harness `codex` model `gpt-6` effort `high` · **Approved:** `gpt-6`\n**Teamwork:** together · at least 2";
        let team = read(&ticket(fields)).unwrap().unwrap();
        assert!(team.members[1].choice.is_approved);
        assert_eq!(team.lines().join("\n"), fields);
    }

    #[test]
    fn a_team_without_teamwork_splits_the_goal_and_waits_for_all() {
        let team = read(&ticket("**Member:** 3 x `opus`")).unwrap().unwrap();
        assert_eq!((team.way, team.at_least), (Way::Split, None));
        assert_eq!(read(&ticket("**Team:** `opus`")), Ok(None));
    }

    #[test]
    fn a_wrong_line_is_refused_with_its_repair() {
        for (fields, part) in [
            ("**Member:** `opus`", "2 to 6 x `<teammate>`"),
            ("**Member:** 0 x `opus`", "2 to 6 x"),
            ("**Member:** 4 to 2 x `opus`", "2 to 6 x"),
            (
                "**Member:** 2 x `opus` · tools `a`",
                "harness, model or effort",
            ),
            ("**Member:** 2 x `opus` · skills a", "skills `<id>`"),
            (
                "**Member:** 2 x `a`\n**Member:** 3 x `a`",
                "1 line for each",
            ),
            ("**Member:** 13 x `opus`", "at most 12"),
            (
                "**Member:** 6 x `a`\n**Member:** 2 to 7 x `b`",
                "13 members",
            ),
            ("**Teamwork:** split", "needs a Member line"),
            (
                "**Member:** 2 x `a`\n**Teamwork:** race",
                "split, same or together",
            ),
            (
                "**Member:** 2 x `a`\n**Teamwork:** split · 2",
                "at least <number>",
            ),
            (
                "**Member:** 2 to 6 x `a`\n**Teamwork:** split · at least 3",
                "only 2",
            ),
        ] {
            let refused = refusal(fields);
            assert!(refused.contains(part), "{fields}: {refused}");
        }
    }
}
