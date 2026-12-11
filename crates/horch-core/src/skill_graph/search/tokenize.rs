use std::collections::BTreeSet;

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

pub(super) struct Query {
    pub(super) words: BTreeSet<String>,
    pub(super) sequence: Vec<String>,
}

impl Query {
    pub(super) fn new(text: &str) -> Query {
        let tokens = tokenize(text);
        Query {
            sequence: expanded(&tokens),
            words: tokens.into_iter().collect(),
        }
    }

    pub(super) fn holds_phrase(&self, phrase: &[String]) -> bool {
        phrase.len() >= 2 && self.sequence.windows(phrase.len()).any(|w| w == phrase)
    }

    pub(super) fn holds_all(&self, text: &str) -> bool {
        let words = tokenize(text);
        !words.is_empty() && words.iter().all(|w| self.words.contains(w))
    }
}
