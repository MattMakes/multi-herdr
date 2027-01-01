use serde::{Deserialize, Serialize};

use super::keys::prose_problem;
use super::{text_problem, Decision, Fallback, Helper, Seat, TeamNode, MAX_PART, MAX_SKILLS};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Keys", into = "Keys")]
pub struct Node {
    pub id: String,
    pub phase: Option<String>,
    pub skill: String,
    pub skills: Vec<String>,
    pub teammate: String,
    pub instructions: String,
    pub runs_on: Seat,
    pub fallback: Fallback,
    pub orchestrator: Option<Decision>,
    pub team: Option<TeamNode>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Keys {
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    phase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skill: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    teammate: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    instructions: String,
    #[serde(default, skip_serializing_if = "Seat::is_default")]
    runs_on: Seat,
    #[serde(default, skip_serializing_if = "Fallback::is_default")]
    fallback: Fallback,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    orchestrator: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team: Option<TeamNode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
}

impl TryFrom<Keys> for Node {
    type Error = String;

    fn try_from(keys: Keys) -> Result<Node, String> {
        let is_a_step = keys.orchestrator.is_none() && keys.team.is_none();
        let of_a_step = |name: &str, value: Option<String>| match value {
            None if is_a_step => Err(format!("missing field `{name}`")),
            value => Ok(value.unwrap_or_default()),
        };
        Ok(Node {
            skill: of_a_step("skill", keys.skill)?,
            teammate: of_a_step("teammate", keys.teammate)?,
            id: keys.id,
            phase: keys.phase,
            skills: keys.skills,
            instructions: keys.instructions,
            runs_on: keys.runs_on,
            fallback: keys.fallback,
            orchestrator: keys.orchestrator,
            team: keys.team,
            x: keys.x,
            y: keys.y,
        })
    }
}

impl From<Node> for Keys {
    fn from(node: Node) -> Keys {
        let is_a_step = node.is_a_step();
        let of_a_step = |value: String| (is_a_step || !value.is_empty()).then_some(value);
        Keys {
            id: node.id,
            phase: node.phase,
            skill: of_a_step(node.skill),
            skills: node.skills,
            teammate: of_a_step(node.teammate),
            instructions: node.instructions,
            runs_on: node.runs_on,
            fallback: node.fallback,
            orchestrator: node.orchestrator,
            team: node.team,
            x: node.x,
            y: node.y,
        }
    }
}

impl Node {
    fn is_a_step(&self) -> bool {
        self.orchestrator.is_none() && self.team.is_none()
    }

    pub fn all_skills(&self) -> Vec<String> {
        if let Some(team) = &self.team {
            let members = team.members.iter().flat_map(|member| &member.skills);
            let helpers = team.helpers().flat_map(|helper| &helper.skills);
            return members.chain(helpers).cloned().collect();
        }
        match self.skills.is_empty() {
            true if self.orchestrator.is_some() => Vec::new(),
            true => vec![self.skill.clone()],
            false => self.skills.clone(),
        }
    }

    pub fn all_teammates(&self) -> Vec<String> {
        let with_fallback = |first: &String, second: &Fallback| {
            std::iter::once(first.clone()).chain(second.teammate.clone())
        };
        if let Some(team) = &self.team {
            let members = team.members.iter().map(|member| member.teammate.clone());
            let of_helper = |helper: &Helper| {
                with_fallback(&helper.teammate, &helper.fallback).collect::<Vec<_>>()
            };
            return members.chain(team.helpers().flat_map(of_helper)).collect();
        }
        match self.orchestrator {
            Some(_) => Vec::new(),
            None => with_fallback(&self.teammate, &self.fallback).collect(),
        }
    }

    pub(super) fn form(&self) -> Vec<String> {
        let mut texts = match (&self.orchestrator, &self.team) {
            (Some(_), Some(_)) => {
                vec!["it is an orchestrator step and a team: keep 1 of them".to_string()]
            }
            (Some(step), None) => {
                [self.keys_of_a_step("an orchestrator step"), step.form()].concat()
            }
            (None, Some(team)) => [self.keys_of_a_step("a team"), team.form()].concat(),
            (None, None) => self.form_of_a_step(),
        };
        if self.x.is_some() != self.y.is_some() {
            texts.push("it has only 1 of x and y: give both or none".into());
        }
        texts
    }

    fn keys_of_a_step(&self, kind: &str) -> Vec<String> {
        [
            ("phase", self.phase.is_some()),
            ("skill", !self.skill.is_empty()),
            ("skills", !self.skills.is_empty()),
            ("teammate", !self.teammate.is_empty()),
            ("instructions", !self.instructions.is_empty()),
            ("runs_on", !self.runs_on.is_default()),
            ("fallback", !self.fallback.is_default()),
        ]
        .into_iter()
        .filter(|(_, is_there)| *is_there)
        .map(|(key, _)| format!("it is {kind}, so it has no {key}: remove {key}"))
        .collect()
    }

    fn form_of_a_step(&self) -> Vec<String> {
        let parts = self.skills.iter().map(|skill| ("name of a skill", skill));
        let mut texts: Vec<String> = [("skill", &self.skill), ("teammate", &self.teammate)]
            .into_iter()
            .chain(self.phase.iter().map(|phase| ("phase", phase)))
            .chain(parts)
            .filter_map(|(what, text)| text_problem(what, text, MAX_PART, &[]))
            .chain(prose_problem(
                "text of the instructions",
                &self.instructions,
            ))
            .collect();
        if self.skills.len() > MAX_SKILLS {
            let count = self.skills.len();
            texts.push(format!("it has {count} skills; the limit is {MAX_SKILLS}"));
        }
        let mut first = self.skills.first().into_iter();
        if first.any(|first| *first != self.skill) {
            texts
                .push("skill is not the first item of skills: write the same skill in both".into());
        }
        texts.extend(self.runs_on.form());
        texts.extend(self.fallback.form());
        texts
    }
}
