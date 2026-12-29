use anyhow::{Context, Result};
use horch_core::execution::lifecycle::{
    self, ClaimLine, DoneRequest, DoneSteps, ReportStatus, ReportTarget,
};
use horch_core::execution::records::{EVENT_REPORT_FAILED, EVENT_REPORT_QUEUED};
use horch_core::execution::store::ExecutionStore;
use horch_core::harness::launch;
use horch_core::messaging::delivery;
use horch_core::messaging::mail::Mail;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::messaging::post::{self, CourierFailure, EventBy, Line, Queued, Sender};
use horch_core::runtime::process::spawn_detached;
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::skills::catalog::marketplace::GitError;
use horch_core::vcs::git::GitCli;
use horch_core::vcs::git::GitClient;
use horch_core::vcs::landing::Landing;
use horch_core::workspace::arrange;
use horch_core::workspace::PaneHost;

use super::{require_env, warn_long, worker_var};
use crate::cmd::{taskledger, worktree};
use crate::output;

pub fn done(ctx: &RuntimeContext, summary: &str, unlanded: Option<&str>) -> Result<()> {
    warn_long("done", summary);
    if taskledger::is_ledger_worker(ctx) {
        let store = horch_core::taskledger::open(ctx)?;
        return taskledger::done_cmd(ctx, store, summary, unlanded);
    }
    done_then(ctx, None, summary, unlanded, &|| end_taskless_row(ctx))
}

fn end_taskless_row(ctx: &RuntimeContext) {
    use horch_core::taskledger::{model::WorkerStatus, workers};
    let Some(wid) = taskledger::worker_id_opt(ctx) else {
        return;
    };
    let ended =
        horch_core::taskledger::open(ctx).and_then(|s| match workers::find(s.conn(), &wid)? {
            Some(w) if w.task_id.is_none() => {
                workers::end(s.conn(), &wid, WorkerStatus::Done, "done", None).map(|_| ())
            }
            _ => Ok(()),
        });
    if let Err(e) = ended {
        eprintln!("horch done: the task ledger did not end worker {wid}: {e:#}");
    }
}

pub fn done_then(
    ctx: &RuntimeContext,
    task: Option<&str>,
    summary: &str,
    unlanded: Option<&str>,
    after_mark_done: &dyn Fn(),
) -> Result<()> {
    let record_id = require_env("HORCH_RECORD_ID", worker_var(ctx, |w| &w.record_id))?;
    let role = require_env("HORCH_ROLE", worker_var(ctx, |w| &w.role))?;
    let pane_env = require_env(
        "HERDR_PANE_ID",
        ctx.herdr.pane.as_ref().map(|p| p.to_string()),
    )
    .context("horch done must run inside a herdr pane")?;
    let workspace = ctx.herdr.workspace.as_ref().map(|w| w.to_string());
    let budget = delivery::start_push_budget(delivery::done_push_budget(&ctx.settings.faults));
    if budget.is_some() {
        eprintln!("{CLOSING}");
    }

    let herdr = match workspace.as_deref() {
        Some(ws) => PaneHost::for_workspace(ctx, ws),
        None => PaneHost::of(ctx),
    };
    let steps = CliDone {
        ctx,
        task,
        outgoing: std::cell::RefCell::new(None),
        after_mark_done,
        backend: herdr.backend(),
        pane_env: &pane_env,
        unsettled: std::cell::RefCell::new(None),
        closes_later: std::cell::Cell::new(false),
    };
    let closed = lifecycle::done(
        &herdr,
        &steps,
        &DoneRequest {
            record_id: &record_id,
            role: &role,
            pane: &pane_env,
            workspace: workspace.as_deref(),
            summary,
            report_to: report_target(ctx, workspace.as_deref(), &record_id),
            unlanded,
        },
    );
    if steps.closes_later.get() {
        output::println(&format!(
            "The summary is recorded. This pane closes in {} s. End your turn now.",
            CLOSE_DELAY.as_secs()
        ));
        return closed;
    }
    steps.settle_now();
    if closed.is_ok() {
        finish_prime(ctx, &pane_env);
    }
    closed
}

fn finish_prime(ctx: &RuntimeContext, pane_env: &str) {
    horch_core::harness::prime::finish_pane(
        &ctx.paths.state_root,
        &ctx.bins.harness.prime,
        pane_env,
    );
}

const CLOSE_DELAY: std::time::Duration = std::time::Duration::from_secs(2);

pub fn close_pane(ctx: &RuntimeContext, pane: &str) -> Result<()> {
    std::io::copy(&mut std::io::stdin(), &mut std::io::sink())?;
    std::thread::sleep(CLOSE_DELAY);
    let host = PaneHost::of(ctx);
    let closed = host.pane_close(pane).or_else(|e| {
        if host.pane_get(pane).is_err() && host.server_reachable() {
            Ok(())
        } else {
            Err(e)
        }
    });
    if let Some(workspace) = &ctx.herdr.workspace {
        arrange::settle_after_close(ctx, workspace.as_str());
    }
    let pane_env = ctx.herdr.pane.as_ref().map_or(pane, |p| p.as_str());
    match (&closed, taskledger::worker_id_opt(ctx)) {
        (Ok(()), _) => finish_prime(ctx, pane_env),
        (Err(_), Some(id)) => horch_core::taskledger::supervisor::closed_own_pane(
            &ctx.paths.ledger_db,
            &id,
            pane,
            &closed,
        )?,
        (Err(_), None) => {}
    }
    closed
}

fn report_target(ctx: &RuntimeContext, workspace: Option<&str>, record_id: &str) -> ReportTarget {
    let record = ExecutionStore::open_in(ctx).and_then(|store| store.get(record_id));
    workspace
        .zip(record.ok())
        .and_then(|(w, r)| Mailbox::in_context(ctx, w).recorded_brief(&r).ok())
        .map_or(ReportTarget::Orchestrator, |b| b.report_to)
}

fn outside_repo(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        let git_not_found = cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|source| source.kind() == std::io::ErrorKind::NotFound);
        let not_work_tree = matches!(
            cause.downcast_ref::<GitError>(),
            Some(GitError::Failed { args, status: 128, .. })
                if args == &["rev-parse", "--show-toplevel"]
        );
        git_not_found || not_work_tree
    })
}

pub const CLOSING: &str = "closing: reporting to the orchestrator";

struct CliDone<'a> {
    ctx: &'a RuntimeContext,
    task: Option<&'a str>,
    outgoing: std::cell::RefCell<Option<Queued<'a>>>,
    after_mark_done: &'a dyn Fn(),
    backend: Backend,
    pane_env: &'a str,
    unsettled: std::cell::RefCell<Option<String>>,
    closes_later: std::cell::Cell<bool>,
}

impl CliDone<'_> {
    fn settle_now(&self) {
        if let Some(workspace) = self.unsettled.take() {
            arrange::settle_after_close(self.ctx, &workspace);
        }
    }

    fn start_close(&self, pane: &str) -> Result<()> {
        let exe = self
            .ctx
            .bins
            .current_exe
            .clone()
            .context("the horch binary path is unknown")?;
        let pane_key = match self.backend {
            Backend::Herdr => "HERDR_PANE_ID",
            Backend::Hc => "HC_TERMINAL_ID",
        };
        let workspace = self.unsettled.borrow().clone();
        let worker_id = taskledger::worker_id_opt(self.ctx);
        let mut cmd = std::process::Command::new(&exe);
        cmd.args(["close-pane", pane])
            .env("HORCH_STATE_DIR", &self.ctx.paths.state_root)
            .env("HORCH_BACKEND", self.backend.as_str())
            .env(pane_key, self.pane_env)
            .envs(workspace.map(|w| ("HORCH_WORKSPACE_ID", w)))
            .envs(worker_id.map(|id| ("HORCH_WORKER_ID", id)))
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        let child =
            spawn_detached(&mut cmd).with_context(|| format!("starting {}", exe.display()))?;
        std::mem::forget(child);
        Ok(())
    }

    fn scan_unregistered(&self, dir: &std::path::Path) -> Result<Vec<String>> {
        Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        )
        .with_recorded_worktrees(worktree::recorded_worktrees(self.ctx)?)
        .unregistered(dir)
        .map(|scan| {
            worktree::note_skipped("done", &scan.skipped);
            scan.entries
                .into_iter()
                .map(|entry| {
                    format!(
                        "{} branch {} ahead {} dirty {}",
                        entry.path.display(),
                        entry.branch.as_deref().unwrap_or("detached"),
                        entry.ahead,
                        entry.dirty
                    )
                })
                .collect()
        })
    }

    fn drop_role_mail(&self, workspace: &str, role: &str) {
        let mail = Mail::to_role(&self.ctx.paths.state_root, workspace, role);
        if let Err(error) = mail.ack_all() {
            eprintln!("horch: acknowledging the mail of {role} failed: {error:#}");
        }
    }
}

impl DoneSteps for CliDone<'_> {
    fn open_claims(&self, record_id: &str) -> Result<Vec<ClaimLine>> {
        let landing = Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        );
        landing.reopen_landed_for_record(record_id)?;
        if !landing.record_has_open_claims(record_id)? {
            return Ok(Vec::new());
        }
        let dir = self.ctx.paths.project()?;
        landing
            .open_claims_for_record(&dir, record_id)?
            .into_iter()
            .map(|claim| claim_line(self.ctx, &landing, claim))
            .collect()
    }

    fn mark_unlanded(&self, record_id: &str, reason: &str) -> Result<Vec<ClaimLine>> {
        let landing = Landing::new(
            self.ctx.bins.harness.git.clone(),
            self.ctx.paths.state_root.clone(),
        );
        if !landing.record_has_open_claims(record_id)? {
            return Ok(Vec::new());
        }
        let dir = self.ctx.paths.project()?;
        let claims = landing.open_claims_for_record(&dir, record_id)?;
        claims
            .into_iter()
            .map(|claim| {
                let line = claim_line(self.ctx, &landing, claim.clone())?;
                landing.mark_unlanded(&dir, &claim.id, reason)?;
                Ok(line)
            })
            .collect()
    }

    fn unregistered(&self) -> Result<Vec<String>> {
        let dir = self.ctx.paths.project()?;
        let git = GitCli::new(self.ctx.bins.harness.git.clone());
        let Err(error) = git.toplevel(&dir) else {
            return self.scan_unregistered(&dir);
        };
        if outside_repo(&error) {
            Ok(Vec::new())
        } else {
            Err(error)
        }
    }

    fn task(&self) -> Option<&str> {
        self.task
    }

    fn mark_done(&self, record_id: &str, summary: &str) -> Result<()> {
        ExecutionStore::open_in(self.ctx)?.finish(record_id, summary)
    }

    fn recorded(&self, record_id: &str) -> Result<bool> {
        ExecutionStore::open_in(self.ctx)?.finish_recorded(record_id)
    }

    fn report_failed(&self, record_id: &str, error: &str) {
        let noted = ExecutionStore::open_in(self.ctx)
            .and_then(|l| l.append(record_id, EVENT_REPORT_FAILED, error));
        if let Err(e) = noted {
            eprintln!("horch done: could not record the failed report ({e:#})");
        }
    }

    fn report_queued(&self, record_id: &str, error: &str) {
        let noted = ExecutionStore::open_in(self.ctx)
            .and_then(|ledger| ledger.append(record_id, EVENT_REPORT_QUEUED, error));
        if let Err(event_error) = noted {
            eprintln!("horch done: could not record the queued report ({event_error:#})");
        }
    }

    fn queue_report(&self, line: &str) -> Result<()> {
        let line = Line {
            from: Sender::of(self.ctx),
            to: "orchestrator",
            text: line,
            event: EventBy::Post,
        };
        let queued = post::queue(self.ctx, &line, CourierFailure::TakeBack)?;
        *self.outgoing.borrow_mut() = Some(queued);
        Ok(())
    }

    fn after_mark_done(&self) {
        (self.after_mark_done)();
    }

    fn push_report(&self) -> ReportStatus {
        match self.outgoing.borrow_mut().take().map(Queued::push) {
            None | Some(Ok(ReportStatus::Delivered)) => ReportStatus::Delivered,
            Some(Ok(queued @ ReportStatus::Queued(_))) => queued,
            Some(Err(error)) => ReportStatus::Queued(format!("{error:#}")),
        }
    }

    fn unregister(&self, workspace: &str, role: &str) {
        Mailbox::in_context(self.ctx, workspace).unregister(role);
        self.drop_role_mail(workspace, role);
    }

    fn try_unregister(&self, workspace: &str, role: &str) -> Result<()> {
        Mailbox::in_context(self.ctx, workspace).try_unregister(role)?;
        self.drop_role_mail(workspace, role);
        Ok(())
    }

    fn settle(&self, workspace: &str) {
        *self.unsettled.borrow_mut() = Some(workspace.to_string());
    }

    fn closes_later(&self, pane: &str) -> bool {
        match self.start_close(pane) {
            Ok(()) => self.closes_later.set(true),
            Err(e) => {
                eprintln!("horch done: closing the pane now ({e:#})");
                self.settle_now();
            }
        }
        self.closes_later.get()
    }

    fn record_session(&self, workspace: &str, role: &str, record_id: &str) -> Result<()> {
        launch::discover_now(
            self.ctx,
            &Mailbox::in_context(self.ctx, workspace),
            role,
            record_id,
        )
    }

    fn close_failed(&self, pane: &str, error: &anyhow::Error) {
        let Some(wid) = taskledger::worker_id_opt(self.ctx) else {
            return;
        };
        let failed = Err(anyhow::anyhow!("{error:#}"));
        let noted = horch_core::taskledger::supervisor::closed_own_pane(
            &self.ctx.paths.ledger_db,
            &wid,
            pane,
            &failed,
        );
        if let Err(e) = noted {
            eprintln!("horch done: the task ledger did not record the failed close ({e:#})");
        }
    }
}

fn claim_line(
    ctx: &RuntimeContext,
    landing: &Landing,
    claim: horch_core::vcs::landing::Claim,
) -> Result<ClaimLine> {
    let status = landing.status(&claim)?;
    let git = GitCli::new(ctx.bins.harness.git.clone());
    let sha = git
        .rev_parse(&ctx.paths.project()?, &claim.branch)?
        .or(claim.landed_commit)
        .unwrap_or_else(|| "unknown".into());
    Ok(ClaimLine {
        branch: claim.branch,
        short_sha: sha.chars().take(7).collect(),
        ahead: status.ahead,
        base: claim.base,
        path: claim.path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mut_02_horch_done_reports_to_the_target_of_the_brief_of_its_spawn() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv::new(tmp.path()).with(
            "HORCH_STATE_DIR",
            tmp.path().join("state").to_str().unwrap(),
        ))
        .unwrap();
        let target = || report_target(&ctx, Some("w1"), "r1");
        assert_eq!(target(), ReportTarget::Orchestrator, "no record");
        let mut brief: horch_core::messaging::brief::Brief =
            serde_json::from_value(serde_json::json!({
                "role": "sonnet-1",
                "teammate": "sonnet",
                "agent": "claude",
                "model": "sonnet",
                "record_id": "r1",
                "session_id": "",
                "resume": false,
                "project_dir": "/p",
                "report_to": "none",
            }))
            .unwrap();
        let mailbox = Mailbox::in_context(&ctx, "w1");
        let digest = mailbox.write_brief(&brief).unwrap();
        ExecutionStore::open_in(&ctx)
            .unwrap()
            .start(horch_core::execution::legacy::Record {
                record_id: "r1".into(),
                role: "sonnet-1".into(),
                brief: Some(digest),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(target(), ReportTarget::None, "report_to none");
        brief.task = "a later text".into();
        mailbox.write_brief(&brief).unwrap();
        assert_eq!(target(), ReportTarget::Orchestrator, "another brief");
    }

    #[test]
    fn a_failed_close_of_a_ledger_worker_is_recorded_for_its_supervisor() {
        use horch_core::runtime::MapEnv;
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::{self, NewWorker};
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let mut store = horch_core::taskledger::Store::open(&db).unwrap();
        let wid = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    dir.path(),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id,
                        persona: "agy".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let rows = || -> i64 {
            store
                .conn()
                .query_row(
                    "SELECT COUNT(*) FROM stops WHERE requested_by = 'self'
                     AND target = 'pane' AND result = 'error' AND reason LIKE '%unreachable%'",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let close_failed = |worker: Option<&str>| {
            let mut env = MapEnv::new(dir.path())
                .with("HOME", &dir.path().to_string_lossy())
                .with("HORCH_LEDGER_DB", &db.to_string_lossy());
            if let Some(id) = worker {
                env = env.with("HORCH_WORKER_ID", id);
            }
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let steps = CliDone {
                ctx: &ctx,
                task: None,
                outgoing: std::cell::RefCell::new(None),
                after_mark_done: &|| {},
                backend: Backend::Herdr,
                pane_env: "p1",
                unsettled: std::cell::RefCell::new(None),
                closes_later: std::cell::Cell::new(false),
            };
            steps.close_failed("p1", &anyhow::anyhow!("herdr is unreachable"));
        };
        close_failed(None);
        assert_eq!(rows(), 0);
        close_failed(Some(&wid));
        assert_eq!(rows(), 1);
    }

    fn failed(status: i32, args: &[&str]) -> anyhow::Error {
        GitError::Failed {
            args: args.iter().map(|a| a.to_string()).collect(),
            status,
            stderr: String::new(),
        }
        .into()
    }

    #[test]
    fn outside_repo_means_no_git_or_no_work_tree() {
        let toplevel = ["rev-parse", "--show-toplevel"];
        assert!(outside_repo(&failed(128, &toplevel)));
        assert!(!outside_repo(&failed(1, &toplevel)));
        assert!(!outside_repo(&failed(128, &["status"])));
        let missing = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(outside_repo(&missing.context("running git")));
        let denied = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(!outside_repo(&denied));
    }
}
