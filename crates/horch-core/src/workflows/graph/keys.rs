use serde::{Deserialize, Serialize};

use super::{text_problem, MAX_INSTRUCTIONS, MAX_PART, MAX_SKILLS};
use crate::routing::runs_on::RunChoice;
use crate::taskledger::teams::{Way, MOST_MEMBERS};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Seat {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub approved: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Fallback {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teammate: Option<String>,
    #[serde(skip_serializing_if = "Seat::is_default")]
    pub runs_on: Seat,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub prompt: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamNode {
    pub goal: String,
    pub members: Vec<TeamMember>,
    pub way: Way,
    pub planner: Planner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combine: Option<Helper>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamMember {
    pub teammate: String,
    pub count: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Seat::is_default")]
    pub runs_on: Seat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "lowercase", deny_unknown_fields)]
pub enum Planner {
    Orchestrator {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        prompt: String,
    },
    Nobody {},
    Lead(Box<Helper>),
}

impl Default for Planner {
    fn default() -> Planner {
        Planner::Nobody {}
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Helper {
    pub teammate: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Seat::is_default")]
    pub runs_on: Seat,
    #[serde(default, skip_serializing_if = "Fallback::is_default")]
    pub fallback: Fallback,
}

impl Seat {
    pub(super) fn is_default(&self) -> bool {
        *self == Seat::default()
    }

    pub(super) fn choice(&self) -> Result<RunChoice, String> {
        Ok(RunChoice {
            harness: self.harness.as_deref().map(str::parse).transpose()?,
            model: self.model.clone(),
            effort: self.effort.clone(),
            is_approved: self.approved,
        })
    }

    pub(super) fn unknown_harness(&self) -> Option<String> {
        self.choice().err()
    }

    pub(super) fn form(&self) -> Vec<String> {
        let parts = [
            ("harness", &self.harness),
            ("model", &self.model),
            ("effort", &self.effort),
        ];
        let named = parts
            .into_iter()
            .filter_map(|(what, value)| Some((what, value.as_ref()?)));
        let mut texts: Vec<String> = named
            .filter_map(|(what, value)| word_problem(what, value))
            .collect();
        if self.approved && self.model.is_none() {
            texts.push(
                "approved is true and there is no model: name the model that is approved".into(),
            );
        }
        texts
    }
}

impl Fallback {
    pub(super) fn is_default(&self) -> bool {
        *self == Fallback::default()
    }

    pub(super) fn form(&self) -> Vec<String> {
        let teammate = self.teammate.iter();
        let mut texts: Vec<String> = teammate
            .filter_map(|name| word_problem("name of the fallback", name))
            .collect();
        texts.extend(self.runs_on.form());
        texts
    }
}

impl Decision {
    pub(super) fn form(&self) -> Vec<String> {
        prose_problem("prompt", &self.prompt).into_iter().collect()
    }
}

impl TeamNode {
    pub(super) fn helpers(&self) -> impl Iterator<Item = &Helper> {
        let lead = match &self.planner {
            Planner::Lead(lead) => Some(lead.as_ref()),
            Planner::Orchestrator { .. } | Planner::Nobody {} => None,
        };
        lead.into_iter().chain(&self.combine)
    }

    pub(super) fn helpers_mut(&mut self) -> impl Iterator<Item = &mut Helper> {
        let lead = match &mut self.planner {
            Planner::Lead(lead) => Some(lead.as_mut()),
            Planner::Orchestrator { .. } | Planner::Nobody {} => None,
        };
        lead.into_iter().chain(&mut self.combine)
    }

    pub fn is_reports_only(&self) -> bool {
        self.planner == Planner::Nobody {}
    }

    pub(super) fn form(&self) -> Vec<String> {
        let mut texts: Vec<String> = prose_problem("goal", &self.goal).into_iter().collect();
        if let Planner::Orchestrator { prompt } = &self.planner {
            texts.extend(prose_problem("prompt", prompt));
        }
        let kinds = self.members.len();
        if kinds > MOST_MEMBERS {
            texts.push(format!(
                "the team has {kinds} kinds of members; the limit is {MOST_MEMBERS}"
            ));
        }
        for member in &self.members {
            texts.extend(word_problem("name of a member", &member.teammate));
            texts.extend(skills_form(&member.skills));
            texts.extend(member.runs_on.form());
        }
        texts.extend(self.helpers().flat_map(Helper::form));
        texts
    }
}

impl Helper {
    fn form(&self) -> Vec<String> {
        let mut texts: Vec<String> = word_problem("name of a teammate", &self.teammate)
            .into_iter()
            .chain(skills_form(&self.skills))
            .chain(prose_problem(
                "text of the instructions",
                &self.instructions,
            ))
            .collect();
        texts.extend(self.runs_on.form());
        texts.extend(self.fallback.form());
        texts
    }
}

fn skills_form(skills: &[String]) -> Vec<String> {
    let count = skills.len();
    let too_many =
        (count > MAX_SKILLS).then(|| format!("it has {count} skills; the limit is {MAX_SKILLS}"));
    let names = skills.iter();
    names
        .filter_map(|skill| word_problem("name of a skill", skill))
        .chain(too_many)
        .collect()
}

pub(super) fn prose_problem(what: &str, text: &str) -> Option<String> {
    text_problem(what, text, MAX_INSTRUCTIONS, &['\n', '\t'])
}

fn word_problem(what: &str, text: &str) -> Option<String> {
    let breaks_the_ticket = |c: char| c.is_whitespace() || c == '`';
    text_problem(what, text, MAX_PART, &[]).or_else(|| {
        text.contains(breaks_the_ticket)
            .then(|| format!("the {what} has a space or a backtick"))
    })
}
