use std::collections::BTreeMap;

use serde::Serialize;

use super::index::{Cue, Index};
use super::tokenize::Query;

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
    raw: f64,
    pub(super) weighted: f64,
    pub(super) words: Vec<String>,
}

#[derive(Default)]
pub(super) struct Lexical {
    pub(super) raw: f64,
    pub(super) weighted: f64,
    pub(super) reason: Vec<(String, CueMatch)>,
}

fn best_cue<'c>(cues: &'c [Cue], word: &str) -> Option<&'c Cue> {
    cues.iter()
        .filter(|c| c.words.contains(word))
        .fold(None, |best: Option<&Cue>, c| match best {
            Some(b) if b.kind.weight() >= c.kind.weight() => Some(b),
            _ => Some(c),
        })
}

pub(super) fn lexical(index: &Index, cues: &[Cue], query: &Query) -> Lexical {
    let mut matches: BTreeMap<&str, CueMatch> = BTreeMap::new();
    for word in &query.words {
        let Some(cue) = best_cue(cues, word) else {
            continue;
        };
        let m = matches.entry(cue.label.as_str()).or_default();
        m.raw += cue.kind.weight();
        m.weighted += cue.kind.weight() * index.specificity(word);
        m.words.push(word.clone());
    }
    for cue in cues
        .iter()
        .filter(|c| c.kind.has_phrase() && query.holds_phrase(&c.phrase))
    {
        let m = matches.entry(cue.label.as_str()).or_default();
        m.raw += cue.phrase.len() as f64;
        m.weighted += cue.kind.weight() * index.phrase_specificity(&cue.phrase);
        m.words.push(format!("\"{}\"", cue.phrase.join(" ")));
    }
    let mut out = Lexical::default();
    for (label, m) in matches {
        out.raw += m.raw;
        out.weighted += m.weighted;
        out.reason.push((label.to_owned(), m));
    }
    out.weighted /= query.words.len().max(1) as f64;
    out.reason
        .sort_by(|a, b| b.1.weighted.total_cmp(&a.1.weighted).then(a.0.cmp(&b.0)));
    out
}
