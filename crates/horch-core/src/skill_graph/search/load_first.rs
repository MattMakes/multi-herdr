use std::collections::BTreeSet;

use super::{tokenize, SearchError, SearchRequest, Searcher, SkillHit};
use crate::roster::ProjectFacts;

pub const LOAD_FIRST_MAX: usize = 3;
const FULL_TEXT_PLACES: usize = 10;
const MIN_MATCHED_WORDS: usize = 2;
const MIN_RATIO_OVER_NEXT_HIT: f64 = 1.25;
const FIXED_MIN_SCORE: f64 = 10.0;
const FIXED_MARGIN: f64 = 7.0;
const FIXED_MIN_EVIDENCE: f64 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadFirstError {
    SearchFailed(SearchError),
}

impl std::fmt::Display for LoadFirstError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadFirstError::SearchFailed(e) => {
                write!(f, "the confident skill match failed: {e}")
            }
        }
    }
}

impl std::error::Error for LoadFirstError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LoadFirstError::SearchFailed(e) => Some(e),
        }
    }
}

pub fn resolve_load_first_skills(
    explicit: &[String],
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    searcher: &Searcher,
) -> Result<Vec<String>, LoadFirstError> {
    let mut skills = explicit.to_vec();
    if skills.len() >= LOAD_FIRST_MAX {
        return Ok(skills);
    }
    for id in confident_matches(title, snapshot, persona, project, searcher)? {
        if skills.len() < LOAD_FIRST_MAX && !skills.contains(&id) {
            skills.push(id);
        }
    }
    Ok(skills)
}

fn confident_matches(
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    searcher: &Searcher,
) -> Result<Vec<String>, LoadFirstError> {
    let ask = |query: &str, limit: usize| {
        let mut request = SearchRequest::new(query);
        request.persona = persona.map(str::to_owned);
        request.project = project.cloned();
        request.skill_limit = limit;
        searcher
            .search(&request)
            .map(|r| r.skills)
            .map_err(LoadFirstError::SearchFailed)
    };
    let by_title = ask(title, LOAD_FIRST_MAX + 1)?;
    let by_both: BTreeSet<String> = ask(&format!("{title}\n{snapshot}"), FULL_TEXT_PLACES)?
        .into_iter()
        .map(|h| h.id)
        .collect();
    let subjects = subject_names(title);
    Ok(by_title
        .iter()
        .enumerate()
        .take(LOAD_FIRST_MAX)
        .take_while(|(at, h)| {
            is_confident(h, by_title.get(at + 1)) && clears_fixed_rule(h, by_title.get(at + 1))
        })
        .map(|(_, h)| h.id.clone())
        .filter(|id| by_both.contains(id) && !subjects.contains(id))
        .collect())
}

fn clears_fixed_rule(hit: &SkillHit, next: Option<&SkillHit>) -> bool {
    let text = text_score(hit);
    let next = next.map_or(0.0, text_score);
    text >= FIXED_MIN_SCORE
        && hit.components.lexical >= FIXED_MIN_EVIDENCE
        && text - next >= FIXED_MARGIN
}

fn text_score(hit: &SkillHit) -> f64 {
    hit.components.lexical + hit.components.specificity
}

fn is_confident(hit: &SkillHit, next: Option<&SkillHit>) -> bool {
    let next = next.map_or(0.0, text_score);
    hit.matched >= MIN_MATCHED_WORDS
        && hit.key_match
        && text_score(hit) >= MIN_RATIO_OVER_NEXT_HIT * next
}

fn subject_names(title: &str) -> BTreeSet<String> {
    let quoted = title.split('`').skip(1).step_by(2).map(|name| {
        name.to_ascii_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
    });
    quoted.chain(tokenize(title)).collect()
}
