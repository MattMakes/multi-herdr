use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use horch_marketplace::yaml;
use serde::Deserialize;

use super::glob::{self, pattern_problem};
use crate::digest::sha256_bytes;
use crate::roster::parser::split_frontmatter;
use crate::yaml::{to_string, Mapping, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Project,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Proposed,
    Active,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub level: Level,
    pub language: String,
    pub paths: Vec<String>,
    pub state: State,
    pub kind: Option<String>,
    pub detects: Vec<String>,
    pub replaces: Option<String>,
    pub title: String,
    pub body: String,
    pub source: PathBuf,
    pub text_sha: String,
    pub missing: Vec<String>,
    pub bytes: usize,
    pub extra: Mapping,
}

pub const GENERAL: &str = "all";

const FORMAT: u64 = 1;
const KINDS: [&str; 2] = ["do", "do-not"];
const KNOWN_KEYS: [&str; 8] = [
    "horch-rule",
    "id",
    "language",
    "paths",
    "state",
    "kind",
    "detects",
    "replaces",
];
const DEFAULT_PATHS: [(&str, &[&str]); 10] = [
    ("rust", &["**/*.rs"]),
    ("python", &["**/*.py"]),
    ("typescript", &["**/*.{ts,mts,cts}"]),
    ("javascript", &["**/*.{js,mjs,cjs}"]),
    ("react", &["**/*.{tsx,jsx}"]),
    ("go", &["**/*.go"]),
    ("gdscript", &["**/*.gd"]),
    ("swift", &["**/*.swift"]),
    ("csharp", &["**/*.cs"]),
    ("shell", &["**/*.sh"]),
];

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Project => "project",
            Level::User => "user",
        }
    }
}

impl Rule {
    pub fn is_general(&self) -> bool {
        self.language == GENERAL
    }

    pub fn covers_every_file(&self) -> bool {
        self.is_general() && self.paths.is_empty()
    }

    pub fn applies_to(&self, path: &str) -> bool {
        self.covers_every_file()
            || self
                .paths
                .iter()
                .any(|pattern| glob::matches(pattern, path))
    }
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Proposed => "proposed",
            State::Active => "active",
            State::Archived => "archived",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum StateKey {
    Proposed,
    Active,
    Archived,
}

#[derive(Deserialize, Default)]
struct Front {
    #[serde(rename = "horch-rule")]
    format: Option<u64>,
    id: Option<String>,
    language: Option<String>,
    paths: Option<Vec<String>>,
    state: Option<StateKey>,
    kind: Option<String>,
    #[serde(default)]
    detects: Vec<String>,
    replaces: Option<String>,
}

pub fn parse(stem: &str, level: Level, source: &Path, text: &str) -> Result<Rule> {
    let (front_text, after) = split_frontmatter(text)?;
    let mut extra: Mapping = if front_text.trim().is_empty() {
        Mapping::new()
    } else {
        yaml::from_str(front_text).context("parsing the frontmatter")?
    };
    let front: Front = yaml::from_str(front_text).context("parsing the frontmatter")?;
    extra.retain(|key| !key.as_str().is_some_and(|k| KNOWN_KEYS.contains(&k)));
    if let Some(format) = front.format.filter(|f| *f > FORMAT) {
        bail!("this horch is too old for rule format {format}");
    }
    let missing = missing_keys(&front);
    let (title, body) = title_and_body(after);
    Ok(Rule {
        id: front.id.unwrap_or_else(|| stem.to_string()),
        level,
        language: front.language.unwrap_or_default(),
        paths: front.paths.unwrap_or_default(),
        state: match front.state {
            Some(StateKey::Proposed) => State::Proposed,
            Some(StateKey::Archived) => State::Archived,
            Some(StateKey::Active) | None => State::Active,
        },
        kind: front.kind,
        detects: front.detects,
        replaces: front.replaces,
        title,
        body,
        source: source.to_path_buf(),
        text_sha: sha256_bytes(after.as_bytes()).hex(),
        missing,
        bytes: text.len(),
        extra,
    })
}

pub fn to_text(rule: &Rule, extra: &Mapping) -> String {
    let mut front = Mapping::new();
    front.insert("horch-rule".into(), FORMAT.into());
    front.insert("id".into(), rule.id.as_str().into());
    front.insert("language".into(), rule.language.as_str().into());
    if !rule.covers_every_file() {
        front.insert("paths".into(), strings(&rule.paths));
    }
    front.insert("state".into(), rule.state.as_str().into());
    if let Some(kind) = &rule.kind {
        front.insert("kind".into(), kind.as_str().into());
    }
    if !rule.detects.is_empty() {
        front.insert("detects".into(), strings(&rule.detects));
    }
    if let Some(replaces) = &rule.replaces {
        front.insert("replaces".into(), replaces.as_str().into());
    }
    for (key, value) in extra.iter() {
        front.insert(key.clone(), value.clone());
    }
    let yaml = to_string(&front).unwrap_or_default();
    let body = if rule.body.is_empty() {
        String::new()
    } else {
        format!("\n{}\n", rule.body)
    };
    format!("---\n{yaml}---\n\n# {}\n{body}", rule.title)
}

pub fn default_paths(language: &str) -> Option<&'static [&'static str]> {
    DEFAULT_PATHS
        .iter()
        .find(|(name, _)| *name == language)
        .map(|(_, paths)| *paths)
}

fn strings(items: &[String]) -> Value {
    Value::Sequence(items.iter().map(|s| s.as_str().into()).collect())
}

pub fn problems(rule: &Rule, max_rule_bytes: usize) -> Vec<String> {
    let mut found: Vec<String> = rule
        .missing
        .iter()
        .map(|key| format!("the required key '{key}' is absent"))
        .collect();
    if !is_kebab_case(&rule.id) {
        found.push(format!("id '{}' is not kebab-case", rule.id));
    }
    let stem = rule.source.file_stem().and_then(|s| s.to_str());
    if stem != Some(rule.id.as_str()) {
        found.push(format!(
            "id '{}' differs from the file stem '{}'",
            rule.id,
            stem.unwrap_or_default()
        ));
    }
    let absent = rule.missing.iter().any(|k| k == "paths");
    if rule.paths.is_empty() && !absent && !rule.is_general() {
        found.push("'paths' lists no pattern".to_string());
    }
    found.extend(rule.paths.iter().filter_map(|p| pattern_problem(p)));
    if rule.title.is_empty() {
        found.push("no title line: the text must have a line that starts with '# '".to_string());
    }
    if rule.bytes > max_rule_bytes {
        found.push(format!(
            "the file is {} bytes, over {max_rule_bytes} bytes",
            rule.bytes
        ));
    }
    if let Some(kind) = rule.kind.as_deref().filter(|k| !KINDS.contains(k)) {
        found.push(format!("kind '{kind}' is not 'do' or 'do-not'"));
    }
    found
}

fn missing_keys(front: &Front) -> Vec<String> {
    let present = [
        ("horch-rule", front.format.is_some()),
        ("id", front.id.is_some()),
        ("language", front.language.is_some()),
        (
            "paths",
            front.paths.is_some() || front.language.as_deref() == Some(GENERAL),
        ),
        ("state", front.state.is_some()),
    ];
    present
        .iter()
        .filter(|(_, is_set)| !is_set)
        .map(|(key, _)| (*key).to_string())
        .collect()
}

fn title_and_body(text: &str) -> (String, String) {
    let mut lines = text.lines();
    let title = lines
        .by_ref()
        .find_map(|line| line.strip_prefix("# "))
        .map(|t| t.trim().to_string());
    match title {
        Some(title) => (
            title,
            lines.collect::<Vec<_>>().join("\n").trim().to_string(),
        ),
        None => (String::new(), text.trim().to_string()),
    }
}

fn is_kebab_case(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE_RULE: &str = "---\npaths:\n  - \"**/*.rs\"\nalwaysApply: false\n---\n\n# Give each function 1 job.\n\nA reader trusts the name.\n";

    #[test]
    fn a_claude_rule_file_parses_and_keeps_unknown_keys() {
        let rule = parse(
            "rust-one-job",
            Level::User,
            Path::new("/r/rust-one-job.md"),
            CLAUDE_RULE,
        )
        .unwrap();
        assert_eq!(rule.id, "rust-one-job");
        assert_eq!(rule.language, "");
        assert_eq!(rule.paths, ["**/*.rs"]);
        assert_eq!(rule.title, "Give each function 1 job.");
        assert_eq!(rule.body, "A reader trusts the name.");
        let found = problems(&rule, 2000);
        for key in ["horch-rule", "id", "language", "state"] {
            assert!(
                found.iter().any(|p| p.contains(&format!("'{key}'"))),
                "{key} not named in {found:?}"
            );
        }
        assert!(!found.iter().any(|p| p.contains("'paths'")), "{found:?}");
    }

    const FULL_RULE: &str = "---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths:\n- '**/*.rs'\nstate: archived\nkind: do\ndetects:\n- S:two-jobs\nalwaysApply: false\nowner: team-a\n---\n\n# Give each function 1 job.\n\nA reader trusts the name.\n\nBad: `fn a_and_b()`.\n";

    #[test]
    fn to_text_then_parse_gives_the_same_rule() {
        let source = Path::new("/r/rust-one-job.md");
        let rule = parse("rust-one-job", Level::User, source, FULL_RULE).unwrap();
        let text = to_text(&rule, &rule.extra);
        assert_eq!(text, FULL_RULE);
        assert_eq!(
            parse("rust-one-job", Level::User, source, &text).unwrap(),
            rule
        );
    }

    #[test]
    fn an_unknown_key_is_written_back_unchanged() {
        let rule = parse(
            "rust-one-job",
            Level::User,
            Path::new("/r/rust-one-job.md"),
            CLAUDE_RULE,
        )
        .unwrap();
        let filled = Rule {
            language: "rust".into(),
            ..rule.clone()
        };
        let text = to_text(&filled, &rule.extra);
        assert!(
            text.starts_with("---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths:\n- '**/*.rs'\nstate: active\nalwaysApply: false\n---\n"),
            "{text}"
        );
        assert!(!text.contains("kind:"), "{text}");
        assert!(!text.contains("replaces:"), "{text}");
    }

    #[test]
    fn default_paths_knows_rust_and_refuses_an_unknown_language() {
        assert_eq!(default_paths("rust"), Some(&["**/*.rs"][..]));
        assert_eq!(default_paths("react"), Some(&["**/*.{tsx,jsx}"][..]));
        assert_eq!(default_paths("cobol"), None);
    }

    #[test]
    fn a_higher_format_version_is_refused() {
        let text = "---\nhorch-rule: 2\nid: a\n---\n# A\n";
        let err = parse("a", Level::User, Path::new("a.md"), text).unwrap_err();
        assert_eq!(err.to_string(), "this horch is too old for rule format 2");
    }

    #[test]
    fn the_text_sha_ignores_the_frontmatter() {
        let active = "---\nhorch-rule: 1\nid: a\nstate: active\n---\n# A\n";
        let archived = "---\nhorch-rule: 1\nid: a\nstate: archived\n---\n# A\n";
        let one = parse("a", Level::User, Path::new("a.md"), active).unwrap();
        let two = parse("a", Level::User, Path::new("a.md"), archived).unwrap();
        assert_eq!(one.text_sha, two.text_sha);
        assert_eq!(two.state, State::Archived);
    }

    const GENERAL_RULE: &str = "---\nhorch-rule: 1\nid: all-short-names\nlanguage: all\nstate: active\n---\n\n# Name a thing for its job.\n";

    #[test]
    fn a_general_rule_needs_no_paths_and_is_written_without_them() {
        let source = Path::new("/r/all-short-names.md");
        let rule = parse("all-short-names", Level::User, source, GENERAL_RULE).unwrap();
        assert!(rule.is_general());
        assert!(rule.paths.is_empty());
        assert_eq!(problems(&rule, 2000), Vec::<String>::new());
        assert_eq!(to_text(&rule, &rule.extra), GENERAL_RULE);
    }

    #[test]
    fn a_general_rule_without_paths_applies_to_every_file() {
        let rule = parse("all-a", Level::User, Path::new("all-a.md"), GENERAL_RULE).unwrap();
        assert!(rule.applies_to("src/a.py"));
        assert!(rule.applies_to("README.md"));
        let narrowed = Rule {
            paths: vec!["**/*.rs".into()],
            ..rule
        };
        assert!(narrowed.applies_to("src/a.rs"));
        assert!(!narrowed.applies_to("src/a.py"));
    }

    #[test]
    fn a_language_rule_without_paths_still_names_the_absent_key() {
        let text = GENERAL_RULE.replace("language: all", "language: rust");
        let rule = parse(
            "all-short-names",
            Level::User,
            Path::new("all-short-names.md"),
            &text,
        )
        .unwrap();
        assert!(!rule.is_general());
        assert!(!rule.applies_to("src/a.rs"));
        assert!(problems(&rule, 2000).iter().any(|p| p.contains("'paths'")));
    }

    #[test]
    fn problems_name_each_fault_of_a_full_rule() {
        let text = "---\nhorch-rule: 1\nid: Bad_Id\nlanguage: rust\npaths: [\"src/*.rs\"]\nstate: active\nkind: maybe\n---\nno title\n";
        let rule = parse("other", Level::Project, Path::new("other.md"), text).unwrap();
        let found = problems(&rule, 10);
        let expected = [
            "kebab-case",
            "file stem",
            "'**/'",
            "no title line",
            "over 10 bytes",
            "kind",
        ];
        for part in expected {
            assert!(
                found.iter().any(|p| p.contains(part)),
                "{part} not in {found:?}"
            );
        }
    }
}
