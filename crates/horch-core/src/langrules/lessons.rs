use std::collections::BTreeSet;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use super::candidates::Candidate;
use super::rule::{self, Level, Rule, State};
use crate::yaml::Mapping;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Lesson {
    pub id: String,
    pub rule: String,
    pub kind: String,
    pub why: String,
    pub bad: String,
    pub good: String,
    pub language: String,
    pub lanes: Vec<String>,
    pub candidates: Vec<String>,
    pub seen: u32,
    #[serde(default)]
    pub check: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Import {
    Propose(Box<Rule>),
    Skip { id: String, reason: String },
    Error { id: String, error: String },
}

#[derive(Deserialize)]
struct File {
    lessons: Vec<Lesson>,
}

const CHECK_KEY: &str = "check";

pub fn parse(text: &str) -> Result<Vec<Lesson>> {
    let file: File = serde_json::from_str(text).context("parsing the lessons file")?;
    Ok(file.lessons)
}

pub fn rule_id(lesson: &Lesson) -> String {
    format!("{}-{}", lesson.language, lesson.id)
}

pub fn to_rule(lesson: &Lesson, candidates: &[Candidate], level: Level) -> Result<Rule> {
    let paths = lesson_paths(lesson)?;
    let id = rule_id(lesson);
    let mut extra = Mapping::new();
    if let Some(check) = &lesson.check {
        extra.insert(CHECK_KEY.into(), check.as_str().into());
    }
    let draft = Rule {
        id: id.clone(),
        level,
        language: lesson.language.clone(),
        paths,
        state: State::Proposed,
        kind: Some(lesson.kind.clone()),
        detects: detects(lesson, candidates),
        replaces: None,
        title: lesson.rule.clone(),
        body: body(lesson),
        source: PathBuf::from(format!("{id}.md")),
        text_sha: String::new(),
        missing: Vec::new(),
        bytes: 0,
        extra,
    };
    let text = rule::to_text(&draft, &draft.extra);
    rule::parse(&id, level, &draft.source, &text)
}

fn lesson_paths(lesson: &Lesson) -> Result<Vec<String>> {
    if lesson.language == rule::GENERAL {
        return Ok(Vec::new());
    }
    let Some(paths) = rule::default_paths(&lesson.language) else {
        bail!(
            "lesson '{}': no file globs for the language '{}'",
            lesson.id,
            lesson.language
        );
    };
    Ok(paths.iter().map(ToString::to_string).collect())
}

pub fn plan(
    lessons: &[Lesson],
    candidates: &[Candidate],
    existing: &[Rule],
    declined: &BTreeSet<String>,
    level: Level,
) -> Vec<Import> {
    let in_store: Vec<&Rule> = existing.iter().filter(|r| r.level == level).collect();
    lessons
        .iter()
        .map(|lesson| match to_rule(lesson, candidates, level) {
            Ok(rule) => decide(rule, &in_store, declined),
            Err(e) => Import::Error {
                id: rule_id(lesson),
                error: e.to_string(),
            },
        })
        .collect()
}

fn decide(mut rule: Rule, in_store: &[&Rule], declined: &BTreeSet<String>) -> Import {
    let skip = |reason: &str| Import::Skip {
        id: rule.id.clone(),
        reason: reason.into(),
    };
    if declined.contains(&rule.text_sha) {
        return skip("declined before");
    }
    let current = in_store
        .iter()
        .find(|r| r.id == rule.id && r.state != State::Proposed);
    if let Some(current) = current {
        if current.text_sha == rule.text_sha {
            return skip("already a rule");
        }
    }
    let proposed = in_store
        .iter()
        .any(|r| r.state == State::Proposed && r.text_sha == rule.text_sha);
    if proposed {
        return skip("already proposed");
    }
    rule.replaces = current.map(|r| r.id.clone());
    Import::Propose(Box::new(rule))
}

fn detects(lesson: &Lesson, candidates: &[Candidate]) -> Vec<String> {
    let keys: BTreeSet<String> = candidates
        .iter()
        .filter(|c| lesson.candidates.contains(&c.id))
        .map(Candidate::key)
        .collect();
    keys.into_iter().collect()
}

fn body(lesson: &Lesson) -> String {
    let tag = if lesson.language == rule::GENERAL {
        ""
    } else {
        lesson.language.as_str()
    };
    let fence = |code: &str| format!("```{tag}\n{code}\n```");
    format!(
        "{}\n\nBad:\n\n{}\n\nGood:\n\n{}",
        lesson.why,
        fence(&lesson.bad),
        fence(&lesson.good)
    )
}

#[cfg(test)]
mod tests {
    use super::super::candidates;
    use super::*;

    const LESSONS: &str = r#"{"lessons": [{"id": "one-job-per-function", "rule": "Give each function 1 job.",
        "kind": "do", "why": "A reader holds 1 idea at a time.",
        "bad": "fn save_and_notify(o: &Order) { save(o); notify(o); }",
        "good": "fn save(o: &Order) {}\nfn notify(o: &Order) {}",
        "language": "rust", "lanes": ["S", "C"], "candidates": ["S-004", "C-001", "S-009"], "seen": 1,
        "check": "S:two-jobs"}]}"#;

    const CANDIDATES: &str = r#"{"lane": "S", "candidates": [
        {"id": "S-004", "type": "two-jobs", "path": "src/a.rs", "start_line": 1, "end_line": 5, "evidence": {}},
        {"id": "S-009", "type": "two-jobs", "path": "src/b.rs", "start_line": 1, "end_line": 5, "evidence": {}},
        {"id": "S-010", "type": "flag-argument", "path": "src/b.rs", "start_line": 9, "end_line": 12, "evidence": {}},
        {"lane": "C", "id": "C-001", "type": "complex", "path": "src/a.rs", "start_line": 1, "end_line": 5, "evidence": {"metric": "cognitive"}}
    ]}"#;

    const BODY: &str = "A reader holds 1 idea at a time.\n\nBad:\n\n```rust\nfn save_and_notify(o: &Order) { save(o); notify(o); }\n```\n\nGood:\n\n```rust\nfn save(o: &Order) {}\nfn notify(o: &Order) {}\n```";

    fn lesson() -> Lesson {
        parse(LESSONS).unwrap().remove(0)
    }

    fn proposal() -> Rule {
        to_rule(
            &lesson(),
            &candidates::parse(CANDIDATES).unwrap(),
            Level::User,
        )
        .unwrap()
    }

    fn planned(existing: &[Rule], declined: &BTreeSet<String>) -> Import {
        let found = candidates::parse(CANDIDATES).unwrap();
        let mut out = plan(&[lesson()], &found, existing, declined, Level::User);
        assert_eq!(out.len(), 1);
        out.remove(0)
    }

    fn with(state: State, title: &str) -> Rule {
        let rule = Rule {
            state,
            title: title.into(),
            ..proposal()
        };
        let text = rule::to_text(&rule, &rule.extra);
        rule::parse(&rule.id, Level::User, &rule.source, &text).unwrap()
    }

    #[test]
    fn a_lesson_becomes_a_proposed_rule_with_paths_and_detects() {
        let rule = proposal();
        assert_eq!(rule.id, "rust-one-job-per-function");
        assert_eq!(rule.state, State::Proposed);
        assert_eq!(rule.level, Level::User);
        assert_eq!(rule.language, "rust");
        assert_eq!(rule.paths, ["**/*.rs"]);
        assert_eq!(rule.kind.as_deref(), Some("do"));
        assert_eq!(rule.detects, ["C:complex:cognitive", "S:two-jobs"]);
        assert_eq!(rule.replaces, None);
        assert_eq!(rule.title, "Give each function 1 job.");
        assert_eq!(rule.body, BODY);
        assert_eq!(
            rule.extra.get("check").and_then(|v| v.as_str()),
            Some("S:two-jobs")
        );
        assert!(!rule.text_sha.is_empty());
    }

    #[test]
    fn a_lesson_without_a_check_key_imports() {
        let text = LESSONS.replace(",\n        \"check\": \"S:two-jobs\"", "");
        let lesson = parse(&text).unwrap().remove(0);
        assert_eq!(lesson.check, None);
        let rule = to_rule(&lesson, &[], Level::User).unwrap();
        assert!(rule.extra.is_empty(), "{:?}", rule.extra);
        assert!(rule.detects.is_empty());
    }

    #[test]
    fn a_declined_lesson_is_not_proposed_again() {
        let declined = BTreeSet::from([proposal().text_sha]);
        assert_eq!(
            planned(&[], &declined),
            Import::Skip {
                id: "rust-one-job-per-function".into(),
                reason: "declined before".into()
            }
        );
    }

    #[test]
    fn a_lesson_equal_to_an_active_rule_is_skipped() {
        let active = with(State::Active, "Give each function 1 job.");
        assert_eq!(
            planned(&[active], &BTreeSet::new()),
            Import::Skip {
                id: "rust-one-job-per-function".into(),
                reason: "already a rule".into()
            }
        );
    }

    #[test]
    fn a_lesson_already_proposed_is_skipped() {
        assert_eq!(
            planned(&[proposal()], &BTreeSet::new()),
            Import::Skip {
                id: "rust-one-job-per-function".into(),
                reason: "already proposed".into()
            }
        );
    }

    #[test]
    fn a_lesson_with_a_new_text_for_an_active_rule_replaces_it() {
        let active = with(State::Active, "Give each function one job.");
        let Import::Propose(rule) = planned(&[active], &BTreeSet::new()) else {
            panic!("not proposed");
        };
        assert_eq!(rule.replaces.as_deref(), Some("rust-one-job-per-function"));
        assert_eq!(rule.state, State::Proposed);
        assert_eq!(rule.text_sha, proposal().text_sha);
    }

    #[test]
    fn a_new_lesson_is_proposed() {
        assert_eq!(
            planned(&[], &BTreeSet::new()),
            Import::Propose(Box::new(proposal()))
        );
    }

    #[test]
    fn a_lesson_for_all_languages_becomes_a_general_rule_proposal() {
        let lesson = Lesson {
            language: "all".into(),
            ..lesson()
        };
        let rule = to_rule(&lesson, &[], Level::User).unwrap();
        assert_eq!(rule.id, "all-one-job-per-function");
        assert!(rule.is_general());
        assert!(rule.paths.is_empty());
        assert_eq!(rule.state, State::Proposed);
        assert_eq!(rule.body, BODY.replace("```rust", "```"));
        assert_eq!(rule::problems(&rule, 2000), Vec::<String>::new());
    }

    #[test]
    fn a_lesson_of_an_unknown_language_is_an_error_that_names_it() {
        let lesson = Lesson {
            language: "cobol".into(),
            ..lesson()
        };
        let err = to_rule(&lesson, &[], Level::User).unwrap_err();
        assert_eq!(
            err.to_string(),
            "lesson 'one-job-per-function': no file globs for the language 'cobol'"
        );
        let out = plan(&[lesson], &[], &[], &BTreeSet::new(), Level::User);
        assert_eq!(
            out,
            [Import::Error {
                id: "cobol-one-job-per-function".into(),
                error: err.to_string()
            }]
        );
    }
}
