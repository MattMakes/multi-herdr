use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use horch_core::ids::WorkspaceId;
use horch_core::messaging::broker::{Broker, Identity, LedgerExecutor};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::messaging::post::{self, EventBy, Line, Sender};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::evidence;
use horch_core::taskledger::finish::{self, check, detach, prnote};
use horch_core::taskledger::model::{OutboxEvent, StopRequester};
use horch_core::taskledger::outbox::Wake;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::stop;
use horch_core::taskledger::tasks;
use horch_core::taskledger::workers;
use horch_core::taskledger::Store;
use horch_core::vcs::outside_root;
use horch_core::workspace::host::sandbox_closes_the_socket;
use horch_core::workspace::PaneHost;

use super::taskledger::{
    codex_personas, evidence_root, exit_of, json, reviewers_down, stop_grace, tools,
    tools_with_hooks, worker_id, HerdrPanes,
};
use crate::output;

const LEDGER_WAIT: Duration = Duration::from_secs(10 * 60);

pub struct How {
    pub as_json: bool,
    pub rereview: bool,
    pub wait: bool,
    pub run_steps: bool,
}

impl How {
    fn is_foreground(&self) -> bool {
        self.as_json || self.wait
    }
}

pub fn finish_cmd(ctx: &RuntimeContext, store: &mut Store, how: How) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let run = run_file(ctx, store, &wid)?;
    if how.run_steps {
        let ctx = &patient(ctx, store)?;
        return detached_run(ctx, store, &wid, run.as_deref(), how.rereview);
    }
    answer_reviews_in(ctx, store, &wid)?;
    let own_run = match run.as_deref() {
        Some(run) => match take_turn(store, &wid, run, how.is_foreground())? {
            Turn::Mine(own_run) => Some(own_run),
            Turn::Of(r) => {
                output::println(&present_line(store, &wid, r.pid));
                return Ok(ExitCode::SUCCESS);
            }
        },
        None => None,
    };
    match &own_run {
        Some(OwnRun(run)) if detaches(ctx, store, &wid, &how) => {
            start_detached(ctx, store, &wid, run, how.rereview)
        }
        _ => {
            let ctx = &patient(ctx, store)?;
            foreground(ctx, store, &wid, how.as_json, how.rereview)
        }
    }
}

fn patient(ctx: &RuntimeContext, store: &Store) -> Result<RuntimeContext> {
    store.wait_for_lock(LEDGER_WAIT)?;
    let mut ctx = ctx.clone();
    ctx.settings.ledger_wait = Some(LEDGER_WAIT);
    Ok(ctx)
}

pub fn pr_note_cmd(
    ctx: &RuntimeContext,
    store: &Store,
    file: Option<&Path>,
    no_section: Option<&str>,
) -> Result<ExitCode> {
    let wid = worker_id(ctx)?;
    let root = tools(ctx).evidence_root;
    let task = match (file, no_section) {
        (_, Some(reason)) => prnote::set_no_section(store, &root, &wid, reason)?,
        (Some(file), None) => {
            let text = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            prnote::set_note(store, &root, &wid, &text)?
        }
        (None, None) => bail!("name a file, or give --no-section \"<reason>\""),
    };
    output::println(&format!(
        "{}: recorded. The pr step of horch ledger finish reads it.",
        task.short()
    ));
    Ok(ExitCode::SUCCESS)
}

fn run_file(ctx: &RuntimeContext, store: &Store, wid: &str) -> Result<Option<PathBuf>> {
    let w = workers::get(store.conn(), wid)?;
    Ok(w.task_id
        .map(|t| detach::run_path(&tools(ctx).evidence_root, &t, wid)))
}

fn present_line(store: &Store, wid: &str, pid: u32) -> String {
    match is_detached(store, wid) {
        true => runs_line(pid),
        false => foreground_runs_line(pid),
    }
}

fn runs_line(pid: u32) -> String {
    format!("finish runs (PID {pid}); horch tells you the result. End your turn now")
}

fn foreground_runs_line(pid: u32) -> String {
    format!(
        "finish runs in another command (PID {pid}), and only the output of that command shows \
         the result. To wait for it, run horch ledger finish --wait"
    )
}

fn is_detached(store: &Store, wid: &str) -> bool {
    workers::waiting(store.conn(), wid)
        .is_ok_and(|waits| waits.iter().any(|w| w.kind == detach::FINISH_WAIT))
}

enum Turn<'a> {
    Mine(OwnRun<'a>),
    Of(detach::RunFile),
}

struct OwnRun<'a>(&'a Path);

impl Drop for OwnRun<'_> {
    fn drop(&mut self) {
        detach::clear(self.0);
    }
}

fn take_turn<'a>(store: &Store, wid: &str, run: &'a Path, foreground: bool) -> Result<Turn<'a>> {
    loop {
        match detach::claim(run)? {
            detach::Claim::Taken { replaced } => {
                let own_run = OwnRun(run);
                if let Some(lost) = replaced {
                    replace_lost(store, wid, lost, foreground);
                }
                return Ok(Turn::Mine(own_run));
            }
            detach::Claim::Busy(r) if foreground => wait_for_running(run, r),
            detach::Claim::Busy(r) => return Ok(Turn::Of(r)),
        }
    }
}

fn wait_for_running(run: &Path, r: detach::RunFile) {
    eprintln!(
        "horch ledger: another finish runs (PID {}); this finish waits until it ends",
        r.pid
    );
    detach::wait_for_end(run);
}

fn replace_lost(store: &Store, wid: &str, lost: detach::RunFile, foreground: bool) {
    let kind = match is_detached(store, wid) {
        true => "detached",
        false => "foreground",
    };
    let line = format!(
        "the {kind} finish (PID {}) ended without a result; finish runs again",
        lost.pid
    );
    if foreground {
        eprintln!("{line}");
    } else {
        output::println(&line);
    }
    end_finish_wait(store, wid);
}

fn detaches(ctx: &RuntimeContext, store: &Store, wid: &str, how: &How) -> bool {
    if how.is_foreground() {
        return false;
    }
    match mail_unreachable(ctx, store, wid) {
        None => true,
        Some(why) => {
            eprintln!("horch ledger: finish runs in the foreground: {why}");
            false
        }
    }
}

fn mail_unreachable(ctx: &RuntimeContext, store: &Store, wid: &str) -> Option<String> {
    let w = match workers::get(store.conn(), wid) {
        Ok(w) => w,
        Err(e) => return Some(format!("{e:#}")),
    };
    let Some(role) = w.role else {
        return Some("this worker has no role".into());
    };
    let herdr = PaneHost::for_backend(ctx, w.backend);
    let registered = Mailbox::resolve_in(&herdr, ctx)
        .ok()
        .and_then(|m| m.pane_for(&role));
    let here = ctx.herdr.pane.as_ref().map(|p| p.as_str().to_string());
    if registered.is_some() && registered == here {
        None
    } else {
        Some(format!(
            "this command does not run in the registered pane of {role}, so horch mail cannot reach it"
        ))
    }
}

fn start_detached(
    ctx: &RuntimeContext,
    store: &Store,
    wid: &str,
    run: &Path,
    rereview: bool,
) -> Result<ExitCode> {
    let task = workers::get(store.conn(), wid)?
        .task_id
        .context("this worker holds no task")?;
    let check = check::check_timeout(&tools(ctx).evidence_root, &task);
    workers::set_wait(
        store.conn(),
        wid,
        detach::FINISH_WAIT,
        "horch ledger finish runs detached",
        &[],
        3 * check.as_secs() as i64 + 3600,
    )?;
    let recorded = spawn_run_steps(run, rereview).and_then(|child| detach::record(run, child.id()));
    if recorded.is_err() {
        workers::clear_wait(store.conn(), wid, detach::FINISH_WAIT)?;
    }
    let recorded = recorded?;
    output::println(&runs_line(recorded.pid));
    Ok(ExitCode::SUCCESS)
}

fn spawn_run_steps(run: &Path, rereview: bool) -> Result<std::process::Child> {
    let log = evidence::create_log(&detach::log_path(run))?;
    let mut cmd = Command::new(std::env::current_exe().context("finding the horch binary")?);
    cmd.args(["ledger", "finish", "--run-steps"]);
    if rereview {
        cmd.arg("--rereview");
    }
    cmd.stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    horch_core::runtime::process::scrub_codex_proxy(&mut cmd);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.spawn().context("starting the detached finish")
}

fn detached_run(
    ctx: &RuntimeContext,
    store: &mut Store,
    wid: &str,
    run: Option<&Path>,
    rereview: bool,
) -> Result<ExitCode> {
    let run = run.context("this worker holds no task")?;
    if !detach::wait_for_record(run) {
        bail!("{} does not name this process; nothing ran", run.display());
    }
    let role = workers::get(store.conn(), wid)?
        .role
        .context("this worker has no role")?;
    let text = match steps(ctx, store, wid, rereview) {
        Ok(report) => result_note(&report),
        Err(e) => error_note(store, wid, &e),
    };
    end_detached(ctx, store, wid, run, &role, &text).map(|()| ExitCode::SUCCESS)
}

fn error_note(store: &Store, wid: &str, e: &anyhow::Error) -> String {
    eprintln!("horch ledger: finish stopped with an error: {e:#}");
    match finish::advice_if_lost(store.conn(), wid) {
        Ok(Some(advice)) => format!("NOTE: finish stopped: {advice}."),
        _ => format!(
            "NOTE: finish stopped with an error: {e:#}. Fix it, then run horch ledger finish again."
        ),
    }
}

fn end_detached(
    ctx: &RuntimeContext,
    store: &Store,
    wid: &str,
    run: &Path,
    role: &str,
    text: &str,
) -> Result<()> {
    detach::clear(run);
    end_finish_wait(store, wid);
    let line = Line {
        from: Sender::Horch,
        to: role,
        text,
        event: EventBy::Post,
    };
    if let Err(e) = post::send(ctx, &line) {
        detach::claim(run)?;
        return Err(e.context("the result of the finish was not sent"));
    }
    Ok(())
}

fn end_finish_wait(store: &Store, wid: &str) {
    if let Err(e) = workers::clear_wait(store.conn(), wid, detach::FINISH_WAIT) {
        eprintln!("horch ledger: could not end the finish wait: {e:#}");
    }
}

pub fn tell_lost(ctx: &RuntimeContext, store: &mut Store, run: &Run) {
    let lost = match detach::settle_lost(store, &evidence_root(ctx), run) {
        Ok(lost) => lost,
        Err(e) => {
            eprintln!("horch ledger watch: the lost finish runs were not settled: {e:#}");
            return;
        }
    };
    let fleet = run.workspace_id.as_deref().map(WorkspaceId::new);
    let fleet = fleet.and_then(Result::ok).or(ctx.herdr.workspace.clone());
    let ctx = ctx.in_workspace(fleet);
    for finish in lost.iter().filter(|finish| !finish.is_settled()) {
        let sent = finish.role.as_deref().map(|role| {
            let line = Line {
                from: Sender::Horch,
                to: role,
                text: &finish.note,
                event: EventBy::Post,
            };
            post::send(&ctx, &line)
        });
        match sent {
            Some(Err(e)) => eprintln!("horch ledger watch: a lost finish was not reported: {e:#}"),
            _ => finish.told(),
        }
    }
}

fn result_note(report: &finish::FinishReport) -> String {
    let steps: Vec<String> = report
        .steps
        .iter()
        .map(|s| format!("{} {}", s.name, s.status))
        .collect();
    let said: String = report
        .hooks
        .iter()
        .map(|line| format!("\n{line}"))
        .collect();
    format!(
        "NOTE: The finish of {} ended. {}. Steps: {}.{said}",
        report.task,
        report.message.trim_end_matches('.'),
        steps.join(", ")
    )
}

fn steps(
    ctx: &RuntimeContext,
    store: &mut Store,
    wid: &str,
    rereview: bool,
) -> Result<finish::FinishReport> {
    let report = run_finish(ctx, store, wid, rereview)?;
    stop_superseded(ctx, store, &report.superseded_workers);
    if let Some(note) = &report.orchestrator_note {
        tell_the_orchestrator(ctx, note);
    }
    if !report.queued_reviews.is_empty() {
        spawn_reviewers_of(ctx, store, wid, &report);
        nudge_run_of(ctx, store, wid)?;
    }
    Ok(report)
}

fn tell_the_orchestrator(ctx: &RuntimeContext, note: &str) {
    let line = Line {
        from: Sender::Horch,
        to: "orchestrator",
        text: note,
        event: EventBy::Post,
    };
    if let Err(e) = post::send(ctx, &line) {
        eprintln!("horch ledger: the note did not reach the orchestrator: {e:#}");
    }
}

fn spawn_reviewers_of(
    ctx: &RuntimeContext,
    store: &Store,
    wid: &str,
    report: &finish::FinishReport,
) {
    if ctx.herdr.pane.is_none() {
        return;
    }
    let spawned = workers::get(store.conn(), wid).and_then(|w| {
        let run_id = w.run_id.as_deref().context("this worker has no run")?;
        let run = runs::get(store.conn(), run_id)?;
        let of = format!(
            "{} of {}",
            report.stopped_at.as_deref().unwrap_or("code-sweep"),
            report.task
        );
        if sandbox_closes_the_socket(ctx) {
            let worker = w.role.as_deref().unwrap_or(wid);
            return leave_reviews_queued(ctx, store, &run, worker, &of, &report.queued_reviews);
        }
        super::taskledger_spawn::spawn_reviewers(
            ctx,
            store,
            &run,
            &of,
            &report.queued_reviews,
            &super::taskledger_spawn::CliSpawn,
        )
    });
    match spawned {
        Ok(note) => eprintln!("horch ledger: {note}"),
        Err(e) => eprintln!("horch ledger: horch did not spawn the reviewers: {e:#}"),
    }
}

fn leave_reviews_queued(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    worker: &str,
    of: &str,
    reviews: &[String],
) -> Result<String> {
    let reviews = reviews
        .iter()
        .map(|id| Ok(tasks::get(store.conn(), id)?.short()))
        .collect::<Result<Vec<_>>>()?;
    let starter = if run.auto_spawn_paused {
        "Automatic spawning is paused, so start a worker for each task with horch spawn."
    } else {
        "The watchdog of the run starts the workers, about 1 minute after the tasks were queued."
    };
    let text = format!(
        "NOTE: The {of} waits for {}, which stay queued. {worker} cannot start panes from its \
         sandbox. {starter}",
        reviews.join(", ")
    );
    let wake = Wake::new(
        OutboxEvent::Startable,
        format!("reviewers:{}", reviews.join(",")),
        format!("[horch] {text}"),
    );
    super::taskledger_wake::wake_as(ctx, store, run, |_| Ok(Some(wake)));
    Ok(text)
}

fn foreground(
    ctx: &RuntimeContext,
    store: &mut Store,
    wid: &str,
    as_json: bool,
    rereview: bool,
) -> Result<ExitCode> {
    let report = steps(ctx, store, wid, rereview)?;
    print_finish(&report, as_json)
}

fn run_finish(
    ctx: &RuntimeContext,
    store: &mut Store,
    wid: &str,
    rereview: bool,
) -> Result<finish::FinishReport> {
    let mut tools = tools_with_hooks(ctx);
    tools.reviewers_down = reviewers_down(ctx);
    tools.codex.personas = codex_personas(ctx);
    if let Some(socket) = &ctx.broker_parent {
        work_for_the_pane(ctx, store, wid, socket, &mut tools)?;
    }
    if rereview {
        finish::rereview(store, &tools, wid)?;
    }
    finish::finish(store, &tools, wid)
}

fn work_for_the_pane(
    ctx: &RuntimeContext,
    store: &Store,
    wid: &str,
    socket: &Path,
    tools: &mut finish::Tools,
) -> Result<()> {
    let task_id = workers::get(store.conn(), wid)?.task_id;
    let task = tasks::get(store.conn(), &task_id.context("this worker holds no task")?)?;
    let group = task.worktree_group.as_deref();
    let group = group.and_then(|g| outside_root::of_group(&ctx.paths.state_root, &task.run_id, g));
    let exec = LedgerExecutor::of_pane(ctx, socket, group)?;
    let identity = Identity {
        worker_id: wid.to_string(),
    };
    tools.git = exec.git_for(&identity)?;
    tools.broker = Some(Broker::Here(Arc::new(exec), identity));
    Ok(())
}

fn answer_reviews_in(ctx: &RuntimeContext, store: &Store, wid: &str) -> Result<()> {
    if workers::waiting(store.conn(), wid)?
        .iter()
        .any(workers::holds_for_finish)
    {
        workers::clear_wait(store.conn(), wid, workers::REVIEWS_WAIT)?;
    }
    if let Some(role) = workers::get(store.conn(), wid)?.role {
        super::messaging::ack_role_mail(ctx, &role);
    }
    Ok(())
}

fn nudge_run_of(ctx: &RuntimeContext, store: &Store, wid: &str) -> Result<()> {
    let w = workers::get(store.conn(), wid)?;
    if let Some(r) = &w.run_id {
        let run = runs::get(store.conn(), r)?;
        super::taskledger_wake::nudge_startable(ctx, store, &run);
    }
    Ok(())
}

fn stop_superseded(ctx: &RuntimeContext, store: &mut Store, superseded: &[String]) {
    for w in superseded {
        let stopped = stop::stop_worker(
            store,
            w,
            StopRequester::Watchdog,
            "its review was superseded by a new code-sweep round",
            &HerdrPanes::new(ctx),
            &stop::Os,
            &stop::StopOptions {
                grace: stop_grace(ctx),
                ..Default::default()
            },
        );
        if let Err(e) = stopped {
            eprintln!("horch ledger: could not stop reviewer {w}: {e:#}");
        }
    }
}

fn print_finish(report: &finish::FinishReport, as_json: bool) -> Result<ExitCode> {
    if as_json {
        json(report)?;
        return Ok(exit_of(report.complete));
    }
    for st in &report.steps {
        output::println(&format!(
            "{:<2} {:<17} {:<15} {}",
            st.seq,
            st.name,
            st.status,
            st.verdict.as_deref().unwrap_or("")
        ));
    }
    for line in &report.hooks {
        output::println(line);
    }
    output::println(&report.message);
    Ok(exit_of(report.complete))
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitCode};
    use std::time::Duration;

    use horch_core::messaging::mail::Mail;
    use horch_core::procid;
    use horch_core::runtime::{MapEnv, RuntimeContext};
    use horch_core::taskledger::finish::detach::{self, Detached};
    use horch_core::taskledger::model::{Actor, StepName, WorktreeMode};
    use horch_core::taskledger::runs::{self, NewRun, Run};
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};
    use horch_core::taskledger::{self, Store};

    const SIGTERM: i32 = 15;

    fn context(dir: &Path) -> RuntimeContext {
        RuntimeContext::from_env(&MapEnv::new(dir).with("HOME", &dir.to_string_lossy())).unwrap()
    }

    fn reviewer_process() -> (Child, u64) {
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let started = procid::start_time(child.id()).unwrap();
        (child, started)
    }

    fn superseded_reviewer(store: &mut Store, root: &Path, pid: u32, started: u64) -> String {
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    root,
                    &NewRun {
                        slug: format!("r{pid}"),
                        ..Default::default()
                    },
                )?;
                let review = NewTask::work("review", "review.md", "codex-reviewer");
                let review = tasks::add(tx, &run, &review, Actor::Worker)?;
                let reviewer = NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "codex-reviewer".into(),
                    ..Default::default()
                };
                let reviewer = workers::insert(tx, &reviewer)?;
                tasks::claim(tx, &reviewer)?;
                workers::agent_started(tx, &reviewer, pid, Some(started))?;
                let held = tasks::get(tx, &review.task_id)?;
                assert_eq!(held.current_worker_id.as_deref(), Some(reviewer.as_str()));
                tasks::cancel(tx, &held, "superseded by round 2")?;
                Ok(reviewer)
            })
            .unwrap()
    }

    fn detached_finish(dir: &Path, workspace: Option<&str>) -> (RuntimeContext, Store, PathBuf) {
        let mut env = MapEnv::new(dir)
            .with("HOME", &dir.to_string_lossy())
            .with("HORCH_STATE_DIR", &dir.join("state").to_string_lossy())
            .with(
                "HORCH_LEDGER_DB",
                &dir.join("ledger.sqlite3").to_string_lossy(),
            );
        if let Some(workspace) = workspace {
            env = env.with("HORCH_WORKSPACE_ID", workspace);
        }
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.settings.ledger_wait = Some(Duration::from_millis(50));
        let store = taskledger::open(&ctx).unwrap();
        let run = detach::run_path(dir, "task", "worker");
        detach::record(&run, std::process::id()).unwrap();
        (ctx, store, run)
    }

    #[test]
    fn a_detached_finish_mails_its_result_while_the_ledger_is_locked() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, store, run) = detached_finish(dir.path(), Some("w1"));
        let holder = Store::open(&ctx.paths.ledger_db).unwrap();
        holder.conn().execute_batch("BEGIN IMMEDIATE").unwrap();

        super::end_detached(&ctx, &store, "worker", &run, "opus-1", "NOTE: it ended.").unwrap();

        let mail = Mail::to_role(&ctx.paths.state_root, "w1", "opus-1")
            .pending()
            .unwrap();
        assert_eq!(mail.len(), 1, "{mail:?}");
        assert!(mail[0].text.contains("NOTE: it ended."), "{mail:?}");
        assert_eq!(detach::state(&run), Detached::Idle);
    }

    fn worker_with_a_task(store: &mut Store, root: &Path) -> String {
        store
            .immediate(|tx| {
                let new = NewRun {
                    slug: "r1".into(),
                    ..Default::default()
                };
                let run = runs::create(tx, root, &new)?;
                tasks::add(tx, &run, &NewTask::work("a", "a.md", "opus"), Actor::Worker)?;
                let worker = NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "opus".into(),
                    ..Default::default()
                };
                let worker = workers::insert(tx, &worker)?;
                tasks::claim(tx, &worker)?;
                Ok(worker)
            })
            .unwrap()
    }

    #[test]
    fn an_error_is_to_be_fixed_only_while_the_worker_holds_its_task() {
        let dir = tempfile::tempdir().unwrap();
        let (_, mut store, _) = detached_finish(dir.path(), None);
        let worker = worker_with_a_task(&mut store, dir.path());
        let error = anyhow::anyhow!("no disk space");

        assert_eq!(
            super::error_note(&store, &worker, &error),
            "NOTE: finish stopped with an error: no disk space. \
             Fix it, then run horch ledger finish again."
        );

        let sql = "UPDATE tasks SET status = 'queued', current_worker_id = NULL";
        store.conn().execute_batch(sql).unwrap();
        assert_eq!(
            super::error_note(&store, &worker, &error),
            "NOTE: finish stopped: T-1 is no longer this worker's (queued); \
             stop work and end your turn."
        );
    }

    #[test]
    fn a_detached_finish_that_cannot_mail_its_result_leaves_its_run_file() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, store, run) = detached_finish(dir.path(), None);
        super::end_detached(&ctx, &store, "worker", &run, "opus-1", "NOTE: it ended.").unwrap_err();
        assert!(
            matches!(detach::state(&run), Detached::Running(r) if r.pid == std::process::id()),
            "the watchdog finds this run when its process is gone"
        );
    }

    fn working(store: &mut Store, root: &Path, check: Option<String>) -> (Run, String, String) {
        store
            .immediate(|tx| {
                let new = NewRun {
                    slug: "r1".into(),
                    workspace_id: Some("w1".into()),
                    finish_steps: vec![StepName::Check],
                    ..Default::default()
                };
                let run = runs::create(tx, root, &new)?;
                let task = NewTask {
                    land_check: check,
                    worktree_mode: WorktreeMode::Shared,
                    ..NewTask::work("feature", "t.md", "opus")
                };
                let task = tasks::add(tx, &run, &task, Actor::Orchestrator)?;
                let worker = NewWorker {
                    run_id: run.run_id.clone(),
                    persona: "opus".into(),
                    ..Default::default()
                };
                let worker = workers::insert(tx, &worker)?;
                workers::set_launch(tx, &worker, "opus-1", "claude", "opus", None)?;
                tasks::claim(tx, &worker)?;
                Ok((run, task.task_id, worker))
            })
            .unwrap()
    }

    fn commit_in_new_repository(root: &Path) {
        let author = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "init"];
        for args in [vec!["init", "-q"], [&author[..], &commit[..]].concat()] {
            let git = Command::new("git").arg("-C").arg(root).args(args).status();
            assert!(git.unwrap().success());
        }
    }

    #[test]
    fn a_foreground_finish_has_a_run_file_only_while_its_steps_run() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, mut store, _) = detached_finish(dir.path(), Some("w1"));
        let evidence = super::tools(&ctx).evidence_root;
        let seen = dir.path().join("seen.json");
        let any = detach::run_path(&evidence, "*", "*");
        commit_in_new_repository(dir.path());
        let check = format!("/bin/cp {} {}", any.display(), seen.display());
        let (_, task, worker) = working(&mut store, dir.path(), Some(check));
        ctx.worker.get_or_insert_default().worker_id = Some(worker.clone());
        let how = super::How {
            as_json: false,
            rereview: false,
            wait: true,
            run_steps: false,
        };

        let ended = super::finish_cmd(&ctx, &mut store, how).unwrap();
        assert_eq!(ended, ExitCode::SUCCESS, "the check copies the run file");

        assert!(
            matches!(detach::state(&seen), Detached::Running(r) if r.pid == std::process::id()),
            "the check found no run file of this process"
        );
        let run = detach::run_path(&evidence, &task, &worker);
        assert_eq!(detach::state(&run), Detached::Idle);
    }

    #[test]
    fn only_a_finish_with_a_live_finish_wait_counts_as_detached() {
        let dir = tempfile::tempdir().unwrap();
        let (_, mut store, _) = detached_finish(dir.path(), Some("w1"));
        let (_, _, worker) = working(&mut store, dir.path(), None);
        assert!(!super::is_detached(&store, &worker));
        workers::set_wait(store.conn(), &worker, detach::FINISH_WAIT, "runs", &[], 60).unwrap();
        assert!(super::is_detached(&store, &worker));
    }

    #[test]
    fn the_watchdog_tells_a_worker_1_time_that_its_finish_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, _) = detached_finish(dir.path(), Some("w1"));
        let (mut child, _) = reviewer_process();
        let (run, task, worker) = working(&mut store, dir.path(), None);
        let evidence = super::tools(&ctx).evidence_root;
        let file = detach::run_path(&evidence, &task, &worker);
        detach::record(&file, child.id()).unwrap();
        let mail = || {
            let mail = Mail::to_role(&ctx.paths.state_root, "w1", "opus-1");
            mail.pending().unwrap()
        };

        super::tell_lost(&ctx, &mut store, &run);
        assert_eq!(mail().len(), 0, "the finish still runs");
        child.kill().unwrap();
        child.wait().unwrap();
        super::tell_lost(&ctx, &mut store, &run);
        super::tell_lost(&ctx, &mut store, &run);

        let mail = mail();
        assert_eq!(mail.len(), 1, "{mail:?}");
        assert!(mail[0].text.contains("horch ledger finish"), "{mail:?}");
    }

    #[test]
    fn a_finish_that_runs_steps_waits_at_least_five_minutes_for_the_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, store, _) = detached_finish(dir.path(), None);
        let patient = super::patient(&ctx, &store).unwrap();
        for store in [&store, &taskledger::open(&patient).unwrap()] {
            let millis: u64 = store
                .conn()
                .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
                .unwrap();
            assert!(millis >= 300_000, "{millis} ms");
        }
    }

    #[test]
    fn only_the_recorded_process_of_a_superseded_reviewer_is_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let (mut recorded, started) = reviewer_process();
        let (mut reused_pid, other_start) = reviewer_process();
        let (mut unrecorded, _) = reviewer_process();
        let superseded = [
            superseded_reviewer(&mut store, dir.path(), recorded.id(), started),
            superseded_reviewer(&mut store, dir.path(), reused_pid.id(), other_start - 1),
        ];
        let ended = workers::get(store.conn(), &superseded[0]).unwrap();
        assert_eq!(ended.status, "stopped", "the cancel ended the worker");

        let recorded = std::thread::spawn(move || recorded.wait().unwrap());
        super::stop_superseded(&context(dir.path()), &mut store, &superseded);

        let bystanders = [&mut reused_pid, &mut unrecorded].map(|child| {
            let runs = child.try_wait().unwrap().is_none();
            child.kill().unwrap();
            child.wait().unwrap();
            runs
        });
        assert_eq!(recorded.join().unwrap().signal(), Some(SIGTERM));
        assert_eq!(bystanders, [true, true], "a reused PID, an unrecorded one");
    }
}
