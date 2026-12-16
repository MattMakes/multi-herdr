use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Serialize;

use super::loader::{Inputs, SkillSource, TeammateSource};
use super::schema::{skill_node, teammate_node, Category, LinkClass, LogicGraph};
use super::validate::ValidationProblem;
use crate::roster::teammate::{LinkWhenPredicate, SkillLinkSpec};
use crate::roster::{offered_in, Phase, ProjectFacts, Teammate};
use crate::skills::activation::plan_activation;
use crate::skills::{InvocationPolicy, SkillCatalog};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkType {
    Expects,
    InPhase,
    Conditional,
    MayUse,
    BodyRef,
    Blocks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Strength {
    Strong,
    Weak,
    None,
}

impl LinkType {
    pub fn strength(self) -> Strength {
        match self {
            LinkType::Expects | LinkType::InPhase | LinkType::Conditional => Strength::Strong,
            LinkType::MayUse | LinkType::BodyRef => Strength::Weak,
            LinkType::Blocks => Strength::None,
        }
    }

    fn default_class(self) -> LinkClass {
        match self.strength() {
            Strength::Weak => LinkClass::Informational,
            Strength::Strong | Strength::None => LinkClass::Gating,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Builtin,
    User,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Builtin => "builtin",
            Origin::User => "user",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TeammateLink {
    pub teammate: String,
    pub skill: String,
    pub from: String,
    pub to: String,
    pub link_type: LinkType,
    pub class: LinkClass,
    pub when: Vec<LinkWhenPredicate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphState {
    Fresh,
    Stale,
    Missing,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillNode {
    pub id: String,
    pub origin: Origin,
    pub logic_path: PathBuf,
    pub state: GraphState,
    pub triggers: Vec<String>,
    pub logic: Option<LogicGraph>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TeammateNode {
    pub name: String,
    pub origin: Origin,
    pub path: PathBuf,
    pub brief_description: String,
    #[serde(skip)]
    pub persona: String,
    pub skill_links: BTreeMap<String, SkillLinkSpec>,
    pub offered: bool,
    pub offer_when: Vec<String>,
    pub generic: bool,
    pub phase: Option<Phase>,
    pub categories: Vec<Category>,
}

impl TeammateNode {
    pub fn offered_in(&self, facts: Option<&ProjectFacts>) -> bool {
        let offer = Teammate {
            offered: self.offered,
            offer_when: self.offer_when.clone(),
            ..Teammate::default()
        };
        offered_in(&offer, facts)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct UnknownSkill {
    pub teammate: String,
    pub skill: String,
}

impl std::fmt::Display for UnknownSkill {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "teammate '{}' names skill '{}', which is not in the catalog",
            self.teammate, self.skill
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SkillGraph {
    pub skills: BTreeMap<String, SkillNode>,
    pub teammates: BTreeMap<String, TeammateNode>,
    pub links: Vec<TeammateLink>,
    pub unknown_skills: Vec<UnknownSkill>,
    pub problems: Vec<ValidationProblem>,
}

impl SkillGraph {
    pub fn links_of<'a>(&'a self, teammate: &'a str) -> impl Iterator<Item = &'a TeammateLink> {
        self.links.iter().filter(move |l| l.teammate == teammate)
    }
}

pub fn assemble(inputs: &Inputs) -> SkillGraph {
    let (mut graph, problems) = assemble_checked(inputs);
    graph.problems = problems;
    graph
}

pub(crate) fn assemble_checked(inputs: &Inputs) -> (SkillGraph, Vec<ValidationProblem>) {
    let mut problems = Vec::new();
    let mut graph = SkillGraph::default();
    for source in &inputs.skills {
        let node = skill_node_of(source, &mut problems);
        graph.skills.insert(source.id.clone(), node);
    }
    for source in &inputs.teammates {
        let teammate = match parse_teammate(source) {
            Ok(t) => t,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let (known, unknown) = split_unknown(&teammate, &inputs.catalog);
        for u in &unknown {
            problems.push(ValidationProblem::new(&source.path, 1, u.to_string()));
        }
        graph.unknown_skills.extend(unknown);
        let links = teammate_links(&known, &inputs.catalog, source, &mut problems);
        graph.links.extend(links);
        graph.teammates.insert(
            teammate.name.clone(),
            TeammateNode {
                name: teammate.name.clone(),
                origin: source.origin,
                path: source.path.clone(),
                brief_description: teammate.brief_description,
                persona: teammate.persona,
                skill_links: teammate.skill_links,
                offered: teammate.offered,
                offer_when: teammate.offer_when,
                generic: teammate.generic,
                phase: teammate.phase,
                categories: teammate.categories,
            },
        );
    }
    graph.links.sort_by(|a, b| {
        (&a.teammate, &a.skill, a.link_type).cmp(&(&b.teammate, &b.skill, b.link_type))
    });
    graph.unknown_skills.sort();
    (graph, problems)
}

fn split_unknown(teammate: &Teammate, catalog: &SkillCatalog) -> (Teammate, Vec<UnknownSkill>) {
    let known = |name: &String| catalog.lookup(name).is_some();
    let named = teammate
        .skills
        .iter()
        .chain(&teammate.available_skills)
        .chain(teammate.skills_when.values().flatten());
    let unknown = named
        .filter(|name| !known(name))
        .map(|name| UnknownSkill {
            teammate: teammate.name.clone(),
            skill: name.clone(),
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        return (teammate.clone(), unknown);
    }
    let mut kept = teammate.clone();
    kept.skills.retain(known);
    kept.available_skills.retain(known);
    for skills in kept.skills_when.values_mut() {
        skills.retain(known);
    }
    (kept, unknown)
}

fn skill_triggers(source: &SkillSource, logic: Option<&LogicGraph>) -> Vec<String> {
    match logic {
        Some(logic) => logic.triggers.iter().map(|t| t.phrase.clone()).collect(),
        None => vec![source.description.clone()],
    }
}

fn skill_node_of(source: &SkillSource, problems: &mut Vec<ValidationProblem>) -> SkillNode {
    let (state, logic) = match &source.logic_text {
        None => (GraphState::Missing, None),
        Some(text) => match serde_yaml::from_str::<LogicGraph>(text) {
            Ok(logic) => (freshness(&logic, source), Some(logic)),
            Err(e) => {
                let line = e.location().map_or(1, |l| l.line());
                problems.push(ValidationProblem::new(
                    &source.logic_path,
                    line,
                    e.to_string(),
                ));
                (GraphState::Invalid, None)
            }
        },
    };
    SkillNode {
        id: source.id.clone(),
        origin: source.origin,
        logic_path: source.logic_path.clone(),
        state,
        triggers: skill_triggers(source, logic.as_ref()),
        logic,
    }
}

fn freshness(logic: &LogicGraph, source: &SkillSource) -> GraphState {
    let recorded = logic.source_digest.trim();
    let recorded = recorded.strip_prefix("sha256:").unwrap_or(recorded);
    if recorded == source.content_digest.hex() {
        GraphState::Fresh
    } else {
        GraphState::Stale
    }
}

fn parse_teammate(source: &TeammateSource) -> Result<Teammate, ValidationProblem> {
    crate::roster::parser::parse_teammate(&source.name, &source.text).map_err(|e| {
        let line = e
            .chain()
            .find_map(|cause| cause.downcast_ref::<serde_yaml::Error>())
            .and_then(serde_yaml::Error::location)
            .map_or(1, |l| l.line() + 1);
        ValidationProblem::new(&source.path, line, format!("{e:#}"))
    })
}

fn teammate_links(
    teammate: &Teammate,
    catalog: &SkillCatalog,
    source: &TeammateSource,
    problems: &mut Vec<ValidationProblem>,
) -> Vec<TeammateLink> {
    let mut links = Vec::new();
    let mut add = |skill: &str, link_type: LinkType, when: Vec<LinkWhenPredicate>| {
        links.push(new_link(teammate, skill, link_type, when));
    };
    match plan_activation(teammate, teammate.phase, catalog) {
        Ok(plan) => {
            for r in &plan.activated {
                if let Some(link_type) = policy_type(r.policy) {
                    add(r.id.as_str(), link_type, Vec::new());
                }
            }
        }
        Err(e) => problems.push(ValidationProblem::new(&source.path, 1, format!("{e:#}"))),
    }
    for (glob, skills) in &teammate.skills_when {
        for skill in skills {
            add(
                skill,
                LinkType::Conditional,
                vec![LinkWhenPredicate::FileGlob(glob.clone())],
            );
        }
    }
    for skill in teammate
        .disabled_skills
        .iter()
        .filter_map(|entry| entry.strip_prefix("horch:"))
    {
        add(skill, LinkType::Blocks, Vec::new());
    }
    let activated: Vec<String> = links.iter().map(|l| l.skill.clone()).collect();
    for (skill, spec) in &teammate.skill_links {
        if spec.body_source.is_some() && !activated.contains(skill) {
            links.push(new_link(teammate, skill, LinkType::BodyRef, Vec::new()));
        }
    }
    links
}

fn policy_type(policy: InvocationPolicy) -> Option<LinkType> {
    match policy {
        InvocationPolicy::Explicit => Some(LinkType::Expects),
        InvocationPolicy::Deterministic => Some(LinkType::InPhase),
        InvocationPolicy::Offered => Some(LinkType::MayUse),
        InvocationPolicy::Available => None,
    }
}

fn new_link(
    teammate: &Teammate,
    skill: &str,
    link_type: LinkType,
    mut when: Vec<LinkWhenPredicate>,
) -> TeammateLink {
    let spec = teammate.skill_links.get(skill);
    if let Some(spec) = spec {
        when.extend(spec.when.iter().cloned());
    }
    TeammateLink {
        teammate: teammate.name.clone(),
        skill: skill.to_owned(),
        from: teammate_node(&teammate.name),
        to: skill_node(skill),
        link_type,
        class: spec
            .and_then(|s| s.class)
            .map_or(link_type.default_class(), LinkClass::from),
        when,
    }
}
