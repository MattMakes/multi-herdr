use std::collections::BTreeSet;

use super::super::loader::Inputs;
use super::{search, tokenize, SearchRequest, SkillHit};
use crate::roster::ProjectFacts;

pub const LOAD_FIRST_MAX: usize = 3;
const LOAD_FIRST_MIN_SCORE: f64 = 1.8;
const LOAD_FIRST_MARGIN: f64 = 0.5;
const LOAD_FIRST_MIN_EVIDENCE: f64 = 4.0;

pub fn resolve_load_first_skills(
    explicit: &[String],
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    inputs: &Inputs,
) -> Vec<String> {
    let mut skills = explicit.to_vec();
    if skills.len() >= LOAD_FIRST_MAX {
        return skills;
    }
    for id in confident_matches(title, snapshot, persona, project, inputs) {
        if skills.len() < LOAD_FIRST_MAX && !skills.contains(&id) {
            skills.push(id);
        }
    }
    skills
}

fn confident_matches(
    title: &str,
    snapshot: &str,
    persona: Option<&str>,
    project: Option<&ProjectFacts>,
    inputs: &Inputs,
) -> Vec<String> {
    let ask = |query: &str, limit: usize| {
        let mut request = SearchRequest::new(query);
        request.persona = persona.map(str::to_owned);
        request.project = project.cloned();
        request.skill_limit = limit;
        search(inputs, &request)
            .map(|r| r.skills)
            .unwrap_or_default()
    };
    let by_title = ask(title, LOAD_FIRST_MAX + 1);
    let by_both: BTreeSet<String> = ask(&format!("{title}\n{snapshot}"), 10)
        .into_iter()
        .map(|h| h.id)
        .collect();
    let subjects = subject_names(title);
    by_title
        .iter()
        .enumerate()
        .take(LOAD_FIRST_MAX)
        .take_while(|(at, h)| is_confident(h, by_title.get(at + 1)))
        .map(|(_, h)| h.id.clone())
        .filter(|id| by_both.contains(id) && !subjects.contains(id))
        .collect()
}

fn text_score(hit: &SkillHit) -> f64 {
    hit.components.lexical + hit.components.specificity
}

fn is_confident(hit: &SkillHit, next: Option<&SkillHit>) -> bool {
    let text = text_score(hit);
    let next = next.map_or(0.0, text_score);
    text >= LOAD_FIRST_MIN_SCORE
        && hit.components.lexical >= LOAD_FIRST_MIN_EVIDENCE
        && text - next >= LOAD_FIRST_MARGIN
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
