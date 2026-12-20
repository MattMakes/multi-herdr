use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Subcommand;
use horch_core::langrules::evidence::{self, Summary};
use horch_core::langrules::rule::{self, Rule};
use horch_core::langrules::select::{select, Scope, MAX_WORKSPACE_PATHS};
use horch_core::langrules::{deliver, store};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::FileMode;
use horch_core::taskledger::{self, tasks};
use serde_json::json;

use super::taskledger::{project_root, resolve_run, RunArg};
use crate::output;

#[derive(Subcommand)]
pub enum RulesCommand {
    /// Every rule of both stores: id, level, language, state, and the
    /// counts of found and clean evidence.
    List {
        #[arg(long, value_parser = ["user", "project"])]
        level: Option<String>,
        #[arg(long)]
        language: Option<String>,
        #[arg(long, value_parser = ["active", "archived", "proposed"])]
        state: Option<String>,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// One rule: its file, its state and the summary of its evidence.
    Show {
        id: String,
        /// Also print each line of the evidence file.
        #[arg(long)]
        evidence: bool,
        /// Emit machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Validate every rule file and both config.yaml files. Exits 1 with
    /// 1 line per problem.
    Check,
    /// The active rules that apply to these paths.
    Match {
        #[arg(required = true)]
        paths: Vec<String>,
    },
    /// The text a teammate of the prompt channel gets: for a task, or for
    /// the whole workspace.
    Brief {
        #[arg(long, value_name = "T-<n>")]
        task: Option<String>,
    },
}

pub fn run(ctx: &RuntimeContext, command: RulesCommand) -> Result<ExitCode> {
    let stores = Stores::of(ctx);
    match command {
        RulesCommand::List {
            level,
            language,
            state,
            json,
        } => list(
            &stores,
            &Filter {
                level,
                language,
                state,
            },
            json,
        ),
        RulesCommand::Show { id, evidence, json } => show(&stores, &id, evidence, json),
        RulesCommand::Check => Ok(check(&stores)),
        RulesCommand::Match { paths } => matching(&stores, &paths),
        RulesCommand::Brief { task } => brief(ctx, &stores, task.as_deref()),
    }
}

struct Stores {
    user: PathBuf,
    project: Option<PathBuf>,
    project_dir: Option<PathBuf>,
}

struct Filter {
    level: Option<String>,
    language: Option<String>,
    state: Option<String>,
}

impl Stores {
    fn of(ctx: &RuntimeContext) -> Stores {
        let project_dir = project_root(ctx).ok();
        Stores {
            user: ctx.paths.config_root.join("rules"),
            project: project_dir.as_ref().map(|d| d.join(".fleet").join("rules")),
            project_dir,
        }
    }

    fn project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    fn load(&self) -> Vec<Rule> {
        let loaded = store::load(&self.user, self.project());
        for problem in &loaded.problems {
            eprintln!("horch: {problem}; run horch rules check");
        }
        loaded.rules
    }

    fn evidence(&self, rule: &Rule) -> Result<evidence::Read> {
        evidence::read(self.root_of(rule), &rule.id)
    }

    fn root_of(&self, rule: &Rule) -> &Path {
        store::store_root(rule.level, &self.user, self.project())
    }
}

impl Filter {
    fn keeps(&self, rule: &Rule) -> bool {
        let level = self
            .level
            .as_deref()
            .is_none_or(|l| l == rule.level.as_str());
        let language = self.language.as_deref().is_none_or(|l| l == rule.language);
        let state = self
            .state
            .as_deref()
            .is_none_or(|s| s == rule.state.as_str());
        level && language && state
    }
}

fn list(stores: &Stores, filter: &Filter, as_json: bool) -> Result<ExitCode> {
    let rules: Vec<Rule> = stores
        .load()
        .into_iter()
        .filter(|r| filter.keeps(r))
        .collect();
    let mut rows = Vec::new();
    for rule in &rules {
        rows.push((rule, evidence::summary(&stores.evidence(rule)?.events)));
    }
    if as_json {
        let items: Vec<serde_json::Value> = rows.iter().map(|(r, s)| list_item(r, s)).collect();
        output::println(&serde_json::to_string_pretty(&items)?);
    } else if rows.is_empty() {
        output::println("no rules");
    } else {
        for (rule, summary) in &rows {
            output::println(&format!(
                "{}  {}  {}  {}  found {}  clean {}",
                rule.id,
                rule.level.as_str(),
                language_of(rule),
                rule.state.as_str(),
                summary.found,
                summary.clean
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn list_item(rule: &Rule, summary: &Summary) -> serde_json::Value {
    json!({
        "id": rule.id,
        "level": rule.level.as_str(),
        "language": rule.language,
        "state": rule.state.as_str(),
        "found": summary.found,
        "clean": summary.clean,
        "source": rule.source,
    })
}

fn show(stores: &Stores, id: &str, with_evidence: bool, as_json: bool) -> Result<ExitCode> {
    let rules = stores.load();
    let rule = rules
        .iter()
        .find(|r| r.id == id)
        .with_context(|| format!("no rule '{id}'; list rules with horch rules list"))?;
    let text = fs::read_to_string(&rule.source)
        .with_context(|| format!("reading {}", rule.source.display()))?;
    let read = stores.evidence(rule)?;
    let summary = evidence::summary(&read.events);
    if as_json {
        output::println(&serde_json::to_string_pretty(&json!({
            "rule": list_item(rule, &summary),
            "text": text,
            "summary": summary,
            "skipped": read.skipped,
            "evidence": if with_evidence { Some(&read.events) } else { None },
        }))?);
        return Ok(ExitCode::SUCCESS);
    }
    output::print(&text);
    print_summary(rule, &summary, read.skipped);
    if with_evidence {
        print_evidence_lines(&evidence::file(stores.root_of(rule), &rule.id))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_summary(rule: &Rule, summary: &Summary, skipped: usize) {
    output::println(&format!(
        "\nstate: {} ({})",
        rule.state.as_str(),
        rule.level.as_str()
    ));
    output::println(&format!(
        "evidence: found {} ({} injected), clean {}, unmeasured {}, last event {}",
        summary.found,
        summary.found_injected,
        summary.clean,
        summary.unmeasured,
        summary.last_event_at.as_deref().unwrap_or("none")
    ));
    if skipped > 0 {
        output::println(&format!("{skipped} line not read"));
    }
}

fn print_evidence_lines(path: &Path) -> Result<()> {
    match fs::read_to_string(path) {
        Ok(text) => text.lines().for_each(output::println),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    }
    Ok(())
}

fn check(stores: &Stores) -> ExitCode {
    let mut problems = Vec::new();
    let max_rule_bytes = match store::load_config(&stores.user, stores.project()) {
        Ok(config) => config.max_rule_bytes,
        Err(e) => {
            problems.push(format!("{e:#}"));
            store::Config::default().max_rule_bytes
        }
    };
    let loaded = store::load(&stores.user, stores.project());
    problems.extend(loaded.problems);
    for rule in &loaded.rules {
        let source = rule.source.display();
        problems.extend(
            rule::problems(rule, max_rule_bytes)
                .into_iter()
                .map(|p| format!("{source}: {p}")),
        );
    }
    if problems.is_empty() {
        output::println(&format!("rules: OK ({} rules)", loaded.rules.len()));
        return ExitCode::SUCCESS;
    }
    problems.iter().for_each(|p| output::println(p));
    ExitCode::FAILURE
}

fn matching(stores: &Stores, paths: &[String]) -> Result<ExitCode> {
    let rules = stores.load();
    let needed = deliver::needed(&rules, &stores.user, stores.project())?;
    let selection = select(&rules, &needed, &Scope::of_files(paths), None);
    for rule in &selection.chosen {
        output::println(&format!(
            "{}  {}  {}",
            rule.id,
            rule.level.as_str(),
            language_of(rule)
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn brief(ctx: &RuntimeContext, stores: &Stores, task: Option<&str>) -> Result<ExitCode> {
    let tracked = tracked_files(ctx, stores.project_dir.as_deref())?;
    let scope = match task {
        Some(key) => Scope::of_task(&own_paths(ctx, key)?, &tracked),
        None => Scope::of_workspace(&tracked),
    };
    if let Some(delivered) = deliver::prompt_text(&stores.user, stores.project(), &scope)? {
        output::print(&delivered.text);
    }
    Ok(ExitCode::SUCCESS)
}

fn tracked_files(ctx: &RuntimeContext, project_dir: Option<&Path>) -> Result<Vec<String>> {
    let Some(dir) = project_dir else {
        return Ok(Vec::new());
    };
    let out = Git::new(&ctx.bins.harness.git).try_run(dir, &["ls-files", "-z"])?;
    if !out.ok {
        return Ok(Vec::new());
    }
    Ok(out
        .stdout
        .split('\0')
        .filter(|p| !p.is_empty())
        .take(MAX_WORKSPACE_PATHS)
        .map(str::to_string)
        .collect())
}

fn own_paths(ctx: &RuntimeContext, key: &str) -> Result<Vec<String>> {
    let store = taskledger::open(ctx)?;
    let run = resolve_run(ctx, &store, &RunArg { run: None })?;
    let task = tasks::resolve(store.conn(), &run.run_id, key)?;
    tasks::files(store.conn(), &task.task_id, FileMode::Own)
}

fn language_of(rule: &Rule) -> &str {
    if rule.language.is_empty() {
        "-"
    } else {
        &rule.language
    }
}
