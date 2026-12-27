use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Args;
use horch::project::project_facts;
use horch_core::digest;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::git_history::{scan_project_window, GodFileHistory};
use horch_core::taskledger::contention::load_god_file_history;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::map;
use horch_core::taskledger::map::report::{self, ParallelismReport};
use horch_core::taskledger::model::{Actor, RunFileKind, WorktreeMode};
use horch_core::taskledger::runs::Run;
use horch_core::taskledger::searches::NewHit;
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::{self, Store};
use rusqlite::Connection;
use serde::Serialize;

use super::queue_cmd::{cwd_or_root, record_shortlist, record_ticket};
use super::{exit_of, json, project_root, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::{load_roster_unwarned, taskledger_wake};
use crate::output;

#[derive(Args)]
pub struct AddMapArgs {
    map: PathBuf,
    #[command(flatten)]
    run: RunArg,
    /// Check the map and its tickets; queue nothing. Exit 1 on a problem.
    #[arg(long)]
    pub(super) dry_run: bool,
    /// Queue a ticket again that is already a task in the run.
    #[arg(long)]
    again: bool,
    /// Queue the tickets of the map in place of this fan-out ticket, and end it.
    #[arg(long, value_name = "T-n", conflicts_with_all = ["dry_run", "again"])]
    into: Option<String>,
    /// With --dry-run: print the problems and the shortlists as JSON.
    #[arg(long)]
    json: bool,
}

pub(super) fn answer_dry_run(ctx: &RuntimeContext, args: &AddMapArgs) -> Result<Option<ExitCode>> {
    if args.dry_run {
        return add_map_dry_run(ctx, &args.map, args.json).map(Some);
    }
    if args.json {
        bail!("horch ledger add-map --json needs --dry-run");
    }
    Ok(None)
}

fn add_map_dry_run(ctx: &RuntimeContext, path: &Path, as_json: bool) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let path = cwd_or_root(ctx, &root).join(path);
    let selector = selector(ctx, &root)?;
    let history = history_from_existing_ledger(ctx, &root)?;
    let (parsed, problems, report) = map::check_with_history(&path, &root, &selector, &history)?;
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    if as_json {
        json(&DryRunReport::new(&path, &parsed.items, &problems, &report))?;
    } else {
        print_dry_run(&path, &parsed.items, &problems, &report);
    }
    Ok(exit_of(problems.is_empty()))
}

fn history_from_existing_ledger(ctx: &RuntimeContext, root: &Path) -> Result<GodFileHistory> {
    match taskledger::open_existing_read_only(ctx)? {
        Some(store) => project_history(ctx, &store, root),
        None => Ok(GodFileHistory {
            git: scan_project_window(root, None, &[])?,
            ..GodFileHistory::default()
        }),
    }
}

fn project_history(ctx: &RuntimeContext, store: &Store, root: &Path) -> Result<GodFileHistory> {
    load_god_file_history(store.conn(), root, Some(&ctx.paths.state_root))
        .context("reading the past runs of the project for the god-file evidence")
}

fn print_dry_run(
    path: &Path,
    items: &[map::MapItem],
    problems: &[map::Problem],
    report: &ParallelismReport,
) {
    for p in problems {
        output::println(&p.to_string());
    }
    for item in items {
        output::println(&item.shortlist.line(&item.row_key));
    }
    output::print(&report::render_parallelism_report(report));
    if problems.is_empty() {
        output::println(&format!(
            "{} tickets in {} follow the ticket format. Nothing was queued.",
            items.len(),
            path.display()
        ));
    } else {
        output::println(&format!(
            "{} problems in {}. Nothing was queued.",
            problems.len(),
            path.display()
        ));
    }
}

#[derive(Serialize)]
struct DryRunReport<'a> {
    schema_version: u32,
    map_path: String,
    problems: Vec<ProblemRow<'a>>,
    shortlists: Vec<ShortlistRow<'a>>,
    report: &'a ParallelismReport,
}

#[derive(Serialize)]
struct ProblemRow<'a> {
    file: &'a str,
    line: usize,
    problem: &'a str,
}

#[derive(Serialize)]
struct ShortlistRow<'a> {
    key: &'a str,
    category: &'a str,
    persona: Option<&'a str>,
    outside: bool,
    unlabelled_hint: Option<&'a str>,
    picks: Vec<PickRow<'a>>,
    generic: Option<&'a str>,
}

#[derive(Serialize)]
struct PickRow<'a> {
    name: &'a str,
    score: f64,
}

impl<'a> DryRunReport<'a> {
    fn new(
        path: &Path,
        items: &'a [map::MapItem],
        problems: &'a [map::Problem],
        report: &'a ParallelismReport,
    ) -> Self {
        DryRunReport {
            schema_version: 1,
            map_path: path.display().to_string(),
            problems: problems.iter().map(ProblemRow::from).collect(),
            shortlists: items.iter().map(ShortlistRow::from).collect(),
            report,
        }
    }
}

impl<'a> From<&'a map::Problem> for ProblemRow<'a> {
    fn from(p: &'a map::Problem) -> Self {
        ProblemRow {
            file: &p.file,
            line: p.line,
            problem: &p.problem,
        }
    }
}

impl<'a> From<&'a map::MapItem> for ShortlistRow<'a> {
    fn from(item: &'a map::MapItem) -> Self {
        let shortlist = &item.shortlist;
        ShortlistRow {
            key: &item.row_key,
            category: shortlist.category.as_str(),
            persona: shortlist.persona.as_deref(),
            outside: shortlist.outside,
            unlabelled_hint: shortlist.unlabelled_hint.as_deref(),
            picks: shortlist.picks.iter().map(PickRow::from).collect(),
            generic: shortlist.generic.as_deref(),
        }
    }
}

impl<'a> From<&'a map::Pick> for PickRow<'a> {
    fn from(pick: &'a map::Pick) -> Self {
        PickRow {
            name: &pick.name,
            score: pick.score,
        }
    }
}

pub(super) fn add_map(
    ctx: &RuntimeContext,
    store: &mut Store,
    args: &AddMapArgs,
) -> Result<ExitCode> {
    debug_assert!(
        !args.dry_run,
        "run() answers a dry run before it opens the ledger"
    );
    let root = project_root(ctx)?;
    let path = cwd_or_root(ctx, &root).join(&args.map);
    let selector = selector(ctx, &root)?;
    let history = project_history(ctx, store, &root)?;
    let mut parsed = map::read_with_history(&path, &root, &selector, &history)?;
    let isolated = isolate_review_loops(&mut parsed.items);
    let report = report::analyze_map(&parsed, &history);
    let run = run_to_change(ctx, store, &args.run)?;
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    let plan = plan_files(&root, &path, parsed.spec_ref.as_deref(), &run)?;
    let offers: HashMap<String, Vec<NewHit>> = parsed
        .items
        .iter()
        .map(|i| (i.task.task_file.clone(), i.shortlist.hits.clone()))
        .collect();
    let items: Vec<(String, NewTask)> = parsed.items.into_iter().map(|i| (i.key, i.task)).collect();
    let (added, expanded) = store.immediate(|tx| {
        let (added, expanded) = queue_items(tx, &run, args, items)?;
        record_plan_files(tx, &run, &plan)?;
        for task in &added {
            record_ticket(tx, &run, task)?;
        }
        Ok((added, expanded))
    })?;
    for task in &added {
        if let Some(hits) = task.task_file.as_ref().and_then(|file| offers.get(file)) {
            record_shortlist(ctx, store, task, hits);
        }
    }
    print_queued(&path, &added, &report);
    for line in isolated.iter().chain(&expanded) {
        output::println(line);
    }
    taskledger_wake::gate_ready_wake(ctx, store, &run);
    Ok(ExitCode::SUCCESS)
}

fn queue_items(
    conn: &Connection,
    run: &Run,
    args: &AddMapArgs,
    items: Vec<(String, NewTask)>,
) -> Result<(Vec<Task>, Vec<String>)> {
    let Some(key) = &args.into else {
        if !args.again {
            tasks::refuse_queued(conn, &run.run_id, &items)?;
        }
        let added = tasks::add_many(conn, run, &items, Actor::Orchestrator)?;
        return Ok((added, Vec::new()));
    };
    let expanded = tasks::resolve(conn, &run.run_id, key)?.expand_into(conn, run, items)?;
    let placeholder = &expanded.placeholder;
    let raised = expanded.raised.iter().map(|raised| {
        format!(
            "Ticket {}: Review raised from {} to {}, the mode of {}.",
            raised.ticket,
            raised.from,
            raised.to,
            placeholder.short()
        )
    });
    let ended = format!(
        "{} is done: {}.",
        placeholder.short(),
        placeholder.summary.as_deref().unwrap_or_default()
    );
    let lines = raised.chain([ended]).collect();
    Ok((expanded.tasks, lines))
}

fn isolate_review_loops(items: &mut [map::MapItem]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut left = Vec::new();
    for item in items.iter_mut() {
        let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
        if map::ticket_facts(text).review_loop.is_none() {
            continue;
        }
        let Some(group) = item.task.worktree_group.take() else {
            continue;
        };
        item.task.worktree_mode = WorktreeMode::Worktree;
        lines.push(format!(
            "Ticket {} has a Loop, so it gets its own worktree and not the shared worktree {group}.",
            item.key
        ));
        left.push(group);
    }
    for group in left {
        let mut members = items
            .iter_mut()
            .filter(|item| item.task.worktree_group.as_ref() == Some(&group));
        if let (Some(last), None) = (members.next(), members.next()) {
            last.task.worktree_group = None;
            last.task.worktree_mode = WorktreeMode::Worktree;
        }
    }
    lines
}

fn print_queued(path: &Path, added: &[Task], report: &ParallelismReport) {
    for t in added {
        output::println(&format!(
            "{} queued for {}: {}.",
            t.short(),
            t.claimable_by.as_deref().unwrap_or("?"),
            t.title
        ));
    }
    output::print(&report::render_add_map_judgement_summary(report));
    output::println(&format!(
        "{} tasks queued from {}.",
        added.len(),
        path.display()
    ));
}

pub(super) fn selector(ctx: &RuntimeContext, root: &Path) -> Result<map::Selector> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = load_roster_unwarned(ctx, None)?;
    map::Selector::new(catalog, roster, Some(project_facts(root)))
}

fn warn_default_categories(ctx: &RuntimeContext, catalog: &SkillCatalog, items: &[map::MapItem]) {
    for item in items.iter().filter(|i| i.category_defaulted) {
        let text = item.task.ticket_snapshot.as_deref().unwrap_or_default();
        eprintln!(
            "WARN ticket {} names no **Category:** and no skill with a category, so its category is general; {}.",
            item.key,
            top_search_category(ctx, catalog, text)
        );
    }
}

fn top_search_category(ctx: &RuntimeContext, catalog: &SkillCatalog, text: &str) -> String {
    let searcher = load_roster_unwarned(ctx, None).and_then(|roster| {
        Inputs::load(SkillsFrom::Catalog(catalog), TeammatesFrom::Roster(&roster))
    });
    let top = searcher
        .ok()
        .and_then(|inputs| {
            Searcher::new(&inputs)
                .search(&SearchRequest::new(text))
                .ok()
        })
        .and_then(|r| r.skills.into_iter().next());
    match top {
        Some(hit) => match map::skill_category(catalog, &hit.id) {
            Some(c) => format!("the top search skill {} has category {c}", hit.id),
            None => format!("the top search skill {} has no category", hit.id),
        },
        None => "search finds no skill".into(),
    }
}

fn warn_outside_category(items: &[map::MapItem]) {
    for notice in items.iter().filter_map(|i| i.shortlist.outside_notice()) {
        eprintln!("horch ledger: {notice}");
    }
}

struct PlanFile {
    kind: RunFileKind,
    path: PathBuf,
    sha256: String,
}

impl PlanFile {
    fn read(kind: RunFileKind, path: &Path) -> Result<PlanFile> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(PlanFile {
            kind,
            path: path.canonicalize()?,
            sha256: digest::sha256_bytes(&bytes).hex(),
        })
    }
}

fn plan_files(root: &Path, map: &Path, spec_ref: Option<&str>, run: &Run) -> Result<Vec<PlanFile>> {
    let map = map.canonicalize()?;
    let plan = plan_folder(root, &map, run);
    let spec = spec_ref.and_then(|spec| local_spec(root, &map, spec));
    let named = [
        (RunFileKind::Map, Some(map)),
        (RunFileKind::Spec, spec),
        (RunFileKind::Brief, Some(plan.join("brief.md"))),
        (RunFileKind::Decisions, Some(plan.join("decisions.md"))),
    ];
    let notes = review_notes(&plan)?;
    named
        .into_iter()
        .filter_map(|(kind, path)| Some((kind, path.filter(|p| p.is_file())?)))
        .chain(notes.into_iter().map(|p| (RunFileKind::ReviewNotes, p)))
        .map(|(kind, path)| PlanFile::read(kind, &path))
        .collect()
}

fn plan_folder(root: &Path, map: &Path, run: &Run) -> PathBuf {
    let plans = root.join("ai_docs/plans");
    map.ancestors()
        .skip(1)
        .find(|dir| dir.parent() == Some(plans.as_path()))
        .map_or_else(|| plans.join(&run.slug), Path::to_path_buf)
}

fn local_spec(root: &Path, map: &Path, spec_ref: &str) -> Option<PathBuf> {
    let file = spec_ref.split('#').next()?;
    [map.parent()?, root]
        .into_iter()
        .map(|dir| dir.join(file))
        .find(|path| path.is_file())
}

fn review_notes(plan: &Path) -> Result<Vec<PathBuf>> {
    if !plan.is_dir() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(plan)
        .and_then(Iterator::collect::<std::io::Result<Vec<_>>>)
        .with_context(|| format!("reading {}", plan.display()))?;
    let mut notes: Vec<PathBuf> = entries
        .into_iter()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("review-") && name.ends_with(".md")
        })
        .map(|entry| entry.path())
        .collect();
    notes.sort();
    Ok(notes)
}

fn record_plan_files(conn: &Connection, run: &Run, files: &[PlanFile]) -> Result<()> {
    for file in files {
        evidence::record_run_file(
            conn,
            &NewRunFile {
                run_id: &run.run_id,
                task_id: None,
                worker_id: None,
                kind: file.kind,
                original_path: &file.path,
                evidence_path: None,
                sha256: &file.sha256,
            },
        )?;
    }
    Ok(())
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["add-map"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &[];
