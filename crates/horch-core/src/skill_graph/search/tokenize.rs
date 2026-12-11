use std::collections::BTreeSet;
use std::sync::Arc;

use super::synonyms::{Synonyms, Unit};

const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "an", "and", "any", "are", "as", "at", "be", "been",
    "but", "by", "can", "do", "does", "for", "from", "has", "have", "how", "i", "if", "in", "into",
    "is", "it", "its", "me", "my", "no", "not", "of", "on", "or", "our", "should", "so", "some",
    "than", "that", "the", "their", "them", "then", "there", "these", "this", "those", "to", "too",
    "up", "us", "was", "we", "were", "what", "when", "where", "which", "while", "who", "why",
    "will", "with", "would", "you", "your", "again", "against", "because", "before", "behind",
    "being", "between", "both", "could", "did", "done", "during", "each", "every", "first", "had",
    "he", "her", "here", "his", "just", "left", "made", "make", "may", "might", "more", "most",
    "must", "new", "now", "only", "other", "out", "over", "own", "per", "same", "second", "she",
    "shall", "still", "such", "they", "through", "under", "until", "used", "very", "via", "within",
    "without", "yet",
];

pub fn tokenize(text: &str) -> Vec<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .map(|t| t.trim_matches('-'))
        .filter(|t| !t.is_empty() && !STOP_WORDS.contains(t))
        .filter(|t| !t.bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .collect()
}

pub(super) fn expanded(tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .flat_map(|t| t.split('-').filter(|p| !p.is_empty()).map(str::to_owned))
        .collect()
}

const ENDINGS: [(&str, &str); 5] = [("ies", "y"), ("s", ""), ("es", ""), ("ing", ""), ("ed", "")];

pub(super) struct Folder {
    vocabulary: BTreeSet<String>,
    ids: BTreeSet<String>,
    exceptions: BTreeSet<(String, String)>,
}

impl Folder {
    pub(super) fn new(
        vocabulary: BTreeSet<String>,
        ids: BTreeSet<String>,
        exceptions: BTreeSet<(String, String)>,
    ) -> Folder {
        Folder {
            vocabulary,
            ids,
            exceptions,
        }
    }

    fn is_fold(&self, word: &str, stem: &str) -> bool {
        self.vocabulary.contains(stem)
            && !self
                .exceptions
                .contains(&(word.to_owned(), stem.to_owned()))
    }

    pub(super) fn fold(&self, word: &str) -> String {
        if word.contains('-') || self.ids.contains(word) {
            return word.to_owned();
        }
        ENDINGS
            .iter()
            .filter_map(|(ending, with)| {
                let stem = word.strip_suffix(ending).filter(|s| !s.is_empty())?;
                Some(format!("{stem}{with}"))
            })
            .find(|stem| self.is_fold(word, stem))
            .unwrap_or_else(|| word.to_owned())
    }

    pub(super) fn fold_all(&self, words: &[String]) -> Vec<String> {
        words.iter().map(|w| self.fold(w)).collect()
    }

    pub(super) fn words(&self, text: &str) -> Vec<String> {
        self.fold_all(&tokenize(text))
    }
}

pub(super) struct Language {
    pub(super) folder: Folder,
    pub(super) synonyms: Synonyms,
}

pub(super) struct Query {
    pub(super) words: BTreeSet<String>,
    pub(super) sequence: Vec<String>,
    pub(super) units: Vec<Unit>,
    language: Arc<Language>,
}

impl Query {
    pub(super) fn new(text: &str, language: &Arc<Language>) -> Query {
        let tokens = tokenize(text);
        let sequence = language.folder.fold_all(&expanded(&tokens));
        let words: BTreeSet<String> = language.folder.fold_all(&tokens).into_iter().collect();
        Query {
            units: language.synonyms.units(&words, &sequence),
            words,
            sequence,
            language: Arc::clone(language),
        }
    }

    pub(super) fn holds_phrase(&self, phrase: &[String]) -> bool {
        phrase.len() >= 2 && self.sequence.windows(phrase.len()).any(|w| w == phrase)
    }

    pub(super) fn holds_all(&self, text: &str) -> bool {
        let words = self.language.folder.words(text);
        !words.is_empty() && words.iter().all(|w| self.words.contains(w))
    }
}
