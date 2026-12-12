use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{SkillGraph, TeammateLink, TeammateNode};
use super::super::loader::Inputs;
use super::super::schema::LogicGraph;
use super::params::{
    B, BRIEF_DESCRIPTION_WEIGHT, PERSONA_TEXT_WEIGHT, SKILL_ID_WEIGHT, SKILL_TEXT_WEIGHT,
    TEAMMATE_LINK_TEXT_WEIGHT, TEAMMATE_NAME_WEIGHT, TOPIC_TRIGGER_WEIGHT, TRIGGER_PHRASE_WEIGHT,
};
use super::tokenize::{expanded, tokenize, Folder};
use crate::roster::teammate::LinkWhenPredicate;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    SkillId,
    TriggerPhrase,
    TopicTrigger,
    SkillText,
    TeammateName,
    BriefDescription,
    TeammateLinkText,
    PersonaText,
}

impl Field {
    pub(super) fn weight(self) -> f64 {
        match self {
            Field::SkillId => SKILL_ID_WEIGHT,
            Field::TriggerPhrase => TRIGGER_PHRASE_WEIGHT,
            Field::TopicTrigger => TOPIC_TRIGGER_WEIGHT,
            Field::SkillText => SKILL_TEXT_WEIGHT,
            Field::TeammateName => TEAMMATE_NAME_WEIGHT,
            Field::BriefDescription => BRIEF_DESCRIPTION_WEIGHT,
            Field::TeammateLinkText => TEAMMATE_LINK_TEXT_WEIGHT,
            Field::PersonaText => PERSONA_TEXT_WEIGHT,
        }
    }

    pub(super) fn is_key(self) -> bool {
        match self {
            Field::SkillId | Field::TriggerPhrase | Field::TopicTrigger | Field::TeammateName => {
                true
            }
            Field::SkillText
            | Field::BriefDescription
            | Field::TeammateLinkText
            | Field::PersonaText => false,
        }
    }
}

pub(super) struct Cue {
    pub(super) field: Field,
    pub(super) label: String,
    pub(super) terms: Vec<String>,
    pub(super) phrase: Vec<String>,
}

impl Cue {
    fn new(field: Field, label: String, text: &str) -> Cue {
        let tokens = tokenize(text);
        let phrase = expanded(&tokens);
        let mut terms = Vec::new();
        for token in &tokens {
            terms.push(token.clone());
            if token.contains('-') {
                terms.extend(expanded(std::slice::from_ref(token)));
            }
        }
        Cue {
            field,
            label,
            terms,
            phrase,
        }
    }

    pub(super) fn holds(&self, word: &str) -> bool {
        self.terms.iter().any(|t| t == word)
    }

    pub(super) fn holds_term(&self, term: &[String]) -> bool {
        match term {
            [word] => self.holds(word),
            _ => !term.is_empty() && self.phrase.windows(term.len()).any(|w| w == term),
        }
    }

    fn fold(&mut self, folder: &Folder) {
        self.terms = folder.fold_all(&self.terms);
        self.phrase = folder.fold_all(&self.phrase);
    }

    pub(super) fn has_phrase(&self) -> bool {
        self.field.is_key() && self.phrase.len() >= 2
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
    cues.push(Cue::new(Field::SkillText, "intent".into(), &logic.intent));
    for t in &logic.triggers {
        let label = trigger_label(&t.phrase, t.depth);
        cues.push(Cue::new(Field::TriggerPhrase, label.clone(), &t.phrase));
        cues.push(Cue::new(Field::SkillText, label, &t.when));
    }
    for step in logic.steps() {
        let label = format!("step {} when \"{}\"", step.id, step.when);
        cues.push(Cue::new(Field::SkillText, label, &step.when));
    }
    for topic in &logic.topics {
        for trigger in &topic.triggers {
            let label = format!("topic {} trigger \"{trigger}\"", topic.id);
            cues.push(Cue::new(Field::TopicTrigger, label, trigger));
        }
    }
}

fn link_text(predicate: &LinkWhenPredicate) -> Option<&str> {
    match predicate {
        LinkWhenPredicate::TicketKeyword(text) | LinkWhenPredicate::Event(text) => Some(text),
        LinkWhenPredicate::FileGlob(_)
        | LinkWhenPredicate::Phase(_)
        | LinkWhenPredicate::Always => None,
    }
}

fn link_cues(link: &TeammateLink, field: Field, label: &str, cues: &mut Vec<Cue>) {
    for text in link.when.iter().filter_map(link_text) {
        cues.push(Cue::new(field, format!("{label} when \"{text}\""), text));
    }
}

fn skill_cues(inputs: &Inputs, graph: &SkillGraph, id: &str) -> Vec<Cue> {
    let mut cues = vec![Cue::new(Field::SkillId, format!("id \"{id}\""), id)];
    if let Some(entry) = inputs.catalog.lookup(id) {
        cues.push(Cue::new(
            Field::SkillText,
            "description".into(),
            &entry.description,
        ));
    }
    if let Some(logic) = graph.skills.get(id).and_then(|n| n.logic.as_ref()) {
        logic_cues(logic, &mut cues);
    }
    for link in graph.links.iter().filter(|l| l.skill == id) {
        let label = format!("teammate {}", link.teammate);
        link_cues(link, Field::SkillText, &label, &mut cues);
    }
    cues
}

fn teammate_cues(graph: &SkillGraph, teammate: &TeammateNode) -> Vec<Cue> {
    let mut cues = vec![
        Cue::new(Field::TeammateName, "name".into(), &teammate.name),
        Cue::new(
            Field::BriefDescription,
            "brief_description".into(),
            &teammate.brief_description,
        ),
        Cue::new(Field::PersonaText, "persona".into(), &teammate.persona),
    ];
    for link in graph.links_of(&teammate.name) {
        let label = format!("link {}", link.skill);
        link_cues(link, Field::TeammateLinkText, &label, &mut cues);
    }
    cues
}

pub(super) fn skill_docs(inputs: &Inputs, graph: &SkillGraph) -> BTreeMap<String, Vec<Cue>> {
    graph
        .skills
        .keys()
        .map(|id| (id.clone(), skill_cues(inputs, graph, id)))
        .collect()
}

pub(super) fn teammate_docs(graph: &SkillGraph) -> BTreeMap<String, Vec<Cue>> {
    graph
        .teammates
        .values()
        .map(|t| (t.name.clone(), teammate_cues(graph, t)))
        .collect()
}

pub(super) fn vocabulary<'d>(docs: impl IntoIterator<Item = &'d Vec<Cue>>) -> BTreeSet<String> {
    docs.into_iter()
        .flatten()
        .flat_map(|c| c.terms.iter().chain(&c.phrase))
        .cloned()
        .collect()
}

fn cue_lookup(cues: &[Cue]) -> BTreeMap<String, Vec<usize>> {
    let mut lookup: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (at, cue) in cues.iter().enumerate() {
        for word in cue.terms.iter().chain(&cue.phrase) {
            let holders = lookup.entry(word.clone()).or_default();
            if holders.last() != Some(&at) {
                holders.push(at);
            }
        }
    }
    lookup
}

pub(super) struct Doc {
    pub(super) cues: Vec<Cue>,
    lookup: BTreeMap<String, Vec<usize>>,
    tf: BTreeMap<String, f64>,
    length: f64,
}

impl Doc {
    fn new(cues: Vec<Cue>) -> Doc {
        let mut tf = BTreeMap::new();
        let mut length = 0.0;
        for cue in &cues {
            let weight = cue.field.weight();
            for term in &cue.terms {
                *tf.entry(term.clone()).or_insert(0.0) += weight;
                length += weight;
            }
        }
        Doc {
            lookup: cue_lookup(&cues),
            cues,
            tf,
            length,
        }
    }

    fn holders(&self, word: &str) -> &[usize] {
        self.lookup.get(word).map_or(&[], Vec::as_slice)
    }

    pub(super) fn cues_holding<'d, 't>(
        &'d self,
        term: &'t [String],
    ) -> impl Iterator<Item = &'d Cue> + use<'d, 't> {
        let first = term.first().map_or(&[][..], |w| self.holders(w));
        first
            .iter()
            .map(|&at| &self.cues[at])
            .filter(move |c| c.holds_term(term))
    }

    pub(super) fn cues_touching<'d>(&'d self, words: &[String]) -> impl Iterator<Item = &'d Cue> {
        let at: BTreeSet<usize> = words
            .iter()
            .flat_map(|w| self.holders(w).iter().copied())
            .collect();
        at.into_iter().map(|at| &self.cues[at])
    }

    pub(super) fn term_frequency(&self, word: &str) -> f64 {
        self.tf.get(word).copied().unwrap_or(0.0)
    }
}

pub(super) struct Corpus {
    pub(super) docs: BTreeMap<String, Doc>,
    df: BTreeMap<String, usize>,
    phrase_df: BTreeMap<Vec<String>, usize>,
    mean_length: f64,
}

impl Corpus {
    pub(super) fn new(cues: BTreeMap<String, Vec<Cue>>, folder: &Folder) -> Corpus {
        let docs: BTreeMap<String, Doc> = cues
            .into_iter()
            .map(|(name, mut cues)| {
                cues.iter_mut().for_each(|c| c.fold(folder));
                (name, Doc::new(cues))
            })
            .collect();
        let mut df = BTreeMap::new();
        let mut phrase_df = BTreeMap::new();
        for doc in docs.values() {
            for word in doc.tf.keys() {
                *df.entry(word.clone()).or_insert(0) += 1;
            }
            let phrases: BTreeSet<&Vec<String>> = doc
                .cues
                .iter()
                .filter(|c| c.has_phrase())
                .map(|c| &c.phrase)
                .collect();
            for phrase in phrases {
                *phrase_df.entry(phrase.clone()).or_insert(0) += 1;
            }
        }
        let total: f64 = docs.values().map(|d| d.length).sum();
        let mean_length = total / docs.len().max(1) as f64;
        Corpus {
            docs,
            df,
            phrase_df,
            mean_length,
        }
    }

    pub(super) fn holds_term(&self, term: &[String]) -> bool {
        self.docs
            .values()
            .any(|d| d.cues_holding(term).next().is_some())
    }

    fn rarity(&self, holders: usize) -> f64 {
        let n = self.docs.len() as f64;
        let df = holders as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    pub(super) fn word_rarity(&self, word: &str) -> f64 {
        self.rarity(self.df.get(word).copied().unwrap_or(0))
    }

    pub(super) fn phrase_rarity(&self, phrase: &[String]) -> f64 {
        self.rarity(self.phrase_df.get(phrase).copied().unwrap_or(0))
    }

    pub(super) fn length_norm(&self, doc: &Doc) -> f64 {
        1.0 - B + B * doc.length / self.mean_length
    }
}
