use serde::{Deserialize, Serialize};

use crate::roster::teammate::SkillLinkClass;

pub const SCHEMA_VERSION: u32 = 1;

pub const LOGIC_FILE: &str = "graph/logic.yaml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogicGraph {
    pub schema_version: u32,
    pub skill: String,
    pub source_digest: String,
    pub kind: SkillKind,
    pub intent: String,
    pub triggers: Vec<Trigger>,
    #[serde(default)]
    pub skill_links: Vec<SkillEdge>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub topics: Vec<Topic>,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

impl LogicGraph {
    pub fn steps(&self) -> impl Iterator<Item = &Step> {
        self.scenes.iter().flat_map(|s| s.steps.iter())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillKind {
    Procedure,
    Workflow,
    Reference,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub phrase: String,
    pub when: String,
    pub depth: u32,
    pub source: SourceRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
}

impl SourceRef {
    pub fn sections(&self) -> &[String] {
        match &self.section {
            None => &[],
            Some(Section::One(name)) => std::slice::from_ref(name),
            Some(Section::Many(names)) => names,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Section {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillEdge {
    #[serde(rename = "type")]
    pub edge_type: SkillEdgeType,
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<LinkClass>,
    #[serde(default)]
    pub when: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillEdgeType {
    DependsOn,
    Specializes,
    ComposesWith,
    SimilarTo,
    ConflictsWith,
}

impl SkillEdgeType {
    pub fn default_class(self) -> LinkClass {
        match self {
            SkillEdgeType::DependsOn | SkillEdgeType::ConflictsWith => LinkClass::Gating,
            SkillEdgeType::Specializes | SkillEdgeType::ComposesWith | SkillEdgeType::SimilarTo => {
                LinkClass::Informational
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkClass {
    Gating,
    Informational,
}

impl From<SkillLinkClass> for LinkClass {
    fn from(class: SkillLinkClass) -> Self {
        match class {
            SkillLinkClass::Gating => LinkClass::Gating,
            SkillLinkClass::Informational => LinkClass::Informational,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub id: String,
    #[serde(rename = "type")]
    pub scene_type: SceneType,
    pub goal: String,
    #[serde(default)]
    pub entry_conditions: Vec<String>,
    #[serde(default)]
    pub exit_conditions: Vec<String>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SceneType {
    Prepare,
    Acquire,
    Reason,
    Act,
    Verify,
    Recover,
    Finalize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub when: String,
    #[serde(rename = "do")]
    pub action: String,
    pub check: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub report_skip_reason: bool,
    pub source: SourceRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Topic {
    pub id: String,
    pub title: String,
    pub triggers: Vec<String>,
    pub summary: String,
    pub source: SourceRef,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub code: FindingCode,
    pub severity: Severity,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCode {
    MissingVerify,
    MissingFinalize,
    UntriggeredStep,
    DeadSkillRef,
    DeadCommandRef,
    NearDuplicate,
    UnannouncedBranch,
    Conflict,
    Other,
}

impl FindingCode {
    pub fn as_str(self) -> &'static str {
        match self {
            FindingCode::MissingVerify => "missing_verify",
            FindingCode::MissingFinalize => "missing_finalize",
            FindingCode::UntriggeredStep => "untriggered_step",
            FindingCode::DeadSkillRef => "dead_skill_ref",
            FindingCode::DeadCommandRef => "dead_command_ref",
            FindingCode::NearDuplicate => "near_duplicate",
            FindingCode::UnannouncedBranch => "unannounced_branch",
            FindingCode::Conflict => "conflict",
            FindingCode::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    High,
    Medium,
    Low,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        }
    }
}

pub fn teammate_node(name: &str) -> String {
    format!("teammate:{name}")
}

pub fn skill_node(id: &str) -> String {
    format!("skill:{id}")
}

pub fn part_node(skill: &str, part: &str) -> String {
    format!("skill:{skill}#{part}")
}

pub fn is_kebab_id(id: &str) -> bool {
    id.split('-').all(|part| {
        !part.is_empty() && part.bytes().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9'))
    })
}
