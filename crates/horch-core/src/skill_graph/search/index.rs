use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{SkillGraph, TeammateLink};
use super::super::loader::Inputs;
use super::super::schema::LogicGraph;
use super::tokenize::{expanded, tokenize};
use crate::roster::teammate::LinkWhenPredicate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CueKind {
    Id,
    Trigger,
    Topic,
    Text,
}

impl CueKind {
    pub(super) fn weight(self) -> f64 {
        match self {
            CueKind::Id => 3.0,
            CueKind::Trigger | CueKind::Topic => 2.0,
            CueKind::Text => 1.0,
        }
    }

    pub(super) fn has_phrase(self) -> bool {
        self != CueKind::Text
    }
}

pub(super) struct Cue {
    pub(super) kind: CueKind,
    pub(super) label: String,
    pub(super) words: BTreeSet<String>,
    pub(super) phrase: Vec<String>,
}

impl Cue {
    pub(super) fn new(kind: CueKind, label: String, text: &str) -> Cue {
        let tokens = tokenize(text);
        let phrase = expanded(&tokens);
        let words = tokens.iter().chain(phrase.iter()).cloned().collect();
        Cue {
            kind,
            label,
            words,
            phrase,
        }
    }
}

fn trigger_label(phrase: &str, depth: u32) -> String {
    if depth == 0 {
        format!("trigger \"{phrase}\"")
    } else {
        format!("deep trigger \"{phrase}\" (depth {depth})")
    }
}

fn logic_cues(logic: &LogicGraph, cues: &mut Vec<Cue>) {
    cues.push(Cue::new(CueKind::Text, "intent".into(), &logic.intent));
    for t in &logic.triggers {
        let label = trigger_label(&t.phrase, t.depth);
        cues.push(Cue::new(CueKind::Trigger, label.clone(), &t.phrase));
        cues.push(Cue::new(CueKind::Text, label, &t.when));
    }
    for step in logic.steps() {
        let label = format!("step {} when \"{}\"", step.id, step.when);
        cues.push(Cue::new(CueKind::Text, label, &step.when));
    }
    for topic in &logic.topics {
        for trigger in &topic.triggers {
            let label = format!("topic {} trigger \"{trigger}\"", topic.id);
            cues.push(Cue::new(CueKind::Topic, label, trigger));
        }
    }
}

fn link_cues(link: &TeammateLink, cues: &mut Vec<Cue>) {
    for predicate in &link.when {
        let text = match predicate {
            LinkWhenPredicate::TicketKeyword(text) | LinkWhenPredicate::Event(text) => text,
            _ => continue,
        };
        let label = format!("teammate {} when \"{text}\"", link.teammate);
        cues.push(Cue::new(CueKind::Text, label, text));
    }
}

fn skill_cues(inputs: &Inputs, graph: &SkillGraph, id: &str) -> Vec<Cue> {
    let mut cues = vec![Cue::new(CueKind::Id, format!("id \"{id}\""), id)];
    if let Some(entry) = inputs.catalog.lookup(id) {
        cues.push(Cue::new(
            CueKind::Text,
            "description".into(),
            &entry.description,
        ));
    }
    if let Some(logic) = graph.skills.get(id).and_then(|n| n.logic.as_ref()) {
        logic_cues(logic, &mut cues);
    }
    for link in graph.links.iter().filter(|l| l.skill == id) {
        link_cues(link, &mut cues);
    }
    cues
}

pub(super) struct Index {
    pub(super) cues: BTreeMap<String, Vec<Cue>>,
    counts: BTreeMap<String, usize>,
    phrases: BTreeMap<Vec<String>, usize>,
}

impl Index {
    pub(super) fn build(inputs: &Inputs, graph: &SkillGraph) -> Index {
        let cues: BTreeMap<String, Vec<Cue>> = graph
            .skills
            .keys()
            .map(|id| (id.clone(), skill_cues(inputs, graph, id)))
            .collect();
        let mut counts = BTreeMap::new();
        let mut phrases = BTreeMap::new();
        for skill in cues.values() {
            let words: BTreeSet<&String> = skill.iter().flat_map(|c| c.words.iter()).collect();
            for word in words {
                *counts.entry(word.clone()).or_insert(0) += 1;
            }
            let held: BTreeSet<&Vec<String>> = skill
                .iter()
                .filter(|c| c.kind.has_phrase() && c.phrase.len() >= 2)
                .map(|c| &c.phrase)
                .collect();
            for phrase in held {
                *phrases.entry(phrase.clone()).or_insert(0) += 1;
            }
        }
        Index {
            cues,
            counts,
            phrases,
        }
    }

    fn rarity(&self, holders: Option<&usize>) -> f64 {
        let skills = self.cues.len() as f64;
        holders.map_or(0.0, |n| (1.0 + skills / *n as f64).ln())
    }

    pub(super) fn specificity(&self, word: &str) -> f64 {
        self.rarity(self.counts.get(word))
    }

    pub(super) fn phrase_specificity(&self, phrase: &[String]) -> f64 {
        self.rarity(self.phrases.get(phrase))
    }
}
