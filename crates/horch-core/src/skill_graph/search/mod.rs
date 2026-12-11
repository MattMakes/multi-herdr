use std::collections::BTreeMap;

use serde::Serialize;

use super::graph::{assemble, SkillGraph};
use super::loader::Inputs;
use super::schema::skill_node;
use super::validate::ValidationProblem;
use crate::roster::ProjectFacts;
use index::Index;
use propagate::{add_prerequisites, propagate};
use score::Lexical;
use teammates::{seeds, teammate_hits};
use tokenize::Query;

mod index;
pub mod load_first;
mod propagate;
mod score;
mod teammates;
mod tokenize;

pub use score::ScoreBreakdown;

pub use tokenize::tokenize;

const REASON_CUES: usize = 2;

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub persona: Option<String>,
    pub project: Option<ProjectFacts>,
    pub skill_limit: usize,
    pub teammate_limit: usize,
}

impl SearchRequest {
    pub fn new(query: &str) -> SearchRequest {
        SearchRequest {
            query: query.to_owned(),
            persona: None,
            project: None,
            skill_limit: 10,
            teammate_limit: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkillHit {
    pub node: String,
    pub id: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TeammateHit {
    pub node: String,
    pub name: String,
    pub score: f64,
    pub components: ScoreBreakdown,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SearchResponse {
    pub skills: Vec<SkillHit>,
    pub teammates: Vec<TeammateHit>,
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
    lexical: Lexical,
    persona: Option<String>,
    project: Option<String>,
    graph: Option<propagate::Inflow>,
}

fn skill_reason(s: &Scored) -> String {
    let mut parts: Vec<String> = s
        .lexical
        .reason
        .iter()
        .take(REASON_CUES)
        .map(|(label, m)| format!("{label} matches {}", m.words.join(", ")))
        .collect();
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
        })
        .collect();
    hits.sort_by(by_score(|h: &SkillHit| h.score, |h| &h.id));
    hits.truncate(limit);
    add_prerequisites(graph, &mut hits, limit);
    hits
}

pub fn search(inputs: &Inputs, request: &SearchRequest) -> Result<SearchResponse, SearchError> {
    let graph = assemble(inputs);
    if let Some(name) = &request.persona {
        if !graph.teammates.contains_key(name) {
            return Err(SearchError::UnknownPersona(name.clone()));
        }
    }
    let index = Index::build(inputs, &graph);
    let query = Query::new(&request.query);
    let mut scored = seeds(&graph, &index, &query, request);
    propagate(&graph, &mut scored);
    Ok(SearchResponse {
        skills: skill_hits(&graph, &scored, request.skill_limit),
        teammates: teammate_hits(&graph, &scored, &query, request),
        problems: graph.problems.clone(),
    })
}
