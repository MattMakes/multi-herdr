use std::path::Path;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Args, Subcommand};
use horch_core::digest;
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::evidence::{self, NewRunFile};
use horch_core::taskledger::finish;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{
    MergeOutcome, RunFileKind, RunStatus, StepName, VerifyProfile, WorkerKind, WorkerStatus,
};
use horch_core::taskledger::orchestrator::{self, By};
use horch_core::taskledger::run_merge;
use horch_core::taskledger::run_state;
use horch_core::taskledger::runs::{self, NewRun, Run};
use horch_core::taskledger::sql_words::word;
use horch_core::taskledger::status;
use horch_core::taskledger::workers::{self, NewWorker};
use horch_core::taskledger::{self, worktree_ops, Store};
use horch_core::workspace::paneshell::shell_word;

use super::finish_cmd::{stop_holders, tools, Stopper};
use super::{json, project_root, HerdrPanes, RunArg};
use crate::cmd::recipes::verify_setting;
use crate::cmd::sessionscmd;
use crate::cmd::taskledger_claim::{self, run_to_change};
use crate::output;

#[derive(Subcommand)]
pub enum RunCommand {
    /// Create a run and its run branch (from the main branch).
    New(NewRunArgs),
    /// Close the run when its work is done. Refuses while the run is not
    /// settled, without a passing gate on the run-branch tip, or while the
    /// run PR is neither merged nor declined.
    Close {
        #[command(flatten)]
        run: RunArg,
        /// Cancel every open task with this reason, then close the run as
        /// abandoned.
        #[arg(long, value_name = "REASON")]
        abandon: Option<String>,
        /// Close without a merged PR, and record why.
        #[arg(long, value_name = "REASON", conflicts_with = "abandon")]
        pr_declined: Option<String>,
    },
    /// Run the run check on the run-branch tip and record the result.
    /// `run close` needs a passing gate on the current tip.
    Gate {
        #[command(flatten)]
        run: RunArg,
        /// The check command; default the run's check (`run new --check`).
        #[arg(long)]
        check: Option<String>,
    },
    /// Merge the run PR when auto-merge is on for the run and all 6 merge
    /// conditions hold: run gate, CI, PR, questions, held tasks and review
    /// findings. Records every attempt. WARNING: a merge to main with a
    /// CHANGELOG.md line publishes a release.
    Merge {
        #[command(flatten)]
        run: RunArg,
        /// Check and record the 6 conditions, and do not merge.
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
    /// Take a run whose orchestrator is gone, for the orchestrator of this
    /// pane. Refuses while that orchestrator runs. Sends 1 digest of the
    /// notices that nobody read.
    Claim {
        /// The run: an id or a slug.
        run: String,
        /// The operator knows that the old orchestrator is gone, and horch
        /// cannot tell. Use it only after the operator says so. It never
        /// takes a run from an orchestrator that runs.
        #[arg(long)]
        operator_says_gone: bool,
    },
    /// Every notice that the run wrote for its orchestrator, oldest first.
    Notices {
        /// The run: an id or a slug. Default: the 1 active run of this project.
        run: Option<String>,
        /// Only the notices from this time on (RFC 3339, UTC).
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Every run of this project.
    List {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct NewRunArgs {
    slug: String,
    /// The title of the run's pull request: a fragment that names the
    /// change. Default: the title of the first task that lands.
    #[arg(long)]
    title: Option<String>,
    /// The branch tasks land on; default `fleet/<slug>`.
    #[arg(long)]
    branch: Option<String>,
    /// The main branch the run branch starts from and the PR targets;
    /// default the branch checked out in the project.
    #[arg(long)]
    base: Option<String>,
    /// The remote the run branch is pushed to; default `origin` when it
    /// exists.
    #[arg(long)]
    remote: Option<String>,
    /// Keep the run local: no push and no PR, even when `origin` exists.
    /// The `pr` finish step is dropped from the profile.
    #[arg(long, conflicts_with = "remote")]
    no_push: bool,
    /// The finish steps, comma-separated. Overrides `--verify`.
    #[arg(long, value_delimiter = ',')]
    steps: Vec<String>,
    /// The verification profile, which picks the finish steps: `full`,
    /// `light` or `minimal`. Default: `HORCH_VERIFY` (set by `horch fleet
    /// --verify`), else `light`.
    #[arg(long, value_name = "PROFILE", conflicts_with = "steps")]
    verify: Option<VerifyProfile>,
    #[arg(long, hide = true)]
    check_every: Option<i64>,
    #[arg(long, hide = true)]
    stall_rounds: Option<i64>,
    #[arg(long, hide = true)]
    heartbeat_every: Option<i64>,
    #[arg(long, hide = true)]
    heartbeat_stale: Option<i64>,
    #[arg(long, hide = true)]
    timer_tolerance: Option<i64>,
    /// Attempts at 1 task before horch holds it and asks the operator
    /// (default 3).
    #[arg(long)]
    max_attempts: Option<i64>,
    /// The run's default check command: the check of each task that names
    /// none. A task with no check, and no `**Check:** none` in its ticket,
    /// does not land.
    #[arg(long, value_name = "CMD")]
    check: Option<String>,
}

pub(super) fn run_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    command: RunCommand,
) -> Result<ExitCode> {
    let root = project_root(ctx)?;
    match command {
        RunCommand::Close {
            run,
            abandon,
            pr_declined,
        } => {
            let r = run_to_change(ctx, store, &run)?;
            let herdr = HerdrPanes::new(ctx);
            let s = Stopper::real(&herdr);
            close_run_cmd(&tools(ctx), store, &r, abandon.as_deref(), pr_declined, &s)
        }
        RunCommand::Gate { run, check } => {
            let r = run_to_change(ctx, store, &run)?;
            gate_cmd(&tools(ctx), store, &r, check.as_deref())
        }
        RunCommand::Merge {
            run,
            dry_run,
            json: as_json,
        } => {
            let r = run_to_change(ctx, store, &run)?;
            merge_cmd(ctx, store, &r, dry_run, as_json)
        }
        RunCommand::Claim {
            run,
            operator_says_gone,
        } => {
            let by = if operator_says_gone {
                By::Operator
            } else {
                By::Command
            };
            taskledger_claim::claim_cmd(ctx, store, run, by)
        }
        RunCommand::Notices {
            run,
            since,
            json: as_json,
        } => taskledger_claim::notices_cmd(ctx, store, run, since.as_deref(), as_json),
        RunCommand::List { json: as_json } => list_runs(store, &root, as_json),
        RunCommand::New(args) => new_run_cmd(ctx, store, &root, args),
    }
}

fn close_run_cmd(
    t: &finish::Tools,
    store: &mut Store,
    r: &Run,
    abandon: Option<&str>,
    pr_declined: Option<String>,
    s: &Stopper,
) -> Result<ExitCode> {
    if r.status != RunStatus::Active.as_str() {
        remove_gate_folder(t, store, r);
    }
    let settled = status::unsettled(store.conn(), &r.run_id)?.is_empty();
    let guards = match abandon {
        None if settled => Some(close_guards(t, r, pr_declined)?),
        _ => None,
    };
    let closed = store.immediate(|tx| {
        let closed = match &guards {
            Some(guards) => runs::close_run_with(tx, r, None, guards)?,
            None => runs::close_run(tx, r, abandon)?,
        };
        if closed.parked.is_empty() {
            run_state::close_open(tx, &r.run_id, &horch_core::clock::now_stamp())?;
        }
        Ok(closed)
    })?;
    for note in &closed.notes {
        output::println(note);
    }
    for (task, _) in &closed.cancelled {
        output::println(&format!("{task} cancelled."));
    }
    let holders: Vec<String> = closed
        .cancelled
        .iter()
        .filter_map(|(_, w)| w.clone())
        .collect();
    let why = format!("run abandoned: {}", abandon.unwrap_or_default());
    stop_holders(store, &holders, &why, s)?;
    if !closed.parked.is_empty() {
        bail!(
            "{}. The open tasks are cancelled; the run stays active",
            runs::parked_message(r, &closed.parked)
        );
    }
    remove_gate_folder(t, store, r);
    if let Err(e) = keep_decisions(store.conn(), &t.evidence_root, r) {
        eprintln!(
            "horch ledger: warning: run {} has no copy of its decisions file: {e:#}",
            r.slug
        );
    }
    output::println(&format!("Run {} closed as {}.", r.slug, closed.status));
    Ok(ExitCode::SUCCESS)
}

fn remove_gate_folder(t: &finish::Tools, store: &mut Store, r: &Run) {
    if let Err(why) = worktree_ops::remove_gate_folder(store, &t.git, r) {
        output::println(&format!(
            "NOTE: the gate folder {} stays: {why:#}. Remove the cause, then run horch ledger run close --run {} again.",
            runs::gate_dir(r).display(),
            r.run_id
        ));
    }
}

fn keep_decisions(conn: &rusqlite::Connection, evidence_root: &Path, r: &Run) -> Result<()> {
    let source = Path::new(&r.project_root)
        .join("ai_docs/plans")
        .join(&r.slug)
        .join("decisions.md");
    if !source.exists() {
        return Ok(());
    }
    let bytes = std::fs::read(&source).with_context(|| format!("reading {}", source.display()))?;
    let sha256 = digest::sha256_bytes(&bytes).hex();
    let kind = RunFileKind::Decisions;
    let recorded: Option<String> = taskledger::store::optional(conn.query_row(
        "SELECT sha256 FROM run_files WHERE run_id = ?1 AND kind = ?2
         ORDER BY rowid DESC LIMIT 1",
        [r.run_id.as_str(), kind.as_str()],
        |row| row.get(0),
    ))?;
    if recorded == Some(sha256) {
        return Ok(());
    }
    let relative = Path::new(&format!("run-{}", r.run_id)).join("decisions.md");
    let copy = evidence::archive_file(evidence_root, &relative, &source)?;
    evidence::record_run_file(
        conn,
        &NewRunFile {
            run_id: &r.run_id,
            task_id: None,
            worker_id: None,
            kind,
            original_path: &source,
            evidence_path: Some(&copy.path),
            sha256: &copy.sha256,
        },
    )?;
    Ok(())
}

fn close_guards(
    t: &finish::Tools,
    r: &Run,
    pr_declined: Option<String>,
) -> Result<runs::CloseGuards> {
    let root = Path::new(&r.project_root);
    let tip = match &r.run_branch {
        Some(b) => Some(t.git.rev(root, b)?),
        None => None,
    };
    let pr = finish::pr::pr_check(&t.gh, &t.git, r)?;
    Ok(runs::CloseGuards {
        tip,
        pr,
        pr_declined: pr_declined.filter(|p| !p.trim().is_empty()),
    })
}

fn gate_cmd(
    t: &finish::Tools,
    store: &mut Store,
    r: &Run,
    check: Option<&str>,
) -> Result<ExitCode> {
    let command = match check.filter(|c| !c.trim().is_empty()) {
        Some(c) => c.to_string(),
        None => finish::default_check(store.conn(), &r.run_id)?.with_context(|| {
            format!(
                "run {} has no check. Pass --check '<cmd>', or create the run with horch ledger run new <slug> --check '<cmd>'.{}",
                r.slug,
                stack_check_hint(Path::new(&r.project_root))
                    .map(|h| format!(" {h}"))
                    .unwrap_or_default()
            )
        })?,
    };
    let log_dir = t.evidence_root.join("gates").join(&r.run_id);
    output::println(&format!(
        "Run gate: running `{command}` on the tip of {} in {}.",
        r.run_branch.as_deref().unwrap_or("-"),
        runs::gate_dir(r).display()
    ));
    let ran = runs::run_gate(&t.git, &t.shell, r, &command, &log_dir)?;
    let gate = store.immediate(|tx| runs::record_gate(tx, &ran))?;
    let log = gate.log_path.as_deref().unwrap_or("(no log)");
    if gate.passed() {
        output::println(&format!("Run gate passed on {}. Log: {log}.", gate.tip_sha));
        return Ok(ExitCode::SUCCESS);
    }
    output::println(&format!(
        "Run gate failed on {}: exit {}. Read {log}.",
        gate.tip_sha,
        gate.exit_code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "none".into())
    ));
    Ok(ExitCode::FAILURE)
}

fn merge_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    r: &Run,
    dry_run: bool,
    as_json: bool,
) -> Result<ExitCode> {
    let attempt =
        run_merge::verify_and_merge(store, &tools(ctx), &ctx.paths.state_root, r, dry_run)?;
    let succeeded = matches!(
        attempt.outcome,
        MergeOutcome::Merged | MergeOutcome::DryRunReady
    );
    if as_json {
        json(&attempt)?;
    } else if succeeded {
        output::println(&attempt.summary());
    } else {
        eprintln!("horch ledger: {}", attempt.summary());
    }
    Ok(if succeeded {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn list_runs(store: &Store, root: &Path, as_json: bool) -> Result<ExitCode> {
    let all = runs::of_project(store.conn(), root)?;
    if as_json {
        json(&all)?;
        return Ok(ExitCode::SUCCESS);
    }
    if all.is_empty() {
        output::println("No runs.");
    }
    for r in &all {
        output::println(&format!(
            "{} {} {} -> {} ({})",
            r.slug,
            r.status,
            r.run_branch.as_deref().unwrap_or("-"),
            r.base_branch.as_deref().unwrap_or("-"),
            r.run_id
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn new_run_cmd(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    a: NewRunArgs,
) -> Result<ExitCode> {
    let verify = ctx.settings.verify.as_deref();
    let steps = local_steps(run_steps(&a.steps, a.verify, verify)?, &a)?;
    let git = Git::new(&ctx.bins.harness.git);
    let is_repo = git.main_root(root).is_some();
    let (run_branch, base, remote) = default_branches(&git, root, is_repo, &a)?;
    runs::refuse_opaque_id(&a.slug)?;
    runs::refuse_opaque_id(&run_branch)?;
    let merge_method = operator_merge_method(ctx, remote.as_deref())?;
    let workspace_id = sessionscmd::caller_workspace(ctx);
    let probe = NewRun {
        slug: a.slug.clone(),
        workspace_id: workspace_id.clone(),
        ..Default::default()
    };
    runs::refuse_a_2nd_workspace_run(store.conn(), root, &probe)?;
    let base_commit = if is_repo {
        run_branches(&git, root, &run_branch, base.as_deref(), remote.as_deref())?;
        Some(git.rev(root, &run_branch)?)
    } else {
        None
    };
    let new = NewRun {
        base_commit,
        slug: a.slug.clone(),
        title: a.title.clone(),
        workspace_id,
        base_branch: base,
        run_branch: is_repo.then_some(run_branch),
        remote,
        finish_steps: steps,
        thresholds: runs::Thresholds {
            check_every_s: a.check_every,
            stall_rounds: a.stall_rounds,
            heartbeat_every_s: a.heartbeat_every,
            heartbeat_stale_s: a.heartbeat_stale,
            timer_tolerance_s: a.timer_tolerance,
            max_attempts: a.max_attempts,
        },
        auto_merge: merge_method.is_some(),
        merge_method,
    };
    let check = a.check.as_deref().filter(|c| !c.trim().is_empty());
    let r = insert_run(ctx, store, root, &new, check)?;
    report_created(&r);
    if check.is_none() {
        if let Some(hint) = stack_check_hint(root) {
            output::println(&format!("NOTE: run {} has no check. {hint}", r.slug));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn operator_merge_method(ctx: &RuntimeContext, remote: Option<&str>) -> Result<Option<String>> {
    if !ctx.settings.auto_merge || remote.is_none() {
        return Ok(None);
    }
    let method = ctx.settings.merge_method.as_deref();
    let method = method.unwrap_or(run_merge::DEFAULT_METHOD);
    run_merge::method_flag(method)?;
    Ok(Some(method.to_string()))
}

fn run_steps(
    steps: &[String],
    verify: Option<VerifyProfile>,
    env: Option<&str>,
) -> Result<Vec<StepName>> {
    let steps = parse_steps(steps)?;
    if !steps.is_empty() {
        return Ok(steps);
    }
    let profile = match verify {
        Some(profile) => profile,
        None => verify_setting(env)?.unwrap_or(VerifyProfile::DEFAULT),
    };
    Ok(profile.steps())
}

fn parse_steps(steps: &[String]) -> Result<Vec<StepName>> {
    steps
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| StepName::parse(s))
        .collect()
}

fn local_steps(steps: Vec<StepName>, a: &NewRunArgs) -> Result<Vec<StepName>> {
    if !a.no_push {
        return Ok(steps);
    }
    if parse_steps(&a.steps)?.contains(&StepName::Pr) {
        bail!("a --no-push run opens no PR, so --steps cannot name pr. Remove pr from --steps");
    }
    Ok(steps.into_iter().filter(|s| *s != StepName::Pr).collect())
}

fn default_branches(
    git: &Git,
    root: &Path,
    is_repo: bool,
    a: &NewRunArgs,
) -> Result<(String, Option<String>, Option<String>)> {
    let run_branch = (a.branch.clone()).unwrap_or_else(|| format!("fleet/{}", a.slug));
    let base = (a.base.clone()).or_else(|| is_repo.then(|| git.current_branch(root)).flatten());
    if let Some(x) = a.remote.as_deref().filter(|x| !git.has_remote(root, x)) {
        bail!(
            "--remote {x} is not a configured git remote of {}. --remote takes a remote name, not a path or a URL. Add the remote with git remote add <name> <url>, then pass --remote <name>",
            root.display()
        );
    }
    let remote = match a.no_push {
        true => None,
        false => (a.remote.clone())
            .or_else(|| (is_repo && git.has_remote(root, "origin")).then(|| "origin".to_string())),
    };
    Ok((run_branch, base, remote))
}

fn stack_check_hint(root: &Path) -> Option<String> {
    horch_core::roster::suggested_check(root)
        .map(|c| format!("The stack check for this project is: --check '{c}'"))
}

pub(super) fn report_created(r: &Run) {
    let profile = r
        .steps()
        .ok()
        .and_then(|s| VerifyProfile::of_steps(&s))
        .map(|p| format!(" (verify: {p})"))
        .unwrap_or_default();
    output::println(&format!(
        "Run {} created ({}). Run branch: {}. Finish steps: {}{profile}.",
        r.slug,
        r.run_id,
        r.run_branch.as_deref().unwrap_or("(no git repository)"),
        r.finish_steps.join(", ")
    ));
    output::println(&reviews_line(r));
    if r.workspace_id.is_none() {
        eprintln!(
            "horch ledger: warning: run {slug} has no workspace, because this command ran outside a herdr pane. Its wakes wait until an orchestrator takes it. Run horch ledger run claim {word} in the orchestrator pane.",
            slug = r.slug,
            word = shell_word(&r.slug)
        );
    }
}

fn reviews_line(r: &Run) -> String {
    let sweeps: Vec<&str> = r
        .finish_steps
        .iter()
        .map(String::as_str)
        .filter(|step| step.ends_with("-sweep"))
        .collect();
    let sweeps = match sweeps.is_empty() {
        true => "none".to_string(),
        false => sweeps.join(", "),
    };
    let code_review = match r.reviews_code() {
        true => "**Review:** in a ticket sets its code-sweep rounds.",
        false => "No code review: the run has no code-sweep step, so a ticket with **Review:** light or full gets none. --verify full adds it.",
    };
    format!("Reviews: {sweeps}. {code_review}")
}

pub(super) fn run_branches(
    git: &Git,
    root: &Path,
    run_branch: &str,
    base: Option<&str>,
    remote: Option<&str>,
) -> Result<()> {
    let Some(base) = base else {
        bail!("the project has no branch checked out; name the main branch with --base");
    };
    if !git.branch_exists(root, run_branch) {
        git.run(root, &["branch", run_branch, base])?;
        eprintln!("horch ledger: created run branch {run_branch} from {base}.");
    } else if !git.is_ancestor(root, base, run_branch) {
        bail!(
            "branch {run_branch} exists and lacks commits of {base}. Delete it \
             (git branch -D {}) or name another with --branch",
            shell_word(run_branch)
        );
    }
    if let Some(remote) = remote {
        let out = git.try_network(root, &["push", "--set-upstream", remote, run_branch])?;
        if !out.ok {
            eprintln!(
                "horch ledger: warning: could not push {run_branch} to {remote}: {}",
                out.stderr
            );
        }
    }
    Ok(())
}

pub(super) fn insert_run(
    ctx: &RuntimeContext,
    store: &mut Store,
    root: &Path,
    new: &NewRun,
    check: Option<&str>,
) -> Result<Run> {
    let pane = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string());
    let own = own_orchestrator_harness(ctx);
    let workspace = new.workspace_id.as_deref();
    let holder = workspace
        .map(|ws| taskledger_claim::own_holder(ctx, ws))
        .transpose()?
        .flatten();
    store.immediate(|tx| {
        runs::refuse_a_2nd_workspace_run(tx, root, new)?;
        let r = runs::create(tx, root, new)?;
        if let Some(check) = check {
            finish::set_default_check(tx, &r.run_id, check)?;
        }
        if let Some(id) = workspace
            .map(|ws| orchestrator::bind_unassigned_worker(tx, &r, ws, ctx.herdr.backend))
            .transpose()?
            .flatten()
        {
            runs::set_orchestrator(tx, &r.run_id, &id)?;
            return runs::get(tx, &r.run_id);
        }
        let (harness, model) = match &own {
            Some(own) => own.clone(),
            None => workspace_orchestrator_harness(tx, new.workspace_id.as_deref())?,
        };
        let id = workers::insert(
            tx,
            &NewWorker {
                run_id: r.run_id.clone(),
                kind: Some(WorkerKind::Orchestrator),
                persona: "orchestrator".into(),
                role: Some("orchestrator".into()),
                harness,
                model,
                workspace_id: new.workspace_id.clone(),
                pane_id: pane.clone(),
                backend: ctx.herdr.backend,
                ..Default::default()
            },
        )?;
        tx.execute(
            &format!(
                "UPDATE workers SET status = {working}, started_at = spawned_at,
                    agent_pid = ?2, agent_started = ?3
                 WHERE worker_id = ?1",
                working = word(WorkerStatus::Working)
            ),
            rusqlite::params![
                id,
                holder.map(|h| h.pid as i64),
                holder.and_then(|h| h.started).map(|s| s as i64)
            ],
        )?;
        runs::set_orchestrator(tx, &r.run_id, &id)?;
        runs::get(tx, &r.run_id)
    })
}

type HarnessModel = (Option<String>, Option<String>);

fn own_orchestrator_harness(ctx: &RuntimeContext) -> Option<HarnessModel> {
    let id = ctx.worker.as_ref()?.record_id.as_deref()?;
    let record = horch_core::execution::store::ExecutionStore::open_in(ctx)
        .ok()?
        .get(id)
        .ok()?;
    let nonempty = |s: &str| (!s.is_empty()).then(|| s.to_string());
    (record.is_orchestrator() && !record.agent.is_empty())
        .then(|| (nonempty(&record.agent), nonempty(&record.model)))
}

fn workspace_orchestrator_harness(
    tx: &rusqlite::Connection,
    workspace: Option<&str>,
) -> Result<HarnessModel> {
    let Some(workspace) = workspace else {
        return Ok((None, None));
    };
    let row = taskledger::store::optional(tx.query_row(
        "SELECT harness, model FROM workers
         WHERE kind = 'orchestrator' AND workspace_id = ?1 AND harness IS NOT NULL
         ORDER BY spawned_at DESC, rowid DESC LIMIT 1",
        [workspace],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    Ok(row.unwrap_or((None, None)))
}

#[cfg(test)]
pub(super) const CLAIMS: &[&str] = &["run claim", "run close", "run gate", "run merge"];

#[cfg(test)]
pub(super) const WRITES_WITHOUT_A_CLAIM: &[&str] = &["run new"];

#[cfg(test)]
pub(super) const READS: &[&str] = &["run list", "run notices"];

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::taskledger::finish;
    use horch_core::taskledger::git::Git;
    use horch_core::taskledger::runs::{self, NewRun, Run};
    use horch_core::taskledger::tasks;
    use horch_core::taskledger::workers;
    use horch_core::taskledger::Store;

    use super::tools;
    use crate::cmd::taskledger::task_cmd;
    use crate::cmd::taskledger::tests::{
        git_in, git_project, no_stops, orchestrator_with_worker_id, project, requeues, running,
        stopper, task_args, task_world, term_to_both, FakeProcs, HC_WORKSPACE,
    };

    #[test]
    fn run_new_binds_the_existing_orchestrator_worker() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, worker_id) = orchestrator_with_worker_id(dir.path());
        let new = NewRun {
            slug: "r1".into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };

        let run = super::insert_run(&ctx, &mut store, dir.path(), &new, None).unwrap();

        let row = workers::get(store.conn(), &worker_id).unwrap();
        assert_eq!(
            run.orchestrator_worker_id.as_deref(),
            Some(worker_id.as_str())
        );
        assert_eq!(row.run_id.as_deref(), Some(run.run_id.as_str()));
        assert_eq!(row.session_id.as_deref(), Some("mint-1"));
    }

    #[test]
    fn trf_45_run_new_writes_the_orchestrator_harness() {
        use horch_core::execution::legacy::{LedgerRecordV1, KIND_ORCHESTRATOR};
        use horch_core::execution::store::ExecutionStore;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let env = |record: Option<&str>| {
            let mut env = MapEnv::new(&root)
                .with("HOME", &dir.path().to_string_lossy())
                .with(
                    "HORCH_STATE_DIR",
                    &dir.path().join("state").to_string_lossy(),
                )
                .with("HORCH_LEDGER_DB", &db.to_string_lossy())
                .with("HORCH_PROJECT_DIR", &root.to_string_lossy());
            if let Some(id) = record {
                env = env.with("HORCH_RECORD_ID", id);
            }
            RuntimeContext::from_env(&env).unwrap()
        };
        let ctx = env(Some("orch-1"));
        ExecutionStore::open_in(&ctx)
            .unwrap()
            .update(|records| {
                records.push(LedgerRecordV1 {
                    record_id: "orch-1".into(),
                    agent: "codex".into(),
                    model: "gpt-6.2-sol".into(),
                    role: "orchestrator".into(),
                    kind: KIND_ORCHESTRATOR.into(),
                    ..LedgerRecordV1::default()
                });
                Ok(())
            })
            .unwrap();
        let mut store = Store::open(&db).unwrap();
        let run = |store: &mut Store, ctx: &RuntimeContext, slug: &str| {
            let new = NewRun {
                slug: slug.into(),
                workspace_id: Some("w1".into()),
                ..Default::default()
            };
            let r = super::insert_run(ctx, store, &root, &new, None).unwrap();
            let id = r.orchestrator_worker_id.unwrap();
            let w = workers::get(store.conn(), &id).unwrap();
            store
                .conn()
                .execute(
                    "UPDATE runs SET status = 'done' WHERE run_id = ?1",
                    [&r.run_id],
                )
                .unwrap();
            (w.harness, w.model)
        };
        let own = (Some("codex".to_string()), Some("gpt-6.2-sol".to_string()));
        assert_eq!(run(&mut store, &ctx, "a"), own);
        assert_eq!(run(&mut store, &env(None), "b"), own);
    }

    #[test]
    fn run_steps_prefer_steps_then_flag_then_env_then_light() {
        use super::run_steps;
        use horch_core::taskledger::model::{StepName, VerifyProfile};
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            run_steps(&words(&["check"]), None, Some("full")).unwrap(),
            vec![StepName::Check]
        );
        assert_eq!(
            run_steps(&[], Some(VerifyProfile::Minimal), Some("full")).unwrap(),
            VerifyProfile::Minimal.steps()
        );
        assert_eq!(
            run_steps(&[], None, Some("full")).unwrap(),
            VerifyProfile::Full.steps()
        );
        assert_eq!(
            run_steps(&[], None, Some(" ")).unwrap(),
            VerifyProfile::Light.steps()
        );
        assert_eq!(
            run_steps(&[], None, None).unwrap(),
            VerifyProfile::Light.steps()
        );
        let err = run_steps(&[], None, Some("strict")).unwrap_err();
        assert!(
            format!("{err:#}").contains("HORCH_VERIFY='strict'"),
            "{err:#}"
        );
    }

    #[test]
    fn trf_16_run_new_check_sets_the_run_default_check() {
        use clap::Parser;
        #[derive(Parser)]
        struct Cli {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let ctx = RuntimeContext::from_env(
            &MapEnv::new(dir.path()).with("HOME", &dir.path().to_string_lossy()),
        )
        .unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        for (slug, check, want) in [
            ("r1", Some("cargo test"), Some("cargo test")),
            ("r2", Some(" "), None),
            ("r3", None, None),
        ] {
            let mut argv = vec!["run-new", slug];
            if let Some(c) = check {
                argv.extend(["--check", c]);
            }
            let a = Cli::try_parse_from(argv).unwrap().a;
            assert_eq!(
                super::new_run_cmd(&ctx, &mut store, &root, a).unwrap(),
                ExitCode::SUCCESS
            );
            let run = runs::of_project(store.conn(), &root)
                .unwrap()
                .into_iter()
                .find(|r| r.slug == slug)
                .unwrap();
            let got =
                horch_core::taskledger::finish::default_check(store.conn(), &run.run_id).unwrap();
            assert_eq!(got.as_deref(), want, "{slug}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_command_to_delete_a_run_branch_quotes_the_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let branch = "a$(b)`c`d'e";
        git_in(root, &["init", "-q", "-b", "main"]);
        git_in(root, &["commit", "-q", "--allow-empty", "-m", "1"]);
        git_in(root, &["branch", branch]);
        git_in(root, &["commit", "-q", "--allow-empty", "-m", "2"]);
        let refused = super::run_branches(&Git::new("git"), root, branch, Some("main"), None);
        let refused = refused.unwrap_err().to_string();
        let command = "(git branch -D 'a$(b)`c`d'\\''e')";
        assert!(refused.contains(command), "{refused}");
    }

    #[test]
    fn grs_14_stack_check_hint_names_the_rust_check_in_a_cargo_project() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(super::stack_check_hint(dir.path()), None);
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        let hint = super::stack_check_hint(dir.path()).unwrap();
        assert!(
            hint.contains("--check 'cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings'"),
            "{hint}"
        );
    }

    fn gated_world(dir: &Path, state: &str) -> (finish::Tools, Store, Run) {
        let root = dir.join("repo");
        std::fs::create_dir(&root).unwrap();
        git_in(&root, &["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a"), "a").unwrap();
        git_in(&root, &["add", "a"]);
        git_in(&root, &["commit", "-qm", "a"]);
        git_in(&root, &["checkout", "-q", "-b", "fleet/r1"]);
        std::fs::write(root.join("b"), "b").unwrap();
        git_in(&root, &["add", "b"]);
        git_in(&root, &["commit", "-qm", "b"]);
        git_in(&root, &["checkout", "-q", "main"]);
        let gh = dir.join("gh");
        std::fs::write(
            &gh,
            format!("#!/bin/sh\necho \"$*\" >> \"$0.args\"\necho '{{\"state\":\"{state}\"}}'\n"),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let _ = std::process::Command::new(&gh).output();
        let ctx = RuntimeContext::from_env(&MapEnv::new(dir).with("HOME", &dir.to_string_lossy()))
            .unwrap();
        let mut t = tools(&ctx);
        t.git = Git::new("git");
        t.gh = gh;
        t.evidence_root = dir.join("evidence");
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let run = store
            .immediate(|tx| {
                let r = runs::create(
                    tx,
                    &root,
                    &NewRun {
                        slug: "r1".into(),
                        base_branch: Some("main".into()),
                        run_branch: Some("fleet/r1".into()),
                        remote: Some("origin".into()),
                        ..Default::default()
                    },
                )?;
                runs::set_pr(tx, &r.run_id, 7, "https://example.invalid/pull/7")?;
                runs::get(tx, &r.run_id)
            })
            .unwrap();
        (t, store, run)
    }

    fn status_of(store: &Store, run: &Run) -> String {
        runs::get(store.conn(), &run.run_id).unwrap().status
    }

    #[test]
    fn trf_19_run_gate_command_records_a_gate_and_exits_by_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "MERGED");
        let err = super::gate_cmd(&t, &mut store, &run, None).unwrap_err();
        assert!(err.to_string().contains("has no check"), "{err}");
        finish::set_default_check(store.conn(), &run.run_id, "test -f b").unwrap();
        let code = super::gate_cmd(&t, &mut store, &run, None).unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        let code = super::gate_cmd(&t, &mut store, &run, Some("exit 4")).unwrap();
        assert_eq!(code, ExitCode::FAILURE);
        let rows: String = store
            .conn()
            .query_row(
                "SELECT group_concat(command || '=' || exit_code, ';') FROM
                    (SELECT command, exit_code FROM run_gates ORDER BY gate_id)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, "test -f b=0;exit 4=4");
    }

    #[test]
    fn trf_20_run_close_asks_gh_and_refuses_an_open_pr() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "OPEN");
        let err = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap_err();
        assert!(err.to_string().contains("no gate on its tip"), "{err}");
        assert_eq!(
            super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap(),
            ExitCode::SUCCESS
        );
        let err = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap_err();
        assert!(
            err.to_string().contains("PR #7 is open, not merged"),
            "{err}"
        );
        let args = std::fs::read_to_string(dir.path().join("gh.args")).unwrap();
        assert!(args.contains("pr view 7 --json state"), "{args}");
        assert_eq!(status_of(&store, &run), "active");

        let code = super::close_run_cmd(
            &t,
            &mut store,
            &run,
            None,
            Some("not wanted".into()),
            &no_stops(),
        );
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        assert_eq!(status_of(&store, &run), "done");
    }

    #[test]
    fn trf_20_run_close_passes_with_a_merged_pr_and_without_gh() {
        let dir = tempfile::tempdir().unwrap();
        let (t, mut store, run) = gated_world(dir.path(), "MERGED");
        assert_eq!(
            super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(
            super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(status_of(&store, &run), "done");

        let dir = tempfile::tempdir().unwrap();
        let (mut t, mut store, run) = gated_world(dir.path(), "OPEN");
        t.gh = dir.path().join("no-such-gh");
        assert_eq!(
            super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap(),
            ExitCode::SUCCESS
        );
        let pr = finish::pr::pr_check(&t.gh, &t.git, &run).unwrap();
        assert!(
            matches!(&pr, runs::PrCheck::NotApplicable(w) if w.contains("gh is not installed")),
            "{pr:?}"
        );
        assert_eq!(
            super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops()).unwrap(),
            ExitCode::SUCCESS
        );
        assert_eq!(status_of(&store, &run), "done");
    }

    fn settled_run_with_a_gate_folder(dir: &Path) -> (finish::Tools, Store, Run, PathBuf) {
        let (t, mut store, run) = gated_world(dir, "MERGED");
        let gated = super::gate_cmd(&t, &mut store, &run, Some("true")).unwrap();
        assert_eq!(gated, ExitCode::SUCCESS);
        let folder = runs::gate_dir(&run);
        assert!(folder.join("b").is_file());
        (t, store, run, folder)
    }

    #[cfg(unix)]
    fn git_whose_removal_first(dir: &Path, does: &str) -> Git {
        let bin = dir.join("git-stand-in");
        let script = format!(
            "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\n\
             case \" $* \" in *' worktree remove '*) {does} ;; esac\nexec git \"$@\"\n"
        );
        let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
        assert!(warm.status.success());
        Git::new(bin)
    }

    #[cfg(unix)]
    fn write_once_it_exists(asked: &Path, ledger: &Path) -> anyhow::Result<()> {
        let end = Instant::now() + Duration::from_secs(60);
        while !asked.exists() {
            anyhow::ensure!(Instant::now() < end, "horch never removed the gate folder");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut other = Store::open(ledger)?;
        other.wait_for_lock(Duration::from_secs(1))?;
        other.immediate(|_| Ok(()))
    }

    #[cfg(unix)]
    #[test]
    fn another_writer_does_not_wait_while_a_run_close_removes_its_gate_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (mut t, mut store, run, folder) = settled_run_with_a_gate_folder(dir.path());
        let (asked, go) = (dir.path().join("asked"), dir.path().join("go"));
        let waits = format!(
            ": > '{}'; n=0; while [ ! -e '{}' ] && [ $n -lt 6000 ]; do sleep 0.01; n=$((n+1)); done",
            asked.display(),
            go.display()
        );
        t.git = git_whose_removal_first(dir.path(), &waits);
        let ledger = store.path().to_path_buf();
        let written = std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let written = write_once_it_exists(&asked, &ledger);
                std::fs::write(&go, "").unwrap();
                written
            });
            let code = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops());
            assert_eq!(code.unwrap(), ExitCode::SUCCESS);
            writer.join().unwrap()
        });
        written.unwrap();
        assert!(!folder.exists());
        assert_eq!(status_of(&store, &run), "done");
    }

    #[cfg(unix)]
    #[test]
    fn a_second_run_close_removes_the_gate_folder_that_the_first_one_left() {
        let dir = tempfile::tempdir().unwrap();
        let (mut t, mut store, run, folder) = settled_run_with_a_gate_folder(dir.path());
        t.git = git_whose_removal_first(dir.path(), "echo 'not today' >&2; exit 1");
        let code = super::close_run_cmd(&t, &mut store, &run, None, None, &no_stops());
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        assert!(folder.exists());

        t.git = Git::new("git");
        let closed = runs::get(store.conn(), &run.run_id).unwrap();
        let again = super::close_run_cmd(&t, &mut store, &closed, None, None, &no_stops());
        let refused = again.unwrap_err().to_string();
        assert_eq!(refused, "run r1 is already done");
        assert!(!folder.exists());
    }

    #[test]
    fn trf_36_run_close_abandon_signals_the_recorded_pids() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, run, c) = running(dir.path());
        let procs = FakeProcs::default();
        let code = super::close_run_cmd(
            &tools(&ctx),
            &mut store,
            &run,
            Some("gave up"),
            None,
            &stopper(&procs),
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        assert_eq!(*procs.sent.borrow(), term_to_both());
        assert_eq!(status_of(&store, &run), "abandoned");
        assert_eq!(
            tasks::get(store.conn(), &c.task.task_id).unwrap().status,
            "cancelled"
        );
        assert_eq!(requeues(&store), 0);
    }

    fn new_run_args(slug: &str) -> super::NewRunArgs {
        #[derive(clap::Parser)]
        struct P {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        <P as clap::Parser>::parse_from(["run-new", slug]).a
    }

    #[test]
    fn trf_34_run_new_refuses_a_2nd_active_run_in_a_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        assert_eq!(
            super::new_run_cmd(&ctx, &mut store, &root, new_run_args("plan")).unwrap(),
            ExitCode::SUCCESS
        );
        let err = super::new_run_cmd(&ctx, &mut store, &root, new_run_args("next"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("active run plan"), "{err}");
        assert!(err.contains("horch ledger run close --run plan"), "{err}");
        assert!(err.contains("another workspace"), "{err}");
        let slugs: Vec<String> = runs::of_project(store.conn(), &root)
            .unwrap()
            .into_iter()
            .map(|r| r.slug)
            .collect();
        assert_eq!(slugs, ["plan"]);
        let (other, mut store) = task_world(dir.path(), &root, Some("w8"));
        assert_eq!(
            super::new_run_cmd(&other, &mut store, &root, new_run_args("next")).unwrap(),
            ExitCode::SUCCESS
        );
    }

    fn parsed_run_args(argv: &[&str]) -> Result<super::NewRunArgs, clap::Error> {
        #[derive(clap::Parser)]
        struct P {
            #[command(flatten)]
            a: super::NewRunArgs,
        }
        <P as clap::Parser>::try_parse_from(argv).map(|p| p.a)
    }

    fn repo_with_origin(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = git_project(dir);
        let bare = dir.join("origin.git");
        git_in(dir, &["init", "-q", "--bare", bare.to_str().unwrap()]);
        git_in(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        (root, bare)
    }

    fn new_run_in(dir: &Path, root: &Path, ws: &str, argv: &[&str]) -> anyhow::Result<Run> {
        let (ctx, mut store) = task_world(dir, root, Some(ws));
        let mut full = vec!["run-new"];
        full.extend_from_slice(argv);
        let args = parsed_run_args(&full).unwrap();
        assert_eq!(
            super::new_run_cmd(&ctx, &mut store, root, args)?,
            ExitCode::SUCCESS
        );
        Ok(runs::of_project(store.conn(), root)?
            .into_iter()
            .find(|r| r.slug == argv[0])
            .unwrap())
    }

    #[test]
    fn fu_a08_no_push_stores_no_remote_drops_pr_and_pushes_nothing() {
        use horch_core::taskledger::model::{StepName, VerifyProfile};
        let dir = tempfile::tempdir().unwrap();
        let (root, bare) = repo_with_origin(dir.path());
        for (n, p) in ["full", "light", "minimal"].into_iter().enumerate() {
            let slug = format!("local-{p}");
            let ws = format!("w{n}");
            let run =
                new_run_in(dir.path(), &root, &ws, &[&slug, "--no-push", "--verify", p]).unwrap();
            assert_eq!(run.remote, None, "{p}");
            let want: Vec<StepName> = p
                .parse::<VerifyProfile>()
                .unwrap()
                .steps()
                .into_iter()
                .filter(|s| *s != StepName::Pr)
                .collect();
            assert_eq!(run.steps().unwrap(), want, "{p}");
        }
        assert_eq!(git_in(&bare, &["for-each-ref"]), "");
    }

    #[test]
    fn fu_a08_no_push_conflicts_with_remote_and_refuses_pr_in_steps() {
        let err = parsed_run_args(&["run-new", "r", "--no-push", "--remote", "origin"])
            .err()
            .unwrap();
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        let dir = tempfile::tempdir().unwrap();
        let (root, _bare) = repo_with_origin(dir.path());
        let err = new_run_in(
            dir.path(),
            &root,
            "w1",
            &["r", "--no-push", "--steps", "check,land,pr"],
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("--no-push"), "{err}");
        assert!(err.contains("pr"), "{err}");
        assert!(
            runs::of_project(task_world(dir.path(), &root, None).1.conn(), &root)
                .unwrap()
                .is_empty()
        );
        let run = new_run_in(
            dir.path(),
            &root,
            "w1",
            &["r", "--no-push", "--steps", "check,land"],
        )
        .unwrap();
        assert_eq!(run.finish_steps, ["check", "land"]);
    }

    #[test]
    fn fu_a09_run_new_refuses_a_remote_that_is_not_configured() {
        let dir = tempfile::tempdir().unwrap();
        let (root, bare) = repo_with_origin(dir.path());
        for (n, x) in [
            bare.to_str().unwrap(),
            "https://example.com/x.git",
            "upstream",
        ]
        .into_iter()
        .enumerate()
        {
            let err = new_run_in(dir.path(), &root, &format!("w{n}"), &["r", "--remote", x])
                .unwrap_err()
                .to_string();
            assert!(err.contains("git remote add <name> <url>"), "{x}: {err}");
            assert!(err.contains(x), "{x}: {err}");
        }
        let run = new_run_in(dir.path(), &root, "w9", &["r", "--remote", "origin"]).unwrap();
        assert_eq!(run.remote.as_deref(), Some("origin"));
    }

    #[test]
    fn trf_34_run_new_ignores_solo_and_workspaceless_runs() {
        let dir = tempfile::tempdir().unwrap();
        let root = project(dir.path(), false);
        let (outside, mut store) = task_world(dir.path(), &root, None);
        for slug in ["loose", "loose2"] {
            let code = super::new_run_cmd(&outside, &mut store, &root, new_run_args(slug));
            assert_eq!(code.unwrap(), ExitCode::SUCCESS, "{slug}");
        }
        let (ctx, mut store) = task_world(dir.path(), &root, Some("w7"));
        let code = task_cmd(&ctx, &mut store, task_args("t", None, None));
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        let code = super::new_run_cmd(&ctx, &mut store, &root, new_run_args("plan"));
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        let code = task_cmd(&ctx, &mut store, task_args("t2", None, None));
        assert_eq!(code.unwrap(), ExitCode::SUCCESS);
        assert_eq!(runs::of_project(store.conn(), &root).unwrap().len(), 4);
    }

    #[test]
    fn run_new_refuses_an_opaque_id_in_the_slug_or_the_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        let mut branch = new_run_args("plan");
        branch.branch = Some("fleet/x-0123456789AB".into());
        let slug = format!("fix-{HC_WORKSPACE}");
        for (args, part) in [
            (new_run_args(&slug), &HC_WORKSPACE[2..]),
            (branch, "0123456789AB"),
        ] {
            let err = super::new_run_cmd(&ctx, &mut store, &root, args).unwrap_err();
            let err = format!("{err:#}");
            assert!(err.contains(&format!("'{part}'")), "{err}");
            assert!(err.contains("says what the work is"), "{err}");
        }
        assert!(runs::of_project(store.conn(), &root).unwrap().is_empty());
        assert_eq!(
            git_in(&root, &["branch", "--format=%(refname)"]),
            "refs/heads/main"
        );
        for readable in ["fix-0123456789a", "abcdefabcdef", "r-123456-789abc"] {
            let code = super::new_run_cmd(&ctx, &mut store, &root, new_run_args(readable));
            assert_eq!(code.unwrap(), ExitCode::SUCCESS, "{readable}");
        }
    }

    fn created_text(store: &Store, run: &Run) -> String {
        store
            .conn()
            .query_row(
                "SELECT text FROM events WHERE run_id = ?1 AND kind = ?2",
                [
                    &run.run_id,
                    horch_core::taskledger::model::EventKind::RunCreated.as_str(),
                ],
                |r| r.get(0),
            )
            .unwrap()
    }

    #[test]
    fn run_new_records_the_commit_of_a_new_or_an_existing_run_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = git_project(dir.path());
        let (ctx, mut store) = task_world(dir.path(), &root, None);
        git_in(&root, &["branch", "fleet/had"]);
        git_in(&root, &["checkout", "-q", "fleet/had"]);
        std::fs::write(root.join("had.txt"), "had").unwrap();
        git_in(&root, &["add", "had.txt"]);
        git_in(&root, &["commit", "-qm", "had"]);
        let had = git_in(&root, &["rev-parse", "fleet/had"]);
        git_in(&root, &["checkout", "-q", "main"]);
        let main = git_in(&root, &["rev-parse", "main"]);
        let mut existing = new_run_args("had");
        existing.branch = Some("fleet/had".into());
        for (args, commit) in [(new_run_args("fresh"), main), (existing, had)] {
            let slug = args.slug.clone();
            let code = super::new_run_cmd(&ctx, &mut store, &root, args);
            assert_eq!(code.unwrap(), ExitCode::SUCCESS, "{slug}");
            let run = runs::resolve(store.conn(), &root, Some(&slug), None)
                .unwrap()
                .0;
            let text = created_text(&store, &run);
            assert!(text.ends_with(&format!("Base commit: {commit}.")), "{text}");
        }
    }
}
