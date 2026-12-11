use std::collections::BTreeMap;

use serde::Serialize;

use super::index::{Corpus, Cue, Doc};
use super::params::{K1, SYNONYM_DISCOUNT};
use super::synonyms::Unit;
use super::tokenize::Query;

const REASON_CUES: usize = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct ScoreBreakdown {
    pub lexical: f64,
    pub specificity: f64,
    pub graph: f64,
    pub persona: f64,
    pub project: f64,
}

impl ScoreBreakdown {
    pub fn total(&self) -> f64 {
        self.lexical + self.specificity + self.graph + self.persona + self.project
    }

    pub(super) fn text(&self) -> f64 {
        self.lexical + self.specificity
    }

    pub(super) fn seed(&self) -> f64 {
        self.lexical + self.specificity + self.persona + self.project
    }

    pub(super) fn add_scaled(&mut self, other: &ScoreBreakdown, factor: f64) {
        self.lexical += other.lexical * factor;
        self.specificity += other.specificity * factor;
        self.graph += other.graph * factor;
        self.persona += other.persona * factor;
        self.project += other.project * factor;
    }
}

#[derive(Default)]
pub(super) struct CueMatch {
    score: f64,
    words: Vec<String>,
}

#[derive(Default)]
pub(super) struct TextMatch {
    pub(super) words: f64,
    pub(super) phrases: f64,
    pub(super) matched: usize,
    pub(super) key_match: bool,
    pub(super) key_matched: usize,
    reason: Vec<(String, CueMatch)>,
}

impl TextMatch {
    pub(super) fn reasons(&self) -> impl Iterator<Item = String> + '_ {
        self.reason
            .iter()
            .take(REASON_CUES)
            .map(|(label, m)| format!("{label} matches {}", m.words.join(", ")))
    }
}

fn saturate(tf: f64) -> f64 {
    tf * (K1 + 1.0) / (tf + K1)
}

fn word_score(corpus: &Corpus, doc: &Doc, word: &str) -> f64 {
    let tf = doc.term_frequency(word) / corpus.length_norm(doc);
    corpus.word_rarity(word) * saturate(tf)
}

fn phrase_bonus(corpus: &Corpus, cue: &Cue) -> f64 {
    cue.field.weight() * corpus.phrase_rarity(&cue.phrase)
}

fn best_cue<'c>(cues: &'c [Cue], term: &[String]) -> Option<&'c Cue> {
    cues.iter()
        .filter(|c| c.holds_term(term))
        .fold(None, |best: Option<&Cue>, c| match best {
            Some(b) if b.field.weight() >= c.field.weight() => Some(b),
            _ => Some(c),
        })
}

struct UnitHit<'d> {
    cue: &'d Cue,
    score: f64,
    text: String,
    key: bool,
    words: usize,
}

fn exact_hits<'d>(corpus: &Corpus, doc: &'d Doc, unit: &Unit) -> Vec<UnitHit<'d>> {
    unit.words
        .iter()
        .filter_map(|word| {
            Some(UnitHit {
                cue: best_cue(&doc.cues, std::slice::from_ref(word))?,
                score: word_score(corpus, doc, word),
                text: word.clone(),
                key: doc.cues.iter().any(|c| c.field.is_key() && c.holds(word)),
                words: 1,
            })
        })
        .collect()
}

fn synonym_hit<'d>(corpus: &Corpus, doc: &'d Doc, unit: &Unit) -> Option<UnitHit<'d>> {
    unit.alternatives
        .iter()
        .filter_map(|term| {
            let score: f64 = term.iter().map(|w| word_score(corpus, doc, w)).sum();
            Some(UnitHit {
                cue: best_cue(&doc.cues, term)?,
                score: SYNONYM_DISCOUNT * score,
                text: format!("{} as {}", unit.label, term.join(" ")),
                key: doc
                    .cues
                    .iter()
                    .any(|c| c.field.is_key() && c.holds_term(term)),
                words: unit.words.len(),
            })
        })
        .max_by(|a, b| a.score.total_cmp(&b.score).then(b.text.cmp(&a.text)))
}

fn unit_hits<'d>(corpus: &Corpus, doc: &'d Doc, unit: &Unit) -> Vec<UnitHit<'d>> {
    let exact = exact_hits(corpus, doc, unit);
    let exact_score: f64 = exact.iter().map(|h| h.score).sum();
    match synonym_hit(corpus, doc, unit) {
        Some(synonym) if synonym.score > exact_score => vec![synonym],
        Some(_) | None => exact,
    }
}

pub(super) fn text_match(corpus: &Corpus, doc: &Doc, query: &Query) -> TextMatch {
    let mut out = TextMatch::default();
    let mut matches: BTreeMap<&str, CueMatch> = BTreeMap::new();
    for unit in &query.units {
        for hit in unit_hits(corpus, doc, unit) {
            out.matched += hit.words;
            out.words += hit.score;
            out.key_match |= hit.key;
            out.key_matched += if hit.key { hit.words } else { 0 };
            let m = matches.entry(hit.cue.label.as_str()).or_default();
            m.score += hit.score;
            m.words.push(hit.text);
        }
    }
    for cue in doc
        .cues
        .iter()
        .filter(|c| c.has_phrase() && query.holds_phrase(&c.phrase))
    {
        let bonus = phrase_bonus(corpus, cue);
        out.phrases += bonus;
        let m = matches.entry(cue.label.as_str()).or_default();
        m.score += bonus;
        m.words.push(format!("\"{}\"", cue.phrase.join(" ")));
    }
    out.reason = matches
        .into_iter()
        .map(|(label, m)| (label.to_owned(), m))
        .collect();
    out.reason
        .sort_by(|a, b| b.1.score.total_cmp(&a.1.score).then(a.0.cmp(&b.0)));
    out
}
