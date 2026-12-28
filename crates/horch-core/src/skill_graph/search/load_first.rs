use std::collections::BTreeSet;

use super::{ticket_query, tokenize, SearchError, SearchRequest, Searcher, SkillHit};
use crate::roster::ProjectFacts;

pub const LOAD_FIRST_MAX: usize = 3;
const TITLE_AND_GOAL_PLACES: usize = 5;
const MIN_MATCHED_WORDS: usize = 2;
const MIN_RATIO_OVER_LATER_HITS: f64 = 1.25;
const MIN_SHARE_OF_FIRST_HIT: f64 = 0.6;
const NO_LINK: &str = "none";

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
    let by_title = ask(title, searcher.graph().skills.len())?;
    let title_and_goal = format!("{title}\n{}", ticket_query(snapshot));
    let by_both: BTreeSet<String> = ask(&title_and_goal, TITLE_AND_GOAL_PLACES)?
        .into_iter()
        .map(|h| h.id)
        .collect();
    let subjects = subject_names(title);
    let least = by_title.first().map_or(0.0, |first| {
        MIN_SHARE_OF_FIRST_HIT * first.components.text()
    });
    Ok(by_title
        .iter()
        .enumerate()
        .take(LOAD_FIRST_MAX)
        .take_while(|(_, h)| h.components.text() >= least)
        .take_while(|(at, h)| is_confident(h, &by_title[at + 1..]) && is_backed(h))
        .map(|(_, h)| h.id.clone())
        .filter(|id| by_both.contains(id) && !subjects.contains(id))
        .collect())
}

fn is_confident(hit: &SkillHit, later: &[SkillHit]) -> bool {
    let strongest = later
        .iter()
        .map(|h| h.components.text())
        .fold(0.0, f64::max);
    hit.matched >= MIN_MATCHED_WORDS
        && hit.key_match
        && hit.components.text() >= MIN_RATIO_OVER_LATER_HITS * strongest
}

fn is_backed(hit: &SkillHit) -> bool {
    hit.link.as_deref() != Some(NO_LINK) || hit.key_matched >= MIN_MATCHED_WORDS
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
