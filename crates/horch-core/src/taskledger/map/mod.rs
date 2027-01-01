pub mod own;
pub mod report;
pub mod runs_on;
mod strict_fields;
pub mod team_fields;
pub mod workflow_fields;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use horch_marketplace::yaml;

use self::report::ParallelismReport;
use self::runs_on::RunsOn;
use self::workflow_fields::LoopSpec;
use super::contention::git_history::GodFileHistory;
use super::contention::god_files::GodFileJudgement;
use super::contention::grouping::{WorktreeGroupJudgement, WorktreeOverride};
use super::git::Git;
use super::model::{ReviewMode, SearchHitClass, TaskKind, WorkKind, WorktreeMode, MAX_TASK_SKILLS};
use super::runs::Run;
use super::searches::NewHit;
use super::tasks::NewTask;
use crate::roster::{offered_in, Phase, ProjectFacts, Roster, Teammate};
use crate::routing::eligible::trains_on_input;
use crate::routing::runs_on::ThisComputer;
use crate::skill_graph::schema::{LogicGraph, LOGIC_FILE};
use crate::skill_graph::search::{SearchRequest, SearchResponse, Searcher};
use crate::skill_graph::{Category, Inputs, SkillsFrom, TeammatesFrom};
use crate::skills::{reading, SkillCatalog};

pub const PRIVATE: &str = "Private:";
pub const AUTO_PERSONA_ENABLED: bool = false;
const SHORTLIST_LEN: usize = 3;
pub(crate) const GENERIC_LADDER: [&str; 3] = ["sonnet", "codex-luna", "opus"];

#[derive(Debug, Clone)]
pub struct MapItem {
    pub key: String,
    pub row_key: String,
    pub task: NewTask,
    pub category_defaulted: bool,
    pub shortlist: Shortlist,
    pub worktree_override: Option<WorktreeOverride>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub name: String,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shortlist {
    pub category: Category,
    pub unlabelled_hint: Option<String>,
    pub persona: Option<String>,
    pub outside: bool,
    pub picks: Vec<Pick>,
    pub generic: Option<String>,
    pub hits: Vec<NewHit>,
}

impl Shortlist {
    pub fn candidates(&self) -> String {
        let picks: Vec<String> = self
            .picks
            .iter()
            .map(|p| format!("{} ({:.1})", p.name, p.score))
            .collect();
        let picks = if picks.is_empty() {
            "none".to_string()
        } else {
            picks.join(", ")
        };
        let generic = self.generic.as_deref().unwrap_or("none");
        format!("shortlist: {picks} | generic: {generic}")
    }

    pub fn line(&self, key: &str) -> String {
        let warn = self
            .unlabelled_hint
            .as_deref()
            .map(|hint| format!("WARN: no **Category:** or **Skills:** (hint: {hint}) | "))
            .unwrap_or_default();
        let outside = if self.outside {
            format!(" (outside category {})", self.category.as_str())
        } else {
            String::new()
        };
        format!(
            "{key} [{}] {warn}persona: {}{outside} | {}",
            self.category.as_str(),
            self.persona.as_deref().unwrap_or("none"),
            self.candidates()
        )
    }

    pub fn outside_notice(&self) -> Option<String> {
        let persona = self.persona.as_deref().filter(|_| self.outside)?;
        Some(format!(
            "persona {persona} is outside category {}",
            self.category.as_str()
        ))
    }
}

pub fn auto_persona(list: &Shortlist, enabled: bool) -> Option<(String, Option<String>)> {
    if !enabled {
        return None;
    }
    let top = list.picks.first()?;
    Some((top.name.clone(), list.generic.clone()))
}

pub struct TicketView<'a> {
    pub text: &'a str,
    pub category: Option<Category>,
    pub skills: &'a [String],
    pub kind: Option<WorkKind>,
    pub primary: Option<&'a str>,
}

pub struct Selector {
    catalog: SkillCatalog,
    roster: Roster,
    searcher: Searcher,
    project: Option<ProjectFacts>,
    computer: ThisComputer,
}

fn kind_phases(kind: WorkKind) -> &'static [Phase] {
    match kind {
        WorkKind::Feature | WorkKind::Refactor | WorkKind::Docs => &[Phase::Implementation],
        WorkKind::Quality | WorkKind::Security => &[Phase::Implementation, Phase::Validation],
        WorkKind::Report => &[Phase::Research, Phase::Plan],
    }
}

fn fits_phase(t: &Teammate, kind: Option<WorkKind>) -> bool {
    match (t.phase, kind) {
        (Some(phase), Some(kind)) => kind_phases(kind).contains(&phase),
        _ => true,
    }
}

fn is_outside(t: &Teammate, category: Category) -> bool {
    !t.generic && category != Category::General && !t.categories.contains(&category)
}

fn shortlist_hits(found: &SearchResponse, picks: &[Pick], generic: Option<&str>) -> Vec<NewHit> {
    let picked = picks
        .iter()
        .filter_map(|pick| found.teammates.iter().find(|hit| hit.name == pick.name))
        .map(NewHit::from);
    let fallback = generic.map(|name| NewHit {
        result_id: name.to_string(),
        score: found
            .fallbacks
            .iter()
            .find(|hit| hit.name == name)
            .map_or(0.0, |hit| hit.score),
        hit_class: Some(SearchHitClass::Fallback),
        in_start_together: false,
    });
    picked.chain(fallback).collect()
}

impl Selector {
    pub fn new(
        catalog: SkillCatalog,
        roster: Roster,
        project: Option<ProjectFacts>,
        computer: ThisComputer,
    ) -> Result<Selector> {
        let inputs = Inputs::load(
            SkillsFrom::Catalog(&catalog),
            TeammatesFrom::Roster(&roster),
        )?;
        let searcher = Searcher::new(&inputs);
        Ok(Selector {
            catalog,
            roster,
            searcher,
            project,
            computer,
        })
    }

    pub fn catalog(&self) -> &SkillCatalog {
        &self.catalog
    }

    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    fn search(&self, text: &str) -> SearchResponse {
        let mut request = SearchRequest::new(text);
        request.project = self.project.clone();
        request.eligibility = true;
        request.skill_limit = 1;
        request.teammate_limit = usize::MAX;
        self.searcher.search(&request).unwrap_or_default()
    }

    fn picks(
        &self,
        found: &SearchResponse,
        category: Category,
        kind: Option<WorkKind>,
    ) -> Vec<Pick> {
        let mut picks: Vec<Pick> = found
            .teammates
            .iter()
            .filter(|hit| hit.score > 0.0)
            .filter(|hit| {
                self.roster
                    .get(&hit.name)
                    .is_some_and(|t| t.categories.contains(&category) && fits_phase(t, kind))
            })
            .map(|hit| Pick {
                name: hit.name.clone(),
                score: hit.score,
            })
            .collect();
        picks.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.name.cmp(&b.name))
        });
        picks.truncate(SHORTLIST_LEN);
        picks
    }

    fn generic(&self, kind: Option<WorkKind>) -> Option<String> {
        GENERIC_LADDER
            .iter()
            .filter_map(|name| self.roster.get(name))
            .find(|t| {
                t.generic
                    && offered_in(t, self.project.as_ref())
                    && !trains_on_input(t)
                    && fits_phase(t, kind)
            })
            .map(|t| t.name.clone())
    }

    fn hint(&self, found: &SearchResponse) -> String {
        found
            .skills
            .first()
            .and_then(|hit| skill_category(&self.catalog, &hit.id))
            .map_or("none", Category::as_str)
            .to_string()
    }

    pub fn shortlist(&self, ticket: &TicketView) -> Shortlist {
        let category = resolve_category(ticket.category, ticket.skills, &self.catalog).0;
        let found = self.search(ticket.text);
        let unlabelled = ticket.category.is_none() && ticket.skills.is_empty();
        let picks = self.picks(&found, category, ticket.kind);
        let generic = self.generic(ticket.kind);
        Shortlist {
            category,
            unlabelled_hint: unlabelled.then(|| self.hint(&found)),
            persona: ticket.primary.map(str::to_string),
            outside: ticket
                .primary
                .and_then(|p| self.roster.get(p))
                .is_some_and(|t| is_outside(t, category)),
            hits: shortlist_hits(&found, &picks, generic.as_deref()),
            picks,
            generic,
        }
    }

    pub fn persona_problems(
        &self,
        key: &str,
        primary: Option<&str>,
        fallback: Option<&str>,
    ) -> Vec<String> {
        [("primary", primary), ("fallback", fallback)]
            .into_iter()
            .filter_map(|(role, name)| Some((role, name?)))
            .filter(|(_, name)| self.roster.get(name).is_none())
            .map(|(role, name)| {
                format!(
                    "ticket {key} names the {role} persona '{name}', which is not in the roster; list the teammates with horch teammates"
                )
            })
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct Map {
    pub spec_ref: Option<String>,
    pub private: Option<PrivateFiles>,
    pub items: Vec<MapItem>,
    pub god_file_judgements: BTreeMap<String, GodFileJudgement>,
    pub worktree_group_judgements: BTreeMap<String, WorktreeGroupJudgement>,
    pub unread_worktree_group_notes: Vec<String>,
}

impl Map {
    pub fn push_problem(&self, run: &Run, git: &Git, project: &Path) -> Result<Option<Problem>> {
        let (Some(private), Some(remote), Some(branch)) =
            (&self.private, &run.remote, &run.run_branch)
        else {
            return Ok(None);
        };
        for file in &private.files {
            if !is_ignored_on(git, project, branch, file)? {
                return Ok(Some(private.problem(format!(
                    "the files of this map must stay out of the remote, but git does not ignore {file} on {branch}, and run {} pushes that branch to {remote} each time a task lands. \
                     Make a run that stays local with horch ledger run new <slug> --no-push and queue the map with --run <slug>, or plan the workflow again with --answer private=no",
                    run.slug
                ))));
            }
        }
        Ok(None)
    }
}

fn is_ignored_on(git: &Git, project: &Path, branch: &str, file: &str) -> Result<bool> {
    if !git
        .try_run(project, &["check-ignore", "-q", "--", file])?
        .ok
    {
        return Ok(false);
    }
    let rule = git.run(project, &["check-ignore", "-v", "--", file])?;
    let mut parts = rule.splitn(3, ':');
    let source = Path::new(parts.next().unwrap_or_default());
    if source.is_absolute() || !source.ends_with(".gitignore") {
        return Ok(true);
    }
    let pattern = parts.nth(1).and_then(|rest| rest.rsplit_once('\t'));
    let committed = git.try_run(
        project,
        &["show", &format!("{branch}:{}", source.display())],
    )?;
    Ok(committed.ok
        && pattern.is_some_and(|(pattern, _)| {
            committed
                .stdout
                .lines()
                .any(|line| line.trim_end() == pattern)
        }))
}

#[derive(Debug, Clone)]
pub struct PrivateFiles {
    map_file: String,
    line: usize,
    files: Vec<String>,
}

impl PrivateFiles {
    fn problem(&self, problem: String) -> Problem {
        Problem {
            file: self.map_file.clone(),
            line: self.line,
            problem,
        }
    }
}

pub(crate) fn cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.starts_with('|') {
        return None;
    }
    let inner = t.trim_start_matches('|').trim_end_matches('|');
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

pub(crate) fn is_rule(cells: &[String]) -> bool {
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

pub fn links(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find("](") else { break };
        let text = &after[..close];
        let tail = &after[close + 2..];
        let Some(end) = tail.find(')') else { break };
        out.push((text.to_string(), tail[..end].to_string()));
        rest = &tail[end + 1..];
    }
    out
}

pub(crate) fn plain(s: &str) -> String {
    let mut out = s.to_string();
    for (text, target) in links(s) {
        out = out.replace(&format!("[{text}]({target})"), &text);
    }
    out.replace('`', "").trim().to_string()
}

fn norm(key: &str) -> String {
    let k = key.trim().trim_start_matches('#');
    match k.parse::<u64>() {
        Ok(n) => n.to_string(),
        Err(_) => k.to_string(),
    }
}

fn strip_parens(text: &str) -> String {
    let mut cleaned = String::new();
    let mut depth = 0;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned
}

fn task_ref(tok: &str) -> Option<Vec<String>> {
    let t = tok.strip_prefix("T-").or(tok.strip_prefix("t-"))?;
    Some(if t.parse::<u64>().is_ok() {
        vec![format!("T-{t}")]
    } else {
        Vec::new()
    })
}

fn keyed(n: impl std::fmt::Display, hash: bool) -> String {
    if hash {
        format!("#{n}")
    } else {
        n.to_string()
    }
}

fn number_range(tok: &str, hash: bool) -> Option<Vec<String>> {
    let (a, b) = tok.split_once('-')?;
    let a = a.trim_start_matches('#').parse::<u64>().ok()?;
    let b = b.trim_start_matches('#').parse::<u64>().ok()?;
    if a > b || b - a >= 1000 {
        return None;
    }
    Some((a..=b).map(|n| keyed(n, hash)).collect())
}

fn plain_number(tok: &str, hash: bool) -> Option<Vec<String>> {
    let digits = tok.trim_start_matches('#');
    digits.parse::<u64>().ok()?;
    Some(vec![keyed(digits, hash)])
}

fn expand_token(tok: &str) -> Vec<String> {
    let hash = tok.starts_with('#');
    task_ref(tok)
        .or_else(|| number_range(tok, hash))
        .or_else(|| plain_number(tok, hash))
        .unwrap_or_default()
}

fn blocker_tokens(cell: &str) -> Vec<String> {
    strip_parens(&plain(cell))
        .split([',', ';', ' '])
        .map(str::trim)
        .flat_map(expand_token)
        .collect()
}

fn ticked_after(line: &str, word: &str) -> Option<String> {
    let lower = line.to_lowercase();
    let at = lower.find(word)?;
    let rest = &line[at + word.len()..];
    let open = rest.find('`')?;
    let rest = &rest[open + 1..];
    let close = rest.find('`')?;
    Some(rest[..close].trim().to_string()).filter(|s| !s.is_empty())
}

fn ticked_list(line: &str) -> Vec<String> {
    let rest = line.split_once(":**").map(|(_, r)| r).unwrap_or(line);
    let mut out = Vec::new();
    let mut parts = rest.split('`');
    parts.next();
    while let Some(item) = parts.next() {
        if !item.trim().is_empty() {
            out.push(item.trim().to_string());
        }
        parts.next();
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct TicketFacts {
    pub title: Option<String>,
    pub primary: Option<String>,
    pub fallback: Option<String>,
    pub parallel: Option<bool>,
    pub check: Option<String>,
    pub own: Vec<String>,
    pub breaks_down: Vec<String>,
    pub worktree_override: Option<WorktreeOverride>,
    pub no_touch: Vec<String>,
    pub version: Option<String>,
    pub kind: Option<WorkKind>,
    pub category: Option<Category>,
    pub review: Option<ReviewMode>,
    pub check_none: bool,
    pub skills: Vec<String>,
    pub workflow_phase: Option<String>,
    pub reviewers: Vec<String>,
    pub fan_out: Option<String>,
    pub team: Vec<String>,
    pub review_loop: Option<LoopSpec>,
    pub runs_on: RunsOn,
}

impl TicketFacts {
    pub fn review_mode(&self) -> Option<ReviewMode> {
        self.review.or(self.kind.map(default_review))
    }
}

pub const TICKET_VERSION: &str = "1";

pub fn default_review(kind: WorkKind) -> ReviewMode {
    match kind {
        WorkKind::Feature | WorkKind::Docs | WorkKind::Report => ReviewMode::NoReview,
        WorkKind::Quality | WorkKind::Refactor | WorkKind::Security => ReviewMode::Full,
    }
}

fn version_of(line: &str) -> Option<String> {
    let inner = line.trim().strip_prefix("<!--")?.strip_suffix("-->")?;
    let v = inner.trim().strip_prefix("horch-ticket:")?.trim();
    Some(v.to_string())
}

fn field_word<'a>(lower: &'a str, prefix: &str) -> &'a str {
    lower[prefix.len()..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches('`')
}

fn ticket_title(h: &str) -> String {
    let h = h.trim();
    match h.split_once(':') {
        Some((num, rest)) if num.trim().chars().all(|c| c.is_ascii_digit()) => rest.trim(),
        _ => h,
    }
    .to_string()
}

fn parse_parallel(v: &str) -> Option<bool> {
    if v.starts_with("yes") || v.starts_with("true") {
        Some(true)
    } else if v.starts_with("no") || v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

type ListField = (&'static str, fn(&mut TicketFacts) -> &mut Vec<String>);
const LIST_FIELDS: [ListField; 2] = [
    ("**skills:**", |f| &mut f.skills),
    ("**do not touch:**", |f| &mut f.no_touch),
];

pub fn ticket_facts(text: &str) -> TicketFacts {
    let mut f = TicketFacts::default();
    for line in text.lines() {
        let l = line.trim();
        if f.title.is_none() {
            f.title = l.strip_prefix("# ").map(ticket_title);
        }
        if f.version.is_none() {
            f.version = version_of(l);
        }
        let lower = l.to_lowercase();
        if lower.contains("**persona:**") {
            f.primary = ticked_after(l, "primary");
            f.fallback = ticked_after(l, "fallback");
        }
        if let Some(at) = lower.find("**parallel:**") {
            f.parallel = parse_parallel(lower[at + "**parallel:**".len()..].trim_start());
        }
        if lower.starts_with("**kind:**") {
            f.kind = WorkKind::parse(field_word(&lower, "**kind:**")).ok();
        }
        if lower.starts_with(CATEGORY_PREFIX) {
            f.category = Category::parse(field_word(&lower, CATEGORY_PREFIX)).ok();
        }
        if lower.starts_with("**review:**") {
            f.review = ReviewMode::parse(field_word(&lower, "**review:**")).ok();
        }
        if lower.starts_with("**check:**") {
            f.check = ticked_after(l, "**check:**");
            f.check_none = f.check.is_none() && field_word(&lower, "**check:**") == "none";
        }
        for (prefix, field) in LIST_FIELDS {
            if lower.starts_with(prefix) {
                *field(&mut f) = ticked_list(l);
            }
        }
        read_own_fields(&mut f, l, &lower);
    }
    workflow_fields::read(&mut f, text);
    if team_fields::has_no_teammate(text) {
        f.primary = Some(team_fields::NO_TEAMMATE.to_string());
    }
    f.runs_on = runs_on::read(text);
    f
}

fn read_own_fields(f: &mut TicketFacts, line: &str, lower: &str) {
    if lower.starts_with("**own:**") {
        f.own = own::parse_own_line(line)
            .unwrap_or_default()
            .into_iter()
            .map(|entry| entry.path)
            .collect();
    }
    if lower.starts_with("**breaks down:**") {
        f.breaks_down = own::parse_breaks_down_line(line).unwrap_or_default();
    }
    if lower.starts_with("**worktree:**") {
        f.worktree_override = own::parse_worktree_line(line).ok();
    }
}

const FIELDS: [&str; 19] = [
    "Persona",
    runs_on::NAME,
    "Kind",
    "Category",
    "Review",
    "Check",
    "Skills",
    "Own",
    "Breaks down",
    "Worktree",
    "Do not touch",
    "Phase",
    "Reviewers",
    "Orchestrator",
    "Fan-out",
    "Team",
    team_fields::MEMBER,
    "Teamwork",
    "Loop",
];
const PERSONA: usize = 0;
const KIND: usize = 2;
const OWN: usize = 7;
const CATEGORY_PREFIX: &str = "**category:**";

fn category_problem(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    Category::parse(field_word(&lower, CATEGORY_PREFIX))
        .err()
        .map(|e| e.to_string())
}

fn category_line_problem(text: &str) -> Option<(usize, String)> {
    text.lines()
        .enumerate()
        .find(|(_, l)| l.trim().to_lowercase().starts_with(CATEGORY_PREFIX))
        .and_then(|(i, l)| category_problem(l.trim()).map(|p| (i + 1, p)))
}

pub fn derive_category(named: &[Option<Category>]) -> Option<Category> {
    let known: Vec<Category> = named.iter().flatten().copied().collect();
    let first = *known.first()?;
    let mut counts: BTreeMap<Category, usize> = BTreeMap::new();
    for c in &known {
        *counts.entry(*c).or_default() += 1;
    }
    let majority = counts
        .into_iter()
        .find(|&(_, n)| n * 2 > known.len())
        .map(|(c, _)| c);
    Some(majority.unwrap_or(first))
}

pub fn skill_category(catalog: &SkillCatalog, id: &str) -> Option<Category> {
    Some(skill_logic(catalog, id)?.category())
}

pub fn skill_logic(catalog: &SkillCatalog, id: &str) -> Option<LogicGraph> {
    let bytes = reading::read(catalog, id, LOGIC_FILE).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    yaml::from_str(&text).ok()
}

fn resolve_category(
    category: Option<Category>,
    skills: &[String],
    catalog: &SkillCatalog,
) -> (Category, bool) {
    if let Some(c) = category {
        return (c, false);
    }
    let named: Vec<Option<Category>> = skills
        .iter()
        .map(|id| skill_category(catalog, id))
        .collect();
    match derive_category(&named) {
        Some(c) => (c, false),
        None => (Category::General, true),
    }
}

fn field_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("**")?;
    let at = rest.find(":**")?;
    Some(&rest[..at]).filter(|n| !n.contains('*'))
}

fn not_one_of(what: &str, word: &str, all: &[&str]) -> String {
    format!("{what} '{word}' is not one of: {}", all.join(", "))
}

pub fn skills_problem(ids: &[String], catalog: &SkillCatalog) -> Option<String> {
    if ids.len() > MAX_TASK_SKILLS {
        return Some(format!(
            "Skills names {} skills; a ticket names at most {MAX_TASK_SKILLS}",
            ids.len()
        ));
    }
    let unknown = ids.iter().find(|id| catalog.lookup(id).is_none())?;
    Some(format!(
        "Skills names '{unknown}', which is not in the skill catalog; list skills with horch skills"
    ))
}

fn skills_field_problem(line: &str, catalog: &SkillCatalog) -> Option<String> {
    let ids = ticked_list(line);
    if ids.is_empty() {
        return Some("Skills names no backticked skill id".into());
    }
    skills_problem(&ids, catalog)
}

fn field_problem(idx: usize, line: &str, catalog: &SkillCatalog) -> Option<String> {
    let lower = line.to_lowercase();
    let word = |prefix: &str| field_word(&lower, prefix).to_string();
    match FIELDS[idx] {
        "Persona" => {
            let parallel = lower
                .find("**parallel:**")
                .map(|at| parse_parallel(lower[at + "**parallel:**".len()..].trim_start()));
            if ticked_after(line, "primary").is_none() {
                Some("Persona names no primary teammate: write primary `<teammate>`".into())
            } else if parallel == Some(None) {
                Some("Parallel is not yes or no".into())
            } else {
                None
            }
        }
        "Kind" => {
            let w = word("**kind:**");
            let all: Vec<&str> = WorkKind::ALL.iter().map(|k| k.as_str()).collect();
            WorkKind::parse(&w)
                .err()
                .map(|_| not_one_of("Kind", &w, &all))
        }
        "Category" => category_problem(line),
        "Review" => {
            let w = word("**review:**");
            let all: Vec<&str> = ReviewMode::ALL.iter().map(|k| k.as_str()).collect();
            ReviewMode::parse(&w)
                .err()
                .map(|_| not_one_of("Review", &w, &all))
        }
        "Check" => (ticked_after(line, "**check:**").is_none() && word("**check:**") != "none")
            .then(|| "Check needs a backticked command or the word none".into()),
        "Skills" => skills_field_problem(line, catalog),
        "Own" => own::parse_own_line(line).err(),
        "Breaks down" => own::parse_breaks_down_line(line).err(),
        "Worktree" => own::parse_worktree_line(line).err(),
        runs_on::NAME => runs_on::parse(line).err(),
        name if workflow_fields::NAMES.contains(&name) => workflow_fields::value_problem(line),
        name if team_fields::NAMES.contains(&name) => {
            let value = line.split_once(":**").map_or("", |(_, value)| value);
            team_fields::value_problem(name, value.trim(), catalog)
        }
        _ => ticked_list(line).is_empty().then(|| {
            format!(
                "{} names no backticked path",
                field_name(line).unwrap_or("?")
            )
        }),
    }
}

fn field_block(lines: &[&str]) -> Result<(usize, Vec<usize>), (usize, String)> {
    let Some(h) = lines.iter().position(|l| l.trim().starts_with("# ")) else {
        return Err((1, "the ticket has no '# NN: Title' heading".into()));
    };
    let Some(start) = (h + 1..lines.len()).find(|&i| !lines[i].trim().is_empty()) else {
        return Err((
            h + 1,
            "the ticket has no field block after its heading".into(),
        ));
    };
    let block = (start + 1..lines.len())
        .take_while(|&i| !lines[i].trim().is_empty())
        .collect();
    Ok((start, block))
}

pub fn ticket_problems(text: &str, catalog: &SkillCatalog) -> Vec<(usize, String)> {
    ticket_problems_in(text, catalog, None)
}

pub fn queue_problems(text: &str, catalog: &SkillCatalog, root: &Path) -> Vec<(usize, String)> {
    if ticket_facts(text).version.is_none() {
        return strict_fields::misread(text);
    }
    let mut problems = line_problems(text, catalog).0;
    problems.extend(own::validate_item_own_breaks_down_and_worktree(text, root));
    problems
}

pub fn ticket_problems_in(
    text: &str,
    catalog: &SkillCatalog,
    relative_to: Option<&Path>,
) -> Vec<(usize, String)> {
    let mut problems = format_problems(text, catalog);
    if let Some(root) = relative_to {
        problems.extend(own::validate_item_own_breaks_down_and_worktree(text, root));
    }
    problems
}

fn format_problems(text: &str, catalog: &SkillCatalog) -> Vec<(usize, String)> {
    let (mut out, missing) = line_problems(text, catalog);
    out.extend(missing);
    out
}

type LineProblems = Vec<(usize, String)>;

fn line_problems(text: &str, catalog: &SkillCatalog) -> (LineProblems, LineProblems) {
    let lines: Vec<&str> = text.lines().collect();
    let (start, block) = match field_block(&lines) {
        Ok(b) => b,
        Err(p) => return (vec![p], Vec::new()),
    };
    match version_of(lines[start]) {
        None => {
            let unversioned = vec![(
                start + 1,
                format!(
                    "the field block does not start with <!-- horch-ticket: {TICKET_VERSION} -->"
                ),
            )];
            return (unversioned, Vec::new());
        }
        Some(v) if v != TICKET_VERSION => {
            let unknown = vec![(
                start + 1,
                format!(
                "horch-ticket version {v} is not known; this horch reads version {TICKET_VERSION}"
            ),
            )];
            return (unknown, Vec::new());
        }
        Some(_) => {}
    }
    let mut out = strict_fields::misread(text);
    let misread: Vec<usize> = out.iter().map(|(line, _)| line - 1).collect();
    let mut seen: Vec<usize> = Vec::new();
    for i in block {
        let l = lines[i].trim();
        if misread.contains(&i) {
            seen.extend(field_index(l));
            continue;
        }
        let Some(name) = field_name(l) else {
            out.push((
                i + 1,
                format!("'{l}' is not a field line: a field line starts with **<Name>:**"),
            ));
            continue;
        };
        let Some(idx) = field_index(l) else {
            out.push((
                i + 1,
                format!(
                    "unknown field '{name}'; the fields are {}",
                    FIELDS.join(", ")
                ),
            ));
            continue;
        };
        let is_next_member = FIELDS[idx] == team_fields::MEMBER && seen.last() == Some(&idx);
        if !is_next_member && seen.last().is_some_and(|&last| idx <= last) {
            out.push((i + 1, order_problem(name, l, seen.contains(&idx))));
            continue;
        }
        seen.push(idx);
        out.extend(field_problem(idx, l, catalog).map(|p| (i + 1, p)));
    }
    if out.is_empty() {
        out.extend(team_fields::rule_problem(text));
    }
    let kind = ticket_facts(text).kind;
    let has_teammate = !team_fields::has_no_teammate(text);
    let missing = [
        (PERSONA, !AUTO_PERSONA_ENABLED && has_teammate),
        (KIND, team_fields::needs_a_kind(text)),
        (OWN, kind != Some(WorkKind::Report) && has_teammate),
    ];
    let missing = missing
        .into_iter()
        .filter(|(idx, needed)| *needed && !seen.contains(idx))
        .map(|(idx, _)| (start + 1, missing_field(idx)))
        .collect();
    out.extend(workflow_fields::pair_problem(text));
    (out, missing)
}

fn field_index(line: &str) -> Option<usize> {
    let name = field_name(line)?;
    FIELDS.iter().position(|f| f.eq_ignore_ascii_case(name))
}

fn order_problem(name: &str, line: &str, is_repeated: bool) -> String {
    workflow_fields::second_line_problem(line)
        .filter(|_| is_repeated)
        .unwrap_or_else(|| {
            format!(
                "field '{name}' is out of order or repeated; the order is {}",
                FIELDS.join(", ")
            )
        })
}

fn missing_field(idx: usize) -> String {
    let only = if idx == OWN {
        "; only a report ticket omits it"
    } else {
        ""
    };
    format!("the field block has no **{}:** field{only}", FIELDS[idx])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub problem: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.problem)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Queue,
    DryRun,
}

struct Table {
    spec_ref: Option<String>,
    private: Option<(usize, Vec<String>)>,
    header: Option<(usize, Vec<String>)>,
    rows: Vec<(usize, Vec<String>)>,
}

fn first_link(s: &str) -> Option<String> {
    links(s).into_iter().next().map(|(_, t)| t)
}

fn spec_ref_of(rest: &str) -> String {
    let rest = rest.trim();
    first_link(rest).unwrap_or(plain(rest.split('·').next().unwrap_or(rest)))
}

impl Table {
    fn add(&mut self, line: usize, c: Vec<String>) {
        if self.header.is_none() {
            self.header = Some((line, c.iter().map(|h| h.to_lowercase()).collect()));
        } else if !is_rule(&c) {
            self.rows.push((line, c));
        }
    }

    fn has_rows(&self) -> bool {
        !self.rows.is_empty()
    }
}

fn scan_table(text: &str) -> Table {
    let mut t = Table {
        spec_ref: None,
        private: None,
        header: None,
        rows: Vec::new(),
    };
    for (i, l) in text.lines().map(str::trim).enumerate() {
        if t.spec_ref.is_none() {
            t.spec_ref = l.strip_prefix("Spec:").map(spec_ref_of);
        }
        if t.private.is_none() {
            t.private = l.strip_prefix(PRIVATE).map(|l| (i + 1, ticked_list(l)));
        }
        match cells(l) {
            Some(c) => t.add(i + 1, c),
            None if t.has_rows() => break,
            None => {}
        }
    }
    t
}

struct Columns {
    key: usize,
    title: Option<usize>,
    blocked: Option<usize>,
    wave: Option<usize>,
    issue: Option<usize>,
    persona: Option<usize>,
    parallel: Option<usize>,
    gate: Option<usize>,
}

fn columns(header: &[String]) -> Option<Columns> {
    let col = |name: &str| header.iter().position(|h| h == name);
    Some(Columns {
        key: col("#").or(col("ticket"))?,
        title: col("title"),
        blocked: col("blocked by"),
        wave: col("wave"),
        issue: col("issue"),
        persona: col("persona"),
        parallel: col("parallel"),
        gate: col("gate"),
    })
}

struct RowContext<'a> {
    cols: Columns,
    dir: &'a Path,
    relative_to: &'a Path,
    map_file: String,
    mode: Mode,
    catalog: &'a SkillCatalog,
    selector: &'a Selector,
}

fn cell(row: &[String], i: Option<usize>) -> String {
    i.and_then(|i| row.get(i)).cloned().unwrap_or_default()
}

fn ticket_path(row: &[String], dir: &Path) -> Option<PathBuf> {
    row.iter()
        .flat_map(|c| links(c))
        .map(|(_, t)| dir.join(t))
        .find(|p| p.extension().is_some_and(|e| e == "md") && p.is_file())
}

fn project_path(ticket: &Path, relative_to: &Path) -> String {
    let canon = ticket.canonicalize().unwrap_or(ticket.to_path_buf());
    let base = relative_to
        .canonicalize()
        .unwrap_or(relative_to.to_path_buf());
    canon
        .strip_prefix(&base)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| canon.to_string_lossy().into_owned())
}

fn personas(facts: &TicketFacts, cell: Option<&str>) -> (Option<String>, Option<String>) {
    let (mut primary, mut fallback) = (facts.primary.clone(), facts.fallback.clone());
    if let Some(p) = cell {
        let first_word = || {
            Some(plain(p).split([' ', '(']).next().unwrap_or("").to_string())
                .filter(|s| !s.is_empty())
        };
        primary = ticked_after(p, "primary").or_else(first_word).or(primary);
        fallback = ticked_after(p, "fallback").or(fallback);
    }
    (primary, fallback)
}

fn c1_problems(text: &str, facts: &TicketFacts, ctx: &RowContext) -> Vec<(usize, String)> {
    match (&facts.version, ctx.mode) {
        (Some(_), _) | (None, Mode::DryRun) => ticket_problems(text, ctx.catalog),
        (None, Mode::Queue) => {
            let at = text
                .lines()
                .position(|l| l.trim().to_lowercase().starts_with("**skills:**"));
            skills_problem(&facts.skills, ctx.catalog)
                .map(|p| (at.map_or(1, |i| i + 1), p))
                .into_iter()
                .chain(category_line_problem(text))
                .chain(strict_fields::misread(text))
                .collect()
        }
    }
}

struct Row<'a> {
    line: usize,
    cells: &'a [String],
}

fn read_ticket(
    row: &Row,
    key: &str,
    ctx: &RowContext,
    problems: &mut Vec<Problem>,
) -> Option<(String, String)> {
    let at_map = |problem: String| Problem {
        file: ctx.map_file.clone(),
        line: row.line,
        problem,
    };
    let Some(ticket) = ticket_path(row.cells, ctx.dir) else {
        problems.push(at_map(format!(
            "ticket {key} links no ticket file that exists"
        )));
        return None;
    };
    let file = project_path(&ticket, ctx.relative_to);
    match std::fs::read_to_string(&ticket) {
        Ok(text) => Some((text, file)),
        Err(e) => {
            problems.push(at_map(format!("ticket {key}: reading {file}: {e}")));
            None
        }
    }
}

fn map_item(
    row: &Row,
    ctx: &RowContext,
    issue_to_key: &mut BTreeMap<String, String>,
    problems: &mut Vec<Problem>,
) -> Option<(MapItem, Vec<String>)> {
    let cols = &ctx.cols;
    let row_key = plain(&cell(row.cells, Some(cols.key)));
    let key = norm(&row_key);
    if key.is_empty() {
        return None;
    }
    let issue = cell(row.cells, cols.issue);
    let issue_no = plain(&issue).trim_start_matches('#').to_string();
    if !issue_no.is_empty() {
        issue_to_key.insert(format!("#{issue_no}"), key.clone());
    }
    let (text, file) = read_ticket(row, &key, ctx, problems)?;
    let facts = ticket_facts(&text);
    let at_ticket = |(line, problem): (usize, String)| Problem {
        file: file.clone(),
        line,
        problem,
    };
    let named = personas(
        &facts,
        cols.persona.map(|i| cell(row.cells, Some(i))).as_deref(),
    );
    let chosen = chosen_personas(&key, &text, &facts, named, ctx);
    let (primary, fallback, shortlist) = match chosen {
        Ok(chosen) => chosen,
        Err(found) => {
            problems.extend(found.into_iter().map(at_ticket));
            return None;
        }
    };
    let title = Some(plain(&cell(row.cells, cols.title)))
        .filter(|t| !t.is_empty())
        .or(facts.title.clone())
        .unwrap_or_else(|| format!("Ticket {key}"));
    let parallel = match cols.parallel {
        Some(_) => !plain(&cell(row.cells, cols.parallel))
            .to_lowercase()
            .starts_with("no"),
        None => facts.parallel.unwrap_or(true),
    };
    let (category, category_defaulted) =
        resolve_category(facts.category, &facts.skills, ctx.catalog);
    let gate = workflow_fields::gate_question(&cell(row.cells, cols.gate)).unwrap_or_else(|p| {
        problems.extend(map_problem(&ctx.map_file, row.line, p));
        None
    });
    if gate.is_some() && team_fields::is_decision(&text) {
        let problem = format!("ticket {key}: {}", team_fields::GATE_ON_A_DECISION);
        problems.extend(map_problem(&ctx.map_file, row.line, problem));
    }
    let task = NewTask {
        title,
        task_file: file,
        issue_url: first_link(&issue),
        spec_ref: None,
        primary,
        fallback,
        phase: facts.workflow_phase.clone(),
        parallel,
        priority: 100,
        wave: plain(&cell(row.cells, cols.wave)).parse::<i64>().ok(),
        worktree_mode: WorktreeMode::Worktree,
        land_check: facts.check.clone(),
        kind: TaskKind::Work,
        parent_task_id: None,
        blocked_by: Vec::new(),
        own: facts.own.clone(),
        no_touch: facts.no_touch.clone(),
        work_kind: facts.kind,
        review_mode: facts.review_mode(),
        ticket_snapshot: Some(text),
        check_none: facts.check_none,
        skills: facts.skills.clone(),
        category: Some(category),
        gate,
        supersedes_task_id: None,
        breaks_down: facts.breaks_down.clone(),
        worktree_group: None,
    };
    let blockers = blocker_tokens(&cell(row.cells, cols.blocked));
    let item = MapItem {
        key,
        row_key,
        task,
        category_defaulted,
        shortlist,
        worktree_override: facts.worktree_override,
    };
    Some((item, blockers))
}

fn persona_line(text: &str) -> usize {
    text.lines()
        .position(|l| l.to_lowercase().contains("**persona:**"))
        .map_or(1, |i| i + 1)
}

fn with_candidates((line, problem): (usize, String), list: &Shortlist) -> (usize, String) {
    if problem == missing_field(PERSONA) {
        return (line, format!("{problem}; {}", list.candidates()));
    }
    (line, problem)
}

type Chosen = (String, Option<String>, Shortlist);

fn chosen_personas(
    key: &str,
    text: &str,
    facts: &TicketFacts,
    (primary, fallback): (Option<String>, Option<String>),
    ctx: &RowContext,
) -> Result<Chosen, Vec<(usize, String)>> {
    let mut list = ctx.selector.shortlist(&TicketView {
        text,
        category: facts.category,
        skills: &facts.skills,
        kind: facts.kind,
        primary: primary.as_deref(),
    });
    let c1 = c1_problems(text, facts, ctx);
    if !c1.is_empty() {
        return Err(c1.into_iter().map(|p| with_candidates(p, &list)).collect());
    }
    let picked = match primary {
        Some(p) => Some((p, fallback)),
        None => auto_persona(&list, AUTO_PERSONA_ENABLED),
    };
    let Some((primary, fallback)) = picked else {
        return Err(vec![(
            1,
            format!(
                "ticket {key} names no primary persona: add a **Persona:** line; {}",
                list.candidates()
            ),
        )]);
    };
    let line = persona_line(text);
    let has_teammate = !team_fields::has_no_teammate(text);
    let selector = ctx.selector;
    let unknown: Vec<(usize, String)> = selector
        .persona_problems(
            key,
            has_teammate.then_some(primary.as_str()),
            fallback.as_deref(),
        )
        .into_iter()
        .map(|p| (line, p))
        .chain(workflow_fields::teammate_problems(text, &selector.roster))
        .chain(team_fields::member_problems(
            text,
            &selector.roster,
            &selector.computer,
        ))
        .collect();
    if !unknown.is_empty() {
        return Err(unknown);
    }
    let (roster, computer) = (&selector.roster, &selector.computer);
    if let Some(problem) = runs_on::problem(text, &primary, fallback.as_deref(), roster, computer) {
        return Err(vec![problem]);
    }
    list.persona = Some(primary.clone());
    Ok((primary, fallback, list))
}

fn blocker_key(
    t: String,
    of: &str,
    issue_to_key: &BTreeMap<String, String>,
) -> Result<String, String> {
    if t.starts_with('#') {
        return issue_to_key
            .get(&t)
            .cloned()
            .ok_or_else(|| format!("ticket {of} is blocked by {t}, which is not in the map"));
    }
    Ok(if t.starts_with("T-") { t } else { norm(&t) })
}

struct Rows {
    items: Vec<MapItem>,
    lines: Vec<usize>,
    raw: Vec<Vec<String>>,
}

fn resolve_blockers(
    rows: &mut Rows,
    issue_to_key: &BTreeMap<String, String>,
    spec_ref: &Option<String>,
    ctx: &RowContext,
    problems: &mut Vec<Problem>,
) {
    let keys: Vec<String> = rows.items.iter().map(|i| i.key.clone()).collect();
    for ((item, tokens), &line) in rows
        .items
        .iter_mut()
        .zip(rows.raw.drain(..))
        .zip(&rows.lines)
    {
        for t in tokens {
            let key = blocker_key(t, &item.key, issue_to_key).and_then(|k| {
                let in_map = k.starts_with("T-") || keys.contains(&k);
                match (in_map, ctx.mode) {
                    (false, Mode::DryRun) => Err(format!(
                        "ticket {} is blocked by {k}, which is not in the map",
                        item.key
                    )),
                    _ => Ok(k),
                }
            });
            match key {
                Ok(k) => item.task.blocked_by.push(k),
                Err(problem) => problems.push(Problem {
                    file: ctx.map_file.clone(),
                    line,
                    problem,
                }),
            }
        }
        item.task.spec_ref = spec_ref.clone();
    }
}

fn order_problems(rows: &Rows, ctx: &RowContext, problems: &mut Vec<Problem>) {
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, item) in rows.items.iter().enumerate() {
        if first.insert(item.key.as_str(), i).is_some() {
            problems.push(Problem {
                file: ctx.map_file.clone(),
                line: rows.lines[i],
                problem: format!("2 tickets in the map share the number {}", item.key),
            });
        }
    }
    if ctx.mode != Mode::DryRun {
        return;
    }
    let edges: Vec<Vec<usize>> = rows
        .items
        .iter()
        .map(|i| {
            i.task
                .blocked_by
                .iter()
                .filter_map(|b| first.get(b.as_str()).copied())
                .collect()
        })
        .collect();
    if let Some(cycle) = super::tasks::find_cycle(&edges) {
        let names: Vec<&str> = cycle.iter().map(|&i| rows.items[i].key.as_str()).collect();
        problems.push(Problem {
            file: ctx.map_file.clone(),
            line: rows.lines[cycle[0]],
            problem: format!("the map has a dependency cycle: {}", names.join(" -> ")),
        });
    }
}

fn map_problem(map_file: &str, line: usize, problem: String) -> Vec<Problem> {
    vec![Problem {
        file: map_file.to_string(),
        line,
        problem,
    }]
}

fn parse(
    path: &Path,
    relative_to: &Path,
    selector: &Selector,
    history: &GodFileHistory,
    mode: Mode,
) -> Result<(Map, Vec<Problem>, ParallelismReport)> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading the ticket map {}", path.display()))?;
    let map_file = project_path(path, relative_to);
    let table = scan_table(&text);
    let private = table.private.as_ref().map(|(line, files)| PrivateFiles {
        map_file: map_file.clone(),
        line: *line,
        files: files.clone(),
    });
    let map_of = |items| Map {
        spec_ref: table.spec_ref.clone(),
        private: private.clone(),
        items,
        god_file_judgements: own::parse_god_file_judgements(&text),
        worktree_group_judgements: own::parse_worktree_group_judgements(&text),
        unread_worktree_group_notes: own::unread_worktree_group_notes(&text),
    };
    let empty = |problems| {
        let map = map_of(Vec::new());
        let report = report::analyze_map(&map, history);
        Ok((map, problems, report))
    };
    let Some((header_line, header)) = &table.header else {
        return empty(map_problem(
            &map_file,
            1,
            "the map has no ticket table".into(),
        ));
    };
    let Some(cols) = columns(header) else {
        return empty(map_problem(
            &map_file,
            *header_line,
            "the map table has no '#' column".into(),
        ));
    };
    let ctx = RowContext {
        cols,
        dir: path.parent().unwrap_or(Path::new(".")),
        relative_to,
        map_file,
        mode,
        catalog: selector.catalog(),
        selector,
    };
    let mut problems = Vec::new();
    let mut issue_to_key = BTreeMap::new();
    let mut rows = Rows {
        items: Vec::new(),
        lines: Vec::new(),
        raw: Vec::new(),
    };
    for (line, cells) in &table.rows {
        let row = Row { line: *line, cells };
        if let Some((item, raw)) = map_item(&row, &ctx, &mut issue_to_key, &mut problems) {
            rows.items.push(item);
            rows.lines.push(*line);
            rows.raw.push(raw);
        }
    }
    resolve_blockers(
        &mut rows,
        &issue_to_key,
        &table.spec_ref,
        &ctx,
        &mut problems,
    );
    order_problems(&rows, &ctx, &mut problems);
    let of_items = workflow_fields::waited_default_problems(&rows.items)
        .into_iter()
        .chain(team_fields::loops_that_nobody_can_fix(&rows.items));
    for (at, problem) in of_items {
        problems.extend(map_problem(&ctx.map_file, rows.lines[at], problem));
    }
    if rows.items.is_empty() && problems.is_empty() {
        problems = map_problem(
            &ctx.map_file,
            *header_line,
            "the map lists no tickets".into(),
        );
    }
    let map = map_of(rows.items);
    if let Some(private) = map.private.as_ref().filter(|p| p.files.is_empty()) {
        problems.push(private.problem("Private names no backticked path".into()));
    }
    let report = report::analyze_map(&map, history);
    problems.extend(own_problems(&map, relative_to));
    problems.extend(report::worktree_group_problems(&map, &report));
    Ok((map, problems, report))
}

fn own_problems(map: &Map, relative_to: &Path) -> Vec<Problem> {
    map.items
        .iter()
        .flat_map(|item| {
            let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
            own::validate_item_own_breaks_down_and_worktree(text, relative_to)
                .into_iter()
                .map(|(line, problem)| Problem {
                    file: item.task.task_file.clone(),
                    line,
                    problem,
                })
        })
        .collect()
}

fn joined(problems: &[Problem]) -> String {
    problems
        .iter()
        .map(Problem::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn read(path: &Path, relative_to: &Path, selector: &Selector) -> Result<Map> {
    read_with_history(path, relative_to, selector, &GodFileHistory::default())
}

pub fn read_with_history(
    path: &Path,
    relative_to: &Path,
    selector: &Selector,
    history: &GodFileHistory,
) -> Result<Map> {
    let (mut map, problems, report) = parse(path, relative_to, selector, history, Mode::Queue)?;
    if !problems.is_empty() {
        bail!("{}", joined(&problems));
    }
    report::apply_worktree_groups(&mut map, &report);
    Ok(map)
}

pub fn check(path: &Path, relative_to: &Path, selector: &Selector) -> Result<(Map, Vec<Problem>)> {
    let (map, problems, _) =
        check_with_history(path, relative_to, selector, &GodFileHistory::default())?;
    Ok((map, problems))
}

pub fn check_with_history(
    path: &Path,
    relative_to: &Path,
    selector: &Selector,
    history: &GodFileHistory,
) -> Result<(Map, Vec<Problem>, ParallelismReport)> {
    parse(path, relative_to, selector, history, Mode::DryRun)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::HarnessKind;
    use crate::routing::runs_on::Computer;
    use crate::taskledger::runs::{self, NewRun};
    use crate::taskledger::Store;

    fn selector_with(roster: Roster) -> Selector {
        selector_on(roster, Computer::with_every_harness())
    }

    fn selector_on(roster: Roster, computer: ThisComputer) -> Selector {
        Selector::new(SkillCatalog::bundled().unwrap(), roster, None, computer).unwrap()
    }

    fn read(path: &Path, relative_to: &Path) -> Result<Map> {
        super::read(path, relative_to, &selector_with(Roster::builtin()?))
    }

    fn check(path: &Path, relative_to: &Path) -> Result<(Map, Vec<Problem>)> {
        super::check(path, relative_to, &selector_with(Roster::builtin()?))
    }

    fn ticket_problems(text: &str) -> Vec<(usize, String)> {
        super::ticket_problems(text, &SkillCatalog::bundled().unwrap())
    }

    #[test]
    fn blocked_by_cells() {
        assert_eq!(
            blocker_tokens("None (can start immediately)"),
            Vec::<String>::new()
        );
        assert_eq!(blocker_tokens("-"), Vec::<String>::new());
        assert_eq!(blocker_tokens("01, 02"), vec!["01", "02"]);
        assert_eq!(
            blocker_tokens("#33, #37-#40, #42"),
            vec!["#33", "#37", "#38", "#39", "#40", "#42"]
        );
        assert_eq!(blocker_tokens("02 (The store), T-4"), vec!["02", "T-4"]);
    }

    #[test]
    fn a_ticket_without_a_version_cannot_queue_an_unknown_skill() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("MAP.md");
        std::fs::write(&map, "| # | Title |\n|---|---|\n| 01 | [A](a.md) |\n").unwrap();
        let ticket = |skills: &str| {
            std::fs::write(
                dir.path().join("a.md"),
                format!("# 01: A\n\n**Persona:** primary `opus`\n**Skills:** {skills}\n"),
            )
            .unwrap();
            read(&map, dir.path())
        };
        let problem = format!("{:#}", ticket("`tdd`, `no-such-skill`").err().unwrap());
        assert!(
            problem.contains("a.md:4: Skills names 'no-such-skill'"),
            "{problem}"
        );
        assert!(ticket("`tdd`").is_ok());
    }

    #[test]
    fn ticket_facts_lines() {
        let f = ticket_facts(
            "# 03: Queue tasks\n\n**Persona:** primary `backend-developer`, fallback `opus` · **Parallel:** no\n**Check:** `cargo test -p x`\n**Own:** `src/a.rs`, `src/b/`\n",
        );
        assert_eq!(f.title.as_deref(), Some("Queue tasks"));
        assert_eq!(f.primary.as_deref(), Some("backend-developer"));
        assert_eq!(f.fallback.as_deref(), Some("opus"));
        assert_eq!(f.parallel, Some(false));
        assert_eq!(f.check.as_deref(), Some("cargo test -p x"));
        assert_eq!(f.own, vec!["src/a.rs", "src/b/"]);
    }

    #[test]
    fn a_map_with_issue_blockers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let t = root.join("tickets");
        std::fs::create_dir_all(&t).unwrap();
        std::fs::write(t.join("01-a.md"), "# 01: A\n**Persona:** primary `opus`\n").unwrap();
        std::fs::write(
            t.join("02-b.md"),
            "# 02: B\n**Persona:** primary `sonnet`, fallback `opus` · **Parallel:** yes\n",
        )
        .unwrap();
        std::fs::write(
            t.join("MAP.md"),
            "# Map\nSpec: [#28](https://x/28)\n\n| # | Issue | Title | Blocked by | Wave |\n|---|---|---|---|---|\n\
             | [01](01-a.md) | [#29](https://x/29) | A | - | 1 |\n\
             | [02](02-b.md) | [#30](https://x/30) | B | #29 | 2 |\n\n## Waves\n",
        )
        .unwrap();
        let map = read(&t.join("MAP.md"), root).unwrap();
        assert_eq!(map.spec_ref.as_deref(), Some("https://x/28"));
        assert_eq!(map.items.len(), 2);
        assert_eq!(map.items[0].task.task_file, "tickets/01-a.md");
        assert_eq!(map.items[1].task.blocked_by, vec!["1"]);
        assert_eq!(map.items[1].task.fallback.as_deref(), Some("opus"));
        assert_eq!(map.items[1].task.issue_url.as_deref(), Some("https://x/30"));
    }

    fn write_map(root: &Path, map: &str, tickets: &[(&str, &str)]) -> PathBuf {
        let t = root.join("tickets");
        std::fs::create_dir_all(&t).unwrap();
        for (n, body) in tickets {
            std::fs::write(t.join(n), body).unwrap();
        }
        std::fs::write(t.join("MAP.md"), map).unwrap();
        t.join("MAP.md")
    }

    const PERSONA: &str = "# 01: A\n**Persona:** primary `opus`\n";

    #[test]
    fn blocker_ranges_tokens_and_limits() {
        assert_eq!(blocker_tokens("t-5"), vec!["T-5"]);
        assert_eq!(blocker_tokens("T-x"), Vec::<String>::new());
        assert_eq!(blocker_tokens("3-5"), vec!["3", "4", "5"]);
        assert_eq!(blocker_tokens("5-3"), Vec::<String>::new());
        assert_eq!(blocker_tokens("#007; 08 ;none").len(), 2);
        assert_eq!(blocker_tokens("#007; 08"), vec!["#007", "08"]);
        assert_eq!(blocker_tokens("1-1000").len(), 1000);
        assert_eq!(blocker_tokens("1-1001"), Vec::<String>::new());
        assert_eq!(blocker_tokens("[01](a.md), word"), vec!["01"]);
        assert_eq!(blocker_tokens("(only a title) 4"), vec!["4"]);
        assert_eq!(blocker_tokens("NONE"), Vec::<String>::new());
    }

    #[test]
    fn ticket_facts_titles_and_fields() {
        assert_eq!(
            ticket_facts("# Plain title\n").title.as_deref(),
            Some("Plain title")
        );
        assert_eq!(ticket_facts("# a: b\n").title.as_deref(), Some("a: b"));
        assert_eq!(
            ticket_facts("# 1: first\n# 2: second\n").title.as_deref(),
            Some("first")
        );
        assert_eq!(ticket_facts("**Parallel:** yes\n").parallel, Some(true));
        assert_eq!(ticket_facts("**Parallel:** True\n").parallel, Some(true));
        assert_eq!(ticket_facts("**Parallel:** no\n").parallel, Some(false));
        assert_eq!(ticket_facts("**Parallel:** False\n").parallel, Some(false));
        assert_eq!(ticket_facts("**Parallel:** maybe\n").parallel, None);
        let f = ticket_facts("**Do not touch:** `a.rs`, `b/`\n**Own:** `c.rs`\nOwn: `no`\n");
        assert_eq!(f.no_touch, vec!["a.rs", "b/"]);
        assert_eq!(f.own, vec!["c.rs"]);
        assert_eq!(
            ticket_facts("**Check:** `just t`\n").check.as_deref(),
            Some("just t")
        );
    }

    #[test]
    fn a_map_without_a_table_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), "# Map\nno table\n", &[]);
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "tickets/MAP.md:1: the map has no ticket table"
        );
    }

    #[test]
    fn a_map_without_a_key_column_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), "| Title |\n|---|\n| x |\n", &[]);
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "tickets/MAP.md:1: the map table has no '#' column"
        );
    }

    #[test]
    fn a_map_with_no_rows_lists_no_tickets() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), "| # | Title |\n|---|---|\n", &[]);
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(e.to_string(), "tickets/MAP.md:1: the map lists no tickets");
    }

    #[test]
    fn a_row_without_a_ticket_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(
            dir.path(),
            "| # | Title |\n|---|---|\n| 01 | [x](gone.md) |\n",
            &[],
        );
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "tickets/MAP.md:3: ticket 1 links no ticket file that exists"
        );
    }

    #[test]
    fn a_ticket_without_a_persona_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(
            dir.path(),
            "| # | Title |\n|---|---|\n| [01](a.md) | A |\n",
            &[("a.md", "# 01: A\n")],
        );
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "tickets/a.md:1: ticket 1 names no primary persona: add a **Persona:** line; shortlist: none | generic: sonnet"
        );
    }

    #[test]
    fn a_blocker_outside_the_map_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(
            dir.path(),
            "| # | Issue | Blocked by |\n|---|---|---|\n| [01](a.md) | #5 | #9 |\n",
            &[("a.md", PERSONA)],
        );
        let e = read(&p, dir.path()).unwrap_err();
        assert_eq!(
            e.to_string(),
            "tickets/MAP.md:3: ticket 1 is blocked by #9, which is not in the map"
        );
    }

    #[test]
    fn columns_in_the_map_win_over_the_ticket() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(
            dir.path(),
            "Spec: plain words · more\n\n| Ticket | Title | Persona | Parallel | Wave | Blocked by |\n|---|---|---|---|---|---|\n\
             | [01](a.md) | | primary `sonnet`, fallback `codex-luna` | No | 3 | - |\n\
             | [02](b.md) | Second | opus (x) | yes | z | 01, T-9, 1 |\n\nafter\n| 03 | ignored |\n",
            &[("a.md", "# 01: From file\n**Persona:** primary `opus`\n"), ("b.md", PERSONA)],
        );
        let m = read(&p, dir.path()).unwrap();
        assert_eq!(m.spec_ref.as_deref(), Some("plain words"));
        assert_eq!(m.items.len(), 2);
        let (a, b) = (&m.items[0].task, &m.items[1].task);
        assert_eq!(a.title, "From file");
        assert_eq!(a.primary, "sonnet");
        assert_eq!(a.fallback.as_deref(), Some("codex-luna"));
        assert!(!a.parallel);
        assert_eq!(a.wave, Some(3));
        assert_eq!(a.spec_ref.as_deref(), Some("plain words"));
        assert_eq!(b.title, "Second");
        assert_eq!(b.primary, "opus");
        assert!(b.parallel);
        assert_eq!(b.wave, None);
        assert_eq!(b.blocked_by, vec!["1", "T-9", "1"]);
        assert_eq!(b.task_file, "tickets/b.md");
    }

    fn c1(fields: &str) -> String {
        format!("# 01: A\n\n<!-- horch-ticket: 1 -->\n{fields}\n\nSpec: x.\n\n## Goal\n\nG.\n")
    }

    const GOOD: &str = "**Persona:** primary `opus`, fallback `sonnet` · **Parallel:** yes\n**Kind:** feature\n**Check:** `true`\n**Own:** `src/a.rs`";

    const ONE_ROW: &str = "| # | Title | Blocked by |\n|---|---|---|\n| [01](a.md) | A | - |\n";

    #[test]
    fn trf_11_a_c1_ticket_has_no_problems() {
        assert_eq!(ticket_problems(&c1(GOOD)), Vec::<(usize, String)>::new());
        let report = c1("**Persona:** primary `opus`\n**Kind:** report\n**Check:** none");
        assert_eq!(ticket_problems(&report), Vec::<(usize, String)>::new());
    }

    #[test]
    fn a_ticket_names_1_to_3_known_skills_after_the_check() {
        let with =
            |list: &str| c1(&GOOD.replace("**Own:**", &format!("**Skills:** {list}\n**Own:**")));
        for (list, want) in [
            ("`tdd`", &["tdd"][..]),
            ("`tdd`, `trace`, `check`", &["tdd", "trace", "check"][..]),
        ] {
            let text = with(list);
            assert_eq!(ticket_problems(&text), Vec::<(usize, String)>::new());
            assert_eq!(ticket_facts(&text).skills, want);
        }
        for (list, want) in [
            ("tdd", "no backticked skill id"),
            ("`tdd`, `trace`, `check`, `debug`", "at most 3"),
            ("`tdd`, `no-such-skill`", "'no-such-skill'"),
        ] {
            let got = ticket_problems(&with(list));
            assert_eq!(got.len(), 1, "{got:?}");
            assert_eq!(got[0].0, 7, "{got:?}");
            assert!(got[0].1.contains(want), "{got:?}");
        }
        let late = c1(&format!("{GOOD}\n**Skills:** `tdd`"));
        let got = ticket_problems(&late);
        assert!(
            got[0].1.contains("field 'Skills' is out of order"),
            "{got:?}"
        );
        assert!(ticket_facts(&c1(GOOD)).skills.is_empty());
    }

    #[test]
    fn trf_11_ticket_problems_name_each_line() {
        let text = c1(
            "**Persona:** fallback `dev` · **Parallel:** maybe\n**Review:** full\n**Kind:** chore\n**Areas:** `x`\nplain words\n**Check:** cargo test\n**Own:** none",
        );
        let got = ticket_problems(&text);
        let lines: Vec<usize> = got.iter().map(|(l, _)| *l).collect();
        assert_eq!(lines, vec![4, 6, 7, 8, 9, 10, 3], "{got:?}");
        assert!(got[0].1.contains("no primary teammate"), "{got:?}");
        assert!(got[1].1.contains("field 'Kind' is out of order"), "{got:?}");
        assert!(got[2].1.contains("unknown field 'Areas'"), "{got:?}");
        assert!(got[3].1.contains("is not a field line"), "{got:?}");
        assert!(
            got[4].1.contains("Check needs a backticked command"),
            "{got:?}"
        );
        assert!(got[5].1.contains("Own names no backticked path"), "{got:?}");
        assert!(got[6].1.contains("no **Kind:** field"), "{got:?}");
        let bad = ticket_problems(&c1("**Persona:** primary `o`\n**Kind:** feature\n**Review:** heavy\n**Check:** x\n**Own:** `a`"));
        assert_eq!(
            bad[0],
            (
                6,
                "Review 'heavy' is not one of: none, light, full".to_string()
            )
        );
        assert_eq!(
            bad[1],
            (
                7,
                "Check needs a backticked command or the word none".to_string()
            )
        );
        let no_own = ticket_problems(&c1("**Persona:** primary `o`\n**Kind:** docs"));
        assert_eq!(
            no_own,
            vec![(
                3,
                "the field block has no **Own:** field; only a report ticket omits it".to_string()
            )]
        );
    }

    #[test]
    fn trf_11_an_unknown_version_or_no_version_is_refused() {
        let v2 = c1(GOOD).replace("horch-ticket: 1", "horch-ticket: 2");
        assert_eq!(
            ticket_problems(&v2),
            vec![(
                3,
                "horch-ticket version 2 is not known; this horch reads version 1".to_string()
            )]
        );
        assert_eq!(
            ticket_problems("# 01: A\n\n**Persona:** primary `o`\n"),
            vec![(
                3,
                "the field block does not start with <!-- horch-ticket: 1 -->".to_string()
            )]
        );
        assert_eq!(ticket_problems("no heading\n")[0].0, 1);
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &v2)]);
        let e = read(&p, dir.path()).unwrap_err().to_string();
        assert_eq!(
            e,
            "tickets/a.md:3: horch-ticket version 2 is not known; this horch reads version 1"
        );
    }

    #[test]
    fn trf_11_dry_run_names_every_problem_with_its_file_and_line() {
        let dir = tempfile::tempdir().unwrap();
        let map = "# Map\n\n| # | Title | Blocked by |\n|---|---|---|\n\
                   | [01](a.md) | A | 03 |\n| [02](b.md) | B | 09 |\n| [03](c.md) | C | 01 |\n\
                   | [04](d.md) | D | - |\n| [05](gone.md) | E | - |\n";
        let good = c1(GOOD);
        let p = write_map(
            dir.path(),
            map,
            &[
                ("a.md", &good),
                ("b.md", &good),
                ("c.md", &good),
                ("d.md", "# 04: Old\n\n**Persona:** primary `opus`\n"),
            ],
        );
        let (parsed, problems) = check(&p, dir.path()).unwrap();
        let got: Vec<String> = problems.iter().map(Problem::to_string).collect();
        assert_eq!(
            got,
            vec![
                "tickets/a.md:3: the field block does not start with <!-- horch-ticket: 1 -->"
                    .replace("a.md", "d.md"),
                "tickets/MAP.md:9: ticket 5 links no ticket file that exists".to_string(),
                "tickets/MAP.md:6: ticket 2 is blocked by 9, which is not in the map".to_string(),
                "tickets/MAP.md:5: the map has a dependency cycle: 1 -> 3 -> 1".to_string(),
            ]
        );
        assert_eq!(parsed.items.len(), 3);
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &good)]);
        assert_eq!(check(&p, dir.path()).unwrap().1, Vec::<Problem>::new());
    }

    #[test]
    fn trf_11_an_older_ticket_still_queues_without_a_dry_run() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", PERSONA)]);
        assert_eq!(read(&p, dir.path()).unwrap().items.len(), 1);
        assert_eq!(check(&p, dir.path()).unwrap().1.len(), 1);
    }

    #[test]
    fn trf_14_kind_sets_the_default_review() {
        let want = [
            ("feature", ReviewMode::NoReview),
            ("docs", ReviewMode::NoReview),
            ("report", ReviewMode::NoReview),
            ("quality", ReviewMode::Full),
            ("refactor", ReviewMode::Full),
            ("security", ReviewMode::Full),
        ];
        for (kind, review) in want {
            let f = ticket_facts(&format!("**Kind:** {kind}\n"));
            assert_eq!(f.kind.map(WorkKind::as_str), Some(kind));
            assert_eq!(f.review_mode(), Some(review), "{kind}");
        }
        assert_eq!(ticket_facts("# x\n").review_mode(), None);
    }

    #[test]
    fn trf_14_an_explicit_review_wins_and_check_none_is_stored() {
        let f = ticket_facts("**Kind:** refactor\n**Review:** light\n**Check:** none\n");
        assert_eq!(f.review_mode(), Some(ReviewMode::Light));
        assert!(f.check_none);
        assert_eq!(f.check, None);
        let f = ticket_facts("**Kind:** feature\n**Review:** full\n**Check:** `none`\n");
        assert_eq!(f.review_mode(), Some(ReviewMode::Full));
        assert!(!f.check_none, "a backticked `none` is a command");
        assert_eq!(f.check.as_deref(), Some("none"));
        assert!(!ticket_facts("# no check\n").check_none);

        let dir = tempfile::tempdir().unwrap();
        let text =
            c1("**Persona:** primary `opus`\n**Kind:** security\n**Check:** none\n**Own:** `a.rs`");
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &text)]);
        let t = read(&p, dir.path()).unwrap().items.remove(0).task;
        assert_eq!(t.work_kind, Some(WorkKind::Security));
        assert_eq!(t.review_mode, Some(ReviewMode::Full));
        assert!(t.check_none);
        assert_eq!(t.land_check, None);
        assert_eq!(t.ticket_snapshot.as_deref(), Some(text.as_str()));
    }

    #[test]
    fn fu_b04_category_follows_kind_and_must_be_known() {
        let with = |word: &str| {
            c1(&GOOD.replace("**Check:**", &format!("**Category:** {word}\n**Check:**")))
        };
        let good = with("game-design");
        assert_eq!(ticket_problems(&good), Vec::<(usize, String)>::new());
        assert_eq!(ticket_facts(&good).category, Some(Category::GameDesign));
        let got = ticket_problems(&with("cooking"));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].0, 6, "{got:?}");
        assert!(got[0].1.contains("'cooking' is not a category"), "{got:?}");
        let early = c1(&GOOD.replace("**Kind:** feature", "**Category:** rust\n**Kind:** feature"));
        let got = ticket_problems(&early);
        assert!(got[0].1.contains("field 'Kind' is out of order"), "{got:?}");
    }

    #[test]
    fn fu_b04_add_map_and_dry_run_refuse_an_unknown_category() {
        let dir = tempfile::tempdir().unwrap();
        let c1_bad = c1(&GOOD.replace("**Check:**", "**Category:** cooking\n**Check:**"));
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &c1_bad)]);
        let problems = check(&p, dir.path()).unwrap().1;
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].problem.contains("'cooking'"), "{problems:?}");
        let err = format!("{:#}", read(&p, dir.path()).err().unwrap());
        assert!(err.contains("'cooking' is not a category"), "{err}");
        let old = "# 01: A\n\n**Persona:** primary `opus`\n**Category:** cooking\n";
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", old)]);
        let err = format!("{:#}", read(&p, dir.path()).err().unwrap());
        assert!(err.contains("a.md:4: 'cooking' is not a category"), "{err}");
    }

    #[test]
    fn fu_b04_a_named_category_is_stored_on_the_task() {
        let dir = tempfile::tempdir().unwrap();
        let text = c1(&GOOD.replace("**Check:**", "**Category:** web\n**Check:**"));
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &text)]);
        let item = read(&p, dir.path()).unwrap().items.remove(0);
        assert_eq!(item.task.category, Some(Category::Web));
        assert!(!item.category_defaulted);
    }

    #[test]
    fn fu_b04_category_comes_from_the_strict_majority_of_the_skills() {
        use Category::{Rust, Web};
        assert_eq!(
            derive_category(&[Some(Rust), Some(Web), Some(Web)]),
            Some(Web)
        );
        assert_eq!(derive_category(&[Some(Rust), Some(Web)]), Some(Rust));
        assert_eq!(derive_category(&[None, Some(Web), Some(Rust)]), Some(Web));
        assert_eq!(derive_category(&[None, Some(Web)]), Some(Web));
        assert_eq!(derive_category(&[None, None]), None);
        assert_eq!(derive_category(&[]), None);
    }

    #[test]
    fn fu_b04_a_ticket_without_category_or_categorized_skills_is_general() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(dir.path(), ONE_ROW, &[("a.md", &c1(GOOD))]);
        let item = read(&p, dir.path()).unwrap().items.remove(0);
        assert_eq!(item.task.category, Some(Category::General));
        assert!(item.category_defaulted);
    }

    fn labelled(name: &str, categories: &[Category]) -> Teammate {
        let mut t = Roster::builtin().unwrap().get(name).unwrap().clone();
        t.categories = categories.to_vec();
        t
    }

    fn labelled_selector() -> Selector {
        let mut roster = Roster::builtin().unwrap();
        roster.insert_for_test(labelled("rust-developer", &[Category::Rust]));
        roster.insert_for_test(labelled("backend-developer", &[Category::Backend]));
        selector_with(roster)
    }

    const RUST_TEXT: &str = "# 01: Add a Rust crate\n\n## Goal\n\nAdd a Rust crate to the cargo workspace, test first with cargo test and cargo clippy.\n";

    fn view<'a>(category: Option<Category>, primary: Option<&'a str>) -> TicketView<'a> {
        TicketView {
            text: RUST_TEXT,
            category,
            skills: &[],
            kind: Some(WorkKind::Feature),
            primary,
        }
    }

    fn sample(category: Category, persona: &str, outside: bool, hint: Option<&str>) -> Shortlist {
        Shortlist {
            category,
            unlabelled_hint: hint.map(str::to_string),
            persona: Some(persona.into()),
            outside,
            picks: vec![
                Pick {
                    name: "staff-engineer".into(),
                    score: 12.0,
                },
                Pick {
                    name: "refactor-guru".into(),
                    score: 9.44,
                },
            ],
            generic: Some("sonnet".into()),
            hits: Vec::new(),
        }
    }

    #[test]
    fn fu_b06_the_shortlist_line_has_the_exact_format() {
        let plain = sample(Category::Rust, "rust-developer", false, None);
        assert_eq!(
            plain.line("01"),
            "01 [rust] persona: rust-developer | shortlist: staff-engineer (12.0), refactor-guru (9.4) | generic: sonnet"
        );
        let outside = sample(Category::Product, "backend-developer", true, None);
        assert_eq!(
            outside.line("T-4"),
            "T-4 [product] persona: backend-developer (outside category product) | shortlist: staff-engineer (12.0), refactor-guru (9.4) | generic: sonnet"
        );
        let mut warned = sample(Category::General, "sonnet", false, Some("rust"));
        warned.picks.clear();
        warned.generic = None;
        assert_eq!(
            warned.line("03"),
            "03 [general] WARN: no **Category:** or **Skills:** (hint: rust) | persona: sonnet | shortlist: none | generic: none"
        );
    }

    #[test]
    fn fu_b06_the_shortlist_holds_in_category_teammates_and_the_cheapest_generic() {
        let list =
            labelled_selector().shortlist(&view(Some(Category::Rust), Some("rust-developer")));
        assert_eq!(list.category, Category::Rust);
        assert_eq!(list.unlabelled_hint, None);
        assert_eq!(
            list.picks.first().map(|p| p.name.as_str()),
            Some("rust-developer"),
            "{list:?}"
        );
        assert!(
            list.picks.iter().all(|p| p.name == "rust-developer"),
            "{list:?}"
        );
        assert_eq!(list.generic.as_deref(), Some("sonnet"));
        assert_eq!(
            list.hits
                .iter()
                .map(|h| (h.result_id.as_str(), h.hit_class))
                .collect::<Vec<_>>(),
            [
                ("rust-developer", Some(SearchHitClass::Eligible)),
                ("sonnet", Some(SearchHitClass::Fallback)),
            ],
            "the hits name each offered teammate with its class"
        );
        assert_eq!(list.hits[0].score, list.picks[0].score);
        assert!(!list.outside);
        let report = TicketView {
            kind: Some(WorkKind::Report),
            ..view(Some(Category::Rust), None)
        };
        let list = labelled_selector().shortlist(&report);
        assert_eq!(
            list.picks,
            Vec::new(),
            "an implementation teammate fits no report"
        );
        assert_eq!(
            list.generic, None,
            "no generic of the ladder has a report phase"
        );
    }

    #[test]
    fn fu_b06_a_ticket_with_no_category_and_no_skills_gets_a_warning_hint() {
        let list = labelled_selector().shortlist(&view(None, Some("sonnet")));
        assert_eq!(list.category, Category::General);
        let hint = list
            .unlabelled_hint
            .expect("a ticket with no labels has a hint");
        assert!(hint == "none" || Category::parse(&hint).is_ok(), "{hint}");
        let skills = ["tdd".to_string()];
        let named = TicketView {
            skills: &skills,
            ..view(None, Some("sonnet"))
        };
        assert_eq!(labelled_selector().shortlist(&named).unlabelled_hint, None);
    }

    #[test]
    fn fu_b07_a_specialist_outside_the_category_is_noted_and_kept() {
        let selector = labelled_selector();
        let outside = selector.shortlist(&view(Some(Category::Rust), Some("backend-developer")));
        assert!(outside.outside);
        assert_eq!(
            outside.outside_notice().as_deref(),
            Some("persona backend-developer is outside category rust")
        );
        let generic = selector.shortlist(&view(Some(Category::Rust), Some("sonnet")));
        assert_eq!(generic.outside_notice(), None);
        let general = selector.shortlist(&view(Some(Category::General), Some("backend-developer")));
        assert_eq!(general.outside_notice(), None);
    }

    fn rust_ticket(persona_line: &str) -> String {
        format!("# 01: Add a Rust crate\n\n<!-- horch-ticket: 1 -->\n{persona_line}**Kind:** feature\n**Category:** rust\n**Check:** `true`\n**Own:** `src/a.rs`\n\n## Goal\n\nAdd a Rust crate to the cargo workspace.\n")
    }

    fn rust_map(dir: &Path, ticket: &str) -> PathBuf {
        write_map(
            dir,
            "| # | Title |\n|---|---|\n| 01 | [A](a.md) |\n",
            &[("a.md", ticket)],
        )
    }

    #[test]
    fn fu_b05_an_unknown_primary_or_fallback_persona_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = rust_map(
            dir.path(),
            &rust_ticket("**Persona:** primary `nobody`, fallback `ghost`\n"),
        );
        let problems = check(&p, dir.path()).unwrap().1;
        let texts: Vec<String> = problems.iter().map(Problem::to_string).collect();
        assert_eq!(
            texts,
            vec![
                "tickets/a.md:4: ticket 1 names the primary persona 'nobody', which is not in the roster; list the teammates with horch teammates",
                "tickets/a.md:4: ticket 1 names the fallback persona 'ghost', which is not in the roster; list the teammates with horch teammates",
            ]
        );
        assert!(read(&p, dir.path()).is_err());
        let p = rust_map(
            dir.path(),
            &rust_ticket("**Persona:** primary `rust-developer`, fallback `opus`\n"),
        );
        assert_eq!(check(&p, dir.path()).unwrap().1, Vec::<Problem>::new());
    }

    #[test]
    fn a_map_with_a_choice_that_this_computer_cannot_start_is_refused_at_its_line() {
        let dir = tempfile::tempdir().unwrap();
        let persona = "**Persona:** primary `rust-developer`, fallback `opus`\n";
        let p = rust_map(
            dir.path(),
            &rust_ticket(&format!(
                "{persona}**Runs on:** fallback harness `codex` model `sol`\n"
            )),
        );
        assert_eq!(check(&p, dir.path()).unwrap().1, Vec::<Problem>::new());
        let without_codex = selector_on(
            Roster::builtin().unwrap(),
            ThisComputer::new(Box::new(|| Computer {
                installed: vec![HarnessKind::Claude],
                listed: Vec::new(),
                unlisted: Vec::new(),
            })),
        );
        let (_, problems) = super::check(&p, dir.path(), &without_codex).unwrap();
        let texts: Vec<String> = problems.iter().map(Problem::to_string).collect();
        assert_eq!(
            texts,
            ["tickets/a.md:5: Runs on, fallback opus: codex is not on this computer; install it, or choose another harness"]
        );
    }

    #[test]
    fn fu_b07_the_map_keeps_an_outside_persona_and_records_the_notice() {
        let dir = tempfile::tempdir().unwrap();
        let p = rust_map(
            dir.path(),
            &rust_ticket("**Persona:** primary `backend-developer`\n"),
        );
        let item = super::read(&p, dir.path(), &labelled_selector())
            .unwrap()
            .items
            .remove(0);
        assert_eq!(item.task.primary, "backend-developer");
        assert_eq!(
            item.shortlist.outside_notice().as_deref(),
            Some("persona backend-developer is outside category rust")
        );
    }

    #[test]
    fn fu_b16_a_missing_persona_is_refused_with_the_candidates() {
        let dir = tempfile::tempdir().unwrap();
        let p = rust_map(dir.path(), &rust_ticket(""));
        let (_, problems) = super::check(&p, dir.path(), &labelled_selector()).unwrap();
        let persona = problems
            .iter()
            .find(|p| {
                p.problem
                    .starts_with("the field block has no **Persona:** field")
            })
            .map(Problem::to_string)
            .unwrap_or_else(|| panic!("{problems:?}"));
        assert!(
            persona.starts_with(
                "tickets/a.md:3: the field block has no **Persona:** field; shortlist: "
            ) && persona.contains("rust-developer (")
                && persona.ends_with(" | generic: sonnet"),
            "{persona}"
        );
        let unversioned = "# 01: Add a Rust crate\n\n**Category:** rust\n\n## Goal\n\nAdd a Rust crate to the cargo workspace.\n";
        let p = rust_map(dir.path(), unversioned);
        let err = format!(
            "{:#}",
            super::read(&p, dir.path(), &labelled_selector()).unwrap_err()
        );
        assert!(
            err.contains("ticket 1 names no primary persona: add a **Persona:** line; shortlist: ")
                && err.contains("rust-developer (")
                && err.ends_with(" | generic: sonnet"),
            "{err}"
        );
    }

    #[test]
    fn fu_b16_the_auto_persona_path_picks_the_top_candidate_and_the_generic() {
        let list = labelled_selector().shortlist(&view(Some(Category::Rust), None));
        assert_eq!(
            auto_persona(&list, true),
            Some(("rust-developer".to_string(), Some("sonnet".to_string())))
        );
        assert_eq!(auto_persona(&list, AUTO_PERSONA_ENABLED), None);
        let empty = Shortlist {
            picks: Vec::new(),
            ..list
        };
        assert_eq!(auto_persona(&empty, true), None);
    }

    struct PushingRun {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        git: Git,
        run: Run,
    }

    impl PushingRun {
        fn new() -> PushingRun {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().canonicalize().unwrap().join("repo");
            std::fs::create_dir(&root).unwrap();
            let git = Git::new("git");
            git.run(&root, &["init", "-q", "-b", "fleet/r1"]).unwrap();
            for (key, value) in [("user.name", "t"), ("user.email", "t@t")] {
                git.run(&root, &["config", key, value]).unwrap();
            }
            git.run(&root, &["commit", "-q", "--allow-empty", "-m", "init"])
                .unwrap();
            let mut store = Store::open(&tmp.path().join("ledger.sqlite3")).unwrap();
            let new = NewRun {
                slug: "r1".into(),
                run_branch: Some("fleet/r1".into()),
                remote: Some("origin".into()),
                ..NewRun::default()
            };
            let run = store.immediate(|tx| runs::create(tx, &root, &new)).unwrap();
            PushingRun {
                _tmp: tmp,
                root,
                git,
                run,
            }
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn commit(&self, file: &str) {
            self.git.run(&self.root, &["add", "--", file]).unwrap();
            self.git
                .run(&self.root, &["commit", "-q", "-m", file])
                .unwrap();
        }

        fn refusal_of(&self, private: &str) -> Option<String> {
            let text =
                format!("# Map\n{private}\n\n| # | Title |\n|---|---|\n| 01 | [A](a.md) |\n");
            let path = write_map(&self.root, &text, &[("a.md", PERSONA)]);
            let map = read(&path, &self.root).unwrap();
            let problem = map.push_problem(&self.run, &self.git, &self.root).unwrap();
            problem.map(|p| p.to_string())
        }

        fn refuses(&self) -> bool {
            self.refusal_of("Private: `notes/a.md`").is_some()
        }
    }

    #[test]
    fn a_private_file_that_git_does_not_ignore_cannot_go_into_a_run_that_pushes() {
        let mut w = PushingRun::new();
        w.write(".git/info/exclude", "notes/\n");
        let refusal = w.refusal_of("Private: `notes/a.md`, `docs/b.md`").unwrap();
        assert!(
            refusal.starts_with("tickets/MAP.md:2: ")
                && refusal.contains("git does not ignore docs/b.md on fleet/r1"),
            "{refusal}"
        );
        assert_eq!(w.refusal_of(""), None);
        w.run.remote = None;
        assert_eq!(w.refusal_of("Private: `docs/b.md`"), None);
    }

    #[test]
    fn a_private_file_can_go_into_a_run_that_pushes_when_the_run_branch_ignores_it() {
        let w = PushingRun::new();
        w.write("notes/.gitignore", "*.md\n");
        assert!(w.refuses(), "the rule is not in a commit");
        w.git
            .run(&w.root, &["checkout", "-q", "-b", "main"])
            .unwrap();
        w.commit("notes/.gitignore");
        assert!(w.refuses(), "the rule is only on main");
        w.git.run(&w.root, &["checkout", "-q", "fleet/r1"]).unwrap();
        w.git
            .run(&w.root, &["merge", "-q", "--ff-only", "main"])
            .unwrap();
        assert!(!w.refuses(), "the rule is on the run branch");
    }

    #[test]
    fn a_private_file_that_git_tracks_in_spite_of_a_rule_cannot_go_into_a_run_that_pushes() {
        let w = PushingRun::new();
        w.write("notes/a.md", "old\n");
        w.commit("notes/a.md");
        w.write(".git/info/exclude", "notes/\n");
        assert!(w.refuses());
    }

    #[test]
    fn a_private_line_that_names_no_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_map(
            dir.path(),
            "Private: yes\n\n| # | Title |\n|---|---|\n| 01 | [A](a.md) |\n",
            &[("a.md", PERSONA)],
        );
        assert_eq!(
            read(&p, dir.path()).unwrap_err().to_string(),
            "tickets/MAP.md:1: Private names no backticked path"
        );
    }
}
