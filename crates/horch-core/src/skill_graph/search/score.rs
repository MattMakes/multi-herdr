use std::collections::BTreeMap;

use serde::Serialize;

use super::index::{Corpus, Cue, Doc};
use super::params::K1;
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

fn best_cue<'c>(cues: &'c [Cue], word: &str) -> Option<&'c Cue> {
    cues.iter()
        .filter(|c| c.holds(word))
        .fold(None, |best: Option<&Cue>, c| match best {
            Some(b) if b.field.weight() >= c.field.weight() => Some(b),
            _ => Some(c),
        })
}

pub(super) fn text_match(corpus: &Corpus, doc: &Doc, query: &Query) -> TextMatch {
    let mut out = TextMatch::default();
    let mut matches: BTreeMap<&str, CueMatch> = BTreeMap::new();
    for word in &query.words {
        let Some(cue) = best_cue(&doc.cues, word) else {
            continue;
        };
        let score = word_score(corpus, doc, word);
        out.words += score;
        out.matched += 1;
        out.key_match |= doc.cues.iter().any(|c| c.field.is_key() && c.holds(word));
        let m = matches.entry(cue.label.as_str()).or_default();
        m.score += score;
        m.words.push(word.clone());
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
