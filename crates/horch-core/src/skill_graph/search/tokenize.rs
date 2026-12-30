use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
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

pub(super) fn is_whole_id(query: &str, id: &str) -> bool {
    fn words(text: &str) -> impl Iterator<Item = String> + '_ {
        text.split(|c: char| c.is_whitespace() || c == '-')
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase)
    }
    words(query).eq(words(id))
}

pub(super) fn expanded(tokens: &[String]) -> Vec<String> {
    tokens
        .iter()
        .flat_map(|t| t.split('-').filter(|p| !p.is_empty()).map(str::to_owned))
        .collect()
}

const ENDINGS: [(&str, &str, usize); 5] = [
    ("ies", "y", 2),
    ("s", "", 2),
    ("es", "", 3),
    ("ing", "", 3),
    ("ed", "", 3),
];

pub(super) struct Folder {
    vocabulary: BTreeSet<String>,
    ids: BTreeSet<String>,
    exceptions: BTreeSet<(String, String)>,
    folded: BTreeMap<String, (String, Option<usize>)>,
    word_ids: BTreeMap<String, usize>,
}

impl Folder {
    pub(super) fn new(
        vocabulary: BTreeSet<String>,
        ids: BTreeSet<String>,
        exceptions: BTreeSet<(String, String)>,
    ) -> Folder {
        let mut folder = Folder {
            vocabulary,
            ids,
            exceptions,
            folded: BTreeMap::new(),
            word_ids: BTreeMap::new(),
        };
        let folded: Vec<String> = folder
            .vocabulary
            .iter()
            .map(|word| folder.fold_uncached(word))
            .collect();
        let mut known: Vec<&String> = folder.vocabulary.iter().chain(&folded).collect();
        known.sort_unstable();
        known.dedup();
        folder.word_ids = known
            .into_iter()
            .enumerate()
            .map(|(id, word)| (word.clone(), id))
            .collect();
        folder.folded = folder
            .vocabulary
            .iter()
            .zip(folded)
            .map(|(word, stem)| {
                let id = folder.word_id(&stem);
                (word.clone(), (stem, id))
            })
            .collect();
        folder
    }

    pub(super) fn fold_with_id(&self, word: &str) -> (String, Option<usize>) {
        match self.folded.get(word) {
            Some((stem, id)) => (stem.clone(), *id),
            None => {
                let stem = self.fold_uncached(word);
                let id = self.word_id(&stem);
                (stem, id)
            }
        }
    }

    pub(super) fn word_id(&self, word: &str) -> Option<usize> {
        self.word_ids.get(word).copied()
    }

    pub(super) fn word_count(&self) -> usize {
        self.word_ids.len()
    }

    fn word_ids(&self, words: &[String]) -> Vec<Option<usize>> {
        words.iter().map(|w| self.word_id(w)).collect()
    }

    fn is_fold(&self, word: &str, stem: &str) -> bool {
        self.vocabulary.contains(stem)
            && !self
                .exceptions
                .contains(&(word.to_owned(), stem.to_owned()))
    }

    pub(super) fn fold(&self, word: &str) -> String {
        match self.folded.get(word) {
            Some((stem, _)) => stem.clone(),
            None => self.fold_uncached(word),
        }
    }

    fn fold_uncached(&self, word: &str) -> String {
        if word.contains('-') || self.ids.contains(word) {
            return word.to_owned();
        }
        ENDINGS
            .iter()
            .filter_map(|(ending, with, shortest)| {
                let stem = word.strip_suffix(ending).filter(|s| s.len() >= *shortest)?;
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
    pub(super) conditions: BTreeMap<String, Vec<String>>,
}

impl Language {
    fn words_of<'l>(&'l self, text: &str) -> Cow<'l, [String]> {
        match self.conditions.get(text) {
            Some(words) => Cow::Borrowed(words),
            None => Cow::Owned(self.folder.words(text)),
        }
    }
}

pub(super) struct UnitIds {
    pub(super) words: Vec<Option<usize>>,
    pub(super) alternatives: Vec<Vec<Option<usize>>>,
}

pub(super) struct QueryIds {
    pub(super) words: Vec<Option<usize>>,
    pub(super) sequence: Vec<Option<usize>>,
    pub(super) units: Vec<UnitIds>,
}

impl QueryIds {
    fn new(
        folder: &Folder,
        words: &BTreeSet<String>,
        sequence: &[String],
        units: &[Unit],
    ) -> QueryIds {
        QueryIds {
            words: words.iter().map(|w| folder.word_id(w)).collect(),
            sequence: folder.word_ids(sequence),
            units: units
                .iter()
                .map(|u| UnitIds {
                    words: folder.word_ids(&u.words),
                    alternatives: u.alternatives.iter().map(|t| folder.word_ids(t)).collect(),
                })
                .collect(),
        }
    }
}

pub(super) struct Query {
    pub(super) words: BTreeSet<String>,
    pub(super) sequence: Vec<String>,
    pub(super) units: Vec<Unit>,
    pub(super) ids: QueryIds,
    language: Arc<Language>,
}

impl Query {
    pub(super) fn new(text: &str, language: &Arc<Language>) -> Query {
        let tokens = tokenize(text);
        let sequence = language.folder.fold_all(&expanded(&tokens));
        let words: BTreeSet<String> = language.folder.fold_all(&tokens).into_iter().collect();
        let units = language.synonyms.units(&words, &sequence);
        Query {
            ids: QueryIds::new(&language.folder, &words, &sequence, &units),
            units,
            words,
            sequence,
            language: Arc::clone(language),
        }
    }

    pub(super) fn holds_phrase(&self, phrase: &[String]) -> bool {
        phrase.len() >= 2 && self.sequence.windows(phrase.len()).any(|w| w == phrase)
    }

    pub(super) fn holds_all(&self, text: &str) -> bool {
        let words = self.language.words_of(text);
        !words.is_empty() && words.iter().all(|w| self.words.contains(w))
    }
}
