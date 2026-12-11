use std::collections::BTreeMap;

use serde::Serialize;

use super::graph::{assemble, SkillGraph};
use super::loader::Inputs;
use super::schema::skill_node;
use super::validate::ValidationProblem;
use crate::roster::ProjectFacts;
use index::Corpus;
use propagate::{add_prerequisites, arcs_of, propagate, Arc};
use score::TextMatch;
use teammates::{persona_link_names, seeds, teammate_hits};
use tokenize::Query;

mod index;
pub mod load_first;
mod params;
mod propagate;
mod score;
mod teammates;
mod tokenize;

pub use score::ScoreBreakdown;

pub use tokenize::tokenize;

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub persona: Option<String>,
    pub project: Option<ProjectFacts>,
    pub skill_limit: usize,
    pub teammate_limit: usize,
    pub eligibility: bool,
}

impl SearchRequest {
    pub fn new(query: &str) -> SearchRequest {
        SearchRequest {
            query: query.to_owned(),
            persona: None,
            project: None,
            skill_limit: 10,
            teammate_limit: 5,
            eligibility: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TeammateClass {
    Eligible,
    Related,
}

impl TeammateClass {
    pub fn as_str(self) -> &'static str {
        match self {
            TeammateClass::Eligible => "eligible",
            TeammateClass::Related => "related",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOutReason {
    NotOffered,
}

impl LeftOutReason {
    pub fn as_str(self) -> &'static str {
        match self {
            LeftOutReason::NotOffered => "not_offered",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub count: usize,
    pub reason: LeftOutReason,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillHit {
    pub node: String,
    pub id: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
    pub matched: usize,
    pub key_match: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeammateHit {
    pub node: String,
    pub name: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<TeammateClass>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResponse {
    pub skills: Vec<SkillHit>,
    pub teammates: Vec<TeammateHit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<TeammateHit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
    #[serde(skip)]
    pub problems: Vec<ValidationProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchError {
    UnknownPersona(String),
}

impl std::fmt::Display for SearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SearchError::UnknownPersona(name) => write!(f, "no teammate '{name}' in the roster"),
        }
    }
}

impl std::error::Error for SearchError {}

#[derive(Default)]
struct Scored {
    components: ScoreBreakdown,
    text: TextMatch,
    persona: Option<String>,
    project: Option<String>,
    graph: Option<propagate::Inflow>,
}

fn skill_reason(s: &Scored) -> String {
    let mut parts: Vec<String> = s.text.reasons().collect();
    if let Some(inflow) = s.graph.as_ref().filter(|_| s.components.graph != 0.0) {
        parts.push(inflow.label.clone());
    }
    parts.extend(s.persona.iter().cloned());
    parts.extend(s.project.iter().cloned());
    parts.join("; ")
}

fn is_candidate(s: &Scored) -> bool {
    s.components.text() > 0.0
}

fn by_score<T>(
    score: impl Fn(&T) -> f64,
    name: impl Fn(&T) -> &str,
) -> impl Fn(&T, &T) -> std::cmp::Ordering {
    move |a, b| {
        score(b)
            .total_cmp(&score(a))
            .then_with(|| name(a).cmp(name(b)))
    }
}

fn skill_hits(
    graph: &SkillGraph,
    scored: &BTreeMap<String, Scored>,
    limit: usize,
) -> Vec<SkillHit> {
    let mut hits: Vec<SkillHit> = scored
        .iter()
        .filter(|(_, s)| is_candidate(s))
        .map(|(id, s)| SkillHit {
            node: skill_node(id),
            id: id.clone(),
            score: s.components.total(),
            components: s.components,
            reason: skill_reason(s),
            matched: s.text.matched,
            key_match: s.text.key_match,
            link: None,
        })
        .collect();
    hits.sort_by(by_score(|h: &SkillHit| h.score, |h| &h.id));
    hits.truncate(limit);
    add_prerequisites(graph, &mut hits, limit);
    hits
}

fn name_persona_links(graph: &SkillGraph, persona: &str, hits: &mut [SkillHit]) {
    let links = persona_link_names(graph, persona);
    for hit in hits {
        let link = links.get(&hit.id).map_or("none", String::as_str);
        hit.link = Some(link.to_owned());
    }
}

pub struct Searcher {
    graph: SkillGraph,
    skills: Corpus,
    teammates: Corpus,
    arcs: Vec<Arc>,
}

impl Searcher {
    pub fn new(inputs: &Inputs) -> Searcher {
        let graph = assemble(inputs);
        Searcher {
            skills: Corpus::skills(inputs, &graph),
            teammates: Corpus::teammates(&graph),
            arcs: arcs_of(&graph),
            graph,
        }
    }

    pub fn graph(&self) -> &SkillGraph {
        &self.graph
    }

    pub fn search(&self, request: &SearchRequest) -> Result<SearchResponse, SearchError> {
        if let Some(name) = &request.persona {
            if !self.graph.teammates.contains_key(name) {
                return Err(SearchError::UnknownPersona(name.clone()));
            }
        }
        let query = Query::new(&request.query);
        let mut scored = seeds(&self.graph, &self.skills, &query, request);
        propagate(&self.arcs, &mut scored);
        let mut skills = skill_hits(&self.graph, &scored, request.skill_limit);
        if let Some(persona) = &request.persona {
            name_persona_links(&self.graph, persona, &mut skills);
        }
        let ranked = teammate_hits(&self.graph, &self.teammates, &scored, &query, request);
        Ok(SearchResponse {
            skills,
            teammates: ranked.teammates,
            fallbacks: ranked.fallbacks,
            left_out: ranked.left_out,
            problems: self.graph.problems.clone(),
        })
    }
}
