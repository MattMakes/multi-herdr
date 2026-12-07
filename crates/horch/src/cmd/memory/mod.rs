mod format;
mod review;

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use horch_core::clock::now_stamp;
use horch_core::memory::lifecycle::{self, AbstractPrincipleInput, MemoryEdit};
use horch_core::memory::model::{
    AppliesWhen, CausalLesson, Citation, CitationKind, LessonPolarity, MemoryContent, MemoryError,
    MemoryFilter, MemoryKind, MemoryRecord, MemoryStatus, ProposalInput,
};
use horch_core::memory::store::MemoryStore;
use horch_core::memory::{self, query, staleness};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::model::RunStatus;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::{self, workers, Store};

use super::taskledger::{project_root, resolve_run, worker_id_opt, RunArg};
use crate::output;

#[derive(Subcommand)]
pub enum MemoryCommand {
    /// Turn fleet memory on or off for this workspace session and its
    /// active run, or print the current choice.
    Session {
        #[arg(value_enum)]
        action: SessionAction,
        #[command(flatten)]
        run: RunArg,
        #[arg(long)]
        json: bool,
    },
    /// Propose a lesson, a tried-failed or a not-tried memory. The operator
    /// approves it in `horch memory review`. Refused when memory is off.
    Propose(Box<ProposeArgs>),
    /// Print the full text of 1 active memory and record the recall.
    /// Refused when memory is off.
    Recall(RecallArgs),
    /// List memories by status, kind and project.
    List(ListArgs),
    /// Review the run's memory batch: mark recalls, approve, edit or reject
    /// proposals, and triage old memories.
    Review(Box<review::ReviewArgs>),
    /// Find active memories whose cited files changed, and re-confirm,
    /// rewrite or retire a flagged memory.
    Recheck(RecheckArgs),
    /// Retire an active or flagged memory. Its history stays.
    Retire {
        id: i64,
        /// Why the memory no longer holds.
        #[arg(long)]
        reason: String,
    },
    /// Make a principle from 2 or more approved cited lessons.
    Abstract(AbstractArgs),
    /// Print the proof totals of fleet memory.
    Stats {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum SessionAction {
    On,
    Off,
    Status,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ProposeKind {
    Lesson,
    TriedFailed,
    NotTried,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Polarity {
    NecessaryTo,
    DoesNotHelp,
}

#[derive(Args)]
pub struct ProposeArgs {
    #[arg(long, value_enum)]
    kind: ProposeKind,
    /// 1 line that says when this memory applies.
    #[arg(long, default_value = "")]
    context: String,
    #[arg(long = "language", value_name = "LANG")]
    languages: Vec<String>,
    #[arg(long = "path-glob", value_name = "GLOB")]
    path_globs: Vec<String>,
    #[arg(long = "task-kind", value_name = "KIND")]
    task_kinds: Vec<String>,
    /// Evidence: task:T-4, commit:abc1234, file:src/foo.rs or decision:ADR-0199.
    #[arg(long = "cite", value_name = "KIND:REF")]
    cites: Vec<String>,
    /// The 1-line summary. Default: a sentence made from the kind's fields.
    #[arg(long)]
    summary: Option<String>,
    /// The full text. Default: the summary.
    #[arg(long)]
    body: Option<String>,
    #[command(flatten)]
    run: RunArg,
    /// The task the lesson comes from. Default: the worker's task.
    #[arg(long, value_name = "TASK")]
    task: Option<String>,
    /// lesson: the situation. Default: --context.
    #[arg(long)]
    lesson_context: Option<String>,
    /// lesson: what was done.
    #[arg(long)]
    action: Option<String>,
    #[arg(long, value_enum)]
    polarity: Option<Polarity>,
    /// lesson: what the action is for.
    #[arg(long)]
    goal: Option<String>,
    /// lesson and tried-failed: why.
    #[arg(long)]
    cause: Option<String>,
    /// tried-failed: the approach that failed.
    #[arg(long)]
    approach: Option<String>,
    /// not-tried: the option that was not tried.
    #[arg(long)]
    option: Option<String>,
    /// not-tried: why it was not tried.
    #[arg(long)]
    reason: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
pub struct RecallArgs {
    id: i64,
    #[command(flatten)]
    run: RunArg,
    /// The task that uses the memory. Default: the worker's task.
    #[arg(long, value_name = "TASK")]
    task: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ListStatus {
    Active,
    Proposed,
    NeedsRecheck,
    Retired,
    SeedPending,
    NeverRecalled,
    Rejected,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum KindArg {
    Lesson,
    Principle,
    TriedFailed,
    NotTried,
}

#[derive(Clone, Copy, Default, ValueEnum)]
pub enum ProjectArg {
    All,
    #[default]
    Current,
}

#[derive(Args)]
pub struct ListArgs {
    #[arg(long, value_enum)]
    status: Option<ListStatus>,
    #[arg(long, value_enum)]
    kind: Option<KindArg>,
    /// current: this project's memories and every principle.
    #[arg(long, value_enum, default_value_t)]
    project: ProjectArg,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
pub struct EditArgs {
    /// The new 1-line summary.
    #[arg(long)]
    summary: Option<String>,
    /// The new full text.
    #[arg(long)]
    body: Option<String>,
    /// The new 1-line applies_when context.
    #[arg(long)]
    context: Option<String>,
}

#[derive(Args)]
pub struct RecheckArgs {
    /// Confirm that a flagged memory still holds.
    #[arg(long, value_name = "ID", conflicts_with_all = ["rewrite", "retire"])]
    reconfirm: Option<i64>,
    /// Rewrite a flagged memory with --summary, --body or --context.
    #[arg(long, value_name = "ID", conflicts_with = "retire")]
    rewrite: Option<i64>,
    #[command(flatten)]
    edit: EditArgs,
    /// Retire a flagged memory. Needs --reason.
    #[arg(long, value_name = "ID", requires = "reason")]
    retire: Option<i64>,
    #[arg(long)]
    reason: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
pub struct AbstractArgs {
    /// The approved cited lessons, at least 2: --from 4,7.
    #[arg(long, value_delimiter = ',', required = true, value_name = "ID,ID")]
    from: Vec<i64>,
    #[arg(long)]
    summary: String,
    #[arg(long)]
    body: String,
    /// 1 line that says when the principle applies.
    #[arg(long)]
    context: String,
    /// Make the principle active now, instead of a proposal.
    #[arg(long)]
    approve: bool,
    #[arg(long)]
    json: bool,
}

pub fn run(ctx: &RuntimeContext, command: MemoryCommand) -> Result<()> {
    match command {
        MemoryCommand::Session { action, run, json } => session(ctx, action, &run, json),
        MemoryCommand::Propose(args) => propose(ctx, &args),
        MemoryCommand::Recall(args) => recall(ctx, &args),
        MemoryCommand::List(args) => list(ctx, &args),
        MemoryCommand::Review(args) => review::review(ctx, &args),
        MemoryCommand::Recheck(args) => recheck(ctx, &args),
        MemoryCommand::Retire { id, reason } => retire(ctx, id, &reason),
        MemoryCommand::Abstract(args) => abstract_principle(ctx, &args),
        MemoryCommand::Stats { json } => stats(ctx, json),
    }
}

struct Scope {
    root: PathBuf,
    project_key: String,
    workspace_key: String,
    run: Option<Run>,
    ledger: Option<Store>,
}

fn scope(ctx: &RuntimeContext, arg: &RunArg) -> Result<Scope> {
    let root = project_root(ctx)?;
    let project_key = memory::project_key(&root)?;
    let workspace_key = super::sessionscmd::caller_workspace(ctx)
        .unwrap_or_else(|| format!("project:{project_key}"));
    let ledger = taskledger::open_existing(ctx)?;
    let run = match &ledger {
        Some(store) => active_run(ctx, store, arg, &root)?,
        None => no_ledger_run(arg)?,
    };
    Ok(Scope {
        root,
        project_key,
        workspace_key,
        run,
        ledger,
    })
}

fn active_run(
    ctx: &RuntimeContext,
    store: &Store,
    arg: &RunArg,
    root: &Path,
) -> Result<Option<Run>> {
    let any_active = runs::of_project(store.conn(), root)?
        .iter()
        .any(|r| r.status == RunStatus::Active.as_str());
    if arg.run.is_none() && !any_active {
        return Ok(None);
    }
    resolve_run(ctx, store, arg).map(Some)
}

fn no_ledger_run(arg: &RunArg) -> Result<Option<Run>> {
    match &arg.run {
        Some(run) => bail!("no run '{run}': this machine has no task ledger yet"),
        None => Ok(None),
    }
}

fn existing_store(ctx: &RuntimeContext) -> Result<Option<MemoryStore>> {
    let path = memory::default_path(&ctx.paths.state_root);
    if !path.is_file() {
        return Ok(None);
    }
    MemoryStore::open(&path).map(Some)
}

fn open_store(ctx: &RuntimeContext) -> Result<MemoryStore> {
    MemoryStore::open_in_state(&ctx.paths.state_root)
}

fn memory_on(ctx: &RuntimeContext, scope: &Scope) -> Result<bool> {
    if let Some(run) = &scope.run {
        return Ok(run.memory_enabled);
    }
    match existing_store(ctx)? {
        Some(store) => store.session_enabled(&scope.workspace_key),
        None => Ok(false),
    }
}

fn require_on(ctx: &RuntimeContext, scope: &Scope) -> Result<()> {
    if memory_on(ctx, scope)? {
        return Ok(());
    }
    Err(MemoryError::MemoryDisabled.into())
}

fn ensure_run(store: &mut MemoryStore, scope: &Scope) -> Result<()> {
    match &scope.run {
        Some(run) => store.record_run_start(&run.run_id, &scope.project_key, run.memory_enabled),
        None => Ok(()),
    }
}

fn worker_task(
    ctx: &RuntimeContext,
    scope: &Scope,
    explicit: Option<&str>,
) -> Result<Option<String>> {
    if let Some(task) = explicit {
        return Ok(Some(task.to_string()));
    }
    let (Some(wid), Some(ledger)) = (worker_id_opt(ctx), &scope.ledger) else {
        return Ok(None);
    };
    Ok(workers::find(ledger.conn(), &wid)?.and_then(|w| w.task_id))
}

fn print_json(value: &serde_json::Value) -> Result<()> {
    output::println(&serde_json::to_string_pretty(value)?);
    Ok(())
}

fn session(ctx: &RuntimeContext, action: SessionAction, arg: &RunArg, json: bool) -> Result<()> {
    let mut scope = scope(ctx, arg)?;
    let enabled = match action {
        SessionAction::Status => memory_on(ctx, &scope)?,
        SessionAction::On => set_session(ctx, &mut scope, true)?,
        SessionAction::Off => set_session(ctx, &mut scope, false)?,
    };
    let slug = scope.run.as_ref().map(|r| r.slug.as_str());
    if json {
        return print_json(&serde_json::json!({
            "memory_enabled": enabled,
            "run": slug,
            "run_id": scope.run.as_ref().map(|r| r.run_id.as_str()),
            "workspace": scope.workspace_key,
        }));
    }
    let state = if enabled { "on" } else { "off" };
    output::println(&match slug {
        Some(slug) => format!("Memory: {state} for run {slug} and this workspace session."),
        None => format!("Memory: {state} for this workspace session. No run is active."),
    });
    Ok(())
}

fn set_session(ctx: &RuntimeContext, scope: &mut Scope, on: bool) -> Result<bool> {
    let mut store = open_store(ctx)?;
    store.set_session_enabled(&scope.workspace_key, &scope.project_key, on)?;
    if let (Some(run), Some(ledger)) = (&scope.run, scope.ledger.as_mut()) {
        ledger.immediate(|tx| runs::set_memory_enabled(tx, &run.run_id, on))?;
        store.record_run_start(&run.run_id, &scope.project_key, on)?;
        store.set_run_memory_enabled(&run.run_id, on)?;
    }
    Ok(on)
}

fn propose(ctx: &RuntimeContext, args: &ProposeArgs) -> Result<()> {
    let scope = scope(ctx, &args.run)?;
    require_on(ctx, &scope)?;
    let input = proposal(ctx, &scope, args)?;
    let mut store = open_store(ctx)?;
    let id = store.propose(&input, &scope.root)?;
    ensure_run(&mut store, &scope)?;
    if args.json {
        return print_json(&serde_json::json!({ "memory_id": id, "status": "proposed" }));
    }
    let review = match &scope.run {
        Some(run) => format!("horch memory review --run {}", run.slug),
        None => "horch memory review".to_string(),
    };
    output::println(&format!(
        "Proposed memory {id} ({}). The operator reviews it with: {review}",
        input.content.kind().as_str()
    ));
    Ok(())
}

fn proposal(ctx: &RuntimeContext, scope: &Scope, args: &ProposeArgs) -> Result<ProposalInput> {
    let content = content(args)?;
    let summary = args
        .summary
        .clone()
        .unwrap_or_else(|| default_summary(&content));
    let stamp = now_stamp();
    let citations = args
        .cites
        .iter()
        .map(|raw| citation(raw, &stamp))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ProposalInput {
        content,
        applies_when: AppliesWhen {
            project_key: Some(scope.project_key.clone()),
            languages: args.languages.clone(),
            path_globs: args.path_globs.clone(),
            task_kinds: args.task_kinds.clone(),
            context: args.context.clone(),
        },
        body: args.body.clone().unwrap_or_else(|| summary.clone()),
        summary,
        citations,
        run_id: scope.run.as_ref().map(|r| r.run_id.clone()),
        task_id: worker_task(ctx, scope, args.task.as_deref())?,
        proposed_by: worker_id_opt(ctx),
    })
}

fn text(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

fn content(args: &ProposeArgs) -> Result<MemoryContent, MemoryError> {
    Ok(match args.kind {
        ProposeKind::Lesson => MemoryContent::Lesson(lesson(args)?),
        ProposeKind::TriedFailed => MemoryContent::TriedFailed {
            approach: text(&args.approach),
            cause: text(&args.cause),
        },
        ProposeKind::NotTried => MemoryContent::NotTried {
            option: text(&args.option),
            reason: text(&args.reason),
        },
    })
}

fn lesson(args: &ProposeArgs) -> Result<CausalLesson, MemoryError> {
    let polarity = match args.polarity {
        Some(Polarity::NecessaryTo) => LessonPolarity::NecessaryTo,
        Some(Polarity::DoesNotHelp) => LessonPolarity::DoesNotHelp,
        None => {
            return Err(MemoryError::Validation(
                "a lesson needs --polarity necessary-to or --polarity does-not-help".into(),
            ))
        }
    };
    Ok(CausalLesson {
        context: args
            .lesson_context
            .clone()
            .unwrap_or_else(|| args.context.clone()),
        action: text(&args.action),
        polarity,
        goal: text(&args.goal),
        cause: text(&args.cause),
    })
}

fn default_summary(content: &MemoryContent) -> String {
    match content {
        MemoryContent::Lesson(lesson) => memory::model::render_lesson_statement(lesson, 0),
        MemoryContent::TriedFailed { approach, cause } => {
            format!("Tried {approach}; it failed because {cause}")
        }
        MemoryContent::NotTried { option, reason } => {
            format!("Did not try {option}, because {reason}")
        }
        MemoryContent::Principle { .. } => String::new(),
    }
}

fn citation(raw: &str, stamp: &str) -> Result<Citation, MemoryError> {
    let Some((kind, reference)) = raw.split_once(':') else {
        return Err(MemoryError::Validation(format!(
            "the citation '{raw}' is not kind:ref; use task:T-4, commit:abc1234, file:src/foo.rs or decision:ADR-0199"
        )));
    };
    Ok(Citation {
        kind: CitationKind::parse(kind.trim())?,
        reference: reference.trim().to_string(),
        cited_at: stamp.to_string(),
        file_digest: None,
    })
}

fn recall(ctx: &RuntimeContext, args: &RecallArgs) -> Result<()> {
    let scope = scope(ctx, &args.run)?;
    require_on(ctx, &scope)?;
    let run = scope
        .run
        .as_ref()
        .context("horch memory recall needs a run; name one with --run <slug>")?;
    let task = worker_task(ctx, &scope, args.task.as_deref())?
        .context("horch memory recall needs a task; name it with --task <task-id>")?;
    let mut store = open_store(ctx)?;
    let record = store.get(args.id)?;
    if record.status != MemoryStatus::Active {
        bail!(
            "memory {} is {}; a worker recalls only an active memory",
            args.id,
            record.status.as_str()
        );
    }
    ensure_run(&mut store, &scope)?;
    let worker = worker_id_opt(ctx).unwrap_or_else(|| "operator".to_string());
    let recalled = store.record_recall(&run.run_id, &task, &worker, args.id)?;
    let detail = query::detail(&store, args.id)?;
    if args.json {
        return print_json(&format::recall_json(&recalled, &detail));
    }
    output::print(&format::detail_text(&detail));
    Ok(())
}

fn list(ctx: &RuntimeContext, args: &ListArgs) -> Result<()> {
    let records = match existing_store(ctx)? {
        Some(store) => listed(ctx, &store, args)?,
        None => Vec::new(),
    };
    if args.json {
        return print_json(&format::records_json(&records));
    }
    output::print(&format::records_text(&records, "No memories match."));
    Ok(())
}

fn listed(ctx: &RuntimeContext, store: &MemoryStore, args: &ListArgs) -> Result<Vec<MemoryRecord>> {
    let project = match args.project {
        ProjectArg::Current => Some(memory::project_key(&project_root(ctx)?)?),
        ProjectArg::All => None,
    };
    let kind = args.kind.map(memory_kind);
    let mut records = match args.status {
        Some(ListStatus::NeverRecalled) => never_recalled(store, project.as_deref())?,
        status => store.list(&MemoryFilter {
            status: status.and_then(memory_status),
            project_key: None,
            kind,
        })?,
    };
    records.retain(|m| {
        kind.is_none_or(|k| m.content.kind() == k) && in_project(m, project.as_deref())
    });
    Ok(records)
}

fn never_recalled(store: &MemoryStore, project: Option<&str>) -> Result<Vec<MemoryRecord>> {
    lifecycle::never_recalled_due(store, project)?
        .iter()
        .map(|n| store.get(n.memory_id))
        .collect()
}

fn in_project(m: &MemoryRecord, project: Option<&str>) -> bool {
    match (project, m.applies_when.project_key.as_deref()) {
        (None, _) | (_, None) => true,
        (Some(want), Some(have)) => want == have,
    }
}

fn memory_kind(kind: KindArg) -> MemoryKind {
    match kind {
        KindArg::Lesson => MemoryKind::Lesson,
        KindArg::Principle => MemoryKind::Principle,
        KindArg::TriedFailed => MemoryKind::TriedFailed,
        KindArg::NotTried => MemoryKind::NotTried,
    }
}

fn memory_status(status: ListStatus) -> Option<MemoryStatus> {
    match status {
        ListStatus::Active => Some(MemoryStatus::Active),
        ListStatus::Proposed => Some(MemoryStatus::Proposed),
        ListStatus::NeedsRecheck => Some(MemoryStatus::NeedsRecheck),
        ListStatus::Retired => Some(MemoryStatus::Retired),
        ListStatus::SeedPending => Some(MemoryStatus::SeedPending),
        ListStatus::Rejected => Some(MemoryStatus::Rejected),
        ListStatus::NeverRecalled => None,
    }
}

fn edit_of(store: &MemoryStore, id: i64, edit: &EditArgs) -> Result<MemoryEdit> {
    let applies_when = match &edit.context {
        Some(context) => Some(AppliesWhen {
            context: context.clone(),
            ..store.get(id)?.applies_when
        }),
        None => None,
    };
    Ok(MemoryEdit {
        applies_when,
        summary: edit.summary.clone(),
        body: edit.body.clone(),
        ..MemoryEdit::default()
    })
}

fn recheck(ctx: &RuntimeContext, args: &RecheckArgs) -> Result<()> {
    let root = project_root(ctx)?;
    let store = open_store(ctx)?;
    let changed = if let Some(id) = args.reconfirm {
        Some(lifecycle::reconfirm_memory(&store, id, &root)?)
    } else if let Some(id) = args.rewrite {
        let edit = edit_of(&store, id, &args.edit)?;
        Some(lifecycle::rewrite_memory(&store, id, &edit, &root, None)?)
    } else if let Some(id) = args.retire {
        Some(lifecycle::retire_memory(&store, id, &text(&args.reason))?)
    } else {
        None
    };
    match changed {
        Some(record) => print_changed(&record, args.json),
        None => sweep(&store, &root, args.json),
    }
}

fn sweep(store: &MemoryStore, root: &Path, json: bool) -> Result<()> {
    let key = memory::project_key(root)?;
    let moved = staleness::sweep_project_staleness(store, &key, root)?;
    let needs_recheck = store.list(&MemoryFilter {
        status: Some(MemoryStatus::NeedsRecheck),
        project_key: Some(key),
        kind: None,
    })?;
    if json {
        return print_json(&format::stale_json(&moved, &needs_recheck));
    }
    output::print(&format::stale_text(&moved, &needs_recheck));
    Ok(())
}

fn print_changed(record: &MemoryRecord, json: bool) -> Result<()> {
    if json {
        return print_json(&format::record_json(record));
    }
    output::println(&format!(
        "Memory {} is now {}.",
        record.memory_id,
        record.status.as_str()
    ));
    Ok(())
}

fn retire(ctx: &RuntimeContext, id: i64, reason: &str) -> Result<()> {
    let store = open_store(ctx)?;
    let record = lifecycle::retire_memory(&store, id, reason)?;
    print_changed(&record, false)
}

fn abstract_principle(ctx: &RuntimeContext, args: &AbstractArgs) -> Result<()> {
    let store = open_store(ctx)?;
    let record = lifecycle::abstract_principle(
        &store,
        &AbstractPrincipleInput {
            source_ids: args.from.clone(),
            context: args.context.clone(),
            summary: args.summary.clone(),
            body: args.body.clone(),
            evidence_worked: Vec::new(),
            evidence_failed: Vec::new(),
            evidence_not_tried: Vec::new(),
            proposed_by: worker_id_opt(ctx),
            operator_approved: args.approve,
        },
    )?;
    if args.json {
        return print_json(&format::record_json(&record));
    }
    output::println(&format!(
        "Principle {} is {}. It comes from memories {}.",
        record.memory_id,
        record.status.as_str(),
        args.from
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok(())
}

fn stats(ctx: &RuntimeContext, json: bool) -> Result<()> {
    let stats = match existing_store(ctx)? {
        Some(store) => query::stats(&store)?,
        None => query::MemoryStats::default(),
    };
    if json {
        return print_json(&serde_json::to_value(&stats)?);
    }
    output::print(&format::stats_text(&stats));
    Ok(())
}
