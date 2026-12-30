use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Args;
use horch::project::project_facts;
use horch_core::digest;
use horch_core::routing::runs_on::{Computer, ThisComputer};
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::search::{SearchRequest, Searcher};
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::contention::git_history::{scan_project_window, GodFileHistory};
use horch_core::taskledger::contention::load_god_file_history;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::map;
use horch_core::taskledger::map::report::{self, ParallelismReport};
use horch_core::taskledger::model::{Actor, EventKind, RunFileKind, WorktreeMode};
use horch_core::taskledger::runs::Run;
use horch_core::taskledger::searches::NewHit;
use horch_core::taskledger::store::begin_write;
use horch_core::taskledger::tasks::{self, NewTask, Task};
use horch_core::taskledger::util::{self, About};
use horch_core::taskledger::{self, Store};
use rusqlite::Connection;
use serde::Serialize;
use tempfile::TempDir;

use super::queue_cmd::{
    cwd_or_root, note_choices, record_shortlist, record_ticket, refuse_approval_by_a_worker,
    warn_missing_reviews, warn_no_review_for,
};
use super::{exit_of, json, project_root, resolve_run, RunArg};
use crate::cmd::agentlist::cached_view;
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
    /// horch reads the map from the run branch, or from the project folder when
    /// the run branch does not have it.
    #[arg(long, value_name = "T-n", conflicts_with = "again")]
    into: Option<String>,
    /// With --into: the answer of the operator to the gate of the ticket, word
    /// for word. A ticket that waits at a gate needs it. Each queued ticket
    /// shows it in its claim.
    #[arg(long, value_name = "TEXT", requires = "into")]
    answer: Option<String>,
    /// With --dry-run: print the problems and the shortlists as JSON.
    #[arg(long)]
    json: bool,
}

pub(super) fn answer_dry_run(ctx: &RuntimeContext, args: &AddMapArgs) -> Result<Option<ExitCode>> {
    if args.dry_run {
        return add_map_dry_run(ctx, args).map(Some);
    }
    if args.json {
        bail!("horch ledger add-map --json needs --dry-run");
    }
    Ok(None)
}

fn add_map_dry_run(ctx: &RuntimeContext, args: &AddMapArgs) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let selector = selector(ctx, &root)?;
    let (source, history, expansion) = match args.into {
        None => {
            let source = MapSource::in_folder(cwd_or_root(ctx, &root).join(&args.map), &root);
            (source, history_from_existing_ledger(ctx, &root)?, None)
        }
        Some(_) => {
            let store = taskledger::open_existing(ctx)?
                .context("there is no task ledger, so there is no ticket to expand")?;
            let run = resolve_run(ctx, &store, &args.run)?;
            let source = MapSource::of_expansion(ctx, &root, &run, &args.map)?;
            let history = project_history(ctx, &store, &root)?;
            (source, history, Some((store, run)))
        }
    };
    let (parsed, mut problems, report) =
        map::check_with_history(&source.path, &source.root, &selector, &history)?;
    problems.extend(source.tickets_outside(&parsed.items));
    let existing = match expansion {
        None => run_that_exists(ctx, args)?,
        Some(_) => None,
    };
    if let Some((_, run)) = expansion.as_ref().or(existing.as_ref()) {
        problems.extend(push_problem(ctx, &root, &parsed, run)?);
    }
    if let (Some((store, run)), true) = (&expansion, problems.is_empty()) {
        let map = map::read_with_history(&source.path, &source.root, &selector, &history)?;
        problems = expansion_problems(store, run, args, &source, map)?;
    }
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    let reviewed = expansion.filter(|_| problems.is_empty()).or(existing);
    if let Some((store, run)) = &reviewed {
        warn_tickets_without_review(store, run, args, &parsed.items)?;
    }
    if args.json {
        let report = DryRunReport::new(&source, &parsed.items, &problems, &report);
        json(&report)?;
    } else {
        print_dry_run(&source, &parsed.items, &problems, &report);
    }
    Ok(exit_of(problems.is_empty()))
}

fn run_that_exists(ctx: &RuntimeContext, args: &AddMapArgs) -> Result<Option<(Store, Run)>> {
    let Some(store) = taskledger::open_existing_read_only(ctx)? else {
        return Ok(None);
    };
    match resolve_run(ctx, &store, &args.run) {
        Ok(run) => Ok(Some((store, run))),
        Err(no_run) => {
            eprintln!("horch ledger: NOTE: horch did not check that a run reviews the code of these tickets: {no_run:#}");
            Ok(None)
        }
    }
}

fn push_problem(
    ctx: &RuntimeContext,
    root: &Path,
    map: &map::Map,
    run: &Run,
) -> Result<Option<map::Problem>> {
    map.push_problem(run, &Git::new(&ctx.bins.harness.git), root)
}

fn warn_tickets_without_review(
    store: &Store,
    run: &Run,
    args: &AddMapArgs,
    items: &[map::MapItem],
) -> Result<()> {
    let raises_every_ticket = match &args.into {
        Some(key) => tasks::resolve(store.conn(), &run.run_id, key)?.asks_for_review(),
        None => false,
    };
    let asking = items
        .iter()
        .filter(|item| raises_every_ticket || item.task.asks_for_review())
        .map(|item| format!("ticket {}", item.row_key))
        .collect();
    warn_no_review_for(run, asking);
    Ok(())
}

fn expansion_problems(
    store: &Store,
    run: &Run,
    args: &AddMapArgs,
    source: &MapSource,
    mut map: map::Map,
) -> Result<Vec<map::Problem>> {
    isolate_review_loops(&mut map.items);
    let plan = plan_files(source, map.spec_ref.as_deref(), run);
    let never_committed = begin_write(store.conn())?;
    let queued = plan.and_then(|_| queue_items(&never_committed, run, args, new_tasks(map)));
    let Err(refusal) = queued else {
        return Ok(Vec::new());
    };
    let refusal = format!("{refusal:#}").replace("Nothing was queued.", "");
    Ok(refusal
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|problem| map::Problem {
            file: args.map.display().to_string(),
            line: 1,
            problem: problem.to_string(),
        })
        .collect())
}

fn new_tasks(map: map::Map) -> Vec<(String, NewTask)> {
    map.items.into_iter().map(|i| (i.key, i.task)).collect()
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
    source: &MapSource,
    items: &[map::MapItem],
    problems: &[map::Problem],
    report: &ParallelismReport,
) {
    let path = &source.path;
    if let Some(line) = &source.line {
        output::println(line);
    }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<BranchRow<'a>>,
    problems: Vec<ProblemRow<'a>>,
    shortlists: Vec<ShortlistRow<'a>>,
    report: &'a ParallelismReport,
}

#[derive(Serialize)]
struct BranchRow<'a> {
    run_branch: &'a str,
    commit: &'a str,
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
        source: &'a MapSource,
        items: &'a [map::MapItem],
        problems: &'a [map::Problem],
        report: &'a ParallelismReport,
    ) -> Self {
        DryRunReport {
            schema_version: 1,
            map_path: source.path.display().to_string(),
            source: source.copy.as_ref().map(|copy| BranchRow {
                run_branch: &copy.branch,
                commit: &copy.commit,
            }),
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
    let selector = selector(ctx, &root)?;
    let history = project_history(ctx, store, &root)?;
    let run = run_to_change(ctx, store, &args.run)?;
    let source = match args.into {
        Some(_) => MapSource::of_expansion(ctx, &root, &run, &args.map)?,
        None => MapSource::in_folder(cwd_or_root(ctx, &root).join(&args.map), &root),
    };
    let mut parsed = map::read_with_history(&source.path, &source.root, &selector, &history)?;
    if args.into.is_none() {
        let new = parsed.items.iter().map(|item| &item.task);
        refuse_approval_by_a_worker(ctx, store, new)?;
    }
    if let Some(outside) = source.tickets_outside(&parsed.items).first() {
        bail!("{outside}. Nothing was queued.");
    }
    if let Some(problem) = push_problem(ctx, &root, &parsed, &run)? {
        bail!("{problem}. Nothing was queued.");
    }
    let isolated = isolate_review_loops(&mut parsed.items);
    let report = report::analyze_map(&parsed, &history);
    warn_default_categories(ctx, selector.catalog(), &parsed.items);
    warn_outside_category(&parsed.items);
    let plan = plan_files(&source, parsed.spec_ref.as_deref(), &run)?;
    let offers: HashMap<String, Vec<NewHit>> = parsed
        .items
        .iter()
        .map(|i| (i.task.task_file.clone(), i.shortlist.hits.clone()))
        .collect();
    let items = new_tasks(parsed);
    let (added, expanded) = store.immediate(|tx| {
        let (added, expanded) = queue_items(tx, &run, args, items)?;
        record_plan_files(tx, &run, &plan)?;
        for task in &added {
            record_ticket(tx, &run, task, source.copy.as_ref())?;
        }
        Ok((added, expanded))
    })?;
    for task in &added {
        if let Some(hits) = task.task_file.as_ref().and_then(|file| offers.get(file)) {
            record_shortlist(ctx, store, task, hits);
        }
    }
    if let Some(line) = &source.line {
        output::println(line);
    }
    print_queued(&source.path, &added, &report);
    note_choices(ctx, &added, selector.roster());
    warn_missing_reviews(&run, &added);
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
    let expanded = tasks::resolve(conn, &run.run_id, key)?.expand_into(
        conn,
        run,
        items,
        args.answer.as_deref(),
    )?;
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
    let selector = map::Selector::new(catalog, roster, Some(project_facts(root)))?;
    Ok(selector.on(this_computer(ctx)))
}

pub(in crate::cmd) fn this_computer(ctx: &RuntimeContext) -> ThisComputer {
    let ctx = ctx.clone();
    ThisComputer::new(Box::new(move || {
        Computer::read(&ctx, cached_view(&ctx).as_ref())
    }))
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

pub(super) struct LandedTicket {
    pub(super) copy: RunBranchCopy,
    pub(super) text: String,
    pub(super) source: String,
}

impl LandedTicket {
    pub(super) fn read(ctx: &RuntimeContext, run: &Run, task: &Task) -> Result<LandedTicket> {
        let file = task.task_file.as_deref().unwrap_or_default();
        let copy = RunBranchCopy::of_run(ctx, Path::new(&run.project_root), run)?
            .with_context(|| format!("run {} has no run branch to read {file} from", run.slug))?;
        if !copy.has(file) {
            bail!("{file} is not on {}; nothing changed", copy.place());
        }
        copy.check_out_tickets(&[file.to_string()])?;
        Ok(LandedTicket {
            text: copy.read(file)?,
            source: format!("Read {file} from {}.", copy.place()),
            copy,
        })
    }
}

struct MapSource {
    path: PathBuf,
    root: PathBuf,
    copy: Option<RunBranchCopy>,
    line: Option<String>,
}

impl MapSource {
    fn in_folder(path: PathBuf, root: &Path) -> MapSource {
        MapSource {
            path,
            root: root.to_path_buf(),
            copy: None,
            line: None,
        }
    }

    fn of_expansion(ctx: &RuntimeContext, root: &Path, run: &Run, map: &Path) -> Result<MapSource> {
        let cwd = cwd_or_root(ctx, root);
        let path = cwd.join(map);
        let copy = RunBranchCopy::of_run(ctx, root, run)?;
        let place = copy.as_ref().map(RunBranchCopy::place);
        let name = name_in_repository(&Git::new(&ctx.bins.harness.git), &cwd, root, &path);
        if let Some((copy, name)) = copy.zip(name).filter(|(copy, name)| copy.has(name)) {
            copy.check_out_map(&name)?;
            return Ok(MapSource {
                path: copy.root.join(&name),
                root: copy.root.clone(),
                line: Some(format!("Read {name} from {}.", copy.place())),
                copy: Some(copy),
            });
        }
        let shown = path.display();
        if !path.is_file() {
            bail!(
                "the ticket map is in neither place: {}, and there is no file {shown}. Nothing was queued.",
                place.map_or_else(
                    || format!("run {} has no run branch", run.slug),
                    |place| format!("{place} does not have it")
                )
            );
        }
        let why = run
            .run_branch
            .as_ref()
            .filter(|_| place.is_some())
            .map_or_else(
                || format!("run {} has no run branch", run.slug),
                |branch| format!("the run branch {branch} does not have it"),
            );
        Ok(MapSource {
            line: Some(format!("Read {shown} from the project folder: {why}.")),
            ..MapSource::in_folder(path.clone(), root)
        })
    }

    fn tickets_outside(&self, items: &[map::MapItem]) -> Vec<map::Problem> {
        let Some(copy) = &self.copy else {
            return Vec::new();
        };
        items
            .iter()
            .filter(|item| Path::new(&item.task.task_file).is_absolute())
            .map(|item| map::Problem {
                file: self.path.display().to_string(),
                line: 1,
                problem: format!(
                    "ticket {} links {}, which is not a file of {}. Link it relative to the map",
                    item.key,
                    item.task.task_file,
                    copy.place()
                ),
            })
            .collect()
    }

    fn spec_file(&self, spec_ref: &str, run: &Run) -> String {
        let spec = spec_ref.split('#').next().unwrap_or(spec_ref);
        let landed = self.copy.as_ref().and_then(|copy| {
            let name = slash_path(Path::new(spec).strip_prefix(&run.project_root).ok()?);
            copy.has(&name).then(|| copy.root.join(name))
        });
        landed.map_or_else(|| spec.to_string(), |path| path.display().to_string())
    }

    fn check_out_plan(&self, spec: Option<&str>, run: &Run) -> Result<()> {
        let Some(copy) = &self.copy else {
            return Ok(());
        };
        let map = self.path.strip_prefix(&self.root)?;
        let plan = plan_folder(&self.root, &self.path, run);
        let plan = slash_path(plan.strip_prefix(&self.root)?);
        let beside_map = spec.map(|spec| slash_path(&map.with_file_name(spec)));
        let in_root = spec.map(|spec| {
            let spec = Path::new(spec);
            slash_path(spec.strip_prefix(&self.root).unwrap_or(spec))
        });
        let mut wanted: Vec<String> = beside_map.into_iter().chain(in_root).collect();
        let beside = |name: &String| Path::new(name).parent() == Some(Path::new(&plan));
        wanted.extend(copy.files_in(&plan).filter(beside));
        copy.check_out(&wanted)
    }
}

pub(super) struct RunBranchCopy {
    git: Git,
    branch: String,
    commit: String,
    names: BTreeSet<String>,
    root: PathBuf,
    _folder: TempDir,
}

impl RunBranchCopy {
    fn of_run(ctx: &RuntimeContext, project: &Path, run: &Run) -> Result<Option<RunBranchCopy>> {
        let git = Git::new(&ctx.bins.harness.git);
        let Some(branch) = run
            .run_branch
            .clone()
            .filter(|branch| git.branch_exists(project, branch))
        else {
            return Ok(None);
        };
        let commit = git.rev(project, &format!("refs/heads/{branch}"))?;
        let names = git
            .run(
                project,
                &["ls-tree", "-r", "-z", "--full-tree", "--name-only", &commit],
            )?
            .split('\0')
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        let folder = tempfile::Builder::new()
            .prefix("horch-run-branch-")
            .tempdir()
            .context("making a temporary folder for the files of the run branch")?;
        let root = folder.path().canonicalize()?.join("copy");
        git.run(
            project,
            &[
                "clone",
                "--quiet",
                "--shared",
                "--no-checkout",
                "--no-tags",
                "--single-branch",
                "--branch",
                &branch,
                &project.to_string_lossy(),
                &root.to_string_lossy(),
            ],
        )?;
        Ok(Some(RunBranchCopy {
            git,
            branch,
            commit,
            names,
            root,
            _folder: folder,
        }))
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(super) fn keep_ticket(
        &self,
        conn: &Connection,
        task: &Task,
        file: &str,
        text: &str,
    ) -> Result<PathBuf> {
        let kept = keep(conn, &task.run_id, file, text.as_bytes())?;
        util::event(
            conn,
            &About {
                run: Some(&task.run_id),
                task: Some(&task.task_id),
                worker: None,
            },
            Actor::Orchestrator,
            EventKind::Note,
            &format!(
                "{} has its ticket {file} from {}. Its text is kept in {}",
                task.short(),
                self.place(),
                kept.display()
            ),
        )?;
        Ok(kept)
    }

    fn place(&self) -> String {
        format!("the run branch {} at {}", self.branch, self.commit)
    }

    fn read(&self, name: &str) -> Result<String> {
        let path = self.root.join(name);
        self.real_name(&path)?;
        std::fs::read_to_string(path)
            .with_context(|| format!("reading {name} from {}", self.place()))
    }

    fn real_name(&self, file: &Path) -> Result<String> {
        let name = slash_path(file.strip_prefix(&self.root)?);
        let real = file
            .canonicalize()
            .with_context(|| format!("reading {name} from {}", self.place()))?;
        match real.strip_prefix(&self.root) {
            Ok(real) => Ok(slash_path(real)),
            Err(_) => bail!("{name} is a link to a file outside {}", self.place()),
        }
    }

    fn check_out_map(&self, map: &str) -> Result<()> {
        self.check_out(&[map.to_string()])?;
        let map = Path::new(map);
        let linked: Vec<String> = map::links(&self.read(&slash_path(map))?)
            .into_iter()
            .map(|(_, target)| slash_path(&map.with_file_name(target)))
            .filter(|name| name.ends_with(".md") && self.has(name))
            .collect();
        self.check_out_tickets(&linked)
    }

    fn check_out_tickets(&self, tickets: &[String]) -> Result<()> {
        self.check_out(tickets)?;
        let mut judged = vec!["Cargo.toml".to_string()];
        for ticket in tickets {
            let facts = map::ticket_facts(&self.read(ticket)?);
            for path in facts.own.iter().chain(&facts.breaks_down) {
                let path = Path::new(path);
                let manifests = path.ancestors().take(2).map(|dir| dir.join("Cargo.toml"));
                judged.push(slash_path(path));
                judged.extend(manifests.map(|manifest| slash_path(&manifest)));
            }
        }
        self.check_out(&judged)
    }

    fn check_out(&self, paths: &[String]) -> Result<()> {
        let files: BTreeSet<String> = paths
            .iter()
            .filter_map(|path| self.file_or_first_file_in(path))
            .map(|name| format!(":(top,literal){name}"))
            .collect();
        if files.is_empty() {
            return Ok(());
        }
        let mut args = vec!["checkout", "--quiet", &self.commit, "--"];
        args.extend(files.iter().map(String::as_str));
        self.git.run(&self.root, &args)?;
        Ok(())
    }

    fn file_or_first_file_in(&self, path: &str) -> Option<String> {
        self.names
            .get(path)
            .cloned()
            .or_else(|| self.files_in(path).next())
    }

    fn files_in(&self, folder: &str) -> impl Iterator<Item = String> + '_ {
        let inside = format!("{folder}/");
        self.names
            .range(inside.clone()..)
            .take_while(move |name| name.starts_with(&inside))
            .cloned()
    }
}

fn keep(conn: &Connection, run_id: &str, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let file = Path::new(name).file_name().unwrap_or_default();
    let relative = Path::new(&format!("run-{run_id}"))
        .join("plan")
        .join(digest::sha256_bytes(bytes).hex())
        .join(file);
    let kept = evidence::write_evidence(&evidence::root_of(conn)?, &relative, bytes)?;
    Ok(kept.path)
}

fn name_in_repository(git: &Git, cwd: &Path, root: &Path, path: &Path) -> Option<String> {
    let checkout = git
        .run(cwd, &["rev-parse", "--show-toplevel"])
        .ok()
        .and_then(|top| Path::new(&top).canonicalize().ok());
    let resolved = path.ancestors().skip(1).find_map(|folder| {
        let rest = path.strip_prefix(folder).ok()?;
        Some(folder.canonicalize().ok()?.join(rest))
    })?;
    let inside = |base: &Path| resolved.strip_prefix(base).ok().map(slash_path);
    checkout
        .as_deref()
        .and_then(inside)
        .or_else(|| inside(root))
}

fn slash_path(path: &Path) -> String {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_string_lossy()),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
    }
    parts.join("/")
}

struct PlanFile {
    kind: RunFileKind,
    path: PathBuf,
    landed: Option<String>,
    sha256: String,
}

impl PlanFile {
    fn read(kind: RunFileKind, path: &Path, copy: Option<&RunBranchCopy>) -> Result<PlanFile> {
        let landed = copy
            .filter(|copy| path.starts_with(&copy.root))
            .map(|copy| copy.real_name(path))
            .transpose()?;
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(PlanFile {
            kind,
            path: path.canonicalize()?,
            landed,
            sha256: digest::sha256_bytes(&bytes).hex(),
        })
    }
}

fn plan_files(source: &MapSource, spec_ref: Option<&str>, run: &Run) -> Result<Vec<PlanFile>> {
    let spec = spec_ref.map(|spec| source.spec_file(spec, run));
    source.check_out_plan(spec.as_deref(), run)?;
    let root = &source.root;
    let map = source.path.canonicalize()?;
    let plan = plan_folder(root, &map, run);
    let spec = spec.and_then(|spec| local_spec(root, &map, &spec));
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
        .map(|(kind, path)| PlanFile::read(kind, &path, source.copy.as_ref()))
        .collect()
}

fn plan_folder(root: &Path, map: &Path, run: &Run) -> PathBuf {
    let plans = root.join("ai_docs/plans");
    map.ancestors()
        .skip(1)
        .find(|dir| dir.parent() == Some(plans.as_path()))
        .map_or_else(|| plans.join(&run.slug), Path::to_path_buf)
}

fn local_spec(root: &Path, map: &Path, spec: &str) -> Option<PathBuf> {
    [map.parent()?, root]
        .into_iter()
        .map(|dir| dir.join(spec))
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
        let original = file.landed.as_ref().map_or_else(
            || file.path.clone(),
            |name| Path::new(&run.project_root).join(name),
        );
        let kept = file
            .landed
            .as_ref()
            .map(|name| keep(conn, &run.run_id, name, &std::fs::read(&file.path)?))
            .transpose()?;
        evidence::record_run_file(
            conn,
            &NewRunFile {
                run_id: &run.run_id,
                task_id: None,
                worker_id: None,
                kind: file.kind,
                original_path: &original,
                evidence_path: kept.as_deref(),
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
