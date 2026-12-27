use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{anyhow, bail, Context, Result};
use horch_core::fsx;
use horch_core::roster::Roster;
use horch_core::runtime::RuntimeContext;
use horch_core::skills::workflow as legacy;
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::model::RunStatus;
use horch_core::taskledger::tasks::{self, Task};
use horch_core::taskledger::{map, runs, Store};
use horch_core::workflows::answers::{self, Answers};
use horch_core::workflows::catalog::{spec_path, WorkflowCatalog};
use horch_core::workflows::plan::{self, PhaseProgress, Plan, PlanOptions};
use horch_core::workflows::schema::{
    FinalStep, FinalSteps, Gate, Phase, Question, Web, Workflow, REPO_CHECK,
};
use horch_core::workflows::toolchain;
use horch_core::workflows::validate::{self, Surroundings};
use serde::Serialize;
use serde_json::json;

use super::spawn::shell_quote;
use crate::output;

#[derive(clap::Subcommand)]
pub enum WorkflowCommand {
    /// List the workflows.
    List {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Print the guide, the questions, the phases and the final steps of a
    /// workflow, or its file with --yaml.
    Show {
        /// The id of the workflow.
        id: String,
        /// Print workflow.yaml as it is.
        #[arg(long)]
        yaml: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Validate 1 workflow or all of them. Exits 1 on a problem.
    Check {
        /// The id of the workflow. Default: every workflow.
        id: Option<String>,
        /// Also look for each program of the toolchain on this host.
        #[arg(long)]
        tools: bool,
        #[command(flatten)]
        from: Source,
    },
    /// Print the questions and phases of a workflow, or write its MAP.md and
    /// 1 ticket per phase with --out and --request.
    Plan(PlanArgs),
}

#[derive(clap::Args)]
pub struct Source {
    /// Read the workflows from this folder instead of the built-in ones.
    #[arg(long, value_name = "PATH")]
    dir: Option<PathBuf>,
}

#[derive(clap::Args)]
pub struct PlanArgs {
    /// The id of the workflow.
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
    /// file. Required with --out, except for a workflow in a skill.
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
    /// Print the plan and write nothing, also with --out.
    #[arg(long)]
    dry_run: bool,
    /// Print which phases of the active run are completed, active,
    /// gate-waiting, queued or unqueued.
    #[arg(long, conflicts_with_all = ["out", "dry_run", "force", "request"])]
    next: bool,
    /// Replace an existing MAP.md in --out.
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

fn shell_word(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_./=,:".contains(c);
    match !text.is_empty() && text.chars().all(is_plain) {
        true => text.to_string(),
        false => shell_quote(text),
    }
}

pub fn run(ctx: &RuntimeContext, command: WorkflowCommand) -> Result<ExitCode> {
    match command {
        WorkflowCommand::List { json, from } => list(&Library::load(ctx, &from)?, json)?,
        WorkflowCommand::Show { id, yaml, from } => show(&Library::load(ctx, &from)?, &id, yaml)?,
        WorkflowCommand::Check { id, tools, from } => {
            return check(&Library::load(ctx, &from)?, id, tools)
        }
        WorkflowCommand::Plan(args) => plan(ctx, &args)?,
    }
    Ok(ExitCode::SUCCESS)
}

struct Library {
    workflows: WorkflowCatalog,
    skills: SkillCatalog,
    roster: Roster,
    legacy: Vec<String>,
}

impl Library {
    fn load(ctx: &RuntimeContext, from: &Source) -> Result<Library> {
        let skills = SkillCatalog::installed(&ctx.paths.data_root)?;
        let (workflows, legacy) = match &from.dir {
            Some(dir) => (WorkflowCatalog::from_dir(&absolute(ctx, dir)?)?, Vec::new()),
            None => {
                let bundled = WorkflowCatalog::bundled();
                let ids = bundled.ids();
                let mut legacy = legacy::workflow_ids(&skills);
                legacy.retain(|id| !ids.contains(id));
                (bundled, legacy)
            }
        };
        Ok(Library {
            workflows,
            skills,
            roster: super::load_roster_unwarned(ctx, None)?,
            legacy,
        })
    }

    fn is_legacy(&self, id: &str) -> bool {
        self.legacy.iter().any(|l| l == id)
    }

    fn refuse_legacy(&self, id: &str) -> Result<()> {
        if self.is_legacy(id) {
            bail!(
                "'{id}' has no {}. {} holds it, and only list and plan without --answer or --request read that file",
                spec_path(id),
                legacy::spec_path(id)
            );
        }
        Ok(())
    }

    fn problems(&self, id: &str) -> Vec<String> {
        let around = Surroundings {
            roster: &self.roster,
            skills: &self.skills,
        };
        validate::check(&self.workflows, id, &around)
            .iter()
            .map(ToString::to_string)
            .collect()
    }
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
    category: String,
    phases: usize,
    gates: usize,
    web: Option<String>,
    toolchain: Option<Vec<String>>,
    summary: String,
}

impl Listing {
    fn of(workflow: Workflow) -> Listing {
        Listing {
            phases: workflow.phases.len(),
            gates: workflow.phases.iter().filter(|p| p.gate.is_some()).count(),
            web: Some(web_text(&workflow.web)),
            id: workflow.id,
            category: workflow.category,
            toolchain: Some(workflow.toolchain),
            summary: workflow.intent,
        }
    }

    fn of_legacy(skills: &SkillCatalog, id: &str) -> Result<Listing> {
        let listing = legacy::listing(skills, id, &legacy::load(skills, id)?);
        Ok(Listing {
            id: listing.id,
            category: listing.category,
            phases: listing.phases,
            gates: listing.gates,
            web: None,
            toolchain: None,
            summary: listing.summary,
        })
    }

    fn cells(&self) -> Vec<String> {
        let absent = || "-".to_string();
        vec![
            self.id.clone(),
            self.category.clone(),
            self.phases.to_string(),
            self.gates.to_string(),
            self.web.clone().unwrap_or_else(absent),
            self.toolchain.as_deref().map_or_else(absent, tools_text),
            self.summary.clone(),
        ]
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
    let mut rows = Vec::new();
    for id in library.workflows.ids() {
        let workflow = library.workflows.load(&id)?;
        if !workflow.not_fired {
            rows.push(Listing::of(workflow));
        }
    }
    for id in &library.legacy {
        rows.push(Listing::of_legacy(&library.skills, id)?);
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    if json {
        return print_json(&rows);
    }
    if rows.is_empty() {
        output::println("0 workflows.");
        return Ok(());
    }
    let mut table = vec![[
        "ID",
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

fn show(library: &Library, id: &str, yaml: bool) -> Result<()> {
    library.refuse_legacy(id)?;
    if yaml {
        output::print(library.workflows.yaml(id)?);
        return Ok(());
    }
    let workflow = library.workflows.load(id)?;
    let steps = library.workflows.final_steps()?;
    let guide = match library.workflows.guide(id) {
        Some(guide) => guide.trim_end().to_string(),
        None => format!("# {}\n\n{}", workflow.title, workflow.intent),
    };
    output::print(&format!(
        "{guide}\n\n{}\n{}\n{}\n{}",
        questions_text(&workflow.questions),
        phases_text(&workflow.phases),
        final_steps_text(&workflow, &steps),
        toolchain_text(&workflow, &steps),
    ));
    Ok(())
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
    let ids = match id {
        Some(id) => {
            library.refuse_legacy(&id)?;
            library.workflows.yaml(&id)?;
            vec![id]
        }
        None => library.workflows.ids(),
    };
    let mut problems: Vec<String> = Vec::new();
    for id in &ids {
        let mut found = library.problems(id);
        if tools {
            found.extend(absent_tools(&library.workflows, id));
        }
        found.retain(|problem| !problems.contains(problem));
        problems.append(&mut found);
    }
    for problem in &problems {
        output::println(problem);
    }
    output::println(&format!(
        "{} workflows, {} problems.",
        ids.len(),
        problems.len()
    ));
    Ok(match problems.is_empty() {
        true => ExitCode::SUCCESS,
        false => ExitCode::from(horch::exit::FAILURE),
    })
}

fn absent_tools(workflows: &WorkflowCatalog, id: &str) -> Vec<String> {
    let (Ok(workflow), Ok(steps)) = (workflows.load(id), workflows.final_steps()) else {
        return Vec::new();
    };
    let of_steps = step_tools(&workflow, &steps);
    let of_steps = of_steps.iter().flat_map(|(_, tools)| tools.iter());
    let names: BTreeSet<&String> = workflow.toolchain.iter().chain(of_steps).collect();
    let names: Vec<String> = names.into_iter().cloned().collect();
    toolchain::absent(&names)
        .iter()
        .map(|name| format!("{}: toolchain: '{name}' is not on this host", spec_path(id)))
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
    match planning.library.is_legacy(&args.id) {
        true => planning.legacy(),
        false => planning.yaml(),
    }
}

fn refuse_invalid(file: &str, problems: &[String]) -> Result<()> {
    if !problems.is_empty() {
        bail!("{file} is not a valid workflow:\n{}", problems.join("\n"));
    }
    Ok(())
}

struct Files {
    map: String,
    request: Option<RequestFile>,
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
    fn yaml(&self) -> Result<()> {
        let id = &self.args.id;
        self.library.workflows.yaml(id)?;
        refuse_invalid(&spec_path(id), &self.library.problems(id))?;
        let workflow = self.library.workflows.load(id)?;
        let steps = self.library.workflows.final_steps()?;
        let answers = answers::parse_pairs(&self.args.answer)?;
        if self.args.next {
            return self.next(&workflow, &steps, answers);
        }
        let request = self.request()?;
        let planned = plan::plan(&workflow, &steps, &self.options(answers))?;
        for warning in plan::gate_warnings(&workflow, &planned) {
            eprintln!("warning: {warning}");
        }
        for tool in toolchain::absent(&planned.toolchain) {
            eprintln!("warning: '{tool}' of the toolchain is not on this host");
        }
        match (self.out(), request) {
            (Some(out), Some(request)) => {
                let files = yaml_files(&planned, &absolute(self.ctx, out)?, request);
                self.write(out, &files, &notes(&planned))
            }
            (Some(out), None) => Err(self.request_is_absent(out)),
            (None, _) => self.dry_run(&workflow, &planned),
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
        let mut answers = recorded_answers(&self.repo, &workflow.id, &run.tasks)?;
        answers.extend(given);
        let planned = plan::plan(workflow, steps, &self.options(answers))?;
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

    fn legacy(&self) -> Result<()> {
        let id = &self.args.id;
        if !self.args.answer.is_empty() || self.args.request.is_some() {
            self.library.refuse_legacy(id)?;
        }
        let skills = &self.library.skills;
        let workflow = legacy::load(skills, id)?;
        let links = legacy::skill_links(skills, id);
        let problems = legacy::validate_workflow(&workflow, &self.library.roster, skills, &links);
        refuse_invalid(&legacy::spec_path(id), &problems)?;
        let options = legacy::PlanOptions {
            include: self.args.include.clone(),
            skip: self.args.skip.clone(),
            scope: self.args.scope.clone(),
            repo_check: self.repo_check.clone(),
        };
        let planned = legacy::plan(&workflow, &options)?;
        if self.args.next {
            let run = RunTasks::active(self.ctx, &self.repo)?;
            return self.print_progress(&run, &legacy::progress(&planned, &run.tasks));
        }
        for warning in legacy::gate_warnings(&workflow, &planned) {
            eprintln!("warning: {warning}");
        }
        match self.out() {
            Some(out) => self.write(out, &legacy_files(id, &planned), ""),
            None => self.dry_run_legacy(&workflow, &planned),
        }
    }

    fn dry_run_legacy(
        &self,
        workflow: &legacy::Workflow,
        planned: &[legacy::PlannedPhase],
    ) -> Result<()> {
        let gates = legacy_gates(planned);
        if self.args.json {
            return print_json(&json!({
                "intake": workflow.intake,
                "skip_heuristics": workflow.skip_heuristics,
                "phases": planned,
                "gates": gates,
                "written": false,
            }));
        }
        let rows = planned.iter().map(|p| {
            [
                p.phase.id.clone(),
                p.phase.title.clone(),
                p.phase.primary.clone(),
                yes_no(p.parallel),
                p.own.join(", "),
                p.phase.check.clone().unwrap_or_else(|| "none".into()),
                p.phase.blocked_by.join(", "),
                p.phase.gate.clone().unwrap_or_default(),
            ]
        });
        print_dry_run(intake_text(workflow).trim_end(), rows.collect(), gates);
        Ok(())
    }

    fn write(&self, out: &Path, files: &Files, notes: &str) -> Result<()> {
        let dir = absolute(self.ctx, out)?;
        let map_path = out.join("MAP.md");
        if dir.join("MAP.md").exists() && !self.args.force {
            bail!("{} exists: pass --force to replace it", map_path.display());
        }
        let staged = staging_dir(&dir)?;
        let checked = self.write_and_check(&staged, files);
        let placed = checked.and_then(|()| place(&staged, &dir));
        if staged.exists() {
            std::fs::remove_dir_all(&staged)
                .with_context(|| format!("removing {}", staged.display()))?;
        }
        placed?;
        if !self.args.json {
            output::print(notes);
        }
        report_written(out, files, self.args.json)
    }

    fn write_and_check(&self, staged: &Path, files: &Files) -> Result<()> {
        let map_path = staged.join("MAP.md");
        fsx::write_atomic(&map_path, files.map.as_bytes(), 0o644)?;
        if let Some(request) = &files.request {
            let path = staged.join(&request.name);
            fsx::write_atomic(&path, request.text.as_bytes(), 0o644)?;
        }
        for (name, text) in &files.tickets {
            fsx::write_atomic(&staged.join(name), text.as_bytes(), 0o644)?;
        }
        let selector = map::Selector::new(
            self.library.skills.clone(),
            self.library.roster.clone(),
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

fn yaml_files(planned: &Plan, dir: &Path, request: String) -> Files {
    let name = request_file_name(dir, &request);
    let path = dir.join(&name);
    let ticket = |t: &plan::PlannedPhase| {
        let text = plan::render_ticket(&planned.id, t, &path);
        (t.ticket_name(), text)
    };
    Files {
        map: plan::render_map(planned),
        request: Some(RequestFile {
            name,
            text: request,
        }),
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

fn legacy_files(id: &str, planned: &[legacy::PlannedPhase]) -> Files {
    let ticket = |p: &legacy::PlannedPhase| (p.ticket_name(), legacy::render_ticket(id, p));
    Files {
        map: legacy::render_map(id, planned),
        request: None,
        tickets: planned.iter().map(ticket).collect(),
        gates: legacy_gates(planned),
    }
}

fn legacy_gates(planned: &[legacy::PlannedPhase]) -> usize {
    planned.iter().filter(|p| p.phase.gate.is_some()).count()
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

fn intake_text(workflow: &legacy::Workflow) -> String {
    let mut out = String::from("## Intake\n\n");
    for (i, q) in workflow.intake.iter().enumerate() {
        out.push_str(&format!(
            "{}. {} [gates: {}]\n",
            i + 1,
            q.text,
            q.gates.join(", ")
        ));
    }
    if !workflow.skip_heuristics.is_empty() {
        out.push_str("\nSkip heuristics:\n");
        for h in &workflow.skip_heuristics {
            out.push_str(&format!("- {h}\n"));
        }
    }
    out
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
        let is_markdown = path.extension().is_some_and(|e| e == "md");
        if !is_markdown || !path.is_file() || is_request_file(&path) {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let text = String::from_utf8_lossy(&bytes);
        if plan::written_by_plan(&text) || legacy::written_by_plan(&text) {
            out.push(path);
        }
    }
    Ok(out)
}

fn report_written(out: &Path, files: &Files, json: bool) -> Result<()> {
    let gates = files.gates;
    let map_path = out.join("MAP.md");
    let request = files.request.as_ref().map(|r| out.join(&r.name));
    if json {
        let tickets: Vec<&String> = files.tickets.iter().map(|(name, _)| name).collect();
        return print_json(&json!({
            "map": map_path,
            "request": request,
            "tickets": tickets,
            "gates": gates,
            "written": true,
        }));
    }
    if let Some(request) = request {
        output::println(&format!("Request: {}", request.display()));
    }
    let shown = map_path.display();
    output::println(&format!(
        "Wrote {shown} and {} tickets ({gates} gates). Run next: horch ledger add-map --dry-run {shown}",
        files.tickets.len()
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

fn recorded_answers(repo: &Path, id: &str, tasks: &[Task]) -> Result<Answers> {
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
            return answers::read_line(&text).with_context(|| path.display().to_string());
        }
    }
    Ok(Answers::new())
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
