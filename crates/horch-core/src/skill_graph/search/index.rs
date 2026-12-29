use std::collections::{BTreeMap, BTreeSet};

use super::super::graph::{SkillGraph, TeammateLink, TeammateNode};
use super::super::loader::Inputs;
use super::super::schema::LogicGraph;
use super::params::{
    B, BRIEF_DESCRIPTION_WEIGHT, DOMAIN_MIN_SKILLS, PERSONA_TEXT_WEIGHT, SKILL_ID_WEIGHT,
    SKILL_TEXT_WEIGHT, TEAMMATE_LINK_TEXT_WEIGHT, TEAMMATE_NAME_WEIGHT, TOPIC_TRIGGER_WEIGHT,
    TRIGGER_PHRASE_WEIGHT, UNDAMPED_CATEGORIES, USED_SKILL_TEXT_WEIGHT,
};
use super::tokenize::{expanded, tokenize, Folder, Query};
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
    UsedSkillText,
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
            Field::UsedSkillText => USED_SKILL_TEXT_WEIGHT,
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
            | Field::PersonaText
            | Field::UsedSkillText => false,
        }
    }
}

pub(super) struct Cue {
    pub(super) field: Field,
    pub(super) label: String,
    pub(super) terms: Vec<String>,
    pub(super) phrase: Vec<String>,
    term_ids: Vec<Option<usize>>,
    phrase_ids: Vec<Option<usize>>,
}

fn fold_words(folder: &Folder, words: &[String]) -> (Vec<String>, Vec<Option<usize>>) {
    words.iter().map(|w| folder.fold_with_id(w)).unzip()
}

impl Cue {
    pub(super) fn new(field: Field, label: String, text: &str) -> Cue {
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
            term_ids: Vec::new(),
            phrase_ids: Vec::new(),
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
        (self.terms, self.term_ids) = fold_words(folder, &self.terms);
        (self.phrase, self.phrase_ids) = fold_words(folder, &self.phrase);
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

pub(super) fn condition_words(
    graph: &SkillGraph,
    folder: &Folder,
) -> BTreeMap<String, Vec<String>> {
    graph
        .links
        .iter()
        .flat_map(|l| l.when.iter().filter_map(link_text))
        .map(|text| (text.to_owned(), folder.words(text)))
        .collect()
}

fn link_cues(link: &TeammateLink, field: Field, label: &str, cues: &mut Vec<Cue>) {
    for text in link.when.iter().filter_map(link_text) {
        cues.push(Cue::new(field, format!("{label} when \"{text}\""), text));
    }
}

fn skill_cues(inputs: &Inputs, graph: &SkillGraph, id: &str, links: &[&TeammateLink]) -> Vec<Cue> {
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
    for link in links {
        let label = format!("teammate {}", link.teammate);
        link_cues(link, Field::SkillText, &label, &mut cues);
    }
    cues
}

fn teammate_cues(teammate: &TeammateNode, links: &[&TeammateLink]) -> Vec<Cue> {
    let mut cues = vec![
        Cue::new(Field::TeammateName, "name".into(), &teammate.name),
        Cue::new(
            Field::BriefDescription,
            "brief_description".into(),
            &teammate.brief_description,
        ),
        Cue::new(Field::PersonaText, "persona".into(), &teammate.persona),
    ];
    for link in links {
        let label = format!("link {}", link.skill);
        link_cues(link, Field::TeammateLinkText, &label, &mut cues);
    }
    cues
}

fn links_by<'g>(
    graph: &'g SkillGraph,
    key: impl Fn(&'g TeammateLink) -> &'g str,
) -> BTreeMap<&'g str, Vec<&'g TeammateLink>> {
    let mut by: BTreeMap<&str, Vec<&TeammateLink>> = BTreeMap::new();
    for link in &graph.links {
        by.entry(key(link)).or_default().push(link);
    }
    by
}

pub(super) fn skill_docs(inputs: &Inputs, graph: &SkillGraph) -> BTreeMap<String, Vec<Cue>> {
    let links = links_by(graph, |l| &l.skill);
    graph
        .skills
        .keys()
        .map(|id| {
            let of = links.get(id.as_str()).map_or(&[][..], Vec::as_slice);
            (id.clone(), skill_cues(inputs, graph, id, of))
        })
        .collect()
}

pub(super) fn teammate_docs(graph: &SkillGraph) -> BTreeMap<String, Vec<Cue>> {
    let links = links_by(graph, |l| &l.teammate);
    graph
        .teammates
        .values()
        .map(|t| {
            let of = links.get(t.name.as_str()).map_or(&[][..], Vec::as_slice);
            (t.name.clone(), teammate_cues(t, of))
        })
        .collect()
}

pub(super) fn vocabulary<'d>(docs: impl IntoIterator<Item = &'d Vec<Cue>>) -> BTreeSet<String> {
    let mut words: Vec<&String> = docs
        .into_iter()
        .flatten()
        .flat_map(|c| c.terms.iter().chain(&c.phrase))
        .collect();
    words.sort_unstable();
    words.dedup();
    words.into_iter().cloned().collect()
}

#[derive(Default)]
pub(super) struct Posting {
    cues: Vec<usize>,
    word_cues: Vec<usize>,
    pub(super) tf: f64,
}

fn push_once(list: &mut Vec<usize>, at: usize) {
    if list.last() != Some(&at) {
        list.push(at);
    }
}

fn cue_lookup(cues: &[Cue]) -> BTreeMap<usize, Posting> {
    let mut lookup: BTreeMap<usize, Posting> = BTreeMap::new();
    for (at, cue) in cues.iter().enumerate() {
        let weight = cue.field.weight();
        for &id in cue.term_ids.iter().flatten() {
            let posting = lookup.entry(id).or_default();
            push_once(&mut posting.cues, at);
            push_once(&mut posting.word_cues, at);
            posting.tf += weight;
        }
        for &id in cue.phrase_ids.iter().flatten() {
            push_once(&mut lookup.entry(id).or_default().cues, at);
        }
    }
    lookup
}

pub(super) struct Doc {
    pub(super) cues: Vec<Cue>,
    lookup: BTreeMap<usize, Posting>,
    length: f64,
}

impl Doc {
    fn new(cues: Vec<Cue>) -> Doc {
        let mut length = 0.0;
        for cue in &cues {
            let weight = cue.field.weight();
            for _ in &cue.terms {
                length += weight;
            }
        }
        Doc {
            lookup: cue_lookup(&cues),
            cues,
            length,
        }
    }

    fn holders(&self, id: Option<usize>) -> &[usize] {
        self.posting(id).map_or(&[], |p| p.cues.as_slice())
    }

    pub(super) fn posting(&self, id: Option<usize>) -> Option<&Posting> {
        self.lookup.get(&id?)
    }

    pub(super) fn word_cues<'d>(&'d self, posting: &'d Posting) -> impl Iterator<Item = &'d Cue> {
        posting.word_cues.iter().map(|&at| &self.cues[at])
    }

    pub(super) fn cues_holding<'d, 't>(
        &'d self,
        first: Option<usize>,
        term: &'t [String],
    ) -> impl Iterator<Item = &'d Cue> + use<'d, 't> {
        self.holders(first)
            .iter()
            .map(|&at| &self.cues[at])
            .filter(move |c| c.holds_term(term))
    }

    pub(super) fn cues_touching<'d>(
        &'d self,
        ids: &[Option<usize>],
    ) -> impl Iterator<Item = &'d Cue> {
        let mut at: Vec<usize> = ids
            .iter()
            .flat_map(|&id| self.holders(id).iter().copied())
            .collect();
        at.sort_unstable();
        at.dedup();
        at.into_iter().map(|at| &self.cues[at])
    }

    pub(super) fn term_frequency(&self, id: Option<usize>) -> f64 {
        self.posting(id).map_or(0.0, |p| p.tf)
    }

    fn word_ids(&self) -> impl Iterator<Item = usize> + '_ {
        self.lookup
            .iter()
            .filter(|(_, p)| !p.word_cues.is_empty())
            .map(|(&id, _)| id)
    }
}

fn postings(docs: &BTreeMap<String, Doc>, words: usize) -> Vec<Vec<usize>> {
    let mut postings: Vec<Vec<usize>> = vec![Vec::new(); words];
    for (at, doc) in docs.values().enumerate() {
        for &id in doc.lookup.keys() {
            postings[id].push(at);
        }
    }
    postings
}

pub(super) struct Corpus {
    pub(super) docs: BTreeMap<String, Doc>,
    postings: Vec<Vec<usize>>,
    df: Vec<usize>,
    phrase_df: BTreeMap<Vec<String>, usize>,
    mean_length: f64,
}

fn domain_of(id: &str) -> &str {
    id.split_once('-').map_or(id, |(domain, _)| domain)
}

pub(super) struct UnnamedDomains<'c> {
    prefixes: BTreeSet<&'c str>,
}

impl UnnamedDomains<'_> {
    pub(super) fn holds(&self, graph: &SkillGraph, id: &str, query: &Query) -> bool {
        let category = graph
            .skills
            .get(id)
            .and_then(|node| node.logic.as_ref())
            .map(|logic| logic.category());
        match category {
            Some(category) => {
                !UNDAMPED_CATEGORIES.contains(&category) && !query.holds_all(category.as_str())
            }
            None => self.prefixes.contains(domain_of(id)),
        }
    }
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
        let mut df = vec![0; folder.word_count()];
        let mut phrase_df = BTreeMap::new();
        for doc in docs.values() {
            for id in doc.word_ids() {
                df[id] += 1;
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
            postings: postings(&docs, folder.word_count()),
            docs,
            df,
            phrase_df,
            mean_length,
        }
    }

    pub(super) fn holds_term(&self, first: Option<usize>, term: &[String]) -> bool {
        self.docs
            .values()
            .any(|d| d.cues_holding(first, term).next().is_some())
    }

    pub(super) fn touched(&self, query: &Query) -> Vec<bool> {
        let mut touched = vec![false; self.docs.len()];
        let unit_ids = query.ids.units.iter().flat_map(|u| {
            u.words
                .iter()
                .chain(u.alternatives.iter().flat_map(|term| term.first()))
        });
        for id in unit_ids.chain(&query.ids.sequence).flatten() {
            for &at in &self.postings[*id] {
                touched[at] = true;
            }
        }
        touched
    }

    fn rarity(&self, holders: usize) -> f64 {
        let n = self.docs.len() as f64;
        let df = holders as f64;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    pub(super) fn unnamed_domains(&self, query: &Query) -> UnnamedDomains<'_> {
        let mut skills: BTreeMap<&str, usize> = BTreeMap::new();
        for id in self.docs.keys() {
            *skills.entry(domain_of(id)).or_default() += 1;
        }
        skills.retain(|domain, count| {
            *count >= DOMAIN_MIN_SKILLS && !query.sequence.iter().any(|w| w == domain)
        });
        UnnamedDomains {
            prefixes: skills.into_keys().collect(),
        }
    }

    pub(super) fn word_rarity(&self, id: Option<usize>) -> f64 {
        self.rarity(id.map_or(0, |id| self.df[id]))
    }

    pub(super) fn phrase_rarity(&self, phrase: &[String]) -> f64 {
        self.rarity(self.phrase_df.get(phrase).copied().unwrap_or(0))
    }

    pub(super) fn length_norm(&self, doc: &Doc) -> f64 {
        1.0 - B + B * doc.length / self.mean_length
    }
}
