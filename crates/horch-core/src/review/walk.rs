use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Walkthrough {
    pub schema_version: u32,
    pub title: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spec_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decisions: Vec<Decision>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<List>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Body {
    Markdown(String),
    Blocks(Vec<Block>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Block {
    Prose(Prose),
    BeforeAfter(BeforeAfter),
    Code(Code),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prose {
    pub prose: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeforeAfter {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub options: Vec<DecisionOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionOption {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub kind: ListKind,
    pub items: Vec<ListItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListKind {
    KeepDrop,
    KeepLaterDrop,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListItem {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Choice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Keep,
    Later,
    Drop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Version { found: u32 },
    DuplicateId { kind: &'static str, id: String },
    ManyRecommended { decision: String, count: usize },
    LaterInKeepDrop { list: String, item: String },
    MissingRef { step: String, reference: String },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Version { found } => write!(
                f,
                "schema_version is {found}; the only supported version is {SCHEMA_VERSION}"
            ),
            Problem::DuplicateId { kind, id } => write!(f, "{kind} id '{id}' is used more than once"),
            Problem::ManyRecommended { decision, count } => write!(
                f,
                "decision '{decision}' has {count} recommended options; at most 1 is allowed"
            ),
            Problem::LaterInKeepDrop { list, item } => write!(
                f,
                "item '{item}' of keep_drop list '{list}' has default later; use keep_later_drop or keep or drop"
            ),
            Problem::MissingRef { step, reference } => write!(
                f,
                "step '{step}' names spec_ref '{reference}', which is not in the document"
            ),
        }
    }
}

#[derive(Debug)]
pub enum WalkError {
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    Parse {
        path: PathBuf,
        message: String,
    },
    Invalid {
        path: PathBuf,
        problems: Vec<Problem>,
    },
}

impl fmt::Display for WalkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WalkError::Read { path, source } => write!(f, "reading {}: {source}", path.display()),
            WalkError::Parse { path, message } => write!(f, "{}: {message}", path.display()),
            WalkError::Invalid { path, problems } => {
                write!(f, "{} has {} problem(s)", path.display(), problems.len())?;
                problems.iter().try_for_each(|p| write!(f, "\n- {p}"))
            }
        }
    }
}

impl std::error::Error for WalkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            WalkError::Read { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub fn sidecar_paths(file: &Path) -> [PathBuf; 2] {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    ["yaml", "json"].map(|ext| file.with_file_name(format!("{stem}.walk.{ext}")))
}

pub fn find_sidecar(file: &Path) -> Option<PathBuf> {
    sidecar_paths(file).into_iter().find(|path| path.is_file())
}

pub fn load(path: &Path) -> Result<Walkthrough, WalkError> {
    let text = std::fs::read_to_string(path).map_err(|source| WalkError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let parsed = if path.extension().is_some_and(|ext| ext == "json") {
        serde_json::from_str(&text).map_err(|e| e.to_string())
    } else {
        serde_yaml::from_str(&text).map_err(|e| e.to_string())
    };
    parsed.map_err(|message| WalkError::Parse {
        path: path.to_path_buf(),
        message,
    })
}

pub fn load_checked(path: &Path, doc_text: &str) -> Result<Walkthrough, WalkError> {
    let walk = load(path)?;
    let problems = validate(&walk, doc_text);
    if problems.is_empty() {
        Ok(walk)
    } else {
        Err(WalkError::Invalid {
            path: path.to_path_buf(),
            problems,
        })
    }
}

pub fn load_or_fallback(file: &Path, doc_text: &str) -> Result<Walkthrough, WalkError> {
    match find_sidecar(file) {
        Some(path) => load_checked(&path, doc_text),
        None => Ok(fallback(file, doc_text)),
    }
}

pub fn validate(walk: &Walkthrough, doc_text: &str) -> Vec<Problem> {
    let mut problems = Vec::new();
    if walk.schema_version != SCHEMA_VERSION {
        problems.push(Problem::Version {
            found: walk.schema_version,
        });
    }
    duplicates(
        "step",
        walk.steps.iter().map(|s| s.id.as_str()),
        &mut problems,
    );
    let decisions = walk.steps.iter().flat_map(|s| &s.decisions);
    duplicates(
        "decision",
        decisions.clone().map(|d| d.id.as_str()),
        &mut problems,
    );
    let lists = walk.steps.iter().flat_map(|s| &s.lists);
    duplicates("list", lists.clone().map(|l| l.id.as_str()), &mut problems);
    decisions.for_each(|decision| check_decision(decision, &mut problems));
    lists.for_each(|list| check_list(list, &mut problems));
    for step in &walk.steps {
        check_refs(step, doc_text, &mut problems);
    }
    problems
}

fn duplicates<'a>(
    kind: &'static str,
    ids: impl Iterator<Item = &'a str>,
    problems: &mut Vec<Problem>,
) {
    let mut seen = HashSet::new();
    let mut reported = HashSet::new();
    for id in ids {
        if !seen.insert(id) && reported.insert(id) {
            problems.push(Problem::DuplicateId {
                kind,
                id: id.to_string(),
            });
        }
    }
}

fn check_decision(decision: &Decision, problems: &mut Vec<Problem>) {
    duplicates(
        "option",
        decision.options.iter().map(|o| o.id.as_str()),
        problems,
    );
    let count = decision
        .options
        .iter()
        .filter(|o| o.recommended == Some(true))
        .count();
    if count > 1 {
        problems.push(Problem::ManyRecommended {
            decision: decision.id.clone(),
            count,
        });
    }
}

fn check_list(list: &List, problems: &mut Vec<Problem>) {
    duplicates(
        "list item",
        list.items.iter().map(|i| i.id.as_str()),
        problems,
    );
    if list.kind != ListKind::KeepDrop {
        return;
    }
    for item in list
        .items
        .iter()
        .filter(|i| i.default == Some(Choice::Later))
    {
        problems.push(Problem::LaterInKeepDrop {
            list: list.id.clone(),
            item: item.id.clone(),
        });
    }
}

fn check_refs(step: &Step, doc_text: &str, problems: &mut Vec<Problem>) {
    for reference in &step.spec_refs {
        let found = match reference.split_once("..") {
            Some((first, last)) => mentions(doc_text, first) && mentions(doc_text, last),
            None => mentions(doc_text, reference),
        };
        if !found {
            problems.push(Problem::MissingRef {
                step: step.id.clone(),
                reference: reference.clone(),
            });
        }
    }
}

fn mentions(doc_text: &str, reference: &str) -> bool {
    let reference = reference.trim();
    if reference.is_empty() {
        return false;
    }
    let word = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    doc_text.match_indices(reference).any(|(at, _)| {
        let before = doc_text[..at].chars().next_back();
        let after = doc_text[at + reference.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

pub fn fallback(file: &Path, doc_text: &str) -> Walkthrough {
    let title = doc_text
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map_or_else(|| file_title(file), str::to_string);
    let mut seen = HashSet::new();
    let mut steps: Vec<Step> = doc_text
        .lines()
        .filter_map(|line| line.strip_prefix("## "))
        .map(str::trim)
        .filter(|heading| !heading.is_empty())
        .map(|heading| plain_step(unique_id(heading, &mut seen), heading, vec![heading.into()]))
        .collect();
    if steps.is_empty() {
        steps.push(plain_step("document".into(), &title, Vec::new()));
    }
    Walkthrough {
        schema_version: SCHEMA_VERSION,
        title,
        steps,
    }
}

fn file_title(file: &Path) -> String {
    file.file_stem()
        .map_or_else(|| "document".into(), |s| s.to_string_lossy().into_owned())
}

fn plain_step(id: String, title: &str, spec_refs: Vec<String>) -> Step {
    Step {
        id,
        title: title.to_string(),
        lead: None,
        body: None,
        spec_refs,
        decisions: Vec::new(),
        lists: Vec::new(),
    }
}

fn unique_id(heading: &str, seen: &mut HashSet<String>) -> String {
    let words: Vec<String> = heading
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let base = if words.is_empty() {
        "step".to_string()
    } else {
        words.join("-")
    };
    let mut id = base.clone();
    let mut n = 2;
    while !seen.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Retry limit\n\n## Problem\n\nFU-A01 reads the limit.\nFU-A07 ends it.\n\n## Solution\n\ntext\n";

    const YAML: &str = r#"
schema_version: 1
title: Retry limit
steps:
  - id: problem
    title: The problem
    lead: Why it matters
    body: |
      Some **Markdown**.
    spec_refs: [Problem, FU-A01, "FU-A01..FU-A07"]
    decisions:
      - id: limit
        title: Where does the limit live?
        why: It changes the config.
        options:
          - id: config
            label: Config file
            summary: Only the file.
            recommended: true
          - id: env
            label: Environment
  - id: solution
    title: The solution
    body:
      - prose: A paragraph.
      - before: old
        after: new
      - code: "cargo test"
    lists:
      - id: books
        title: Books
        kind: keep_drop
        items:
          - id: clean-code
            label: Clean Code
            default: drop
            used_by: [wf-a]
            detail: More text.
      - id: flows
        kind: keep_later_drop
        items:
          - id: wf-a
            label: Flow A
            default: later
"#;

    fn sample() -> Walkthrough {
        serde_yaml::from_str(YAML).unwrap()
    }

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_valid_yaml_walkthrough_parses_every_field() {
        let walk = sample();
        assert_eq!(walk.steps.len(), 2);
        assert_eq!(
            walk.steps[0].body,
            Some(Body::Markdown("Some **Markdown**.\n".into()))
        );
        let Some(Body::Blocks(blocks)) = &walk.steps[1].body else {
            panic!("blocks expected: {:?}", walk.steps[1].body);
        };
        assert!(matches!(blocks[0], Block::Prose(_)));
        assert!(matches!(blocks[1], Block::BeforeAfter(_)));
        assert!(matches!(blocks[2], Block::Code(_)));
        assert_eq!(walk.steps[1].lists[1].kind, ListKind::KeepLaterDrop);
        assert_eq!(walk.steps[1].lists[0].items[0].used_by, ["wf-a"]);
        assert_eq!(validate(&walk, DOC), []);
    }

    #[test]
    fn the_json_form_round_trips_to_the_same_walkthrough() {
        let walk = sample();
        let json = serde_json::to_string(&walk).unwrap();
        assert!(!json.contains("null"), "{json}");
        assert_eq!(serde_json::from_str::<Walkthrough>(&json).unwrap(), walk);
    }

    #[test]
    fn an_unknown_field_is_a_parse_error() {
        let dir = tempfile::tempdir().unwrap();
        let text = YAML.replace("lead: Why it matters", "lede: Why it matters");
        let path = write(dir.path(), "spec.walk.yaml", &text);
        let error = load(&path).unwrap_err();
        assert!(matches!(error, WalkError::Parse { .. }), "{error}");
        assert!(error.to_string().contains("lede"), "{error}");
    }

    #[test]
    fn an_unknown_block_shape_or_list_kind_is_a_parse_error() {
        for text in [
            YAML.replace("- code: \"cargo test\"", "- picture: x"),
            YAML.replace("kind: keep_drop", "kind: checkbox"),
        ] {
            assert!(
                serde_yaml::from_str::<Walkthrough>(&text).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn duplicate_ids_are_reported_once_per_id() {
        let mut walk = sample();
        walk.steps[1].id = "problem".into();
        walk.steps[0].decisions[0].options[1].id = "config".into();
        walk.steps[1].lists[1].id = "books".into();
        let item = walk.steps[1].lists[0].items[0].clone();
        walk.steps[1].lists[0].items.extend([item.clone(), item]);
        let problems = validate(&walk, DOC);
        let duplicate = |kind: &'static str, id: &str| Problem::DuplicateId {
            kind,
            id: id.into(),
        };
        for expected in [
            duplicate("step", "problem"),
            duplicate("option", "config"),
            duplicate("list", "books"),
            duplicate("list item", "clean-code"),
        ] {
            assert_eq!(
                problems.iter().filter(|p| **p == expected).count(),
                1,
                "{problems:?}"
            );
        }
        assert_eq!(problems.len(), 4, "{problems:?}");
    }

    #[test]
    fn a_decision_id_used_in_two_steps_is_a_duplicate() {
        let mut walk = sample();
        walk.steps[1].decisions = walk.steps[0].decisions.clone();
        assert_eq!(
            validate(&walk, DOC),
            [Problem::DuplicateId {
                kind: "decision",
                id: "limit".into()
            }]
        );
    }

    #[test]
    fn two_recommended_options_are_refused() {
        let mut walk = sample();
        walk.steps[0].decisions[0].options[1].recommended = Some(true);
        assert_eq!(
            validate(&walk, DOC),
            [Problem::ManyRecommended {
                decision: "limit".into(),
                count: 2
            }]
        );
    }

    #[test]
    fn later_is_refused_in_a_keep_drop_list() {
        let mut walk = sample();
        walk.steps[1].lists[0].items[0].default = Some(Choice::Later);
        assert_eq!(
            validate(&walk, DOC),
            [Problem::LaterInKeepDrop {
                list: "books".into(),
                item: "clean-code".into()
            }]
        );
    }

    #[test]
    fn a_spec_ref_missing_from_the_document_is_reported() {
        let mut walk = sample();
        walk.steps[0].spec_refs = ["Problems", "FU-A0", "FU-A01..FU-A09", "", "Solution"]
            .map(String::from)
            .to_vec();
        let missing: Vec<String> = validate(&walk, DOC)
            .into_iter()
            .map(|p| match p {
                Problem::MissingRef { reference, .. } => reference,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(missing, ["Problems", "FU-A0", "FU-A01..FU-A09", ""]);
    }

    #[test]
    fn a_wrong_schema_version_is_reported() {
        let mut walk = sample();
        walk.schema_version = 2;
        assert_eq!(validate(&walk, DOC), [Problem::Version { found: 2 }]);
        assert!(Problem::Version { found: 2 }.to_string().contains("1"));
    }

    #[test]
    fn the_sidecar_sits_beside_the_file_and_yaml_wins_over_json() {
        let dir = tempfile::tempdir().unwrap();
        let spec = write(dir.path(), "retry-spec.md", DOC);
        assert_eq!(find_sidecar(&spec), None);
        let json = serde_json::to_string(&sample()).unwrap();
        let json_path = write(dir.path(), "retry-spec.walk.json", &json);
        assert_eq!(find_sidecar(&spec), Some(json_path.clone()));
        assert_eq!(load_or_fallback(&spec, DOC).unwrap(), sample());
        let yaml_path = write(dir.path(), "retry-spec.walk.yaml", YAML);
        assert_eq!(find_sidecar(&spec), Some(yaml_path));
    }

    #[test]
    fn an_invalid_sidecar_is_an_error_and_not_a_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let spec = write(dir.path(), "MAP.md", "# Map\n");
        write(dir.path(), "MAP.walk.yaml", YAML);
        let error = load_or_fallback(&spec, "# Map\n").unwrap_err();
        let WalkError::Invalid { problems, .. } = &error else {
            panic!("{error}");
        };
        assert!(!problems.is_empty());
        assert!(error.to_string().contains("MAP.walk.yaml"), "{error}");
    }

    #[test]
    fn without_a_sidecar_the_steps_come_from_the_level_2_headings() {
        let dir = tempfile::tempdir().unwrap();
        let spec = write(dir.path(), "x.md", "");
        let text = "# Title\n## Problem\n### Sub\n## Problem\n##NoSpace\n## A: b/c\n";
        let walk = load_or_fallback(&spec, text).unwrap();
        assert_eq!(walk.title, "Title");
        let ids: Vec<&str> = walk.steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["problem", "problem-2", "a-b-c"]);
        assert_eq!(walk.steps[2].title, "A: b/c");
        assert_eq!(walk.steps[2].spec_refs, ["A: b/c"]);
        assert_eq!(validate(&walk, text), []);
    }

    #[test]
    fn a_file_without_headings_opens_as_one_step() {
        let walk = fallback(Path::new("docs/notes.md"), "plain text\n");
        assert_eq!(walk.title, "notes");
        assert_eq!(walk.steps.len(), 1);
        assert_eq!(walk.steps[0].id, "document");
        assert_eq!(validate(&walk, "plain text\n"), []);
    }
}
