use std::path::Path;
use std::process::ExitCode;

use anyhow::{anyhow, Context, Result};
use clap::Subcommand;
use horch_core::roster::Phase;
use horch_core::runtime::RuntimeContext;
use horch_core::skills::catalog::marketplace::{parse_source, InstallOptions, Lockfile, Store};
use horch_core::skills::catalog::{self, CatalogEntry, Copied, StoreState};
use horch_core::skills::overlay::Rules;
use horch_core::skills::{reading, CatalogSource, SkillCatalog, SkillsOverlay};
use serde_json::json;

use crate::output;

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
        other => dispatch(ctx, other).map(|()| ExitCode::SUCCESS),
    }
}

fn dispatch(ctx: &RuntimeContext, command: SkillsCommand) -> Result<()> {
    match command {
        SkillsCommand::List { phase, json } => list(phase, json),
        SkillsCommand::Show { id, json } => show(ctx, &id, json),
        SkillsCommand::Read { id, file, files } => {
            read(ctx, unprefixed(&id), file.as_deref(), files)
        }
        SkillsCommand::Path { id, script } => skill_path(ctx, unprefixed(&id), script.as_deref()),
        SkillsCommand::Install { source, path } => install(ctx, &source, path.as_deref()),
        SkillsCommand::Update { id } => update(ctx, id.as_deref()),
        SkillsCommand::Doctor => unreachable!("run handles doctor"),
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
    let view = json!({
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
        print_text(entry, path.as_deref());
    }
    Ok(())
}

fn print_text(entry: &CatalogEntry, path: Option<&Path>) {
    output::println(&format!("id:           {}", entry.id));
    output::println(&format!("version:      {}", entry.version));
    output::println(&format!("source:       {}", entry.source_label()));
    output::println(&format!("digest:       {}", entry.digest));
    if entry.content_digest != entry.digest {
        output::println(&format!("content:      {}", entry.content_digest));
    }
    output::println(&format!("description:  {}", printable(&entry.description)));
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

fn read(ctx: &RuntimeContext, id: &str, file: Option<&str>, files: bool) -> Result<()> {
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    if files {
        for f in reading::files(&catalog, id)? {
            output::println(&f);
        }
        return Ok(());
    }
    let bytes = reading::read(&catalog, id, file.unwrap_or("SKILL.md"))?;
    output::print(&String::from_utf8_lossy(&bytes));
    Ok(())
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
