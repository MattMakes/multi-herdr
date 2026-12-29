use std::collections::{BTreeMap, BTreeSet};

use anyhow::{bail, Context, Result};
use horch_marketplace::yaml;
use serde::Serialize;

use crate::roster::{PermissionMode, Roster, Teammate};
use crate::skill_graph::schema::{LogicGraph, SkillEdge, LOGIC_FILE};
use crate::skill_graph::{Category, LinkClass};
use crate::skills::{reading, SkillCatalog};
use crate::taskledger::map::{cells, derive_category, is_rule, plain, skill_category};
use crate::taskledger::model::HeldReason;
use crate::taskledger::tasks::Task;

pub const WORKFLOW_FILE: &str = "references/workflow.md";
pub const REPO_CHECK: &str = "{repo_check}";
const VERSION_PREFIX: &str = "<!-- horch-workflow:";
const VERSION: &str = "1";
const MAX_TITLE: usize = 80;
const MAX_SKILLS: usize = 3;
const REQUIRED: [&str; 11] = [
    "id",
    "title",
    "category",
    "persona",
    "skills",
    "artifact",
    "edits",
    "check",
    "blocked by",
    "gate",
    "add when",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub problem: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.problem)
    }
}

impl std::error::Error for ParseError {}

fn err<T>(line: usize, problem: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError {
        line,
        problem: problem.into(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edits {
    Artifact,
    Scope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub text: String,
    pub gates: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Brief {
    pub purpose: String,
    pub rule: String,
    pub done_when: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Phase {
    #[serde(skip)]
    pub line: usize,
    pub id: String,
    pub title: String,
    pub category: String,
    pub primary: String,
    pub fallback: Option<String>,
    pub skills: Vec<String>,
    pub artifacts: Vec<String>,
    pub edits: Edits,
    pub check: Option<String>,
    pub blocked_by: Vec<String>,
    pub gate: Option<String>,
    pub add_when: Option<String>,
    pub fan_out: Option<String>,
    pub brief: Brief,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Workflow {
    pub intake: Vec<Question>,
    pub skip_heuristics: Vec<String>,
    pub phases: Vec<Phase>,
}

impl Workflow {
    pub fn gates(&self) -> usize {
        self.phases.iter().filter(|p| p.gate.is_some()).count()
    }
}

type Lines<'a> = Vec<(usize, &'a str)>;

pub fn parse(text: &str) -> Result<Workflow, ParseError> {
    check_version(text)?;
    let sections = sections(text);
    let (intake, skip_heuristics) = parse_intake(section(&sections, "intake")?)?;
    let mut phases = parse_phases(section(&sections, "phases")?)?;
    attach_briefs(
        &mut phases,
        parse_briefs(section(&sections, "phase briefs")?),
    )?;
    Ok(Workflow {
        intake,
        skip_heuristics,
        phases,
    })
}

fn check_version(text: &str) -> Result<(), ParseError> {
    let found = text
        .lines()
        .enumerate()
        .find_map(|(i, l)| l.trim().strip_prefix(VERSION_PREFIX).map(|r| (i + 1, r)));
    let Some((line, rest)) = found else {
        return err(
            1,
            format!("the workflow has no '{VERSION_PREFIX} {VERSION} -->' line"),
        );
    };
    let version = rest.trim_end().trim_end_matches("-->").trim();
    if version != VERSION {
        return err(
            line,
            format!(
                "unknown workflow format version '{version}'; this horch reads version {VERSION}"
            ),
        );
    }
    Ok(())
}

fn sections(text: &str) -> BTreeMap<String, Lines<'_>> {
    let mut out: BTreeMap<String, Lines<'_>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        if let Some(name) = line.trim().strip_prefix("## ") {
            let name = name.trim().to_lowercase();
            out.entry(name.clone()).or_default();
            current = Some(name);
        } else if let Some(lines) = current.as_ref().and_then(|c| out.get_mut(c)) {
            lines.push((i + 1, line));
        }
    }
    out
}

fn section<'a, 'b>(
    sections: &'b BTreeMap<String, Lines<'a>>,
    name: &str,
) -> Result<&'b Lines<'a>, ParseError> {
    match sections.get(name) {
        Some(lines) => Ok(lines),
        None => err(
            1,
            format!("the workflow has no '## {}' section", heading(name)),
        ),
    }
}

fn heading(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn list(cell: &str) -> Vec<String> {
    plain(cell)
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_intake(lines: &Lines<'_>) -> Result<(Vec<Question>, Vec<String>), ParseError> {
    let mut questions = Vec::new();
    let mut heuristics = Vec::new();
    let mut in_skip = false;
    for &(n, line) in lines {
        let t = line.trim();
        if t.to_lowercase().starts_with("**skip heuristics:**") {
            in_skip = true;
        } else if in_skip {
            heuristics.extend(t.strip_prefix("- ").map(|b| b.trim().to_string()));
        } else if let Some(q) = numbered(t) {
            questions.push(question(n, q)?);
        }
    }
    Ok((questions, heuristics))
}

fn numbered(t: &str) -> Option<&str> {
    let (num, rest) = t.split_once(". ")?;
    num.parse::<u32>().ok()?;
    Some(rest)
}

fn question(line: usize, text: &str) -> Result<Question, ParseError> {
    let tag = "[gates:";
    let Some(open) = text.rfind(tag) else {
        return err(line, "the intake question has no [gates: <ids or all>] tag");
    };
    let inner = text[open + tag.len()..].trim_end().strip_suffix(']');
    let gates = inner.map(list).unwrap_or_default();
    if gates.is_empty() {
        return err(
            line,
            "the intake question has an empty or unclosed [gates: ...] tag",
        );
    }
    Ok(Question {
        text: text[..open].trim().to_string(),
        gates,
    })
}

struct Columns {
    at: BTreeMap<&'static str, usize>,
    fan_out: Option<usize>,
}

impl Columns {
    fn of(line: usize, header: &[String]) -> Result<Columns, ParseError> {
        let lower: Vec<String> = header.iter().map(|h| plain(h).to_lowercase()).collect();
        let find = |name: &str| lower.iter().position(|h| h == name);
        let missing: Vec<&str> = REQUIRED
            .iter()
            .copied()
            .filter(|c| find(c).is_none())
            .collect();
        if !missing.is_empty() {
            return err(
                line,
                format!("the Phases table has no column: {}", missing.join(", ")),
            );
        }
        Ok(Columns {
            at: REQUIRED
                .iter()
                .filter_map(|c| Some((*c, find(c)?)))
                .collect(),
            fan_out: find("fan-out"),
        })
    }

    fn get(&self, row: &[String], name: &str) -> String {
        self.at
            .get(name)
            .and_then(|i| row.get(*i))
            .cloned()
            .unwrap_or_default()
    }

    fn phase(&self, n: usize, row: &[String]) -> Result<Phase, ParseError> {
        let c = |name: &str| self.get(row, name);
        let (primary, fallback) = personas(n, &c("persona"))?;
        let fan_out = self.fan_out.and_then(|i| row.get(i)).map(String::as_str);
        Ok(Phase {
            line: n,
            id: phase_id(n, &c("id"))?,
            title: title(n, &c("title"))?,
            category: plain(&c("category")).to_lowercase(),
            primary,
            fallback,
            skills: skills(n, &c("skills"))?,
            artifacts: artifacts(n, &c("artifact"))?,
            edits: edits(n, &c("edits"))?,
            check: check(n, &c("check"))?,
            blocked_by: list(&c("blocked by")),
            gate: gate(n, &c("gate"))?,
            add_when: add_when(&c("add when")),
            fan_out: fan_out_of(n, fan_out.unwrap_or_default())?,
            brief: Brief::default(),
        })
    }
}

fn phase_id(line: usize, cell: &str) -> Result<String, ParseError> {
    let id = plain(cell);
    if id.len() == 2 && id.chars().all(|c| c.is_ascii_digit()) {
        return Ok(id);
    }
    err(
        line,
        format!("phase id '{id}' is not 2 digits (01, 02, ...)"),
    )
}

fn title(line: usize, cell: &str) -> Result<String, ParseError> {
    let t = plain(cell);
    match t.chars().count() {
        0 => err(line, "the phase has no Title"),
        n if n > MAX_TITLE => err(
            line,
            format!("the Title has {n} characters; the limit is {MAX_TITLE}"),
        ),
        _ => Ok(t),
    }
}

fn personas(line: usize, cell: &str) -> Result<(String, Option<String>), ParseError> {
    let names = list(cell);
    match names.as_slice() {
        [primary] => Ok((primary.clone(), None)),
        [primary, fallback] => Ok((primary.clone(), Some(fallback.clone()))),
        _ => err(line, "Persona names a primary and at most 1 fallback"),
    }
}

fn skills(line: usize, cell: &str) -> Result<Vec<String>, ParseError> {
    let ids = list(cell);
    if ids.is_empty() || ids.len() > MAX_SKILLS {
        return err(
            line,
            format!("Skills names {} skills; name 1 to {MAX_SKILLS}", ids.len()),
        );
    }
    Ok(ids)
}

fn artifacts(line: usize, cell: &str) -> Result<Vec<String>, ParseError> {
    let paths = list(cell);
    if paths.is_empty() {
        return err(line, "Artifact names no path");
    }
    Ok(paths)
}

fn edits(line: usize, cell: &str) -> Result<Edits, ParseError> {
    match plain(cell).to_lowercase().as_str() {
        "artifact" => Ok(Edits::Artifact),
        "scope" => Ok(Edits::Scope),
        other => err(line, format!("Edits '{other}' is not artifact or scope")),
    }
}

fn check(line: usize, cell: &str) -> Result<Option<String>, ParseError> {
    let t = cell.trim();
    if t.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let command = t
        .strip_prefix('`')
        .and_then(|s| s.strip_suffix('`'))
        .unwrap_or(t)
        .trim();
    if command.is_empty() {
        return err(line, "Check is empty; write a command in backticks or none");
    }
    Ok(Some(command.to_string()))
}

fn gate(line: usize, cell: &str) -> Result<Option<String>, ParseError> {
    let t = plain(cell);
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let question = t
        .get(..9)
        .filter(|p| p.eq_ignore_ascii_case("operator:"))
        .map(|_| t[9..].trim());
    match question {
        Some(q) if !q.is_empty() => Ok(Some(q.to_string())),
        _ => err(
            line,
            format!("Gate '{t}' is not empty, none or 'operator: <question>'"),
        ),
    }
}

fn add_when(cell: &str) -> Option<String> {
    let t = plain(cell);
    (!t.is_empty() && !t.eq_ignore_ascii_case("always")).then_some(t)
}

fn fan_out_of(line: usize, cell: &str) -> Result<Option<String>, ParseError> {
    let t = plain(cell);
    if t.is_empty() {
        return Ok(None);
    }
    if t.starts_with("per ") && t.contains(" from ") {
        return Ok(Some(t));
    }
    err(
        line,
        format!("Fan-out '{t}' is not 'per <list-key> from <artifact>'"),
    )
}

fn parse_phases(lines: &Lines<'_>) -> Result<Vec<Phase>, ParseError> {
    let rows: Vec<(usize, Vec<String>)> = lines
        .iter()
        .filter_map(|&(n, l)| cells(l).map(|c| (n, c)))
        .collect();
    let Some(((header_line, header), body)) = rows.split_first() else {
        let line = lines.first().map_or(1, |l| l.0);
        return err(line, "the Phases section has no table");
    };
    let cols = Columns::of(*header_line, header)?;
    let mut phases: Vec<Phase> = Vec::new();
    for (n, row) in body.iter().filter(|(_, c)| !is_rule(c)) {
        let phase = cols.phase(*n, row)?;
        if phases.iter().any(|p| p.id == phase.id) {
            return err(*n, format!("phase {} is listed twice", phase.id));
        }
        phases.push(phase);
    }
    if phases.is_empty() {
        return err(*header_line, "the Phases table lists no phase");
    }
    Ok(phases)
}

fn parse_briefs(lines: &Lines<'_>) -> BTreeMap<String, (usize, Brief)> {
    let mut out: BTreeMap<String, (usize, Brief)> = BTreeMap::new();
    let mut current: Option<String> = None;
    for &(n, line) in lines {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("### ") {
            let id = h.split(':').next().unwrap_or_default().trim().to_string();
            out.insert(id.clone(), (n, Brief::default()));
            current = Some(id);
        } else if let Some((_, brief)) = current.as_ref().and_then(|id| out.get_mut(id)) {
            brief_line(brief, t);
        }
    }
    out
}

fn brief_line(brief: &mut Brief, line: &str) {
    let t = line.trim_start_matches("- ").trim();
    let value = |label: &str| {
        t.get(..label.len())
            .filter(|p| p.eq_ignore_ascii_case(label))
            .map(|_| t[label.len()..].trim().to_string())
    };
    if let Some(v) = value("purpose:") {
        brief.purpose = v;
    } else if let Some(v) = value("rule:") {
        brief.rule = v;
    } else if let Some(v) = value("done when:") {
        brief.done_when = v;
    }
}

fn attach_briefs(
    phases: &mut [Phase],
    mut briefs: BTreeMap<String, (usize, Brief)>,
) -> Result<(), ParseError> {
    for p in phases.iter_mut() {
        let Some((line, brief)) = briefs.remove(&p.id) else {
            return err(
                p.line,
                format!("phase {} has no '### {}: {}' brief", p.id, p.id, p.title),
            );
        };
        brief_complete(line, &p.id, &brief)?;
        p.brief = brief;
    }
    match briefs.into_iter().next() {
        Some((id, (line, _))) => err(line, format!("brief {id} names no phase of the table")),
        None => Ok(()),
    }
}

fn brief_complete(line: usize, id: &str, brief: &Brief) -> Result<(), ParseError> {
    let fields = [
        ("Purpose", &brief.purpose),
        ("Rule", &brief.rule),
        ("Done when", &brief.done_when),
    ];
    match fields.iter().find(|(_, v)| v.is_empty()) {
        Some((name, _)) => err(line, format!("brief {id} has no '{name}:' line")),
        None => Ok(()),
    }
}

pub fn validate_workflow(
    wf: &Workflow,
    roster: &Roster,
    catalog: &SkillCatalog,
    links: &[SkillEdge],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut earlier: BTreeSet<&str> = BTreeSet::new();
    let mut waits: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for p in &wf.phases {
        out.extend(category_problem(p));
        out.extend(persona_problems(p, roster));
        out.extend(skill_problems(p, catalog));
        out.extend(blocker_problems(p, &earlier));
        out.extend(gating_problems(p, links));
        let waits_for = waits_for(p, &waits);
        out.extend(gate_problems(p, &waits_for, &wf.phases));
        waits.insert(&p.id, waits_for);
        earlier.insert(p.id.as_str());
    }
    out.extend(intake_problems(wf));
    out
}

fn waits_for(p: &Phase, waits: &BTreeMap<&str, BTreeSet<String>>) -> BTreeSet<String> {
    p.blocked_by
        .iter()
        .flat_map(|b| {
            let above = waits.get(b.as_str()).cloned().unwrap_or_default();
            std::iter::once(b.clone()).chain(above)
        })
        .collect()
}

fn category_problem(p: &Phase) -> Option<String> {
    Category::parse(&p.category)
        .err()
        .map(|e| format!("phase {}: {e}", p.id))
}

fn persona_problems(p: &Phase, roster: &Roster) -> Vec<String> {
    let needed: &[&str] = match p.edits {
        Edits::Artifact => &["Write"],
        Edits::Scope => &["Write", "Edit"],
    };
    std::iter::once(&p.primary)
        .chain(p.fallback.iter())
        .flat_map(|name| match roster.get(name) {
            None => vec![format!(
                "phase {}: persona '{name}' is not in the roster",
                p.id
            )],
            Some(t) => needed
                .iter()
                .filter_map(|tool| tool_refusal(t, tool).map(|why| (tool, why)))
                .map(|(tool, why)| {
                    format!("phase {}: persona '{name}' cannot use {tool}: {why}", p.id)
                })
                .collect(),
        })
        .collect()
}

fn tool_refusal(t: &Teammate, tool: &str) -> Option<&'static str> {
    if t.permission_mode == Some(PermissionMode::Plan) {
        return Some("its permission_mode is plan");
    }
    if t.disallowed_tools.iter().any(|d| d == tool) {
        return Some("disallowed_tools names it");
    }
    match &t.tools {
        Some(list) if !list.iter().any(|x| x == tool) => Some("its tools list leaves it out"),
        _ => None,
    }
}

fn skill_problems(p: &Phase, catalog: &SkillCatalog) -> Vec<String> {
    p.skills
        .iter()
        .filter(|id| catalog.lookup(id).is_none())
        .map(|id| format!("phase {}: skill '{id}' is not in the skill catalog", p.id))
        .collect()
}

fn blocker_problems(p: &Phase, earlier: &BTreeSet<&str>) -> Vec<String> {
    p.blocked_by
        .iter()
        .filter(|b| !earlier.contains(b.as_str()))
        .map(|b| {
            format!(
                "phase {}: Blocked by '{b}' is not an earlier phase id (a cycle or an unknown phase)",
                p.id
            )
        })
        .collect()
}

fn gating_problems(p: &Phase, links: &[SkillEdge]) -> Vec<String> {
    links
        .iter()
        .filter(|e| e.class == Some(LinkClass::Gating) && p.skills.contains(&e.target))
        .map(|e| {
            format!(
                "phase {}: the workflow skill has a class: gating link to phase skill '{}'; make it informational",
                p.id, e.target
            )
        })
        .collect()
}

fn intake_problems(wf: &Workflow) -> Vec<String> {
    let ids: BTreeSet<&str> = wf.phases.iter().map(|p| p.id.as_str()).collect();
    wf.intake
        .iter()
        .enumerate()
        .flat_map(|(i, q)| {
            q.gates
                .iter()
                .filter(|g| g.as_str() != "all" && !ids.contains(g.as_str()))
                .map(move |g| format!("intake question {}: gate '{g}' is not a phase id", i + 1))
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct PlanOptions {
    pub include: Vec<String>,
    pub skip: Vec<String>,
    pub scope: Vec<String>,
    pub repo_check: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    UnknownPhase { flag: &'static str, id: String },
    NoRepoCheck { phase: String },
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::UnknownPhase { flag, id } => {
                write!(f, "{flag} names '{id}', which is not a phase id of the workflow")
            }
            PlanError::NoRepoCheck { phase } => write!(
                f,
                "phase {phase} uses {REPO_CHECK}, and this repository has no stack check: pass --check <cmd>"
            ),
        }
    }
}

impl std::error::Error for PlanError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedPhase {
    #[serde(flatten)]
    pub phase: Phase,
    pub parallel: bool,
    pub own: Vec<String>,
    pub wave: usize,
}

impl PlannedPhase {
    pub fn ticket_name(&self) -> String {
        format!("{}-{}.md", self.phase.id, slug(&self.phase.title))
    }
}

enum Scope {
    Whole,
    Paths(Vec<String>),
}

impl Scope {
    fn of(paths: &[String]) -> Scope {
        let norm: Vec<String> = paths.iter().map(|p| normalize(p)).collect();
        if norm.is_empty() || norm.iter().any(|p| p.is_empty() || p == ".") {
            return Scope::Whole;
        }
        Scope::Paths(dedup(norm))
    }

    fn ownership(&self, p: &Phase) -> (bool, Vec<String>) {
        match (p.edits, self) {
            (Edits::Artifact, _) => (true, p.artifacts.clone()),
            (Edits::Scope, Scope::Whole) => (false, p.artifacts.clone()),
            (Edits::Scope, Scope::Paths(paths)) => (
                true,
                dedup(p.artifacts.iter().chain(paths).cloned().collect()),
            ),
        }
    }
}

fn normalize(path: &str) -> String {
    let mut p = path.trim();
    while let Some(rest) = p.strip_prefix("./") {
        p = rest;
    }
    p.to_string()
}

fn dedup(items: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    items
        .into_iter()
        .filter(|i| seen.insert(i.clone()))
        .collect()
}

pub fn plan(wf: &Workflow, opts: &PlanOptions) -> Result<Vec<PlannedPhase>, PlanError> {
    known_ids(wf, "--include", &opts.include)?;
    known_ids(wf, "--skip", &opts.skip)?;
    let scope = Scope::of(&opts.scope);
    let mut walk = Walk::default();
    let mut out = Vec::new();
    for p in &wf.phases {
        let blockers = effective_blockers(p, &walk.through);
        if !is_active(p, opts) {
            walk.pass(p, blockers);
            continue;
        }
        let (wave, gate) = walk.enter(p, &blockers);
        let mut next = planned(p, blockers, wave, &scope, opts)?;
        next.phase.gate = gate;
        out.push(next);
    }
    Ok(out)
}

#[derive(Default)]
struct Walk<'a> {
    through: BTreeMap<&'a str, Vec<String>>,
    waves: BTreeMap<&'a str, usize>,
    carried: BTreeMap<&'a str, Vec<String>>,
    held: BTreeMap<&'a str, BTreeSet<String>>,
}

impl<'a> Walk<'a> {
    fn incoming(&self, p: &Phase) -> Vec<String> {
        p.blocked_by
            .iter()
            .filter_map(|b| self.carried.get(b.as_str()))
            .flatten()
            .cloned()
            .collect()
    }

    fn pass(&mut self, p: &'a Phase, blockers: Vec<String>) {
        let carried = dedup(self.incoming(p).into_iter().chain(p.gate.clone()).collect());
        self.carried.insert(&p.id, carried);
        self.through.insert(&p.id, blockers);
    }

    fn enter(&mut self, p: &'a Phase, blockers: &[String]) -> (usize, Option<String>) {
        let wave = 1 + blockers
            .iter()
            .filter_map(|b| self.waves.get(b.as_str()))
            .max()
            .unwrap_or(&0);
        let before: BTreeSet<String> = blockers
            .iter()
            .filter_map(|b| self.held.get(b.as_str()))
            .flatten()
            .cloned()
            .collect();
        let questions = dedup(
            self.incoming(p)
                .into_iter()
                .filter(|q| !before.contains(q))
                .chain(p.gate.clone())
                .collect(),
        );
        let gate = (!questions.is_empty()).then(|| questions.join(" "));
        self.held
            .insert(&p.id, before.into_iter().chain(questions).collect());
        self.through.insert(&p.id, vec![p.id.clone()]);
        self.waves.insert(&p.id, wave);
        (wave, gate)
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| "`'\"?,.;:()".contains(c)))
}

fn names_path(question: &str, path: &str) -> bool {
    words(question).any(|w| w == path)
}

fn named_phases(question: &str) -> Vec<String> {
    let lower = question.to_lowercase();
    let all: Vec<&str> = words(&lower).collect();
    all.windows(2)
        .filter(|w| w[0] == "phase" && w[1].len() == 2 && w[1].chars().all(|c| c.is_ascii_digit()))
        .map(|w| w[1].to_string())
        .collect()
}

fn gate_problems(p: &Phase, waits_for: &BTreeSet<String>, phases: &[Phase]) -> Vec<String> {
    let Some(q) = p.gate.as_deref() else {
        return Vec::new();
    };
    let written_before = |path: &str| {
        phases
            .iter()
            .any(|w| waits_for.contains(&w.id) && w.artifacts.iter().any(|a| a == path))
    };
    let paths = dedup(phases.iter().flat_map(|w| w.artifacts.clone()).collect());
    let late_paths = paths
        .into_iter()
        .filter(|a| names_path(q, a) && !written_before(a))
        .map(|a| format!("phase {}: the gate names {a}, which no phase that it waits for writes; a gate holds a phase before it starts", p.id));
    let late_phases = named_phases(q)
        .into_iter()
        .filter(|id| !waits_for.contains(id))
        .map(|id| format!("phase {}: the gate names phase {id}, which it does not wait for; a gate holds a phase before it starts", p.id));
    late_paths.chain(late_phases).collect()
}

pub fn gate_warnings(wf: &Workflow, planned: &[PlannedPhase]) -> Vec<String> {
    let active: BTreeSet<&str> = planned.iter().map(|p| p.phase.id.as_str()).collect();
    let written: BTreeSet<&str> = planned
        .iter()
        .flat_map(|p| p.phase.artifacts.iter().map(String::as_str))
        .collect();
    let held = |q: &str| {
        planned
            .iter()
            .any(|p| p.phase.gate.as_deref().is_some_and(|g| g.contains(q)))
    };
    let inactive: Vec<&Phase> = wf
        .phases
        .iter()
        .filter(|p| !active.contains(p.id.as_str()))
        .collect();
    let questions = wf.phases.iter().filter_map(|p| p.gate.as_deref());
    let warnings = questions
        .filter(|q| held(q))
        .flat_map(|q| inactive.iter().map(move |x| (q, *x)))
        .flat_map(|(q, x)| inactive_refs(q, x, &written))
        .collect();
    dedup(warnings)
}

fn inactive_refs(q: &str, x: &Phase, written: &BTreeSet<&str>) -> Vec<String> {
    let paths = x
        .artifacts
        .iter()
        .filter(|a| !written.contains(a.as_str()) && names_path(q, a))
        .map(|a| {
            format!(
                "the gate '{q}' names {a}, which phase {} writes, and phase {} is not in the plan",
                x.id, x.id
            )
        });
    let phase = named_phases(q).contains(&x.id).then(|| {
        format!(
            "the gate '{q}' names phase {}, and phase {} is not in the plan",
            x.id, x.id
        )
    });
    paths.chain(phase).collect()
}

fn known_ids(wf: &Workflow, flag: &'static str, ids: &[String]) -> Result<(), PlanError> {
    match ids
        .iter()
        .find(|id| !wf.phases.iter().any(|p| &p.id == *id))
    {
        Some(id) => Err(PlanError::UnknownPhase {
            flag,
            id: id.clone(),
        }),
        None => Ok(()),
    }
}

fn is_active(p: &Phase, opts: &PlanOptions) -> bool {
    !opts.skip.contains(&p.id) && (p.add_when.is_none() || opts.include.contains(&p.id))
}

fn effective_blockers(p: &Phase, through: &BTreeMap<&str, Vec<String>>) -> Vec<String> {
    dedup(
        p.blocked_by
            .iter()
            .flat_map(|b| through.get(b.as_str()).cloned().unwrap_or_default())
            .collect(),
    )
}

fn planned(
    p: &Phase,
    blockers: Vec<String>,
    wave: usize,
    scope: &Scope,
    opts: &PlanOptions,
) -> Result<PlannedPhase, PlanError> {
    let (parallel, own) = scope.ownership(p);
    let mut phase = p.clone();
    phase.blocked_by = blockers;
    phase.check = p.check.as_deref().map(|c| expand(c, p, opts)).transpose()?;
    phase.brief.done_when = expand(&p.brief.done_when, p, opts)?;
    Ok(PlannedPhase {
        phase,
        parallel,
        own,
        wave,
    })
}

fn expand(text: &str, p: &Phase, opts: &PlanOptions) -> Result<String, PlanError> {
    if !text.contains(REPO_CHECK) {
        return Ok(text.to_string());
    }
    match &opts.repo_check {
        Some(check) => Ok(text.replace(REPO_CHECK, check)),
        None => Err(PlanError::NoRepoCheck {
            phase: p.id.clone(),
        }),
    }
}

pub fn slug(title: &str) -> String {
    let lower: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    lower
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn ticked(items: &[String]) -> String {
    items
        .iter()
        .map(|i| format!("`{i}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn spec_path(id: &str) -> String {
    format!("skills/{id}/{WORKFLOW_FILE}")
}

pub fn render_map(id: &str, phases: &[PlannedPhase]) -> String {
    let mut out = format!(
        "# Map: {id}\n\nSpec: `{}`\n\n| # | Title | Blocked by | Wave | Gate |\n|---|---|---|---|---|\n",
        spec_path(id)
    );
    for p in phases {
        out.push_str(&format!(
            "| {} | [{}]({}) | {} | {} | {} |\n",
            p.phase.id,
            p.phase.title,
            p.ticket_name(),
            p.phase.blocked_by.join(", "),
            p.wave,
            p.phase
                .gate
                .as_deref()
                .map(|q| format!("operator: {q}"))
                .unwrap_or_default()
        ));
    }
    out.push_str(&format!(
        "\n## Waves\n\n{}\n## Critical path\n\n{}\n\n## Open questions\n\nNone.\n",
        waves_section(phases),
        critical_path(phases).join(" -> ")
    ));
    out
}

fn waves_section(phases: &[PlannedPhase]) -> String {
    let mut by_wave: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for p in phases {
        by_wave.entry(p.wave).or_default().push(&p.phase.id);
    }
    by_wave
        .iter()
        .map(|(w, ids)| format!("- Wave {w}: {}\n", ids.join(", ")))
        .collect()
}

fn critical_path(phases: &[PlannedPhase]) -> Vec<String> {
    let by_id: BTreeMap<&str, &PlannedPhase> =
        phases.iter().map(|p| (p.phase.id.as_str(), p)).collect();
    let mut path = Vec::new();
    let mut next = phases.iter().max_by_key(|p| p.wave);
    while let Some(p) = next {
        path.push(p.phase.id.clone());
        next = p
            .phase
            .blocked_by
            .iter()
            .filter_map(|b| by_id.get(b.as_str()).copied())
            .find(|b| b.wave + 1 == p.wave);
    }
    path.reverse();
    path
}

pub fn render_ticket(id: &str, p: &PlannedPhase) -> String {
    let ph = &p.phase;
    let fallback = ph
        .fallback
        .as_deref()
        .map(|f| format!(", fallback `{f}`"))
        .unwrap_or_default();
    let check = ph
        .check
        .as_deref()
        .map_or("none".to_string(), |c| format!("`{c}`"));
    let (kind, own) = kind_and_own(&p.own);
    format!(
        "# {}: {}\n\n<!-- horch-ticket: 1 -->\n\
         **Persona:** primary `{}`{fallback} · **Parallel:** {}\n\
         **Kind:** {kind}\n**Category:** {}\n**Check:** {check}\n**Skills:** {}\n{own}\n\
         Spec: `{}` (phase {}).\n\n## Goal\n\n{}\n\n## Steps\n\n\
         1. Follow this rule: {}\n2. Write {}.\n3. Run the Check.\n\n## Done when\n\n{}\n",
        ph.id,
        ph.title,
        ph.primary,
        if p.parallel { "yes" } else { "no" },
        ph.category,
        ticked(&ph.skills),
        spec_path(id),
        ph.id,
        ph.brief.purpose,
        ph.brief.rule,
        ticked(&ph.artifacts),
        ph.brief.done_when,
    )
}

fn kind_and_own(own: &[String]) -> (&'static str, String) {
    if own.iter().all(|path| path.starts_with("ai_docs/")) {
        ("report", String::new())
    } else {
        ("feature", format!("**Own:** {}\n", owned_paths(own)))
    }
}

fn owned_paths(paths: &[String]) -> String {
    paths
        .iter()
        .map(|path| {
            let reason = if path.ends_with('/') {
                " (workflow --scope)"
            } else {
                ""
            };
            format!("`{path}`{reason}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn written_by_plan(text: &str) -> bool {
    let tail = format!("/{WORKFLOW_FILE}`");
    text.lines()
        .filter_map(|l| l.strip_prefix("Spec: `skills/"))
        .filter_map(|rest| rest.split_once(&tail).map(|(_, after)| after))
        .any(|after| {
            let map = after.is_empty() && text.starts_with("# Map: ");
            let ticket = after.starts_with(" (phase ") && text.contains("<!-- horch-ticket: 1 -->");
            map || ticket
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseProgress {
    pub id: String,
    pub title: String,
    pub state: String,
    pub task: Option<String>,
}

pub fn progress(phases: &[PlannedPhase], tasks: &[Task]) -> Vec<PhaseProgress> {
    phases
        .iter()
        .map(|p| {
            let task = tasks.iter().find(|t| is_phase_task(p, t));
            PhaseProgress {
                id: p.phase.id.clone(),
                title: p.phase.title.clone(),
                state: task.map_or("unqueued".to_string(), task_state),
                task: task.map(Task::short),
            }
        })
        .collect()
}

fn is_phase_task(p: &PlannedPhase, t: &Task) -> bool {
    let name = p.ticket_name();
    t.title == p.phase.title
        || t.task_file
            .as_deref()
            .is_some_and(|f| f == name || f.ends_with(&format!("/{name}")))
}

fn task_state(t: &Task) -> String {
    let gated = t
        .held_reason
        .as_deref()
        .is_some_and(|r| r.starts_with(HeldReason::GATE_PREFIX));
    match t.status.as_str() {
        "done" => "completed".into(),
        "running" | "landing" => "active".into(),
        "queued" if gated => "gate-waiting".into(),
        other => other.into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Listing {
    pub id: String,
    pub category: String,
    pub phases: usize,
    pub gates: usize,
    pub summary: String,
}

pub fn workflow_ids(catalog: &SkillCatalog) -> Vec<String> {
    catalog
        .entries()
        .map(|e| e.id.as_str().to_string())
        .filter(|id| {
            reading::files(catalog, id).is_ok_and(|f| f.iter().any(|x| x == WORKFLOW_FILE))
        })
        .collect()
}

pub fn load(catalog: &SkillCatalog, id: &str) -> Result<Workflow> {
    if !workflow_ids(catalog).iter().any(|w| w == id) {
        bail!("'{id}' is not a workflow: no skill ships {WORKFLOW_FILE} under that id. Run horch workflow list");
    }
    let bytes = reading::read(catalog, id, WORKFLOW_FILE)?;
    let text = String::from_utf8(bytes).with_context(|| format!("{}: not UTF-8", spec_path(id)))?;
    parse(&text).with_context(|| format!("{} is not a valid workflow", spec_path(id)))
}

pub fn skill_links(catalog: &SkillCatalog, id: &str) -> Vec<SkillEdge> {
    reading::read(catalog, id, LOGIC_FILE)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|t| yaml::from_str::<LogicGraph>(&t).ok())
        .map(|g| g.skill_links)
        .unwrap_or_default()
}

pub fn listing(catalog: &SkillCatalog, id: &str, wf: &Workflow) -> Listing {
    let category = skill_category(catalog, id)
        .or_else(|| {
            let named: Vec<Option<Category>> = wf
                .phases
                .iter()
                .map(|p| Category::parse(&p.category).ok())
                .collect();
            derive_category(&named)
        })
        .unwrap_or(Category::General);
    let description = catalog
        .lookup(id)
        .map(|e| e.description.trim().to_string())
        .unwrap_or_default();
    Listing {
        id: id.to_string(),
        category: category.as_str().to_string(),
        phases: wf.phases.len(),
        gates: wf.gates(),
        summary: first_sentence(&description),
    }
}

fn first_sentence(text: &str) -> String {
    match text.split_once(". ") {
        Some((first, _)) => format!("{first}."),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_graph::schema::SkillEdgeType;
    use crate::taskledger::model::Actor;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::{map, tasks, Store};

    fn selector() -> map::Selector {
        map::Selector::new(
            SkillCatalog::bundled().unwrap(),
            crate::roster::Roster::builtin().unwrap(),
            None,
        )
        .unwrap()
    }

    const HEADER: &str = "| Id | Title | Category | Persona | Skills | Artifact | Edits | Check | Blocked by | Gate | Add when |\n|---|---|---|---|---|---|---|---|---|---|---|\n";

    const ROWS: [&str; 4] = [
        "| 01 | Build safety net | general | `qa-engineer`, `opus` | `characterization-tests`, `change-impact-map` | `docs/TESTING.md` | scope | `{repo_check} && grep -q '## Safety Net Map' docs/TESTING.md` | | | always |",
        "| 02 | Named refactorings | general | `refactor-guru`, `opus` | `code-review` | `docs/debt/02.md` | scope | `{repo_check}` | 01 | operator: Approve the safety net? | always |",
        "| 03 | Architecture notes | design | `design-critic` | `architecture-review` | `docs/ARCH.md` | artifact | none | 01 | | |",
        "| 04 | Strategic split | ddd | `ddd-strategize`, `opus` | `ddd-strategize` | `ddd/strategize.json` | artifact | `test -s ddd/strategize.json` | 02 | operator: Proceed with DDD? | domain boundaries are entangled |",
    ];

    fn brief(id: &str) -> String {
        format!(
            "### {id}: Phase {id}\n- Purpose: Do phase {id}.\n- Rule: Keep phase {id} small.\n- Done when: Phase {id} passes {REPO_CHECK}.\n\n"
        )
    }

    fn text_with(header: &str, rows: &[&str]) -> String {
        let ids: Vec<String> = rows
            .iter()
            .filter_map(|r| cells(r).and_then(|c| c.first().cloned()))
            .collect();
        let briefs: String = ids.iter().map(|id| brief(id)).collect();
        format!(
            "<!-- horch-workflow: 1 -->\n\n# Workflow: wf-test\n\n## Intake\n\n\
             1. Does the test suite pass? [gates: 01]\n2. Which modules are in scope? [gates: all]\n\n\
             **Skip heuristics:**\n- Skip 04 when the code has 1 module.\n\n\
             ## Phases\n\n{header}{}\n\n## Phase briefs\n\n{briefs}",
            rows.join("\n")
        )
    }

    fn fixture() -> String {
        text_with(HEADER, &ROWS)
    }

    fn workflow() -> Workflow {
        parse(&fixture()).unwrap()
    }

    fn opts() -> PlanOptions {
        PlanOptions {
            repo_check: Some("cargo test".into()),
            ..PlanOptions::default()
        }
    }

    fn ids(planned: &[PlannedPhase]) -> Vec<&str> {
        planned.iter().map(|p| p.phase.id.as_str()).collect()
    }

    #[test]
    fn parse_reads_the_intake_and_every_column_of_the_phase_table() {
        let wf = workflow();
        assert_eq!(wf.intake.len(), 2);
        assert_eq!(wf.intake[0].text, "Does the test suite pass?");
        assert_eq!(wf.intake[1].gates, vec!["all"]);
        assert_eq!(
            wf.skip_heuristics,
            vec!["Skip 04 when the code has 1 module."]
        );
        assert_eq!(wf.phases.len(), 4);
        assert_eq!(wf.gates(), 2);
        let p = &wf.phases[1];
        assert_eq!(p.primary, "refactor-guru");
        assert_eq!(p.fallback.as_deref(), Some("opus"));
        assert_eq!(p.edits, Edits::Scope);
        assert_eq!(p.check.as_deref(), Some(REPO_CHECK));
        assert_eq!(p.blocked_by, vec!["01"]);
        assert_eq!(p.gate.as_deref(), Some("Approve the safety net?"));
        assert_eq!(p.brief.rule, "Keep phase 02 small.");
        assert_eq!(wf.phases[2].check, None);
        assert_eq!(wf.phases[2].add_when, None);
        assert_eq!(
            wf.phases[3].add_when.as_deref(),
            Some("domain boundaries are entangled")
        );
    }

    #[test]
    fn parse_refuses_each_malformed_part_with_its_line() {
        let cases = [
            (
                "<!-- horch-workflow: 1 -->",
                "",
                "has no '<!-- horch-workflow: 1 -->' line",
            ),
            (
                "<!-- horch-workflow: 1 -->",
                "<!-- horch-workflow: 2 -->",
                "unknown workflow format version '2'",
            ),
            ("| Edits |", "| Writes |", "has no column: edits"),
            (
                "`docs/ARCH.md` | artifact |",
                "`docs/ARCH.md` | everything |",
                "Edits 'everything' is not artifact or scope",
            ),
            (
                "| 01 | | |",
                "| 01 | maybe | |",
                "Gate 'maybe' is not empty",
            ),
            (
                "`code-review` |",
                "`code-review`, `tdd`, `check`, `debug` |",
                "Skills names 4 skills",
            ),
            ("| 03 |", "| 3 |", "phase id '3' is not 2 digits"),
            (
                "### 03: Phase 03\n",
                "### 09: Phase 09\n",
                "phase 03 has no '### 03: Architecture notes' brief",
            ),
            (
                "- Rule: Keep phase 01 small.\n",
                "",
                "brief 01 has no 'Rule:' line",
            ),
            ("[gates: 01]", "", "has no [gates: <ids or all>] tag"),
            ("## Intake", "## Questions", "has no '## Intake' section"),
        ];
        for (from, to, want) in cases {
            let text = fixture().replacen(from, to, 1);
            let e = parse(&text).expect_err(want);
            assert!(e.problem.contains(want), "{want}: got {e}");
            assert!(e.line >= 1, "{e}");
        }
    }

    #[test]
    fn parse_reports_the_line_of_a_bad_row() {
        let text = fixture().replacen("| artifact | none |", "| none | none |", 1);
        let e = parse(&text).unwrap_err();
        let line = text
            .lines()
            .position(|l| l.contains("| none | none |"))
            .unwrap()
            + 1;
        assert_eq!(e.line, line, "{e}");
    }

    #[test]
    fn parse_expresses_the_shapes_of_the_existing_pipelines() {
        let header = HEADER
            .replace("| Add when |\n", "| Add when | Fan-out |\n")
            .replace("|---|\n", "|---|---|\n");
        let rows = [
            "| 01 | Discover the domain | ddd | `ddd-discover` | `ddd-discover` | `ddd/discover.json` | artifact | `test -s ddd/discover.json` | | operator: Share user evidence? | | |",
            "| 02 | Decompose contexts | ddd | `ddd-decompose` | `ddd-decompose` | `ddd/decompose.json` | artifact | `test -s ddd/decompose.json` | 01 | | | |",
            "| 03 | Code each context | ddd | `ddd-code`, `opus` | `ddd-code` | `ddd/code.json` | scope | `cargo test` | 02 | operator: Approve the contexts? | | per context from ddd/decompose.json |",
            "| 04 | Render the highlight reel | video | `video-editor` | `game-highlight-reel` | `video/reel.mp4` | artifact | none | 03 | | a release needs a trailer | per scene from video/shots.json |",
        ];
        let wf = parse(&text_with(&header, &rows)).unwrap();
        let fan: Vec<Option<&str>> = wf.phases.iter().map(|p| p.fan_out.as_deref()).collect();
        assert_eq!(
            fan,
            vec![
                None,
                None,
                Some("per context from ddd/decompose.json"),
                Some("per scene from video/shots.json")
            ]
        );
        assert_eq!(wf.gates(), 2);
        let checks: Vec<Option<&str>> = wf.phases.iter().map(|p| p.check.as_deref()).collect();
        assert_eq!(
            checks,
            vec![
                Some("test -s ddd/discover.json"),
                Some("test -s ddd/decompose.json"),
                Some("cargo test"),
                None
            ]
        );
        assert_eq!(ids(&plan(&wf, &opts()).unwrap()), vec!["01", "02", "03"]);
        let with = PlanOptions {
            include: vec!["04".into()],
            ..opts()
        };
        assert_eq!(
            ids(&plan(&wf, &with).unwrap()),
            vec!["01", "02", "03", "04"]
        );
        let bad = text_with(&header, &[&rows[0].replace("| | |", "| | each one |")]);
        assert!(parse(&bad)
            .unwrap_err()
            .problem
            .contains("Fan-out 'each one'"));
    }

    fn validate(wf: &Workflow, roster: &Roster, links: &[SkillEdge]) -> Vec<String> {
        validate_workflow(wf, roster, &SkillCatalog::bundled().unwrap(), links)
    }

    fn builtin() -> Roster {
        Roster::builtin().unwrap()
    }

    fn problems_after(from: &str, to: &str) -> Vec<String> {
        let wf = parse(&fixture().replacen(from, to, 1)).unwrap();
        validate(&wf, &builtin(), &[])
    }

    fn assert_one(problems: &[String], want: &str) {
        assert!(
            problems.iter().any(|p| p.contains(want)),
            "{want}: got {problems:?}"
        );
    }

    #[test]
    fn validate_workflow_accepts_the_fixture() {
        assert_eq!(validate(&workflow(), &builtin(), &[]), Vec::<String>::new());
    }

    #[test]
    fn validate_workflow_refuses_bad_categories_personas_skills_and_blockers() {
        let cases = [
            (
                "| ddd |",
                "| cooking |",
                "phase 04: 'cooking' is not a category",
            ),
            (
                "`refactor-guru`",
                "`nobody`",
                "phase 02: persona 'nobody' is not in the roster",
            ),
            (
                "`qa-engineer`",
                "`design-critic`",
                "phase 01: persona 'design-critic' cannot use Edit: disallowed_tools names it",
            ),
            (
                "`design-critic`",
                "`architect-reviewer`",
                "phase 03: persona 'architect-reviewer' cannot use Write",
            ),
            (
                "`code-review`",
                "`no-such-skill`",
                "phase 02: skill 'no-such-skill' is not in the skill catalog",
            ),
            (
                "| 01 | operator:",
                "| 04 | operator:",
                "phase 02: Blocked by '04' is not an earlier phase id",
            ),
            (
                "| | | always |",
                "| 02 | | always |",
                "phase 01: Blocked by '02' is not an earlier phase id",
            ),
            (
                "[gates: 01]",
                "[gates: 07]",
                "intake question 1: gate '07' is not a phase id",
            ),
        ];
        for (from, to, want) in cases {
            assert_one(&problems_after(from, to), want);
        }
    }

    fn roster_with(edit: impl FnOnce(&mut Teammate)) -> Roster {
        let mut roster = builtin();
        let mut t = roster.get("opus").unwrap().clone();
        edit(&mut t);
        roster.insert_for_test(t);
        roster
    }

    #[test]
    fn validate_workflow_refuses_a_tools_list_without_write_and_a_plan_mode_persona() {
        let listed = roster_with(|t| t.tools = Some(vec!["Read".into(), "Edit".into()]));
        assert_one(
            &validate(&workflow(), &listed, &[]),
            "persona 'opus' cannot use Write: its tools list leaves it out",
        );
        let plan_mode = roster_with(|t| t.permission_mode = Some(PermissionMode::Plan));
        assert_one(
            &validate(&workflow(), &plan_mode, &[]),
            "persona 'opus' cannot use Write: its permission_mode is plan",
        );
    }

    fn edge(target: &str, class: Option<LinkClass>) -> SkillEdge {
        SkillEdge {
            edge_type: SkillEdgeType::DependsOn,
            target: target.into(),
            class,
            when: Vec::new(),
            reason: "test".into(),
        }
    }

    #[test]
    fn validate_workflow_refuses_a_gating_link_to_a_phase_skill_only() {
        let links = [
            edge("code-review", Some(LinkClass::Gating)),
            edge("ddd-strategize", Some(LinkClass::Informational)),
            edge("tdd", Some(LinkClass::Gating)),
            edge("architecture-review", None),
        ];
        let problems = validate(&workflow(), &builtin(), &links);
        assert_eq!(
            problems,
            vec!["phase 02: the workflow skill has a class: gating link to phase skill 'code-review'; make it informational"]
        );
    }

    #[test]
    fn plan_applies_add_when_include_and_skip_and_keeps_the_order_of_skipped_blockers() {
        let wf = workflow();
        assert_eq!(ids(&plan(&wf, &opts()).unwrap()), vec!["01", "02", "03"]);
        let o = PlanOptions {
            include: vec!["04".into()],
            skip: vec!["02".into()],
            ..opts()
        };
        let planned = plan(&wf, &o).unwrap();
        assert_eq!(ids(&planned), vec!["01", "03", "04"]);
        assert_eq!(planned[2].phase.blocked_by, vec!["01"]);
        assert_eq!(planned[2].wave, 2);
    }

    #[test]
    fn plan_refuses_an_unknown_phase_id_and_a_missing_repo_check() {
        let wf = workflow();
        let bad = PlanOptions {
            include: vec!["09".into()],
            ..opts()
        };
        assert_eq!(
            plan(&wf, &bad).unwrap_err(),
            PlanError::UnknownPhase {
                flag: "--include",
                id: "09".into()
            }
        );
        let bad = PlanOptions {
            skip: vec!["x".into()],
            ..opts()
        };
        assert!(matches!(
            plan(&wf, &bad),
            Err(PlanError::UnknownPhase { flag: "--skip", .. })
        ));
        assert_eq!(
            plan(&wf, &PlanOptions::default()).unwrap_err(),
            PlanError::NoRepoCheck { phase: "01".into() }
        );
    }

    #[test]
    fn plan_expands_the_repo_check_in_the_check_and_done_when() {
        let planned = plan(&workflow(), &opts()).unwrap();
        assert_eq!(
            planned[0].phase.check.as_deref(),
            Some("cargo test && grep -q '## Safety Net Map' docs/TESTING.md")
        );
        assert_eq!(
            planned[0].phase.brief.done_when,
            "Phase 01 passes cargo test."
        );
    }

    fn ownership(scope: &[&str]) -> Vec<(bool, Vec<String>)> {
        let o = PlanOptions {
            scope: scope.iter().map(|s| s.to_string()).collect(),
            ..opts()
        };
        plan(&workflow(), &o)
            .unwrap()
            .into_iter()
            .map(|p| (p.parallel, p.own))
            .collect()
    }

    fn owned(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn edits_scope_is_exclusive_for_the_whole_repository_and_owns_explicit_scope_paths() {
        let whole = ownership(&[]);
        assert_eq!(whole[0], (false, owned(&["docs/TESTING.md"])));
        assert_eq!(whole[2], (true, owned(&["docs/ARCH.md"])));
        assert_eq!(ownership(&["."]), whole);
        assert_eq!(ownership(&["./"]), whole);
        let explicit = ownership(&["./src", "src", "lib/"]);
        assert_eq!(
            explicit[0],
            (true, owned(&["docs/TESTING.md", "src", "lib/"]))
        );
        assert_eq!(
            explicit[1],
            (true, owned(&["docs/debt/02.md", "src", "lib/"]))
        );
        assert_eq!(explicit[2], (true, owned(&["docs/ARCH.md"])));
    }

    #[test]
    fn a_ticket_gives_a_reason_for_each_owned_folder_and_none_for_a_file() {
        let o = PlanOptions {
            scope: vec!["lib/".into(), "src/main.rs".into()],
            ..opts()
        };
        let planned = plan(&workflow(), &o).unwrap();
        let ticket = render_ticket("wf-test", &planned[0]);
        assert!(
            ticket
                .contains("**Own:** `docs/TESTING.md`, `lib/` (workflow --scope), `src/main.rs`\n"),
            "{ticket}"
        );
    }

    fn write_plan(dir: &std::path::Path, wf: &Workflow, o: &PlanOptions) -> std::path::PathBuf {
        let planned = plan(wf, o).unwrap();
        let out = dir.join("plan");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("MAP.md"), render_map("wf-test", &planned)).unwrap();
        for p in &planned {
            std::fs::write(out.join(p.ticket_name()), render_ticket("wf-test", p)).unwrap();
        }
        out.join("MAP.md")
    }

    #[test]
    fn the_rendered_map_and_tickets_pass_the_map_check() {
        let dir = tempfile::tempdir().unwrap();
        let o = PlanOptions {
            include: vec!["04".into()],
            ..opts()
        };
        let map_path = write_plan(dir.path(), &workflow(), &o);
        let (m, problems) = map::check(&map_path, dir.path(), &selector()).unwrap();
        assert_eq!(problems, Vec::new());
        assert_eq!(
            m.spec_ref.as_deref(),
            Some("skills/wf-test/references/workflow.md")
        );
        let first = &m.items[0].task;
        assert_eq!(first.title, "Build safety net");
        assert!(!first.parallel);
        assert_eq!(first.own, vec!["docs/TESTING.md"]);
        assert_eq!(first.fallback.as_deref(), Some("opus"));
        let text = std::fs::read_to_string(&map_path).unwrap();
        assert!(text.contains("| 02 | [Named refactorings](02-named-refactorings.md) | 01 | 2 | operator: Approve the safety net? |"), "{text}");
        assert!(text.contains("01 -> 02 -> 04"), "{text}");
    }

    const TWO_SCOPES: [&str; 3] = [
        "| 01 | First scope pass | general | `opus` | `code-review` | `docs/one.md` | scope | `true` | | | |",
        "| 02 | Second scope pass | general | `sonnet` | `code-review` | `docs/two.md` | scope | `true` | | | |",
        "| 03 | Outside notes | general | `opus` | `code-review` | `notes/three.md` | artifact | `true` | | | |",
    ];

    fn startable_while_01_runs(scope: &[&str]) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let wf = parse(&text_with(HEADER, &TWO_SCOPES)).unwrap();
        let o = PlanOptions {
            scope: scope.iter().map(|s| s.to_string()).collect(),
            ..opts()
        };
        let map_path = write_plan(dir.path(), &wf, &o);
        let m = map::read(&map_path, dir.path(), &selector()).unwrap();
        let items: Vec<(String, tasks::NewTask)> =
            m.items.into_iter().map(|i| (i.key, i.task)).collect();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "wf".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new_run))
            .unwrap();
        let added = store
            .immediate(|tx| tasks::add_many(tx, &run, &items, Actor::Orchestrator))
            .unwrap();
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = 'running' WHERE task_id = ?1",
                [&added[0].task_id],
            )
            .unwrap();
        tasks::startable(store.conn(), &run.run_id)
            .unwrap()
            .into_iter()
            .map(|t| t.title)
            .collect()
    }

    #[test]
    fn two_edits_scope_phases_never_run_at_the_same_time() {
        assert_eq!(startable_while_01_runs(&[]), Vec::<String>::new());
        assert_eq!(startable_while_01_runs(&["."]), Vec::<String>::new());
        assert_eq!(
            startable_while_01_runs(&["src", "./lib/"]),
            vec!["Outside notes"]
        );
    }

    fn states_after(updates: &[(&str, &str, Option<&str>)]) -> Vec<(String, String)> {
        let dir = tempfile::tempdir().unwrap();
        let wf = workflow();
        let o = PlanOptions {
            include: vec!["04".into()],
            ..opts()
        };
        let map_path = write_plan(dir.path(), &wf, &o);
        let m = map::read(&map_path, dir.path(), &selector()).unwrap();
        let items: Vec<(String, tasks::NewTask)> = m
            .items
            .into_iter()
            .take(3)
            .map(|i| (i.key, i.task))
            .collect();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "wf".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir.path(), &new_run))
            .unwrap();
        store
            .immediate(|tx| tasks::add_many(tx, &run, &items, Actor::Orchestrator))
            .unwrap();
        for (title, status, held) in updates {
            store
                .conn()
                .execute(
                    "UPDATE tasks SET status = ?2, held_reason = ?3 WHERE title = ?1",
                    rusqlite::params![title, status, held],
                )
                .unwrap();
        }
        let all = tasks::of_run(store.conn(), &run.run_id).unwrap();
        progress(&plan(&wf, &o).unwrap(), &all)
            .into_iter()
            .map(|p| (p.id, p.state))
            .collect()
    }

    #[test]
    fn progress_names_completed_active_gate_waiting_queued_and_unqueued_phases() {
        let states = states_after(&[
            ("Build safety net", "done", None),
            (
                "Named refactorings",
                "queued",
                Some("gate: Approve the safety net?"),
            ),
            ("Architecture notes", "running", None),
        ]);
        let want = [
            ("01", "completed"),
            ("02", "gate-waiting"),
            ("03", "active"),
            ("04", "unqueued"),
        ];
        assert_eq!(states, want.map(|(a, b)| (a.to_string(), b.to_string())));
        let queued = states_after(&[]);
        assert_eq!(queued[0].1, "queued");
    }

    fn gates_of(planned: &[PlannedPhase]) -> Vec<(&str, Option<&str>)> {
        planned
            .iter()
            .map(|p| (p.phase.id.as_str(), p.phase.gate.as_deref()))
            .collect()
    }

    fn skipping(skip: &[&str], include: &[&str]) -> PlanOptions {
        PlanOptions {
            skip: skip.iter().map(|s| s.to_string()).collect(),
            include: include.iter().map(|s| s.to_string()).collect(),
            ..opts()
        }
    }

    #[test]
    fn plan_moves_the_gate_of_a_skipped_phase_to_each_phase_it_reaches_and_joins_2_gates() {
        let planned = plan(&workflow(), &skipping(&["02"], &["04"])).unwrap();
        assert_eq!(
            gates_of(&planned),
            vec![
                ("01", None),
                ("03", None),
                ("04", Some("Approve the safety net? Proceed with DDD?"))
            ]
        );
    }

    const CHAIN: [&str; 5] = [
        "| 01 | Start | general | `opus` | `code-review` | `docs/one.md` | artifact | `true` | | | |",
        "| 02 | Gated middle | general | `opus` | `code-review` | `docs/two.md` | artifact | `true` | 01 | operator: Approve docs/one.md? | |",
        "| 03 | Reached directly | general | `opus` | `code-review` | `docs/three.md` | artifact | `true` | 02 | | |",
        "| 04 | Reached twice | general | `opus` | `code-review` | `docs/four.md` | artifact | `true` | 02, 03 | | |",
        "| 05 | Optional end | general | `opus` | `code-review` | `docs/five.md` | artifact | `true` | 01 | operator: Ship it? | a release ships |",
    ];

    #[test]
    fn plan_moves_no_gate_past_an_active_phase_that_already_holds_it() {
        let wf = parse(&text_with(HEADER, &CHAIN)).unwrap();
        let planned = plan(&wf, &skipping(&["02"], &[])).unwrap();
        assert_eq!(
            gates_of(&planned),
            vec![
                ("01", None),
                ("03", Some("Approve docs/one.md?")),
                ("04", None)
            ]
        );
        assert_eq!(planned[2].phase.blocked_by, vec!["01", "03"]);
    }

    #[test]
    fn gate_warnings_name_each_gate_that_speaks_of_the_output_of_an_inactive_phase() {
        let wf = parse(&text_with(HEADER, &CHAIN)).unwrap();
        let o = skipping(&["01"], &[]);
        let planned = plan(&wf, &o).unwrap();
        assert_eq!(
            gate_warnings(&wf, &planned),
            vec!["the gate 'Approve docs/one.md?' names docs/one.md, which phase 01 writes, and phase 01 is not in the plan"]
        );
        let full = plan(&wf, &opts()).unwrap();
        assert_eq!(gate_warnings(&wf, &full), Vec::<String>::new());
        let phase_ref = text_with(HEADER, &CHAIN).replace(
            "operator: Approve docs/one.md?",
            "operator: Does phase 01 hold a verdict?",
        );
        let wf = parse(&phase_ref).unwrap();
        let planned = plan(&wf, &o).unwrap();
        assert_eq!(
            gate_warnings(&wf, &planned),
            vec!["the gate 'Does phase 01 hold a verdict?' names phase 01, and phase 01 is not in the plan"]
        );
    }

    #[test]
    fn validate_workflow_refuses_a_gate_that_asks_about_its_own_or_later_output() {
        assert_one(
            &problems_after(
                "operator: Approve the safety net?",
                "operator: Approve docs/debt/02.md?",
            ),
            "phase 02: the gate names docs/debt/02.md, which no phase that it waits for writes; a gate holds a phase before it starts",
        );
        assert_one(
            &problems_after(
                "operator: Approve the safety net?",
                "operator: Does phase 04 pass?",
            ),
            "phase 02: the gate names phase 04, which it does not wait for; a gate holds a phase before it starts",
        );
        assert_eq!(
            problems_after(
                "operator: Approve the safety net?",
                "operator: Approve docs/TESTING.md and phase 01?"
            ),
            Vec::<String>::new()
        );
    }

    fn ancestors(wf: &Workflow, id: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut todo = vec![id.to_string()];
        while let Some(next) = todo.pop() {
            let p = wf.phases.iter().find(|p| p.id == next).unwrap();
            for b in &p.blocked_by {
                if out.insert(b.clone()) {
                    todo.push(b.clone());
                }
            }
        }
        out
    }

    fn held_before(planned: &[PlannedPhase], id: &str) -> String {
        let by_id: BTreeMap<&str, &PlannedPhase> =
            planned.iter().map(|p| (p.phase.id.as_str(), p)).collect();
        let mut held = String::new();
        let mut todo = vec![id];
        let mut seen = BTreeSet::new();
        while let Some(next) = todo.pop() {
            let p = by_id[next];
            held.push_str(p.phase.gate.as_deref().unwrap_or_default());
            held.push('\n');
            todo.extend(
                p.phase
                    .blocked_by
                    .iter()
                    .map(String::as_str)
                    .filter(|b| seen.insert(*b)),
            );
        }
        held
    }

    fn lost_gates(wf: &Workflow, planned: &[PlannedPhase]) -> Vec<String> {
        let mut lost = Vec::new();
        for p in planned {
            let held = held_before(planned, &p.phase.id);
            let mut needed = ancestors(wf, &p.phase.id);
            needed.insert(p.phase.id.clone());
            for a in wf.phases.iter().filter(|a| needed.contains(&a.id)) {
                if let Some(q) = a.gate.as_deref().filter(|q| !held.contains(q)) {
                    lost.push(format!("phase {} lost '{q}' of phase {}", p.phase.id, a.id));
                }
            }
        }
        lost
    }

    fn option_sets(wf: &Workflow) -> Vec<PlanOptions> {
        let optional: Vec<&str> = wf
            .phases
            .iter()
            .filter(|p| p.add_when.is_some())
            .map(|p| p.id.as_str())
            .collect();
        let mut sets = vec![skipping(&[], &[]), skipping(&[], &optional)];
        sets.extend(optional.iter().map(|id| skipping(&[], &[id])));
        for p in &wf.phases {
            sets.push(skipping(&[&p.id], &[]));
            sets.push(skipping(&[&p.id], &optional));
        }
        sets
    }

    #[test]
    fn no_bundled_workflow_plan_loses_a_gate_question() {
        let catalog = SkillCatalog::bundled().unwrap();
        let ids = workflow_ids(&catalog);
        assert!(ids.len() >= 10, "{ids:?}");
        let mut lost = Vec::new();
        for id in &ids {
            let wf = load(&catalog, id).unwrap();
            for o in option_sets(&wf) {
                let planned = plan(&wf, &o).unwrap();
                lost.extend(
                    lost_gates(&wf, &planned)
                        .into_iter()
                        .map(|l| format!("{id} skip {:?} include {:?}: {l}", o.skip, o.include)),
                );
            }
        }
        assert_eq!(lost, Vec::<String>::new());
    }

    #[test]
    fn written_by_plan_knows_the_rendered_map_and_tickets_and_no_other_file() {
        let planned = plan(&workflow(), &opts()).unwrap();
        assert!(written_by_plan(&render_map("wf-test", &planned)));
        assert!(written_by_plan(&render_ticket("wf-test", &planned[0])));
        let hand =
            "# 01: Mine\n\n<!-- horch-ticket: 1 -->\n**Kind:** feature\n\nSpec: `docs/spec.md`.\n";
        assert!(!written_by_plan(hand));
        let quoted = "# Notes\n\nSpec: `skills/wf-test/references/workflow.md` (phase 01).\n";
        assert!(!written_by_plan(quoted));
    }

    #[test]
    fn slug_keeps_letters_and_digits_and_joins_words_with_dashes() {
        assert_eq!(
            slug("Build safety net & debt ledger!"),
            "build-safety-net-debt-ledger"
        );
        assert_eq!(slug("  Phase 2: DDD  "), "phase-2-ddd");
    }
}
