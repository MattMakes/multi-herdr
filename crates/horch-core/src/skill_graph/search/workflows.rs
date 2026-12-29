use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::Serialize;

use super::index::{vocabulary, Corpus, Cue, Field};
use super::params::QUERY_SHARE_EXPONENT;
use super::score::text_match;
use super::synonyms::{self, Synonyms, WordListSource};
use super::tokenize::{Folder, Language, Query};
use super::{by_score, Detail};
use crate::workflows::schema::Workflow;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WorkflowHit {
    pub id: String,
    pub score: f64,
    pub reason: String,
}

pub fn rank_workflows(workflows: &[Workflow], words: &str) -> Vec<WorkflowHit> {
    let cues: BTreeMap<String, Vec<Cue>> = workflows
        .iter()
        .map(|workflow| (workflow.id.clone(), cues_of(workflow)))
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
    let mut hits: Vec<WorkflowHit> = corpus
        .docs
        .iter()
        .zip(touched)
        .filter(|(_, is_touched)| *is_touched)
        .map(|((id, doc), _)| {
            let text = text_match(&corpus, doc, &query, Detail::Reasons);
            let share = text.query_share.powf(QUERY_SHARE_EXPONENT);
            WorkflowHit {
                id: id.clone(),
                score: share * (text.words + text.phrases),
                reason: text.reasons().collect::<Vec<_>>().join("; "),
            }
        })
        .filter(|hit| hit.score > 0.0)
        .collect();
    hits.sort_by(by_score(|hit: &WorkflowHit| hit.score, |hit| &hit.id));
    hits
}

fn cues_of(workflow: &Workflow) -> Vec<Cue> {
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
    cues
}
