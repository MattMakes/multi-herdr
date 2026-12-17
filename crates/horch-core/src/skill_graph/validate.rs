use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use super::graph::{
    assemble_checked, GraphState, LinkType, Origin, SkillGraph, SkillNode, TeammateNode,
};
use super::loader::{Inputs, SkillSource};
use super::render::one_line;
use super::schema::{
    is_kebab_id, Category, LinkClass, LogicGraph, SkillKind, SourceRef, Step, LOGIC_FILE,
    SCHEMA_VERSION,
};
use super::search::check_word_lists;
use super::search::findability::{Findability, Finder, Verdict};
use super::search::Searcher;
use super::SkillGraphValidationError;
use crate::roster::Roster;
use crate::skills::{reading, workflow};

const WORKFLOW_FILE: &str = "references/workflow.md";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct ValidationProblem {
    pub file: PathBuf,
    pub line: usize,
    pub message: String,
}

impl ValidationProblem {
    pub(crate) fn new(file: &Path, line: usize, message: impl Into<String>) -> ValidationProblem {
        ValidationProblem {
            file: file.to_path_buf(),
            line,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleWarning {
    pub skill: String,
    pub file: PathBuf,
    pub recorded: String,
    pub actual: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LogicWarningKind {
    UnknownSection,
    NeedsConditionalStep,
    UnheldTerm,
    MissingCategory,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct LogicWarning {
    pub file: PathBuf,
    pub line: usize,
    pub kind: LogicWarningKind,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct Targets {
    pub skills: Vec<String>,
    pub teammates: Vec<String>,
    pub require_all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FindabilityOutcome {
    Pass,
    Exempt,
    Problem,
    Warning,
}

impl FindabilityOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            FindabilityOutcome::Pass => "pass",
            FindabilityOutcome::Exempt => "exempt",
            FindabilityOutcome::Problem => "problem",
            FindabilityOutcome::Warning => "warning",
        }
    }

    fn of(item: &Findability) -> FindabilityOutcome {
        match (item.verdict, item.origin) {
            (Verdict::Pass, Origin::Builtin | Origin::User) => FindabilityOutcome::Pass,
            (Verdict::Exempt(_), Origin::Builtin | Origin::User) => FindabilityOutcome::Exempt,
            (Verdict::Miss(_), Origin::Builtin) => FindabilityOutcome::Problem,
            (Verdict::Miss(_), Origin::User) => FindabilityOutcome::Warning,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FindabilityCheck {
    #[serde(flatten)]
    pub item: Findability,
    pub outcome: FindabilityOutcome,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckReport {
    pub problems: Vec<ValidationProblem>,
    pub warnings: Vec<StaleWarning>,
    pub logic_warnings: Vec<LogicWarning>,
    pub findability: Vec<FindabilityCheck>,
}

impl CheckReport {
    pub fn verdict(&self) -> Result<(), SkillGraphValidationError> {
        let problems = self.problems.len()
            + self
                .findability
                .iter()
                .filter(|c| c.outcome == FindabilityOutcome::Problem)
                .count();
        if problems == 0 {
            Ok(())
        } else {
            Err(SkillGraphValidationError::Invalid { problems })
        }
    }
}

pub fn findability(inputs: &Inputs, targets: &Targets) -> Vec<FindabilityCheck> {
    let searcher = Searcher::new(inputs);
    let graph = searcher.graph();
    let (skills, teammates): (Vec<String>, Vec<String>) = if targets.require_all {
        (
            graph.skills.keys().cloned().collect(),
            graph.teammates.keys().cloned().collect(),
        )
    } else {
        (targets.skills.clone(), targets.teammates.clone())
    };
    let mut finder = Finder::new(&searcher);
    let mut found: Vec<Findability> = skills.iter().filter_map(|id| finder.skill(id)).collect();
    found.extend(teammates.iter().filter_map(|name| finder.teammate(name)));
    found
        .into_iter()
        .map(|item| FindabilityCheck {
            outcome: FindabilityOutcome::of(&item),
            item,
        })
        .collect()
}

pub fn check(inputs: &Inputs, targets: &Targets) -> CheckReport {
    let (graph, mut problems) = assemble_checked(inputs);
    let known: BTreeSet<&str> = inputs.skills.iter().map(|s| s.id.as_str()).collect();
    let mut logic_warnings = Vec::new();
    let roster = parsed_roster(inputs);
    for source in &inputs.skills {
        problems.extend(workflow_problems(inputs, &roster, source));
        if let Some(logic) = graph.skills.get(&source.id).and_then(|n| n.logic.as_ref()) {
            let phases = workflow_phase_skills(inputs, &source.id);
            let c = logic_problems(logic, source, &known, &phases);
            problems.extend(c.problems);
            logic_warnings.extend(c.warnings);
        }
    }
    let texts: BTreeMap<&str, &str> = inputs
        .teammates
        .iter()
        .map(|t| (t.name.as_str(), t.text.as_str()))
        .collect();
    for node in graph.teammates.values() {
        let text = texts.get(node.name.as_str()).copied().unwrap_or_default();
        let required = targets.require_all || targets.teammates.contains(&node.name);
        problems.extend(teammate_problems(&graph, node, text, &known, required));
    }
    problems.extend(target_problems(&graph, targets));
    let words = check_word_lists(inputs);
    problems.extend(words.problems);
    logic_warnings.extend(words.warnings);
    let warnings = stale_warnings(&graph, inputs);
    narrow(
        CheckReport {
            problems,
            warnings,
            logic_warnings,
            findability: findability(inputs, targets),
        },
        &graph,
        targets,
    )
}

fn narrow(mut report: CheckReport, graph: &SkillGraph, targets: &Targets) -> CheckReport {
    report.problems.sort();
    report.problems.dedup();
    report.logic_warnings.sort();
    report.logic_warnings.dedup();
    if targets.require_all || (targets.skills.is_empty() && targets.teammates.is_empty()) {
        return report;
    }
    let files: BTreeSet<PathBuf> = targets
        .skills
        .iter()
        .flat_map(|s| {
            let logic = skill_path(graph, s);
            [workflow_path(&logic), logic]
        })
        .chain(targets.teammates.iter().map(|t| teammate_path(graph, t)))
        .collect();
    report.problems.retain(|p| files.contains(&p.file));
    report.warnings.retain(|w| files.contains(&w.file));
    report.logic_warnings.retain(|w| files.contains(&w.file));
    report
}

fn skill_path(graph: &SkillGraph, id: &str) -> PathBuf {
    graph.skills.get(id).map_or_else(
        || Path::new("skills").join(id).join(LOGIC_FILE),
        |n| n.logic_path.clone(),
    )
}

fn workflow_path(logic_path: &Path) -> PathBuf {
    logic_path
        .ancestors()
        .nth(Path::new(LOGIC_FILE).components().count())
        .unwrap_or(Path::new(""))
        .join(WORKFLOW_FILE)
}

fn parsed_roster(inputs: &Inputs) -> Roster {
    let mut roster = Roster::default();
    for source in &inputs.teammates {
        if let Ok(t) = crate::roster::parser::parse_teammate(&source.name, &source.text) {
            roster.teammates.insert(source.name.clone(), t);
        }
    }
    roster
}

fn workflow_problems(
    inputs: &Inputs,
    roster: &Roster,
    source: &SkillSource,
) -> Vec<ValidationProblem> {
    if !source.files.iter().any(|f| f == WORKFLOW_FILE) {
        return Vec::new();
    }
    let path = workflow_path(&source.logic_path);
    let text = match reading::read(&inputs.catalog, &source.id, WORKFLOW_FILE) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => return vec![ValidationProblem::new(&path, 1, format!("{e:#}"))],
    };
    match workflow::parse(&text) {
        Err(e) => vec![ValidationProblem::new(&path, e.line, e.problem)],
        Ok(wf) => workflow::validate_workflow(&wf, roster, &inputs.catalog, &[])
            .into_iter()
            .map(|message| ValidationProblem::new(&path, 1, message))
            .collect(),
    }
}

fn teammate_path(graph: &SkillGraph, name: &str) -> PathBuf {
    graph.teammates.get(name).map_or_else(
        || Path::new("teammates").join(format!("{name}.md")),
        |n| n.path.clone(),
    )
}

fn target_problems(graph: &SkillGraph, targets: &Targets) -> Vec<ValidationProblem> {
    let mut problems = Vec::new();
    for id in &targets.skills {
        match graph.skills.get(id) {
            None => problems.push(ValidationProblem::new(
                &skill_path(graph, id),
                1,
                format!("no skill '{id}' in the catalog"),
            )),
            Some(node) => problems.extend(missing_graph(node)),
        }
    }
    for name in &targets.teammates {
        if !graph.teammates.contains_key(name) {
            problems.push(ValidationProblem::new(
                &teammate_path(graph, name),
                1,
                format!("no teammate '{name}' in the roster"),
            ));
        }
    }
    if targets.require_all {
        problems.extend(graph.skills.values().filter_map(missing_graph));
    }
    problems
}

fn missing_graph(node: &SkillNode) -> Option<ValidationProblem> {
    (node.state == GraphState::Missing).then(|| {
        ValidationProblem::new(
            &node.logic_path,
            1,
            format!("skill '{}' has no {LOGIC_FILE}", node.id),
        )
    })
}

fn stale_warnings(graph: &SkillGraph, inputs: &Inputs) -> Vec<StaleWarning> {
    inputs
        .skills
        .iter()
        .filter_map(|source| {
            let node = graph.skills.get(&source.id)?;
            let logic = node.logic.as_ref()?;
            (node.state == GraphState::Stale).then(|| StaleWarning {
                skill: source.id.clone(),
                file: node.logic_path.clone(),
                recorded: logic.source_digest.clone(),
                actual: source.content_digest.hex(),
            })
        })
        .collect()
}

struct Lines<'a> {
    lines: Vec<&'a str>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        Lines {
            lines: text.lines().collect(),
        }
    }

    fn find(&self, from: usize, matches: impl Fn(&str) -> bool) -> Option<usize> {
        let start = from.saturating_sub(1);
        self.lines
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, line)| matches(line))
            .map(|(i, _)| i + 1)
    }

    fn key(&self, key: &str) -> usize {
        self.find(1, |line| line.starts_with(&format!("{key}:")))
            .unwrap_or(1)
    }

    fn pair(&self, from: usize, key: &str, value: &str) -> usize {
        self.find(from, |line| has_pair(line, key, value))
            .unwrap_or(from.max(1))
    }

    fn word(&self, from: usize, word: &str) -> usize {
        self.find(from, |line| {
            line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .any(|token| token == word)
        })
        .unwrap_or(from.max(1))
    }
}

fn has_pair(line: &str, key: &str, value: &str) -> bool {
    let pattern = format!("{key}: ");
    line.match_indices(&pattern).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let rest = &line[at + pattern.len()..];
        let rest = rest.trim_start_matches(['"', '\'']);
        matches!(before, None | Some(' ' | '{' | ',' | '-'))
            && rest.strip_prefix(value).is_some_and(|tail| {
                matches!(
                    tail.chars().next(),
                    None | Some(',' | '}' | ' ' | '"' | '\'')
                )
            })
    })
}

const CONDITIONAL_WORDS: [&str; 6] = ["if", "only", "unless", "except", "whenever", "optionally"];

struct LogicCheck<'a> {
    source: &'a SkillSource,
    lines: Lines<'a>,
    headings: BTreeMap<&'a str, BTreeSet<String>>,
    problems: Vec<ValidationProblem>,
    warnings: Vec<LogicWarning>,
}

impl LogicCheck<'_> {
    fn push(&mut self, line: usize, message: String) {
        self.problems.push(ValidationProblem::new(
            &self.source.logic_path,
            line,
            message,
        ));
    }

    fn warn(&mut self, line: usize, kind: LogicWarningKind, message: String) {
        self.warnings.push(LogicWarning {
            file: self.source.logic_path.clone(),
            line,
            kind,
            message,
        });
    }

    fn source_ref(&mut self, from: usize, owner: &str, source: &SourceRef) {
        let file = source.file.as_str();
        let rel = Path::new(file);
        let message = if rel.is_absolute()
            || rel
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            format!("source file '{file}' is outside the skill directory")
        } else if crate::skills::catalog::is_graph_path(file) {
            format!("source file '{file}' points into graph/; point to the skill text")
        } else if !self.source.files.iter().any(|f| f == file) {
            format!(
                "source file '{file}' does not exist in skill '{}'",
                self.source.id
            )
        } else {
            self.sections(from, owner, source);
            return;
        };
        let line = self.lines.pair(from, "file", file);
        self.push(line, message);
    }

    fn sections(&mut self, from: usize, owner: &str, source: &SourceRef) {
        let file = source.file.as_str();
        let Some(known) = self.headings.get(file) else {
            return;
        };
        let missing: Vec<&String> = source
            .sections()
            .iter()
            .filter(|name| !known.contains(&heading_key(name)))
            .collect();
        let line = self.lines.pair(from, "file", file);
        for name in missing {
            self.warn(
                line,
                LogicWarningKind::UnknownSection,
                format!("{owner} cites section '{name}', which is not a heading of {file}"),
            );
        }
    }
}

fn heading_key(text: &str) -> String {
    text.to_lowercase()
        .replace(['`', '*', ':'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn heading_keys(source: &SkillSource) -> BTreeMap<&str, BTreeSet<String>> {
    source
        .headings
        .iter()
        .map(|(file, headings)| {
            (
                file.as_str(),
                headings.iter().map(|h| heading_key(h)).collect(),
            )
        })
        .collect()
}

fn logic_problems<'a>(
    logic: &LogicGraph,
    source: &'a SkillSource,
    known: &BTreeSet<&str>,
    phases: &BTreeSet<String>,
) -> LogicCheck<'a> {
    let text = source.logic_text.as_deref().unwrap_or_default();
    let mut c = LogicCheck {
        source,
        lines: Lines::new(text),
        headings: heading_keys(source),
        problems: Vec::new(),
        warnings: Vec::new(),
    };
    header_problems(&mut c, logic, known);
    phase_gating_problems(&mut c, logic, phases);
    for trigger in &logic.triggers {
        c.source_ref(1, &format!("trigger '{}'", trigger.phrase), &trigger.source);
    }
    let lines = part_problems(&mut c, logic);
    cycle_problems(&mut c, logic, &lines);
    conditional_need_warnings(&mut c, logic, &lines);
    c
}

fn workflow_phase_skills(inputs: &Inputs, id: &str) -> BTreeSet<String> {
    reading::read(&inputs.catalog, id, WORKFLOW_FILE)
        .map(|bytes| phase_skills(&String::from_utf8_lossy(&bytes)))
        .unwrap_or_default()
}

fn phase_rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    let mut in_phases = false;
    text.lines().filter_map(move |line| {
        if let Some(heading) = line.strip_prefix("## ") {
            in_phases = heading.trim() == "Phases";
        }
        let row = line.trim();
        (in_phases && row.starts_with('|'))
            .then(|| row.trim_matches('|').split('|').map(str::trim).collect())
    })
}

fn phase_skills(text: &str) -> BTreeSet<String> {
    let mut rows = phase_rows(text);
    let Some(column) = rows
        .next()
        .and_then(|header| header.iter().position(|c| *c == "Skills"))
    else {
        return BTreeSet::new();
    };
    rows.filter_map(|row| row.get(column).copied())
        .flat_map(|cell| cell.split('`').skip(1).step_by(2))
        .map(str::to_owned)
        .collect()
}

fn phase_gating_problems(c: &mut LogicCheck, logic: &LogicGraph, phases: &BTreeSet<String>) {
    let gating = logic
        .skill_links
        .iter()
        .filter(|e| e.class == Some(LinkClass::Gating) && phases.contains(&e.target));
    for edge in gating {
        let line = c.lines.pair(1, "target", &edge.target);
        c.push(
            line,
            format!(
                "skill_links edge to '{}' is class: gating, but '{}' is a phase skill of {WORKFLOW_FILE}; a workflow stages its phase skills per phase, so use class: informational",
                edge.target, edge.target
            ),
        );
    }
}

fn is_conditional(when: &str) -> bool {
    when.split(|c: char| !c.is_alphanumeric())
        .any(|word| CONDITIONAL_WORDS.contains(&word.to_lowercase().as_str()))
}

fn conditional_need_warnings(
    c: &mut LogicCheck,
    logic: &LogicGraph,
    lines: &BTreeMap<String, usize>,
) {
    let steps: BTreeMap<&str, &Step> = logic.steps().map(|s| (s.id.as_str(), s)).collect();
    for step in logic.steps().filter(|s| !s.optional) {
        let line = lines.get(&step.id).copied().unwrap_or(1);
        for need in &step.needs {
            let Some(needed) = steps.get(need.as_str()) else {
                continue;
            };
            if needed.optional || !is_conditional(&needed.when) {
                continue;
            }
            c.warn(
                line,
                LogicWarningKind::NeedsConditionalStep,
                format!(
                    "required step '{}' needs step '{need}', which runs only when '{}'; make 1 of them optional or remove the need",
                    step.id,
                    one_line(&needed.when)
                ),
            );
        }
    }
}

fn header_problems(c: &mut LogicCheck, logic: &LogicGraph, known: &BTreeSet<&str>) {
    if logic.schema_version != SCHEMA_VERSION {
        let line = c.lines.key("schema_version");
        c.push(
            line,
            format!(
                "schema_version {} is not supported; use {SCHEMA_VERSION}",
                logic.schema_version
            ),
        );
    }
    if logic.skill != c.source.id {
        let line = c.lines.key("skill");
        let message = format!(
            "skill is '{}' but the folder is '{}'",
            logic.skill, c.source.id
        );
        c.push(line, message);
    }
    if logic.triggers.is_empty() {
        let line = c.lines.key("triggers");
        c.push(line, "triggers names no entry trigger".into());
    }
    for edge in &logic.skill_links {
        if !known.contains(edge.target.as_str()) {
            let line = c.lines.pair(1, "target", &edge.target);
            c.push(
                line,
                format!(
                    "skill_links target '{}' is not a catalog skill",
                    edge.target
                ),
            );
        }
    }
    kind_problems(c, logic);
    category_problem(c, logic);
}

fn category_problem(c: &mut LogicCheck, logic: &LogicGraph) {
    if logic.category.is_some() {
        return;
    }
    let words: Vec<&str> = Category::ALL.iter().map(|k| k.as_str()).collect();
    let id = &c.source.id;
    match c.source.origin {
        Origin::Builtin => c.push(
            1,
            format!(
                "skill '{id}' has no category; a bundled skill needs 1 of: {}",
                words.join(", ")
            ),
        ),
        Origin::User => c.warn(
            1,
            LogicWarningKind::MissingCategory,
            format!(
                "skill '{id}' has no category, so it reads as general; add category: with 1 of: {}",
                words.join(", ")
            ),
        ),
    }
}

fn kind_problems(c: &mut LogicCheck, logic: &LogicGraph) {
    let message = match logic.kind {
        SkillKind::Procedure | SkillKind::Workflow if logic.scenes.is_empty() => {
            "a procedure or workflow skill needs at least 1 scene in scenes"
        }
        SkillKind::Procedure | SkillKind::Workflow => return,
        SkillKind::Reference if logic.scenes.is_empty() && logic.topics.is_empty() => {
            "a reference skill needs at least 1 entry in scenes or topics"
        }
        SkillKind::Reference => return,
    };
    let line = c.lines.key("kind");
    c.push(line, message.into());
}

fn part_problems(c: &mut LogicCheck, logic: &LogicGraph) -> BTreeMap<String, usize> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut cursor = 1;
    for scene in &logic.scenes {
        cursor = c.lines.pair(cursor, "id", &scene.id);
        if scene.steps.is_empty() {
            c.push(cursor, format!("scene '{}' has no steps", scene.id));
        }
        for step in &scene.steps {
            cursor = part_id(c, &mut seen, cursor, &step.id);
            c.source_ref(cursor, &format!("step '{}'", step.id), &step.source);
        }
    }
    for topic in &logic.topics {
        cursor = part_id(c, &mut seen, cursor, &topic.id);
        c.source_ref(cursor, &format!("topic '{}'", topic.id), &topic.source);
    }
    needs_problems(c, logic, &seen);
    seen
}

fn part_id(c: &mut LogicCheck, seen: &mut BTreeMap<String, usize>, from: usize, id: &str) -> usize {
    let line = c.lines.pair(from + 1, "id", id);
    if !is_kebab_id(id) {
        c.push(line, format!("id '{id}' is not lowercase kebab-case"));
    }
    if seen.contains_key(id) {
        c.push(line, format!("id '{id}' is used twice in this skill"));
    } else {
        seen.insert(id.to_owned(), line);
    }
    line
}

fn needs_problems(c: &mut LogicCheck, logic: &LogicGraph, seen: &BTreeMap<String, usize>) {
    for step in logic.steps() {
        let from = seen.get(&step.id).copied().unwrap_or(1);
        for need in step.needs.iter().filter(|n| !seen.contains_key(*n)) {
            let line = c.lines.word(from, need);
            c.push(
                line,
                format!(
                    "step '{}' needs '{need}', which is not a step of this skill",
                    step.id
                ),
            );
        }
    }
}

fn cycle_problems(c: &mut LogicCheck, logic: &LogicGraph, lines: &BTreeMap<String, usize>) {
    let mut needs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for step in logic.steps() {
        needs
            .entry(step.id.as_str())
            .or_insert_with(|| step.needs.iter().map(String::as_str).collect());
    }
    let mut done = BTreeSet::new();
    for step in logic.steps() {
        let mut path = Vec::new();
        if let Some(cycle) = find_cycle(step.id.as_str(), &needs, &mut path, &mut done) {
            let line = lines.get(cycle[0]).copied().unwrap_or(1);
            c.push(line, format!("needs form a cycle: {}", cycle.join(" -> ")));
        }
    }
}

fn find_cycle<'a>(
    step: &'a str,
    needs: &BTreeMap<&'a str, Vec<&'a str>>,
    path: &mut Vec<&'a str>,
    done: &mut BTreeSet<&'a str>,
) -> Option<Vec<&'a str>> {
    if let Some(at) = path.iter().position(|s| *s == step) {
        let mut cycle = path[at..].to_vec();
        cycle.push(step);
        return Some(cycle);
    }
    if !done.insert(step) {
        return None;
    }
    path.push(step);
    let found = needs
        .get(step)
        .into_iter()
        .flatten()
        .find_map(|next| find_cycle(next, needs, path, done));
    path.pop();
    found
}

fn teammate_problems(
    graph: &SkillGraph,
    node: &TeammateNode,
    text: &str,
    known: &BTreeSet<&str>,
    required: bool,
) -> Vec<ValidationProblem> {
    let lines = Lines::new(text);
    let section = lines.find(1, |l| l.starts_with("skill_links:"));
    let activated: BTreeSet<&str> = graph
        .links_of(&node.name)
        .filter(|l| !matches!(l.link_type, LinkType::BodyRef | LinkType::Blocks))
        .map(|l| l.skill.as_str())
        .collect();
    let mut problems = Vec::new();
    for (skill, spec) in &node.skill_links {
        let line = lines
            .find(section.unwrap_or(1), |l| {
                l.trim_start().starts_with(&format!("{skill}:"))
            })
            .unwrap_or(1);
        let mut push =
            |message: String| problems.push(ValidationProblem::new(&node.path, line, message));
        if !known.contains(skill.as_str()) {
            push(format!(
                "skill_links names '{skill}', which is not a catalog skill"
            ));
            continue;
        }
        if spec.when.is_empty() {
            push(format!("skill_links '{skill}' has no when predicate"));
        }
        if spec.body_source.is_none() && !activated.contains(skill.as_str()) {
            push(format!(
                "skill_links '{skill}' is not activated by skills, available_skills, phase, \
                 skills_when or disabled_skills; add body_source"
            ));
        }
    }
    if required || !node.skill_links.is_empty() {
        let line = section.unwrap_or_else(|| lines.key("name"));
        for skill in activated
            .iter()
            .filter(|s| !node.skill_links.contains_key(**s))
        {
            problems.push(ValidationProblem::new(
                &node.path,
                line,
                format!("skill '{skill}' is activated but has no skill_links entry"),
            ));
        }
    }
    problems
}
