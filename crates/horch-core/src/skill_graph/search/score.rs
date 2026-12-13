use std::collections::BTreeMap;

use serde::Serialize;

use super::index::{Corpus, Cue, Doc};
use super::params::{K1, SYNONYM_DISCOUNT};
use super::synonyms::Unit;
use super::tokenize::{Query, UnitIds};
use super::Detail;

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
    pub(super) query_share: f64,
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

fn score_with_tf(corpus: &Corpus, doc: &Doc, id: Option<usize>, tf: f64) -> f64 {
    corpus.word_rarity(id) * saturate(tf / corpus.length_norm(doc))
}

fn word_score(corpus: &Corpus, doc: &Doc, id: Option<usize>) -> f64 {
    score_with_tf(corpus, doc, id, doc.term_frequency(id))
}

fn phrase_bonus(corpus: &Corpus, cue: &Cue) -> f64 {
    cue.field.weight() * corpus.phrase_rarity(&cue.phrase)
}

fn heaviest<'d>(cues: impl Iterator<Item = &'d Cue>) -> Option<&'d Cue> {
    cues.fold(None, |best: Option<&Cue>, c| match best {
        Some(b) if b.field.weight() >= c.field.weight() => Some(b),
        _ => Some(c),
    })
}

fn first_id(ids: &[Option<usize>]) -> Option<usize> {
    ids.first().copied().flatten()
}

struct UnitHit<'d> {
    cue: &'d Cue,
    score: f64,
    text: String,
    key: bool,
    words: usize,
}

fn exact_hits<'d>(corpus: &Corpus, doc: &'d Doc, unit: &Unit, ids: &UnitIds) -> Vec<UnitHit<'d>> {
    unit.words
        .iter()
        .zip(&ids.words)
        .filter_map(|(word, &id)| {
            let posting = doc.posting(id)?;
            Some(UnitHit {
                cue: heaviest(doc.word_cues(posting))?,
                score: score_with_tf(corpus, doc, id, posting.tf),
                text: word.clone(),
                key: doc.word_cues(posting).any(|c| c.field.is_key()),
                words: 1,
            })
        })
        .collect()
}

fn synonym_hit<'d>(
    corpus: &Corpus,
    doc: &'d Doc,
    unit: &Unit,
    ids: &UnitIds,
) -> Option<UnitHit<'d>> {
    unit.alternatives
        .iter()
        .zip(&ids.alternatives)
        .filter_map(|(term, term_ids)| {
            let score: f64 = term_ids.iter().map(|&id| word_score(corpus, doc, id)).sum();
            let first = first_id(term_ids);
            Some(UnitHit {
                cue: heaviest(doc.cues_holding(first, term))?,
                score: SYNONYM_DISCOUNT * score,
                text: format!("{} as {}", unit.label, term.join(" ")),
                key: doc.cues_holding(first, term).any(|c| c.field.is_key()),
                words: unit.words.len(),
            })
        })
        .max_by(|a, b| a.score.total_cmp(&b.score).then(b.text.cmp(&a.text)))
}

fn unit_hits<'d>(corpus: &Corpus, doc: &'d Doc, unit: &Unit, ids: &UnitIds) -> Vec<UnitHit<'d>> {
    let exact = exact_hits(corpus, doc, unit, ids);
    let exact_score: f64 = exact.iter().map(|h| h.score).sum();
    match synonym_hit(corpus, doc, unit, ids) {
        Some(synonym) if synonym.score > exact_score => vec![synonym],
        Some(_) | None => exact,
    }
}

fn record<'d>(
    matches: &mut Option<BTreeMap<&'d str, CueMatch>>,
    cue: &'d Cue,
    score: f64,
    text: impl FnOnce() -> String,
) {
    if let Some(matches) = matches {
        let m = matches.entry(cue.label.as_str()).or_default();
        m.score += score;
        m.words.push(text());
    }
}

pub(super) fn text_match(corpus: &Corpus, doc: &Doc, query: &Query, detail: Detail) -> TextMatch {
    let mut out = TextMatch::default();
    let mut matches = (detail == Detail::Reasons).then(BTreeMap::new);
    let (mut held, mut asked) = (0.0, 0.0);
    for (unit, ids) in query.units.iter().zip(&query.ids.units) {
        let rarity: f64 = ids.words.iter().map(|&id| corpus.word_rarity(id)).sum();
        asked += rarity;
        for hit in unit_hits(corpus, doc, unit, ids) {
            held += rarity * hit.words as f64 / unit.words.len() as f64;
            out.matched += hit.words;
            out.words += hit.score;
            out.key_match |= hit.key;
            out.key_matched += if hit.key { hit.words } else { 0 };
            record(&mut matches, hit.cue, hit.score, || hit.text);
        }
    }
    if asked > 0.0 {
        out.query_share = held / asked;
    }
    for cue in doc
        .cues_touching(&query.ids.sequence)
        .filter(|c| c.has_phrase() && query.holds_phrase(&c.phrase))
    {
        let bonus = phrase_bonus(corpus, cue);
        out.phrases += bonus;
        record(&mut matches, cue, bonus, || {
            format!("\"{}\"", cue.phrase.join(" "))
        });
    }
    out.reason = matches
        .unwrap_or_default()
        .into_iter()
        .map(|(label, m)| (label.to_owned(), m))
        .collect();
    out.reason
        .sort_by(|a, b| b.1.score.total_cmp(&a.1.score).then(a.0.cmp(&b.0)));
    out
}
