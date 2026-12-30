use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use horch_core::langrules::candidates;
use horch_core::langrules::evaluate::{self, Action, Judgement, RunFacts, RunResult, Verdict};
use horch_core::langrules::evidence::{self, Event, EventKind, Summary};
use horch_core::langrules::injections::{self, Injection};
use horch_core::langrules::lessons::{self, Import, Lesson};
use horch_core::langrules::mirror::{self, SyncReport};
use horch_core::langrules::rule::{self, Level, Rule, State};
use horch_core::langrules::select::{select, Scope, MAX_WORKSPACE_PATHS};
use horch_core::langrules::{deliver, store};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::FileMode;
use horch_core::taskledger::runs::Run;
use horch_core::taskledger::{self, tasks};
use horch_core::workspace::paneshell::shell_word;
use horch_core::{clock, fsx};
use serde::{Deserialize, Serialize};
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
    /// Add a rule file to a store as active. Fills each absent key.
    Add {
        file: PathBuf,
        #[arg(long, value_parser = ["user", "project"], default_value = "user")]
        level: String,
        /// The language when the file names none.
        #[arg(long)]
        language: Option<String>,
        /// A glob when the file names none. Default: the globs of the language.
        /// A rule of the language "all" applies to every file without one.
        #[arg(long)]
        paths: Vec<String>,
        /// The id when the file names none. Default: the file stem.
        #[arg(long)]
        id: Option<String>,
    },
    /// Replace the text and the keys of a rule with those of a file. Keeps
    /// the id and the state.
    Edit {
        id: String,
        #[arg(long)]
        from: PathBuf,
    },
    /// Set the state of a rule to archived. No teammate gets it then.
    Archive {
        id: String,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Set the state of an archived rule to active.
    Restore { id: String },
    /// Delete the rule file. The evidence file stays.
    Remove { id: String },
    /// Write the copies that Claude loads to .claude/rules/horch/ of the
    /// project, or remove them.
    Sync {
        #[arg(long)]
        remove: bool,
    },
    /// Write each lesson of a lessons.json as a proposal. A proposal is not
    /// delivered until the operator approves it.
    ImportLessons {
        #[arg(long)]
        lessons: PathBuf,
        /// A candidate file of a lane. The detects key comes from it.
        #[arg(long)]
        candidates: Vec<PathBuf>,
        #[arg(long, value_parser = ["user", "project"], default_value = "user")]
        level: String,
        #[arg(long)]
        run: Option<String>,
        #[arg(long, value_parser = ["humanize-code", "retro"], default_value = "humanize-code")]
        from: String,
    },
    /// The proposals of both stores that wait for approval. With --run, first
    /// the verdicts of that run: applied by script, waiting, and kept.
    Pending {
        #[arg(long)]
        run: Option<String>,
    },
    /// Give every rule that matches the files a run changed 1 verdict:
    /// keep, reword, archive, restore or remove.
    Evaluate {
        /// The run: a slug or an id.
        #[arg(long)]
        run: String,
        /// A candidate file of a lane.
        #[arg(long)]
        candidates: Vec<PathBuf>,
        /// A lane that could not run. Its rules are unmeasured, never clean.
        #[arg(long = "lane-unavailable", value_parser = ["A", "S", "C"])]
        lane_unavailable: Vec<String>,
        /// The judgement file of the retro worker.
        #[arg(long)]
        judgements: Option<PathBuf>,
        /// Default: the base branch of the run.
        #[arg(long)]
        base: Option<String>,
        /// Default: the run branch.
        #[arg(long)]
        head: Option<String>,
        /// Also write the evaluation JSON to this file.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Write the evidence and apply each verdict that needs no approval.
        #[arg(long, conflicts_with = "check")]
        apply: bool,
        /// Exit 0 only when the run has an applied evaluation or no rule exists.
        #[arg(long)]
        check: bool,
    },
    /// Make each proposal an active rule, or the new text of the rule it
    /// replaces.
    Approve {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Delete each proposal. Its text is not proposed again.
    Decline {
        #[arg(required = true)]
        ids: Vec<String>,
        #[arg(long)]
        reason: Option<String>,
    },
}

struct AddArgs {
    file: PathBuf,
    level: Level,
    language: Option<String>,
    paths: Vec<String>,
    id: Option<String>,
}

struct ImportArgs {
    lessons: PathBuf,
    candidates: Vec<PathBuf>,
    level: Level,
    run: Option<String>,
    from: String,
}

const BY_OPERATOR: &str = "operator";

pub fn run(ctx: &RuntimeContext, command: RulesCommand) -> Result<ExitCode> {
    let stores = Stores::of(ctx);
    let changes_a_store = matches!(
        command,
        RulesCommand::Add { .. }
            | RulesCommand::Edit { .. }
            | RulesCommand::Archive { .. }
            | RulesCommand::Restore { .. }
            | RulesCommand::Remove { .. }
            | RulesCommand::Approve { .. }
            | RulesCommand::Evaluate { apply: true, .. }
    );
    let code = handle(ctx, &stores, command)?;
    if changes_a_store {
        after_store_change(ctx, &stores);
    }
    Ok(code)
}

fn handle(ctx: &RuntimeContext, stores: &Stores, command: RulesCommand) -> Result<ExitCode> {
    match command {
        RulesCommand::List {
            level,
            language,
            state,
            json,
        } => list(
            stores,
            &Filter {
                level,
                language,
                state,
            },
            json,
        ),
        RulesCommand::Show { id, evidence, json } => show(stores, &id, evidence, json),
        RulesCommand::Check => Ok(check(stores)),
        RulesCommand::Match { paths } => matching(stores, &paths),
        RulesCommand::Brief { task } => brief(ctx, stores, task.as_deref()),
        RulesCommand::Add {
            file,
            level,
            language,
            paths,
            id,
        } => add(
            stores,
            &AddArgs {
                file,
                level: level_of(&level),
                language,
                paths,
                id,
            },
        ),
        RulesCommand::Edit { id, from } => edit(stores, &id, &from),
        RulesCommand::Archive { id, reason } => {
            set_state(stores, &id, State::Archived, reason, "archived")
        }
        RulesCommand::Restore { id } => set_state(stores, &id, State::Active, None, "restored"),
        RulesCommand::Remove { id } => remove(stores, &id),
        RulesCommand::Sync { remove } => sync(ctx, stores, remove),
        RulesCommand::ImportLessons {
            lessons,
            candidates,
            level,
            run,
            from,
        } => import_lessons(
            stores,
            &ImportArgs {
                lessons,
                candidates,
                level: level_of(&level),
                run,
                from,
            },
        ),
        RulesCommand::Pending { run } => pending(stores, run.as_deref()),
        RulesCommand::Evaluate {
            run,
            candidates,
            lane_unavailable,
            judgements,
            base,
            head,
            out,
            apply,
            check,
        } => {
            if check {
                return evaluate_check(stores, &run);
            }
            evaluate(
                ctx,
                stores,
                &EvaluateArgs {
                    run,
                    candidates,
                    lanes_unavailable: lane_unavailable,
                    judgements,
                    base,
                    head,
                    out,
                    apply,
                },
            )
        }
        RulesCommand::Approve { ids } => each_proposal(stores, &ids, |p| approve(stores, p)),
        RulesCommand::Decline { ids, reason } => {
            each_proposal(stores, &ids, |p| decline(stores, p, reason.clone()))
        }
    }
}

fn sync(ctx: &RuntimeContext, stores: &Stores, remove: bool) -> Result<ExitCode> {
    let dir = stores
        .project_dir
        .as_deref()
        .context("no project folder; run the command in a project")?;
    let git = Git::new(&ctx.bins.harness.git);
    let report = if remove {
        mirror::remove(&deliver::mirror_root(&git, dir))?
    } else {
        match deliver::sync_mirror(&git, &stores.user, dir)? {
            Some(report) => report,
            None => {
                output::println("skipped: claude_mirror is false");
                return Ok(ExitCode::SUCCESS);
            }
        }
    };
    output::println(&format!(
        "written: {}, removed: {}",
        report.written.len(),
        report.removed.len()
    ));
    for name in &report.kept_foreign {
        output::println(&format!("kept (not from horch): {name}"));
    }
    if let Some(reason) = &report.skipped {
        output::println(&format!("skipped: {reason}"));
    }
    Ok(ExitCode::SUCCESS)
}

fn after_store_change(ctx: &RuntimeContext, stores: &Stores) {
    let Some(dir) = stores.project_dir.as_deref() else {
        return;
    };
    let git = Git::new(&ctx.bins.harness.git);
    let has_mirror = deliver::mirror_root(&git, dir).join(mirror::DIR).exists();
    let has_active = store::load(&stores.user, stores.project())
        .rules
        .iter()
        .any(|r| r.state == State::Active);
    if !has_mirror && !has_active {
        return;
    }
    let reason = match deliver::sync_mirror(&git, &stores.user, dir) {
        Ok(Some(SyncReport {
            skipped: Some(reason),
            ..
        })) => reason,
        Ok(_) => return,
        Err(e) => format!("{e:#}"),
    };
    eprintln!("horch rules: NOTE: language rules are not delivered: {reason}");
}

fn level_of(name: &str) -> Level {
    if name == "project" {
        Level::Project
    } else {
        Level::User
    }
}

fn add(stores: &Stores, args: &AddArgs) -> Result<ExitCode> {
    let root = stores.write_root(args.level)?;
    let rule = filled(read_input(&args.file, args.level)?, args)?;
    if root.join(format!("{}.md", rule.id)).exists() {
        bail!("rule '{}' exists; use horch rules edit", rule.id);
    }
    let written = store::write_rule(root, &rule)?;
    record(
        root,
        &written.id,
        EventKind::Created {
            from: BY_OPERATOR.into(),
            candidates: Vec::new(),
            lanes: Vec::new(),
            text_sha: written.text_sha.clone(),
        },
    )?;
    output::println(&format!(
        "added {} ({}, {})",
        written.id,
        written.level.as_str(),
        written.language
    ));
    Ok(ExitCode::SUCCESS)
}

fn read_input(path: &Path, level: Level) -> Result<Rule> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    rule::parse(stem, level, path, &text).with_context(|| format!("reading {}", path.display()))
}

fn filled(mut rule: Rule, args: &AddArgs) -> Result<Rule> {
    let absent = |key: &str| rule.missing.iter().any(|m| m == key);
    let (no_id, no_language, no_paths) = (absent("id"), absent("language"), absent("paths"));
    if let Some(id) = args.id.as_ref().filter(|_| no_id) {
        rule.id.clone_from(id);
    }
    if no_language {
        rule.language = args.language.clone().context("give --language")?;
    }
    if no_paths {
        rule.paths = paths_for(&rule.language, &args.paths)?;
    }
    Ok(rule)
}

fn paths_for(language: &str, given: &[String]) -> Result<Vec<String>> {
    if !given.is_empty() || language == rule::GENERAL {
        return Ok(given.to_vec());
    }
    let defaults = rule::default_paths(language)
        .with_context(|| format!("give --paths for the language '{language}'"))?;
    Ok(defaults.iter().map(ToString::to_string).collect())
}

fn edit(stores: &Stores, id: &str, from: &Path) -> Result<ExitCode> {
    let old = stored(stores, id)?;
    let new = reworded(&old, read_input(from, old.level)?);
    if rule::to_text(&new, &new.extra) == rule::to_text(&old, &old.extra) {
        output::println("no change");
        return Ok(ExitCode::SUCCESS);
    }
    let root = stores.root_of(&old);
    let written = store::write_rule(root, &new)?;
    record(
        root,
        id,
        EventKind::Reworded {
            text_sha: written.text_sha,
            by: BY_OPERATOR.into(),
        },
    )?;
    output::println(&format!("reworded {id}"));
    Ok(ExitCode::SUCCESS)
}

fn reworded(old: &Rule, input: Rule) -> Rule {
    let absent = |key: &str| input.missing.iter().any(|m| m == key);
    let language = if absent("language") {
        old.language.clone()
    } else {
        input.language.clone()
    };
    let paths = if absent("paths") {
        old.paths.clone()
    } else {
        input.paths.clone()
    };
    Rule {
        id: old.id.clone(),
        level: old.level,
        state: old.state,
        language,
        paths,
        ..input
    }
}

fn set_state(
    stores: &Stores,
    id: &str,
    to: State,
    reason: Option<String>,
    done: &str,
) -> Result<ExitCode> {
    let mut rule = stored(stores, id)?;
    if rule.state == to {
        output::println(&format!("already {}", to.as_str()));
        return Ok(ExitCode::SUCCESS);
    }
    rule.state = to;
    let root = stores.root_of(&rule);
    store::write_rule(root, &rule)?;
    record(
        root,
        id,
        EventKind::State {
            to: to.as_str().into(),
            by: BY_OPERATOR.into(),
            reason,
        },
    )?;
    output::println(&format!("{done} {id}"));
    Ok(ExitCode::SUCCESS)
}

fn remove(stores: &Stores, id: &str) -> Result<ExitCode> {
    let rule = stored(stores, id)?;
    let root = stores.root_of(&rule);
    store::delete_rule(root, id)?;
    record(
        root,
        id,
        EventKind::State {
            to: "removed".into(),
            by: BY_OPERATOR.into(),
            reason: None,
        },
    )?;
    output::println(&format!("removed {id}"));
    Ok(ExitCode::SUCCESS)
}

fn stored(stores: &Stores, id: &str) -> Result<Rule> {
    stores
        .load()
        .into_iter()
        .find(|r| r.id == id && r.state != State::Proposed)
        .with_context(|| format!("no rule '{id}'; list rules with horch rules list"))
}

fn record(root: &Path, id: &str, kind: EventKind) -> Result<()> {
    record_in_run(root, id, None, kind)
}

fn record_in_run(root: &Path, id: &str, run: Option<String>, kind: EventKind) -> Result<()> {
    let event = Event {
        at: clock::now_stamp(),
        run,
        kind,
    };
    evidence::append(root, id, &event)
}

fn read_text(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

fn import_lessons(stores: &Stores, args: &ImportArgs) -> Result<ExitCode> {
    let root = stores.write_root(args.level)?;
    let lessons = lessons::parse(&read_text(&args.lessons)?)
        .with_context(|| format!("reading {}", args.lessons.display()))?;
    let found = read_candidates(&args.candidates)?;
    let declined = declined_shas(root, &lessons)?;
    let plan = lessons::plan(&lessons, &found, &stores.load(), &declined, args.level);
    let mut failed = false;
    for (lesson, step) in lessons.iter().zip(plan) {
        let (line, ok) = import_one(root, lesson, step, args);
        failed |= !ok;
        output::println(&line);
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn declined_shas(root: &Path, lessons: &[Lesson]) -> Result<BTreeSet<String>> {
    let mut shas = BTreeSet::new();
    for lesson in lessons {
        for event in evidence::read(root, &lessons::rule_id(lesson))?.events {
            if let EventKind::Declined { text_sha, .. } = event.kind {
                shas.insert(text_sha);
            }
        }
    }
    Ok(shas)
}

fn import_one(root: &Path, lesson: &Lesson, step: Import, args: &ImportArgs) -> (String, bool) {
    match step {
        Import::Propose(rule) => match propose(root, lesson, &rule, args) {
            Ok(()) if rule.replaces.is_some() => (
                format!("proposed {} (new text for the active rule)", rule.id),
                true,
            ),
            Ok(()) => (format!("proposed {}", rule.id), true),
            Err(e) => (format!("error {}: {e:#}", rule.id), false),
        },
        Import::Skip { id, reason } => (format!("skipped {id}: {reason}"), true),
        Import::Error { id, error } => (format!("error {id}: {error}"), false),
    }
}

fn propose(root: &Path, lesson: &Lesson, rule: &Rule, args: &ImportArgs) -> Result<()> {
    let written = store::write_rule(root, rule)?;
    record_in_run(
        root,
        &written.id,
        args.run.clone(),
        EventKind::Created {
            from: args.from.clone(),
            candidates: lesson.candidates.clone(),
            lanes: lesson.lanes.clone(),
            text_sha: written.text_sha,
        },
    )
}

fn pending(stores: &Stores, run: Option<&str>) -> Result<ExitCode> {
    if let Some(slug) = run {
        print_run_verdicts(stores, slug)?;
    }
    let proposals: Vec<Rule> = stores
        .load()
        .into_iter()
        .filter(|r| r.state == State::Proposed)
        .collect();
    if proposals.is_empty() {
        output::println(if run.is_some() {
            "no proposals"
        } else {
            "nothing waits for approval"
        });
        return Ok(ExitCode::SUCCESS);
    }
    print_proposals(&proposals);
    Ok(ExitCode::SUCCESS)
}

fn print_proposals(proposals: &[Rule]) {
    for rule in proposals {
        let what = if rule.replaces.is_some() {
            "new text"
        } else {
            "new rule"
        };
        output::println(&format!(
            "{} ({}, {}) {what}: {}",
            rule.id,
            rule.level.as_str(),
            language_of(rule),
            rule.title
        ));
    }
    output::println("Approve: horch rules approve <id>...   Decline: horch rules decline <id>...");
}

struct EvaluateArgs {
    run: String,
    candidates: Vec<PathBuf>,
    lanes_unavailable: Vec<String>,
    judgements: Option<PathBuf>,
    base: Option<String>,
    head: Option<String>,
    out: Option<PathBuf>,
    apply: bool,
}

struct Evaluated {
    rule: Rule,
    result: RunResult,
    verdict: Verdict,
    new: Vec<Event>,
    status: &'static str,
}

#[derive(Serialize, Deserialize)]
struct EvaluationFile {
    v: u64,
    run: String,
    applied: bool,
    verdicts: Vec<VerdictRecord>,
    contradicts: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
struct VerdictRecord {
    id: String,
    level: String,
    state: String,
    result: String,
    action: String,
    test: String,
    auto: bool,
    needs_judgement: bool,
    reason: String,
    status: String,
}

const BY_HORCH: &str = "horch";
const STATUS_KEPT: &str = "kept";
const STATUS_APPLIED: &str = "applied";
const STATUS_WAITS: &str = "waits";
const EVALUATION_FORMAT: u64 = 1;
const EVALUATION_FILE_MODE: u32 = 0o644;

fn evaluate_check(stores: &Stores, slug: &str) -> Result<ExitCode> {
    if evaluated_rules(stores).is_empty() || evaluation_applied(stores, slug)? {
        return Ok(ExitCode::SUCCESS);
    }
    bail!(
        "the rules of run {slug} are not evaluated; run horch rules evaluate --run {} --apply",
        shell_word(slug)
    )
}

fn evaluate(ctx: &RuntimeContext, stores: &Stores, args: &EvaluateArgs) -> Result<ExitCode> {
    let run = {
        let store = taskledger::open(ctx)?;
        resolve_run(
            ctx,
            &store,
            &RunArg {
                run: Some(args.run.clone()),
            },
        )?
    };
    if args.apply && evaluation_applied(stores, &run.slug)? {
        output::println("already evaluated");
        return Ok(ExitCode::SUCCESS);
    }
    let facts = run_facts(ctx, stores, &run, args)?;
    let config = store::load_config(&stores.user, stores.project())?;
    let today = clock::now().format("%Y-%m-%d").to_string();
    let rules = evaluated_rules(stores);
    let mut rows = Vec::new();
    for rule in &rules {
        rows.extend(evaluate_rule(stores, rule, &facts, &config, &today)?);
    }
    let pairs = evaluate::contradicts(&rules);
    if args.apply {
        refuse_missing_judgements(&rows)?;
        apply_verdicts(stores, &facts.run, &rows)?;
    }
    print_evaluation(&rows, &pairs);
    write_evaluation(stores, args, &facts.run, &rows, pairs)?;
    Ok(ExitCode::SUCCESS)
}

fn evaluated_rules(stores: &Stores) -> Vec<Rule> {
    let rules = stores.load();
    let in_project: BTreeSet<String> = rules
        .iter()
        .filter(|r| r.level == Level::Project && r.state != State::Proposed)
        .map(|r| r.id.clone())
        .collect();
    rules
        .into_iter()
        .filter(|r| matches!(r.state, State::Active | State::Archived))
        .filter(|r| r.level == Level::Project || !in_project.contains(&r.id))
        .collect()
}

fn run_facts(
    ctx: &RuntimeContext,
    stores: &Stores,
    run: &Run,
    args: &EvaluateArgs,
) -> Result<RunFacts> {
    let root = PathBuf::from(&run.project_root);
    let git = Git::new(&ctx.bins.harness.git);
    let base = existing_ref(&git, &root, args.base.as_ref().or(run.base_branch.as_ref()))?;
    let head = existing_ref(&git, &root, args.head.as_ref().or(run.run_branch.as_ref()))?;
    let range = format!("{base}...{head}");
    let diff = git.run(
        &root,
        &[
            "diff",
            "--unified=0",
            "--no-color",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &range,
        ],
    )?;
    Ok(RunFacts {
        run: run.slug.clone(),
        changed: evaluate::changed_from_diff(&diff),
        candidates: read_candidates(&args.candidates)?,
        lanes_unavailable: args.lanes_unavailable.clone(),
        injected: injections::injected_in_run(
            &stores.state_root,
            &root.to_string_lossy(),
            &run.slug,
        )?,
        tracked: tracked_files(ctx, Some(&root))?,
        judgements: read_judgements(args.judgements.as_deref())?,
    })
}

fn existing_ref(git: &Git, root: &Path, name: Option<&String>) -> Result<String> {
    let name = name.context("the run names no branch; give --base and --head")?;
    let commit = format!("{name}^{{commit}}");
    if !git
        .try_run(root, &["rev-parse", "--verify", "--quiet", &commit])?
        .ok
    {
        bail!("the branch '{name}' is gone; give --base and --head");
    }
    Ok(name.clone())
}

fn read_candidates(paths: &[PathBuf]) -> Result<Vec<candidates::Candidate>> {
    let mut found = Vec::new();
    for path in paths {
        found.extend(
            candidates::parse(&read_text(path)?)
                .with_context(|| format!("reading {}", path.display()))?,
        );
    }
    Ok(found)
}

fn read_judgements(path: Option<&Path>) -> Result<BTreeMap<String, Judgement>> {
    match path {
        Some(path) => evaluate::parse_judgements(&read_text(path)?)
            .with_context(|| format!("reading {}", path.display())),
        None => Ok(BTreeMap::new()),
    }
}

fn evaluate_rule(
    stores: &Stores,
    rule: &Rule,
    facts: &RunFacts,
    config: &store::Config,
    today: &str,
) -> Result<Option<Evaluated>> {
    let result = evaluate::run_result(rule, facts);
    let no_match = result == RunResult::NoMatch;
    if no_match && rule.level != Level::Project {
        return Ok(None);
    }
    let mut events = stores.evidence(rule)?.events;
    let new = new_events(rule, facts, result, &evidence::summary(&events));
    events.extend(new.iter().cloned());
    let summary = evidence::summary(&events);
    let verdict = evaluate::verdict(rule, &summary, &result, facts, config, today);
    if no_match && verdict.action == Action::Keep {
        return Ok(None);
    }
    let status = status_of(&verdict, config);
    Ok(Some(Evaluated {
        rule: rule.clone(),
        result,
        verdict,
        new,
        status,
    }))
}

fn new_events(rule: &Rule, facts: &RunFacts, result: RunResult, summary: &Summary) -> Vec<Event> {
    let mut new = Vec::new();
    let in_run = |kind| Event {
        at: clock::now_stamp(),
        run: Some(facts.run.clone()),
        kind,
    };
    if summary.last_text_sha.as_deref() != Some(rule.text_sha.as_str()) {
        new.push(in_run(EventKind::Reworded {
            text_sha: rule.text_sha.clone(),
            by: BY_OPERATOR.into(),
        }));
    }
    if !summary.runs.contains(&facts.run) {
        new.extend(evaluate::run_event(rule, facts, result).map(in_run));
    }
    new
}

fn status_of(verdict: &Verdict, config: &store::Config) -> &'static str {
    match verdict.action {
        Action::Keep => STATUS_KEPT,
        Action::Archive | Action::Restore if verdict.auto && config.auto_apply => STATUS_APPLIED,
        _ => STATUS_WAITS,
    }
}

fn refuse_missing_judgements(rows: &[Evaluated]) -> Result<()> {
    let missing: Vec<&str> = rows
        .iter()
        .filter(|r| r.verdict.needs_judgement)
        .map(|r| r.rule.id.as_str())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    bail!("give --judgements for: {}", missing.join(", "))
}

fn apply_verdicts(stores: &Stores, run: &str, rows: &[Evaluated]) -> Result<()> {
    for row in rows {
        let root = stores.root_of(&row.rule);
        for event in &row.new {
            evidence::append(root, &row.rule.id, event)?;
        }
        if row.status == STATUS_APPLIED {
            apply_state(root, run, row)?;
        }
    }
    Ok(())
}

fn apply_state(root: &Path, run: &str, row: &Evaluated) -> Result<()> {
    let to = if row.verdict.action == Action::Restore {
        State::Active
    } else {
        State::Archived
    };
    store::write_rule(
        root,
        &Rule {
            state: to,
            ..row.rule.clone()
        },
    )?;
    record_in_run(
        root,
        &row.rule.id,
        Some(run.to_string()),
        EventKind::State {
            to: to.as_str().into(),
            by: BY_HORCH.into(),
            reason: Some(row.verdict.test.into()),
        },
    )
}

fn print_evaluation(rows: &[Evaluated], pairs: &[(String, String)]) {
    for row in rows {
        let verdict = &row.verdict;
        let mut line = format!(
            "{} {} -> {} [{}] {}",
            verdict.id,
            row.rule.state.as_str(),
            verdict.action.as_str(),
            verdict.test,
            verdict.reason
        );
        if verdict.needs_judgement {
            line.push_str(" (needs judgement)");
        }
        if row.status == STATUS_WAITS {
            line.push_str(" (needs approval)");
        }
        output::println(&line);
    }
    if !pairs.is_empty() {
        output::println("Read these pairs for a contradiction:");
        for (a, b) in pairs {
            output::println(&format!("  {a} {b}"));
        }
    }
}

fn write_evaluation(
    stores: &Stores,
    args: &EvaluateArgs,
    run: &str,
    rows: &[Evaluated],
    contradicts: Vec<(String, String)>,
) -> Result<()> {
    let file = EvaluationFile {
        v: EVALUATION_FORMAT,
        run: run.to_string(),
        applied: args.apply,
        verdicts: rows.iter().map(record_of).collect(),
        contradicts,
    };
    let text = serde_json::to_string_pretty(&file)? + "\n";
    let path = evaluation_path(stores, run);
    for target in std::iter::once(&path).chain(args.out.as_ref()) {
        if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        fsx::write_atomic(target, text.as_bytes(), EVALUATION_FILE_MODE)?;
    }
    Ok(())
}

fn record_of(row: &Evaluated) -> VerdictRecord {
    VerdictRecord {
        id: row.rule.id.clone(),
        level: row.rule.level.as_str().into(),
        state: row.rule.state.as_str().into(),
        result: row.result.as_str().into(),
        action: row.verdict.action.as_str().into(),
        test: row.verdict.test.into(),
        auto: row.verdict.auto,
        needs_judgement: row.verdict.needs_judgement,
        reason: row.verdict.reason.clone(),
        status: row.status.into(),
    }
}

fn evaluation_path(stores: &Stores, run: &str) -> PathBuf {
    stores
        .state_root
        .join("langrules")
        .join("evaluations")
        .join(format!("{run}.json"))
}

fn read_evaluation(stores: &Stores, run: &str) -> Result<Option<EvaluationFile>> {
    let path = evaluation_path(stores, run);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    serde_json::from_str(&text)
        .map(Some)
        .with_context(|| format!("reading {}", path.display()))
}

fn evaluation_applied(stores: &Stores, run: &str) -> Result<bool> {
    Ok(read_evaluation(stores, run)?.is_some_and(|e| e.applied))
}

fn print_run_verdicts(stores: &Stores, run: &str) -> Result<()> {
    let Some(evaluation) = read_evaluation(stores, run)? else {
        output::println(&format!("the rules of run {run} are not evaluated"));
        return Ok(());
    };
    let with = |status: &str| -> Vec<&VerdictRecord> {
        evaluation
            .verdicts
            .iter()
            .filter(|v| v.status == status)
            .collect()
    };
    print_group(
        "Applied by script:",
        &with(STATUS_APPLIED),
        "undo",
        undo_command,
    );
    print_group(
        "Waits for your approval:",
        &with(STATUS_WAITS),
        "apply",
        apply_command,
    );
    output::println(&format!("Kept: {}", with(STATUS_KEPT).len()));
    Ok(())
}

fn print_group(
    title: &str,
    verdicts: &[&VerdictRecord],
    label: &str,
    command: fn(&VerdictRecord) -> String,
) {
    if verdicts.is_empty() {
        output::println(&format!("{title} none"));
        return;
    }
    output::println(title);
    for v in verdicts {
        output::println(&format!(
            "  {} {} [{}] {}; {label}: {}",
            v.id,
            v.action,
            v.test,
            v.reason,
            command(v)
        ));
    }
}

fn undo_command(verdict: &VerdictRecord) -> String {
    let undo = if verdict.action == Action::Restore.as_str() {
        "archive"
    } else {
        "restore"
    };
    format!("horch rules {undo} {}", verdict.id)
}

fn apply_command(verdict: &VerdictRecord) -> String {
    if verdict.action == Action::Reword.as_str() {
        return "approve the proposal with the new text".into();
    }
    format!("horch rules {} {}", verdict.action, verdict.id)
}

fn each_proposal(
    stores: &Stores,
    ids: &[String],
    act: impl Fn(Rule) -> Result<()>,
) -> Result<ExitCode> {
    for (done, id) in ids.iter().enumerate() {
        let found = stores
            .load()
            .into_iter()
            .find(|r| &r.id == id && r.state == State::Proposed);
        let Some(proposal) = found else {
            bail!("{}", no_proposal(id, &ids[..done]));
        };
        act(proposal)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn no_proposal(id: &str, done: &[String]) -> String {
    let message = format!("no proposal '{id}'; list them with horch rules pending");
    if done.is_empty() {
        message
    } else {
        format!("{message} (done before it: {})", done.join(", "))
    }
}

fn approve(stores: &Stores, proposal: Rule) -> Result<()> {
    let root = stores.root_of(&proposal);
    let id = proposal.id.clone();
    let source = proposal.source.clone();
    match proposal.replaces.clone() {
        None => {
            store::write_rule(
                root,
                &Rule {
                    state: State::Active,
                    ..proposal
                },
            )?;
            remove_proposal(&source)?;
            record(
                root,
                &id,
                EventKind::State {
                    to: State::Active.as_str().into(),
                    by: BY_OPERATOR.into(),
                    reason: None,
                },
            )?;
        }
        Some(target) => replace_text(stores, &target, proposal)?,
    }
    output::println(&format!("approved {id}"));
    Ok(())
}

fn replace_text(stores: &Stores, target: &str, proposal: Rule) -> Result<()> {
    let current = stores
        .load()
        .into_iter()
        .find(|r| r.id == target && r.level == proposal.level && r.state != State::Proposed)
        .with_context(|| format!("no rule '{target}'; list rules with horch rules list"))?;
    let root = stores.root_of(&current);
    let written = store::write_rule(
        root,
        &Rule {
            title: proposal.title,
            body: proposal.body,
            replaces: None,
            ..current
        },
    )?;
    remove_proposal(&proposal.source)?;
    record(
        root,
        target,
        EventKind::Reworded {
            text_sha: written.text_sha,
            by: BY_OPERATOR.into(),
        },
    )
}

fn decline(stores: &Stores, proposal: Rule, reason: Option<String>) -> Result<()> {
    remove_proposal(&proposal.source)?;
    record(
        stores.root_of(&proposal),
        &proposal.id,
        EventKind::Declined {
            text_sha: proposal.text_sha,
            reason,
        },
    )?;
    output::println(&format!("declined {}", proposal.id));
    Ok(())
}

fn remove_proposal(source: &Path) -> Result<()> {
    fs::remove_file(source).with_context(|| format!("removing {}", source.display()))
}

struct Stores {
    user: PathBuf,
    project: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    state_root: PathBuf,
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
            state_root: ctx.paths.state_root.clone(),
        }
    }

    fn last_injected(&self, rule: &Rule) -> Result<Option<Injection>> {
        let Some(dir) = &self.project_dir else {
            return Ok(None);
        };
        injections::last(&self.state_root, &dir.to_string_lossy(), &rule.id)
    }

    fn project(&self) -> Option<&Path> {
        self.project.as_deref()
    }

    fn write_root(&self, level: Level) -> Result<&Path> {
        match level {
            Level::User => Ok(&self.user),
            Level::Project => self
                .project()
                .context("no project folder; run the command in a project or give --level user"),
        }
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
    let mut rules: Vec<Rule> = stores
        .load()
        .into_iter()
        .filter(|r| filter.keeps(r))
        .collect();
    rules.sort_by_key(|r| !r.is_general());
    let mut rows = Vec::new();
    for rule in &rules {
        let summary = evidence::summary(&stores.evidence(rule)?.events);
        rows.push((rule, summary, stores.last_injected(rule)?));
    }
    if as_json {
        let items: Vec<serde_json::Value> = rows
            .iter()
            .map(|(r, s, last)| list_item(r, s, last.as_ref()))
            .collect();
        output::println(&serde_json::to_string_pretty(&items)?);
    } else if rows.is_empty() {
        output::println("no rules");
    } else {
        for (rule, summary, last) in &rows {
            output::println(&format!(
                "{}  {}  {}  {}  found {}  clean {}  {}",
                rule.id,
                rule.level.as_str(),
                language_of(rule),
                rule.state.as_str(),
                summary.found,
                summary.clean,
                last.as_ref().map_or("never", |i| i.at.as_str())
            ));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn list_item(rule: &Rule, summary: &Summary, last: Option<&Injection>) -> serde_json::Value {
    json!({
        "last_injected": last.map(|i| &i.at),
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
    let last = stores.last_injected(rule)?;
    if as_json {
        output::println(&serde_json::to_string_pretty(&json!({
            "rule": list_item(rule, &summary, last.as_ref()),
            "text": text,
            "summary": summary,
            "skipped": read.skipped,
            "evidence": if with_evidence { Some(&read.events) } else { None },
        }))?);
        return Ok(ExitCode::SUCCESS);
    }
    output::print(&text);
    print_summary(rule, &summary, read.skipped);
    output::println(&match &last {
        Some(i) => format!(
            "last injected: {} ({}, {})",
            i.at,
            i.worker,
            i.channel.as_str()
        ),
        None => "last injected: never".to_string(),
    });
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
