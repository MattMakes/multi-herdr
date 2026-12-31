use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, Context, Result};
use clap::Subcommand;
use horch_core::roster::Phase;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::render::render_step_map;
use horch_core::skill_graph::search::findability::Verdict;
use horch_core::skill_graph::search::{SearchRequest, SearchResponse, Searcher, SkillHit};
use horch_core::skill_graph::validate::{findability, FindabilityCheck};
use horch_core::skill_graph::{
    self, assemble, build_gap_report, check, Category, Inputs, SkillsFrom, Targets, TeammatesFrom,
};
use horch_core::skills::catalog::marketplace::{parse_source, InstallOptions, Lockfile, Store};
use horch_core::skills::catalog::{self, CatalogEntry, Copied, StoreState};
use horch_core::skills::overlay::Rules;
use horch_core::skills::{reading, CatalogSource, SkillCatalog, SkillsOverlay};
use horch_core::taskledger::map::skill_category;
use horch_core::taskledger::model::{SearchFollowVia, SearchKind, SearchSource};
use horch_core::taskledger::searches::{self, Caller, NewHit, NewSearch, SkillFollowUp};
use horch_core::taskledger::Store as TaskStore;
use horch_core::telemetry::skill_loads::{self, SkillLoadRecord};
use serde_json::json;

use super::workflow::Found;
use crate::{exit, output};

#[derive(Subcommand)]
pub enum SkillsCommand {
    /// The bundled catalog and its estimated context cost (the default).
    List {
        #[arg(long)]
        phase: Option<Phase>,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// One skill: id, version, source, digest, description, copied files
    /// and install path.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Print a file of a catalog skill (bundled or installed) to stdout,
    /// for a skill that the bundle does not hold. Read-only.
    Read {
        id: String,
        /// A path relative to the skill directory. Default: SKILL.md.
        file: Option<String>,
        /// List the skill's files instead, one per line.
        #[arg(long, conflicts_with = "file")]
        files: bool,
        /// Print SKILL.md exactly, without the step map.
        #[arg(long, conflicts_with = "files")]
        raw: bool,
    },
    /// Print a stable absolute path to a skill or one of its scripts.
    Path {
        id: String,
        /// A path relative to the skill directory.
        #[arg(long, value_name = "REL")]
        script: Option<String>,
    },
    /// Install a skill from `owner/repo[@rev]`, an `https://` or `file://`
    /// git URL `[@rev]`, an absolute directory, or `bundled:<id>`, and pin
    /// it in the marketplace lock.
    Install {
        #[arg(value_name = "SOURCE[@REV]")]
        source: String,
        /// The skill directory inside a git repository.
        #[arg(long, value_name = "SUBDIR")]
        path: Option<String>,
    },
    /// Re-resolve the requested revision of every installed skill, or of
    /// one, and install what changed.
    Update { id: Option<String> },
    /// Verify every locked skill's files against its digest, and the
    /// project's `.fleet/skills.toml`. Exit 1 on a missing or changed
    /// version, or an unknown skill id.
    Doctor,
    /// Rank the skills, teammates and workflows that match a task text, with the reason
    /// for each match. Local and deterministic: no model, no network.
    Search {
        query: String,
        /// Seed the ranking from this teammate's linked skills.
        #[arg(long, value_name = "NAME")]
        persona: Option<String>,
        /// Match the file_glob conditions of skill links against this folder.
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
        /// The number of skills to print. Default: 10.
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
        #[command(flatten)]
        from: GraphSources,
        #[arg(long)]
        json: bool,
    },
    /// The skill graph: the logic graph of each skill and the skill_links
    /// of each teammate.
    Graph {
        #[command(subcommand)]
        command: GraphCommand,
    },
}

#[derive(Subcommand)]
pub enum GraphCommand {
    /// Validate every graph/logic.yaml and every teammate's skill_links.
    /// Exit 1 on a problem. A stale content digest is a warning on stderr.
    Check {
        #[command(flatten)]
        from: GraphSources,
        /// Require this skill's logic graph, and check only it. Repeatable.
        #[arg(long = "skill", value_name = "ID")]
        skills: Vec<String>,
        /// Require skill_links for each skill this teammate activates, and
        /// check only it. Repeatable.
        #[arg(long = "teammate", value_name = "NAME")]
        teammates: Vec<String>,
        /// Require a logic graph for every skill and skill_links for every
        /// teammate.
        #[arg(long)]
        require_all: bool,
        #[arg(long)]
        json: bool,
    },
    /// Print the ranked gap report: coverage gaps, stale or missing logic
    /// graphs and the findings of each logic graph.
    Gaps {
        #[command(flatten)]
        from: GraphSources,
        /// Print only the rows of this skill.
        #[arg(long = "skill", value_name = "ID")]
        skill: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(clap::Args)]
pub struct GraphSources {
    /// Read the skills from this directory instead of the catalog.
    #[arg(long, value_name = "PATH")]
    skills_dir: Option<PathBuf>,
    /// Read the teammates from this directory instead of the roster.
    #[arg(long, value_name = "PATH")]
    teammates_dir: Option<PathBuf>,
}

impl GraphSources {
    fn is_override(&self) -> bool {
        self.skills_dir.is_some() || self.teammates_dir.is_some()
    }
}

pub fn run(
    ctx: &RuntimeContext,
    command: Option<SkillsCommand>,
    phase: Option<Phase>,
    json: bool,
) -> Result<ExitCode> {
    let command = command.unwrap_or(SkillsCommand::List { phase, json });
    match command {
        SkillsCommand::Doctor => doctor(ctx),
        SkillsCommand::Graph { command } => graph(ctx, command),
        other => dispatch(ctx, other).map(|()| ExitCode::SUCCESS),
    }
}

fn dispatch(ctx: &RuntimeContext, command: SkillsCommand) -> Result<()> {
    match command {
        SkillsCommand::List { phase, json } => list(phase, json),
        SkillsCommand::Show { id, json } => show(ctx, &id, json),
        SkillsCommand::Read {
            id,
            file,
            files,
            raw,
        } => {
            let id = unprefixed(&id);
            if files {
                list_files(ctx, id)
            } else {
                read(ctx, id, file.as_deref(), raw)
            }
        }
        SkillsCommand::Path { id, script } => skill_path(ctx, unprefixed(&id), script.as_deref()),
        SkillsCommand::Install { source, path } => install(ctx, &source, path.as_deref()),
        SkillsCommand::Update { id } => update(ctx, id.as_deref()),
        SkillsCommand::Search {
            query,
            persona,
            project,
            limit,
            from,
            json,
        } => {
            let mut request = SearchRequest::new(&query);
            request.persona = persona;
            request.project = project.as_deref().map(horch::project::project_facts);
            if let Some(limit) = limit {
                request.skill_limit = limit;
            }
            skill_search(ctx, &from, &request, json)
        }
        SkillsCommand::Doctor | SkillsCommand::Graph { .. } => {
            unreachable!("run handles doctor and graph")
        }
    }
}

const WORKFLOW_LIMIT: usize = 5;

fn skill_search(
    ctx: &RuntimeContext,
    from: &GraphSources,
    request: &SearchRequest,
    json: bool,
) -> Result<()> {
    let mut response = Searcher::new(&graph_inputs(ctx, from)?).search(request)?;
    warn_problems(&response);
    let mut workflows = match from.is_override() {
        true => Vec::new(),
        false => super::workflow::matching(ctx, &request.query)?,
    };
    let hits: Vec<NewHit> = response.skills.iter().map(NewHit::from).collect();
    show_each_id_once(&mut response.skills, &mut workflows);
    print_skill_search(&response, &workflows, json)?;
    let mut caller = Caller::of(ctx);
    caller.persona = caller.persona.or_else(|| request.persona.clone());
    let search = NewSearch {
        caller: &caller,
        kind: SearchKind::Skill,
        source: SearchSource::SkillsSearch,
        query: &request.query,
        hits: &hits,
        at: &horch_core::clock::now_stamp(),
    };
    record_search(ctx, from, &search);
    Ok(())
}

pub(super) fn record_search(ctx: &RuntimeContext, from: &GraphSources, search: &NewSearch) {
    if from.is_override() {
        return;
    }
    let recorded = TaskStore::open_without_upgrade(&ctx.paths.ledger_db)
        .and_then(|mut store| searches::record_search(&mut store, search));
    if let Err(e) = recorded {
        eprintln!("warning: the search is not recorded in the task ledger: {e:#}");
    }
}

pub(super) fn follow_skill_offer(
    ctx: &RuntimeContext,
    store: &mut TaskStore,
    skill_id: &str,
    via: SearchFollowVia,
) {
    let follow = SkillFollowUp {
        caller: &Caller::of(ctx),
        skill_id,
        via,
        at: &horch_core::clock::now_stamp(),
    };
    if let Err(e) = searches::attribute_skill_follow_up(store, &follow) {
        warn_follow_up(&e);
    }
}

fn warn_follow_up(e: &anyhow::Error) {
    eprintln!("warning: the task ledger does not show that this skill was loaded: {e:#}");
}

fn print_skill_search(response: &SearchResponse, workflows: &[Found], json: bool) -> Result<()> {
    if json {
        let mut value = serde_json::to_value(response)?;
        mark_kind(&mut value["skills"], "skill");
        mark_kind(&mut value["teammates"], "teammate");
        value["workflows"] = serde_json::to_value(workflows)?;
        output::println(&serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    print_skill_hits(&response.skills);
    let teammates: Vec<_> = response
        .teammates
        .iter()
        .map(|h| (h.name.as_str(), h.score, h.reason.as_str()))
        .collect();
    print_hits("teammates", &teammates);
    let reasons: Vec<String> = workflows.iter().map(Found::reason_and_note).collect();
    let workflows: Vec<_> = workflows
        .iter()
        .zip(&reasons)
        .map(|(h, reason)| (h.id.as_str(), h.score, reason.as_str()))
        .collect();
    print_hits("workflows", &workflows);
    Ok(())
}

fn show_each_id_once(skills: &mut Vec<SkillHit>, workflows: &mut Vec<Found>) {
    let mut place = 0;
    workflows.retain(|workflow| {
        place += 1;
        place <= WORKFLOW_LIMIT || skills.iter().any(|skill| skill.id == workflow.id)
    });
    skills.retain(|skill| !workflows.iter().any(|workflow| workflow.id == skill.id));
}

fn mark_kind(hits: &mut serde_json::Value, kind: &str) {
    for hit in hits.as_array_mut().into_iter().flatten() {
        hit["kind"] = kind.into();
    }
}

pub(super) fn print_skill_hits(hits: &[SkillHit]) {
    let reasons: Vec<String> = hits
        .iter()
        .map(|h| match &h.link {
            Some(link) => format!("link {link}; {}", h.reason),
            None => h.reason.clone(),
        })
        .collect();
    let skills: Vec<_> = hits
        .iter()
        .zip(&reasons)
        .map(|(h, reason)| (h.id.as_str(), h.score, reason.as_str()))
        .collect();
    print_hits("skills", &skills);
}

pub(super) fn warn_problems(response: &SearchResponse) {
    for p in &response.problems {
        eprintln!("warning: {}:{}: {}", p.file.display(), p.line, p.message);
    }
}

pub(super) fn print_hits(title: &str, hits: &[(&str, f64, &str)]) {
    output::println(&format!("{title} ({}):", hits.len()));
    for (at, (name, score, reason)) in hits.iter().enumerate() {
        output::println(&format!(
            "{:>3}. {:<28} {:>8.3}  {}",
            at + 1,
            name,
            score,
            printable(reason)
        ));
    }
}

fn graph(ctx: &RuntimeContext, command: GraphCommand) -> Result<ExitCode> {
    match command {
        GraphCommand::Check {
            from,
            skills,
            teammates,
            require_all,
            json,
        } => {
            let targets = Targets {
                skills: skills.iter().map(|s| unprefixed(s).to_owned()).collect(),
                teammates,
                require_all,
            };
            graph_check(&graph_inputs(ctx, &from)?, &targets, json)
        }
        GraphCommand::Gaps { from, skill, json } => {
            let skill = skill.as_deref().map(unprefixed);
            graph_gaps(&graph_inputs(ctx, &from)?, skill, json).map(|()| ExitCode::SUCCESS)
        }
    }
}

pub(super) fn graph_inputs(ctx: &RuntimeContext, from: &GraphSources) -> Result<Inputs> {
    let catalog;
    let skills = match &from.skills_dir {
        Some(dir) => SkillsFrom::Dir(dir),
        None => {
            catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
            SkillsFrom::Catalog(&catalog)
        }
    };
    let roster;
    let teammates = match &from.teammates_dir {
        Some(dir) => TeammatesFrom::Dir(dir),
        None => {
            roster = super::load_roster_unwarned(ctx, None)?;
            TeammatesFrom::Roster(&roster)
        }
    };
    Inputs::load(skills, teammates)
}

fn graph_check(inputs: &Inputs, targets: &Targets, json: bool) -> Result<ExitCode> {
    let report = check(inputs, targets);
    for w in &report.warnings {
        eprintln!(
            "warning: {}: skill '{}' is stale: source_digest {} differs from the content digest {}",
            w.file.display(),
            w.skill,
            w.recorded,
            w.actual
        );
    }
    for w in &report.logic_warnings {
        eprintln!("warning: {}:{}: {}", w.file.display(), w.line, w.message);
    }
    let verdict = report.verdict();
    if json {
        let view = json!({
            "ok": verdict.is_ok(),
            "problems": report.problems,
            "warnings": report.warnings,
            "logic_warnings": report.logic_warnings,
            "findability": report.findability,
        });
        output::println(&serde_json::to_string_pretty(&view)?);
    } else {
        for p in &report.problems {
            output::println(&format!("{}:{}: {}", p.file.display(), p.line, p.message));
        }
        for c in &report.findability {
            print_findability(c);
        }
    }
    Ok(match verdict {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("horch: {e}");
            ExitCode::from(exit::for_skill_graph(&e))
        }
    })
}

fn graph_gaps(inputs: &Inputs, skill: Option<&str>, json: bool) -> Result<()> {
    let graph = assemble(inputs);
    let targets = match skill {
        Some(id) if !graph.skills.contains_key(id) => {
            return Err(anyhow!("no skill '{id}' in the catalog"));
        }
        Some(id) => Targets {
            skills: vec![id.to_owned()],
            ..Targets::default()
        },
        None => Targets {
            require_all: true,
            ..Targets::default()
        },
    };
    let mut report = build_gap_report(&graph, None)
        .with_not_findable(&findability(inputs, &targets))
        .with_author_warnings(&graph, &inputs.catalog);
    if let Some(id) = skill {
        report = report.for_skill(id);
    }
    if json {
        output::println(&serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    for g in &report.entries {
        output::println(&format!(
            "{:<6} {:<20} {} origin={} impact={}: {}",
            g.severity.as_str(),
            g.kind.as_str(),
            g.node,
            g.origin.as_str(),
            g.impact,
            g.detail
        ));
    }
    output::println(&format!("{} gap(s)", report.entries.len()));
    Ok(())
}

fn verdict_text(verdict: Verdict) -> String {
    match verdict {
        Verdict::Pass => "findable".to_owned(),
        Verdict::Exempt(why) => format!("exempt ({})", why.as_str()),
        Verdict::Miss(piece) => format!("missing: {}", piece.as_str()),
    }
}

fn print_findability(c: &FindabilityCheck) {
    let item = &c.item;
    output::println(&format!(
        "findability {} {}: {} [{}]",
        item.kind.as_str(),
        item.name,
        verdict_text(item.verdict),
        c.outcome.as_str()
    ));
    for p in &item.probes {
        let rank = p.rank.map_or_else(|| "none".to_owned(), |r| r.to_string());
        output::println(&format!(
            "  {} query {:?}: {} rank {rank}, {}",
            p.side.as_str(),
            printable(&p.query),
            p.wanted,
            if p.passed { "pass" } else { "fail" }
        ));
    }
}

fn unprefixed(id: &str) -> &str {
    id.strip_prefix("horch:").unwrap_or(id)
}

fn show(ctx: &RuntimeContext, id: &str, json: bool) -> Result<()> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let entry = catalog
        .lookup(id)
        .with_context(|| format!("no skill '{id}' in the catalog"))?;
    let path = catalog.store_dir(entry)?;
    let category = skill_category(&catalog, id);
    let view = json!({
        "category": category.map(Category::as_str),
        "id": entry.id.as_str(),
        "version": entry.version.0,
        "source": entry.source_label(),
        "digest": entry.digest.to_string(),
        "content_digest": entry.content_digest.to_string(),
        "description": entry.description,
        "copied": entry.copied,
        "install_path": path.as_deref().map(|p| p.display().to_string()),
    });
    if json {
        output::println(&serde_json::to_string_pretty(&view)?);
    } else {
        print_text(entry, category, path.as_deref());
    }
    Ok(())
}

fn print_text(entry: &CatalogEntry, category: Option<Category>, path: Option<&Path>) {
    output::println(&format!("id:           {}", entry.id));
    output::println(&format!("version:      {}", entry.version));
    output::println(&format!("source:       {}", entry.source_label()));
    output::println(&format!("digest:       {}", entry.digest));
    if entry.content_digest != entry.digest {
        output::println(&format!("content:      {}", entry.content_digest));
    }
    output::println(&format!("description:  {}", printable(&entry.description)));
    output::println(&format!(
        "category:     {}",
        category.map_or("-", Category::as_str)
    ));
    if let Some(c) = &entry.copied {
        print_copied(c);
    }
    output::println(&format!(
        "install path: {}",
        install_path_label(&entry.source, path)
    ));
}

fn print_copied(c: &Copied) {
    if c.copied_files.is_empty() {
        output::println("copied:       none (own text)");
    }
    for file in &c.copied_files {
        output::println(&format!("copied:       {file}"));
    }
    if c.verbatim {
        output::println("verbatim:     true");
    }
    if let Some(reason) = &c.budget_exempt {
        output::println(&format!("budget:       exempt ({})", printable(reason)));
    }
}

fn install_path_label(source: &CatalogSource, path: Option<&Path>) -> String {
    match (source, path) {
        (_, Some(p)) => p.display().to_string(),
        (CatalogSource::Bundled, None) => "compiled in".into(),
        _ => "-".into(),
    }
}

fn list_files(ctx: &RuntimeContext, id: &str) -> Result<()> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    for f in reading::files(&catalog, id)? {
        output::println(&f);
    }
    Ok(())
}

fn read(ctx: &RuntimeContext, id: &str, file: Option<&str>, raw: bool) -> Result<()> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let rel = file.unwrap_or("SKILL.md");
    let mut text = String::from_utf8_lossy(&reading::read(&catalog, id, rel)?).into_owned();
    if file.is_none() && !raw {
        if let Some(map) = step_map(&catalog, id) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
            text.push_str(&map);
        }
    }
    output::print(&text);
    record_load(ctx, id, rel);
    if ctx.paths.ledger_db.is_file() {
        match TaskStore::open_without_upgrade(&ctx.paths.ledger_db) {
            Ok(mut store) => {
                follow_skill_offer(ctx, &mut store, id, SearchFollowVia::SkillsRead);
            }
            Err(e) => warn_follow_up(&e),
        }
    }
    Ok(())
}

fn step_map(catalog: &SkillCatalog, id: &str) -> Option<String> {
    match skill_graph::logic_of(catalog, id) {
        Ok(None) => None,
        Ok(Some(found)) => {
            if found.is_stale() {
                eprintln!(
                    "warning: skill '{id}' is stale: source_digest {} differs from the content digest {}",
                    found.recorded, found.actual
                );
            }
            Some(render_step_map(&found.logic))
        }
        Err(e) => {
            eprintln!("warning: {e:#}");
            None
        }
    }
}

fn record_load(ctx: &RuntimeContext, id: &str, file: &str) {
    let mut row = SkillLoadRecord::skills_read(id, file);
    row.worker_id = super::taskledger::worker_id_opt(ctx);
    if let Some(w) = &ctx.worker {
        row.role = w.role.clone();
        row.persona = w.teammate.clone();
    }
    row.project = ctx
        .paths
        .project_dir
        .as_deref()
        .map(|p| p.display().to_string());
    row.workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_owned());
    let _ = skill_loads::append(&ctx.paths.state_root, &row);
}

fn skill_path(ctx: &RuntimeContext, id: &str, script: Option<&str>) -> Result<()> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    if let Some(rel) = script {
        reading::read(&catalog, id, rel)?;
    }
    let dir = horch_core::skills::stable_skill_dir(&catalog, &ctx.paths.state_root, id)?;
    let path = script.map_or(dir.clone(), |rel| dir.join(rel));
    if !path.exists() {
        return Err(anyhow!("skill '{id}' has no file '{}'", path.display()));
    }
    output::println(&path.display().to_string());
    Ok(())
}

fn install(ctx: &RuntimeContext, spec: &str, subdir: Option<&str>) -> Result<()> {
    let mut source = parse_source(spec).map_err(|e| anyhow!("{e}"))?;
    if let Some(dir) = subdir {
        source = source.with_subdir(dir);
    }
    let installer = catalog::installer(&ctx.paths.data_root, &ctx.bins.harness.git)?;
    let before = read_lock(&ctx.paths.data_root)?;
    let mut opts = InstallOptions::default();
    let fault = "abort-after-materialize-before-lock";
    if ctx.settings.faults.has(fault) {
        opts.fault = horch_core::skills::catalog::marketplace::FaultPoint::parse(fault);
    }
    let entry = installer
        .install(&source, &opts, None)
        .map_err(|e| anyhow!("install: {e}"))?;
    let unchanged = before
        .get(&entry.id)
        .is_some_and(|old| old.version == entry.version && old.digest == entry.digest);
    output::println(&format!(
        "{} {} {}{}",
        if unchanged { "unchanged" } else { "installed" },
        entry.id,
        entry.version,
        entry
            .resolved_commit
            .as_deref()
            .map(|c| format!(" (commit {c})"))
            .unwrap_or_default()
    ));
    Ok(())
}

fn update(ctx: &RuntimeContext, id: Option<&str>) -> Result<()> {
    let installer = catalog::installer(&ctx.paths.data_root, &ctx.bins.harness.git)?;
    let before = read_lock(&ctx.paths.data_root)?;
    let updated = installer.update(id).map_err(|e| anyhow!("update: {e}"))?;
    if updated.is_empty() {
        output::println("no installed skills");
    }
    for entry in updated {
        let old = before
            .get(&entry.id)
            .map(|e| e.version.as_str())
            .unwrap_or("-");
        output::println(&format!("{} {old} -> {}", entry.id, entry.version));
    }
    Ok(())
}

fn doctor(ctx: &RuntimeContext) -> Result<ExitCode> {
    let checks = catalog::check_store(&ctx.paths.data_root)?;
    let mut problems = 0;
    for (entry, dir, state) in &checks {
        let line = match state {
            StoreState::Ok => format!("ok       {} {}", entry.id, entry.version),
            StoreState::Missing => format!(
                "missing  {} {}: {} does not exist (run `horch marketplace refresh`)",
                entry.id,
                entry.version,
                dir.display()
            ),
            StoreState::Tampered { actual } => format!(
                "changed  {} {}: locked {}, on disk {actual}",
                entry.id, entry.version, entry.digest
            ),
            StoreState::Invalid(why) => format!("invalid  {}: {why}", entry.id),
        };
        if *state != StoreState::Ok {
            problems += 1;
        }
        output::println(&line);
    }
    problems += report_overlay(&ctx.paths.project()?, &ctx.paths.data_root)?;
    output::println(&format!(
        "{} skill(s) checked, {problems} problem(s); store {}",
        checks.len(),
        ctx.paths.data_root.display()
    ));
    Ok(if problems == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn report_overlay(project: &Path, data_root: &Path) -> Result<usize> {
    let overlay = match SkillsOverlay::read(project) {
        Ok(Some(overlay)) => overlay,
        Ok(None) => {
            let path = SkillsOverlay::path_in(project);
            output::println(&format!(
                "overlay  none ({} does not exist)",
                path.display()
            ));
            return Ok(0);
        }
        Err(e) => {
            output::println(&format!("invalid  {}", printable(&format!("{e:#}"))));
            return Ok(1);
        }
    };
    output::println(&format!("overlay  {}", overlay.path.display()));
    print_rules("project", &overlay.project);
    for (persona, rules) in &overlay.roles {
        print_rules(&format!("role {persona}"), rules);
    }
    let problems = overlay.problems(&SkillCatalog::installed(data_root)?);
    for problem in &problems {
        output::println(&format!("unknown  {}", printable(problem)));
    }
    Ok(problems.len())
}

fn print_rules(place: &str, rules: &Rules) {
    for (key, ids) in [("add", &rules.add), ("drop", &rules.drop)] {
        if !ids.is_empty() {
            output::println(&format!(
                "         {place} {key}: {}",
                printable(&ids.join(", "))
            ));
        }
    }
}

fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

fn read_lock(data_root: &std::path::Path) -> Result<Lockfile> {
    let path = Store::new(data_root).lock_path();
    Lockfile::read(&path).map_err(|e| anyhow!("{}: {e}", path.display()))
}

fn list(phase: Option<Phase>, json: bool) -> Result<()> {
    let catalog = horch_core::skills::describe(phase)?;
    if json {
        output::println(&serde_json::to_string_pretty(&catalog)?);
        return Ok(());
    }
    output::println(&format!(
        "Phase: {}",
        phase.map(|p| p.to_string()).unwrap_or_else(|| "all".into())
    ));
    for skill in catalog["skills"].as_array().expect("catalog skills array") {
        output::println(&format!(
            "  {:<18} {}",
            skill["name"].as_str().unwrap(),
            skill["description"].as_str().unwrap()
        ));
    }
    output::println(&format!(
        "Metadata: {} bytes (~{} tokens, estimate only); workflows load on demand.",
        catalog["metadata_bytes"], catalog["metadata_tokens_estimate"]
    ));
    Ok(())
}
