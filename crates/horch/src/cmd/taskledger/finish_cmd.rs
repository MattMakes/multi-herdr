use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use horch_core::harness::pane_check::PaneCheck;
use horch_core::hooks::Host;
use horch_core::messaging::broker::Broker;
use horch_core::messaging::delivery;
use horch_core::messaging::message::MAX_INLINE;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::finish::hooks::{before_done, LedgerHooks};
use horch_core::taskledger::finish::{self, codesweep};
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::StopRequester;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::stop;
use horch_core::taskledger::tasks;
use horch_core::taskledger::workers;
use horch_core::taskledger::{self, Store};

use super::{json, resolve_run, stop_grace, worker_id, worker_id_opt, HerdrPanes, RunArg};
use crate::cmd::taskledger_claim::run_to_change;
use crate::cmd::{analyser, load_roster_unwarned, messaging, taskledger_wake};
use crate::output;

#[derive(Subcommand)]
pub enum WorktreeCommand {
    /// Create this worker's worktree (or get the task's existing one back).
    New {
        name: String,
        #[arg(long)]
        from: Option<String>,
    },
    /// Create a registered scratch worktree that does not block completion.
    Scratch { name: String },
    /// Abandon a clean registered worktree without losing unique commits.
    Drop {
        name: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        keep_branch: bool,
        #[command(flatten)]
        run: RunArg,
    },
}

pub(super) fn done_exit(
    ctx: &RuntimeContext,
    summary: &str,
    unlanded: Option<&str>,
    outputs: &[PathBuf],
) -> Result<ExitCode> {
    if is_ledger_worker(ctx) {
        warn_long_summary(summary);
        let outputs = outputs
            .iter()
            .map(|path| existing_file(ctx, path, "output"))
            .collect::<Result<Vec<_>>>()?;
        done_with_outputs(ctx, taskledger::open(ctx)?, summary, unlanded, &outputs)?;
    } else if outputs.is_empty() {
        messaging::done(ctx, summary, unlanded)?;
    } else {
        bail!("--output needs a worker that holds a task: it records the file on that task");
    }
    Ok(ExitCode::SUCCESS)
}

pub(super) fn deliver_findings(ctx: &RuntimeContext, store: &Store, counts: &str) -> Result<()> {
    let input = std::io::stdin();
    if input.is_terminal() {
        bail!("--findings reads the findings from stdin. Give them in the command that your ticket states");
    }
    codesweep::deliver(
        store.conn(),
        &evidence_root(ctx),
        &worker_id(ctx)?,
        counts,
        input,
    )
}

fn warn_long_summary(summary: &str) {
    let length = summary.chars().count();
    if length > MAX_INLINE {
        eprintln!(
            "horch ledger done: the summary has {length} characters. Put text over {MAX_INLINE} characters in a file under ai_docs/ and name its path."
        );
    }
}

pub(super) struct Stopper<'a> {
    pub(super) panes: &'a dyn stop::Panes,
    pub(super) procs: &'a dyn stop::Processes,
    pub(super) opts: stop::StopOptions,
}

impl<'a> Stopper<'a> {
    pub(super) fn real(panes: &'a HerdrPanes) -> Stopper<'a> {
        Stopper {
            panes,
            procs: &stop::Os,
            opts: stop::StopOptions {
                grace: stop_grace(&panes.0),
                ..Default::default()
            },
        }
    }
}

pub(super) fn stop_holders(
    store: &mut Store,
    holders: &[String],
    reason: &str,
    s: &Stopper,
) -> Result<()> {
    print_stopped(stop::stop_cancelled(
        store, holders, reason, s.panes, s.procs, &s.opts,
    ))
}

pub(super) fn print_stopped(stops: stop::Stopped) -> Result<()> {
    for (w, r) in stops {
        match r {
            Ok(report) => print_stop(&report, false)?,
            Err(e) => eprintln!(
                "horch ledger: worker {w} was not stopped: {e:#}. Its process may still run: horch ledger stop {w} \"<reason>\"."
            ),
        }
    }
    Ok(())
}

pub(super) fn worktree_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: WorktreeCommand,
) -> Result<ExitCode> {
    let git = Git::new(&ctx.bins.harness.git);
    let rules = ctx.paths.config_root.join("rules");
    match command {
        WorktreeCommand::New { name, from } => {
            let wid = worker_id(ctx)?;
            let from = from.as_deref();
            let wt = taskledger::worktree_ops::create(store, &git, &wid, &name, from, false, None)?;
            taskledger::worktree_ops::sync_rules_mirror(&git, &rules, &wt);
            print_created(&wt.path, &wt.branch, &wt.base);
        }
        WorktreeCommand::Scratch { name } => {
            let wid = worker_id(ctx)?;
            let wt = taskledger::worktree_ops::create(store, &git, &wid, &name, None, true, None)?;
            taskledger::worktree_ops::sync_rules_mirror(&git, &rules, &wt);
            output::println(&format!("path: {}", wt.path));
            output::println(&format!("branch: {}", wt.branch));
            output::println("Scratch worktree: drop it when it is no longer needed; it does not block completion.");
        }
        WorktreeCommand::Drop {
            name,
            reason,
            keep_branch,
            run,
        } => {
            let run = resolve_run(ctx, store, &run)?;
            drop_worktree_cmd(store, &git, &run.run_id, &name, &reason, keep_branch)?
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub(in crate::cmd) fn print_created(path: &str, branch: &str, base: &str) {
    output::println(&format!("path: {path}"));
    output::println(&format!("branch: {branch}"));
    output::println(&format!("base: {base}"));
    output::println(&format!(
        "Work and commit in {path}. When the work is complete, run: horch ledger finish"
    ));
}

fn drop_worktree_cmd(
    store: &mut Store,
    git: &Git,
    run_id: &str,
    name: &str,
    reason: &str,
    keep_branch: bool,
) -> Result<()> {
    let wt =
        taskledger::worktree_ops::drop_worktree(store, git, run_id, name, reason, keep_branch)?;
    output::println(&format!("abandoned: {} ({reason})", wt.path));
    Ok(())
}

pub(super) fn steps_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    task: Option<String>,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let (task_id, worker) = steps_target(ctx, store, task, run)?;
    let steps = finish::steps_of(store.conn(), &task_id, &worker)?;
    if as_json {
        json(&steps)?;
    } else {
        print_steps(&steps);
    }
    Ok(ExitCode::SUCCESS)
}

fn print_steps(steps: &[finish::Step]) {
    for st in steps {
        output::println(&format!(
            "{:<2} {:<17} {:<15} {:<16} {}",
            st.seq,
            st.name,
            st.status,
            st.verdict.as_deref().unwrap_or("-"),
            st.evidence_path.as_deref().unwrap_or("")
        ));
    }
}

fn steps_target(
    ctx: &RuntimeContext,
    store: &Store,
    task: Option<String>,
    run: &RunArg,
) -> Result<(String, String)> {
    if let Some(key) = task {
        return task_attempt(ctx, store, &key, run);
    }
    let wid = worker_id(ctx)?;
    let w = workers::get(store.conn(), &wid)?;
    Ok((w.task_id.context("this worker holds no task")?, wid))
}

fn task_attempt(
    ctx: &RuntimeContext,
    store: &Store,
    key: &str,
    run: &RunArg,
) -> Result<(String, String)> {
    let r = resolve_run(ctx, store, run)?;
    let t = tasks::resolve(store.conn(), &r.run_id, key)?;
    let w = t
        .current_worker_id
        .clone()
        .or_else(|| {
            workers::attempts_at(store.conn(), &t.task_id)
                .ok()
                .and_then(|a| a.last().map(|w| w.worker_id.clone()))
        })
        .context("no attempt at this task yet")?;
    Ok((t.task_id, w))
}

pub(super) fn stop_targets(
    mut targets: Vec<String>,
    reason: Option<String>,
) -> Result<(Vec<String>, String)> {
    let reason = match reason {
        Some(r) => r,
        None if targets.len() > 1 => targets.pop().unwrap_or_default(),
        None => bail!(
            "horch ledger stop needs a worker and a reason: horch ledger stop <worker>... \"<reason>\""
        ),
    };
    Ok((targets, reason))
}

pub(super) fn stop_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    targets: &[String],
    reason: &str,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let ids = targets
        .iter()
        .map(|t| workers::resolve(store.conn(), &r.run_id, t).map(|w| w.worker_id))
        .collect::<Result<Vec<_>>>()?;
    let herdr = HerdrPanes::new(ctx);
    let opts = stop::StopOptions {
        grace: stop_grace(ctx),
        ..Default::default()
    };
    let mut requeued = Vec::new();
    let mut failed = None;
    for id in &ids {
        let stopped = stop::stop_worker(
            store,
            id,
            StopRequester::Orchestrator,
            reason,
            &herdr,
            &stop::Os,
            &opts,
        );
        match stopped {
            Ok(report) => {
                print_stop(&report, as_json)?;
                requeued.extend(report.requeued);
            }
            Err(e) => {
                eprintln!("horch ledger: worker {id} was not stopped: {e:#}");
                failed.get_or_insert(e);
            }
        }
    }
    if !requeued.is_empty() {
        taskledger_wake::nudge_startable(ctx, store, &r);
        eprintln!("horch ledger: {} queued again.", requeued.join(", "));
    }
    failed.map_or(Ok(ExitCode::SUCCESS), Err)
}

pub(super) fn reap_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    worker: &str,
    reason: &str,
    run: &RunArg,
    as_json: bool,
) -> Result<ExitCode> {
    let r = run_to_change(ctx, store, run)?;
    let w = workers::resolve(store.conn(), &r.run_id, worker)?;
    let herdr = HerdrPanes::new(ctx);
    let report = stop::reap(
        store,
        &w.worker_id,
        StopRequester::Orchestrator,
        reason,
        &herdr,
        &stop::Os,
        stop_grace(ctx),
    )?;
    print_stop(&report.stop, as_json)?;
    taskledger_wake::after_reap(ctx, store, &r, &report);
    Ok(ExitCode::SUCCESS)
}

fn print_stop(r: &stop::StopReport, as_json: bool) -> Result<()> {
    if as_json {
        return json(r);
    }
    output::println(&format!(
        "Stopped {}:",
        r.role.as_deref().unwrap_or(&r.worker_id)
    ));
    for s in &r.steps {
        output::println(&format!(
            "  {:<10} {:<8} {:<5} {}",
            s.target,
            s.pid
                .map(|p| p.to_string())
                .or(s.pane_id.clone())
                .unwrap_or_else(|| "-".into()),
            s.signal.as_deref().unwrap_or("-"),
            s.result
        ));
    }
    Ok(())
}

const REVIEWERS: [&str; 5] = [
    "codex-reviewer",
    "architect-reviewer",
    "godot-code-reviewer",
    "rust-reviewer",
    "swift-reviewer",
];

pub(in crate::cmd) fn reviewers_down(ctx: &RuntimeContext) -> Vec<(String, String)> {
    let roster = load_roster_unwarned(ctx, None).ok();
    REVIEWERS
        .into_iter()
        .filter_map(|p| {
            let why = match roster.as_ref().and_then(|r| r.get(p)) {
                None => "not in the roster".to_string(),
                Some(t) => {
                    let bin = t.agent.binary(&ctx.bins.harness)?;
                    let found = if bin.is_absolute() {
                        bin.is_file()
                    } else {
                        horch_core::runtime::process::which(
                            ctx.inherited.path.as_deref(),
                            ctx.inherited.pathext.as_deref(),
                            &bin.to_string_lossy(),
                        )
                        .is_some()
                    };
                    if found {
                        return None;
                    }
                    format!("{} is not installed", bin.display())
                }
            };
            Some((p.to_string(), why))
        })
        .collect()
}

pub fn tools(ctx: &RuntimeContext) -> finish::Tools {
    let mut roots = vec![
        ctx.paths.home.join(".claude").join("plugins"),
        ctx.paths.data_root.clone(),
    ];
    roots.extend(local_marketplaces(&ctx.paths.data_root));
    let evidence_root = evidence_root(ctx);
    finish::Tools {
        git: Git::new(&ctx.bins.harness.git),
        gh: ctx.bins.gh.clone(),
        node: ctx.bins.node.clone(),
        complexity_cli: complexity_cli(ctx, &roots),
        gdcomplexity_cli: ctx.bins.gdcomplexity_cli.clone(),
        code_sweep_dir: code_sweep_dir(ctx, &roots),
        evidence_root,
        shell: PathBuf::from(if cfg!(unix) { "/bin/sh" } else { "sh" }),
        reviewers_down: Vec::new(),
        codex: finish::CodexSandbox {
            bin: ctx.bins.harness.codex.clone(),
            state_root: ctx.paths.state_root.clone(),
            personas: Vec::new(),
            pane: ctx
                .broker_parent
                .as_deref()
                .map(|socket| PaneCheck::of(&ctx.bins.harness.codex, socket)),
        },
        broker: ctx.broker_socket.clone().map(Broker::Socket),
        hooks: None,
    }
}

pub fn tools_with_hooks(ctx: &RuntimeContext) -> finish::Tools {
    let roster = load_roster_unwarned(ctx, None)
        .inspect_err(|e| {
            eprintln!("horch ledger: NOTE: no hook runs, because the roster does not load: {e:#}");
        })
        .ok();
    let tools = tools(ctx);
    let host = Host {
        pane_check: tools.codex.pane.clone(),
        ..Host::from_context(ctx)
    };
    finish::Tools {
        hooks: roster.map(|roster| LedgerHooks { host, roster }),
        ..tools
    }
}

fn is_skill_dir(p: &Path, skill: &str) -> bool {
    p.file_name().is_some_and(|n| n == skill)
        || p.parent()
            .and_then(|d| d.file_name())
            .is_some_and(|n| n == skill)
}

fn code_sweep_dir(ctx: &RuntimeContext, roots: &[PathBuf]) -> Option<PathBuf> {
    ctx.bins.code_sweep_dir.clone().or_else(|| {
        find_dir(roots, |p| {
            is_skill_dir(p, "code-sweep") && p.join("reviewers").is_dir()
        })
    })
}

fn complexity_cli(ctx: &RuntimeContext, roots: &[PathBuf]) -> Option<PathBuf> {
    ctx.bins
        .complexity_cli
        .clone()
        .or_else(|| analyser::shipped_cli(ctx.bins.current_exe.as_deref()))
        .or_else(|| {
            find_dir(roots, |p| {
                is_skill_dir(p, "complexity-sweep") && p.join("code/cli/dist/index.js").is_file()
            })
            .map(|d| d.join("code/cli/dist/index.js"))
        })
}

pub(in crate::cmd) fn evidence_root(ctx: &RuntimeContext) -> PathBuf {
    ctx.paths
        .ledger_db
        .parent()
        .map(|p| p.join("evidence"))
        .unwrap_or_else(|| PathBuf::from("evidence"))
}

pub(in crate::cmd) fn codex_personas(ctx: &RuntimeContext) -> Vec<String> {
    let Ok(roster) = load_roster_unwarned(ctx, None) else {
        return Vec::new();
    };
    roster
        .names()
        .into_iter()
        .filter(|n| {
            roster
                .get(n)
                .is_some_and(|t| t.agent == horch_core::harness::HarnessKind::Codex)
        })
        .map(str::to_string)
        .collect()
}

fn local_marketplaces(data_root: &Path) -> Vec<PathBuf> {
    let lock = horch_core::skills::catalog::marketplace::Store::new(data_root).lock_path();
    let Ok(lock) = horch_core::skills::catalog::marketplace::Lockfile::read(&lock) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = Vec::new();
    for e in &lock.skills {
        let source = Path::new(&e.source);
        if !source.is_absolute() {
            continue;
        }
        if let Some(p) = source
            .ancestors()
            .find(|a| a.file_name().is_some_and(|n| n == "plugins"))
        {
            if !out.iter().any(|o| o == p) {
                out.push(p.to_path_buf());
            }
        }
    }
    out
}

fn find_dir(roots: &[PathBuf], want: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    roots.iter().find_map(|r| walk(r, 0, &want))
}

fn walk(dir: &Path, depth: usize, want: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if depth > 10 {
        return None;
    }
    let subs = sorted_subdirs(dir)?;
    subs.iter()
        .find(|p| want(p))
        .cloned()
        .or_else(|| subs.into_iter().find_map(|p| walk(&p, depth + 1, want)))
}

fn sorted_subdirs(dir: &Path) -> Option<Vec<PathBuf>> {
    let mut subs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n == "node_modules" || n == ".git")
        })
        .collect();
    subs.sort();
    Some(subs)
}

pub fn done_cmd(
    ctx: &RuntimeContext,
    store: Store,
    summary: &str,
    unlanded: Option<&str>,
) -> Result<()> {
    done_with_outputs(ctx, store, summary, unlanded, &[])
}

fn done_with_outputs(
    ctx: &RuntimeContext,
    mut store: Store,
    summary: &str,
    unlanded: Option<&str>,
    outputs: &[PathBuf],
) -> Result<()> {
    let wid = worker_id(ctx)?;
    if unlanded.is_none() {
        for line in before_done(&store, &tools_with_hooks(ctx), &wid)? {
            output::println(&line);
        }
    }
    let in_pane = in_worker_pane(ctx);
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() && in_pane {
        eprintln!("{}", messaging::CLOSING);
    }
    let c = finish::complete_with_outputs(&mut store, &wid, summary, unlanded, outputs)?;
    let run = runs::get(store.conn(), &c.run_id)?;
    let woken = std::cell::Cell::new(c.already);
    let wake = || {
        if woken.replace(true) {
            return;
        }
        wake_after_done(ctx, &store, &run, &c);
    };
    output::println(&done_line(&c));
    if !in_pane {
        wake();
        return Ok(());
    }
    let done = messaging::done_then(ctx, Some(&c.task), summary, unlanded, &wake);
    wake();
    done
}

pub fn handoff_cmd(ctx: &RuntimeContext, mut store: Store, path: &Path) -> Result<()> {
    let wid = worker_id(ctx)?;
    let live = existing_file(ctx, path, "handoff")?;
    let in_pane = in_worker_pane(ctx);
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() && in_pane {
        eprintln!("{}", messaging::CLOSING);
    }
    let out = store.immediate(|tx| tasks::handoff(tx, &wid, &live.to_string_lossy()))?;
    let file = out
        .worker
        .handoff_path
        .as_deref()
        .context("the handoff has no recorded path")?;
    let run = runs::get(store.conn(), &out.task.run_id)?;
    let short = out.task.short();
    output::println(&format!(
        "{short} is handed off. It is queued first with its worktree. The next claim reads {file} first."
    ));
    let woken = std::cell::Cell::new(false);
    let wake = || {
        if !woken.replace(true) {
            taskledger_wake::drain_run(ctx, &store, &run, out.wake_id.as_deref());
        }
    };
    if !in_pane {
        wake();
        return Ok(());
    }
    let summary = format!("I handed off {short}. The handoff file is {file}.");
    let done = messaging::done_then(ctx, None, &summary, None, &wake);
    wake();
    done
}

pub(super) fn existing_file(ctx: &RuntimeContext, path: &Path, what: &str) -> Result<PathBuf> {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        ctx.paths.current_dir()?.join(path)
    };
    if !full.is_file() {
        bail!(
            "the {what} file {} does not exist; write it first",
            full.display()
        );
    }
    Ok(full.canonicalize().unwrap_or(full))
}

fn in_worker_pane(ctx: &RuntimeContext) -> bool {
    ctx.herdr.pane.is_some()
        && ctx
            .worker
            .as_ref()
            .is_some_and(|w| w.record_id.is_some() && w.role.is_some())
}

fn wake_after_done(ctx: &RuntimeContext, store: &Store, run: &Run, c: &finish::Completed) {
    if let Some((parent, Some(role))) = &c.reviews_in_for {
        tell_reviews_in(ctx, store, run, &c.task_id, parent, role);
    }
    if c.unlanded {
        wake_unlanded(ctx, store, run, c);
    }
    taskledger_wake::fix_done(ctx, store, &c.task_id);
    taskledger_wake::after_done(ctx, store, run);
}

fn done_line(c: &finish::Completed) -> String {
    let what = if c.unlanded {
        "parked as UNLANDED"
    } else {
        "done"
    };
    format!("{} {what}.", c.task)
}

fn tell_reviews_in(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    review_task_id: &str,
    parent: &str,
    role: &str,
) {
    if let Err(e) = hold_for_finish(store, review_task_id) {
        eprintln!("horch ledger: could not record the wait of {role}: {e:#}");
    }
    taskledger_wake::reviews_in(ctx, store, run, parent, role);
}

fn wake_unlanded(ctx: &RuntimeContext, store: &Store, run: &Run, c: &finish::Completed) {
    match tasks::dependents(store.conn(), &c.task_id) {
        Ok(waiting) => taskledger_wake::stalled_dependents(ctx, store, run, &c.task, &waiting),
        Err(e) => eprintln!(
            "horch ledger: could not read the tasks that wait on {}: {e:#}",
            c.task
        ),
    }
}

fn hold_for_finish(store: &Store, review_task_id: &str) -> Result<()> {
    let Some(parent) = tasks::get(store.conn(), review_task_id)?.parent_task_id else {
        return Ok(());
    };
    let Some(author) = tasks::get(store.conn(), &parent)?.current_worker_id else {
        return Ok(());
    };
    workers::hold_for_finish(store.conn(), &author)
}

pub fn is_ledger_worker(ctx: &RuntimeContext) -> bool {
    let Some(wid) = worker_id_opt(ctx) else {
        return false;
    };
    taskledger::open(ctx)
        .ok()
        .and_then(|s| workers::find(s.conn(), &wid).ok().flatten())
        .is_some_and(|w| {
            w.task_id.is_some() && (w.status == "done" || w.status().is_ok_and(|s| s.is_live()))
        })
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["reap", "stop"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &[
    "commit",
    "done",
    "finish",
    "handoff",
    "pr-note",
    "rebase-abort",
    "rebase-continue",
    "watch",
    "worktree drop",
    "worktree new",
    "worktree scratch",
];

#[cfg(test)]
pub(super) const READS: &[&str] = &["complexity", "steps"];

#[cfg(test)]
mod tests {
    use horch_core::runtime::{MapEnv, RuntimeContext};

    use crate::cmd::taskledger::tests::{
        claimed_one_off, git_project, new_worktree, one_off, task_world, HC_WORKSPACE,
    };

    #[test]
    fn a_domain_reviewer_without_its_harness_is_down() {
        let dir = tempfile::tempdir().unwrap();
        let env = MapEnv::new(dir.path())
            .with("HOME", &dir.path().to_string_lossy())
            .with("PATH", &dir.path().to_string_lossy())
            .with("HORCH_CLAUDE_BIN", "no-such-claude");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let down: Vec<String> = super::reviewers_down(&ctx)
            .into_iter()
            .map(|(persona, _)| persona)
            .collect();
        for persona in ["godot-code-reviewer", "rust-reviewer", "swift-reviewer"] {
            assert!(down.iter().any(|d| d == persona), "{persona}: {down:?}");
        }
    }

    #[test]
    fn worktree_new_refuses_an_opaque_id_for_task_and_scratch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let run = one_off(&ctx, &mut store, "Fix it");
        let worker = claimed_one_off(&mut store, &run);
        let part = &HC_WORKSPACE[2..];
        for (from, scratch) in [(None, false), (Some("main"), false), (None, true)] {
            let err = new_worktree(&mut store, &worker, HC_WORKSPACE, from, scratch)
                .unwrap_err()
                .to_string();
            assert!(err.contains(&format!("'{part}'")), "{err}");
            assert!(err.contains("says what the work is"), "{err}");
        }
        assert!(!root.join(".worktrees").exists());
    }
}
