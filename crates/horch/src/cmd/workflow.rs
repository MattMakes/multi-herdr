use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, bail, Context, Result};
use horch_core::fsx;
use horch_core::runtime::RuntimeContext;
use horch_core::skill_graph::schema::LogicGraph;
use horch_core::skill_graph::search::{rank_workflows, SearchedWorkflow};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::map::skill_logic;
use horch_core::taskledger::model::{RunStatus, StepName, VerifyProfile, VERIFY_ENV};
use horch_core::taskledger::tasks::approval::{Approval, ShownApprovals};
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::{map, runs, Store};
use horch_core::workflows::answers::{self, Answers};
use horch_core::workflows::catalog::{spec_path, WorkflowCatalog};
use horch_core::workflows::graph::{Graph, NOT_PROVEN};
use horch_core::workflows::library::{Library as SharedLibrary, BUILT_IN, YOURS};
use horch_core::workflows::named::{is_same_name, NamedWorkflows, Stored};
use horch_core::workflows::plan::{self, PhaseProgress, Plan, PlanOptions};
use horch_core::workflows::schema::{
    FinalStep, FinalSteps, Gate, Phase, Question, Review, Scalar, Web, Workflow, REPO_CHECK,
};
use horch_core::workflows::slug::QUESTION as FOLDER_QUESTION;
use horch_core::workflows::toolchain;
use horch_core::workflows::validate;
use horch_core::workspace::paneshell::shell_word;
use serde::Serialize;
use serde_json::{json, Value};

use super::taskledger::this_computer;
use super::workflow_share::{self, findings};
use crate::output;

#[derive(clap::Subcommand)]
pub enum WorkflowCommand {
    /// List the built-in workflows and yours.
    List {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Find the workflows that fit a request, best first.
    Search {
        /// The words of the request.
        #[arg(required = true)]
        words: Vec<String>,
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Print the guide, the questions, the phases and the final steps of a
    /// workflow, or its file with --yaml.
    Show {
        /// The id or the name of the workflow.
        id: String,
        /// Print the file of the workflow as it is.
        #[arg(long)]
        yaml: bool,
        /// Print the revision, the problems, the hints and the graph. A step
        /// of a built-in workflow or of a copy also has the gate, the review,
        /// the condition, the rule and the goal of its phase. To change a
        /// workflow, start from horch workflow export.
        #[arg(long, conflicts_with = "yaml")]
        json: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Validate 1 workflow or all of them. Exits 1 on a problem.
    Check {
        /// The id or the name of the workflow. Default: every workflow.
        id: Option<String>,
        /// Also look for each program of the toolchain on this host.
        #[arg(long)]
        tools: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Print the questions and phases of a workflow, or write its MAP.md and
    /// 1 ticket per phase with --out and --request.
    Plan(Box<PlanArgs>),
    /// Make a copy of a workflow under a new name. A copy of a built-in
    /// workflow keeps its gates, checks, reviews, loops and hooks.
    #[command(after_help = EXIT_CODES)]
    Fork {
        /// The id or the name of the workflow.
        id: String,
        /// The name of the copy. No other workflow can have it.
        #[arg(long)]
        name: String,
    },
    /// Print the file of a workflow, to change it or to share it.
    #[command(after_help = EXIT_CODES)]
    Export {
        /// The id or the name of the workflow.
        id: String,
        /// Write the file here. A file that is there stays. Default: stdout.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Show and check a workflow file, then add it to yours. It replaces no
    /// workflow. Agents follow the instructions in it, so read them.
    #[command(after_help = EXIT_CODES)]
    Import {
        /// The file, or - for stdin.
        file: PathBuf,
        /// The name of the new workflow. Default: the name in the file.
        #[arg(long)]
        name: Option<String>,
        /// Show and check the file, and save nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Print the harnesses, models and efforts that a teammate can have on this
    /// computer, for the key runs_on of a workflow file.
    Choices {
        /// The id of the teammate.
        teammate: String,
        #[arg(long)]
        json: bool,
    },
    /// Replace 1 of your workflows with a changed file of it.
    #[command(after_help = [KEYS_OF_A_NODE, EXIT_CODES].join("\n\n"))]
    Save {
        /// The file from horch workflow export with your changes, or - for
        /// stdin. The id in it names the workflow.
        file: PathBuf,
        /// The revision that you changed, from horch workflow show --json.
        /// The save is refused when the workflow has another one now.
        #[arg(long)]
        revision: String,
    },
}

const KEYS_OF_A_NODE: &str = r#"A node of the file is 1 of these 3:
  a step                {"id", "skill", "teammate", "skills"?, "instructions"?, "runs_on"?, "fallback"?}
  an orchestrator step  {"id", "orchestrator": {"prompt"}}
  a team                {"id", "team": {"goal", "members", "way", "planner", "at_least"?, "combine"?}}
Their parts:
  runs_on   {"harness"?, "model"?, "effort"?}; horch workflow choices <teammate> lists the values
  fallback  {"teammate"?, "runs_on"?}
  members   [{"teammate", "count", "up_to"?, "skills"?, "runs_on"?}]
  way       "split", "same" or "together"
  planner   {"by": "orchestrator", "prompt"?}, {"by": "nobody"} for reports only, or
            {"by": "lead", "teammate", "skills"?, "instructions"?, "runs_on"?, "fallback"?}
  combine   {"teammate", "skills"?, "instructions"?, "runs_on"?, "fallback"?}"#;

const EXIT_CODES: &str = "Exit codes:\n  0  done, also when the workflow is saved with problems\n  1  refused: nothing was saved, and stderr says what to do next\n  2  a wrong flag or argument";

#[derive(clap::Args)]
pub struct Source {
    /// Read the workflows from this folder instead of the built-in ones and
    /// yours.
    #[arg(long, value_name = "PATH")]
    dir: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct PlanArgs {
    /// The id or the name of the workflow.
    id: String,
    /// The answer to a question of the workflow. Repeat the flag.
    /// Default: the default answer of the question.
    #[arg(long, value_name = "KEY=VALUE")]
    answer: Vec<String>,
    /// The target repository. Default: the current project.
    #[arg(long, value_name = "PATH")]
    repo: Option<PathBuf>,
    /// A path that the phases with edits: scope change. Repeat the flag.
    /// Default: the whole repository.
    #[arg(long, value_name = "PATH")]
    scope: Vec<String>,
    /// The request of the operator, word for word, or @<file> to read it
    /// from a file. --out writes it to request.md, and each ticket names that
    /// file. Required with --out.
    #[arg(long, value_name = "TEXT|@FILE", allow_hyphen_values = true)]
    request: Option<String>,
    /// Write MAP.md, request.md and the tickets into this directory.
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
    /// Keep this old output of a planned phase. Without the flag, --out stops
    /// when an output exists already, because a phase can pass its Check with
    /// the report of an earlier run. Repeat the flag.
    #[arg(long, value_name = "PATH")]
    keep_report: Vec<String>,
    /// Print the plan and write nothing, also with --out.
    #[arg(long)]
    dry_run: bool,
    /// Print which phases of the active run are completed, active,
    /// gate-waiting, queued or unqueued.
    #[arg(long, conflicts_with_all = ["out", "dry_run", "force", "request"])]
    next: bool,
    /// Replace the MAP.md and the tickets of an earlier plan in --out. A file
    /// that a person wrote or changed is never replaced or removed.
    #[arg(long, requires = "out")]
    force: bool,
    #[arg(long)]
    json: bool,
    #[command(flatten)]
    from: Source,
}

impl PlanArgs {
    fn command_with_a_request(&self, out: &Path) -> String {
        let path = |path: &Path| path.display().to_string();
        let mut words = ["horch", "workflow", "plan", &self.id]
            .map(String::from)
            .to_vec();
        let mut add = |flag: &str, values: Vec<String>| {
            words.extend(values.into_iter().flat_map(|v| [flag.to_string(), v]));
        };
        add("--answer", self.answer.clone());
        add("--repo", self.repo.iter().map(|p| path(p)).collect());
        add("--scope", self.scope.clone());
        add("--check", self.check.iter().cloned().collect());
        add("--include", self.include.clone());
        add("--skip", self.skip.clone());
        add("--keep-report", self.keep_report.clone());
        add("--dir", self.from.dir.iter().map(|p| path(p)).collect());
        add("--out", vec![path(out)]);
        add("--request", vec!["<request>".into()]);
        let switches = [("--force", self.force), ("--json", self.json)];
        let given = switches.iter().filter(|(_, is_given)| *is_given);
        words.extend(given.map(|(flag, _)| flag.to_string()));
        let words: Vec<String> = words.iter().map(|w| shell_word(w)).collect();
        words.join(" ")
    }
}

pub fn run(ctx: &RuntimeContext, command: WorkflowCommand) -> Result<ExitCode> {
    match command {
        WorkflowCommand::List { json, from } => list(&Library::load(ctx, &from)?, json)?,
        WorkflowCommand::Search { words, json, from } => {
            search(&Library::load(ctx, &from)?, &words.join(" "), json)?
        }
        WorkflowCommand::Show {
            id,
            yaml,
            json,
            from,
        } => {
            let library = Library::load(ctx, &from)?;
            match json {
                true => print_json(&library.shared.detail(&library.id_of(&id)?)?)?,
                false => show(&library, &id, yaml)?,
            }
        }
        WorkflowCommand::Check { id, tools, from } => {
            return check(&Library::load(ctx, &from)?, id, tools)
        }
        WorkflowCommand::Plan(args) => plan(ctx, &args)?,
        WorkflowCommand::Fork { id, name } => workflow_share::fork(ctx, &id, &name)?,
        WorkflowCommand::Export { id, out } => workflow_share::export(ctx, &id, out.as_deref())?,
        WorkflowCommand::Import {
            file,
            name,
            dry_run,
        } => workflow_share::import(ctx, &file, name, dry_run)?,
        WorkflowCommand::Choices { teammate, json } => {
            let choices = library(ctx)?.choices(&teammate)?;
            match json {
                true => print_json(&choices)?,
                false => output::print(&workflow_share::choices_text(&choices)),
            }
        }
        WorkflowCommand::Save { file, revision } => workflow_share::save(ctx, &file, &revision)?,
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn library(ctx: &RuntimeContext) -> Result<SharedLibrary> {
    Ok(SharedLibrary {
        built_in: WorkflowCatalog::bundled(),
        named: NamedWorkflows::in_data_root(&ctx.paths.data_root),
        skills: SkillCatalog::installed(&ctx.paths.data_root).context("reading the skills")?,
        roster: super::load_roster_unwarned(ctx, None).context("reading the roster")?,
        computer: this_computer(ctx),
    })
}

pub(super) fn shown_approvals(ctx: &RuntimeContext, tasks: &[&Task]) -> ShownApprovals {
    if !Approval::is_in(tasks) {
        return ShownApprovals::default();
    }
    let shown = library(ctx).and_then(|library| Ok(library.shown_approvals()?));
    shown.unwrap_or_else(|error| {
        eprintln!("horch: the approvals in your workflows cannot be read: {error:#}");
        ShownApprovals::default()
    })
}

pub(super) struct Library {
    pub(super) shared: SharedLibrary,
    named: Vec<Stored>,
}

impl Library {
    fn load(ctx: &RuntimeContext, from: &Source) -> Result<Library> {
        let shared = library(ctx)?;
        Ok(match &from.dir {
            Some(dir) => Library {
                shared: SharedLibrary {
                    built_in: WorkflowCatalog::from_dir(&absolute(ctx, dir)?)?,
                    ..shared
                },
                named: Vec::new(),
            },
            None => Library {
                named: shared.named.list()?,
                shared,
            },
        })
    }

    pub(super) fn of_the_operator(ctx: &RuntimeContext) -> Result<Library> {
        Library::load(ctx, &Source { dir: None })
    }

    pub(super) fn id_of(&self, given: &str) -> Result<String> {
        Ok(self.find(given)?.id().to_string())
    }

    fn every(&self) -> Vec<Entry<'_>> {
        let built_in = self.shared.built_in.ids().into_iter().map(Entry::BuiltIn);
        built_in
            .chain(self.named.iter().map(Entry::Yours))
            .collect()
    }

    fn find(&self, given: &str) -> Result<Entry<'_>> {
        let mut entries = self.every();
        if let Some(at) = entries.iter().position(|entry| entry.id() == given) {
            return Ok(entries.swap_remove(at));
        }
        let is_named = |entry: &Entry| match entry {
            Entry::BuiltIn(id) => {
                is_same_name(given, id) || is_same_name(given, &self.label(entry))
            }
            Entry::Yours(stored) => stored.answers_to(given),
        };
        let mut found: Vec<Entry> = entries.into_iter().filter(is_named).collect();
        match found.len() {
            1 => Ok(found.remove(0)),
            0 => bail!(
                "'{given}' is not a workflow. The nearest: {}. Run horch workflow list",
                self.nearest(given).join(", ")
            ),
            _ => {
                let ids: Vec<&str> = found.iter().map(Entry::id).collect();
                bail!(
                    "'{given}' is the name of {} workflows. Give the id: {}",
                    ids.len(),
                    ids.join(", ")
                )
            }
        }
    }

    fn label(&self, entry: &Entry) -> String {
        match entry {
            Entry::BuiltIn(id) => self
                .shared
                .built_in
                .load(id)
                .map_or(id.clone(), |w| w.title),
            Entry::Yours(stored) => stored.label().to_string(),
        }
    }

    fn nearest(&self, given: &str) -> Vec<String> {
        let mut ranked: Vec<(f64, String)> = self
            .every()
            .iter()
            .map(|entry| {
                let of_name = likeness(given, &self.label(entry));
                (of_name.max(likeness(given, entry.id())), entry.id().into())
            })
            .collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        ranked.truncate(NEAREST);
        ranked.into_iter().map(|(_, id)| id).collect()
    }

    fn load_entry(&self, entry: &Entry) -> Result<Workflow> {
        let stored = match entry {
            Entry::BuiltIn(id) => return Ok(self.shared.built_in.load(id)?),
            Entry::Yours(stored) => stored,
        };
        let compiled = match &stored.graph {
            Ok(graph) => graph.compile(&self.shared.around()),
            Err(error) => Err(error.problems()),
        };
        compiled.map_err(|_| self.not_valid(entry))
    }

    fn not_valid(&self, entry: &Entry) -> anyhow::Error {
        let file = match entry {
            Entry::BuiltIn(id) => spec_path(id),
            Entry::Yours(stored) => stored.id.clone(),
        };
        let problems = self.problems(entry).join("\n");
        anyhow!("{file} is not a valid workflow:\n{problems}")
    }

    fn file<'a>(&'a self, entry: &Entry<'a>) -> Result<&'a str> {
        Ok(match entry {
            Entry::BuiltIn(id) => self.shared.built_in.yaml(id)?,
            Entry::Yours(stored) => &stored.text,
        })
    }

    fn problems(&self, entry: &Entry) -> Vec<String> {
        match entry {
            Entry::BuiltIn(id) => validate::check(&self.shared.built_in, id, &self.shared.around())
                .iter()
                .map(ToString::to_string)
                .collect(),
            Entry::Yours(stored) => stored
                .problems(&self.shared.around())
                .iter()
                .map(|problem| format!("{}: {problem}", stored.id))
                .collect(),
        }
    }

    fn offered(&self) -> Result<Offer<'_>> {
        let mut offer = Offer::default();
        for entry in self.every() {
            match (&entry, self.load_entry(&entry)) {
                (Entry::BuiltIn(_), Ok(workflow)) if workflow.not_fired => {}
                (_, Ok(workflow)) => offer.workflows.push((entry.source(), workflow)),
                (Entry::Yours(stored), Err(_)) => offer.drafts.push(stored),
                (Entry::BuiltIn(_), Err(error)) => return Err(error),
            }
        }
        Ok(offer)
    }
}

const NEAREST: usize = 3;

enum Entry<'a> {
    BuiltIn(String),
    Yours(&'a Stored),
}

impl Entry<'_> {
    fn id(&self) -> &str {
        match self {
            Entry::BuiltIn(id) => id,
            Entry::Yours(stored) => &stored.id,
        }
    }

    fn source(&self) -> &'static str {
        match self {
            Entry::BuiltIn(_) => BUILT_IN,
            Entry::Yours(_) => YOURS,
        }
    }
}

#[derive(Default)]
struct Offer<'a> {
    workflows: Vec<(&'static str, Workflow)>,
    drafts: Vec<&'a Stored>,
}

impl Offer<'_> {
    fn report_drafts(&self) {
        if !self.drafts.is_empty() {
            eprintln!(
                "{} of your workflows left out, because they have problems. Run horch workflow check",
                self.drafts.len()
            );
        }
    }
}

fn likeness(a: &str, b: &str) -> f64 {
    let pairs = |text: &str| -> BTreeSet<(char, char)> {
        let letters: Vec<char> = text.to_lowercase().chars().collect();
        letters.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (a, b) = (pairs(a), pairs(b));
    let all = (a.len() + b.len()).max(1);
    2.0 * a.intersection(&b).count() as f64 / all as f64
}

fn print_json(value: &impl Serialize) -> Result<()> {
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

fn markdown_table<const N: usize>(head: [&str; N], rows: Vec<[String; N]>) -> String {
    let line = |cells: &[String]| {
        let cells: String = cells
            .iter()
            .map(|c| match c.as_str() {
                "" => " |".to_string(),
                _ => format!(" {c} |"),
            })
            .collect();
        format!("|{cells}\n")
    };
    let mut out = line(&head.map(String::from));
    out.push_str(&format!("|{}\n", "---|".repeat(N)));
    for row in &rows {
        out.push_str(&line(row));
    }
    out
}

#[derive(Serialize)]
struct Listing {
    id: String,
    name: String,
    source: &'static str,
    state: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    not_fired: bool,
    category: String,
    phases: usize,
    gates: usize,
    web: String,
    toolchain: Vec<String>,
    summary: String,
}

impl Listing {
    fn of((source, workflow): (&'static str, Workflow)) -> Listing {
        Listing {
            name: workflow.title,
            source,
            state: "ready",
            not_fired: workflow.not_fired,
            phases: workflow.phases.len(),
            gates: workflow.phases.iter().filter(|p| p.gate.is_some()).count(),
            web: web_text(&workflow.web),
            id: workflow.id,
            category: workflow.category,
            toolchain: workflow.toolchain,
            summary: workflow.intent.replace('\n', " "),
        }
    }

    fn complete(&self, library: &Library) -> Result<Value> {
        let row = match library.find(&self.id)? {
            Entry::BuiltIn(id) => {
                let workflow = library.shared.built_in.load(&id)?;
                library.shared.row_of_a_built_in(&workflow)?
            }
            Entry::Yours(stored) => library.shared.row(stored),
        };
        let mut row = json!(row);
        if let (Some(row), Value::Object(listing)) = (row.as_object_mut(), json!(self)) {
            row.extend(listing);
        }
        Ok(row)
    }

    fn cells(&self) -> Vec<String> {
        vec![
            self.id.clone(),
            self.source.to_string(),
            self.category.clone(),
            self.phases.to_string(),
            self.gates.to_string(),
            self.web.clone(),
            tools_text(&self.toolchain),
            with_proof(self.not_fired, &self.summary),
        ]
    }
}

fn row_of_a_draft(library: &Library, stored: &Stored) -> Value {
    let row = library.shared.row(stored);
    let (phases, summary) = (row.nodes, row.description.replace('\n', " "));
    let mut row = json!(row);
    row["state"] = "draft".into();
    row["phases"] = phases.into();
    row["summary"] = summary.into();
    row
}

fn with_proof(not_fired: bool, text: &str) -> String {
    match not_fired {
        true => format!("({NOT_PROVEN}) {text}"),
        false => text.to_string(),
    }
}

fn web_text(web: &Web) -> String {
    match web {
        Web::Always(true) => "yes".into(),
        Web::Always(false) => "no".into(),
        Web::When(condition) => condition.when.clone(),
    }
}

fn tools_text(tools: &[String]) -> String {
    match tools {
        [] => "none".into(),
        _ => tools.join(", "),
    }
}

fn when_text(when: Option<&String>) -> String {
    when.cloned().unwrap_or_else(|| "always".into())
}

fn list(library: &Library, json: bool) -> Result<()> {
    let offer = library.offered()?;
    if json {
        return print_json(&json_rows(library, offer)?);
    }
    offer.report_drafts();
    let mut rows: Vec<Listing> = offer.workflows.into_iter().map(Listing::of).collect();
    rows.sort_by_key(|row| row.source != YOURS);
    if rows.is_empty() {
        output::println("0 workflows.");
        return Ok(());
    }
    let mut table = vec![[
        "ID",
        "SOURCE",
        "CATEGORY",
        "PHASES",
        "GATES",
        "WEB",
        "TOOLCHAIN",
        "SUMMARY",
    ]
    .map(String::from)
    .to_vec()];
    table.extend(rows.iter().map(Listing::cells));
    output::print(&aligned(&table));
    Ok(())
}

fn json_rows(library: &Library, offer: Offer) -> Result<Vec<Value>> {
    let drafts = offer.drafts.iter();
    let mut rows: Vec<Value> = drafts.map(|draft| row_of_a_draft(library, draft)).collect();
    for workflow in offer.workflows {
        rows.push(Listing::of(workflow).complete(library)?);
    }
    rows.sort_by_key(|row| match row["source"] == YOURS {
        true => (false, row["id"].as_str().map(str::to_string)),
        false => (true, None),
    });
    Ok(rows)
}

#[derive(Serialize)]
pub(super) struct Found {
    kind: &'static str,
    pub(super) id: String,
    name: String,
    source: &'static str,
    pub(super) score: f64,
    reason: String,
    summary: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    not_fired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl Found {
    pub(super) fn reason_and_note(&self) -> String {
        let proof = self.not_fired.then_some(NOT_PROVEN);
        let parts = [Some(self.reason.as_str()), proof, self.note.as_deref()];
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        parts.join("; ")
    }
}

fn note_of_the_skill(library: &Library, id: &str) -> Option<String> {
    library.shared.skills.lookup(id)?;
    Some(format!("a skill has this id too: horch skills read {id}"))
}

pub(super) fn matching(ctx: &RuntimeContext, words: &str) -> Result<Vec<Found>> {
    let library = Library::of_the_operator(ctx)?;
    Ok(ranked(&library, library.offered()?, words))
}

fn ranked(library: &Library, offer: Offer, words: &str) -> Vec<Found> {
    let searched: Vec<SearchedWorkflow> = offer
        .workflows
        .iter()
        .map(|(source, workflow)| SearchedWorkflow {
            workflow,
            skills: match *source {
                YOURS => logic_of_skills(library, workflow),
                _ => Vec::new(),
            },
        })
        .collect();
    let hits = rank_workflows(&searched, words);
    hits.into_iter()
        .filter_map(|hit| {
            let mut offered = offer.workflows.iter();
            let (source, workflow) = offered.find(|(_, w)| w.id == hit.id)?;
            Some(Found {
                kind: "workflow",
                note: note_of_the_skill(library, &hit.id),
                id: hit.id,
                name: workflow.title.clone(),
                source,
                score: hit.score,
                reason: hit.reason,
                not_fired: workflow.not_fired,
                summary: workflow.intent.replace('\n', " "),
            })
        })
        .collect()
}

fn logic_of_skills(library: &Library, workflow: &Workflow) -> Vec<LogicGraph> {
    let skills: BTreeSet<&String> = workflow.phases.iter().flat_map(|p| &p.skills).collect();
    skills
        .into_iter()
        .filter_map(|id| skill_logic(&library.shared.skills, id))
        .collect()
}

fn search(library: &Library, words: &str, json: bool) -> Result<()> {
    let offer = library.offered()?;
    offer.report_drafts();
    let found = ranked(library, offer, words);
    if json {
        return print_json(&found);
    }
    if found.is_empty() {
        output::println("0 workflows match.");
        return Ok(());
    }
    let mut table = vec![["ID", "SOURCE", "SCORE", "NAME", "SUMMARY"]
        .map(String::from)
        .to_vec()];
    table.extend(found.into_iter().map(|hit| {
        let score = format!("{:.3}", hit.score);
        let summary = with_proof(hit.not_fired, &hit.summary);
        vec![hit.id, hit.source.into(), score, hit.name, summary]
    }));
    output::print(&aligned(&table));
    Ok(())
}

fn show(library: &Library, given: &str, yaml: bool) -> Result<()> {
    let entry = library.find(given)?;
    if yaml {
        output::print(library.file(&entry)?);
        return Ok(());
    }
    let workflow = library.load_entry(&entry)?;
    let steps = library.shared.built_in.final_steps()?;
    let head = head_text(library, &entry, &workflow)?;
    output::print(&format!(
        "{head}\n{}\n{}\n{}\n{}",
        questions_text(&workflow.questions),
        phases_text(&workflow.phases),
        final_steps_text(&workflow, &steps),
        toolchain_text(&workflow, &steps),
    ));
    Ok(())
}

fn head_text(library: &Library, entry: &Entry, workflow: &Workflow) -> Result<String> {
    let shared = &library.shared;
    let hints = match findings(&[], &shared.detail(entry.id())?.hints) {
        hints if hints.is_empty() => hints,
        hints => format!("\n{hints}"),
    };
    let guide_of = |id: &str| shared.built_in.guide(id).map(str::trim_end);
    if let Some(guide) = guide_of(entry.id()) {
        return Ok(format!("{guide}\n{hints}"));
    }
    let own = format!("# {}\n\n{}\n", workflow.title, workflow.intent);
    let original = match entry {
        Entry::BuiltIn(_) => None,
        Entry::Yours(stored) => stored.graph.as_ref().ok().and_then(Graph::original),
    };
    let Some(original) = original else {
        return Ok(own + &hints);
    };
    let (id, title) = (&original.id, &original.title);
    let guide = guide_of(id).unwrap_or(&original.intent);
    Ok(format!(
        "{own}\nA copy of {id} ({title}).\n{hints}\nThe guide of the original does not know the changes of this copy:\n\n{guide}\n"
    ))
}

fn questions_text(questions: &[Question]) -> String {
    if questions.is_empty() {
        return "## Questions\n\nNone.\n".into();
    }
    let rows = questions.iter().map(|q| {
        let answers = match q.choices().as_slice() {
            [] => format!("{:?}", q.kind).to_lowercase(),
            choices => choices.join(", "),
        };
        let default = q.default.as_ref().map(|d| d.0.clone());
        [
            q.id.clone(),
            q.ask.clone(),
            answers,
            default.unwrap_or_else(|| "none: give an answer".into()),
        ]
    });
    let head = ["Id", "Question", "Answers", "Default"];
    format!("## Questions\n\n{}", markdown_table(head, rows.collect()))
}

fn phases_text(phases: &[Phase]) -> String {
    let rows = phases.iter().map(|p| {
        let output = match &p.fan_out {
            Some(fan_out) => format!("the tickets of {}", fan_out.map),
            None => p.artifact.join(", "),
        };
        [
            p.id.clone(),
            p.title.clone(),
            p.teammate.primary.clone(),
            p.after.join(", "),
            when_text(p.when.as_ref()),
            output,
            p.gate.as_ref().map(gate_text).unwrap_or_default(),
        ]
    });
    let head = ["Id", "Title", "Teammate", "After", "When", "Output", "Gate"];
    format!("## Phases\n\n{}", markdown_table(head, rows.collect()))
}

fn gate_text(gate: &Gate) -> String {
    match (&gate.default, gate.timeout_s) {
        (Some(default), Some(limit)) => {
            format!("{} (default {default} after {limit}s)", gate.ask)
        }
        _ => gate.ask.clone(),
    }
}

fn final_steps_text(workflow: &Workflow, steps: &FinalSteps) -> String {
    let rows = workflow.final_steps.iter().map(|step| {
        let [title, teammate, gate] = match steps.get(&step.step) {
            Some(FinalStep::Ticket(ticket)) => [
                ticket.phase.title.clone(),
                ticket.phase.teammate.primary.clone(),
                ticket
                    .phase
                    .gate
                    .as_ref()
                    .map(gate_text)
                    .unwrap_or_default(),
            ],
            Some(FinalStep::Orchestrator { title, .. }) => {
                [title.clone(), "orchestrator".into(), String::new()]
            }
            None => ["not in _final.yaml".into(), String::new(), String::new()],
        };
        [
            step.step.clone(),
            title,
            teammate,
            when_text(step.when.as_ref()),
            gate,
        ]
    });
    let head = ["Step", "Title", "Teammate", "When", "Gate"];
    format!("## Final steps\n\n{}", markdown_table(head, rows.collect()))
}

fn step_tools<'a>(workflow: &'a Workflow, steps: &'a FinalSteps) -> Vec<(&'a str, &'a [String])> {
    workflow
        .final_steps
        .iter()
        .filter_map(|step| match steps.get(&step.step)? {
            FinalStep::Ticket(ticket) if !ticket.toolchain.is_empty() => {
                Some((step.step.as_str(), ticket.toolchain.as_slice()))
            }
            _ => None,
        })
        .collect()
}

fn toolchain_text(workflow: &Workflow, steps: &FinalSteps) -> String {
    let mut out = format!("## Toolchain\n\n{}\n", tools_text(&workflow.toolchain));
    for (step, tools) in step_tools(workflow, steps) {
        out.push_str(&format!("The step {step} needs {}.\n", tools_text(tools)));
    }
    out
}

fn check(library: &Library, id: Option<String>, tools: bool) -> Result<ExitCode> {
    let entries = match &id {
        Some(id) => vec![library.find(id)?],
        None => library.every(),
    };
    let mut problems: Vec<String> = Vec::new();
    for entry in &entries {
        let mut found = library.problems(entry);
        if tools {
            found.extend(absent_tools(library, entry));
        }
        found.retain(|problem| !problems.contains(problem));
        problems.append(&mut found);
    }
    for problem in &problems {
        output::println(problem);
    }
    if let (Some(_), [entry]) = (&id, &entries[..]) {
        let hints = library.shared.detail(entry.id())?.hints;
        output::print(&findings(&[], &hints));
    }
    output::println(&format!(
        "{} workflows, {} problems.",
        entries.len(),
        problems.len()
    ));
    Ok(match problems.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::from(horch::exit::FAILURE),
    })
}

fn absent_tools(library: &Library, entry: &Entry) -> Vec<String> {
    let steps = library.shared.built_in.final_steps();
    let (Ok(workflow), Ok(steps)) = (library.load_entry(entry), steps) else {
        return Vec::new();
    };
    let file = match entry {
        Entry::BuiltIn(id) => spec_path(id),
        Entry::Yours(stored) => stored.id.clone(),
    };
    let of_steps = step_tools(&workflow, &steps);
    let of_steps = of_steps.iter().flat_map(|(_, tools)| tools.iter());
    let of_phases = workflow.phases.iter().filter_map(toolchain::of_phase);
    let yaml_tools = workflow.toolchain.iter().chain(of_steps).cloned();
    let names: BTreeSet<String> = yaml_tools.chain(of_phases).collect();
    let names: Vec<String> = names.into_iter().collect();
    toolchain::absent(&names)
        .iter()
        .map(|name| {
            let hint = toolchain::install_hint(name);
            format!("{file}: toolchain: '{name}' is not on this host{hint}")
        })
        .collect()
}

fn plan(ctx: &RuntimeContext, args: &PlanArgs) -> Result<()> {
    let library = Library::load(ctx, &args.from)?;
    let repo = repo_root(ctx, args.repo.as_deref())?;
    let repo_check = args
        .check
        .clone()
        .or_else(|| horch_core::roster::suggested_check(&repo))
        .or_else(|| args.next.then(|| REPO_CHECK.to_string()));
    let planning = Planning {
        ctx,
        args,
        library,
        repo,
        repo_check,
    };
    planning.run()
}

struct Files {
    map: String,
    request: RequestFile,
    tickets: Vec<(String, String)>,
    gates: usize,
}

struct RequestFile {
    name: String,
    text: String,
}

struct Planning<'a> {
    ctx: &'a RuntimeContext,
    args: &'a PlanArgs,
    library: Library,
    repo: PathBuf,
    repo_check: Option<String>,
}

impl Planning<'_> {
    fn run(&self) -> Result<()> {
        let entry = self.library.find(&self.args.id)?;
        let id = entry.id();
        if !self.library.problems(&entry).is_empty() {
            return Err(self.library.not_valid(&entry));
        }
        let mut workflow = self.library.load_entry(&entry)?;
        let steps = self.library.shared.built_in.final_steps()?;
        let answers = answers::parse_pairs(&self.args.answer)?;
        if self.args.next {
            return self.next(&workflow, &steps, answers);
        }
        let request = self.request()?;
        let writes_only_to_its_folder = match &entry {
            Entry::BuiltIn(_) => false,
            Entry::Yours(stored) => stored.graph.as_ref().is_ok_and(|g| g.fork_of.is_none()),
        };
        if writes_only_to_its_folder && !answers.contains_key(FOLDER_QUESTION) {
            self.default_to_a_free_folder(&mut workflow, &steps, &answers)?;
        }
        let options = self.options(answers);
        let planned = plan::plan(&workflow, &steps, &options)?;
        let (refusal, about_old_reports) = self.old_reports(&workflow, &planned, &options)?;
        let mut warnings = plan::gate_warnings(&workflow, &planned);
        warnings.extend(about_old_reports);
        if matches!(entry, Entry::BuiltIn(_)) {
            warnings.extend(hooks_that_no_claim_runs(&workflow));
        }
        for warning in warnings {
            eprintln!("warning: {warning}");
        }
        for tool in toolchain::absent(&planned.toolchain) {
            let hint = toolchain::install_hint(tool);
            eprintln!("warning: '{tool}' of the toolchain is not on this host{hint}");
        }
        match (self.out(), request) {
            (Some(out), Some(request)) => {
                if let Some(refusal) = refusal {
                    bail!(refusal);
                }
                let source = self.library.shared.built_in.source(id, &self.repo)?;
                let files = plan_files(&planned, &source, &absolute(self.ctx, out)?, request);
                self.write(out, &files, &planned)
            }
            (Some(out), None) => Err(self.request_is_absent(out)),
            (None, _) => {
                if let Some(refusal) = refusal {
                    eprintln!("warning: {refusal}");
                }
                self.dry_run(&workflow, &planned)
            }
        }
    }

    fn default_to_a_free_folder(
        &self,
        workflow: &mut Workflow,
        steps: &FinalSteps,
        answers: &Answers,
    ) -> Result<()> {
        let mut folder = workflow.id.clone();
        for number in 2.. {
            let mut answers = answers.clone();
            answers.insert(FOLDER_QUESTION.into(), folder.clone());
            let options = self.options(answers);
            let planned = plan::plan(workflow, steps, &options)?;
            let old = self.old_reports(workflow, &planned, &options)?;
            if old.0.is_none() {
                break;
            }
            folder = format!("{}-{number}", workflow.id);
        }
        let mut questions = workflow.questions.iter_mut();
        if let Some(question) = questions.find(|q| q.id == FOLDER_QUESTION) {
            question.default = Some(Scalar(folder));
        }
        Ok(())
    }

    fn old_reports(
        &self,
        workflow: &Workflow,
        planned: &Plan,
        options: &PlanOptions,
    ) -> Result<(Option<String>, Vec<String>)> {
        let git = Git::new(&self.ctx.bins.harness.git);
        let found = plan::earlier_reports(workflow, planned, options, &git, &self.repo)
            .context("looking for the reports of an earlier run");
        match found {
            Ok(earlier) => Ok((earlier.refusal(&self.repo), earlier.warnings())),
            Err(error) if self.out().is_none() => Ok((None, vec![format!("{error:#}")])),
            Err(error) => Err(error),
        }
    }

    fn request(&self) -> Result<Option<String>> {
        let Some(given) = &self.args.request else {
            return Ok(None);
        };
        let text = match given.strip_prefix('@') {
            Some(file) => {
                let path = absolute(self.ctx, Path::new(file))?;
                std::fs::read_to_string(&path)
                    .with_context(|| format!("--request {given}: reading {}", path.display()))?
            }
            None => given.clone(),
        };
        if text.trim().is_empty() {
            bail!("--request: the request is empty");
        }
        Ok(Some(text))
    }

    fn request_is_absent(&self, out: &Path) -> anyhow::Error {
        anyhow!(
            "--out needs --request, because each ticket names the request of the operator. \
             Put the request, word for word, in the place of <request>:\n  {}\n\
             To read it from a file, use --request @path/to/file",
            self.args.command_with_a_request(out)
        )
    }

    fn options(&self, answers: Answers) -> PlanOptions {
        PlanOptions {
            include: self.args.include.clone(),
            skip: self.args.skip.clone(),
            scope: self.args.scope.clone(),
            keep_reports: self.args.keep_report.clone(),
            repo_check: self.repo_check.clone(),
            answers,
            allow_missing_answers: self.args.next,
        }
    }

    fn out(&self) -> Option<&Path> {
        self.args.out.as_deref().filter(|_| !self.args.dry_run)
    }

    fn next(&self, workflow: &Workflow, steps: &FinalSteps, given: Answers) -> Result<()> {
        let run = RunTasks::active(self.ctx, &self.repo)?;
        let map = newest_map(&self.repo, &workflow.id, &run.tasks)?;
        let mut answers = map.answers()?;
        answers.extend(given);
        let recorded = plan::recorded_choice(&map.text);
        let mut options = self.options(answers);
        let and_given = |recorded: Vec<String>, given: &[String], undone_by: &[String]| {
            let kept = recorded.into_iter().filter(|id| !undone_by.contains(id));
            kept.chain(given.iter().cloned()).collect()
        };
        options.include = and_given(recorded.include, &self.args.include, &self.args.skip);
        options.skip = and_given(recorded.skip, &self.args.skip, &self.args.include);
        let planned = plan::plan(workflow, steps, &options)?;
        self.print_progress(&run, &plan::progress(&planned, &run.tasks))
    }

    fn dry_run(&self, workflow: &Workflow, planned: &Plan) -> Result<()> {
        if self.args.json {
            let mut value = serde_json::to_value(planned)?;
            value["questions"] = json!(workflow.questions);
            value["gates"] = json!(planned.gates());
            value["written"] = json!(false);
            return print_json(&value);
        }
        let rows = planned.tickets.iter().map(|t| {
            [
                t.id.clone(),
                t.title.clone(),
                t.primary.clone(),
                yes_no(t.parallel),
                t.own.join(", "),
                t.check.clone().unwrap_or_else(|| "none".into()),
                t.blocked_by.join(", "),
                t.gate.as_ref().map(gate_text).unwrap_or_default(),
            ]
        });
        let questions = questions_text(&workflow.questions);
        let notes = notes(planned);
        let head = [questions, notes].join("\n");
        print_dry_run(head.trim_end(), rows.collect(), planned.gates());
        Ok(())
    }

    fn write(&self, out: &Path, files: &Files, planned: &Plan) -> Result<()> {
        let dir = absolute(self.ctx, out)?;
        let map_path = out.join("MAP.md");
        let chosen = super::recipes::verify_setting(self.ctx.settings.verify.as_deref())?;
        if dir.join("MAP.md").exists() && !self.args.force {
            bail!("{} exists: pass --force to replace it", map_path.display());
        }
        let old = OldFiles::in_dir(&dir, files)?;
        old.refuse_to_replace(out)?;
        let staged = staging_dir(&dir)?;
        let checked = self.write_and_check(&staged, files);
        let placed = checked.and_then(|()| place(&staged, &dir, &old.unchanged));
        if staged.exists() {
            std::fs::remove_dir_all(&staged)
                .with_context(|| format!("removing {}", staged.display()))?;
        }
        placed?;
        for name in &old.changed {
            eprintln!(
                "warning: {} is a ticket of an earlier plan that a person changed or an older \
                 horch wrote. It stays, and the new map does not use it",
                out.join(name).display()
            );
        }
        report_written(out, files, planned, &old.unchanged, self.args.json)?;
        if !self.args.json {
            output::print(&new_run_text(planned, chosen));
        }
        Ok(())
    }

    fn write_and_check(&self, staged: &Path, files: &Files) -> Result<()> {
        let map_path = staged.join("MAP.md");
        fsx::write_atomic(&map_path, files.map.as_bytes(), 0o644)?;
        let request = &files.request;
        fsx::write_atomic(&staged.join(&request.name), request.text.as_bytes(), 0o644)?;
        for (name, text) in &files.tickets {
            fsx::write_atomic(&staged.join(name), text.as_bytes(), 0o644)?;
        }
        let selector = map::Selector::new(
            self.library.shared.skills.clone(),
            self.library.shared.roster.clone(),
            Some(horch::project::project_facts(&self.repo)),
        )?;
        let (_, problems) = map::check(&map_path, &self.repo, &selector)?;
        if !problems.is_empty() {
            let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
            bail!("the written map fails the map check:\n{}", lines.join("\n"));
        }
        Ok(())
    }

    fn print_progress(&self, run: &RunTasks, rows: &[PhaseProgress]) -> Result<()> {
        if self.args.json {
            return print_json(&rows);
        }
        let head = match &run.slug {
            Some(slug) => format!("Run {slug}:"),
            None => format!(
                "No active run in {}. Every phase is unqueued.",
                self.repo.display()
            ),
        };
        output::print(&format!("{head}\n{}", aligned(&progress_rows(rows))));
        Ok(())
    }
}

fn plan_files(planned: &Plan, source: &str, dir: &Path, request: String) -> Files {
    let name = request_file_name(dir, &request);
    let path = dir.join(&name);
    let ticket = |t: &plan::PlannedPhase| {
        let text = plan::render_ticket(&planned.id, source, t, &path);
        (t.ticket_name(), text)
    };
    Files {
        map: plan::render_map(planned, source),
        request: RequestFile {
            name,
            text: request,
        },
        tickets: planned.tickets.iter().map(ticket).collect(),
        gates: planned.gates(),
    }
}

fn request_file_name(dir: &Path, request: &str) -> String {
    let mut name = "request.md".to_string();
    let mut number = 1;
    while holds_another_request(&dir.join(&name), request) {
        number += 1;
        name = format!("request-{number}.md");
    }
    name
}

fn holds_another_request(path: &Path, request: &str) -> bool {
    path.exists() && !std::fs::read(path).is_ok_and(|held| held == request.as_bytes())
}

fn is_request_file(path: &Path) -> bool {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    stem == "request" || stem.starts_with("request-")
}

fn notes(planned: &Plan) -> String {
    let mut out = String::new();
    if let Some(line) = answers::line(&planned.answers) {
        out.push_str(&format!("{line}\n"));
    }
    if !planned.defaulted.is_empty() {
        let used = planned.defaulted.join(", ");
        out.push_str(&format!("Default used for: {used}\n"));
    }
    for gate in &planned.dropped_gates {
        let place = match &gate.step {
            Some(step) => format!("final step {step}"),
            None => format!("phase {}", gate.phase),
        };
        out.push_str(&format!("Question dropped with {place}: {}\n", gate.ask));
    }
    for ask in &planned.closing_gates {
        out.push_str(&format!("Question before the closing steps: {ask}\n"));
    }
    out
}

fn yes_no(value: bool) -> String {
    if value { "yes" } else { "no" }.into()
}

fn print_dry_run(head: &str, rows: Vec<[String; 8]>, gates: usize) {
    let phases = rows.len();
    let columns = [
        "Id",
        "Title",
        "Persona",
        "Parallel",
        "Own",
        "Check",
        "Blocked by",
        "Gate",
    ];
    output::print(&format!(
        "{head}\n\n## Phases\n\n{}\nDry run: {phases} phases ({gates} gates). Nothing was written.\n",
        markdown_table(columns, rows)
    ));
}

pub(super) fn absolute(ctx: &RuntimeContext, path: &Path) -> Result<PathBuf> {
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

#[derive(Default)]
struct OldFiles {
    in_the_way: Vec<String>,
    unchanged: Vec<String>,
    changed: Vec<String>,
}

impl OldFiles {
    fn in_dir(dir: &Path, files: &Files) -> Result<OldFiles> {
        let mut old = OldFiles::default();
        if !dir.exists() {
            return Ok(old);
        }
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let mut new_names = files.tickets.iter().map(|(name, _)| name.as_str());
            let is_new = name.eq_ignore_ascii_case("MAP.md")
                || new_names.any(|new| name.eq_ignore_ascii_case(new));
            let is_markdown = path.extension().is_some_and(|e| e == "md");
            if !is_new && (!is_markdown || !path.is_file() || is_request_file(&path)) {
                continue;
            }
            let text = std::fs::read(&path).unwrap_or_default();
            let text = String::from_utf8_lossy(&text);
            let list = match (is_new, plan::is_unchanged_since_the_plan(&text)) {
                (true, true) => continue,
                (true, false) => &mut old.in_the_way,
                (false, true) => &mut old.unchanged,
                (false, false) if plan::is_of_a_plan(&text) => &mut old.changed,
                (false, false) => continue,
            };
            list.push(name.into_owned());
        }
        for list in [&mut old.in_the_way, &mut old.unchanged, &mut old.changed] {
            list.sort();
        }
        Ok(old)
    }

    fn refuse_to_replace(&self, out: &Path) -> Result<()> {
        if self.in_the_way.is_empty() {
            return Ok(());
        }
        let names: String = self
            .in_the_way
            .iter()
            .map(|name| format!("  {}\n", out.join(name).display()))
            .collect();
        bail!(
            "the plan has files with these names, and a person wrote or changed the ones that \
             are there, or an older horch wrote them:\n{names}\
             Move them away, or pass another folder with --out. --force does not replace them."
        )
    }
}

fn place(staged: &Path, dir: &Path, to_remove: &[String]) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for name in to_remove {
        let old = dir.join(name);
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

fn hooks_that_no_claim_runs(workflow: &Workflow) -> Option<String> {
    let hooks_of = |w: &Workflow| {
        let of_phases = w.phases.iter().filter(|p| !p.hooks.is_empty());
        let of_phases: Vec<_> = of_phases.map(|p| (p.id.clone(), p.hooks.clone())).collect();
        (w.hooks.clone(), of_phases)
    };
    let id = &workflow.id;
    let built_in = WorkflowCatalog::bundled().load(id);
    let run_by_a_claim = built_in.as_ref().map(hooks_of).unwrap_or_default();
    (hooks_of(workflow) != run_by_a_claim).then(|| {
        format!("the hooks of {id} in --dir do not run: a claim reads only the hooks of the built-in workflows")
    })
}

fn new_run_text(planned: &Plan, chosen: Option<VerifyProfile>) -> String {
    let reviewed = planned.tickets.iter().filter(|t| t.review != Review::None);
    let reviewed: Vec<&str> = reviewed.map(|t| t.id.as_str()).collect();
    let reviewed = reviewed.join(", ");
    let local = if planned.is_private() {
        " --no-push"
    } else {
        ""
    };
    let command = format!("For a new run: horch ledger run new <slug>{local}");
    match chosen {
        _ if reviewed.is_empty() => format!("{command}\n"),
        None => format!(
            "{command} --verify full\n\
             --verify full gives a code review to the phases that ask for one: {reviewed}\n"
        ),
        Some(profile) if profile.steps().contains(&StepName::CodeSweep) => format!("{command}\n"),
        Some(profile) => format!(
            "{command}\n\
             {VERIFY_ENV} is {profile}, so the code reviews of these phases do not run: {reviewed}\n"
        ),
    }
}

fn report_written(
    out: &Path,
    files: &Files,
    planned: &Plan,
    removed: &[String],
    json: bool,
) -> Result<()> {
    let gates = files.gates;
    let removed: Vec<String> = removed
        .iter()
        .map(|name| out.join(name).display().to_string())
        .collect();
    let map_path = out.join("MAP.md");
    let request = out.join(&files.request.name);
    if json {
        let tickets: Vec<&String> = files.tickets.iter().map(|(name, _)| name).collect();
        return print_json(&json!({
            "map": map_path,
            "request": request,
            "tickets": tickets,
            "gates": gates,
            "defaulted": planned.defaulted,
            "dropped_gates": planned.dropped_gates,
            "closing_gates": planned.closing_gates,
            "removed": removed,
            "written": true,
        }));
    }
    output::print(&notes(planned));
    if !removed.is_empty() {
        let removed = removed.join(", ");
        output::println(&format!("Removed from the earlier plan: {removed}"));
    }
    output::println(&format!("Request: {}", request.display()));
    output::println(&format!(
        "Wrote {} and {} tickets ({gates} gates). Run next: horch ledger add-map --dry-run {}",
        map_path.display(),
        files.tickets.len(),
        shell_word(&map_path.to_string_lossy())
    ));
    Ok(())
}

#[derive(Default)]
struct RunTasks {
    slug: Option<String>,
    tasks: Vec<Task>,
}

impl RunTasks {
    fn active(ctx: &RuntimeContext, repo: &Path) -> Result<RunTasks> {
        if !ctx.paths.ledger_db.exists() {
            return Ok(RunTasks::default());
        }
        let store = Store::open_read_only(&ctx.paths.ledger_db)?;
        let active = runs::of_project(store.conn(), repo)?
            .iter()
            .any(|r| r.status == RunStatus::Active.as_str());
        if !active {
            return Ok(RunTasks::default());
        }
        let workspace = ctx.herdr.workspace.as_ref().map(|w| w.as_str().to_string());
        let (run, _) = runs::resolve(store.conn(), repo, None, workspace.as_deref())?;
        Ok(RunTasks {
            tasks: tasks::of_run(store.conn(), &run.run_id)?,
            slug: Some(run.slug),
        })
    }
}

#[derive(Default)]
struct RecordedMap {
    path: PathBuf,
    text: String,
}

impl RecordedMap {
    fn answers(&self) -> Result<Answers> {
        answers::read_line(&self.text).with_context(|| self.path.display().to_string())
    }
}

fn newest_map(repo: &Path, id: &str, tasks: &[Task]) -> Result<RecordedMap> {
    let of_workflow = format!("{id}/");
    let head = format!("# Map: {id}\n");
    let mut newest_first: Vec<&Task> = tasks
        .iter()
        .filter(|t| {
            t.phase
                .as_ref()
                .is_some_and(|p| p.starts_with(&of_workflow))
        })
        .collect();
    newest_first.sort_by_key(|t| std::cmp::Reverse(t.seq));
    let maps = newest_first
        .iter()
        .filter_map(|t| t.task_file.as_ref())
        .map(|file| repo.join(file).with_file_name("MAP.md"))
        .filter(|path| path.is_file());
    for path in maps {
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        if text.starts_with(&head) {
            return Ok(RecordedMap { path, text });
        }
    }
    Ok(RecordedMap::default())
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

#[cfg(test)]
mod tests {
    use super::*;
    use horch_core::roster::Roster;
    use horch_core::routing::runs_on::{Computer, ThisComputer};

    fn library(names: &[&str]) -> Library {
        let dir = tempfile::tempdir().unwrap();
        let store = NamedWorkflows::in_data_root(dir.path());
        for name in names {
            let text = json!({
                "version": 1, "id": "a", "name": name, "description": "d", "edges": [],
                "nodes": [{"id": "n1", "skill": "tdd", "teammate": "opus", "x": 0, "y": 0}],
            });
            store.create(serde_json::from_value(text).unwrap()).unwrap();
        }
        Library {
            named: store.list().unwrap(),
            shared: SharedLibrary {
                built_in: WorkflowCatalog::bundled(),
                named: store,
                skills: SkillCatalog::bundled().unwrap(),
                roster: Roster::builtin().unwrap(),
                computer: ThisComputer::new(Box::new(Computer::with_every_harness)),
            },
        }
    }

    #[test]
    fn a_workflow_is_found_by_its_id_and_by_its_name_in_any_case() {
        let library = library(&["Blue Door"]);
        let title = library.shared.built_in.load("wf-video").unwrap().title;
        for (given, id) in [
            ("blue-door", "blue-door"),
            ("BLUE door", "blue-door"),
            ("wf-video", "wf-video"),
            (&title.to_uppercase(), "wf-video"),
        ] {
            assert_eq!(library.find(given).unwrap().id(), id, "{given}");
        }
    }

    #[test]
    fn the_nearest_names_come_first() {
        let library = library(&["Blue Door", "Blue Floor"]);
        assert_eq!(
            library.nearest("blue dor")[..2],
            ["blue-door", "blue-floor"]
        );
    }
}
