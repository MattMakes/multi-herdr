use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use horch_marketplace::yaml;
use serde::Deserialize;

use super::super::loader::Inputs;
use super::super::schema::SCHEMA_VERSION;
use super::super::validate::{LogicWarning, LogicWarningKind, ValidationProblem};
use super::tokenize::{tokenize, Folder};
use super::Searcher;

const BUNDLED_PATH: &str = "crates/horch-core/src/skill_graph/synonyms.yaml";
const BUNDLED_TEXT: &str = include_str!("../synonyms.yaml");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordListSource {
    pub path: PathBuf,
    pub text: String,
}

impl WordListSource {
    pub fn new(path: &Path, text: &str) -> WordListSource {
        WordListSource {
            path: path.to_path_buf(),
            text: text.to_owned(),
        }
    }

    pub fn bundled() -> WordListSource {
        WordListSource::new(Path::new(BUNDLED_PATH), BUNDLED_TEXT)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordListFile {
    schema_version: u32,
    synonyms: Vec<Vec<String>>,
    fold_exceptions: Vec<Vec<String>>,
}

struct Entry {
    line: usize,
    terms: Vec<String>,
}

#[derive(Default)]
pub(super) struct WordLists {
    groups: Vec<Entry>,
    exceptions: Vec<Entry>,
}

impl WordLists {
    pub(super) fn exception_pairs(&self) -> BTreeSet<(String, String)> {
        self.exceptions
            .iter()
            .filter_map(|e| match e.terms.as_slice() {
                [word, stem] => Some((word.clone(), stem.clone())),
                _ => None,
            })
            .collect()
    }
}

fn entry_lines(text: &str, section: &str) -> Vec<usize> {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|l| l.starts_with(&format!("{section}:")))
    else {
        return Vec::new();
    };
    let body: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .take_while(|(_, l)| l.is_empty() || l.starts_with([' ', '-']))
        .map(|(i, l)| (i + 1, *l))
        .filter(|(_, l)| l.trim_start().starts_with("- "))
        .collect();
    let indent = body
        .iter()
        .map(|(_, l)| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    body.into_iter()
        .filter(|(_, l)| l.len() - l.trim_start().len() == indent)
        .map(|(n, _)| n)
        .collect()
}

fn entries(text: &str, section: &str, lists: Vec<Vec<String>>) -> Vec<Entry> {
    let lines = entry_lines(text, section);
    lists
        .into_iter()
        .enumerate()
        .map(|(i, terms)| Entry {
            line: lines.get(i).copied().unwrap_or(1),
            terms,
        })
        .collect()
}

fn key_line(text: &str, key: &str) -> usize {
    text.lines()
        .position(|l| l.starts_with(&format!("{key}:")))
        .map_or(1, |i| i + 1)
}

pub(super) struct Loaded {
    pub(super) lists: WordLists,
    pub(super) problems: Vec<ValidationProblem>,
}

struct Checker<'a> {
    path: &'a Path,
    problems: Vec<ValidationProblem>,
}

impl Checker<'_> {
    fn push(&mut self, line: usize, message: String) {
        self.problems
            .push(ValidationProblem::new(self.path, line, message));
    }

    fn survives(&mut self, line: usize, what: &str, term: &str) {
        let tokens = tokenize(term).join(" ");
        if tokens != term {
            self.push(
                line,
                format!("{what} '{term}' does not survive the tokenizer: it becomes '{tokens}'"),
            );
        }
    }

    fn groups(&mut self, groups: &[Entry]) {
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, group) in groups.iter().enumerate() {
            if group.terms.len() < 2 {
                self.push(
                    group.line,
                    format!(
                        "synonym group '{}' has {} term; a group needs at least 2 terms",
                        group.terms.join(", "),
                        group.terms.len()
                    ),
                );
            }
            for term in &group.terms {
                self.survives(group.line, "synonym term", term);
                match seen.insert(term, index) {
                    Some(earlier) if earlier != index => {
                        self.push(group.line, format!("synonym term '{term}' is in 2 groups"))
                    }
                    Some(_) => self.push(
                        group.line,
                        format!("synonym term '{term}' is twice in 1 group"),
                    ),
                    None => {}
                }
            }
        }
    }

    fn exceptions(&mut self, pairs: &[Entry]) {
        let mut seen: BTreeSet<&[String]> = BTreeSet::new();
        for pair in pairs {
            if pair.terms.len() != 2 {
                self.push(
                    pair.line,
                    format!(
                        "fold exception '{}' has {} word(s); a pair needs 2 words",
                        pair.terms.join(", "),
                        pair.terms.len()
                    ),
                );
            }
            for word in &pair.terms {
                self.survives(pair.line, "fold exception word", word);
                if word.contains(' ') {
                    self.push(
                        pair.line,
                        format!("fold exception word '{word}' is not 1 word"),
                    );
                }
            }
            if !seen.insert(&pair.terms) {
                self.push(
                    pair.line,
                    format!("fold exception '{}' is listed twice", pair.terms.join(", ")),
                );
            }
        }
    }
}

pub(super) fn load(source: &WordListSource) -> Loaded {
    let mut checker = Checker {
        path: &source.path,
        problems: Vec::new(),
    };
    let file: WordListFile = match yaml::from_str(&source.text) {
        Ok(file) => file,
        Err(e) => {
            let line = yaml::line_of(&e);
            checker.push(line, format!("the word lists do not parse: {e}"));
            return Loaded {
                lists: WordLists::default(),
                problems: checker.problems,
            };
        }
    };
    if file.schema_version != SCHEMA_VERSION {
        checker.push(
            key_line(&source.text, "schema_version"),
            format!(
                "schema_version {} is not supported; use {SCHEMA_VERSION}",
                file.schema_version
            ),
        );
    }
    let lists = WordLists {
        groups: entries(&source.text, "synonyms", file.synonyms),
        exceptions: entries(&source.text, "fold_exceptions", file.fold_exceptions),
    };
    checker.groups(&lists.groups);
    checker.exceptions(&lists.exceptions);
    let problems = checker.problems;
    Loaded {
        lists: if problems.is_empty() {
            lists
        } else {
            WordLists::default()
        },
        problems,
    }
}

pub(super) struct Unit {
    pub(super) words: Vec<String>,
    pub(super) label: String,
    pub(super) alternatives: Vec<Vec<String>>,
}

pub(super) struct Synonyms {
    groups: Vec<Vec<Vec<String>>>,
}

impl Synonyms {
    pub(super) fn new(lists: &WordLists, folder: &Folder) -> Synonyms {
        Synonyms {
            groups: lists
                .groups
                .iter()
                .map(|g| g.terms.iter().map(|t| folder.words(t)).collect())
                .collect(),
        }
    }

    fn alternatives(&self, term: &[String]) -> Vec<Vec<String>> {
        self.groups
            .iter()
            .find(|g| g.iter().any(|t| t == term))
            .map(|g| g.iter().filter(|t| *t != term).cloned().collect())
            .unwrap_or_default()
    }

    fn phrases_in(&self, sequence: &[String]) -> Vec<Vec<String>> {
        let mut found: Vec<Vec<String>> = self
            .groups
            .iter()
            .flatten()
            .filter(|t| t.len() >= 2 && sequence.windows(t.len()).any(|w| w == t.as_slice()))
            .cloned()
            .collect();
        found.sort();
        found.dedup();
        found
    }

    pub(super) fn units(&self, words: &BTreeSet<String>, sequence: &[String]) -> Vec<Unit> {
        let mut covered: BTreeSet<String> = BTreeSet::new();
        let mut units = Vec::new();
        for phrase in self.phrases_in(sequence) {
            if phrase.iter().any(|w| covered.contains(w)) {
                continue;
            }
            covered.extend(phrase.iter().cloned());
            units.push(Unit {
                label: phrase.join(" "),
                alternatives: self.alternatives(&phrase),
                words: phrase,
            });
        }
        for word in words.iter().filter(|w| !covered.contains(*w)) {
            units.push(Unit {
                words: vec![word.clone()],
                label: word.clone(),
                alternatives: self.alternatives(std::slice::from_ref(word)),
            });
        }
        units
    }
}

pub(crate) struct WordListReport {
    pub(crate) problems: Vec<ValidationProblem>,
    pub(crate) warnings: Vec<LogicWarning>,
}

pub(crate) fn check_word_lists(inputs: &Inputs) -> WordListReport {
    let source = &inputs.word_lists;
    let loaded = load(source);
    if !loaded.problems.is_empty() || !inputs.catalog_corpus {
        return WordListReport {
            problems: loaded.problems,
            warnings: Vec::new(),
        };
    }
    let searcher = Searcher::new(inputs);
    let mut warnings = Vec::new();
    let entries = loaded.lists.groups.iter().chain(&loaded.lists.exceptions);
    for entry in entries {
        for term in entry.terms.iter().filter(|t| !searcher.holds_term(t)) {
            warnings.push(LogicWarning {
                file: source.path.clone(),
                line: entry.line,
                kind: LogicWarningKind::UnheldTerm,
                message: format!("term '{term}' is in no skill and no teammate"),
            });
        }
    }
    WordListReport {
        problems: Vec::new(),
        warnings,
    }
}
