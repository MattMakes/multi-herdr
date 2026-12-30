use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Args;
use horch_core::roster::Roster;
use horch_core::routing::runs_on::ThisComputer;
use horch_core::runtime::{ProcessEnv, RuntimeContext};
use horch_core::skills::SkillCatalog;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::finish;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::map::{
    self, runs_on,
    team_fields::{member_problems, shared_own_problem},
    workflow_fields::silent_reviewer,
};
use horch_core::taskledger::model::{
    Actor, RunFileKind, SearchFollowVia, SearchKind, SearchSource, TaskKind, WorkerKind,
    WorktreeMode,
};
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::searches::{self, Caller, NewHit, NewSearch, TeammateFollowUp};
use horch_core::taskledger::status::unshown_approvals;
use horch_core::taskledger::stop;
use horch_core::taskledger::tasks::approval::Approval;
use horch_core::taskledger::tasks::{self, EmptyWorktreeRemoval, NewTask, ONE_OFF_TICKET};
use horch_core::taskledger::workers;
use horch_core::taskledger::{self, Store};
use horch_core::workspace::paneshell::shell_word;
use rusqlite::Connection;

use super::finish_cmd::{print_stopped, stop_holders, tools, Stopper};
use super::map_cmd::{selector, this_computer, LandedTicket, RunBranchCopy};
use super::run_cmd::{insert_run, report_created, run_branches};
use super::{
    json, orchestrator_only, project_root, resolve_run, worker_id_opt, HerdrPanes, RunArg,
};
use crate::cmd::taskledger_claim::{self, is_worker, run_to_change};
use crate::cmd::taskledger_spawn::follow_teammate_offer;
use crate::cmd::workflow::shown_approvals;
use crate::cmd::{load_roster_unwarned, sessionscmd, taskledger_wake};
use crate::output;

#[derive(Args)]
pub struct AddArgs {
    /// The ticket file the worker reads.
    #[arg(long = "file")]
    file: PathBuf,
    /// The persona that claims it.
    #[arg(long)]
    primary: String,
    #[arg(long)]
    fallback: Option<String>,
    /// Default: the ticket's first heading.
    #[arg(long)]
    title: Option<String>,
    /// Run alone: no other task of the run runs beside it.
    #[arg(long, conflicts_with = "parallel")]
    exclusive: bool,
    /// May run beside other tasks (the default).
    #[arg(long)]
    parallel: bool,
    /// Tasks this one waits for: `T-<n>` or ids.
    #[arg(long = "blocked-by", value_delimiter = ',')]
    blocked_by: Vec<String>,
    /// Files this task owns.
    #[arg(long = "own", value_delimiter = ',')]
    own: Vec<String>,
    /// Files this task must not touch.
    #[arg(long = "no-touch", value_delimiter = ',')]
    no_touch: Vec<String>,
    /// The check the finish steps run.
    #[arg(long)]
    check: Option<String>,
    /// Seconds the check may run before it is killed (default 1200).
    #[arg(long = "check-timeout")]
    check_timeout: Option<u64>,
    /// A skill the worker loads before its first edit, at most 3. Repeat
    /// the flag. Default: the ticket's `**Skills:**`.
    #[arg(long = "skill", value_name = "ID")]
    skills: Vec<String>,
    #[arg(long)]
    phase: Option<String>,
    #[arg(long)]
    issue: Option<String>,
    #[arg(long)]
    spec: Option<String>,
    #[arg(long, default_value_t = 100)]
    priority: i64,
    /// Work in the shared checkout, not a worktree.
    #[arg(long)]
    shared: bool,
    /// The task of this run that the new task replaces: `T-<n>`.
    #[arg(long, value_name = "T-n")]
    supersedes: Option<String>,
    #[command(flatten)]
    run: RunArg,
}

#[derive(Args)]
pub struct TaskArgs {
    /// The task's title. With no `--file`, the title is the whole ticket.
    pub(super) title: String,
    /// The persona that claims it.
    #[arg(long)]
    pub(super) persona: String,
    /// The ticket file the worker reads.
    #[arg(long = "file")]
    pub(super) file: Option<PathBuf>,
    /// The check the finish steps run. `none` lands the task without a
    /// check. Default: the ticket's `**Check:**`.
    #[arg(long)]
    pub(super) check: Option<String>,
    /// A skill the worker loads before its first edit, at most 3. Repeat
    /// the flag. Default: the ticket's `**Skills:**`.
    #[arg(long = "skill", value_name = "ID")]
    pub(super) skills: Vec<String>,
    /// The task of this run that the new task replaces: `T-<n>`.
    #[arg(long, value_name = "T-n")]
    pub(super) supersedes: Option<String>,
}

pub(super) fn plan_workers_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = resolve_run(ctx, store, run)?;
    let plan = tasks::plan_workers(store.conn(), &r.run_id)?;
    if as_json {
        json(&plan)?;
        return Ok(ExitCode::SUCCESS);
    }
    if plan.is_empty() {
        output::println("No task can start now. Spawn no worker.");
    }
    for p in &plan {
        let mut line = format!(
            "{}: spawn {} ({} can start, {} on the way).",
            p.persona, p.spawn, p.startable, p.on_the_way
        );
        if !p.replaces.is_empty() {
            line.push_str(&format!(
                " Replaces: {}. Spawn those with --replaces <worker>.",
                p.replaces.join(", ")
            ));
        }
        output::println(&line);
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn fallback_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        tasks::fallback(tx, &t, reason)
    })?;
    output::println(&format!(
        "{} can now be claimed by {}.",
        t.short(),
        t.claimable_by.as_deref().unwrap_or("?")
    ));
    Ok(ExitCode::SUCCESS)
}

pub(super) fn cancel_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let herdr = HerdrPanes::new(ctx);
    let stopper = Stopper::real(&herdr);
    let t = cancel_and_stop(store, &r, task, reason, &stopper)?;
    remove_empty_worktrees(ctx, store, &t, stopper.opts.grace)?;
    taskledger_wake::fix_done(ctx, store, &t.task_id);
    wake_dependents(ctx, store, &r, &t)
}

fn cancel_and_stop(
    store: &mut Store,
    run: &Run,
    task: &str,
    reason: &str,
    s: &Stopper,
) -> Result<tasks::Task> {
    let holder = tasks::resolve(store.conn(), &run.run_id, task)?.current_worker_id;
    let t = cancel_task(store, run, task, reason)?;
    output::println(&format!("{} cancelled.", t.short()));
    let holders: Vec<String> = holder.into_iter().collect();
    stop_holders(store, &holders, &format!("task cancelled: {reason}"), s)?;
    Ok(t)
}

fn remove_empty_worktrees(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &tasks::Task,
    wait: Duration,
) -> Result<()> {
    let removal = EmptyWorktreeRemoval {
        git: &ctx.bins.harness.git,
        hooks: &ctx.paths.state_root.join("cancel-hooks"),
        env: &ProcessEnv,
        user_rules: &ctx.paths.config_root.join("rules"),
        wait,
    };
    for wt in tasks::remove_empty_worktrees(store, task, &removal)? {
        output::println(&match wt.kept {
            None => format!(
                "Removed the empty worktree {} and its branch {}.",
                wt.path, wt.branch
            ),
            Some(why) => format!(
                "The worktree {} stays: {why}. The operator decides about it: horch worktree triage.",
                wt.path
            ),
        });
    }
    Ok(())
}

fn cancel_task(store: &mut Store, run: &Run, task: &str, reason: &str) -> Result<tasks::Task> {
    store.immediate(|tx| {
        let t = tasks::resolve(tx, &run.run_id, task)?;
        tasks::cancel(tx, &t, reason)
    })
}

fn wake_dependents(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    t: &tasks::Task,
) -> Result<ExitCode> {
    let waiting = tasks::dependents(store.conn(), &t.task_id)?;
    print_waiting(&t.short(), &waiting);
    taskledger_wake::stalled_dependents(ctx, store, run, &t.short(), &waiting);
    Ok(ExitCode::SUCCESS)
}

fn print_waiting(task: &str, waiting: &[tasks::Task]) {
    if waiting.is_empty() {
        return;
    }
    let names: Vec<String> = waiting.iter().map(|d| d.short()).collect();
    output::println(&format!("Waiting for {task}: {}.", names.join(", ")));
}

pub(super) fn unblock_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    from: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "unblock")?;
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        let b = tasks::resolve(tx, &r.run_id, from)?;
        tasks::unblock(tx, &t, &b)?;
        Ok(t)
    })?;
    output::println(&format!("{} no longer waits for {from}.", t.short()));
    taskledger_wake::nudge_startable(ctx, store, &r);
    Ok(ExitCode::SUCCESS)
}

pub(super) enum RequeueWhy {
    Reason(String),
    Same(String),
}

pub(super) fn requeue_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    why: &RequeueWhy,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "requeue")?;
    let r = run_to_change(ctx, store, run)?;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        match why {
            RequeueWhy::Reason(reason) => tasks::requeue_by_operator(tx, &t, reason),
            RequeueWhy::Same(why) => tasks::repeat_by_operator(tx, &t, why),
        }
    })?;
    output::println(&format!("{} is queued again.", t.short()));
    taskledger_wake::nudge_startable(ctx, store, &r);
    Ok(ExitCode::SUCCESS)
}

pub(super) struct CheckChange<'a> {
    pub(super) command: &'a str,
    pub(super) reason: &'a str,
    pub(super) timeout: Option<u64>,
}

pub(super) fn set_check_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    change: &CheckChange<'_>,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "set-check")?;
    let r = run_to_change(ctx, store, run)?;
    let command = Some(change.command.trim()).filter(|c| !c.eq_ignore_ascii_case("none"));
    let evidence_root = tools(ctx).evidence_root;
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        let t = tasks::set_check(tx, &t, command, change.reason)?;
        if let Some(secs) = change.timeout {
            finish::check::set_check_timeout(
                &evidence_root,
                &t.task_id,
                std::time::Duration::from_secs(secs),
            )?;
        }
        Ok(t)
    })?;
    output::println(&format!("{} check is now {}.", t.short(), t.check_label()));
    if let Some(w) = t.current_worker_id.as_deref() {
        let w = workers::get(store.conn(), w)?;
        let message = format!(
            "The check of {} is now {}. Run horch ledger finish again.",
            t.short(),
            t.check_label()
        );
        output::println(&format!(
            "Run next: horch tell {} {}",
            shell_word(w.role.as_deref().unwrap_or(&w.worker_id)),
            shell_word(&message)
        ));
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn refresh_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "refresh")?;
    let r = run_to_change(ctx, store, run)?;
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let roster = load_roster_unwarned(ctx, None)?;
    let queued = tasks::resolve(store.conn(), &r.run_id, task)?;
    let landed = match queued.reads_run_branch(store.conn())? {
        true => Some(LandedTicket::read(ctx, &r, &queued)?),
        false => None,
    };
    let computer = this_computer(ctx);
    let text = match &landed {
        Some(landed) => landed.text.clone(),
        None => tasks::ticket_text(store.conn(), &queued)?,
    };
    if runs_on::is_named(&text) {
        ThisComputer::force(&computer);
    }
    let t = store.immediate(|tx| {
        let t = tasks::resolve(tx, &r.run_id, task)?;
        let t = match &landed {
            Some(landed) => t.refresh_with(tx, &catalog, &landed.text, landed.copy.root())?,
            None => tasks::refresh(tx, &t, &catalog)?,
        };
        refuse_silent_reviewer(
            t.task_file.as_deref(),
            t.ticket_snapshot.as_deref(),
            &roster,
        )?;
        refuse_bad_choice(
            (t.task_file.as_deref(), t.ticket_snapshot.as_deref()),
            t.primary_persona.as_deref().unwrap_or_default(),
            t.fallback_persona.as_deref(),
            &roster,
            &computer,
        )?;
        record_ticket(tx, &r, &t, landed.as_ref().map(|landed| &landed.copy))?;
        Ok(t)
    })?;
    if let Some(landed) = &landed {
        output::println(&landed.source);
    }
    let sha = t.ticket_sha.as_deref().unwrap_or_default();
    output::println(&format!(
        "{} reads its ticket again (sha256 {}): {}.",
        t.short(),
        &sha[..sha.len().min(12)],
        t.title
    ));
    note_choices(ctx, std::slice::from_ref(&t), &roster);
    Ok(ExitCode::SUCCESS)
}

pub(super) fn waive_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    finding: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let pane = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string());
    let caller = worker_id_opt(ctx)
        .or_else(|| finish::codesweep::worker_in_pane(store.conn(), &r.run_id, pane.as_deref()));
    if let Some(w) = caller {
        let w = workers::get(store.conn(), &w)?;
        if w.kind != WorkerKind::Orchestrator.as_str() {
            bail!("only the orchestrator waives a code-sweep finding; fix it, or answer an Important finding in the answers file");
        }
    }
    let t = tasks::resolve(store.conn(), &r.run_id, task)?;
    let w = finish::codesweep::waive(store, &tools(ctx).evidence_root, &t, finding, reason)?;
    output::println(&format!(
        "{} round {}: {} waived. The next horch ledger finish of {} reads it.",
        t.short(),
        w.round,
        w.id,
        t.short()
    ));
    Ok(ExitCode::SUCCESS)
}

pub(super) fn hold_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &str,
    reason: &str,
    run: &RunArg,
) -> Result<ExitCode> {
    orchestrator_only(ctx, store, "hold")?;
    let r = run_to_change(ctx, store, run)?;
    let task_id = tasks::resolve(store.conn(), &r.run_id, task)?.task_id;
    let herdr = HerdrPanes::new(ctx);
    let s = Stopper::real(&herdr);
    let (t, stops) = stop::hold_and_stop(store, &task_id, reason, s.panes, s.procs, &s.opts)?;
    output::println(&format!(
        "{t} is held. Release it with horch ledger requeue {t} \"<reason>\".",
        t = t.short()
    ));
    print_stopped(stops)?;
    Ok(ExitCode::SUCCESS)
}

pub(super) fn ticket_title(path: &Path) -> String {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| map::ticket_facts(&t).title)
        .unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "task".into())
        })
}

pub(super) fn ticket_path(root: &Path, file: &Path, cwd: &Path) -> Result<String> {
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        cwd.join(file)
    };
    if !abs.is_file() {
        bail!("ticket file {} does not exist", abs.display());
    }
    let canon = abs.canonicalize()?;
    Ok(canon
        .strip_prefix(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| canon.to_string_lossy().into_owned()))
}

pub(super) fn cwd_or_root(ctx: &RuntimeContext, root: &Path) -> PathBuf {
    ctx.paths
        .current_dir()
        .unwrap_or_else(|_| root.to_path_buf())
}

fn read_ticket(root: &Path, file: &str) -> Result<String> {
    let path = root.join(file);
    std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))
}

fn add_with_ticket(store: &mut Store, run: &Run, new: &NewTask) -> Result<tasks::Task> {
    store.immediate(|tx| {
        let task = tasks::add(tx, run, new, Actor::Orchestrator)?;
        record_ticket(tx, run, &task, None)?;
        Ok(task)
    })
}

pub(super) fn record_ticket(
    conn: &Connection,
    run: &Run,
    task: &tasks::Task,
    copy: Option<&RunBranchCopy>,
) -> Result<()> {
    let (Some(file), Some(text), Some(sha256)) =
        (&task.task_file, &task.ticket_snapshot, &task.ticket_sha)
    else {
        return Ok(());
    };
    if file == ONE_OFF_TICKET {
        return Ok(());
    }
    let kept = copy
        .filter(|copy| copy.has(file))
        .map(|copy| copy.keep_ticket(conn, task, file, text))
        .transpose()?;
    let has_ticket_format = map::ticket_facts(text).version.is_some();
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &run.run_id,
            task_id: Some(&task.task_id),
            worker_id: None,
            kind: if has_ticket_format {
                RunFileKind::Ticket
            } else {
                RunFileKind::Brief
            },
            original_path: &Path::new(&run.project_root).join(file),
            evidence_path: kept.as_deref(),
            sha256,
        },
    )?;
    Ok(())
}

fn new_task(root: &Path, file: String, text: String, a: AddArgs) -> NewTask {
    let facts = map::ticket_facts(&text);
    let review_mode = facts.review_mode();
    let (check_none, land_check) = resolve_check(a.check, facts.check_none, facts.check);
    NewTask {
        title: a.title.unwrap_or_else(|| ticket_title(&root.join(&file))),
        task_file: file,
        issue_url: a.issue,
        spec_ref: a.spec,
        primary: a.primary,
        fallback: a.fallback,
        phase: a.phase,
        parallel: !a.exclusive,
        priority: a.priority,
        wave: None,
        worktree_mode: if a.shared {
            WorktreeMode::Shared
        } else {
            WorktreeMode::Worktree
        },
        check_none,
        category: facts.category,
        skills: if a.skills.is_empty() {
            facts.skills
        } else {
            a.skills
        },
        land_check,
        kind: TaskKind::Work,
        parent_task_id: None,
        blocked_by: a.blocked_by,
        own: if a.own.is_empty() { facts.own } else { a.own },
        no_touch: if a.no_touch.is_empty() {
            facts.no_touch
        } else {
            a.no_touch
        },
        work_kind: facts.kind,
        review_mode,
        ticket_snapshot: Some(text),
        gate: None,
        supersedes_task_id: a.supersedes,
        breaks_down: facts.breaks_down,
        worktree_group: None,
    }
}

fn refuse_bad_skills(ctx: &RuntimeContext, new: &NewTask) -> Result<()> {
    if new.skills.is_empty() {
        return Ok(());
    }
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    match map::skills_problem(&new.skills, &catalog) {
        Some(problem) => bail!(problem),
        None => Ok(()),
    }
}

fn refuse_bad_format(ctx: &RuntimeContext, root: &Path, new: &NewTask) -> Result<()> {
    let text = new.ticket_snapshot.as_deref().unwrap_or_default();
    let catalog = SkillCatalog::installed(&ctx.paths.data_root)?;
    let problems: Vec<String> = map::queue_problems(text, &catalog, root)
        .into_iter()
        .map(|(line, problem)| format!("{}:{line}: {problem}", new.task_file))
        .collect();
    if !problems.is_empty() {
        bail!("{}\nNothing was queued.", problems.join("\n"));
    }
    match shared_own_problem(text, &new.own) {
        Some(problem) => bail!("{problem}\nNothing was queued."),
        None => Ok(()),
    }
}

fn refuse_silent_reviewer(file: Option<&str>, text: Option<&str>, roster: &Roster) -> Result<()> {
    let (Some(file), Some(text)) = (file, text) else {
        return Ok(());
    };
    match silent_reviewer(text, roster) {
        Some((line, problem)) => bail!("{file}:{line}: {problem}"),
        None => Ok(()),
    }
}

fn refuse_bad_choice(
    (file, text): (Option<&str>, Option<&str>),
    primary: &str,
    fallback: Option<&str>,
    roster: &Roster,
    computer: &ThisComputer,
) -> Result<()> {
    let (Some(file), Some(text)) = (file, text) else {
        return Ok(());
    };
    let of_the_ticket = map::ticket_facts(text).fallback;
    let fallback = fallback.or(of_the_ticket.as_deref());
    let problem = member_problems(text, roster, computer)
        .into_iter()
        .next()
        .or_else(|| runs_on::problem(text, primary, fallback, roster, computer));
    match problem {
        Some((line, problem)) => bail!("{file}:{line}: {problem}"),
        None => Ok(()),
    }
}

pub(super) fn refuse_approval_by_a_worker<'a>(
    ctx: &RuntimeContext,
    store: &Store,
    new: impl IntoIterator<Item = &'a NewTask>,
) -> Result<()> {
    let approval = new.into_iter().flat_map(Approval::of_a_new_task).next();
    match approval {
        Some(approval) if is_worker(ctx, store)? => bail!(
            "the ticket {approval}. Nothing was queued. Send the orchestrator a QUESTION: horch tell orchestrator \"QUESTION: ...\""
        ),
        _ => Ok(()),
    }
}

fn resolve_check(
    flag: Option<String>,
    ticket_none: bool,
    ticket_check: Option<String>,
) -> (bool, Option<String>) {
    match flag {
        Some(c) if c.trim() == "none" => (true, None),
        Some(c) => (false, Some(c)),
        None => (ticket_none, ticket_check),
    }
}

pub(super) fn add(ctx: &RuntimeContext, store: &mut Store, a: AddArgs) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    let file = ticket_path(&root, &a.file, &cwd_or_root(ctx, &root))?;
    let text = read_ticket(&root, &file)?;
    let run = run_to_change(ctx, store, &a.run)?;
    let _ = a.parallel;
    let check_timeout = a.check_timeout;
    let new = new_task(&root, file, text, a);
    refuse_approval_by_a_worker(ctx, store, [&new])?;
    refuse_bad_skills(ctx, &new)?;
    refuse_bad_format(ctx, &root, &new)?;
    let roster = load_roster_unwarned(ctx, None)?;
    refuse_silent_reviewer(
        Some(&new.task_file),
        new.ticket_snapshot.as_deref(),
        &roster,
    )?;
    refuse_bad_choice(
        (Some(&new.task_file), new.ticket_snapshot.as_deref()),
        &new.primary,
        new.fallback.as_deref(),
        &roster,
        &this_computer(ctx),
    )?;
    let t = add_with_ticket(store, &run, &new)?;
    follow_queued_persona(ctx, store, &t);
    if let Some(secs) = check_timeout {
        finish::check::set_check_timeout(
            &tools(ctx).evidence_root,
            &t.task_id,
            std::time::Duration::from_secs(secs),
        )?;
    }
    output::println(&format!(
        "{} queued for {}: {}.",
        t.short(),
        t.claimable_by.as_deref().unwrap_or("?"),
        t.title
    ));
    note_choices(ctx, std::slice::from_ref(&t), &roster);
    warn_missing_reviews(&run, std::slice::from_ref(&t));
    Ok(ExitCode::SUCCESS)
}

pub(super) fn note_choices(ctx: &RuntimeContext, queued: &[tasks::Task], roster: &Roster) {
    for line in queued.iter().flat_map(|task| task.losses(roster)) {
        output::println(&line);
    }
    let shown = shown_approvals(ctx, &queued.iter().collect::<Vec<_>>());
    if let Some(note) = unshown_approvals(queued, &shown) {
        output::println(&note);
    }
}

pub(super) fn warn_missing_reviews(run: &Run, queued: &[tasks::Task]) {
    let asking = queued.iter().filter(|t| t.asks_for_review());
    warn_no_review_for(run, asking.map(tasks::Task::short).collect());
}

pub(super) fn warn_no_review_for(run: &Run, asking: Vec<String>) {
    if asking.is_empty() || run.reviews_code() {
        return;
    }
    eprintln!(
        "horch ledger: warning: no code review runs for {}: run {} has no code-sweep step. To get one, queue a review ticket for a reviewer such as codex-reviewer, or use a run made with horch ledger run new <slug> --verify full. To need none, write **Review:** none in the ticket.",
        asking.join(", "),
        run.slug
    );
}

pub(super) fn task_cmd(ctx: &RuntimeContext, store: &mut Store, a: TaskArgs) -> Result<ExitCode> {
    let (run, primary) = queue_one_off_in(ctx, store, a)?;
    output::println(&spawn_line(&primary, &run));
    Ok(ExitCode::SUCCESS)
}

pub(in crate::cmd) fn queue_one_off(ctx: &RuntimeContext, a: TaskArgs) -> Result<Run> {
    let mut store = taskledger::open(ctx)?;
    queue_one_off_in(ctx, &mut store, a).map(|(run, _)| run)
}

pub(super) fn queue_one_off_in(
    ctx: &RuntimeContext,
    store: &mut Store,
    a: TaskArgs,
) -> Result<(Run, String)> {
    let root = project_root(ctx)?;
    let Some(workspace) = sessionscmd::caller_workspace(ctx) else {
        bail!("horch ledger task needs a herdr workspace. Run it in a herdr pane, or queue the task with horch ledger add --run <slug>");
    };
    let new = one_off_task(ctx, &root, a)?;
    refuse_approval_by_a_worker(ctx, store, [&new])?;
    refuse_bad_skills(ctx, &new)?;
    refuse_bad_format(ctx, &root, &new)?;
    let roster = load_roster_unwarned(ctx, None)?;
    refuse_silent_reviewer(
        Some(&new.task_file),
        new.ticket_snapshot.as_deref(),
        &roster,
    )?;
    refuse_bad_choice(
        (Some(&new.task_file), new.ticket_snapshot.as_deref()),
        &new.primary,
        new.fallback.as_deref(),
        &roster,
        &this_computer(ctx),
    )?;
    refuse_superseding_without_a_run(store, &root, &workspace, &new)?;
    let run = solo_run(ctx, store, &root, &workspace, &new.title)?;
    let selector = selector(ctx, &root)?;
    let t = add_with_ticket(store, &run, &new)?;
    output::println(&format!(
        "{} queued in run {} for {}: {}.",
        t.short(),
        run.slug,
        new.primary,
        t.title
    ));
    let shortlist = one_off_shortlist(&selector, &new);
    output::println(&shortlist.line(&t.short()));
    record_shortlist(ctx, store, &t, &shortlist.hits);
    note_choices(ctx, std::slice::from_ref(&t), &roster);
    warn_missing_reviews(&run, std::slice::from_ref(&t));
    if new.land_check.is_none() && !new.check_none {
        eprintln!(
            "horch ledger: warning: {} has no check, so it does not land. Queue it with --check '<cmd>' to run a check, or with --check none to land it without one.",
            t.short()
        );
    }
    Ok((run, new.primary))
}

fn refuse_superseding_without_a_run(
    store: &Store,
    root: &Path,
    workspace: &str,
    new: &NewTask,
) -> Result<()> {
    match &new.supersedes_task_id {
        Some(key) if runs::active_solo(store.conn(), root, workspace)?.is_none() => {
            bail!("--supersedes {key} names no task: this workspace has no active solo run")
        }
        _ => Ok(()),
    }
}

fn one_off_shortlist(selector: &map::Selector, new: &NewTask) -> map::Shortlist {
    let text = new.ticket_snapshot.as_deref().unwrap_or(&new.title);
    selector.shortlist(&map::TicketView {
        text,
        category: map::ticket_facts(text).category,
        skills: &new.skills,
        kind: new.work_kind,
        primary: Some(&new.primary),
    })
}

pub(super) fn record_shortlist(
    ctx: &RuntimeContext,
    store: &mut Store,
    task: &tasks::Task,
    hits: &[NewHit],
) {
    let caller = Caller {
        run_key: Some(task.run_id.clone()),
        ..Caller::of(ctx)
    };
    let search = NewSearch {
        caller: &caller,
        kind: SearchKind::Teammate,
        source: SearchSource::MapSelector,
        query: task.ticket_snapshot.as_deref().unwrap_or(&task.title),
        hits,
        at: &horch_core::clock::now_stamp(),
    };
    if let Err(e) = searches::record_search(store, &search) {
        eprintln!(
            "horch ledger: warning: the teammate search for {} is not recorded: {e:#}",
            task.short()
        );
    }
    follow_queued_persona(ctx, store, task);
}

fn follow_queued_persona(ctx: &RuntimeContext, store: &mut Store, task: &tasks::Task) {
    let Some(persona) = &task.primary_persona else {
        return;
    };
    let follow = TeammateFollowUp {
        run_id: Some(&task.run_id),
        workspace: ctx.herdr.workspace.as_ref().map(|w| w.as_str()),
        persona,
        via: SearchFollowVia::TaskQueued,
        at: &horch_core::clock::now_stamp(),
    };
    follow_teammate_offer(store, &follow);
}

fn spawn_line(persona: &str, run: &Run) -> String {
    format!(
        "Run next: horch spawn {} --run {}",
        shell_word(persona),
        shell_word(&run.slug)
    )
}

fn one_off_task(ctx: &RuntimeContext, root: &Path, a: TaskArgs) -> Result<NewTask> {
    if a.title.trim().is_empty() {
        bail!("a task needs a title");
    }
    let Some(file) = a.file else {
        let mut new = NewTask::work(&a.title, ONE_OFF_TICKET, &a.persona);
        new.ticket_snapshot = Some(format!("# {}\n", a.title.trim()));
        (new.check_none, new.land_check) = resolve_check(a.check, false, None);
        new.skills = a.skills;
        new.supersedes_task_id = a.supersedes;
        return Ok(new);
    };
    let file = ticket_path(root, &file, &cwd_or_root(ctx, root))?;
    let text = read_ticket(root, &file)?;
    let facts = map::ticket_facts(&text);
    let mut new = NewTask::work(&a.title, &file, &a.persona);
    new.ticket_snapshot = Some(text);
    new.supersedes_task_id = a.supersedes;
    new.review_mode = facts.review_mode();
    (new.check_none, new.land_check) = resolve_check(a.check, facts.check_none, facts.check);
    new.work_kind = facts.kind;
    new.own = facts.own;
    new.no_touch = facts.no_touch;
    new.skills = if a.skills.is_empty() {
        facts.skills
    } else {
        a.skills
    };
    Ok(new)
}

pub(super) fn work_name(title: &str) -> String {
    let name = slug(title);
    if name.is_empty() {
        return horch_core::clock::now()
            .format("one-off-%Y-%m-%d")
            .to_string();
    }
    name
}

fn branch_taken(git: &Git, root: &Path, branch: &str) -> Result<bool> {
    let local = format!("refs/heads/{branch}");
    let remote = format!("refs/remotes/*/{branch}");
    let refs = git.run(root, &["for-each-ref", "--count=1", &local, &remote])?;
    Ok(!refs.is_empty())
}

fn free_solo_name(
    store: &Store,
    git: &Git,
    root: &Path,
    is_repo: bool,
    title: &str,
) -> Result<String> {
    let used = runs::of_project(store.conn(), root)?;
    let base = work_name(title);
    let mut name = base.clone();
    let mut n = 2;
    while used.iter().any(|r| r.slug == runs::solo_slug(&name))
        || (is_repo && branch_taken(git, root, &format!("fleet/{name}"))?)
    {
        name = format!("{base}-{n}");
        n += 1;
    }
    Ok(name)
}

fn solo_run(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    workspace: &str,
    title: &str,
) -> Result<Run> {
    if let Some(run) = runs::active_solo(store.conn(), root, workspace)? {
        taskledger_claim::keep_owned(ctx, store, &run);
        return runs::get(store.conn(), &run.run_id);
    }
    let git = Git::new(&ctx.bins.harness.git);
    let is_repo = git.main_root(root).is_some();
    let name = free_solo_name(store, &git, root, is_repo, title)?;
    let mut new = runs::solo_run_named(workspace, &name);
    if is_repo {
        let branch = format!("fleet/{name}");
        let base = git.current_branch(root);
        let remote = git.has_remote(root, "origin").then(|| "origin".to_string());
        run_branches(&git, root, &branch, base.as_deref(), remote.as_deref())?;
        new.run_branch = Some(branch);
        new.base_branch = base;
        new.remote = remote;
    }
    let r = insert_run(ctx, store, root, &new, None)?;
    report_created(&r);
    Ok(r)
}

pub fn slug(title: &str) -> String {
    let lower = title.to_ascii_lowercase();
    let words = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty() && runs::opaque_id(w).is_none());
    let mut s = String::new();
    for word in words {
        if s.is_empty() {
            s.extend(word.chars().take(40));
        } else if s.len() + 1 + word.len() <= 40 {
            s.push('-');
            s.push_str(word);
        } else {
            break;
        }
    }
    s
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &[
    "add",
    "cancel",
    "fallback",
    "hold",
    "refresh",
    "requeue",
    "set-check",
    "task",
    "unblock",
    "waive",
];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[];

#[cfg(test)]
pub(super) const READS: &[&str] = &["plan-workers"];

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::process::ExitCode;

    use horch_core::runtime::RuntimeContext;
    use horch_core::taskledger::finish;
    use horch_core::taskledger::git::Git;
    use horch_core::taskledger::model::{Actor, WorkerStatus};
    use horch_core::taskledger::runs::{self, NewRun, Run};
    use horch_core::taskledger::tasks::{self, ClaimOutcome, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};
    use horch_core::taskledger::Store;

    use super::{tools, RequeueWhy, RunArg};
    use crate::cmd::taskledger::tests::{
        claimed_one_off, git_in, git_project, new_worktree, one_off, project, requeues, running,
        stopper, task_args, task_world, term_to_both, FakeProcs, HC_WORKSPACE,
    };

    #[cfg(unix)]
    #[test]
    fn the_spawn_line_quotes_the_persona_and_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, _store, mut run, _c) = running(dir.path());
        run.slug = "a $(b) `c` d'e\nf".into();
        assert_eq!(
            super::spawn_line("g $(h)", &run),
            "Run next: horch spawn 'g $(h)' --run 'a $(b) `c` d'\\''e\nf'"
        );
    }

    #[test]
    fn trf_36_cancel_signals_the_recorded_pids_and_writes_no_requeue() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut store, run, c) = running(dir.path());
        let procs = FakeProcs::default();
        let t = super::cancel_and_stop(
            &mut store,
            &run,
            &c.task.short(),
            "not wanted",
            &stopper(&procs),
        )
        .unwrap();
        assert_eq!(*procs.sent.borrow(), term_to_both());
        assert_eq!(t.status, "cancelled");
        assert_eq!(
            tasks::get(store.conn(), &t.task_id).unwrap().status,
            "cancelled"
        );
        assert_eq!(requeues(&store), 0);
    }

    #[derive(clap::Parser)]
    struct Ledger {
        #[command(subcommand)]
        command: crate::cmd::taskledger::LedgerCommand,
    }

    fn requeue_line(args: &[&str]) -> Result<(Option<String>, Option<String>), clap::Error> {
        let line = [&["ledger", "requeue", "T-1"], args].concat();
        match <Ledger as clap::Parser>::try_parse_from(line)?.command {
            crate::cmd::taskledger::LedgerCommand::Requeue { reason, same, .. } => {
                Ok((reason, same))
            }
            _ => panic!("requeue parses to another command"),
        }
    }

    #[test]
    fn requeue_takes_a_reason_or_same_and_never_both_or_none() {
        assert_eq!(requeue_line(&["go"]).unwrap(), (Some("go".into()), None));
        assert_eq!(
            requeue_line(&["--same", "host restart"]).unwrap(),
            (None, Some("host restart".into()))
        );
        assert!(requeue_line(&[]).is_err());
        assert!(requeue_line(&["go", "--same", "host restart"]).is_err());
    }

    #[test]
    fn requeue_same_repeats_a_task_that_a_plain_requeue_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let run = one_off(&ctx, &mut store, "tidy");
        for _ in 0..2 {
            let worker = claimed_one_off(&mut store, &run);
            store
                .immediate(|tx| {
                    let task = workers::get(tx, &worker)?.task_id.unwrap();
                    workers::end(tx, &worker, WorkerStatus::Incomplete, "stalled", None)?;
                    tasks::requeue(tx, &task, "stalled")
                })
                .unwrap();
        }
        let arg = RunArg {
            run: Some(run.slug.clone()),
        };
        let mut requeue = |why: RequeueWhy| super::requeue_cmd(&ctx, &mut store, "T-1", &why, &arg);
        let refused = requeue(RequeueWhy::Reason("go".into())).unwrap_err();
        assert!(
            refused.to_string().contains("requeue T-1 --same"),
            "{refused:#}"
        );
        let repeated = requeue(RequeueWhy::Same("host restart".into())).unwrap();
        assert_eq!(repeated, ExitCode::SUCCESS);
        let t = &tasks::of_run(store.conn(), &run.run_id).unwrap()[0];
        assert_eq!((t.status.as_str(), &t.held_reason), ("queued", &None));
    }

    #[test]
    fn task_takes_skills_from_the_flag_or_the_ticket_and_refuses_an_unknown_id() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let ticket = root.join("tickets/s.md");
        std::fs::write(&ticket, "# s\n\n**Skills:** `tdd`\n").unwrap();
        let mut queue = |file: Option<&Path>, skills: &[&str]| {
            let mut args = task_args("s", file, Some("true"));
            args.skills = skills.iter().map(|s| s.to_string()).collect();
            super::task_cmd(&ctx, &mut store, args)
        };
        assert_eq!(queue(None, &["trace"]).unwrap(), ExitCode::SUCCESS);
        assert_eq!(queue(Some(&ticket), &[]).unwrap(), ExitCode::SUCCESS);
        assert_eq!(queue(Some(&ticket), &["check"]).unwrap(), ExitCode::SUCCESS);
        let err = queue(None, &["no-such-skill"]).unwrap_err().to_string();
        assert!(err.contains("'no-such-skill'"), "{err}");
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let skills: Vec<Vec<String>> = tasks::of_run(store.conn(), &run.run_id)
            .unwrap()
            .into_iter()
            .map(|t| t.skills)
            .collect();
        assert_eq!(skills, [["trace"], ["tdd"], ["check"]]);
    }

    #[test]
    fn trf_42_task_creates_the_solo_run_once_and_queues_each_task_in_it() {
        use horch_core::taskledger::model::VerifyProfile;
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let typo = task_args("fix a typo", None, Some("true"));
        assert_eq!(
            super::task_cmd(&ctx, &mut store, typo).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            super::task_cmd(&ctx, &mut store, task_args("bump a dep", None, None)).unwrap(),
            ExitCode::SUCCESS
        );
        let all = runs::of_project(store.conn(), &root).unwrap();
        assert_eq!(all.len(), 1, "1 solo run: {all:?}");
        let run = &all[0];
        assert_eq!(run.slug, "solo-fix-a-typo");
        assert_eq!(run.workspace_id.as_deref(), Some("w7"));
        assert_eq!(run.steps().unwrap(), VerifyProfile::Minimal.steps());
        let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
        let titles: Vec<&str> = queued.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["fix a typo", "bump a dep"]);
        let first = &queued[0];
        assert_eq!(first.claimable_by.as_deref(), Some("opus"));
        assert_eq!(first.land_check.as_deref(), Some("true"));
        assert_eq!(first.task_file.as_deref(), Some(super::ONE_OFF_TICKET));
        assert_eq!(first.ticket_snapshot.as_deref(), Some("# fix a typo\n"));
        assert_eq!(
            super::spawn_line("opus", run),
            "Run next: horch spawn opus --run solo-fix-a-typo"
        );
    }

    #[test]
    fn trf_42_task_with_a_file_takes_the_tickets_check() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        std::fs::write(
            root.join("tickets/t.md"),
            "# t\n\n**Check:** `cargo test`\n",
        )
        .unwrap();
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let file = root.join("tickets/t.md");
        assert_eq!(
            super::task_cmd(&ctx, &mut store, task_args("t", Some(&file), None)).unwrap(),
            ExitCode::SUCCESS
        );
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let t = &tasks::of_run(store.conn(), &run.run_id).unwrap()[0];
        assert_eq!(t.task_file.as_deref(), Some("tickets/t.md"));
        assert_eq!(t.land_check.as_deref(), Some("cargo test"));
        assert_eq!(
            t.ticket_snapshot.as_deref(),
            Some("# t\n\n**Check:** `cargo test`\n")
        );
    }

    #[test]
    fn trf_42_task_outside_a_workspace_queues_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        let err = super::task_cmd(&ctx, &mut store, task_args("t", None, None)).unwrap_err();
        assert!(format!("{err:#}").contains("herdr workspace"), "{err:#}");
        assert!(runs::of_project(store.conn(), &root).unwrap().is_empty());
    }

    fn land_one_off(
        dir: &Path,
        ctx: &RuntimeContext,
        store: &mut Store,
        root: &Path,
    ) -> (finish::Outcome, finish::Outcome) {
        use horch_core::taskledger::model::StepName;
        let run = runs::active_solo(store.conn(), root, "w7")
            .unwrap()
            .unwrap();
        let worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "opus".into(),
            ..Default::default()
        };
        let worker = store.immediate(|tx| workers::insert(tx, &worker)).unwrap();
        let ClaimOutcome::Claimed(c) = store.immediate(|tx| tasks::claim(tx, &worker)).unwrap()
        else {
            panic!("the worker claims the one-off");
        };
        let worker = workers::get(store.conn(), &worker).unwrap();
        let mut t = tools(ctx);
        t.git = Git::new("git");
        t.evidence_root = dir.join("evidence");
        let evidence_dir = dir.join("evidence").join(&c.task.task_id);
        std::fs::create_dir_all(&evidence_dir).unwrap();
        let cx = finish::Ctx {
            tools: &t,
            run: &run,
            task: &c.task,
            worker: &worker,
            worktree: None,
            dir: root.to_path_buf(),
            root: root.to_path_buf(),
            evidence_dir,
            seq: 1,
            default_check: None,
            part: finish::group::Part::Alone,
            passed_check: &Default::default(),
        };
        let check = finish::check::check(&cx, StepName::Check).unwrap();
        let land = finish::land::land(store, &cx).unwrap();
        (check, land)
    }

    #[test]
    fn trf_42_a_one_off_with_check_none_lands() {
        use horch_core::taskledger::model::StepStatus;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        let root = root.canonicalize().unwrap();
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        for args in [
            task_args("no check", None, None),
            task_args("tidy", None, Some(" none ")),
        ] {
            assert_eq!(
                super::task_cmd(&ctx, &mut store, args).unwrap(),
                ExitCode::SUCCESS
            );
        }
        let run = runs::active_solo(store.conn(), &root, "w7")
            .unwrap()
            .unwrap();
        let queued = tasks::of_run(store.conn(), &run.run_id).unwrap();
        assert!(!queued[0].check_none);
        assert!(queued[1].check_none, "--check none sets check_none");
        assert_eq!(queued[1].land_check, None, "none is not a command");
        git_in(&root, &["checkout", "-q", "fleet/no-check"]);

        let (check, land) = land_one_off(dir.path(), &ctx, &mut store, &root);
        assert_eq!(check.status, StepStatus::Failed, "no check: {check:?}");
        assert_eq!(land.status, StepStatus::Failed, "no check: {land:?}");

        let (check, land) = land_one_off(dir.path(), &ctx, &mut store, &root);
        assert_eq!(check.status, StepStatus::NotApplicable, "{check:?}");
        assert_eq!(land.status, StepStatus::NotApplicable, "{land:?}");
    }

    fn close_run(store: &mut Store, run: &Run) {
        store
            .immediate(|tx| {
                runs::close(
                    tx,
                    &run.run_id,
                    horch_core::taskledger::model::RunStatus::Done,
                )
            })
            .unwrap();
    }

    #[test]
    fn a_solo_run_takes_its_names_from_the_title_of_its_first_task() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let run = one_off(&ctx, &mut store, "Fix the quota refresh");
        assert_eq!(run.slug, "solo-fix-the-quota-refresh");
        assert_eq!(
            run.run_branch.as_deref(),
            Some("fleet/fix-the-quota-refresh")
        );
        assert_eq!(run.workspace_id.as_deref(), Some(HC_WORKSPACE));
        let second = one_off(&ctx, &mut store, "Bump a dep");
        assert_eq!(second.run_id, run.run_id);
    }

    #[test]
    fn no_branch_or_folder_of_a_solo_run_holds_the_workspace_id() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let title = format!("Close {HC_WORKSPACE} now");
        let run = one_off(&ctx, &mut store, &title);
        assert_eq!(run.slug, "solo-close-now");
        let worker = claimed_one_off(&mut store, &run);
        let task = new_worktree(&mut store, &worker, "close-now", None, false).unwrap();
        let scratch = new_worktree(&mut store, &worker, "probe", None, true).unwrap();
        assert_eq!(task.branch, "fleet/close-now-T1-close-now");
        assert_eq!(scratch.branch, "fleet-scratch-solo-close-now-probe");
        let branches = git_in(&root, &["branch", "--format=%(refname)"]);
        assert_eq!(branches.lines().count(), 4, "{branches}");
        for name in [&branches, &task.path, &scratch.path] {
            assert!(!name.contains(HC_WORKSPACE), "{name}");
        }
    }

    #[test]
    fn a_task_joins_the_active_solo_run_of_its_workspace_under_any_slug() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        for (workspace, slug) in [("w7", "solo-w7"), (HC_WORKSPACE, "solo-spffff")] {
            let (ctx, mut store) = task_world(dir.path(), &root, Some(workspace));
            let legacy = NewRun {
                slug: slug.into(),
                workspace_id: Some(workspace.into()),
                ..Default::default()
            };
            let legacy = store
                .immediate(|tx| runs::create(tx, &root, &legacy))
                .unwrap();
            let run = one_off(&ctx, &mut store, "Fix a typo");
            assert_eq!((run.run_id, run.slug.as_str()), (legacy.run_id, slug));
        }
    }

    #[test]
    fn a_legacy_run_branch_never_blocks_its_own_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (_, mut store) = task_world(dir.path(), &root, Some(HC_WORKSPACE));
        let branch = format!("fleet/solo-{HC_WORKSPACE}");
        git_in(&root, &["branch", &branch]);
        let legacy = NewRun {
            slug: format!("solo-{HC_WORKSPACE}"),
            workspace_id: Some(HC_WORKSPACE.into()),
            run_branch: Some(branch.clone()),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, &root, &legacy))
            .unwrap();
        store
            .immediate(|tx| {
                let new = NewTask::work("t", "tickets/t.md", "opus");
                tasks::add(tx, &run, &new, Actor::Orchestrator)
            })
            .unwrap();
        let worker = claimed_one_off(&mut store, &run);
        new_worktree(&mut store, &worker, "probe", None, true).unwrap();
        let task = new_worktree(&mut store, &worker, "fix", Some(&branch), false).unwrap();
        let again = new_worktree(&mut store, &worker, HC_WORKSPACE, None, false).unwrap();
        assert_eq!(again.worktree_id, task.worktree_id);
    }

    #[test]
    fn a_solo_run_name_collision_numbers_the_slug_and_the_branch_together() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let names = |run: &Run| (run.slug.clone(), run.run_branch.clone().unwrap());
        let pair = |s: &str, b: &str| (s.to_string(), b.to_string());

        let first = one_off(&ctx, &mut store, "Fix it");
        close_run(&mut store, &first);
        git_in(&root, &["branch", "-q", "-D", "fleet/fix-it"]);
        let closed = one_off(&ctx, &mut store, "Fix it");
        assert_eq!(names(&closed), pair("solo-fix-it-2", "fleet/fix-it-2"));

        close_run(&mut store, &closed);
        git_in(&root, &["branch", "fleet/fix-it-3"]);
        git_in(
            &root,
            &["update-ref", "refs/remotes/upstream/fleet/fix-it-4", "HEAD"],
        );
        let third = one_off(&ctx, &mut store, "Fix it");
        assert_eq!(names(&third), pair("solo-fix-it-5", "fleet/fix-it-5"));
    }

    #[test]
    fn a_title_without_ascii_letters_or_digits_names_the_run_by_date() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let before = horch_core::clock::now().format("%Y-%m-%d").to_string();
        let run = one_off(&ctx, &mut store, "修复");
        let after = horch_core::clock::now().format("%Y-%m-%d").to_string();
        let name = run.slug.strip_prefix("solo-one-off-").unwrap();
        assert!(name == before || name == after, "{name}");
        assert_eq!(run.run_branch, Some(format!("fleet/one-off-{name}")));
    }

    #[test]
    fn slug_cuts_at_a_word_boundary() {
        for (title, want) in [
            (
                "Name each branch from its work, never from a workspace id",
                "name-each-branch-from-its-work-never",
            ),
            ("Fix the quota refresh", "fix-the-quota-refresh"),
            (&"a".repeat(45), &"a".repeat(40)),
            (&format!("{} b", "a".repeat(45)), &"a".repeat(40)),
            (
                &format!("{} b", "a".repeat(38)),
                &format!("{}-b", "a".repeat(38)),
            ),
            (&format!("{} b", "a".repeat(39)), &"a".repeat(39)),
            ("  --Hello,  World!", "hello-world"),
            ("修复", ""),
        ] {
            assert_eq!(super::slug(title), want, "{title}");
        }
    }
}
