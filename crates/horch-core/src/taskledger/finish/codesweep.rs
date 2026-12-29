use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{Ctx, Outcome};
use crate::taskledger::evidence::{self, NewRunFile};
use crate::taskledger::map;
use crate::taskledger::model::{
    Actor, EventKind, OutboxEvent, ReviewMode, RunFileKind, TaskKind, WorkerStatus, WorktreeMode,
};
use crate::taskledger::store::Store;
use crate::taskledger::tasks::{self, NewTask, Task};
use crate::taskledger::util::{self, About};
use crate::taskledger::workers;
use crate::{digest, fsx};

pub const REVIEWERS: &[(&str, &str, &str)] = &[
    ("b", "bug-hunter", "correctness"),
    ("v", "vulnerability-scanner", "security"),
    ("s", "structure-inspector", "architecture"),
    ("e", "efficiency-auditor", "performance"),
    ("c", "clarity-checker", "maintainability"),
    ("t", "coverage-analyst", "testing"),
    ("g", "contract-guardian", "contract safety"),
    ("w", "waste-detector", "simplification"),
    ("r", "reliability-auditor", "reliability"),
    ("d", "dependency-examiner", "dependencies"),
    ("j", "power-of-ten-reviewer", "JPL Power of Ten"),
    ("u", "interface-auditor", "UI"),
];

struct Signals<'a> {
    diff: String,
    added: String,
    files: &'a [String],
    lines: usize,
    deleted: usize,
}

impl<'a> Signals<'a> {
    fn new(diff: &str, files: &'a [String]) -> Signals<'a> {
        let added: Vec<&str> = diff
            .lines()
            .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
            .collect();
        Signals {
            diff: diff.to_lowercase(),
            added: added.join("\n").to_lowercase(),
            files,
            lines: diff.lines().count(),
            deleted: diff
                .lines()
                .filter(|l| l.starts_with('-') && !l.starts_with("---"))
                .count(),
        }
    }

    fn adds(&self, words: &[&str]) -> bool {
        words.iter().any(|w| self.added.contains(w))
    }

    fn file_ends_with(&self, ends: &[&str]) -> bool {
        self.files
            .iter()
            .any(|f| ends.iter().any(|e| f.ends_with(e)))
    }
}

fn security(s: &Signals<'_>) -> bool {
    s.adds(&[
        "auth",
        "password",
        "token",
        "secret",
        "crypt",
        "sanitiz",
        "escape",
        "sql",
        "exec(",
        "unsafe",
        "credential",
    ])
}

fn new_files(s: &Signals<'_>) -> bool {
    s.diff.contains("new file mode")
        || s.diff.contains("rename from")
        || s.adds(&["pub trait", "interface ", "pub struct", "impl "])
}

fn hot_paths(s: &Signals<'_>) -> bool {
    s.adds(&[
        "for ", "while ", "loop", "async", "await", "cache", "query", ".iter()", "select ",
    ])
}

fn tests_or_code_changed(s: &Signals<'_>) -> bool {
    s.files
        .iter()
        .any(|f| f.contains("test") || !f.ends_with(".md"))
}

fn contracts(s: &Signals<'_>) -> bool {
    s.adds(&[
        "pub fn",
        "pub mod",
        "export ",
        "create table",
        "alter table",
        "schema",
        "#[derive(serialize",
        "class_name ",
        "signal ",
        "@export",
        "public class ",
        "public struct ",
        "public interface ",
        "#[godot_api]",
    ])
}

fn large_change(s: &Signals<'_>) -> bool {
    s.lines > 400 || s.deleted > 100
}

fn resources(s: &Signals<'_>) -> bool {
    s.adds(&[
        "lock", "mutex", "thread", "spawn", "file", "socket", "drop(", "close", "kill", "signal",
    ])
}

fn touches_dependencies(s: &Signals<'_>) -> bool {
    s.file_ends_with(&[
        "Cargo.toml",
        "package.json",
        "requirements.txt",
        "go.mod",
        "Cargo.lock",
        ".csproj",
        "Directory.Packages.props",
        "project.godot",
        ".gdextension",
        "plugin.cfg",
    ])
}

fn loose_rules(s: &Signals<'_>) -> bool {
    s.adds(&[
        " as ",
        "unwrap()",
        "#[allow",
        "eslint-disable",
        "type: ignore",
        "any)",
    ]) || s.lines > 200
}

fn touches_ui(s: &Signals<'_>) -> bool {
    const UI: &[&str] = &[
        "html", "css", "scss", "tsx", "jsx", "vue", "svelte", "tscn", "tres",
    ];
    s.files.iter().any(|f| {
        Path::new(f)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| UI.contains(&e))
    })
}

type Rule = fn(&Signals<'_>) -> bool;
const RULES: &[(&str, Rule)] = &[
    ("v", security),
    ("s", new_files),
    ("e", hot_paths),
    ("t", tests_or_code_changed),
    ("g", contracts),
    ("w", large_change),
    ("r", resources),
    ("d", touches_dependencies),
    ("j", loose_rules),
    ("u", touches_ui),
];

pub fn triage(diff: &str, files: &[String]) -> Vec<&'static str> {
    let signals = Signals::new(diff, files);
    let mut out = vec!["b", "c"];
    out.extend(
        RULES
            .iter()
            .filter(|(_, picks)| picks(&signals))
            .map(|(code, _)| *code),
    );
    out
}

const DOMAIN_REVIEWERS: &[(&str, &[&str])] = &[
    (
        "godot-code-reviewer",
        &[".gd", ".tscn", ".tres", ".gdextension", "project.godot"],
    ),
    ("rust-reviewer", &[".rs", "Cargo.toml"]),
    ("swift-reviewer", &[".swift", "Package.swift"]),
    (
        "ue-code-reviewer",
        &[".uproject", ".uplugin", ".Build.cs", ".Target.cs"],
    ),
];

pub fn domain_reviewer(files: &[String]) -> Option<&'static str> {
    DOMAIN_REVIEWERS
        .iter()
        .find(|(_, ends)| files.iter().any(|f| ends.iter().any(|e| f.ends_with(e))))
        .map(|(persona, _)| *persona)
}

fn is_down(persona: &str, down: &[(String, String)]) -> bool {
    down.iter().any(|(p, _)| p == persona)
}

fn first_reviewers<'a>(
    named: &'a [String],
    domain: Option<&'a str>,
    down: &[(String, String)],
) -> Vec<&'a str> {
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    if named.iter().all(|name| is_down(name, down)) {
        return domain.into_iter().collect();
    }
    named
}

pub fn slot_reviewers<'a>(
    first: impl IntoIterator<Item = &'a str>,
    round: u32,
    persona: &'a str,
    fallback: &'a str,
    down: &[(String, String)],
    slots: usize,
) -> Vec<(&'a str, &'a str)> {
    let mut out = vec![(persona, fallback); slots];
    if round > 1 {
        return out;
    }
    let usable = first.into_iter().filter(|name| !is_down(name, down));
    for (slot, name) in out.iter_mut().zip(usable) {
        if name != persona {
            *slot = (name, persona);
        }
    }
    out
}

fn reviewer_name(code: &str) -> &'static str {
    REVIEWERS
        .iter()
        .find(|(c, _, _)| *c == code)
        .map(|(_, n, _)| *n)
        .unwrap_or("reviewer")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "(String, String, String)", into = "(String, String, String)")]
struct RoundReview {
    code: String,
    task_id: String,
    findings: String,
}

impl From<(String, String, String)> for RoundReview {
    fn from((code, task_id, findings): (String, String, String)) -> RoundReview {
        RoundReview {
            code,
            task_id,
            findings,
        }
    }
}

impl From<RoundReview> for (String, String, String) {
    fn from(review: RoundReview) -> (String, String, String) {
        (review.code, review.task_id, review.findings)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    round: u32,
    tree: String,
    dir: String,
    reviews: Vec<RoundReview>,
    #[serde(default)]
    requeues: BTreeMap<String, u32>,
    #[serde(default)]
    since_tree: Option<String>,
    #[serde(default)]
    ids: BTreeMap<String, String>,
    #[serde(default)]
    last_id: u32,
    #[serde(default)]
    redo: bool,
    #[serde(default)]
    rereviews: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    open_critical: Vec<Finding>,
    #[serde(default)]
    base_commit: Option<String>,
}

fn review_mode(task: &Task) -> ReviewMode {
    task.review_mode
        .as_deref()
        .and_then(|m| ReviewMode::parse(m).ok())
        .unwrap_or(ReviewMode::Full)
}

fn max_rounds(mode: ReviewMode) -> u32 {
    match mode {
        ReviewMode::NoReview => 0,
        ReviewMode::Light => 1,
        ReviewMode::Full => 3,
    }
}

fn max_reviewers(mode: ReviewMode) -> usize {
    match mode {
        ReviewMode::Light => 2,
        ReviewMode::NoReview | ReviewMode::Full => 3,
    }
}

const MAX_REQUEUES: u32 = 2;
const MAX_REREVIEWS: u32 = 2;
const MAX_FINDINGS_BYTES: u64 = 256 * 1024;

fn state_path(evidence_root: &Path, task_id: &str) -> PathBuf {
    super::task_dir(evidence_root, task_id).join("code-sweep-state.json")
}

fn load_state(evidence_root: &Path, task_id: &str) -> Option<State> {
    std::fs::read(state_path(evidence_root, task_id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn load(cx: &Ctx<'_>) -> Option<State> {
    if let Some(state) = load_state(&cx.tools.evidence_root, &cx.task.task_id) {
        return Some(state);
    }
    let legacy = cx.evidence_dir.join("code-sweep-state.json");
    let state: State = serde_json::from_slice(&std::fs::read(&legacy).ok()?).ok()?;
    save(cx, &state).ok()?;
    let _ = std::fs::remove_file(legacy);
    Some(state)
}

fn save(cx: &Ctx<'_>, state: &State) -> Result<()> {
    save_state(&cx.tools.evidence_root, &cx.task.task_id, state)
}

fn save_state(evidence_root: &Path, task_id: &str, state: &State) -> Result<()> {
    let path = state_path(evidence_root, task_id);
    std::fs::create_dir_all(path.parent().expect("a task folder"))?;
    std::fs::write(path, serde_json::to_vec_pretty(state)?)?;
    Ok(())
}

pub fn forget_tree(conn: &rusqlite::Connection, evidence_root: &Path, task_id: &str) -> Result<()> {
    let Some(mut state) = load_state(evidence_root, task_id) else {
        bail!("the task has no code-sweep round yet: run horch ledger finish");
    };
    if state.redo {
        return Ok(());
    }
    let mut lost = Vec::new();
    for review in &state.reviews {
        if is_lost(conn, review)? {
            lost.push(review.findings.as_str());
        }
    }
    if lost.is_empty() {
        bail!(
            "every review of round {} is in or still runs, so the round stands. Fix its findings and commit, or ask the orchestrator to waive one",
            state.round
        );
    }
    if state.rereviews >= MAX_REREVIEWS {
        ask_for_lost_reviews(conn, &tasks::get(conn, task_id)?, state.round, &lost)?;
        bail!(
            "round {} was reviewed again {MAX_REREVIEWS} times, which is the limit, and a review is still lost. horch asked the orchestrator",
            state.round
        );
    }
    state.tree.clear();
    state.redo = true;
    state.rereviews += 1;
    save_state(evidence_root, task_id, &state)
}

fn ask_for_lost_reviews(
    conn: &rusqlite::Connection,
    task: &Task,
    round: u32,
    lost: &[&str],
) -> Result<()> {
    let text = format!(
        "QUESTION: {short} code-sweep round {round} was reviewed again {MAX_REREVIEWS} times, which is the limit, and these findings files are still missing or unreadable: {files}. \
         Let a reviewer write each file in the form that its review ticket states. Then tell the author to run horch ledger finish",
        short = task.short(),
        files = lost.join(", "),
    );
    queue_question(conn, task, &format!("round-{round}:rereviews"), &text)
}

fn is_lost(conn: &rusqlite::Connection, review: &RoundReview) -> Result<bool> {
    let task = tasks::get(conn, &review.task_id)?;
    Ok(task.status == "cancelled" || (task.status == "done" && !has_readable_report(review)))
}

fn has_readable_report(review: &RoundReview) -> bool {
    std::fs::read_to_string(&review.findings).is_ok_and(|text| report_fault(&text).is_none())
}

fn reviewer_persona(author_harness: Option<&str>) -> &'static str {
    match author_harness {
        Some("codex") => "architect-reviewer",
        _ => "codex-reviewer",
    }
}

pub fn other_reviewer(persona: &str) -> &'static str {
    match persona {
        "architect-reviewer" => "codex-reviewer",
        "architect-reviewer-light" => "codex-reviewer-light",
        "codex-reviewer-light" => "architect-reviewer-light",
        _ => "architect-reviewer",
    }
}

fn cheaper_reviewer(persona: &str) -> &'static str {
    if persona == "architect-reviewer" {
        "architect-reviewer-light"
    } else {
        "codex-reviewer-light"
    }
}

struct Personas {
    primary: &'static str,
    fallback: &'static str,
    swapped: Option<String>,
}

fn reviewer_personas(cx: &Ctx<'_>, round: u32) -> Personas {
    let usual = reviewer_persona(cx.worker.harness.as_deref());
    let other = other_reviewer(usual);
    let down = |p: &str| {
        cx.tools
            .reviewers_down
            .iter()
            .find(|(d, _)| d == p)
            .map(|(_, why)| why.clone())
    };
    let (able, swapped) = match (down(usual), down(other)) {
        (Some(why), None) => (other, Some(format!("{usual} cannot run here ({why})"))),
        _ => (usual, None),
    };
    let primary = if round > 1 {
        cheaper_reviewer(able)
    } else {
        able
    };
    Personas {
        primary,
        fallback: other_reviewer(primary),
        swapped,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Waiver {
    pub round: u32,
    pub id: String,
    pub reason: String,
}

fn waivers_path(evidence_root: &Path, task_id: &str) -> PathBuf {
    super::task_dir(evidence_root, task_id).join("code-sweep-waivers.json")
}

pub fn waivers(evidence_root: &Path, task_id: &str) -> Vec<Waiver> {
    std::fs::read(waivers_path(evidence_root, task_id))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn worker_in_pane(
    conn: &rusqlite::Connection,
    run_id: &str,
    pane: Option<&str>,
) -> Option<String> {
    conn.query_row(
        "SELECT worker_id FROM workers WHERE run_id = ?1 AND pane_id = ?2
         ORDER BY spawned_at DESC LIMIT 1",
        rusqlite::params![run_id, pane?],
        |row| row.get(0),
    )
    .ok()
}

pub fn waive(
    store: &Store,
    evidence_root: &Path,
    task: &Task,
    id: &str,
    reason: &str,
) -> Result<Waiver> {
    let id = id.trim().to_uppercase();
    let reason = reason.trim();
    if reason.is_empty() {
        bail!(
            "give a reason: horch ledger waive {} {id} \"<reason>\"",
            task.short()
        );
    }
    let waiver = Waiver {
        round: round_with_finding(evidence_root, task, &id)?,
        id,
        reason: reason.to_string(),
    };
    save_waiver(evidence_root, &task.task_id, &waiver)?;
    util::event(
        store.conn(),
        &About {
            run: Some(&task.run_id),
            task: Some(&task.task_id),
            worker: None,
        },
        Actor::Orchestrator,
        EventKind::Verdict,
        &format!(
            "{} code-sweep round {}: {} waived: {}",
            task.short(),
            waiver.round,
            waiver.id,
            waiver.reason
        ),
    )?;
    Ok(waiver)
}

fn round_with_finding(evidence_root: &Path, task: &Task, id: &str) -> Result<u32> {
    let state = load_state(evidence_root, &task.task_id)
        .with_context(|| format!("{} has no code-sweep round", task.short()))?;
    let report_path = Path::new(&state.dir).join("report.md");
    let report = std::fs::read_to_string(&report_path).unwrap_or_default();
    if !report.contains(&format!("- {id} [")) {
        bail!(
            "round {} of {} has no finding {id}; read {}",
            state.round,
            task.short(),
            report_path.display()
        );
    }
    Ok(state.round)
}

fn save_waiver(evidence_root: &Path, task_id: &str, waiver: &Waiver) -> Result<()> {
    let mut all = waivers(evidence_root, task_id);
    all.retain(|w| !(w.round == waiver.round && w.id == waiver.id));
    all.push(waiver.clone());
    std::fs::write(
        waivers_path(evidence_root, task_id),
        serde_json::to_vec_pretty(&all)?,
    )?;
    Ok(())
}

pub(super) fn review_root(root: &Path) -> Result<PathBuf> {
    let dir = root.join(".horch").join("reviews");
    std::fs::create_dir_all(&dir)?;
    let ignore = root.join(".horch").join(".gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "*\n")?;
    }
    Ok(dir)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub severity: String,
    pub reviewer: String,
    pub text: String,
}

pub fn parse_findings(reviewer: &str, text: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for section in sections(text) {
        let Heading::Severity(severity) = section.heading else {
            continue;
        };
        for item in section.lines.iter().filter_map(|l| finding_item(l)) {
            out.push((severity.to_string(), reviewer.to_string(), item.to_string()));
        }
    }
    out
}

fn report_fault(text: &str) -> Option<String> {
    let sections = sections(text);
    ["Critical", "Important"]
        .into_iter()
        .find(|s| !sections.iter().any(|x| x.heading == Heading::Severity(s)))
        .map(|s| format!("it has no heading `## {s}`"))
        .or_else(|| sections.iter().find_map(Section::fault))
}

#[derive(Debug, PartialEq, Eq)]
enum Heading<'a> {
    Opening,
    Severity(&'static str),
    Answers,
    Summary,
    Other(&'a str),
}

struct Section<'a> {
    heading: Heading<'a>,
    lines: Vec<&'a str>,
}

fn sections(text: &str) -> Vec<Section<'_>> {
    let mut out = vec![Section {
        heading: Heading::Opening,
        lines: Vec::new(),
    }];
    for line in text.lines().map(str::trim) {
        let is_in_opening = out.len() == 1;
        match heading_of(line) {
            Some((1, Heading::Other(_))) if is_in_opening => {}
            Some((_, heading)) => out.push(Section {
                heading,
                lines: Vec::new(),
            }),
            None if line.is_empty() || line.starts_with("```") => {}
            None => out.last_mut().expect("an opening").lines.push(line),
        }
    }
    out
}

fn heading_of(line: &str) -> Option<(usize, Heading<'_>)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let title = line[level..].strip_prefix(' ')?;
    let words = title.trim_matches(|c: char| !c.is_alphanumeric());
    let heading = if let Some(severity) = heading_severity(words) {
        Heading::Severity(severity)
    } else if words.eq_ignore_ascii_case("answers") {
        Heading::Answers
    } else if words.eq_ignore_ascii_case("summary") {
        Heading::Summary
    } else {
        Heading::Other(title.trim())
    };
    Some((level, heading))
}

fn heading_severity(heading: &str) -> Option<&'static str> {
    let h = heading.to_lowercase();
    ["Critical", "Important", "Minor"]
        .into_iter()
        .find(|s| h.starts_with(&s.to_lowercase()))
}

impl Section<'_> {
    fn fault(&self) -> Option<String> {
        match self.heading {
            Heading::Severity("Minor") | Heading::Summary => None,
            Heading::Severity(severity) => self.severity_fault(severity),
            Heading::Opening => self
                .lines
                .iter()
                .find(|l| list_item(l).is_some())
                .map(|l| format!("`{l}` stands before the first heading")),
            Heading::Answers => self
                .lines
                .iter()
                .filter_map(|l| finding_item(l))
                .find(|item| is_unknown_ruling(item))
                .map(|item| format!("`{item}` does not say accepted, rejected or fixed")),
            Heading::Other(title) => (!self.lines.is_empty())
                .then(|| format!("it has text under the unknown heading `{title}`")),
        }
    }

    fn severity_fault(&self, severity: &str) -> Option<String> {
        if self.lines.is_empty() {
            return Some(format!("`## {severity}` is empty, without `- none`"));
        }
        let mut is_in_finding = false;
        for line in &self.lines {
            if is_none(list_item(line).unwrap_or(line)) {
                is_in_finding = false;
            } else if finding_item(line).is_some() {
                is_in_finding = true;
            } else if !is_in_finding {
                return Some(format!("`{line}` under `## {severity}` is not a list item"));
            }
        }
        None
    }
}

fn is_unknown_ruling(item: &str) -> bool {
    split_id(item).is_some() && answer_verdict("", item).is_none() && fixed_id(item).is_none()
}

fn finding_item(line: &str) -> Option<&str> {
    list_item(line).filter(|item| !item.is_empty() && !is_none(item))
}

fn list_item(line: &str) -> Option<&str> {
    let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_numbered = numbered.len() < line.len();
    ["- ", "* ", "• "]
        .into_iter()
        .find_map(|mark| line.strip_prefix(mark))
        .or_else(|| {
            [". ", ") "]
                .into_iter()
                .filter(|_| is_numbered)
                .find_map(|mark| numbered.strip_prefix(mark))
        })
        .map(str::trim)
}

fn is_none(item: &str) -> bool {
    item.trim_end_matches('.').eq_ignore_ascii_case("none")
}

pub fn parse_answers(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let (id, why) = l.trim().split_once(':')?;
            let id = id.trim();
            (id.starts_with('F')
                && id[1..].chars().all(|c| c.is_ascii_digit())
                && !why.trim().is_empty())
            .then(|| (id.to_string(), why.trim().to_string()))
        })
        .collect()
}

struct Planned {
    code: String,
    task: NewTask,
    findings: String,
}

fn review_task(
    cx: &Ctx<'_>,
    name: &str,
    ticket: &Path,
    findings: &Path,
    persona: &str,
    fallback: &str,
) -> NewTask {
    let mut t = NewTask::work(
        &format!("Review {}: {name}", cx.task.short()),
        &ticket.to_string_lossy(),
        persona,
    );
    t.fallback = Some(fallback.to_string());
    t.kind = TaskKind::Review;
    t.parent_task_id = Some(cx.task.task_id.clone());
    t.worktree_mode = WorktreeMode::Shared;
    t.priority = -500;
    t.spec_ref = Some(findings.to_string_lossy().into_owned());
    t
}

struct Earlier {
    round: u32,
    report: PathBuf,
    answers: PathBuf,
}

struct RoundPlan<'a> {
    skill: &'a Path,
    diff: &'a RoundDiff,
    round: u32,
    personas: &'a Personas,
    limit: usize,
    earlier: Option<Earlier>,
    open_critical: &'a [Finding],
}

fn earlier_text(e: &Earlier) -> String {
    format!(
        "## Earlier rounds\n\n\
         This round reviews only the change in the diff, not the rest of the branch. The report of round {r}: {report}. \
         The author's answers: {answers}.\n\n\
         - A finding of an earlier round that is still not fixed: write it again with its id first, \
         as `- F<n> <file>:<line> <issue>. Fix: <fix>`.\n\
         - Rule on each answer in {answers}: add 1 line under `## Answers`, \
         `- F<n> accepted` or `- F<n> rejected: <why>`. \
         Write a finding with a rejected answer again under its severity, with its id first.\n\n",
        r = e.round,
        report = e.report.display(),
        answers = e.answers.display(),
    )
}

fn open_critical_text(open: &[Finding]) -> String {
    if open.is_empty() {
        return String::new();
    }
    let list: String = open
        .iter()
        .map(|f| format!("- {} {}\n", f.id, f.text))
        .collect();
    format!(
        "## Open Critical findings\n\n\
         Rule on each finding of this list. Read its code in the worktree, also when the diff does not show it. \
         When it is fixed, write `- F<n> fixed` under `## Answers`. \
         When it is not fixed, write it again under `## Critical`, with its id first. \
         A finding that no reviewer rules on stays open.\n\n\
         {list}\n"
    )
}

fn plan_round(cx: &Ctx<'_>, plan: &RoundPlan<'_>) -> Result<Vec<Planned>> {
    let changed = plan.diff;
    let codes: Vec<&str> = triage(&changed.diff, &changed.files)
        .into_iter()
        .take(plan.limit)
        .collect();
    let ticket = map::ticket_facts(cx.task.ticket_snapshot.as_deref().unwrap_or_default());
    let slots = slot_reviewers(
        first_reviewers(
            &ticket.reviewers,
            domain_reviewer(&changed.files),
            &cx.tools.reviewers_down,
        ),
        plan.round,
        plan.personas.primary,
        plan.personas.fallback,
        &cx.tools.reviewers_down,
        codes.len(),
    );
    codes
        .into_iter()
        .zip(slots)
        .map(|(code, slot)| plan_review(cx, plan, code, slot))
        .collect()
}

fn plan_review(
    cx: &Ctx<'_>,
    plan: &RoundPlan<'_>,
    code: &str,
    (persona, fallback): (&str, &str),
) -> Result<Planned> {
    let (_, name, focus) = REVIEWERS
        .iter()
        .find(|(c, _, _)| *c == code)
        .expect("triage returns known codes");
    let prompt = reviewer_prompt(plan.skill, name)?;
    let findings = plan.diff.dir.join(format!("{name}-findings.md"));
    let ticket = plan.diff.dir.join(format!("{name}.md"));
    let text = ticket_text(cx, plan, (name, focus), &prompt, &findings);
    std::fs::write(&ticket, text)?;
    Ok(Planned {
        code: code.to_string(),
        task: review_task(cx, name, &ticket, &findings, persona, fallback),
        findings: findings.to_string_lossy().into_owned(),
    })
}

fn reviewer_prompt(skill: &Path, name: &str) -> Result<String> {
    let file = skill.join("reviewers").join(format!("{name}.md"));
    std::fs::read_to_string(&file)
        .with_context(|| format!("reading the {name} reviewer prompt {}", file.display()))
}

fn ticket_text(
    cx: &Ctx<'_>,
    plan: &RoundPlan<'_>,
    (name, focus): (&str, &str),
    prompt: &str,
    findings: &Path,
) -> String {
    let earlier = plan.earlier.as_ref().map(earlier_text).unwrap_or_default();
    let open_critical = open_critical_text(plan.open_critical);
    let answers_form = if earlier.is_empty() && open_critical.is_empty() {
        ""
    } else {
        "## Answers\n- none\n"
    };
    format!(
        "# Review {short}: {name} ({focus})\n\n\
         You are the {name} reviewer of a code-sweep review. Review only for your concern.\n\n\
         - The diff: {diff}\n\
         - The changed files: {files}\n\
         - The author's worktree, for the surrounding code (read it, never edit it): {wt}\n\n\
         Read the surrounding code of every changed file. Do not edit any file except your findings file.\n\n\
         {earlier}{open_critical}\
         Write your findings in exactly this form, 1 finding per `- ` line, \
         each with file:line, the issue and the fix. Write `- none` under a heading with no findings.\n\n\
         ```\n## Critical\n- <file>:<line> <issue>. Fix: <fix>\n## Important\n- none\n## Minor\n- none\n{answers_form}```\n\n\
         This form replaces the output format of your reviewer prompt. Use no other heading, except `## Summary` at the end. \
         horch refuses a report in another form.\n\n\
         ## Deliver your findings\n\n\
         If you have a tool that writes files, write your findings to {out}. \
         Then run: horch ledger done \"Critical <n>, Important <n>, Minor <n>\"\n\n\
         If you have no such tool, do not write the file with a shell command. \
         Run this 1 command, and horch checks your findings and writes the file:\n\n\
         ```\nhorch ledger done --findings \"Critical <n>, Important <n>, Minor <n>\" <<'FINDINGS'\n<your findings in the form above>\nFINDINGS\n```\n\n\
         Each <n> is the number of findings under that heading. \
         If horch refuses the findings, correct them and run the command again.\n\n\
         ## Your reviewer prompt\n\n{prompt}\n",
        short = cx.task.short(),
        diff = plan.diff.diff_path.display(),
        files = plan.diff.files.join(", "),
        wt = cx.dir.display(),
        out = findings.display(),
    )
}

pub fn deliver(
    conn: &rusqlite::Connection,
    evidence_root: &Path,
    worker_id: &str,
    counts: &str,
    input: impl Read,
) -> Result<()> {
    if workers::get(conn, worker_id)?.status == WorkerStatus::Done.as_str() {
        return Ok(());
    }
    let (_, task) = super::held_task(conn, worker_id)?;
    let file = findings_file(evidence_root, &task)?;
    let text = read_findings(input)?;
    if let Some(fault) = report_fault(&text) {
        bail!("horch cannot read the findings: {fault}. Write them in the form that your ticket states, then run the command again");
    }
    check_counts(&text, counts)?;
    fsx::write_atomic(&file, text.as_bytes(), fsx::PRIVATE_FILE)?;
    Ok(())
}

fn findings_file(evidence_root: &Path, task: &Task) -> Result<PathBuf> {
    task.parent_task_id
        .as_deref()
        .and_then(|author| load_state(evidence_root, author))
        .and_then(|state| {
            state
                .reviews
                .into_iter()
                .find(|r| r.task_id == task.task_id)
        })
        .map(|review| PathBuf::from(review.findings))
        .with_context(|| {
            format!(
                "{} is not a review of a code sweep, and --findings takes only the findings of one",
                task.short()
            )
        })
}

fn read_findings(input: impl Read) -> Result<String> {
    let mut bytes = Vec::new();
    input
        .take(MAX_FINDINGS_BYTES + 1)
        .read_to_end(&mut bytes)
        .context("reading the findings from stdin")?;
    if bytes.len() as u64 > MAX_FINDINGS_BYTES {
        bail!("the findings are larger than {MAX_FINDINGS_BYTES} bytes. Shorten them, then run the command again");
    }
    let text = String::from_utf8(bytes).context("the findings are not UTF-8 text")?;
    if text.trim().is_empty() {
        bail!("stdin holds no findings. Give them in the command that your ticket states");
    }
    Ok(text)
}

fn check_counts(text: &str, counts: &str) -> Result<()> {
    let [critical, important, minor] = severity_counts(text);
    let found = format!("Critical {critical}, Important {important}, Minor {minor}");
    let said = counts.trim().trim_end_matches('.');
    if !said.eq_ignore_ascii_case(&found) {
        bail!("the summary says `{said}`, and horch reads `{found}` in the findings. Look for a lost finding, correct the summary or the findings, then run the command again");
    }
    Ok(())
}

fn severity_counts(text: &str) -> [usize; 3] {
    let found = parse_findings("", text);
    ["Critical", "Important", "Minor"]
        .map(|severity| found.iter().filter(|f| f.0 == severity).count())
}

fn supersede(tx: &rusqlite::Connection, old: Option<&State>, round: u32) -> Result<Vec<String>> {
    let mut held = Vec::new();
    for review in old.map(|o| o.reviews.as_slice()).unwrap_or_default() {
        let t = tasks::get(tx, &review.task_id)?;
        if has_ended(&t) {
            continue;
        }
        tasks::cancel(tx, &t, &format!("superseded by round {round}"))?;
        held.extend(t.current_worker_id);
    }
    Ok(held)
}

fn has_ended(task: &Task) -> bool {
    matches!(task.status.as_str(), "done" | "cancelled")
}

fn review_ids(state: &State) -> Vec<String> {
    state.reviews.iter().map(|r| r.task_id.clone()).collect()
}

fn wait_for_reviews(store: &Store, cx: &Ctx<'_>, state: &State) -> Result<()> {
    workers::set_wait(
        store.conn(),
        &cx.worker.worker_id,
        workers::REVIEWS_WAIT,
        "waiting for reviewer tasks",
        &review_ids(state),
        workers::REVIEWS_WAIT_SECS,
    )
}

struct RoundDiff {
    dir: PathBuf,
    diff: String,
    diff_path: PathBuf,
    files: Vec<String>,
}

pub fn diff_range(base: &str, since_tree: Option<&str>) -> Vec<String> {
    match since_tree {
        Some(tree) => vec![tree.to_string(), "HEAD".to_string()],
        None => vec![format!("{base}...HEAD")],
    }
}

fn diff_of(cx: &Ctx<'_>, range: &[String]) -> Result<(String, String)> {
    Ok((cx.diff(&[], range)?, cx.diff(&["--name-only"], range)?))
}

fn round_diff(cx: &Ctx<'_>, base: &str, since_tree: Option<&str>, round: u32) -> Result<RoundDiff> {
    let (diff, names) = match diff_of(cx, &diff_range(base, since_tree)) {
        Ok(d) => d,
        Err(_) if since_tree.is_some() => diff_of(cx, &diff_range(base, None))?,
        Err(e) => return Err(e),
    };
    let dir = review_root(&cx.root)?
        .join(format!("T{}-{}", cx.task.seq, &cx.task.task_id[..8]))
        .join(format!("round-{round}"));
    std::fs::create_dir_all(&dir)?;
    let diff_path = dir.join("diff.patch");
    std::fs::write(&diff_path, &diff)?;
    Ok(RoundDiff {
        dir,
        diff,
        diff_path,
        files: names.lines().map(String::from).collect(),
    })
}

fn follow_rebase(cx: &Ctx<'_>, base: &str, mut state: State) -> State {
    let Some(now) = base_commit(cx, base) else {
        return state;
    };
    if let Some(before) = state.base_commit.filter(|before| *before != now) {
        state.tree = replay(cx, &state.tree, &before, &now).unwrap_or_default();
        state.since_tree = state
            .since_tree
            .and_then(|tree| replay(cx, &tree, &before, &now));
    }
    state.base_commit = Some(now);
    state
}

fn base_commit(cx: &Ctx<'_>, base: &str) -> Option<String> {
    cx.tools
        .git
        .run(&cx.dir, &["merge-base", base, "HEAD"])
        .ok()
}

fn replay(cx: &Ctx<'_>, tree: &str, before: &str, now: &str) -> Option<String> {
    if tree.is_empty() {
        return None;
    }
    let from = format!("--merge-base={before}");
    cx.tools
        .git
        .run(&cx.dir, &["merge-tree", "--write-tree", &from, now, tree])
        .ok()
}

fn queued_note(round: u32, shorts: &[String], personas: &Personas) -> String {
    let persona = personas.primary;
    let note = format!(
        "round {round}: {} reviewer tasks queued ({}) for {persona}. horch wakes the orchestrator to spawn them, and tells you when the reviews are in. End your turn now",
        shorts.len(),
        shorts.join(", ")
    );
    match &personas.swapped {
        Some(why) => format!("{why}, so the reviews go to {persona}. {note}"),
        None => note,
    }
}

fn add_round(
    store: &mut Store,
    cx: &Ctx<'_>,
    old: Option<&State>,
    round: State,
    planned: &[Planned],
) -> Result<(State, Vec<String>, Vec<String>)> {
    store.immediate(|tx| {
        let stop = supersede(tx, old, round.round)?;
        let mut state = round;
        let mut shorts = Vec::new();
        for p in planned {
            let added = tasks::add(tx, cx.run, &p.task, Actor::Worker)?;
            shorts.push(added.short());
            state.reviews.push(RoundReview {
                code: p.code.clone(),
                task_id: added.task_id,
                findings: p.findings.clone(),
            });
        }
        Ok((state, shorts, stop))
    })
}

fn next_round(old: Option<&State>, was_reviewed: bool) -> (u32, Option<String>) {
    match old {
        None => (1, None),
        Some(o) if o.redo => (o.round, o.since_tree.clone()),
        Some(o) if !was_reviewed => (o.round + 1, o.since_tree.clone()),
        Some(o) => (o.round + 1, Some(o.tree.clone()).filter(|t| !t.is_empty())),
    }
}

fn is_reviewed(conn: &rusqlite::Connection, state: &State) -> Result<bool> {
    for review in &state.reviews {
        let task = tasks::get(conn, &review.task_id)?;
        if task.status != "done" || !has_readable_report(review) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn carried_answers(dir: &Path, round: u32) -> Vec<(String, String)> {
    let mut merged: BTreeMap<u32, (String, String)> = BTreeMap::new();
    for r in 1..=round {
        let file = round_dir(dir, r).join("answers.md");
        for (id, why) in parse_answers(&std::fs::read_to_string(file).unwrap_or_default()) {
            let n = id[1..].parse().unwrap_or(0);
            merged.insert(n, (id, why));
        }
    }
    merged.into_values().collect()
}

fn round_dir(dir: &Path, round: u32) -> PathBuf {
    dir.parent().unwrap_or(dir).join(format!("round-{round}"))
}

fn earlier(old: Option<&State>, d: &RoundDiff, round: u32) -> Result<Option<Earlier>> {
    if old.is_none() || round < 2 {
        return Ok(None);
    }
    let before = round - 1;
    let answers = d.dir.join("answers.md");
    let carried = carried_answers(&d.dir, before);
    if !answers.exists() {
        let text: String = carried
            .iter()
            .map(|(id, why)| format!("{id}: {why}\n"))
            .collect();
        std::fs::write(&answers, text)?;
    }
    Ok(Some(Earlier {
        round: before,
        report: round_dir(&d.dir, before).join("report.md"),
        answers,
    }))
}

fn clear_findings(old: Option<&State>) {
    for review in old
        .filter(|o| o.redo)
        .map(|o| o.reviews.as_slice())
        .unwrap_or_default()
    {
        let _ = std::fs::remove_file(&review.findings);
    }
}

fn queue_round(
    store: &mut Store,
    cx: &Ctx<'_>,
    skill: &Path,
    base: &str,
    tree: &str,
    old: Option<&State>,
) -> Result<Outcome> {
    let was_reviewed = old.map_or(Ok(false), |o| is_reviewed(store.conn(), o))?;
    let (round, since_tree) = next_round(old, was_reviewed);
    let diff = round_diff(cx, base, since_tree.as_deref(), round)?;
    let mut before = old.cloned().unwrap_or_default();
    let open_critical = open_criticals(cx, &mut before);
    clear_findings(old);
    let personas = reviewer_personas(cx, round);
    let plan = RoundPlan {
        skill,
        diff: &diff,
        round,
        personas: &personas,
        limit: max_reviewers(review_mode(cx.task)),
        earlier: earlier(old, &diff, round)?,
        open_critical: &open_critical,
    };
    let planned = plan_round(cx, &plan)?;
    let empty = State {
        round,
        tree: tree.to_string(),
        dir: diff.dir.to_string_lossy().into_owned(),
        since_tree,
        ids: before.ids,
        last_id: before.last_id,
        rereviews: if before.redo { before.rereviews } else { 0 },
        open_critical,
        base_commit: base_commit(cx, base),
        ..State::default()
    };
    let (state, shorts, stop) = add_round(store, cx, old, empty, &planned)?;
    save(cx, &state)?;
    wait_for_reviews(store, cx, &state)?;
    let note = queued_note(round, &shorts, &personas);
    let mut out = Outcome::waiting(&note, review_ids(&state)).judged(Some(tree.to_string()));
    out.stop_workers = stop;
    Ok(out)
}

fn open_criticals(cx: &Ctx<'_>, state: &mut State) -> Vec<Finding> {
    let graded = grade_reviews(state);
    let rulings = Rulings::read(cx, state, &graded.verdicts);
    judge(&graded, &rulings)
        .critical
        .into_iter()
        .cloned()
        .collect()
}

fn requeue_cancelled(store: &mut Store, cx: &Ctx<'_>, state: &mut State) -> Result<Vec<String>> {
    let (again, next) = store.immediate(|tx| {
        let mut again = Vec::new();
        let mut next = state.clone();
        for review in &mut next.reviews {
            let old = tasks::get(tx, &review.task_id)?;
            let count = next.requeues.entry(review.code.clone()).or_default();
            if old.status != "cancelled" || *count >= MAX_REQUEUES {
                continue;
            }
            *count += 1;
            let _ = std::fs::remove_file(&review.findings);
            let new = repeated_review(cx, review, &old);
            let added = tasks::add(tx, cx.run, &new, Actor::Worker)?;
            again.push(added.short());
            review.task_id = added.task_id;
        }
        Ok((again, next))
    })?;
    if !again.is_empty() {
        *state = next;
        save(cx, state)?;
    }
    Ok(again)
}

fn repeated_review(cx: &Ctx<'_>, review: &RoundReview, old: &Task) -> NewTask {
    let persona = old
        .claimable_by
        .as_deref()
        .or(old.primary_persona.as_deref())
        .unwrap_or_else(|| reviewer_persona(None));
    review_task(
        cx,
        reviewer_name(&review.code),
        Path::new(old.task_file.as_deref().unwrap_or_default()),
        Path::new(&review.findings),
        persona,
        other_reviewer(persona),
    )
}

fn pending_reviews(store: &Store, state: &State) -> Result<Vec<String>> {
    let mut pending = Vec::new();
    for review in &state.reviews {
        let t = tasks::get(store.conn(), &review.task_id)?;
        if !has_ended(&t) {
            pending.push(t.short());
        }
    }
    Ok(pending)
}

fn keep_waiting(store: &Store, cx: &Ctx<'_>, state: &State, requeued: bool) -> Result<()> {
    if requeued
        || !workers::waiting(store.conn(), &cx.worker.worker_id)?
            .iter()
            .any(|w| w.kind == workers::REVIEWS_WAIT)
    {
        wait_for_reviews(store, cx, state)?;
    }
    Ok(())
}

fn requeued_note(again: &[String]) -> String {
    if again.is_empty() {
        String::new()
    } else {
        format!(
            "{} cancelled reviews are queued again ({}). ",
            again.len(),
            again.join(", ")
        )
    }
}

fn wait_for_round(
    store: &mut Store,
    cx: &Ctx<'_>,
    state: &mut State,
    tree: &str,
) -> Result<Option<Outcome>> {
    let again = requeue_cancelled(store, cx, state)?;
    let pending = pending_reviews(store, state)?;
    if pending.is_empty() {
        workers::clear_wait(store.conn(), &cx.worker.worker_id, workers::REVIEWS_WAIT)?;
        return Ok(None);
    }
    keep_waiting(store, cx, state, !again.is_empty())?;
    let requeued = requeued_note(&again);
    Ok(Some(
        Outcome::waiting(
            &format!(
                "round {}: {requeued}waiting for reviewer tasks {}. End your turn; horch tells you when they are in",
                state.round,
                pending.join(", ")
            ),
            review_ids(state),
        )
        .judged(Some(tree.to_string())),
    ))
}

struct Graded {
    findings: Vec<Finding>,
    ruled: Vec<String>,
    table: Vec<String>,
    missing: bool,
    unreadable: Vec<Unreadable>,
    verdicts: Vec<AnswerVerdict>,
}

struct Unreadable {
    reviewer: &'static str,
    fault: String,
}

fn table_row(name: &str, text: &str) -> String {
    let [c, i, m] = severity_counts(text);
    let verdict = if text.trim().is_empty() {
        "MISSING"
    } else if c > 0 {
        "FAIL"
    } else if report_fault(text).is_some() {
        "UNREADABLE"
    } else if i > 0 {
        "WARN"
    } else {
        "PASS"
    };
    format!("| {name} | {verdict} | {c} | {i} | {m} |")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerVerdict {
    pub id: String,
    pub reviewer: String,
    pub rejected: Option<String>,
}

pub fn parse_verdicts(reviewer: &str, text: &str) -> Vec<AnswerVerdict> {
    sections(text)
        .iter()
        .filter(|section| section.heading == Heading::Answers)
        .flat_map(|section| &section.lines)
        .filter_map(|line| answer_verdict(reviewer, finding_item(line)?))
        .collect()
}

fn parse_fixed(text: &str) -> Vec<String> {
    sections(text)
        .iter()
        .filter(|section| section.heading == Heading::Answers)
        .flat_map(|section| &section.lines)
        .filter_map(|line| fixed_id(finding_item(line)?))
        .collect()
}

fn fixed_id(item: &str) -> Option<String> {
    let (id, rest) = split_id(item)?;
    rest.trim_start()
        .to_lowercase()
        .starts_with("fixed")
        .then_some(id)
}

fn answer_verdict(reviewer: &str, item: &str) -> Option<AnswerVerdict> {
    let (id, rest) = split_id(item)?;
    let rest = rest.trim_start();
    let lower = rest.to_lowercase();
    let rejected = if lower.starts_with("accepted") {
        None
    } else if lower.starts_with("rejected") {
        let why = rest["rejected".len()..].trim_start_matches([':', ' ']);
        Some(why.trim().to_string())
    } else {
        return None;
    };
    Some(AnswerVerdict {
        id,
        reviewer: reviewer.to_string(),
        rejected,
    })
}

fn split_id(item: &str) -> Option<(String, &str)> {
    let digits = item.strip_prefix('F')?;
    let n = digits.chars().take_while(char::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    let rest = &digits[n..];
    if !(rest.is_empty() || rest.starts_with([' ', ':'])) {
        return None;
    }
    Some((format!("F{}", &digits[..n]), rest.trim_start_matches(':')))
}

pub fn finding_key(reviewer: &str, text: &str) -> String {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or_default();
    let (file, rest): (&str, Vec<&str>) = match first.split_once(':') {
        Some((file, _)) if !file.is_empty() => (file, words.collect()),
        _ => ("", text.split_whitespace().collect()),
    };
    let norm = rest.join(" ").to_lowercase();
    let norm = norm.trim_end_matches(['.', ' ']);
    tasks::ticket_sha(&format!("{file}\n{reviewer}\n{norm}"))
}

impl State {
    fn stands(&self, tree: &str, last_round: u32) -> bool {
        self.tree == tree || (!self.redo && self.round >= last_round)
    }

    fn stable_id(&mut self, reviewer: &str, text: &str) -> (String, String) {
        if let Some((id, rest)) = split_id(text) {
            if self.ids.values().any(|v| *v == id) {
                return (id, rest.trim().to_string());
            }
        }
        let key = finding_key(reviewer, text);
        if let Some(id) = self.ids.get(&key) {
            return (id.clone(), text.to_string());
        }
        self.last_id += 1;
        let id = format!("F{}", self.last_id);
        self.ids.insert(key, id.clone());
        (id, text.to_string())
    }
}

fn grade_reviews(state: &mut State) -> Graded {
    let texts: Vec<(&'static str, String)> = state
        .reviews
        .iter()
        .map(|review| {
            let text = std::fs::read_to_string(&review.findings).unwrap_or_default();
            (reviewer_name(&review.code), text)
        })
        .collect();
    let mut findings: Vec<Finding> = texts
        .iter()
        .flat_map(|(name, text)| parse_findings(name, text))
        .map(|(severity, reviewer, text)| {
            let (id, text) = state.stable_id(&reviewer, &text);
            Finding {
                id,
                severity,
                reviewer,
                text,
            }
        })
        .collect();
    let mut ruled: Vec<String> = findings.iter().map(|f| f.id.clone()).collect();
    ruled.extend(texts.iter().flat_map(|(_, text)| parse_fixed(text)));
    let unruled = state
        .open_critical
        .iter()
        .filter(|f| !ruled.contains(&f.id));
    findings.extend(unruled.cloned());
    Graded {
        findings,
        ruled,
        table: texts.iter().map(|(n, text)| table_row(n, text)).collect(),
        missing: texts.iter().any(|(_, text)| text.trim().is_empty()),
        unreadable: texts
            .iter()
            .filter(|(_, text)| !text.trim().is_empty())
            .filter_map(|(reviewer, text)| {
                Some(Unreadable {
                    reviewer,
                    fault: report_fault(text)?,
                })
            })
            .collect(),
        verdicts: texts
            .iter()
            .flat_map(|(name, text)| parse_verdicts(name, text))
            .collect(),
    }
}

struct Rejection {
    id: String,
    reviewer: String,
    why: String,
}

struct Rulings {
    answers_path: PathBuf,
    answers: Vec<(String, String)>,
    rejected: Vec<Rejection>,
    waived: Vec<Waiver>,
}

impl Rulings {
    fn read(cx: &Ctx<'_>, state: &State, verdicts: &[AnswerVerdict]) -> Rulings {
        let dir = Path::new(&state.dir);
        let answers_path = dir.join("answers.md");
        let before = carried_answers(dir, state.round.saturating_sub(1));
        let mut answers = carried_answers(dir, state.round);
        let is_last = state.round >= max_rounds(review_mode(cx.task));
        let is_judged = |id: &str| {
            before
                .iter()
                .any(|a| a.0 == id && (!is_last || answers.contains(a)))
        };
        let rejected: Vec<Rejection> = verdicts
            .iter()
            .filter(|v| is_judged(&v.id))
            .filter_map(|v| {
                Some(Rejection {
                    id: v.id.clone(),
                    reviewer: v.reviewer.clone(),
                    why: v.rejected.clone()?,
                })
            })
            .collect();
        answers.retain(|(id, _)| !rejected.iter().any(|r| r.id == *id));
        Rulings {
            answers_path,
            answers,
            rejected,
            waived: waivers(&cx.tools.evidence_root, &cx.task.task_id),
        }
    }

    fn answer(&self, id: &str) -> Option<&str> {
        self.answers
            .iter()
            .find(|(a, _)| a == id)
            .map(|(_, why)| why.as_str())
    }

    fn rejection(&self, id: &str) -> Option<&Rejection> {
        self.rejected.iter().find(|r| r.id == id)
    }

    fn waiver(&self, id: &str) -> Option<&Waiver> {
        self.waived.iter().rev().find(|w| w.id == id)
    }

    fn blocks(&self, f: &Finding) -> bool {
        self.waiver(&f.id).is_none() && (f.severity == "Critical" || self.answer(&f.id).is_none())
    }
}

struct Judgement<'a> {
    overall: &'static str,
    missing: bool,
    unreadable: Vec<&'static str>,
    critical: Vec<&'a Finding>,
    open_important: Vec<&'a Finding>,
    rejected: Vec<&'a Finding>,
}

fn judge<'a>(g: &'a Graded, r: &Rulings) -> Judgement<'a> {
    let blocking = |severity: &str| -> Vec<&'a Finding> {
        g.findings
            .iter()
            .filter(|f| f.severity == severity && r.blocks(f))
            .collect()
    };
    let critical = blocking("Critical");
    let open_important = blocking("Important");
    let is_rejected = |f: &&Finding| r.rejection(&f.id).is_some();
    let overall = if !critical.is_empty() || g.missing || !g.unreadable.is_empty() {
        "FAIL"
    } else if g
        .findings
        .iter()
        .any(|f| f.severity == "Important" || f.severity == "Critical")
    {
        "WARN"
    } else {
        "PASS"
    };
    Judgement {
        overall,
        missing: g.missing,
        unreadable: g.unreadable.iter().map(|u| u.reviewer).collect(),
        rejected: open_important.iter().copied().filter(is_rejected).collect(),
        open_important,
        critical,
    }
}

fn render_report(cx: &Ctx<'_>, state: &State, g: &Graded, r: &Rulings, overall: &str) -> String {
    let mut report = format!(
        "# Code sweep of {} (round {})\n\nOverall verdict: {overall}\n\n| Reviewer | Verdict | Critical | Important | Minor |\n|---|---|---|---|---|\n{}\n",
        cx.task.short(),
        state.round,
        g.table.join("\n")
    );
    if !g.unreadable.is_empty() {
        report.push_str("\n## Reports that horch cannot read\n");
    }
    for Unreadable { reviewer, fault } in &g.unreadable {
        report.push_str(&format!("- {reviewer}: {fault}\n"));
    }
    for sev in ["Critical", "Important", "Minor"] {
        report.push_str(&format!("\n## {sev}\n"));
        for f in g.findings.iter().filter(|f| f.severity == sev) {
            report.push_str(&finding_line(f, r));
            if !g.ruled.contains(&f.id) && r.waiver(&f.id).is_none() {
                let settle = if sev == "Critical" {
                    "ask the orchestrator to waive it"
                } else {
                    "answer it as `F<n>: fixed in <commit>`"
                };
                report.push_str(&format!(
                    " — no reviewer of round {} ruled on it, so it stays open. When it is fixed, {settle}",
                    state.round
                ));
            }
            report.push('\n');
        }
    }
    report
}

fn finding_line(f: &Finding, r: &Rulings) -> String {
    let mut line = format!("- {} [{}] {}", f.id, f.reviewer, f.text);
    if let Some(answer) = r.answer(&f.id) {
        line.push_str(&format!(" — answered: {answer}"));
    }
    if let Some(Rejection { reviewer, why, .. }) = r.rejection(&f.id) {
        line.push_str(&format!(" — answer rejected by {reviewer}: {why}"));
    }
    if let Some(waiver) = r.waiver(&f.id) {
        line.push_str(&format!(" — waived by the orchestrator: {}", waiver.reason));
    }
    line
}

fn ids(findings: &[&Finding]) -> String {
    findings
        .iter()
        .map(|f| f.id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

struct Bound<'a> {
    round: u32,
    mode: ReviewMode,
    last: bool,
    moved: bool,
    answers: &'a Path,
    report: &'a Path,
}

impl Bound<'_> {
    fn asks_the_orchestrator(&self, findings: &str) -> String {
        format!(
            "{findings} in round {}, the last review round (Review: {}). horch asked the orchestrator to rule on them",
            self.round,
            self.mode.as_str()
        )
    }
}

impl Judgement<'_> {
    fn blocking(&self) -> Vec<&Finding> {
        self.critical
            .iter()
            .chain(self.open_important.iter())
            .copied()
            .collect()
    }

    fn outcome(&self, bound: &Bound<'_>) -> Outcome {
        let evidence = Some(bound.report.to_path_buf());
        match self.blocked_note(bound) {
            Some(note) => Outcome::fail(self.overall, evidence, &note),
            None => Outcome::pass(self.overall, evidence, &self.passed_note(bound)),
        }
    }

    fn blocked_note(&self, bound: &Bound<'_>) -> Option<String> {
        if self.missing {
            Some(format!(
                "a reviewer finished without a findings file; read {}. To review this tree again, run horch ledger finish --rereview",
                bound.report.display()
            ))
        } else if !self.unreadable.is_empty() {
            Some(format!(
                "horch cannot read the findings of {}, so the review does not count; read {}. To review this tree again, run horch ledger finish --rereview",
                self.unreadable.join(", "),
                bound.report.display()
            ))
        } else if !self.critical.is_empty() {
            Some(self.critical_note(bound))
        } else if !self.open_important.is_empty() {
            Some(self.important_note(bound))
        } else {
            None
        }
    }

    fn critical_note(&self, bound: &Bound<'_>) -> String {
        let report = bound.report.display();
        let findings = format!(
            "{} Critical findings ({})",
            self.critical.len(),
            ids(&self.critical)
        );
        if bound.last {
            format!(
                "{}. A fix is not reviewed again: the orchestrator waives each one. Report: {report}",
                bound.asks_the_orchestrator(&findings)
            )
        } else {
            format!(
                "{findings}. Fix them, commit, and run finish again: the change is reviewed again. Report: {report}"
            )
        }
    }

    fn important_note(&self, bound: &Bound<'_>) -> String {
        let (answers, report) = (bound.answers.display(), bound.report.display());
        let findings = format!(
            "{} Important findings without an answer ({})",
            self.open_important.len(),
            ids(&self.open_important)
        );
        if bound.last {
            format!(
                "{}. Answer each one in {answers} as `F<n>: <reason>` (after a fix: `F<n>: fixed in <commit>`), or wait for a waiver. Then run finish again. Report: {report}",
                bound.asks_the_orchestrator(&findings)
            )
        } else {
            let rejected = if self.rejected.is_empty() {
                String::new()
            } else {
                format!(
                    ". A reviewer rejected the answer to {}: only a fix or a waiver of the orchestrator settles it",
                    ids(&self.rejected)
                )
            };
            format!(
                "{findings}. Fix each one and commit (the change is reviewed again), or answer it in {answers} as `F<n>: <reason>`. Then run finish again. Report: {report}{rejected}"
            )
        }
    }

    fn passed_note(&self, bound: &Bound<'_>) -> String {
        let passed = format!("round {}: {}", bound.round, self.overall);
        if bound.moved {
            format!(
                "{passed}. Round {} is the last review round (Review: {}): the change since it is not reviewed",
                bound.round,
                bound.mode.as_str()
            )
        } else {
            passed
        }
    }
}

fn ask_orchestrator(
    conn: &rusqlite::Connection,
    task: &Task,
    bound: &Bound<'_>,
    blocking: &[&Finding],
    report: &Path,
) -> Result<()> {
    let round = bound.round;
    let list = ids(blocking);
    let first = blocking.first().map_or("F1", |f| f.id.as_str());
    let text = format!(
        "QUESTION: {short} code-sweep round {round} is the last review round, and {n} findings still block ({list}). \
         Waive each one that does not block: horch ledger waive {short} {first} \"<reason>\". \
         Or tell the author to answer it in {answers}. \
         Do not waive a fixed Important finding: the author writes `F<n>: fixed in <commit>` in that file and runs finish again. \
         Only a waiver settles a Critical finding, also after a fix. Report: {report}",
        short = task.short(),
        n = blocking.len(),
        answers = bound.answers.display(),
        report = report.display(),
    );
    queue_question(conn, task, &format!("round-{round}:{list}"), &text)
}

fn queue_question(conn: &rusqlite::Connection, task: &Task, key: &str, text: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO outbox (id, run_id, event, key, text, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            util::new_id(),
            task.run_id,
            OutboxEvent::Question.as_str(),
            format!("{}:code-sweep:{key}", task.task_id),
            text,
            util::now(),
        ],
    )?;
    Ok(())
}

pub fn step(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    let outcome = sweep(store, cx)?;
    record_answers(store, cx)?;
    Ok(outcome)
}

fn record_answers(store: &mut Store, cx: &Ctx<'_>) -> Result<()> {
    let Some(state) = load_state(&cx.tools.evidence_root, &cx.task.task_id) else {
        return Ok(());
    };
    let answers = answers_of_rounds(&state)?;
    let Some((latest, _)) = answers.last() else {
        return Ok(());
    };
    store.immediate(|tx| {
        tx.execute(
            "UPDATE task_steps SET answers_path = ?4
             WHERE task_id = ?1 AND worker_id = ?2 AND seq = ?3",
            rusqlite::params![
                cx.task.task_id,
                cx.worker.worker_id,
                cx.seq,
                latest.to_string_lossy()
            ],
        )?;
        for (path, sha256) in &answers {
            record_answers_file(tx, cx, path, sha256)?;
        }
        Ok(())
    })
}

fn answers_of_rounds(state: &State) -> Result<Vec<(PathBuf, String)>> {
    (1..=state.round)
        .map(|round| round_dir(Path::new(&state.dir), round).join("answers.md"))
        .filter(|path| path.is_file())
        .map(|path| {
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            Ok((path, digest::sha256_bytes(&bytes).hex()))
        })
        .collect()
}

fn record_answers_file(
    conn: &rusqlite::Connection,
    cx: &Ctx<'_>,
    path: &Path,
    sha256: &str,
) -> Result<()> {
    let is_recorded: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM run_files
         WHERE task_id = ?1 AND kind = ?2 AND original_path = ?3 AND sha256 = ?4)",
        rusqlite::params![
            cx.task.task_id,
            RunFileKind::Answers.as_str(),
            path.to_string_lossy(),
            sha256
        ],
        |r| r.get(0),
    )?;
    if is_recorded {
        return Ok(());
    }
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &cx.run.run_id,
            task_id: Some(&cx.task.task_id),
            worker_id: Some(&cx.worker.worker_id),
            kind: RunFileKind::Answers,
            original_path: path,
            evidence_path: None,
            sha256,
        },
    )?;
    Ok(())
}

fn sweep(store: &mut Store, cx: &Ctx<'_>) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    let mode = review_mode(cx.task);
    if mode == ReviewMode::NoReview {
        return Ok(Outcome::not_applicable("the ticket says Review: none"));
    }
    let base = cx.diff_base()?;
    let names = cx.diff(&["--name-only"], &diff_range(&base, None))?;
    let tree = cx.tree()?;
    if names.trim().is_empty() {
        return Ok(Outcome::not_applicable("the branch changes no file").judged(Some(tree)));
    }
    let Some(skill) = skill_dir(cx) else {
        return Ok(Outcome::fail(
            "no skill",
            None,
            "the code-sweep skill was not found. Install the dev plugin's code-sweep skill, or set HORCH_CODE_SWEEP_DIR to its folder (the one that holds reviewers/)",
        ));
    };
    let mut state = match load(cx).map(|state| follow_rebase(cx, &base, state)) {
        Some(state) if state.stands(&tree, max_rounds(mode)) => state,
        old => return queue_round(store, cx, skill, &base, &tree, old.as_ref()),
    };
    if let Some(waiting) = wait_for_round(store, cx, &mut state, &tree)? {
        return Ok(waiting);
    }
    Ok(judge_round(store, cx, &mut state, &tree)?.judged(Some(tree)))
}

fn skill_dir<'a>(cx: &Ctx<'a>) -> Option<&'a Path> {
    cx.tools
        .code_sweep_dir
        .as_deref()
        .filter(|d| d.join("reviewers").is_dir())
}

fn judge_round(store: &Store, cx: &Ctx<'_>, state: &mut State, tree: &str) -> Result<Outcome> {
    let graded = grade_reviews(state);
    save(cx, state)?;
    let rulings = Rulings::read(cx, state, &graded.verdicts);
    let judgement = judge(&graded, &rulings);
    let report = render_report(cx, state, &graded, &rulings, judgement.overall);
    let evidence = cx
        .evidence_dir
        .join(format!("{}-code-sweep-report.md", cx.seq));
    std::fs::write(&evidence, &report)?;
    let round_report = Path::new(&state.dir).join("report.md");
    std::fs::write(&round_report, &report)?;
    let mode = review_mode(cx.task);
    let bound = Bound {
        round: state.round,
        mode,
        last: state.round >= max_rounds(mode),
        moved: state.tree != tree,
        answers: &rulings.answers_path,
        report: &evidence,
    };
    let blocking = judgement.blocking();
    let is_reviewed = !judgement.missing && judgement.unreadable.is_empty();
    if bound.last && is_reviewed && !blocking.is_empty() {
        ask_orchestrator(store.conn(), cx.task, &bound, &blocking, &round_report)?;
    }
    Ok(judgement.outcome(&bound))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triage_always_picks_bugs_and_clarity_and_adds_by_signal() {
        let diff = "+++ b/src/auth.rs\n+fn check(password: &str) {}\n";
        let t = triage(diff, &["src/auth.rs".into()]);
        assert!(t.starts_with(&["b", "c"]));
        assert!(t.contains(&"v"), "{t:?}");
        assert!(!t.contains(&"u"));
        let t = triage("+<div/>\n", &["web/a.tsx".into()]);
        assert!(t.contains(&"u"));
    }

    #[test]
    fn findings_and_answers_parse() {
        let f = parse_findings(
            "bug-hunter",
            "## Critical\n- none\n## Important\n- a.rs:3 off by one. Fix: <=\n## Minor\n- name\n",
        );
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].0, "Important");
        let a = parse_answers("F1: the caller clamps it\nnot an answer\nF2:\n");
        assert_eq!(
            a,
            vec![("F1".to_string(), "the caller clamps it".to_string())]
        );
    }

    #[test]
    fn triage_keeps_the_reviewer_order() {
        let mut diff = String::from(
            "diff --git a/x b/x\nnew file mode 100644\n+let password = 1;\n+pub struct A;\n\
             +for x in y {}\n+pub fn f() {}\n+let l = lock();\n+let n = m as u8;\n",
        );
        diff.push_str(&"+x\n".repeat(400));
        let files: Vec<String> = ["src/a_test.rs", "Cargo.toml", "web/x.tsx"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            triage(&diff, &files),
            ["b", "c", "v", "s", "e", "t", "g", "w", "r", "d", "j", "u"]
        );
        assert_eq!(triage("+x\n", &["README.md".into()]), ["b", "c"]);
        assert_eq!(triage("+x\n", &["a_test.md".into()]), ["b", "c", "t"]);
        let deleted = "-x\n".repeat(101);
        assert_eq!(triage(&deleted, &["a.md".into()]), ["b", "c", "w"]);
    }

    #[test]
    fn findings_outside_a_severity_heading_do_not_count() {
        let f = parse_findings(
            "r",
            "- before any heading\n## Critical\n-  \n- None\n  - a.rs:1 boom  \n## Notes\n- not a finding\n## minor things\n- small\n",
        );
        assert_eq!(
            f,
            vec![
                (
                    "Critical".to_string(),
                    "r".to_string(),
                    "a.rs:1 boom".to_string()
                ),
                ("Minor".to_string(), "r".to_string(), "small".to_string()),
            ]
        );
    }

    #[test]
    fn a_finding_counts_with_any_heading_level_and_any_list_mark() {
        for text in [
            "### Critical\n- a.rs:1 boom\n",
            "# Critical\n- a.rs:1 boom\n",
            "## **Critical**\n- a.rs:1 boom\n",
            "## Critical\n* a.rs:1 boom\n",
            "## Critical\n• a.rs:1 boom\n",
            "## Critical\n1. a.rs:1 boom\n",
            "## Critical\n12) a.rs:1 boom\n",
        ] {
            let found = parse_findings("r", text);
            let boom = ("Critical".into(), "r".into(), "a.rs:1 boom".into());
            assert_eq!(found, [boom], "{text}");
        }
    }

    #[test]
    fn a_report_in_another_format_never_passes() {
        for text in [
            "All good.\n",
            "```\n### BUG-001: boom\n\n**Severity**: Critical\n**File**: a.rs:1\n```\n",
            "**Critical**\n- a.rs:1 boom\n",
            "## Important\n- none\n## Minor\n- none\n",
            "## Critical\n- none\n",
            "## Critical\na.rs:1 boom\n## Important\n- none\n",
            "## Critical\n- none\na.rs:1 boom\n## Important\n- none\n",
            "## Critical\n| a.rs:1 | boom |\n## Important\n- none\n",
            "## Critical\n### a.rs:1 boom\nIt fails.\n## Important\n- none\n",
            "## Critical\n\n## Important\n- none\n",
            "- a.rs:1 boom\n## Critical\n- none\n## Important\n- none\n",
            "## High\n- a.rs:1 boom\n## Critical\n- none\n## Important\n- none\n",
            "## Critical\n- none\n## Important\n- none\n## Answers\n- F1 is not good enough\n",
        ] {
            let mut w = sweep_world(ReviewMode::Light);
            w.finish();
            round_in(&w, &[text]);
            let r = w.finish();
            assert_eq!(verdict(&r), "FAIL", "{text}");
            assert!(!r.complete, "{text}");
            assert!(
                note(&r).starts_with("horch cannot read the findings of bug-hunter"),
                "{text}: {}",
                note(&r)
            );
            let report = std::fs::read_to_string(round_folder(&w, 1).join("report.md")).unwrap();
            assert!(report.contains("\n- bug-hunter: "), "{report}");
        }
    }

    #[test]
    fn a_report_in_the_form_passes_with_a_title_a_fence_or_a_summary() {
        for text in [
            CLEAN,
            "## Critical\r\n- None.\r\n## Important\r\n- none\r\n",
            "```\n## Critical\n- none\n## Important\nnone\n## Minor\n- none\n```\n",
            "# Review of T-1\n\nI read a.rs.\n\n## Critical\n- none\n## Important\n- none\n## Minor\n- a.rs:3 name\n  Fix: rename it\n\nThat is all.\n",
            "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n## Summary\n\n- 0 findings\n",
            "## Critical\n- none\n## Important\n- none\n## Answers\n- none\n- F1 accepted\n- F2 rejected: no\n",
        ] {
            let mut w = sweep_world(ReviewMode::Light);
            w.finish();
            round_in(&w, &[text]);
            let r = w.finish();
            assert!(r.complete, "{text}: {}", note(&r));
        }
    }

    #[test]
    fn a_report_that_horch_cannot_read_is_reviewed_again_and_asks_nobody() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &["All good.\n", BOOM]);
        assert_eq!(verdict(&w.finish()), "FAIL");
        assert_eq!(questions(&w), 0);
        let report = std::fs::read_to_string(round_folder(&w, 1).join("report.md")).unwrap();
        assert!(
            report.contains("| bug-hunter | UNREADABLE | 0 | 0 | 0 |")
                && report.contains("| clarity-checker | FAIL | 1 | 0 | 0 |"),
            "{report}"
        );
        finish::rereview(&mut w.store, &w.tools, &w.worker).unwrap();
        let r = w.finish();
        assert!(
            note(&r).starts_with("round 1: 2 reviewer tasks queued"),
            "{}",
            note(&r)
        );
    }

    #[test]
    fn trf_27_light_runs_1_round_and_full_runs_3() {
        assert_eq!(max_rounds(ReviewMode::NoReview), 0);
        assert_eq!(max_rounds(ReviewMode::Light), 1);
        assert_eq!(max_rounds(ReviewMode::Full), 3);
    }

    #[test]
    fn trf_28_rounds_2_and_3_diff_from_the_last_reviewed_tree() {
        assert_eq!(diff_range("fleet/r", None), ["fleet/r...HEAD"]);
        assert_eq!(diff_range("fleet/r", Some("abc")), ["abc", "HEAD"]);
        let old = State {
            round: 1,
            tree: "t1".into(),
            ..Default::default()
        };
        assert_eq!(next_round(None, false), (1, None));
        assert_eq!(next_round(Some(&old), true), (2, Some("t1".into())));
        let redo = State {
            round: 2,
            since_tree: Some("t1".into()),
            redo: true,
            ..Default::default()
        };
        assert_eq!(next_round(Some(&redo), false), (2, Some("t1".into())));
    }

    #[test]
    fn trf_29_a_finding_keeps_its_id_when_its_line_moves() {
        let k = finding_key("bug-hunter", "a.rs:2 Off by  one.");
        assert_eq!(k, finding_key("bug-hunter", "a.rs:40 off by one"));
        assert_ne!(k, finding_key("clarity-checker", "a.rs:2 off by one"));
        assert_ne!(k, finding_key("bug-hunter", "b.rs:2 off by one"));
        let mut st = State::default();
        assert_eq!(st.stable_id("b", "a.rs:2 x").0, "F1");
        assert_eq!(st.stable_id("b", "c.rs:1 y").0, "F2");
        assert_eq!(st.stable_id("b", "a.rs:9 x").0, "F1");
        assert_eq!(
            st.stable_id("c", "F2 c.rs:5 y again"),
            ("F2".to_string(), "c.rs:5 y again".to_string())
        );
        assert_eq!(st.stable_id("c", "F9 unknown id").0, "F3");
    }

    #[test]
    fn trf_29_reviewers_accept_or_reject_each_answer() {
        let v = parse_verdicts(
            "r",
            "## Important\n- F1 accepted\n## Answers\n- F1 accepted\n- F2 rejected: no check\n- F3 maybe\n- none\n",
        );
        assert_eq!(
            v,
            vec![
                AnswerVerdict {
                    id: "F1".into(),
                    reviewer: "r".into(),
                    rejected: None
                },
                AnswerVerdict {
                    id: "F2".into(),
                    reviewer: "r".into(),
                    rejected: Some("no check".into())
                },
            ]
        );
    }

    #[test]
    fn trf_30_rounds_have_at_most_3_reviewers_and_later_rounds_are_cheaper() {
        assert_eq!(max_reviewers(ReviewMode::Light), 2);
        assert_eq!(max_reviewers(ReviewMode::Full), 3);
        assert_eq!(cheaper_reviewer("codex-reviewer"), "codex-reviewer-light");
        assert_eq!(
            cheaper_reviewer("architect-reviewer"),
            "architect-reviewer-light"
        );
    }

    use crate::roster::{ExecDecision, HorchAccess, PermissionMode, Roster, Teammate};
    use crate::taskledger::finish::land::tests::{git, World, RUN_BRANCH};
    use crate::taskledger::finish::{self, FinishReport};
    use crate::taskledger::model::StepName;
    use crate::taskledger::workers::{self, NewWorker};

    const CLEAN: &str = "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n";
    const MEH: &str = "## Critical\n- none\n## Important\n- a.rs:2 meh\n## Minor\n- none\n";
    const BOOM: &str = "## Critical\n- a.rs:1 boom\n## Important\n- none\n## Minor\n- none\n";

    struct Review {
        id: String,
        status: String,
        primary: String,
        fallback: String,
        findings: PathBuf,
    }

    fn sweep_world(mode: ReviewMode) -> World {
        let mut w = World::shaped(|t| t.review_mode = Some(mode));
        w.set_steps(&[StepName::CodeSweep]);
        let skill = w._tmp.path().join("code-sweep");
        std::fs::create_dir_all(skill.join("reviewers")).unwrap();
        for (_, name, _) in REVIEWERS {
            let prompt = skill.join("reviewers").join(format!("{name}.md"));
            std::fs::write(prompt, format!("Prompt of {name}.")).unwrap();
        }
        w.tools.code_sweep_dir = Some(skill);
        w
    }

    fn commit(w: &World, file: &str) {
        std::fs::write(w.wt.join(file), format!("{file}\n")).unwrap();
        git(&w.wt, &["add", file]);
        git(&w.wt, &["commit", "--quiet", "-m", file]);
    }

    fn note(r: &FinishReport) -> &str {
        r.steps[0].note.as_deref().unwrap()
    }

    fn verdict(r: &FinishReport) -> &str {
        r.steps[0].verdict.as_deref().unwrap()
    }

    fn reviews(w: &World) -> Vec<Review> {
        let mut stmt = w
            .store
            .conn()
            .prepare(
                "SELECT task_id, status, primary_persona, fallback_persona, spec_ref
                 FROM tasks WHERE kind = 'review' ORDER BY seq",
            )
            .unwrap();
        stmt.query_map([], |r| {
            Ok(Review {
                id: r.get(0)?,
                status: r.get(1)?,
                primary: r.get(2)?,
                fallback: r.get(3)?,
                findings: PathBuf::from(r.get::<_, String>(4)?),
            })
        })
        .unwrap()
        .map(|r| r.unwrap())
        .collect()
    }

    fn set_status(w: &World, id: &str, status: &str) {
        w.store
            .conn()
            .execute(
                "UPDATE tasks SET status = ?2 WHERE task_id = ?1",
                [id, status],
            )
            .unwrap();
    }

    fn reviewer_of(w: &World, review: &str) -> String {
        let reviewer = NewWorker {
            run_id: w.run.run_id.clone(),
            persona: "codex-reviewer".into(),
            ..Default::default()
        };
        let id = workers::insert(w.store.conn(), &reviewer).unwrap();
        w.store
            .conn()
            .execute(
                "UPDATE tasks SET current_worker_id = ?2 WHERE task_id = ?1",
                [review, &id],
            )
            .unwrap();
        id
    }

    fn round_in(w: &World, texts: &[&str]) {
        let open = reviews(w).into_iter().filter(|r| r.status == "queued");
        for (n, review) in open.enumerate() {
            std::fs::write(&review.findings, texts.get(n).unwrap_or(&CLEAN)).unwrap();
            set_status(w, &review.id, "done");
        }
    }

    fn round_folder(w: &World, round: u32) -> PathBuf {
        w.root
            .join(".horch/reviews")
            .join(format!("T1-{}", &w.task_id()[..8]))
            .join(format!("round-{round}"))
    }

    fn state_file(w: &World) -> PathBuf {
        w.tools
            .evidence_root
            .join(w.task_id())
            .join("code-sweep-state.json")
    }

    fn state_json(w: &World) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(state_file(w)).unwrap()).unwrap()
    }

    fn waited_tasks(w: &World) -> Vec<String> {
        workers::waiting(w.store.conn(), &w.worker)
            .unwrap()
            .into_iter()
            .filter(|wait| wait.kind == "reviewers")
            .flat_map(|wait| wait.task_ids)
            .collect()
    }

    fn questions(w: &World) -> i64 {
        w.store
            .conn()
            .query_row(
                "SELECT count(*) FROM outbox WHERE event = 'question'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }

    fn waive_as_orchestrator(w: &World, id: &str, reason: &str) -> Result<Waiver> {
        let task = tasks::get(w.store.conn(), &w.task_id()).unwrap();
        waive(&w.store, &w.tools.evidence_root, &task, id, reason)
    }

    #[test]
    fn a_review_ticket_names_the_diff_the_files_the_form_and_the_prompt() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let dir = round_folder(&w, 1);
        let ticket = std::fs::read_to_string(dir.join("bug-hunter.md")).unwrap();
        assert_eq!(
            ticket,
            format!(
                "# Review T-1: bug-hunter (correctness)\n\n\
                 You are the bug-hunter reviewer of a code-sweep review. Review only for your concern.\n\n\
                 - The diff: {dir}/diff.patch\n\
                 - The changed files: feature.txt\n\
                 - The author's worktree, for the surrounding code (read it, never edit it): {wt}\n\n\
                 Read the surrounding code of every changed file. Do not edit any file except your findings file.\n\n\
                 Write your findings in exactly this form, 1 finding per `- ` line, \
                 each with file:line, the issue and the fix. Write `- none` under a heading with no findings.\n\n\
                 ```\n## Critical\n- <file>:<line> <issue>. Fix: <fix>\n## Important\n- none\n## Minor\n- none\n```\n\n\
                 This form replaces the output format of your reviewer prompt. Use no other heading, except `## Summary` at the end. \
                 horch refuses a report in another form.\n\n\
                 ## Deliver your findings\n\n\
                 If you have a tool that writes files, write your findings to {dir}/bug-hunter-findings.md. \
                 Then run: horch ledger done \"Critical <n>, Important <n>, Minor <n>\"\n\n\
                 If you have no such tool, do not write the file with a shell command. \
                 Run this 1 command, and horch checks your findings and writes the file:\n\n\
                 ```\nhorch ledger done --findings \"Critical <n>, Important <n>, Minor <n>\" <<'FINDINGS'\n<your findings in the form above>\nFINDINGS\n```\n\n\
                 Each <n> is the number of findings under that heading. \
                 If horch refuses the findings, correct them and run the command again.\n\n\
                 ## Your reviewer prompt\n\nPrompt of bug-hunter.\n",
                dir = dir.display(),
                wt = w.wt.display(),
            )
        );
    }

    fn personas_of_a_sweep() -> Vec<&'static str> {
        let usual = [Some("codex"), None].map(reviewer_persona);
        let cheaper = usual.map(cheaper_reviewer);
        let domain = DOMAIN_REVIEWERS.iter().map(|(persona, _)| *persona);
        usual.into_iter().chain(cheaper).chain(domain).collect()
    }

    fn may_write_files(t: &Teammate) -> bool {
        !t.disallowed_tools.iter().any(|tool| tool == "Write")
    }

    fn may_run_horch(roster: &Roster, t: &Teammate) -> bool {
        let is_shell_denied = t
            .disallowed_tools
            .iter()
            .any(|x| x == "Bash" || x.starts_with("Bash(horch ledger"));
        let has_shell = t
            .tools
            .as_ref()
            .is_none_or(|tools| tools.iter().any(|x| x == "Bash"));
        let is_allowed_in_codex = roster.exec_rules().iter().any(|rule| {
            rule.pattern == "\"horch\", \"ledger\", \"done\""
                && rule.decision == ExecDecision::Allow
        });
        has_shell
            && !is_shell_denied
            && t.permission_mode != Some(PermissionMode::Plan)
            && (t.agent.as_str() != "codex" || is_allowed_in_codex)
    }

    #[test]
    fn each_teammate_that_a_sweep_can_start_may_deliver_as_its_ticket_says() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let ticket = std::fs::read_to_string(round_folder(&w, 1).join("bug-hunter.md")).unwrap();
        let names_the_file = ticket.contains("round-1/bug-hunter-findings.md");
        let names_the_command = ticket.contains("\nhorch ledger done --findings ");
        let roster = Roster::builtin().unwrap();
        for persona in personas_of_a_sweep() {
            assert!(roster.require(persona).is_ok(), "{persona}");
        }
        let named_in_a_ticket = roster
            .names()
            .into_iter()
            .map(|name| roster.require(name).unwrap())
            .filter(|t| t.horch_access == HorchAccess::Full);
        for t in named_in_a_ticket {
            assert!(may_run_horch(&roster, t), "{} cannot run horch", t.name);
            let can_deliver = if may_write_files(t) {
                names_the_file
            } else {
                names_the_command
            };
            assert!(can_deliver, "the ticket names no way for {}", t.name);
        }
    }

    fn hold(w: &World, task_id: &str) -> String {
        let id = reviewer_of(w, task_id);
        w.store
            .conn()
            .execute(
                "UPDATE workers SET task_id = ?2, status = 'working' WHERE worker_id = ?1",
                [id.as_str(), task_id],
            )
            .unwrap();
        set_status(w, task_id, "running");
        id
    }

    fn give(w: &World, worker: &str, counts: &str, input: &[u8]) -> Result<()> {
        let evidence_root = &w.tools.evidence_root;
        deliver(w.store.conn(), evidence_root, worker, counts, input)
    }

    fn padded_to(bytes: u64) -> Vec<u8> {
        let mut text = format!("{CLEAN}## Summary\n").into_bytes();
        text.resize(bytes as usize, b'x');
        text
    }

    #[test]
    fn findings_from_stdin_are_the_report_of_the_review() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let all = reviews(&w);
        let reviewers = [hold(&w, &all[0].id), hold(&w, &all[1].id)];
        give(
            &w,
            &reviewers[0],
            "critical 0, important 1, minor 0.",
            MEH.as_bytes(),
        )
        .unwrap();
        give(
            &w,
            &reviewers[1],
            "Critical 0, Important 0, Minor 0",
            &padded_to(MAX_FINDINGS_BYTES),
        )
        .unwrap();
        for reviewer in &reviewers {
            finish::complete(&mut w.store, reviewer, "reviewed", None).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&all[0].findings).unwrap(), MEH);
        let r = w.finish();
        assert!(
            note(&r).starts_with("1 Important findings without an answer (F1)"),
            "{}",
            note(&r)
        );
    }

    #[test]
    fn findings_that_horch_cannot_accept_leave_the_review_open_and_write_no_file() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let review = reviews(&w).remove(0);
        let reviewer = hold(&w, &review.id);
        let none = "Critical 0, Important 0, Minor 0";
        let table = format!("{CLEAN}| a.rs:1 | small |\n");
        let cut = "## Critical\n- none\n## Important\n- a.rs:2 meh\n";
        for (counts, input, says) in [
            (none, b"".to_vec(), "stdin holds no findings"),
            (none, b" \n\t\n".to_vec(), "stdin holds no findings"),
            (none, b"\xff\xfe".to_vec(), "not UTF-8"),
            (
                none,
                padded_to(MAX_FINDINGS_BYTES + 1),
                "larger than 262144",
            ),
            (none, b"All good.\n".to_vec(), "no heading `## Critical`"),
            (
                none,
                BOOM.into(),
                "reads `Critical 1, Important 0, Minor 0`",
            ),
            ("0 findings", CLEAN.into(), "the summary says `0 findings`"),
            ("", CLEAN.into(), "the summary says ``"),
            (
                "Critical 0, Important 2, Minor 1",
                cut.into(),
                "reads `Critical 0, Important 1, Minor 0`",
            ),
            (
                "Critical 0, Important 0, Minor 1",
                table.into_bytes(),
                "reads `Critical 0, Important 0, Minor 0`",
            ),
        ] {
            let error = give(&w, &reviewer, counts, &input).unwrap_err();
            assert!(error.to_string().contains(says), "{says}: {error:#}");
            assert!(!review.findings.exists(), "{says}");
        }
        let task = tasks::get(w.store.conn(), &review.id).unwrap();
        assert_eq!(task.status, "running");
    }

    #[test]
    fn only_the_reviewer_that_holds_an_open_review_delivers_its_findings() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let all = reviews(&w);
        let none = "Critical 0, Important 0, Minor 0";

        let author = w.worker.clone();
        let error = give(&w, &author, none, CLEAN.as_bytes()).unwrap_err();
        assert!(
            error.to_string().contains("not a review of a code sweep"),
            "{error:#}"
        );

        let replaced = hold(&w, &all[0].id);
        workers::end(
            w.store.conn(),
            &replaced,
            WorkerStatus::Stopped,
            "reaped",
            None,
        )
        .unwrap();
        let reviewer = hold(&w, &all[0].id);
        assert!(give(&w, &replaced, none, CLEAN.as_bytes()).is_err());
        assert!(!all[0].findings.exists());

        give(
            &w,
            &reviewer,
            "Critical 0, Important 1, Minor 0",
            MEH.as_bytes(),
        )
        .unwrap();
        finish::complete(&mut w.store, &reviewer, "reviewed", None).unwrap();
        give(&w, &reviewer, none, CLEAN.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&all[0].findings).unwrap(), MEH);

        let superseded = hold(&w, &all[1].id);
        set_status(&w, &all[1].id, "cancelled");
        assert!(give(&w, &superseded, none, CLEAN.as_bytes()).is_err());
        assert!(!all[1].findings.exists());
    }

    #[test]
    fn a_later_review_ticket_adds_the_earlier_round_and_the_answers_form() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[MEH]);
        w.finish();
        commit(&w, "second.txt");
        w.finish();
        let (first, second) = (round_folder(&w, 1), round_folder(&w, 2));
        let ticket = std::fs::read_to_string(second.join("bug-hunter.md")).unwrap();
        let earlier = format!(
            "except your findings file.\n\n\
             ## Earlier rounds\n\n\
             This round reviews only the change in the diff, not the rest of the branch. The report of round 1: {report}. \
             The author's answers: {answers}.\n\n\
             - A finding of an earlier round that is still not fixed: write it again with its id first, \
             as `- F<n> <file>:<line> <issue>. Fix: <fix>`.\n\
             - Rule on each answer in {answers}: add 1 line under `## Answers`, \
             `- F<n> accepted` or `- F<n> rejected: <why>`. \
             Write a finding with a rejected answer again under its severity, with its id first.\n\n\
             Write your findings in exactly this form",
            report = first.join("report.md").display(),
            answers = second.join("answers.md").display(),
        );
        assert!(ticket.contains(&earlier), "{ticket}");
        assert!(
            ticket.contains("## Minor\n- none\n## Answers\n- none\n```\n\nThis form replaces"),
            "{ticket}"
        );
    }

    #[test]
    fn a_cancelled_review_is_queued_2_times_with_its_reviewers_swapped() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let first = &reviews(&w)[0];
        assert_eq!(
            (first.primary.as_str(), first.fallback.as_str()),
            ("codex-reviewer", "architect-reviewer")
        );
        std::fs::write(&first.findings, MEH).unwrap();
        set_status(&w, &first.id, "cancelled");
        let r = w.finish();
        assert_eq!(
            note(&r),
            "round 1: 1 cancelled reviews are queued again (T-4). waiting for reviewer tasks T-4, T-3. End your turn; horch tells you when they are in"
        );
        let all = reviews(&w);
        assert_eq!(all.len(), 3);
        assert_eq!(
            (all[2].primary.as_str(), all[2].fallback.as_str()),
            ("codex-reviewer", "architect-reviewer")
        );
        assert_eq!(all[2].findings, all[0].findings);
        assert!(!all[2].findings.exists(), "the old findings are gone");
        assert_eq!(waited_tasks(&w), [all[2].id.clone(), all[1].id.clone()]);
        let added = tasks::get(w.store.conn(), &all[2].id).unwrap();
        let old = tasks::get(w.store.conn(), &all[0].id).unwrap();
        assert_eq!(added.title, "Review T-1: bug-hunter");
        assert_eq!(added.task_file, old.task_file);
        assert_eq!(added.parent_task_id, Some(w.task_id()));
        assert_eq!((added.priority, added.uses_worktree()), (-500, false));
        assert_eq!(
            state_json(&w)["requeues"],
            serde_json::json!({"b": 1, "c": 0})
        );

        set_status(&w, &all[2].id, "cancelled");
        assert!(note(&w.finish()).contains("are queued again (T-5)"));
        let all = reviews(&w);
        set_status(&w, &all[3].id, "cancelled");
        set_status(&w, &all[1].id, "done");
        std::fs::write(&all[1].findings, CLEAN).unwrap();
        let r = w.finish();
        assert_eq!(reviews(&w).len(), 4, "no 3rd time");
        assert!(
            note(&r).starts_with("a reviewer finished without a findings file; read "),
            "{}",
            note(&r)
        );
    }

    #[test]
    fn a_round_goes_to_the_other_reviewer_only_when_that_one_can_run() {
        let down = |p: &str| (p.to_string(), "no login".to_string());
        let mut w = sweep_world(ReviewMode::Light);
        w.tools.reviewers_down = vec![down("codex-reviewer")];
        let r = w.finish();
        assert_eq!(
            note(&r),
            "codex-reviewer cannot run here (no login), so the reviews go to architect-reviewer. round 1: 2 reviewer tasks queued (T-2, T-3) for architect-reviewer. horch wakes the orchestrator to spawn them, and tells you when the reviews are in. End your turn now"
        );
        assert!(reviews(&w)
            .iter()
            .all(|r| r.primary == "architect-reviewer" && r.fallback == "codex-reviewer"));

        let mut w = sweep_world(ReviewMode::Light);
        w.tools.reviewers_down = vec![down("codex-reviewer"), down("architect-reviewer")];
        assert!(note(&w.finish()).starts_with("round 1: 2 reviewer tasks queued"));
        assert!(reviews(&w).iter().all(|r| r.primary == "codex-reviewer"));
    }

    fn named(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn slots_of(names: &[&str], round: u32, down: &[&str]) -> Vec<(String, String)> {
        let down: Vec<(String, String)> = down
            .iter()
            .map(|p| (p.to_string(), "no seat".to_string()))
            .collect();
        let names = named(names);
        let first = first_reviewers(&names, Some("rust-reviewer"), &down);
        slot_reviewers(
            first,
            round,
            "codex-reviewer",
            "architect-reviewer",
            &down,
            3,
        )
        .into_iter()
        .map(|(primary, fallback)| (primary.to_string(), fallback.to_string()))
        .collect()
    }

    fn slot(primary: &str, fallback: &str) -> (String, String) {
        (primary.to_string(), fallback.to_string())
    }

    #[test]
    fn named_reviewers_take_the_first_slots_and_the_usual_one_the_rest() {
        let usual = slot("codex-reviewer", "architect-reviewer");
        assert_eq!(
            slots_of(&["swift-reviewer", "opus"], 1, &[]),
            [
                slot("swift-reviewer", "codex-reviewer"),
                slot("opus", "codex-reviewer"),
                usual.clone(),
            ]
        );
        let four = slots_of(&["a", "b", "c", "d"], 1, &[]);
        assert_eq!(four.last(), Some(&slot("c", "codex-reviewer")));
        assert_eq!(slots_of(&["codex-reviewer"], 1, &[])[0], usual);
    }

    #[test]
    fn named_reviewers_that_are_down_leave_their_slot_to_the_next_one() {
        assert_eq!(
            slots_of(&["swift-reviewer", "opus"], 1, &["swift-reviewer"]),
            [
                slot("opus", "codex-reviewer"),
                slot("codex-reviewer", "architect-reviewer"),
                slot("codex-reviewer", "architect-reviewer"),
            ]
        );
    }

    #[test]
    fn named_reviewers_that_are_all_down_or_missing_give_way_to_the_domain_reviewer() {
        for slots in [slots_of(&["opus"], 1, &["opus"]), slots_of(&[], 1, &[])] {
            assert_eq!(slots[0], slot("rust-reviewer", "codex-reviewer"));
            assert_eq!(slots[1], slot("codex-reviewer", "architect-reviewer"));
        }
    }

    #[test]
    fn named_reviewers_review_only_round_1() {
        assert!(slots_of(&["opus"], 2, &[])
            .iter()
            .all(|s| *s == slot("codex-reviewer", "architect-reviewer")));
    }

    #[test]
    fn named_reviewers_of_the_ticket_get_the_first_reviews_of_its_diff() {
        let mut w = sweep_world(ReviewMode::Light);
        w.store
            .conn()
            .execute(
                "UPDATE tasks SET ticket_snapshot = ?1",
                ["# 01: A\n\n<!-- horch-ticket: 1 -->\n**Reviewers:** `swift-reviewer`\n"],
            )
            .unwrap();
        w.finish();
        let primaries: Vec<String> = reviews(&w).into_iter().map(|r| r.primary).collect();
        assert_eq!(primaries, ["swift-reviewer", "codex-reviewer"]);
    }

    #[test]
    fn an_unreal_project_file_selects_the_unreal_reviewer_and_cpp_alone_does_not() {
        for file in [
            "Game.uproject",
            "Plugins/A/A.uplugin",
            "Source/Game/Game.Build.cs",
            "Source/Game.Target.cs",
        ] {
            let files = named(&["Source/Game/Hero.cpp", file]);
            assert_eq!(domain_reviewer(&files), Some("ue-code-reviewer"), "{file}");
        }
        assert_eq!(domain_reviewer(&named(&["src/main.cpp", "src/A.cs"])), None);
    }

    #[test]
    fn a_rereview_runs_the_same_round_again_only_when_a_review_was_lost() {
        let mut w = sweep_world(ReviewMode::Full);
        let rereview = |w: &mut World| finish::rereview(&mut w.store, &w.tools, &w.worker);
        assert_eq!(
            rereview(&mut w).unwrap_err().to_string(),
            "the task has no code-sweep round yet: run horch ledger finish"
        );
        w.finish();
        round_in(&w, &[MEH]);
        w.finish();
        commit(&w, "second.txt");
        w.finish();
        assert_eq!(
            rereview(&mut w).unwrap_err().to_string(),
            "every review of round 2 is in or still runs, so the round stands. Fix its findings and commit, or ask the orchestrator to waive one"
        );
        round_in(&w, &[MEH, " \n"]);
        assert_eq!(verdict(&w.finish()), "FAIL");
        let before = reviews(&w);
        rereview(&mut w).unwrap();
        assert_eq!(state_json(&w)["tree"], "");
        let r = w.finish();
        assert!(note(&r).starts_with("round 2: "), "{}", note(&r));
        let after = reviews(&w);
        assert!(after.len() > before.len());
        assert!(after.iter().rev().take(2).all(|r| !r.findings.exists()));
        let diff = std::fs::read_to_string(round_folder(&w, 2).join("diff.patch")).unwrap();
        assert!(diff.contains("second.txt") && !diff.contains("feature.txt"));
        assert_eq!(state_json(&w)["redo"], false);
        assert_eq!(state_json(&w)["last_id"], 1, "the ids stay");
    }

    #[test]
    fn a_lost_review_of_the_last_round_is_reviewed_again() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &["", CLEAN]);
        assert_eq!(verdict(&w.finish()), "FAIL");
        finish::rereview(&mut w.store, &w.tools, &w.worker).unwrap();
        let r = w.finish();
        assert!(
            note(&r).starts_with("round 1: 2 reviewer tasks queued"),
            "{}",
            note(&r)
        );
        assert_eq!(reviews(&w).len(), 4);
    }

    #[test]
    fn a_round_is_reviewed_again_2_times_and_then_the_orchestrator_is_asked() {
        let mut w = sweep_world(ReviewMode::Light);
        let rereview = |w: &mut World| finish::rereview(&mut w.store, &w.tools, &w.worker);
        w.finish();
        for _ in 0..2 {
            round_in(&w, &["", CLEAN]);
            assert_eq!(verdict(&w.finish()), "FAIL");
            rereview(&mut w).unwrap();
            rereview(&mut w).unwrap();
            assert!(note(&w.finish()).starts_with("round 1: 2 reviewer tasks queued"));
        }
        round_in(&w, &["", CLEAN]);
        w.finish();
        for _ in 0..2 {
            assert_eq!(
                rereview(&mut w).unwrap_err().to_string(),
                "round 1 was reviewed again 2 times, which is the limit, and a review is still lost. horch asked the orchestrator"
            );
        }
        assert_eq!(questions(&w), 1);
        let findings = round_folder(&w, 1).join("bug-hunter-findings.md");
        let text: String = w
            .store
            .conn()
            .query_row(
                "SELECT text FROM outbox WHERE event = 'question'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            text.starts_with("QUESTION: T-1 code-sweep round 1 ")
                && text.contains(&findings.display().to_string())
                && !text.contains("clarity-checker"),
            "{text}"
        );
        std::fs::write(&findings, CLEAN).unwrap();
        assert!(w.finish().complete);
    }

    #[test]
    fn a_new_tree_cancels_the_open_reviews_and_names_only_their_workers_to_stop() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let old = reviews(&w);
        set_status(&w, &old[0].id, "done");
        std::fs::write(&old[0].findings, CLEAN).unwrap();
        reviewer_of(&w, &old[0].id);
        let reviewer = reviewer_of(&w, &old[1].id);
        w.store
            .conn()
            .execute("UPDATE tasks SET review_mode = 'full' WHERE seq = 1", [])
            .unwrap();
        commit(&w, "second.txt");
        let r = w.finish();
        assert!(note(&r).starts_with("round 2: "), "{}", note(&r));
        assert_eq!(r.superseded_workers, [reviewer.as_str()]);
        let ended = workers::get(w.store.conn(), &reviewer).unwrap();
        assert_eq!(ended.status, "stopped");
        let now = reviews(&w);
        assert_eq!(
            (now[0].status.as_str(), now[1].status.as_str()),
            ("done", "cancelled")
        );
        let cancelled = tasks::get(w.store.conn(), &old[1].id).unwrap();
        assert_eq!(
            cancelled.summary.as_deref(),
            Some("cancelled: superseded by round 2")
        );
    }

    #[test]
    fn a_new_tree_names_no_worker_of_a_review_that_was_cancelled_before() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        for review in reviews(&w) {
            reviewer_of(&w, &review.id);
            set_status(&w, &review.id, "cancelled");
        }
        w.store
            .conn()
            .execute("UPDATE tasks SET review_mode = 'full' WHERE seq = 1", [])
            .unwrap();
        commit(&w, "second.txt");
        let r = w.finish();
        assert!(note(&r).starts_with("round 2: "), "{}", note(&r));
        assert!(r.superseded_workers.is_empty());
    }

    #[test]
    fn a_waiver_needs_a_reason_a_round_and_a_finding_of_its_report() {
        let mut w = sweep_world(ReviewMode::Light);
        let refusal = |w: &World, id: &str, reason: &str| {
            waive_as_orchestrator(w, id, reason)
                .unwrap_err()
                .to_string()
        };
        assert_eq!(
            refusal(&w, " f1 ", "  "),
            "give a reason: horch ledger waive T-1 F1 \"<reason>\""
        );
        assert_eq!(refusal(&w, "F1", "why"), "T-1 has no code-sweep round");
        w.finish();
        let report = round_folder(&w, 1).join("report.md");
        let unknown = |id: &str| {
            format!(
                "round 1 of T-1 has no finding {id}; read {}",
                report.display()
            )
        };
        assert_eq!(refusal(&w, "F1", "why"), unknown("F1"));
        round_in(&w, &[BOOM]);
        w.finish();
        assert_eq!(refusal(&w, "F2", "why"), unknown("F2"));
    }

    #[test]
    fn a_2nd_waiver_of_a_finding_replaces_the_1st_and_each_one_is_an_event() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &[BOOM, MEH]);
        w.finish();
        waive_as_orchestrator(&w, "F1", "first").unwrap();
        waive_as_orchestrator(&w, "F2", "other").unwrap();
        let last = waive_as_orchestrator(&w, " f1 ", " second ").unwrap();
        let waiver = |id: &str, reason: &str| Waiver {
            round: 1,
            id: id.into(),
            reason: reason.into(),
        };
        assert_eq!(last, waiver("F1", "second"));
        assert_eq!(
            waivers(&w.tools.evidence_root, &w.task_id()),
            [waiver("F2", "other"), waiver("F1", "second")]
        );
        let mut stmt = w
            .store
            .conn()
            .prepare(
                "SELECT actor || ' ' || kind || ': ' || text FROM events
                 WHERE task_id = ?1 AND text LIKE '%waived%' ORDER BY event_id",
            )
            .unwrap();
        let events: Vec<String> = stmt
            .query_map([w.task_id()], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            events,
            [
                "orchestrator verdict: T-1 code-sweep round 1: F1 waived: first",
                "orchestrator verdict: T-1 code-sweep round 1: F2 waived: other",
                "orchestrator verdict: T-1 code-sweep round 1: F1 waived: second",
            ]
        );
    }

    #[test]
    fn the_question_of_the_last_round_says_that_a_fixed_important_finding_is_not_waived() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &[MEH]);
        w.finish();
        let round = round_folder(&w, 1);
        let question: String = w
            .store
            .conn()
            .query_row(
                "SELECT text FROM outbox WHERE event = 'question'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            question,
            format!(
                "QUESTION: T-1 code-sweep round 1 is the last review round, and 1 findings still block (F1). \
                 Waive each one that does not block: horch ledger waive T-1 F1 \"<reason>\". \
                 Or tell the author to answer it in {}. \
                 Do not waive a fixed Important finding: the author writes `F<n>: fixed in <commit>` in that file and runs finish again. \
                 Only a waiver settles a Critical finding, also after a fix. Report: {}",
                round.join("answers.md").display(),
                round.join("report.md").display()
            )
        );
        std::fs::write(round.join("answers.md"), "F1: fixed in e4308a9\n").unwrap();
        assert!(w.finish().complete);
    }

    #[test]
    fn a_critical_finding_of_the_last_round_waits_for_a_waiver() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &[BOOM, MEH]);
        let r = w.finish();
        let report = w
            .tools
            .evidence_root
            .join(w.task_id())
            .join(&w.worker)
            .join("1-code-sweep-report.md");
        assert_eq!(verdict(&r), "FAIL");
        assert_eq!(
            note(&r),
            format!(
                "1 Critical findings (F1) in round 1, the last review round (Review: light). horch asked the orchestrator to rule on them. A fix is not reviewed again: the orchestrator waives each one. Report: {}",
                report.display()
            )
        );
        assert_eq!(questions(&w), 1);
    }

    const FIXED: &str =
        "## Critical\n- none\n## Important\n- none\n## Minor\n- none\n## Answers\n- F1 fixed\n";

    fn next_round_in(w: &mut World, file: &str, texts: &[&str]) -> FinishReport {
        commit(w, file);
        w.finish();
        round_in(w, texts);
        w.finish()
    }

    fn assert_boom_blocks(r: &FinishReport) {
        assert_eq!(verdict(r), "FAIL");
        assert!(
            note(r).starts_with("1 Critical findings (F1)"),
            "{}",
            note(r)
        );
    }

    #[test]
    fn an_open_critical_stays_open_until_a_reviewer_writes_fixed() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[BOOM]);
        assert_boom_blocks(&w.finish());
        assert_boom_blocks(&next_round_in(&mut w, "second.txt", &[]));
        let ticket =
            std::fs::read_to_string(round_folder(&w, 2).join("clarity-checker.md")).unwrap();
        assert!(
            ticket.contains("`- F<n> fixed`") && ticket.contains("\n- F1 a.rs:1 boom\n"),
            "{ticket}"
        );
        let report = std::fs::read_to_string(round_folder(&w, 2).join("report.md")).unwrap();
        assert!(
            report.contains("- F1 [bug-hunter] a.rs:1 boom — no reviewer of round 2 ruled on it"),
            "{report}"
        );
        let r = next_round_in(&mut w, "third.txt", &[CLEAN, FIXED]);
        assert!(r.complete, "{}", note(&r));
    }

    #[test]
    fn a_critical_that_1_reviewer_calls_fixed_and_1_writes_again_stays_open() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[BOOM]);
        w.finish();
        let again = "## Critical\n- F1 a.rs:4 still boom\n## Important\n- none\n";
        assert_boom_blocks(&next_round_in(&mut w, "second.txt", &[FIXED, again]));
    }

    #[test]
    fn a_waiver_of_a_critical_that_no_reviewer_wrote_again_settles_it() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[BOOM]);
        w.finish();
        assert_boom_blocks(&next_round_in(&mut w, "second.txt", &[]));
        waive_as_orchestrator(&w, "F1", "a test").unwrap();
        let r = w.finish();
        assert!(r.complete, "{}", note(&r));
    }

    #[test]
    fn a_critical_of_a_round_that_a_new_tree_superseded_stays_open() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        let first = &reviews(&w)[0];
        std::fs::write(&first.findings, BOOM).unwrap();
        set_status(&w, &first.id, "done");
        assert_boom_blocks(&next_round_in(&mut w, "second.txt", &[]));
    }

    #[test]
    fn a_critical_stays_open_when_its_round_is_reviewed_again() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &[BOOM, ""]);
        w.finish();
        finish::rereview(&mut w.store, &w.tools, &w.worker).unwrap();
        w.finish();
        let ticket = std::fs::read_to_string(round_folder(&w, 1).join("bug-hunter.md")).unwrap();
        assert!(ticket.contains("\n- F1 a.rs:1 boom\n"), "{ticket}");
        round_in(&w, &[]);
        assert_boom_blocks(&w.finish());
        assert_eq!(questions(&w), 1);
    }

    #[test]
    fn a_missing_review_is_reported_before_a_critical_finding_and_asks_nobody() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        round_in(&w, &[BOOM, ""]);
        let r = w.finish();
        assert_eq!(verdict(&r), "FAIL");
        assert!(
            note(&r).starts_with("a reviewer finished without a findings file; read "),
            "{}",
            note(&r)
        );
        assert_eq!(questions(&w), 0);
    }

    #[test]
    fn a_state_file_in_the_worker_folder_moves_to_the_task_folder() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let old = state_file(&w)
            .with_file_name(&w.worker)
            .join("code-sweep-state.json");
        std::fs::rename(state_file(&w), &old).unwrap();
        let r = w.finish();
        assert!(
            note(&r).starts_with("round 1: waiting for reviewer tasks T-2, T-3."),
            "{}",
            note(&r)
        );
        assert!(state_file(&w).is_file() && !old.exists());
    }

    #[test]
    fn a_state_file_keeps_each_review_as_a_list_of_3_texts() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let rows: Vec<serde_json::Value> = ["b", "c"]
            .iter()
            .zip(reviews(&w))
            .map(|(code, r)| serde_json::json!([code, r.id, r.findings]))
            .collect();
        assert_eq!(
            state_json(&w),
            serde_json::json!({
                "round": 1,
                "tree": git(&w.wt, &["rev-parse", "HEAD^{tree}"]),
                "dir": round_folder(&w, 1),
                "reviews": rows,
                "requeues": {},
                "since_tree": null,
                "ids": {},
                "last_id": 0,
                "redo": false,
                "rereviews": 0,
                "base_commit": git(&w.wt, &["rev-parse", RUN_BRANCH]),
            })
        );
    }

    #[test]
    fn a_round_reviews_the_whole_branch_when_the_last_tree_is_gone() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[]);
        w.finish();
        let mut state = state_json(&w);
        state["tree"] = "0123456789012345678901234567890123456789".into();
        std::fs::write(state_file(&w), state.to_string()).unwrap();
        commit(&w, "second.txt");
        w.finish();
        let diff = std::fs::read_to_string(round_folder(&w, 2).join("diff.patch")).unwrap();
        assert!(diff.contains("feature.txt") && diff.contains("second.txt"));
    }

    fn round_patch(w: &World, round: u32) -> String {
        std::fs::read_to_string(round_folder(w, round).join("diff.patch")).unwrap()
    }

    #[test]
    fn a_round_with_an_open_review_leaves_its_change_to_the_next_round() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        let first = &reviews(&w)[0];
        std::fs::write(&first.findings, CLEAN).unwrap();
        set_status(&w, &first.id, "done");
        next_round_in(&mut w, "second.txt", &[]);
        let patch = round_patch(&w, 2);
        assert!(
            patch.contains("feature.txt") && patch.contains("second.txt"),
            "{patch}"
        );
    }

    #[test]
    fn a_round_with_a_lost_or_unreadable_report_leaves_its_change_to_the_next_round() {
        for lost in ["", "All good.\n"] {
            let mut w = sweep_world(ReviewMode::Full);
            w.finish();
            round_in(&w, &[]);
            assert!(w.finish().complete);
            commit(&w, "second.txt");
            w.finish();
            round_in(&w, &[CLEAN, lost]);
            assert_eq!(verdict(&w.finish()), "FAIL");
            next_round_in(&mut w, "third.txt", &[]);
            let patch = round_patch(&w, 3);
            assert!(
                patch.contains("second.txt") && patch.contains("third.txt"),
                "{lost}: {patch}"
            );
            assert!(!patch.contains("feature.txt"), "{lost}: {patch}");
        }
    }

    fn land_another_task(w: &World, files: &[&str]) {
        git(&w.root, &["checkout", "--quiet", RUN_BRANCH]);
        for file in files {
            std::fs::write(w.root.join(file), "another task\n").unwrap();
            git(&w.root, &["add", file]);
        }
        git(&w.root, &["commit", "--quiet", "-m", "another task"]);
        git(&w.root, &["checkout", "--quiet", "main"]);
    }

    #[test]
    fn a_round_after_a_rebase_reviews_no_change_of_another_task() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[]);
        assert!(w.finish().complete);
        land_another_task(&w, &["other.txt"]);
        commit(&w, "second.txt");
        git(&w.wt, &["rebase", "--quiet", RUN_BRANCH]);
        w.finish();
        let patch = round_patch(&w, 2);
        assert!(patch.contains("second.txt"), "{patch}");
        assert!(
            !patch.contains("other.txt") && !patch.contains("feature.txt"),
            "{patch}"
        );
        round_in(&w, &["All good.\n"]);
        w.finish();
        land_another_task(&w, &["third-task.txt"]);
        commit(&w, "third.txt");
        git(&w.wt, &["rebase", "--quiet", RUN_BRANCH]);
        w.finish();
        let patch = round_patch(&w, 3);
        assert!(
            patch.contains("second.txt") && patch.contains("b/third.txt"),
            "{patch}"
        );
        assert!(
            !patch.contains("third-task.txt") && !patch.contains("feature.txt"),
            "{patch}"
        );
    }

    #[test]
    fn a_rebase_without_a_new_change_keeps_the_round() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        land_another_task(&w, &["other.txt"]);
        git(&w.wt, &["rebase", "--quiet", RUN_BRANCH]);
        let r = w.finish();
        assert!(
            note(&r).starts_with("round 1: waiting for reviewer tasks T-2, T-3"),
            "{}",
            note(&r)
        );
        round_in(&w, &[]);
        let r = w.finish();
        assert!(r.complete, "{}", note(&r));
        assert_eq!(note(&r), "round 1: PASS");
    }

    #[test]
    fn a_round_reviews_the_whole_branch_when_the_last_tree_conflicts_with_the_new_base() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[]);
        assert!(w.finish().complete);
        land_another_task(&w, &["other.txt", "feature.txt"]);
        git(&w.wt, &["reset", "--quiet", "--hard", RUN_BRANCH]);
        commit(&w, "feature.txt");
        commit(&w, "second.txt");
        w.finish();
        let patch = round_patch(&w, 2);
        assert!(
            patch.contains("b/feature.txt") && patch.contains("b/second.txt"),
            "{patch}"
        );
        assert!(!patch.contains("other.txt"), "{patch}");
    }

    #[test]
    fn a_wait_for_reviews_that_was_cleared_is_set_again() {
        let mut w = sweep_world(ReviewMode::Light);
        w.finish();
        let waited = waited_tasks(&w);
        assert_eq!(waited.len(), 2);
        workers::clear_wait(w.store.conn(), &w.worker, "reviewers").unwrap();
        w.finish();
        assert_eq!(waited_tasks(&w), waited);
        round_in(&w, &[]);
        assert!(w.finish().complete);
        let left: i64 = w
            .store
            .conn()
            .query_row("SELECT count(*) FROM worker_waits", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn the_1st_reviewer_that_rejects_an_answer_is_named_in_the_report() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[MEH]);
        std::fs::write(
            round_folder(&w, 1).join("answers.md"),
            "F1: the caller checks it\n",
        )
        .unwrap();
        assert!(w.finish().complete);
        commit(&w, "second.txt");
        w.finish();
        let rejects = |why: &str| {
            format!(
                "## Critical\n- none\n## Important\n- F1 a.rs:2 meh\n## Answers\n- F1 rejected: {why}\n"
            )
        };
        round_in(&w, &[&rejects("no"), &rejects("never")]);
        let r = w.finish();
        assert!(
            note(&r).starts_with("2 Important findings without an answer (F1, F1). Fix each one"),
            "{}",
            note(&r)
        );
        let report = std::fs::read_to_string(round_folder(&w, 2).join("report.md")).unwrap();
        assert!(
            report.contains(
                "## Important\n\
                 - F1 [bug-hunter] a.rs:2 meh — answer rejected by bug-hunter: no\n\
                 - F1 [clarity-checker] a.rs:2 meh — answer rejected by bug-hunter: no\n"
            ),
            "{report}"
        );
    }

    #[test]
    fn a_new_wording_does_not_settle_a_rejected_answer_before_the_next_round() {
        let mut w = sweep_world(ReviewMode::Full);
        w.finish();
        round_in(&w, &[MEH]);
        let answer = |w: &World, round: u32, text: &str| {
            std::fs::write(round_folder(w, round).join("answers.md"), text).unwrap();
        };
        answer(&w, 1, "F1: the caller checks it\n");
        assert!(w.finish().complete);
        let rejection = "## Critical\n- none\n## Important\n- F1 a.rs:2 meh\n## Answers\n- F1 rejected: it does not\n";
        next_round_in(&mut w, "second.txt", &[rejection]);
        answer(&w, 2, "F1: the caller really checks it\n");
        let r = w.finish();
        assert!(!r.complete, "{}", note(&r));
        assert!(
            note(&r).starts_with("1 Important findings without an answer (F1)")
                && note(&r).ends_with(
                    " A reviewer rejected the answer to F1: only a fix or a waiver of the orchestrator settles it"
                ),
            "{}",
            note(&r)
        );
        let r = next_round_in(&mut w, "third.txt", &[]);
        assert!(r.complete, "{}", note(&r));
    }

    #[test]
    fn a_verdict_line_needs_an_id_and_a_known_word_under_the_answers_heading() {
        let verdict = |id: &str, rejected: Option<&str>| AnswerVerdict {
            id: id.into(),
            reviewer: "r".into(),
            rejected: rejected.map(String::from),
        };
        assert_eq!(
            parse_verdicts(
                "r",
                "## ANSWERS \n  - F1: Rejected : Too Late\n- F2 rejected\n- F3: ACCEPTED now\n- F4x accepted\n- F accepted\nF5 accepted\n## Minor\n- F6 accepted\n",
            ),
            [
                verdict("F1", Some("Too Late")),
                verdict("F2", Some("")),
                verdict("F3", None),
            ]
        );
    }
}
