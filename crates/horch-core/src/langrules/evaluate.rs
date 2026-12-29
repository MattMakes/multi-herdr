use std::collections::{BTreeMap, BTreeSet};

use crate::clock::civil::NaiveDate;
use anyhow::{bail, Context, Result};
use serde::Deserialize;

use super::candidates::Candidate;
use super::evidence::{EventKind, Summary};
use super::rule::{Level, Rule, State};
use super::store::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunResult {
    Found { by_script: bool },
    Clean { by_script: bool },
    Unmeasured,
    NoMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Keep,
    Reword,
    Archive,
    Restore,
    Remove,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub id: String,
    pub action: Action,
    pub auto: bool,
    pub test: &'static str,
    pub reason: String,
    pub needs_judgement: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFile {
    pub path: String,
    pub ranges: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Judgement {
    pub result: String,
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunFacts {
    pub run: String,
    pub changed: Vec<ChangedFile>,
    pub candidates: Vec<Candidate>,
    pub lanes_unavailable: Vec<String>,
    pub injected: BTreeSet<String>,
    pub tracked: Vec<String>,
    pub judgements: BTreeMap<String, Judgement>,
}

struct Row {
    action: Action,
    auto: bool,
    test: &'static str,
    reason: String,
}

const FOUND: &str = "found";
const CLEAN: &str = "clean";
const ARCHIVE: &str = "archive";
const REMOVE: &str = "remove";
const BY_SCRIPT: &str = "script";
const BY_JUDGEMENT: &str = "judgement";
const BY_OPERATOR: &str = "operator";
const MAX_LISTED: usize = 5;
const MAX_RESTORE_DOUBLINGS: usize = 2;

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Keep => "keep",
            Action::Reword => "reword",
            Action::Archive => ARCHIVE,
            Action::Restore => "restore",
            Action::Remove => REMOVE,
        }
    }
}

impl RunResult {
    pub fn as_str(self) -> &'static str {
        match self {
            RunResult::Found { .. } => FOUND,
            RunResult::Clean { .. } => CLEAN,
            RunResult::Unmeasured => "unmeasured",
            RunResult::NoMatch => "no-match",
        }
    }
}

impl Row {
    fn new(action: Action, auto: bool, test: &'static str, reason: String) -> Row {
        Row {
            action,
            auto,
            test,
            reason,
        }
    }
}

pub fn changed_from_diff(diff: &str) -> Vec<ChangedFile> {
    let mut files: Vec<ChangedFile> = Vec::new();
    let mut in_file = false;
    let mut previous = "";
    for line in diff.lines() {
        if let Some(target) = line
            .strip_prefix("+++ ")
            .filter(|_| previous.starts_with("--- "))
        {
            in_file = target.strip_prefix("b/").is_some_and(|path| {
                files.push(ChangedFile {
                    path: path.to_string(),
                    ranges: Vec::new(),
                });
                true
            });
        } else if let Some(range) = line.strip_prefix("@@ ").and_then(added_range) {
            if let Some(file) = files.last_mut().filter(|_| in_file) {
                file.ranges.push(range);
            }
        }
        previous = line;
    }
    files
}

fn added_range(header: &str) -> Option<(u32, u32)> {
    let added = header.split(' ').find_map(|part| part.strip_prefix('+'))?;
    let (start, count) = match added.split_once(',') {
        Some((start, count)) => (start.parse::<u32>().ok()?, count.parse::<u32>().ok()?),
        None => (added.parse::<u32>().ok()?, 1),
    };
    (count > 0).then(|| (start, start + count - 1))
}

pub fn parse_judgements(text: &str) -> Result<BTreeMap<String, Judgement>> {
    let judgements: BTreeMap<String, Judgement> =
        serde_json::from_str(text).context("parsing the judgement file")?;
    for (id, judgement) in &judgements {
        if ![FOUND, CLEAN].contains(&judgement.result.as_str()) {
            bail!(
                "judgement '{id}': result is '{}'; give found or clean",
                judgement.result
            );
        }
        if let Some(verdict) = judgement.verdict.as_deref() {
            if ![ARCHIVE, REMOVE].contains(&verdict) {
                bail!("judgement '{id}': verdict is '{verdict}'; give null, archive or remove");
            }
        }
    }
    Ok(judgements)
}

pub fn contradicts(rules: &[Rule]) -> Vec<(String, String)> {
    let active: Vec<&Rule> = rules.iter().filter(|r| r.state == State::Active).collect();
    let mut pairs = Vec::new();
    for (index, a) in active.iter().enumerate() {
        for b in &active[index + 1..] {
            let shares_a_key = a.detects.iter().any(|key| b.detects.contains(key));
            if a.language == b.language && a.kind != b.kind && shares_a_key {
                pairs.push((a.id.clone(), b.id.clone()));
            }
        }
    }
    pairs
}

pub fn matched<'a>(rule: &Rule, facts: &'a RunFacts) -> Vec<&'a ChangedFile> {
    facts
        .changed
        .iter()
        .filter(|file| rule.applies_to(&file.path))
        .collect()
}

pub fn hits<'a>(rule: &Rule, facts: &'a RunFacts) -> Vec<&'a Candidate> {
    let matched = matched(rule, facts);
    facts
        .candidates
        .iter()
        .filter(|c| rule.detects.contains(&c.key()))
        .filter(|c| {
            matched
                .iter()
                .filter(|file| file.path == c.path)
                .any(|file| overlaps(&file.ranges, c.start_line, c.end_line))
        })
        .collect()
}

pub fn run_result(rule: &Rule, facts: &RunFacts) -> RunResult {
    if matched(rule, facts).is_empty() {
        return RunResult::NoMatch;
    }
    if let Some(judgement) = facts.judgements.get(&rule.id) {
        return if judgement.result == FOUND {
            RunResult::Found { by_script: false }
        } else {
            RunResult::Clean { by_script: false }
        };
    }
    if rule.detects.is_empty() || every_lane_unavailable(rule, facts) {
        return RunResult::Unmeasured;
    }
    if hits(rule, facts).is_empty() {
        RunResult::Clean { by_script: true }
    } else {
        RunResult::Found { by_script: true }
    }
}

pub fn run_event(rule: &Rule, facts: &RunFacts, result: RunResult) -> Option<EventKind> {
    let injected = facts.injected.contains(&rule.id);
    let by = |by_script: bool| if by_script { BY_SCRIPT } else { BY_JUDGEMENT }.to_string();
    match result {
        RunResult::Found { by_script } => {
            let hits = hits(rule, facts);
            let files: BTreeSet<&str> = hits.iter().map(|c| c.path.as_str()).collect();
            Some(EventKind::Found {
                injected,
                files: files
                    .into_iter()
                    .take(MAX_LISTED)
                    .map(str::to_string)
                    .collect(),
                candidates: hits.iter().take(MAX_LISTED).map(|c| c.id.clone()).collect(),
                by: by(by_script),
            })
        }
        RunResult::Clean { by_script } => Some(EventKind::Clean {
            injected,
            matched_files: matched(rule, facts).len(),
            by: by(by_script),
        }),
        RunResult::Unmeasured => Some(EventKind::Unmeasured {
            reason: unmeasured_reason(rule, facts),
        }),
        RunResult::NoMatch => None,
    }
}

pub fn verdict(
    rule: &Rule,
    summary: &Summary,
    result: &RunResult,
    facts: &RunFacts,
    config: &Config,
    today: &str,
) -> Verdict {
    let row = match facts.judgements.get(&rule.id).and_then(judged) {
        Some(row) => row,
        None if rule.state == State::Archived => archived_row(summary, *result, config, today),
        None => active_row(rule, summary, *result, facts, config),
    };
    Verdict {
        id: rule.id.clone(),
        action: row.action,
        auto: row.auto,
        test: row.test,
        reason: row.reason,
        needs_judgement: rule.detects.is_empty() && *result == RunResult::Unmeasured,
    }
}

fn judged(judgement: &Judgement) -> Option<Row> {
    let action = match judgement.verdict.as_deref()? {
        ARCHIVE => Action::Archive,
        REMOVE => Action::Remove,
        _ => return None,
    };
    Some(Row::new(
        action,
        false,
        BY_JUDGEMENT,
        judgement.note.clone(),
    ))
}

fn active_row(
    rule: &Rule,
    summary: &Summary,
    result: RunResult,
    facts: &RunFacts,
    config: &Config,
) -> Row {
    let injected = facts.injected.contains(&rule.id);
    if let RunResult::Found { .. } = result {
        let found = summary.found_injected_since_text;
        return if injected && found >= config.reword_after_found as usize {
            Row::new(
                Action::Reword,
                false,
                "reword",
                format!("found {found} times while injected since its text"),
            )
        } else {
            Row::new(Action::Keep, true, "needed", "found in this run".into())
        };
    }
    if rule.level == Level::Project && !facts.tracked.iter().any(|p| rule.applies_to(p)) {
        return Row::new(
            Action::Archive,
            true,
            "no-match",
            "no tracked file matches its paths".into(),
        );
    }
    streak_row(summary, config)
}

fn streak_row(summary: &Summary, config: &Config) -> Row {
    let base = config.archive_after_clean_runs as usize;
    let needed = base << summary.restores.min(MAX_RESTORE_DOUBLINGS);
    let clean = summary.clean_injected_streak;
    if clean >= needed {
        return Row::new(
            Action::Archive,
            true,
            "clean-streak",
            format!("{clean} clean runs in a row while injected (needs {needed})"),
        );
    }
    let unmeasured = summary.unmeasured_streak;
    if unmeasured >= base {
        return Row::new(
            Action::Archive,
            false,
            "unmeasured-streak",
            format!("{unmeasured} unmeasured runs in a row"),
        );
    }
    Row::new(
        Action::Keep,
        true,
        "keep",
        format!("{clean} of {needed} clean runs"),
    )
}

fn archived_row(summary: &Summary, result: RunResult, config: &Config, today: &str) -> Row {
    if let RunResult::Found { .. } = result {
        let by_operator = summary.archived_by.as_deref() == Some(BY_OPERATOR);
        return Row::new(
            Action::Restore,
            !by_operator,
            "needed-again",
            "found again while archived".into(),
        );
    }
    let clean = summary.clean_not_injected_since_archive;
    let days = summary
        .archived_at
        .as_deref()
        .and_then(|at| days_between(at, today));
    if clean >= config.remove_after_clean_runs as usize {
        return Row::new(
            Action::Remove,
            false,
            "not-needed",
            format!("{clean} clean runs in a row while archived"),
        );
    }
    if let Some(days) = days.filter(|d| *d >= i64::from(config.remove_after_days)) {
        return Row::new(
            Action::Remove,
            false,
            "not-needed",
            format!("archived {days} days ago"),
        );
    }
    Row::new(
        Action::Keep,
        true,
        "keep",
        format!("{clean} clean runs while archived"),
    )
}

fn days_between(stamp: &str, today: &str) -> Option<i64> {
    let date = |text: &str| NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok();
    Some((date(today)? - date(stamp)?).num_days())
}

fn overlaps(ranges: &[(u32, u32)], start: u32, end: u32) -> bool {
    ranges.iter().any(|(from, to)| start <= *to && *from <= end)
}

fn lane_of(key: &str) -> &str {
    key.split(':').next().unwrap_or(key)
}

fn every_lane_unavailable(rule: &Rule, facts: &RunFacts) -> bool {
    rule.detects.iter().all(|key| {
        facts
            .lanes_unavailable
            .iter()
            .any(|lane| lane == lane_of(key))
    })
}

fn unmeasured_reason(rule: &Rule, facts: &RunFacts) -> String {
    if rule.detects.is_empty() {
        return "the rule has no detects and no judgement".into();
    }
    let lanes: BTreeSet<&str> = rule.detects.iter().map(|k| lane_of(k)).collect();
    let lanes: Vec<&str> = lanes
        .into_iter()
        .filter(|lane| facts.lanes_unavailable.iter().any(|l| l == lane))
        .collect();
    format!("lane {} unavailable", lanes.join(", "))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::langrules::rule;

    const ID: &str = "rust-one-job";

    fn a_rule(state: State, level: Level, detects: &[&str]) -> Rule {
        let text = "---\nhorch-rule: 1\nid: rust-one-job\nlanguage: rust\npaths: [\"**/*.rs\"]\nkind: do\n---\n# Give each function 1 job.\n";
        Rule {
            state,
            detects: detects.iter().map(ToString::to_string).collect(),
            ..rule::parse(ID, level, Path::new("r.md"), text).unwrap()
        }
    }

    fn candidate(kind: &str, start_line: u32, end_line: u32) -> Candidate {
        Candidate {
            lane: "S".into(),
            id: format!("S-{start_line}"),
            kind: kind.into(),
            path: "src/a.rs".into(),
            start_line,
            end_line,
            metric: None,
        }
    }

    fn facts_with(candidates: Vec<Candidate>) -> RunFacts {
        RunFacts {
            run: "r9".into(),
            changed: vec![ChangedFile {
                path: "src/a.rs".into(),
                ranges: vec![(1, 10)],
            }],
            candidates,
            tracked: vec!["src/a.rs".into()],
            ..RunFacts::default()
        }
    }

    fn injected(mut facts: RunFacts) -> RunFacts {
        facts.injected.insert(ID.into());
        facts
    }

    struct Case {
        name: &'static str,
        rule: Rule,
        summary: Summary,
        result: RunResult,
        facts: RunFacts,
        action: Action,
        auto: bool,
    }

    fn found() -> RunResult {
        RunResult::Found { by_script: true }
    }

    fn clean() -> RunResult {
        RunResult::Clean { by_script: true }
    }

    fn active() -> Rule {
        a_rule(State::Active, Level::User, &["S:two-jobs"])
    }

    fn archived() -> Rule {
        a_rule(State::Archived, Level::User, &["S:two-jobs"])
    }

    fn by_horch() -> Summary {
        Summary {
            archived_at: Some("2026-12-01T00:00:00Z".into()),
            archived_by: Some("horch".into()),
            ..Summary::default()
        }
    }

    fn active_cases() -> Vec<Case> {
        let none = RunFacts {
            tracked: vec!["README.md".into()],
            ..RunFacts::default()
        };
        vec![
            Case {
                name: "reword",
                rule: active(),
                summary: Summary {
                    found_injected_since_text: 2,
                    ..Summary::default()
                },
                result: found(),
                facts: injected(facts_with(vec![])),
                action: Action::Reword,
                auto: false,
            },
            Case {
                name: "needed",
                rule: active(),
                summary: Summary {
                    found_injected_since_text: 1,
                    ..Summary::default()
                },
                result: found(),
                facts: injected(facts_with(vec![])),
                action: Action::Keep,
                auto: true,
            },
            Case {
                name: "no-match",
                rule: a_rule(State::Active, Level::Project, &["S:two-jobs"]),
                summary: Summary::default(),
                result: RunResult::NoMatch,
                facts: none,
                action: Action::Archive,
                auto: true,
            },
            Case {
                name: "clean-streak",
                rule: active(),
                summary: Summary {
                    clean_injected_streak: 5,
                    ..Summary::default()
                },
                result: clean(),
                facts: injected(facts_with(vec![])),
                action: Action::Archive,
                auto: true,
            },
            Case {
                name: "unmeasured-streak",
                rule: active(),
                summary: Summary {
                    unmeasured_streak: 5,
                    ..Summary::default()
                },
                result: RunResult::Unmeasured,
                facts: facts_with(vec![]),
                action: Action::Archive,
                auto: false,
            },
            Case {
                name: "keep",
                rule: active(),
                summary: Summary {
                    clean_injected_streak: 4,
                    ..Summary::default()
                },
                result: clean(),
                facts: injected(facts_with(vec![])),
                action: Action::Keep,
                auto: true,
            },
        ]
    }

    fn archived_cases() -> Vec<Case> {
        vec![
            Case {
                name: "needed-again",
                rule: archived(),
                summary: by_horch(),
                result: found(),
                facts: facts_with(vec![]),
                action: Action::Restore,
                auto: true,
            },
            Case {
                name: "not-needed",
                rule: archived(),
                summary: Summary {
                    clean_not_injected_since_archive: 5,
                    ..by_horch()
                },
                result: clean(),
                facts: facts_with(vec![]),
                action: Action::Remove,
                auto: false,
            },
            Case {
                name: "keep",
                rule: archived(),
                summary: Summary {
                    clean_not_injected_since_archive: 4,
                    ..by_horch()
                },
                result: clean(),
                facts: facts_with(vec![]),
                action: Action::Keep,
                auto: true,
            },
        ]
    }

    fn decide(rule: &Rule, summary: &Summary, result: RunResult, facts: &RunFacts) -> Verdict {
        verdict(
            rule,
            summary,
            &result,
            facts,
            &Config::default(),
            "2026-12-20",
        )
    }

    #[test]
    fn every_row_of_the_verdict_table_has_a_case() {
        let cases: Vec<Case> = active_cases().into_iter().chain(archived_cases()).collect();
        assert_eq!(cases.len(), 9);
        for case in cases {
            let got = decide(&case.rule, &case.summary, case.result, &case.facts);
            let label = format!("{} ({})", case.name, case.rule.state.as_str());
            assert_eq!(got.test, case.name, "{label}: {}", got.reason);
            assert_eq!((got.action, got.auto), (case.action, case.auto), "{label}");
            assert!(!got.needs_judgement, "{label}");
        }
    }

    #[test]
    fn an_archive_older_than_remove_after_days_is_removed() {
        let summary = Summary {
            archived_at: Some("2026-06-01T00:00:00Z".into()),
            ..by_horch()
        };
        let got = decide(&archived(), &summary, clean(), &facts_with(vec![]));
        assert_eq!((got.action, got.test), (Action::Remove, "not-needed"));
        assert_eq!(got.reason, "archived 202 days ago");
    }

    #[test]
    fn a_restored_rule_needs_twice_the_clean_runs() {
        let facts = injected(facts_with(vec![]));
        let streak = |restores: usize, clean_injected_streak: usize| {
            let summary = Summary {
                restores,
                clean_injected_streak,
                ..Summary::default()
            };
            decide(&active(), &summary, clean(), &facts).action
        };
        assert_eq!(streak(1, 9), Action::Keep);
        assert_eq!(streak(1, 10), Action::Archive);
        assert_eq!(streak(2, 19), Action::Keep);
        assert_eq!(streak(2, 20), Action::Archive);
        assert_eq!(streak(3, 20), Action::Archive);
    }

    #[test]
    fn an_operator_archive_is_never_restored_by_script() {
        let summary = Summary {
            archived_by: Some("operator".into()),
            ..by_horch()
        };
        let got = decide(&archived(), &summary, found(), &facts_with(vec![]));
        assert_eq!(
            (got.action, got.auto, got.test),
            (Action::Restore, false, "needed-again")
        );
    }

    #[test]
    fn an_unavailable_lane_gives_unmeasured_never_clean() {
        let mut facts = facts_with(vec![]);
        facts.lanes_unavailable = vec!["S".into()];
        assert_eq!(run_result(&active(), &facts), RunResult::Unmeasured);
        assert_eq!(
            run_event(&active(), &facts, RunResult::Unmeasured),
            Some(EventKind::Unmeasured {
                reason: "lane S unavailable".into()
            })
        );
        let two_lanes = a_rule(State::Active, Level::User, &["S:two-jobs", "A:shallow"]);
        assert_eq!(run_result(&two_lanes, &facts), clean());
    }

    #[test]
    fn a_candidate_outside_the_changed_lines_is_not_a_hit() {
        let outside = facts_with(vec![candidate("two-jobs", 11, 30)]);
        assert_eq!(run_result(&active(), &outside), clean());
        let other_key = facts_with(vec![candidate("shallow", 5, 6)]);
        assert_eq!(run_result(&active(), &other_key), clean());
        let inside = injected(facts_with(vec![candidate("two-jobs", 10, 30)]));
        assert_eq!(run_result(&active(), &inside), found());
        assert_eq!(
            run_event(&active(), &inside, found()),
            Some(EventKind::Found {
                injected: true,
                files: vec!["src/a.rs".into()],
                candidates: vec!["S-10".into()],
                by: "script".into(),
            })
        );
        let elsewhere = RunFacts {
            changed: vec![ChangedFile {
                path: "docs/a.md".into(),
                ranges: vec![(1, 10)],
            }],
            ..inside
        };
        assert_eq!(run_result(&active(), &elsewhere), RunResult::NoMatch);
    }

    #[test]
    fn a_rule_with_no_detects_needs_judgement() {
        let rule = a_rule(State::Active, Level::User, &[]);
        let facts = facts_with(vec![candidate("two-jobs", 1, 2)]);
        let result = run_result(&rule, &facts);
        assert_eq!(result, RunResult::Unmeasured);
        let got = decide(&rule, &Summary::default(), result, &facts);
        assert!(got.needs_judgement);
        assert_eq!(got.action, Action::Keep);
    }

    #[test]
    fn a_judgement_overrides_the_script_result() {
        let text = r#"{"rust-one-job": {"result": "clean", "verdict": "archive", "note": "a linter covers it"}}"#;
        let facts = RunFacts {
            judgements: parse_judgements(text).unwrap(),
            ..facts_with(vec![candidate("two-jobs", 1, 2)])
        };
        let result = run_result(&active(), &facts);
        assert_eq!(result, RunResult::Clean { by_script: false });
        let got = decide(&active(), &Summary::default(), result, &facts);
        assert_eq!(
            (got.action, got.auto, got.test, got.reason.as_str()),
            (Action::Archive, false, "judgement", "a linter covers it")
        );
        let bad = r#"{"rust-one-job": {"result": "maybe", "verdict": null, "note": ""}}"#;
        let err = format!("{:#}", parse_judgements(bad).unwrap_err());
        assert!(err.contains("give found or clean"), "{err}");
    }

    #[test]
    fn changed_from_diff_reads_added_ranges_and_skips_deleted_files() {
        let diff = "\
diff --git a/src/a.rs b/src/a.rs
--- a/src/a.rs
+++ b/src/a.rs
@@ -3,0 +4,2 @@ fn a() {
+x
+y
@@ -10 +12 @@
-old
+new
@@ -20,2 +21,0 @@
-gone
-gone
diff --git a/src/b.rs b/src/b.rs
deleted file mode 100644
--- a/src/b.rs
+++ /dev/null
@@ -1,3 +0,0 @@
-a
-b
-c
diff --git a/src/c.rs b/src/c.rs
new file mode 100644
--- /dev/null
+++ b/src/c.rs
@@ -0,0 +1,3 @@
+++ b/not-a-file
+b
+c
";
        assert_eq!(
            changed_from_diff(diff),
            [
                ChangedFile {
                    path: "src/a.rs".into(),
                    ranges: vec![(4, 5), (12, 12)],
                },
                ChangedFile {
                    path: "src/c.rs".into(),
                    ranges: vec![(1, 3)],
                },
            ]
        );
    }

    fn general_rule() -> Rule {
        Rule {
            language: "all".into(),
            paths: Vec::new(),
            ..active()
        }
    }

    fn python_run() -> RunFacts {
        let mut facts = injected(facts_with(vec![]));
        facts.changed[0].path = "web/a.py".into();
        facts.tracked = vec!["web/a.py".into()];
        facts
    }

    #[test]
    fn a_general_rule_matches_each_changed_file_and_gets_evidence() {
        let facts = python_run();
        assert_eq!(matched(&general_rule(), &facts).len(), 1);
        let result = run_result(&general_rule(), &facts);
        assert_eq!(result, clean());
        assert!(matches!(
            run_event(&general_rule(), &facts, result),
            Some(EventKind::Clean {
                injected: true,
                matched_files: 1,
                ..
            })
        ));
    }

    #[test]
    fn a_general_rule_is_archived_by_the_same_clean_streak() {
        let summary = Summary {
            clean_injected_streak: 5,
            ..Summary::default()
        };
        let got = decide(&general_rule(), &summary, clean(), &python_run());
        assert_eq!(
            (got.action, got.auto, got.test),
            (Action::Archive, true, "clean-streak")
        );
        let project = Rule {
            level: Level::Project,
            ..general_rule()
        };
        let got = decide(&project, &Summary::default(), clean(), &python_run());
        assert_eq!(got.test, "keep");
    }

    #[test]
    fn contradicts_lists_a_do_and_a_do_not_rule_with_one_key() {
        let with = |id: &str, kind: &str, detects: &[&str], state: State| Rule {
            id: id.into(),
            kind: Some(kind.into()),
            ..a_rule(state, Level::User, detects)
        };
        let rules = vec![
            with("rust-a", "do", &["S:two-jobs", "A:shallow"], State::Active),
            with("rust-b", "do-not", &["A:shallow"], State::Active),
            with("rust-c", "do", &["A:shallow"], State::Active),
            with("rust-d", "do-not", &["S:two-jobs"], State::Archived),
            Rule {
                language: "python".into(),
                ..with("python-e", "do-not", &["S:two-jobs"], State::Active)
            },
        ];
        assert_eq!(
            contradicts(&rules),
            [
                ("rust-a".to_string(), "rust-b".to_string()),
                ("rust-b".to_string(), "rust-c".to_string()),
            ]
        );
    }
}
