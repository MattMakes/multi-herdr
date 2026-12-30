use std::collections::BTreeMap;
use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use super::work::Work;
use crate::roster::hooks::HookMap;
use crate::taskledger::map::runs_on::RunsOn;

pub const FORMAT_VERSION: u32 = 1;
pub const DEMO_STEP: &str = "demo";
pub const REPO_CHECK: &str = "{repo_check}";
pub const PRIVATE_QUESTION: &str = "private";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workflow {
    pub version: u32,
    pub id: String,
    pub title: String,
    pub category: String,
    pub intent: String,
    pub triggers: Vec<String>,
    #[serde(default)]
    pub not_for: Vec<NotFor>,
    pub toolchain: Vec<String>,
    pub web: Web,
    #[serde(default)]
    pub not_fired: bool,
    #[serde(default)]
    pub hooks: HookMap,
    pub questions: Vec<Question>,
    #[serde(default)]
    pub checks: BTreeMap<String, String>,
    pub phases: Vec<Phase>,
    #[serde(default)]
    pub final_review: Option<String>,
    pub deliverables: Vec<String>,
    #[serde(rename = "final")]
    pub final_steps: Vec<FinalRef>,
    pub fire: Fire,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotFor {
    pub case: String,
    #[serde(rename = "use")]
    pub instead: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Web {
    Always(bool),
    When(WebCondition),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebCondition {
    pub when: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionType {
    Choice,
    YesNo,
    Text,
    Number,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub ask: String,
    #[serde(rename = "type")]
    pub kind: QuestionType,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Scalar>,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub informs: Vec<String>,
}

impl Question {
    pub fn choices(&self) -> Vec<&str> {
        match self.kind {
            QuestionType::Choice => self.options.iter().map(String::as_str).collect(),
            QuestionType::YesNo => vec!["yes", "no"],
            QuestionType::Text | QuestionType::Number => Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edits {
    Artifact,
    Scope,
    Map,
}

impl Edits {
    pub fn changes_the_product(self) -> bool {
        matches!(self, Edits::Scope | Edits::Map)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Review {
    None,
    Light,
    Full,
}

impl Review {
    pub fn as_str(self) -> &'static str {
        match self {
            Review::None => "none",
            Review::Light => "light",
            Review::Full => "full",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Teammates {
    pub primary: String,
    pub fallback: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanOut {
    pub map: String,
    #[serde(default)]
    pub team: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewLoop {
    pub fix: Vec<String>,
    #[serde(default)]
    pub max_rounds: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    #[serde(default)]
    pub ask: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_s: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub id: String,
    pub title: String,
    pub category: String,
    pub teammate: Teammates,
    pub skills: Vec<String>,
    #[serde(default)]
    pub after: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    pub inputs: Vec<String>,
    #[serde(default, deserialize_with = "one_or_many")]
    pub artifact: Vec<String>,
    pub edits: Edits,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fan_out: Option<FanOut>,
    pub checks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviewers: Vec<String>,
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub review_loop: Option<ReviewLoop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, skip_serializing_if = "HookMap::is_empty")]
    pub hooks: HookMap,
    pub goal: String,
    pub rule: String,
    pub done_when: String,
    #[serde(skip)]
    pub runs_on: RunsOn,
    #[serde(skip)]
    pub work: Work,
    #[serde(skip)]
    pub node: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "FinalRefForm")]
pub struct FinalRef {
    pub step: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum FinalRefForm {
    Id(String),
    Conditional(ConditionalStep),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConditionalStep {
    step: String,
    when: String,
}

impl From<FinalRefForm> for FinalRef {
    fn from(form: FinalRefForm) -> Self {
        match form {
            FinalRefForm::Id(step) => FinalRef { step, when: None },
            FinalRefForm::Conditional(ConditionalStep { step, when }) => FinalRef {
                step,
                when: Some(when),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DemoAnswer {
    Yes,
    No,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fire {
    pub fixture: String,
    pub request: String,
    pub answers: BTreeMap<String, Scalar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demo: Option<DemoAnswer>,
}

pub type FinalSteps = BTreeMap<String, FinalStep>;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "FinalStepForm")]
pub enum FinalStep {
    Ticket(Box<FinalTicket>),
    Orchestrator { title: String, goal: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalTicket {
    pub toolchain: Vec<String>,
    pub reads_reviews: bool,
    pub phase: Phase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum RunsAs {
    Ticket,
    Orchestrator,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FinalStepForm {
    title: String,
    goal: String,
    #[serde(default)]
    runs_as: Option<RunsAs>,
    #[serde(default)]
    teammate: Option<Teammates>,
    skills: Vec<String>,
    #[serde(default)]
    toolchain: Vec<String>,
    #[serde(default)]
    reads_reviews: bool,
    #[serde(default, deserialize_with = "one_or_many")]
    artifact: Vec<String>,
    #[serde(default)]
    edits: Option<Edits>,
    #[serde(default)]
    checks: Vec<String>,
    #[serde(default)]
    review: Option<Review>,
    #[serde(default)]
    gate: Option<Gate>,
    #[serde(default)]
    rule: Option<String>,
    #[serde(default)]
    done_when: Option<String>,
}

impl TryFrom<FinalStepForm> for FinalStep {
    type Error = String;

    fn try_from(form: FinalStepForm) -> Result<Self, Self::Error> {
        if form.runs_as == Some(RunsAs::Orchestrator) {
            return Ok(FinalStep::Orchestrator {
                title: form.title,
                goal: form.goal,
            });
        }
        let missing = |key: &str| format!("the step '{}' has no {key}", form.title);
        Ok(FinalStep::Ticket(Box::new(FinalTicket {
            toolchain: form.toolchain,
            reads_reviews: form.reads_reviews,
            phase: Phase {
                id: String::new(),
                category: String::new(),
                teammate: form.teammate.ok_or_else(|| missing("teammate"))?,
                skills: form.skills,
                after: Vec::new(),
                when: None,
                inputs: Vec::new(),
                artifact: form.artifact,
                edits: form.edits.ok_or_else(|| missing("edits"))?,
                fan_out: None,
                checks: form.checks,
                review: form.review,
                reviewers: Vec::new(),
                review_loop: None,
                gate: form.gate,
                hooks: HookMap::default(),
                goal: form.goal,
                rule: form.rule.ok_or_else(|| missing("rule"))?,
                done_when: form.done_when.ok_or_else(|| missing("done_when"))?,
                title: form.title,
                runs_on: RunsOn::default(),
                work: Work::Step,
                node: None,
            },
        })))
    }
}

fn one_or_many<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Form::deserialize(from)? {
        Form::One(path) => vec![path],
        Form::Many(paths) => paths,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Scalar(pub String);

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_any(ScalarVisitor)
    }
}

struct ScalarVisitor;

impl Visitor<'_> for ScalarVisitor {
    type Value = Scalar;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text or a number")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Scalar, E> {
        Ok(Scalar(value.to_string()))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Scalar, E> {
        Ok(Scalar(value.to_string()))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Scalar, E> {
        Ok(Scalar(value.to_string()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Scalar, E> {
        Ok(Scalar(value.to_string()))
    }
}
