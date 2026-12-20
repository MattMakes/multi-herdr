use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{PermissionMode, Phase, Requirement};
use crate::harness::HarnessKind;
use crate::skill_graph::Category;

pub(crate) const ORCHESTRATOR_TIERS: [(&str, &str); 2] =
    [("fable", "opus"), ("astra", "codex-sol")];

pub(crate) const TOP_TIER_SEATS: [(&str, &str); 3] = [
    ("fable-creative", "fable"),
    ("astra-creative", "astra"),
    ("game-design-juicer", "fable"),
];

pub(crate) const SEATS_WITH_FALLBACKS: [&str; 1] = ["game-design-juicer"];

pub(crate) const FLEET_ORCHESTRATORS: [&str; 2] = ["orchestrator", "orchestrator-codex"];

pub(crate) const ORCHESTRATOR_ONLY_SKILLS: [&str; 3] =
    ["orchestrate", "skill-creator", "ddd-orchestrate"];

pub(crate) const ORCHESTRATOR_DENIED_TOOLS: [&str; 2] = ["Agent", "RemoteTrigger"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelSource {
    Teammate,
    Operator,
}

pub fn reserved_tier(model: &str) -> Option<(&'static str, &'static str)> {
    model
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|segment| {
            ORCHESTRATOR_TIERS
                .into_iter()
                .find(|(tier, _)| segment.eq_ignore_ascii_case(tier))
        })
}

pub(crate) const BRIEF_DESCRIPTION_MAX: usize = 120;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Teammate {
    pub name: String,
    pub brief_description: String,
    #[serde(default)]
    pub generic: bool,
    #[serde(default = "yes")]
    pub offered: bool,
    #[serde(default)]
    pub base: Option<String>,
    pub agent: HarnessKind,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub subagent_model: Option<String>,
    #[serde(default = "yes")]
    pub inherit_plugins: bool,
    #[serde(default)]
    pub plugin_dirs: Vec<String>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub available_skills: Vec<String>,
    #[serde(default)]
    pub operator_skills: Option<OperatorSkills>,
    #[serde(default)]
    pub phase: Option<Phase>,
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    #[serde(default)]
    pub tools: Option<Vec<String>>,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub disallowed_tools: Vec<String>,
    #[serde(default)]
    pub allow_subagents: bool,
    #[serde(default)]
    pub setting_sources: Option<Vec<String>>,
    #[serde(default)]
    pub disable_skills: bool,
    #[serde(default)]
    pub inherit_claudeai_skills: bool,
    #[serde(default)]
    pub disabled_skills: Vec<String>,
    #[serde(default)]
    pub plugin_skills: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub remote_control: bool,
    #[serde(default)]
    pub worker_channel: bool,
    #[serde(default)]
    pub settings: Option<String>,
    #[serde(default)]
    pub sandbox: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    pub horch_access: HorchAccess,
    #[serde(default)]
    pub spawn_only: Vec<String>,
    #[serde(default)]
    pub mcp_servers: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(default)]
    pub mcp_config_files: Vec<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub trains_on_input: bool,
    #[serde(default)]
    pub first_instruction: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offer_when: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skills_when: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub skill_links: BTreeMap<String, SkillLinkSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<Requirement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub harness_defaults: Vec<HarnessDefault>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_window: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_at: Option<u64>,
    #[serde(default)]
    pub creative: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<Category>,
    #[serde(skip)]
    pub persona: String,
}

impl Default for Teammate {
    fn default() -> Self {
        Teammate {
            name: String::new(),
            brief_description: String::new(),
            generic: false,
            offered: true,
            base: None,
            agent: HarnessKind::Claude,
            model: None,
            effort: None,
            subagent_model: None,
            inherit_plugins: true,
            plugin_dirs: Vec::new(),
            skills: Vec::new(),
            available_skills: Vec::new(),
            operator_skills: None,
            phase: None,
            permission_mode: None,
            tools: None,
            allowed_tools: Vec::new(),
            disallowed_tools: Vec::new(),
            allow_subagents: false,
            setting_sources: None,
            disable_skills: false,
            inherit_claudeai_skills: false,
            disabled_skills: Vec::new(),
            plugin_skills: BTreeMap::new(),
            remote_control: false,
            worker_channel: false,
            settings: None,
            sandbox: None,
            horch_access: HorchAccess::Full,
            spawn_only: Vec::new(),
            mcp_servers: None,
            mcp_config_files: Vec::new(),
            args: Vec::new(),
            env: BTreeMap::new(),
            trains_on_input: false,
            first_instruction: None,
            system_prompt: None,
            system_prompt_text: None,
            fallbacks: Vec::new(),
            offer_when: Vec::new(),
            skills_when: BTreeMap::new(),
            skill_links: BTreeMap::new(),
            requires: Vec::new(),
            harness_defaults: Vec::new(),
            compact_window: None,
            compact_at: None,
            creative: false,
            categories: Vec::new(),
            persona: String::new(),
        }
    }
}

impl Teammate {
    pub fn may_spawn(&self, name: &str) -> bool {
        self.spawn_only.is_empty()
            || self
                .spawn_only
                .iter()
                .any(|pattern| super::offer::glob_match(pattern, name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorSkills {
    pub dir: String,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillLinkClass {
    Gating,
    Informational,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "PredicateRepr", into = "PredicateRepr")]
pub enum LinkWhenPredicate {
    FileGlob(String),
    TicketKeyword(String),
    Phase(Phase),
    Event(String),
    Always,
}

const ALWAYS: &str = "always";

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PredicateRepr {
    Word(String),
    Keyed(BTreeMap<String, String>),
}

impl TryFrom<PredicateRepr> for LinkWhenPredicate {
    type Error = String;

    fn try_from(repr: PredicateRepr) -> Result<Self, Self::Error> {
        let known = "file_glob, ticket_keyword, phase, event, always";
        let (key, value) = match repr {
            PredicateRepr::Word(word) if word == ALWAYS => return Ok(LinkWhenPredicate::Always),
            PredicateRepr::Word(word) => {
                return Err(format!("unknown predicate `{word}` ({known})"))
            }
            PredicateRepr::Keyed(map) if map.len() == 1 => map.into_iter().next().unwrap(),
            PredicateRepr::Keyed(map) => {
                let keys: Vec<String> = map.into_keys().collect();
                return Err(format!(
                    "a predicate has exactly 1 key, not [{}]",
                    keys.join(", ")
                ));
            }
        };
        match key.as_str() {
            "file_glob" => Ok(LinkWhenPredicate::FileGlob(value)),
            "ticket_keyword" => Ok(LinkWhenPredicate::TicketKeyword(value)),
            "phase" => value.parse().map(LinkWhenPredicate::Phase),
            "event" => Ok(LinkWhenPredicate::Event(value)),
            _ => Err(format!("unknown predicate `{key}` ({known})")),
        }
    }
}

impl From<LinkWhenPredicate> for PredicateRepr {
    fn from(predicate: LinkWhenPredicate) -> Self {
        let (key, value) = match predicate {
            LinkWhenPredicate::Always => return PredicateRepr::Word(ALWAYS.to_string()),
            LinkWhenPredicate::FileGlob(v) => ("file_glob", v),
            LinkWhenPredicate::TicketKeyword(v) => ("ticket_keyword", v),
            LinkWhenPredicate::Phase(p) => ("phase", p.as_str().to_string()),
            LinkWhenPredicate::Event(v) => ("event", v),
        };
        PredicateRepr::Keyed(BTreeMap::from([(key.to_string(), value)]))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillLinkSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<SkillLinkClass>,
    #[serde(default)]
    pub when: Vec<LinkWhenPredicate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HorchAccess {
    #[default]
    Full,
    Report,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecRule {
    pub pattern: String,
    pub justification: String,
    #[serde(default)]
    pub decision: ExecDecision,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecDecision {
    #[default]
    Allow,
    Forbidden,
}

impl ExecDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            ExecDecision::Allow => "allow",
            ExecDecision::Forbidden => "forbidden",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub skills_instruction: String,
    #[serde(default)]
    pub trains_on_input: String,
    #[serde(default)]
    pub task_fresh: String,
    #[serde(default)]
    pub task_resume: String,
    #[serde(default)]
    pub task_idle: String,
    #[serde(default)]
    pub rules: Vec<ExecRule>,
    #[serde(default)]
    pub defaults: Vec<HarnessDefault>,
    #[serde(default)]
    pub windows: Option<BTreeMap<String, u64>>,
    #[serde(default)]
    pub in_place: Option<Vec<String>>,
    #[serde(default)]
    pub messages: BTreeMap<String, String>,
    #[serde(skip)]
    pub body: String,
}

pub(crate) const HARNESS_DEFAULTS_BASE: &str = "harness-defaults";

pub(crate) const CONTEXT_WINDOWS_BASE: &str = "context-windows";

pub(crate) const CONTEXT_MESSAGES_BASE: &str = "context-messages";

pub(crate) const CONTEXT_MESSAGE_KEYS: [&str; 9] = [
    "request",
    "warning",
    "warning-orchestrator",
    "instructions",
    "instructions-orchestrator",
    "resume",
    "resume-orchestrator",
    "reported",
    "failed",
];

pub(crate) const CONTEXT_MESSAGE_PLACEHOLDERS: [&str; 9] = [
    "role",
    "tokens",
    "threshold",
    "handoff",
    "pre",
    "post",
    "step",
    "reason",
    "log",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HarnessDefault {
    pub harness: HarnessKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_settings: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<String>,
}

impl HarnessDefault {
    pub fn for_harness(
        all: &[HarnessDefault],
        kind: HarnessKind,
    ) -> impl Iterator<Item = &HarnessDefault> {
        all.iter().filter(move |d| d.harness == kind)
    }

    pub(crate) fn matches_base(&self, base: Option<&str>) -> bool {
        self.base.is_none() || self.base.as_deref() == base
    }

    pub fn config_keys(args: &[String]) -> Vec<&str> {
        let mut keys = Vec::new();
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if arg == "-c" {
                if let Some(key) = it.next().and_then(|pair| pair.split_once('=')) {
                    keys.push(key.0.trim());
                }
            }
        }
        keys
    }
}

impl Default for HarnessDefault {
    fn default() -> Self {
        HarnessDefault {
            harness: HarnessKind::Claude,
            base: None,
            env: BTreeMap::new(),
            args: Vec::new(),
            settings: None,
            config: None,
            agent_settings: None,
            force: None,
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    fn every_link_field(tag: &str, on: bool) -> SkillLinkSpec {
        SkillLinkSpec {
            class: Some(if on {
                SkillLinkClass::Gating
            } else {
                SkillLinkClass::Informational
            }),
            when: vec![
                LinkWhenPredicate::FileGlob(format!("{tag}-glob")),
                LinkWhenPredicate::TicketKeyword(format!("{tag}-keyword")),
                LinkWhenPredicate::Phase(Phase::Plan),
                LinkWhenPredicate::Event(format!("{tag}-event")),
                LinkWhenPredicate::Always,
            ],
            body_source: Some(format!("{tag}-body")),
            note: Some(format!("{tag} note")),
        }
    }

    pub(crate) fn every_field(
        tag: &str,
        on: bool,
        agent: HarnessKind,
        model: &str,
        effort: &str,
    ) -> Teammate {
        let one = |what: &str| vec![format!("{tag}-{what}")];
        let map = |what: &str| BTreeMap::from([(format!("{tag}-{what}"), one(what))]);
        let json = |what: &str| {
            serde_json::Map::from_iter([(format!("{tag}-{what}"), serde_json::Value::Bool(on))])
        };
        Teammate {
            name: tag.to_string(),
            brief_description: format!("{tag} description"),
            generic: on,
            offered: !on,
            base: Some(format!("{tag}-base")),
            agent,
            model: Some(model.to_string()),
            effort: Some(effort.to_string()),
            subagent_model: Some(format!("{tag}-subagent")),
            inherit_plugins: !on,
            plugin_dirs: one("plugin-dir"),
            skills: one("skill"),
            available_skills: one("available"),
            operator_skills: Some(OperatorSkills {
                dir: format!("{tag}-operator-dir"),
                names: one("operator"),
            }),
            phase: Some(if on {
                Phase::Research
            } else {
                Phase::Validation
            }),
            permission_mode: Some(if on {
                PermissionMode::Auto
            } else {
                PermissionMode::Manual
            }),
            tools: Some(one("tool")),
            allowed_tools: one("allowed"),
            disallowed_tools: one("disallowed"),
            allow_subagents: on,
            setting_sources: Some(one("source")),
            disable_skills: on,
            inherit_claudeai_skills: on,
            disabled_skills: one("disabled"),
            plugin_skills: map("plugin-skill"),
            remote_control: on,
            worker_channel: on,
            settings: Some(format!("{tag}-settings.json")),
            sandbox: Some(json("sandbox")),
            horch_access: if on {
                HorchAccess::Report
            } else {
                HorchAccess::Full
            },
            spawn_only: one("spawn"),
            mcp_servers: Some(BTreeMap::from([(
                format!("{tag}-mcp"),
                serde_json::Value::Bool(on),
            )])),
            mcp_config_files: one("mcp-file"),
            args: one("arg"),
            env: BTreeMap::from([(format!("{tag}_ENV"), tag.to_string())]),
            trains_on_input: on,
            first_instruction: Some(format!("{tag} first instruction")),
            system_prompt: Some(format!("{tag}-prompt")),
            system_prompt_text: Some(format!("{tag} prompt text")),
            fallbacks: one("fallback"),
            offer_when: one("offer"),
            skills_when: map("when"),
            skill_links: BTreeMap::from([(format!("{tag}-link"), every_link_field(tag, on))]),
            requires: vec![if on {
                Requirement::Xcode
            } else {
                Requirement::Docker
            }],
            harness_defaults: vec![HarnessDefault {
                harness: agent,
                base: Some(format!("{tag}-default")),
                env: BTreeMap::from([(format!("{tag}_DEFAULT"), tag.to_string())]),
                args: one("default-arg"),
                settings: Some(json("settings")),
                config: Some(json("config")),
                agent_settings: Some(json("agent-settings")),
                force: Some(format!("{tag}-force")),
            }],
            compact_window: Some(if on { 100_000 } else { 200_000 }),
            compact_at: Some(if on { 80_000 } else { 160_000 }),
            creative: on,
            categories: if on {
                vec![Category::Rust, Category::Backend]
            } else {
                vec![Category::Godot]
            },
            persona: format!("{tag} persona"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::every_field;
    use super::*;

    macro_rules! round_trip_rows {
        ($sent:expr, $back:expr; $($field:ident),* $(,)?) => {{
            let default = Teammate::default();
            let Teammate { $($field,)* persona: _ } = $back;
            [$((stringify!($field), *$field == $sent.$field, $sent.$field != default.$field)),*]
        }};
    }

    #[test]
    fn mut_14_a_json_round_trip_keeps_every_field_but_the_persona() {
        let sent = every_field("sent", true, HarnessKind::Codex, "gpt-6.2-sol", "high");
        let back: Teammate = serde_json::from_str(&serde_json::to_string(&sent).unwrap()).unwrap();
        let rows = round_trip_rows!(sent, &back;
            name, brief_description, generic, offered, base, agent, model, effort,
            subagent_model, inherit_plugins, plugin_dirs, skills, available_skills,
            operator_skills, phase, permission_mode, tools, allowed_tools, disallowed_tools,
            allow_subagents, setting_sources, disable_skills, inherit_claudeai_skills,
            disabled_skills, plugin_skills, remote_control, worker_channel, settings, sandbox,
            horch_access, spawn_only, mcp_servers, mcp_config_files, args, env,
            trains_on_input, first_instruction, system_prompt, system_prompt_text, fallbacks,
            offer_when, skills_when, skill_links, requires, harness_defaults, compact_window,
            compact_at, categories, creative,
        );
        let defaulted: Vec<&str> = rows.iter().filter(|r| !r.2).map(|r| r.0).collect();
        assert!(defaulted.is_empty(), "set to the default: {defaulted:?}");
        let lost: Vec<&str> = rows.iter().filter(|r| !r.1).map(|r| r.0).collect();
        assert!(lost.is_empty(), "lost in the JSON round trip: {lost:?}");
        assert!(!sent.persona.is_empty());
        assert_eq!(back.persona, "", "the persona does not cross JSON");
    }

    const CREATIVE: [&str; 9] = [
        "astra-creative",
        "fable-creative",
        "opus-creative",
        "design-critic",
        "design-director",
        "designer",
        "one-page-design",
        "visual-prototyper",
        "sonnet-sketch",
    ];

    #[test]
    fn the_creative_teammates_are_flagged_and_the_others_are_not() {
        let roster = crate::roster::Roster::builtin().unwrap();
        for name in CREATIVE {
            assert!(roster.get(name).unwrap().creative, "{name} is not creative");
        }
        for name in ["rust-developer", "backend-developer", "sonnet"] {
            assert!(!roster.get(name).unwrap().creative, "{name} is creative");
        }
    }
}

#[cfg(test)]
mod category_tests {
    use super::*;
    use crate::skill_graph::Category;

    fn teammate_with(categories: &str) -> Result<Teammate, serde_yaml::Error> {
        serde_yaml::from_str(&format!(
            "name: a\nbrief_description: b\nagent: claude\ncategories: {categories}\n"
        ))
    }

    #[test]
    fn fu_b01_a_teammate_takes_every_category_and_refuses_an_unknown_one() {
        let words: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
        let t = teammate_with(&format!("[{}]", words.join(", "))).unwrap();
        assert_eq!(t.categories, Category::ALL.to_vec());
        assert!(teammate_with("[rust, cooking]").is_err());
        let none: Teammate =
            serde_yaml::from_str("name: a\nbrief_description: b\nagent: claude\n").unwrap();
        assert!(none.categories.is_empty());
        assert!(!serde_json::to_string(&none).unwrap().contains("categories"));
    }
}
