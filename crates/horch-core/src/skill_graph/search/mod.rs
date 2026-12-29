use std::collections::BTreeMap;

use serde::Serialize;

use super::graph::{assemble, SkillGraph};
use super::loader::Inputs;
use super::schema::skill_node;
use super::validate::ValidationProblem;
use crate::roster::ProjectFacts;
use crate::taskledger::model::WorkKind;
use index::{condition_words, skill_docs, teammate_docs, vocabulary, Corpus};
use load_first::{resolve_load_first_skills, LoadFirstError};
use propagate::{add_prerequisites, arcs_of, propagate, Arc};
use score::TextMatch;
use synonyms::Synonyms;
use teammates::{persona_link_names, seeds, strong_links, teammate_hits, StrongLink};
use tokenize::{is_whole_id, Folder, Language, Query};

pub mod findability;
mod index;
pub mod load_first;
mod params;
mod propagate;
mod score;
mod synonyms;
mod teammates;
mod tokenize;
mod workflows;

pub use score::ScoreBreakdown;
pub(crate) use synonyms::check_word_lists;
pub use synonyms::WordListSource;

pub use teammates::ticket_query;
pub use tokenize::tokenize;
pub use workflows::{rank_workflows, SearchedWorkflow, WorkflowHit};

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub persona: Option<String>,
    pub project: Option<ProjectFacts>,
    pub skill_limit: usize,
    pub teammate_limit: usize,
    pub eligibility: bool,
    pub work_kind: Option<WorkKind>,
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
            work_kind: None,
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
    #[serde(skip)]
    pub key_matched: usize,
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
    pub start_together: Vec<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Detail {
    Reasons,
    RanksOnly,
}

impl Detail {
    fn reason(self, build: impl FnOnce() -> String) -> String {
        match self {
            Detail::Reasons => build(),
            Detail::RanksOnly => String::new(),
        }
    }
}

fn skill_hits(
    graph: &SkillGraph,
    scored: &BTreeMap<String, Scored>,
    request: &SearchRequest,
    detail: Detail,
) -> Vec<SkillHit> {
    let is_exact = |id: &str| is_whole_id(&request.query, id);
    let mut ranked: Vec<(&String, &Scored, f64)> = scored
        .iter()
        .filter(|(id, s)| is_candidate(s) || is_exact(id))
        .map(|(id, s)| (id, s, s.components.total()))
        .collect();
    ranked.sort_by(by_score(|h: &(&String, &Scored, f64)| h.2, |h| h.0));
    ranked.sort_by_cached_key(|(id, _, _)| !is_exact(id));
    ranked.truncate(request.skill_limit);
    let mut hits: Vec<SkillHit> = ranked
        .into_iter()
        .map(|(id, s, score)| SkillHit {
            node: skill_node(id),
            id: id.clone(),
            score,
            components: s.components,
            reason: detail.reason(|| skill_reason(s)),
            matched: s.text.matched,
            key_match: s.text.key_match,
            key_matched: s.text.key_matched,
            link: None,
        })
        .collect();
    add_prerequisites(graph, &mut hits, request.skill_limit);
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
    strong: Vec<Vec<StrongLink>>,
    language: std::sync::Arc<Language>,
}

impl Searcher {
    pub fn new(inputs: &Inputs) -> Searcher {
        let mut graph = assemble(inputs);
        let loaded = synonyms::load(&inputs.word_lists);
        graph.problems.extend(loaded.problems);
        let skill_cues = skill_docs(inputs, &graph);
        let teammate_cues = teammate_docs(&graph);
        let folder = Folder::new(
            vocabulary(skill_cues.values().chain(teammate_cues.values())),
            graph.skills.keys().cloned().collect(),
            loaded.lists.exception_pairs(),
        );
        Searcher {
            skills: Corpus::new(skill_cues, &folder),
            teammates: Corpus::new(teammate_cues, &folder),
            arcs: arcs_of(&graph),
            strong: strong_links(&graph),
            language: std::sync::Arc::new(Language {
                synonyms: Synonyms::new(&loaded.lists, &folder),
                conditions: condition_words(&graph, &folder),
                folder,
            }),
            graph,
        }
    }

    pub fn graph(&self) -> &SkillGraph {
        &self.graph
    }

    fn holds_term(&self, term: &str) -> bool {
        let words = self.language.folder.words(term);
        let first = words.first().and_then(|w| self.language.folder.word_id(w));
        self.skills.holds_term(first, &words) || self.teammates.holds_term(first, &words)
    }

    pub fn search(&self, request: &SearchRequest) -> Result<SearchResponse, SearchError> {
        if let Some(name) = &request.persona {
            if !self.graph.teammates.contains_key(name) {
                return Err(SearchError::UnknownPersona(name.clone()));
            }
        }
        Ok(self.ranked(request, Detail::Reasons))
    }

    fn ranked(&self, request: &SearchRequest, detail: Detail) -> SearchResponse {
        let query = Query::new(&request.query, &self.language);
        let mut scored = seeds(&self.graph, &self.skills, &query, request, detail);
        propagate(&self.arcs, &mut scored);
        let mut skills = skill_hits(&self.graph, &scored, request, detail);
        if let Some(persona) = &request.persona {
            name_persona_links(&self.graph, persona, &mut skills);
        }
        let ranked = teammate_hits(
            &self.graph,
            &self.teammates,
            &self.strong,
            &scored,
            &query,
            request,
            detail,
        );
        SearchResponse {
            skills,
            teammates: ranked.teammates,
            fallbacks: ranked.fallbacks,
            left_out: ranked.left_out,
            start_together: ranked.start_together,
            problems: self.graph.problems.clone(),
        }
    }
}

pub fn skills_to_name(
    searcher: &Searcher,
    request: &SearchRequest,
    response: &SearchResponse,
) -> Result<Vec<String>, LoadFirstError> {
    let confident = resolve_load_first_skills(
        &[],
        &request.query,
        &request.query,
        request.persona.as_deref(),
        request.project.as_ref(),
        searcher,
    )?;
    Ok(response
        .skills
        .iter()
        .filter(|hit| confident.contains(&hit.id))
        .map(|hit| hit.id.clone())
        .collect())
}
