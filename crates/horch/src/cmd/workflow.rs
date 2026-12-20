use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use horch_core::fsx;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::{Inputs, SkillsFrom, TeammatesFrom};
use horch_core::skills::workflow::{self, PhaseProgress, PlanOptions, PlannedPhase, Workflow};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::model::RunStatus;
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::{map, runs, Store};
use serde_json::json;

use crate::output;

#[derive(clap::Subcommand)]
pub enum WorkflowCommand {
    /// List every skill that ships references/workflow.md.
    List {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Print the intake questions and phases of a workflow, or write its
    /// MAP.md and 1 ticket per phase with --out.
    Plan(PlanArgs),
}

#[derive(clap::Args)]
pub struct Source {
    /// Read the skills from this directory instead of the catalog.
    #[arg(long, value_name = "PATH", hide = true)]
    skills_dir: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct PlanArgs {
    /// The id of the workflow skill.
    id: String,
    /// The target repository. Default: the current project.
    #[arg(long, value_name = "PATH")]
    repo: Option<PathBuf>,
    /// A path that the Edits: scope phases change. Repeat the flag.
    /// Default: the whole repository.
    #[arg(long, value_name = "PATH")]
    scope: Vec<String>,
    /// Write MAP.md and the tickets into this directory.
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// The command for {repo_check}. Default: the stack check of the repository.
    #[arg(long, value_name = "CMD")]
    check: Option<String>,
    /// Add these optional phases (comma-separated, or repeat the flag).
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    include: Vec<String>,
    /// Leave out these phases (comma-separated, or repeat the flag).
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    skip: Vec<String>,
    /// Print the plan and write nothing, also with --out.
    #[arg(long)]
    dry_run: bool,
    /// Print which phases of the active run are completed, active,
    /// gate-waiting, queued or unqueued.
    #[arg(long, conflicts_with_all = ["out", "dry_run", "force"])]
    next: bool,
    /// Replace an existing MAP.md in --out.
    #[arg(long, requires = "out")]
    force: bool,
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    from: Source,
}

pub fn run(ctx: &RuntimeContext, command: WorkflowCommand) -> Result<ExitCode> {
    match command {
        WorkflowCommand::List { json, from } => list(ctx, &from, json),
        WorkflowCommand::Plan(args) => plan(ctx, &args),
    }
    .map(|()| ExitCode::SUCCESS)
}

fn catalog(ctx: &RuntimeContext, from: &Source) -> Result<SkillCatalog> {
    match &from.skills_dir {
        Some(dir) => {
            let roster = super::load_roster_unwarned(ctx, None)?;
            Ok(Inputs::load(SkillsFrom::Dir(dir), TeammatesFrom::Roster(&roster))?.catalog)
        }
        None => SkillCatalog::installed(&ctx.paths.data_root),
    }
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    output::println(&serde_json::to_string_pretty(value)?);
    Ok(())
}

fn aligned(rows: &[Vec<String>]) -> String {
    let widths: Vec<usize> = (0..rows.first().map_or(0, Vec::len))
        .map(|i| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0))
        .collect();
    rows.iter()
        .map(|r| {
            let cells: Vec<String> = r
                .iter()
                .zip(&widths)
                .map(|(c, w)| format!("{c:<w$}"))
                .collect();
            format!("{}\n", cells.join("  ").trim_end())
        })
        .collect()
}

fn list(ctx: &RuntimeContext, from: &Source, json: bool) -> Result<()> {
    let catalog = catalog(ctx, from)?;
    let rows = workflow::workflow_ids(&catalog)
        .iter()
        .map(|id| {
            Ok(workflow::listing(
                &catalog,
                id,
                &workflow::load(&catalog, id)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    if json {
        return print_json(&rows);
    }
    if rows.is_empty() {
        output::println("0 workflows.");
        return Ok(());
    }
    let mut table = vec![["ID", "CATEGORY", "PHASES", "GATES", "SUMMARY"]
        .map(String::from)
        .to_vec()];
    table.extend(rows.iter().map(|r| {
        vec![
            r.id.clone(),
            r.category.clone(),
            r.phases.to_string(),
            r.gates.to_string(),
            r.summary.clone(),
        ]
    }));
    output::print(&aligned(&table));
    Ok(())
}

fn plan(ctx: &RuntimeContext, a: &PlanArgs) -> Result<()> {
    let catalog = catalog(ctx, &a.from)?;
    let wf = workflow::load(&catalog, &a.id)?;
    check_valid(ctx, &catalog, &a.id, &wf)?;
    let repo = repo_root(ctx, a.repo.as_deref())?;
    let opts = PlanOptions {
        include: a.include.clone(),
        skip: a.skip.clone(),
        scope: a.scope.clone(),
        repo_check: a
            .check
            .clone()
            .or_else(|| horch_core::roster::suggested_check(&repo))
            .or_else(|| a.next.then(|| workflow::REPO_CHECK.to_string())),
    };
    let planned = workflow::plan(&wf, &opts)?;
    if a.next {
        return next(ctx, &repo, &planned, a.json);
    }
    for w in workflow::gate_warnings(&wf, &planned) {
        eprintln!("warning: {w}");
    }
    match a.out.as_deref().filter(|_| !a.dry_run) {
        Some(out) => write(ctx, &catalog, &repo, out, a, &planned),
        None => dry_run(&wf, &planned, a.json),
    }
}

fn check_valid(
    ctx: &RuntimeContext,
    catalog: &SkillCatalog,
    id: &str,
    wf: &Workflow,
) -> Result<()> {
    let roster = super::load_roster_unwarned(ctx, None)?;
    let links = workflow::skill_links(catalog, id);
    let problems = workflow::validate_workflow(wf, &roster, catalog, &links);
    if !problems.is_empty() {
        bail!(
            "{} is not a valid workflow:\n{}",
            workflow::spec_path(id),
            problems.join("\n")
        );
    }
    Ok(())
}

fn absolute(ctx: &RuntimeContext, path: &Path) -> Result<PathBuf> {
    Ok(match path.is_absolute() {
        true => path.to_path_buf(),
        false => ctx.paths.current_dir()?.join(path),
    })
}

fn repo_root(ctx: &RuntimeContext, repo: Option<&Path>) -> Result<PathBuf> {
    match repo {
        Some(p) => {
            let p = absolute(ctx, p)?;
            p.canonicalize()
                .with_context(|| format!("--repo {}", p.display()))
        }
        None => super::taskledger::project_root(ctx),
    }
}

fn phase_row(p: &PlannedPhase) -> Vec<String> {
    let ph = &p.phase;
    vec![
        ph.id.clone(),
        ph.title.clone(),
        ph.primary.clone(),
        if p.parallel { "yes" } else { "no" }.into(),
        p.own.join(", "),
        ph.check.clone().unwrap_or_else(|| "none".into()),
        ph.blocked_by.join(", "),
        ph.gate.clone().unwrap_or_default(),
    ]
}

fn markdown_table(rows: &[Vec<String>]) -> String {
    let line = |r: &Vec<String>| format!("| {} |\n", r.join(" | "));
    let mut out = String::new();
    for (i, r) in rows.iter().enumerate() {
        out.push_str(&line(r).replace("|  |", "| |"));
        if i == 0 {
            out.push_str(&format!("|{}\n", "---|".repeat(r.len())));
        }
    }
    out
}

fn intake_text(wf: &Workflow) -> String {
    let mut out = String::from("## Intake\n\n");
    for (i, q) in wf.intake.iter().enumerate() {
        out.push_str(&format!(
            "{}. {} [gates: {}]\n",
            i + 1,
            q.text,
            q.gates.join(", ")
        ));
    }
    if !wf.skip_heuristics.is_empty() {
        out.push_str("\nSkip heuristics:\n");
        for h in &wf.skip_heuristics {
            out.push_str(&format!("- {h}\n"));
        }
    }
    out
}

fn gate_count(planned: &[PlannedPhase]) -> usize {
    planned.iter().filter(|p| p.phase.gate.is_some()).count()
}

fn dry_run(wf: &Workflow, planned: &[PlannedPhase], json: bool) -> Result<()> {
    let gates = gate_count(planned);
    if json {
        return print_json(&json!({
            "intake": wf.intake,
            "skip_heuristics": wf.skip_heuristics,
            "phases": planned,
            "gates": gates,
            "written": false,
        }));
    }
    let mut rows = vec![[
        "Id",
        "Title",
        "Persona",
        "Parallel",
        "Own",
        "Check",
        "Blocked by",
        "Gate",
    ]
    .map(String::from)
    .to_vec()];
    rows.extend(planned.iter().map(phase_row));
    output::print(&format!(
        "{}\n## Phases\n\n{}\nDry run: {} phases ({gates} gates). Nothing was written.\n",
        intake_text(wf),
        markdown_table(&rows),
        planned.len()
    ));
    Ok(())
}

fn write(
    ctx: &RuntimeContext,
    catalog: &SkillCatalog,
    repo: &Path,
    out: &Path,
    a: &PlanArgs,
    planned: &[PlannedPhase],
) -> Result<()> {
    let dir = absolute(ctx, out)?;
    if dir.join("MAP.md").exists() && !a.force {
        bail!(
            "{} exists: pass --force to replace it",
            out.join("MAP.md").display()
        );
    }
    let staged = staging_dir(&dir)?;
    let checked = write_and_check(ctx, catalog, repo, &staged, &a.id, planned);
    let placed = checked.and_then(|()| place(&staged, &dir));
    if staged.exists() {
        std::fs::remove_dir_all(&staged)
            .with_context(|| format!("removing {}", staged.display()))?;
    }
    placed?;
    report_written(&out.join("MAP.md"), planned, a.json)
}

fn staging_dir(dir: &Path) -> Result<PathBuf> {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        bail!("--out {} names no directory", dir.display());
    };
    let staged = parent.join(format!(
        ".{}.plan-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    std::fs::create_dir_all(&staged).with_context(|| format!("creating {}", staged.display()))?;
    Ok(staged)
}

fn write_and_check(
    ctx: &RuntimeContext,
    catalog: &SkillCatalog,
    repo: &Path,
    staged: &Path,
    id: &str,
    planned: &[PlannedPhase],
) -> Result<()> {
    let map_path = staged.join("MAP.md");
    fsx::write_atomic(
        &map_path,
        workflow::render_map(id, planned).as_bytes(),
        0o644,
    )?;
    for p in planned {
        let ticket = workflow::render_ticket(id, p);
        fsx::write_atomic(&staged.join(p.ticket_name()), ticket.as_bytes(), 0o644)?;
    }
    let selector = map::Selector::new(
        catalog.clone(),
        super::load_roster_unwarned(ctx, None)?,
        Some(horch::project::project_facts(repo)),
    )?;
    let (_, problems) = map::check(&map_path, repo, &selector)?;
    if !problems.is_empty() {
        let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
        bail!("the written map fails the map check:\n{}", lines.join("\n"));
    }
    Ok(())
}

fn place(staged: &Path, dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for old in earlier_plan_files(dir)? {
        std::fs::remove_file(&old).with_context(|| format!("removing {}", old.display()))?;
    }
    for entry in std::fs::read_dir(staged)? {
        let from = entry?.path();
        let to = dir.join(from.file_name().unwrap_or_default());
        std::fs::rename(&from, &to)
            .with_context(|| format!("moving {} to {}", from.display(), to.display()))?;
    }
    Ok(())
}

fn earlier_plan_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let is_md = path.extension().is_some_and(|e| e == "md");
        if is_md
            && path.is_file()
            && workflow::written_by_plan(&String::from_utf8_lossy(&std::fs::read(&path)?))
        {
            out.push(path);
        }
    }
    Ok(out)
}

fn report_written(map_path: &Path, planned: &[PlannedPhase], json: bool) -> Result<()> {
    let gates = gate_count(planned);
    if json {
        let tickets: Vec<String> = planned.iter().map(PlannedPhase::ticket_name).collect();
        return print_json(&json!({
            "map": map_path,
            "tickets": tickets,
            "gates": gates,
            "written": true,
        }));
    }
    let shown = map_path.display();
    output::println(&format!(
        "Wrote {shown} and {} tickets ({gates} gates). Run next: horch ledger add-map --dry-run {shown}",
        planned.len()
    ));
    Ok(())
}

fn run_tasks(ctx: &RuntimeContext, repo: &Path) -> Result<Option<(String, Vec<Task>)>> {
    if !ctx.paths.ledger_db.exists() {
        return Ok(None);
    }
    let store = Store::open_read_only(&ctx.paths.ledger_db)?;
    let active = runs::of_project(store.conn(), repo)?
        .iter()
        .any(|r| r.status == RunStatus::Active.as_str());
    if !active {
        return Ok(None);
    }
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string());
    let (run, _) = runs::resolve(store.conn(), repo, None, workspace.as_deref())?;
    let tasks = tasks::of_run(store.conn(), &run.run_id)?;
    Ok(Some((run.slug, tasks)))
}

fn next(ctx: &RuntimeContext, repo: &Path, planned: &[PlannedPhase], json: bool) -> Result<()> {
    let found = run_tasks(ctx, repo)?;
    let tasks = found
        .as_ref()
        .map(|(_, t)| t.as_slice())
        .unwrap_or_default();
    let rows = workflow::progress(planned, tasks);
    if json {
        return print_json(&rows);
    }
    let head = match &found {
        Some((slug, _)) => format!("Run {slug}:"),
        None => format!(
            "No active run in {}. Every phase is unqueued.",
            repo.display()
        ),
    };
    output::print(&format!("{head}\n{}", aligned(&progress_rows(&rows))));
    Ok(())
}

fn progress_rows(rows: &[PhaseProgress]) -> Vec<Vec<String>> {
    let mut table = vec![["ID", "STATE", "TASK", "TITLE"].map(String::from).to_vec()];
    table.extend(rows.iter().map(|r| {
        vec![
            r.id.clone(),
            r.state.clone(),
            r.task.clone().unwrap_or_else(|| "-".into()),
            r.title.clone(),
        ]
    }));
    table
}
