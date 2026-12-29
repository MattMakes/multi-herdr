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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<Category>,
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

    pub fn category(&self) -> Category {
        self.category.unwrap_or(Category::General)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Godot,
    Unreal,
    Blender,
    Apple,
    Video,
    Ddd,
    Rust,
    Backend,
    Web,
    Design,
    Art,
    GameDesign,
    Audio,
    Product,
    Fleet,
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCategory(pub String);

impl std::fmt::Display for UnknownCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let words: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
        write!(
            f,
            "'{}' is not a category; expected one of: {}",
            self.0,
            words.join(", ")
        )
    }
}

impl std::error::Error for UnknownCategory {}

impl Category {
    pub const ALL: [Category; 16] = [
        Category::Godot,
        Category::Unreal,
        Category::Blender,
        Category::Apple,
        Category::Video,
        Category::Ddd,
        Category::Rust,
        Category::Backend,
        Category::Web,
        Category::Design,
        Category::Art,
        Category::GameDesign,
        Category::Audio,
        Category::Product,
        Category::Fleet,
        Category::General,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Godot => "godot",
            Category::Unreal => "unreal",
            Category::Blender => "blender",
            Category::Apple => "apple",
            Category::Video => "video",
            Category::Ddd => "ddd",
            Category::Rust => "rust",
            Category::Backend => "backend",
            Category::Web => "web",
            Category::Design => "design",
            Category::Art => "art",
            Category::GameDesign => "game-design",
            Category::Audio => "audio",
            Category::Product => "product",
            Category::Fleet => "fleet",
            Category::General => "general",
        }
    }

    pub fn parse(text: &str) -> Result<Category, UnknownCategory> {
        Category::ALL
            .into_iter()
            .find(|c| c.as_str() == text)
            .ok_or_else(|| UnknownCategory(text.to_owned()))
    }

    pub fn check(column: &str) -> String {
        let words: Vec<String> = Category::ALL
            .iter()
            .map(|c| format!("'{}'", c.as_str()))
            .collect();
        format!("CHECK ({column} IN ({}))", words.join(", "))
    }
}

impl std::fmt::Display for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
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

#[cfg(test)]
mod tests {
    use super::*;
    use horch_marketplace::yaml;

    const WORDS: [&str; 16] = [
        "godot",
        "unreal",
        "blender",
        "apple",
        "video",
        "ddd",
        "rust",
        "backend",
        "web",
        "design",
        "art",
        "game-design",
        "audio",
        "product",
        "fleet",
        "general",
    ];

    fn graph_with(category: Option<&str>) -> String {
        let line = category.map_or(String::new(), |c| format!("category: {c}\n"));
        format!(
            "schema_version: 1\nskill: a\nsource_digest: x\nkind: procedure\nintent: i\n{line}triggers: []\n"
        )
    }

    #[test]
    fn fu_b01_every_category_word_parses_and_round_trips() {
        let words: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(words, WORDS);
        for word in WORDS {
            let parsed = Category::parse(word).unwrap();
            assert_eq!(parsed.as_str(), word);
            let logic: LogicGraph = yaml::from_str(&graph_with(Some(word))).unwrap();
            assert_eq!(logic.category, Some(parsed), "{word}");
            let yaml: Category = yaml::from_str(word).unwrap();
            assert_eq!(yaml, parsed);
        }
    }

    #[test]
    fn fu_b02_an_unknown_category_fails_and_an_omitted_one_reads_as_general() {
        assert!(yaml::from_str::<LogicGraph>(&graph_with(Some("cooking"))).is_err());
        assert!(yaml::from_str::<LogicGraph>(&graph_with(Some("Rust"))).is_err());
        let missing = yaml::from_str::<LogicGraph>(&graph_with(None)).unwrap();
        assert_eq!(missing.category, None);
        assert_eq!(missing.category(), Category::General);
        assert!(!serde_saphyr::to_string(&missing)
            .unwrap()
            .contains("category"));
        let err = Category::parse("cooking").unwrap_err();
        assert_eq!(err, UnknownCategory("cooking".into()));
        assert!(err.to_string().contains("game-design"), "{err}");
    }

    #[test]
    fn fu_b01_check_lists_every_category_word() {
        let quoted: Vec<String> = WORDS.iter().map(|w| format!("'{w}'")).collect();
        assert_eq!(
            Category::check("category"),
            format!("CHECK (category IN ({}))", quoted.join(", "))
        );
    }
}
