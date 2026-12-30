use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Serialize;

use super::index::{vocabulary, Corpus, Cue, Field};
use super::params::QUERY_SHARE_EXPONENT;
use super::score::{text_match, TextMatch};
use super::synonyms::{self, Synonyms, WordListSource};
use super::tokenize::{is_whole_id, tokenize, Folder, Language, Query};
use super::{by_score, Detail};
use crate::skill_graph::schema::LogicGraph;
use crate::workflows::schema::Workflow;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkflowHit {
    pub id: String,
    pub score: f64,
    pub reason: String,
}

pub struct SearchedWorkflow<'a> {
    pub workflow: &'a Workflow,
    pub skills: Vec<LogicGraph>,
}

pub fn rank_workflows(searched: &[SearchedWorkflow], words: &str) -> Vec<WorkflowHit> {
    let cues: BTreeMap<String, Vec<Cue>> = searched
        .iter()
        .map(|s| (s.workflow.id.clone(), cues_of(s)))
        .collect();
    let lists = synonyms::load(&WordListSource::bundled()).lists;
    let folder = Folder::new(
        vocabulary(cues.values()),
        BTreeSet::new(),
        lists.exception_pairs(),
    );
    let corpus = Corpus::new(cues, &folder);
    let language = Arc::new(Language {
        synonyms: Synonyms::new(&lists, &folder),
        conditions: BTreeMap::new(),
        folder,
    });
    let query = Query::new(words, &language);
    let touched = corpus.touched(&query);
    let is_exact = |id: &str| is_whole_id(words, id);
    let mut hits: Vec<WorkflowHit> = corpus
        .docs
        .iter()
        .zip(touched)
        .map(|((id, doc), is_touched)| {
            let text = match is_touched {
                true => text_match(&corpus, doc, &query, Detail::Reasons),
                false => TextMatch::default(),
            };
            let share = text.query_share.powf(QUERY_SHARE_EXPONENT);
            WorkflowHit {
                id: id.clone(),
                score: share * (text.words + text.phrases),
                reason: text.reasons().collect::<Vec<_>>().join("; "),
            }
        })
        .filter(|hit| hit.score > 0.0 || is_exact(&hit.id))
        .collect();
    hits.sort_by(by_score(|hit: &WorkflowHit| hit.score, |hit| &hit.id));
    hits.sort_by_key(|hit| !is_exact(&hit.id));
    hits
}

fn cues_of(searched: &SearchedWorkflow) -> Vec<Cue> {
    let workflow = searched.workflow;
    let mut cues = vec![
        Cue::new(Field::SkillId, "id".into(), &workflow.id),
        Cue::new(Field::SkillId, "name".into(), &workflow.title),
        Cue::new(Field::SkillText, "intent".into(), &workflow.intent),
    ];
    let triggers = workflow.triggers.iter().filter(|t| **t != workflow.title);
    cues.extend(triggers.map(|trigger| {
        let label = format!("trigger \"{trigger}\"");
        Cue::new(Field::TriggerPhrase, label, trigger)
    }));
    let of_skills = words_of(&searched.skills);
    cues.push(Cue::new(Field::UsedSkillText, "skills".into(), &of_skills));
    cues
}

fn words_of(skills: &[LogicGraph]) -> String {
    let phrases = |skill: &LogicGraph| {
        let triggers: Vec<&str> = skill.triggers.iter().map(|t| t.phrase.as_str()).collect();
        format!("{} {}", skill.intent, triggers.join(" "))
    };
    let text: Vec<String> = skills.iter().map(phrases).collect();
    let once: BTreeSet<String> = tokenize(&text.join(" ")).into_iter().collect();
    once.into_iter().collect::<Vec<_>>().join(" ")
}
