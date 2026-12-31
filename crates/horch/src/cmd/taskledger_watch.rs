use std::cell::RefCell;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use horch_core::browser::guard::Guard;
use horch_core::browser::OsRuntime;
use horch_core::clock::civil::{DateTime, Utc};
use horch_core::exeid::exe_identity;
use horch_core::fsx::FileAtPath;
use horch_core::ids::WorkspaceId;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::review::store::active_reviews;
use horch_core::routing::policy::Policy;
use horch_core::routing::snapshot::{self, QuotaEnv};
use horch_core::runtime::process::{self, PANE_IDENTITY_ENV};
use horch_core::runtime::{machine, Backend, RuntimeContext};
use horch_core::taskledger::auto_spawn::{
    self, AutoSpawnPass, Capacity, SpawnOutcome, SpawnRequest, Spawner, TaskRefusal,
};
use horch_core::taskledger::background::{self, BackgroundProgram};
use horch_core::taskledger::evidence;
use horch_core::taskledger::finish::cleanup;
use horch_core::taskledger::gates;
use horch_core::taskledger::git::Git;
use horch_core::taskledger::model::{OutboxEvent, StopRequester};
use horch_core::taskledger::orchestrator;
use horch_core::taskledger::outbox::Wake;
use horch_core::taskledger::presence::Lock;
use horch_core::taskledger::run_state::Observed;
use horch_core::taskledger::runs::{self, Run};
use horch_core::taskledger::stop;
use horch_core::taskledger::tasks;
use horch_core::taskledger::wakes::Cause;
use horch_core::taskledger::watchdog::{self, Observation, Observer, Sighting, SpawnDemand};
use horch_core::taskledger::workers::{self, Worker};
use horch_core::taskledger::{self, Store};
use horch_core::telemetry::invocations::InvokedBy;
use horch_core::workspace::PaneHost;

use super::taskledger::{is_timeout, stop_grace, within_the_answer_limit, HerdrPanes};
use super::taskledger_spawn::{spawn_outcome, ReviewSpawn, CLAIM_TARGET_ENV};
use super::taskledger_wake;
use crate::output;

const SPAWN_ENDS_WITHIN: Duration = Duration::from_secs(600);

const DEMAND_POLL: Duration = Duration::from_secs(2);

static TERM: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn on_term(_: libc::c_int) {
    TERM.store(true, Ordering::SeqCst);
}

fn exit_between_passes() {
    #[cfg(unix)]
    // SAFETY: the handler only stores to an atomic, which is
    // async-signal-safe.
    unsafe {
        let handler = on_term as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
    }
}

fn sleep_unless_term(d: Duration) {
    let until = std::time::Instant::now() + d;
    while !TERM.load(Ordering::SeqCst) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn backend_host(ctx: &RuntimeContext, backend: Backend) -> PaneHost {
    within_the_answer_limit(ctx, PaneHost::for_backend(ctx, backend))
}

fn workspace_host(ctx: &RuntimeContext, workspace: &str) -> PaneHost {
    within_the_answer_limit(ctx, PaneHost::for_workspace(ctx, workspace))
}

enum Live<'a> {
    Context(&'a RuntimeContext),
    #[cfg(test)]
    Fixed(PaneHost),
}

impl Live<'_> {
    fn host_for(&self, backend: horch_core::runtime::Backend) -> PaneHost {
        match self {
            Live::Context(ctx) => backend_host(ctx, backend),
            #[cfg(test)]
            Live::Fixed(host) => host.clone(),
        }
    }
}

impl Observer for Live<'_> {
    fn observe(&self, w: &Worker) -> Observation {
        let agent_alive = agent_alive(w);
        let herdr = self.host_for(w.backend);
        let pane = w.pane_id.as_deref().map(|p| herdr.pane_get(p));
        let mut no_answer = matches!(&pane, Some(Err(e)) if is_timeout(e));
        let screen = w
            .pane_id
            .as_deref()
            .filter(|_| !no_answer)
            .map(|p| herdr.pane_read(p, "visible"));
        no_answer |= matches!(&screen, Some(Err(e)) if is_timeout(e));
        let pane = pane.and_then(Result::ok);
        let (transcript_bytes, transcript_mtime) = transcript_facts(w);
        Observation {
            agent_alive,
            herdr_status: pane.as_ref().and_then(|p| p.agent_status.clone()),
            herdr_seq: pane.as_ref().and_then(|p| p.state_change_seq),
            transcript_bytes,
            transcript_mtime,
            screen: screen.and_then(Result::ok),
            no_answer,
            background_programs: if agent_alive {
                background_programs(w)
            } else {
                Vec::new()
            },
        }
    }
}

fn agent_alive(w: &Worker) -> bool {
    match (w.agent_pid, w.agent_started) {
        (Some(p), Some(s)) => horch_core::procid::is_same(p as u32, s as u64),
        _ => false,
    }
}

fn background_programs(w: &Worker) -> Vec<BackgroundProgram> {
    let agent = w.agent_pid.and_then(|pid| u32::try_from(pid).ok());
    let (Some(agent), Some(claimed_at)) = (agent, w.claimed_at.as_deref()) else {
        return Vec::new();
    };
    background::programs_of(agent, claimed_at).unwrap_or_else(|e| {
        eprintln!("horch ledger watch: the background programs of a worker were not read: {e:#}");
        Vec::new()
    })
}

fn transcript_facts(w: &Worker) -> (Option<i64>, Option<String>) {
    let meta = w
        .transcript_path
        .as_deref()
        .and_then(|t| std::fs::metadata(t).ok());
    (
        meta.as_ref().map(|m| m.len() as i64),
        meta.and_then(|m| m.modified().ok())
            .map(|t| horch_core::clock::stamp(DateTime::<Utc>::from(t))),
    )
}

fn lock_dir(ctx: &RuntimeContext) -> PathBuf {
    ctx.paths
        .ledger_db
        .parent()
        .map(|p| p.join("locks"))
        .unwrap_or_else(|| PathBuf::from("locks"))
}

fn lock_held(ctx: &RuntimeContext, run: &Run) -> Option<u32> {
    watchdog::holder(&lock_dir(ctx), &run.run_id).map(|h| h.pid)
}

fn pass(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    force: bool,
    seen: &mut Option<Sighting>,
    guard: &mut Guard,
) -> Result<Vec<watchdog::Checked>> {
    taskledger_wake::settle_gates(ctx, store, run);
    taskledger_wake::drain_run(ctx, store, run, None);
    let me = std::process::id();
    watchdog::checkin(
        store.conn(),
        &run.run_id,
        me,
        horch_core::procid::start_time(me),
    )?;
    super::taskledger_finish::tell_lost(ctx, store, run);
    let live = Live::Context(ctx);
    let are_questions_known = are_questions_read(ctx, store, run);
    let checked = watchdog::check_run(store, run, &live, force)?;
    let push_budget = || {
        horch_core::messaging::delivery::start_push_budget(
            horch_core::messaging::delivery::done_push_budget(&ctx.settings.faults),
        )
    };
    let checks_budget = push_budget();
    for c in &checked {
        if are_questions_known || !is_live_reap(store, c)? {
            act_on(ctx, store, run, c);
        }
    }
    taskledger_wake::after_watch(ctx, store, run);
    drop(checks_budget);
    let spawned = auto_spawn_at(ctx, store, run, &horch_core::taskledger::util::now());
    let _budget = push_budget();
    match spawned {
        Ok(pass) => settle_spawns(ctx, store, run, &pass),
        Err(e) => {
            let text = format!(
                "automatic spawning does not run: {e:#}. No task gets a worker until the cause is fixed."
            );
            tell_fault(ctx, store, run, "auto-spawn", &text);
            reconcile_run(ctx, store, &run.run_id);
        }
    }
    let now = horch_core::taskledger::util::now();
    reconcile_at(ctx, store, run, &now, seen);
    let fleet = run.workspace_id.as_deref().map(WorkspaceId::new);
    let fleet = fleet.and_then(Result::ok).or(ctx.herdr.workspace.clone());
    let browser = watchdog::browser_pass(&ctx.in_workspace(fleet), &OsRuntime, guard);
    taskledger_wake::wake_as(ctx, store, run, |_| Ok(browser));
    let orch_backend = run
        .orchestrator_worker_id
        .as_deref()
        .and_then(|id| {
            horch_core::taskledger::workers::find(store.conn(), id)
                .ok()
                .flatten()
        })
        .map(|o| o.backend);
    let herdr = match orch_backend {
        Some(b) => backend_host(ctx, b),
        None => match run.workspace_id.as_deref() {
            Some(ws) => workspace_host(ctx, ws),
            None => backend_host(ctx, ctx.herdr.backend),
        },
    };
    let open = |ws: &str| {
        herdr
            .workspace_list()
            .ok()
            .map(|l| l.iter().any(|w| w.workspace_id == ws))
    };
    let probe = orchestrator::Os {
        lock_dir: &orchestrator::lock_dir(&ctx.paths.ledger_db),
        herdr_open: &open,
    };
    orchestrator_at(ctx, store, run, &now, &probe, &|r| {
        super::recipes::respawn_orchestrator(ctx, r)
    });
    let git = Git::new(&ctx.bins.harness.git);
    for (path, o) in cleanup::retry_cleanup(store, &git)? {
        eprintln!("horch ledger watch: cleanup of {path}: {}", o.note);
    }
    let every = ctx.settings.heartbeat_secs.as_deref();
    let status = |pane: &str| herdr.pane_get(pane).ok()?.agent_status;
    let beat = watchdog::heartbeat(store.conn(), run, &now, every, &status, seen)?;
    taskledger_wake::wake_as(ctx, store, run, |_| Ok(beat));
    taskledger::orchestrator_heartbeat::drop_unsent(store.conn(), run)?;
    Ok(checked)
}

fn are_questions_read(ctx: &RuntimeContext, store: &Store, run: &Run) -> bool {
    let Some(workspace) = run.workspace_id.as_deref() else {
        return true;
    };
    let state_root = &ctx.paths.state_root;
    let Err(e) = workers::sync_questions(store.conn(), state_root, workspace) else {
        return true;
    };
    let folder = state_root.join("mail").join(workspace).join("questions");
    let text = format!(
        "the questions of the workers were not read: {e:#}. The watchdog reaps no worker whose process runs until it can read them. \
         Look for a damaged file in {}.",
        folder.display()
    );
    tell_fault(ctx, store, run, "questions", &text);
    false
}

fn is_live_reap(store: &Store, c: &watchdog::Checked) -> Result<bool> {
    Ok(c.verdict == "dead" && agent_alive(&workers::get(store.conn(), &c.worker_id)?))
}

fn tell_fault(ctx: &RuntimeContext, store: &Store, run: &Run, part: &str, text: &str) {
    eprintln!("horch ledger watch: {text}");
    let now = horch_core::taskledger::util::now();
    let day = now.split('T').next().unwrap_or_default();
    let wake = Wake::new(
        OutboxEvent::Held,
        format!("watchdog-fault:{part}"),
        format!("[horch] NOTE: {text}"),
    )
    .on_board(format!("{day} {text}"));
    taskledger_wake::wake_as(ctx, store, run, |_| Ok(Some(wake)));
}

fn auto_spawn_at(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    now: &str,
) -> Result<AutoSpawnPass> {
    let conn = store.conn();
    if tasks::startable(conn, &run.run_id)?.is_empty()
        || watchdog::finish_spawns_reviewers(conn, run, now)?
    {
        return Ok(AutoSpawnPass {
            refusals: auto_spawn::status(conn, &run.run_id)?.active_refusals,
            ..Default::default()
        });
    }
    let state_root = &ctx.paths.state_root;
    let policy = Policy::load(state_root, ctx.settings.balance_override.as_deref())?;
    let env = QuotaEnv::from_context(ctx);
    let quota = snapshot::obtain(state_root, horch_core::clock::now(), &policy, false, &env)?;
    let roster_dir = super::path_text(ctx.bins.roster_override.as_deref());
    let roster = super::load_roster_unwarned(ctx, roster_dir.as_deref())?;
    let machine = machine::probe(
        Path::new(&run.project_root),
        &Default::default(),
        ctx.settings.machine_file.as_deref(),
    );
    let foreign_ledger = foreign_ledger(ctx, run);
    let capacity = Capacity {
        foreign_ledger: foreign_ledger.as_deref(),
        policy: &policy,
        machine: &machine,
        quota: &quota,
        roster: &roster,
    };
    let spawner = CliSpawn { ctx };
    auto_spawn::reconcile_spawns(store, &run.run_id, &capacity, &spawner)
}

fn settle_spawns(ctx: &RuntimeContext, store: &Store, run: &Run, pass: &AutoSpawnPass) {
    if let Err(e) = reconcile_spans(ctx, store, &run.run_id, &pass.refusals) {
        eprintln!("horch ledger watch: the wait and run states were not recorded: {e:#}");
    }
    match watchdog::decision_wakes(store.conn(), &pass.decisions) {
        Ok(wakes) => {
            for wake in wakes {
                taskledger_wake::wake_as(ctx, store, run, |_| Ok(Some(wake)));
            }
        }
        Err(e) => eprintln!("horch ledger watch: the spawn decisions were not read: {e:#}"),
    }
}

pub fn reconcile_run(ctx: &RuntimeContext, store: &Store, run_id: &str) {
    let reconciled = auto_spawn::status(store.conn(), run_id)
        .and_then(|s| reconcile_spans(ctx, store, run_id, &s.active_refusals));
    if let Err(e) = reconciled {
        eprintln!("horch ledger: the wait and run states were not recorded: {e:#}");
    }
}

fn reconcile_spans(
    ctx: &RuntimeContext,
    store: &Store,
    run_id: &str,
    refusals: &[TaskRefusal],
) -> Result<()> {
    let run = runs::get(store.conn(), run_id)?;
    let root = Path::new(&run.project_root);
    let git = Git::new(&ctx.bins.harness.git);
    let tip = run
        .run_branch
        .as_deref()
        .and_then(|branch| git.rev(root, branch).ok());
    let observed = Observed {
        tip: tip.as_deref(),
        reviews: &active_reviews(&ctx.paths.state_root, root)?,
    };
    watchdog::reconcile_spans(store.conn(), run_id, refusals, &observed)
}

struct CliSpawn<'a> {
    ctx: &'a RuntimeContext,
}

fn output_within(
    mut command: std::process::Command,
    limit: Duration,
) -> std::io::Result<std::process::Output> {
    let (mut stdout, mut stderr) = (tempfile::tempfile()?, tempfile::tempfile()?);
    command
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn()?;
    let deadline = std::time::Instant::now() + limit;
    let Some(status) = process::wait_until(&mut child, deadline, Duration::from_millis(50))? else {
        process::kill_group(&mut child);
        child.wait()?;
        return Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("it did not end within {} s", limit.as_secs()),
        ));
    };
    Ok(std::process::Output {
        status,
        stdout: written(&mut stdout)?,
        stderr: written(&mut stderr)?,
    })
}

fn written(file: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.seek(std::io::SeekFrom::Start(0))?;
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl Spawner for CliSpawn<'_> {
    fn spawn(&self, request: &SpawnRequest<'_>) -> SpawnOutcome {
        let output = std::env::current_exe().and_then(|exe| {
            output_within(spawn_command(self.ctx, &exe, request), SPAWN_ENDS_WITHIN)
        });
        let output = match output {
            Ok(output) => output,
            Err(e) => {
                return SpawnOutcome::Failed {
                    reason: format!("running horch spawn: {e}"),
                }
            }
        };
        let outcome = spawn_outcome(
            output.status.code(),
            &String::from_utf8_lossy(&output.stdout),
            &String::from_utf8_lossy(&output.stderr),
        );
        match outcome {
            ReviewSpawn::Spawned { role, .. } => {
                self.recorded(request, role)
                    .unwrap_or_else(|e| SpawnOutcome::Failed {
                        reason: format!("reading the spawned worker: {e:#}"),
                    })
            }
            ReviewSpawn::Refused(line) => refused(request.pool, &line),
            ReviewSpawn::Failed(reason) => failed_launch(self.ctx, request.run, reason),
        }
    }
}

fn failed_launch(ctx: &RuntimeContext, run: &Run, reason: String) -> SpawnOutcome {
    let is_gone = run
        .workspace_id
        .as_deref()
        .is_some_and(|workspace| lists_no_workspace(&workspace_host(ctx, workspace), workspace));
    if is_gone {
        SpawnOutcome::WorkspaceGone { reason }
    } else {
        SpawnOutcome::Failed { reason }
    }
}

fn lists_no_workspace(herdr: &PaneHost, workspace: &str) -> bool {
    herdr
        .workspace_list()
        .is_ok_and(|open| open.iter().all(|w| w.workspace_id != workspace))
}

impl CliSpawn<'_> {
    fn recorded(&self, request: &SpawnRequest<'_>, role: String) -> Result<SpawnOutcome> {
        let store = taskledger::open(self.ctx)?;
        let worker = workers::of_run(store.conn(), &request.run.run_id)?
            .into_iter()
            .rev()
            .find(|w| w.target_task_id.as_deref() == Some(request.task_id))
            .context("the task ledger has no worker for the task")?;
        Ok(SpawnOutcome::Spawned {
            role: worker.role.unwrap_or(role),
            persona: worker.persona.unwrap_or_else(|| request.persona.into()),
            worker_id: worker.worker_id,
            substituted_from: worker.substituted_from,
        })
    }
}

fn refused(pool: &str, line: &str) -> SpawnOutcome {
    let pools = line
        .split_once("cannot start. ")
        .and_then(|(_, rest)| rest.split_once(" Options:"))
        .map_or(line, |(pools, _)| pools);
    SpawnOutcome::Refused {
        pool: pool.into(),
        reason: pools.into(),
    }
}

fn pane_to_split(ctx: &RuntimeContext, herdr: &PaneHost, workspace: &str) -> Option<String> {
    if herdr.backend() != Backend::Herdr {
        return None;
    }
    let panes = herdr.pane_list(workspace).ok()?;
    let orchestrator = Mailbox::under(&ctx.paths.state_root, workspace).pane_for("orchestrator");
    panes
        .iter()
        .find(|p| Some(&p.pane_id) == orchestrator.as_ref())
        .or(panes.first())
        .map(|p| p.pane_id.clone())
}

fn spawn_command(
    ctx: &RuntimeContext,
    exe: &Path,
    request: &SpawnRequest<'_>,
) -> std::process::Command {
    let run = request.run;
    let mut command = std::process::Command::new(exe);
    for key in PANE_IDENTITY_ENV {
        command.env_remove(key);
    }
    command.args(["spawn", request.persona, "--run", &run.slug]);
    let caller = ctx.herdr.workspace.as_ref().map(WorkspaceId::as_str);
    if let Some(workspace) = run.workspace_id.as_deref().or(caller) {
        let herdr = workspace_host(ctx, workspace);
        command
            .env("HORCH_WORKSPACE_ID", workspace)
            .env("HORCH_BACKEND", herdr.backend().as_str());
        if let Some(pane) = pane_to_split(ctx, &herdr, workspace) {
            command.args(["--from-pane", &pane]);
        }
    }
    command
        .current_dir(&run.project_root)
        .env("HORCH_PROJECT_DIR", &run.project_root)
        .env("HORCH_LEDGER_DB", &ctx.paths.ledger_db)
        .env("HORCH_NO_WATCHDOG", "1")
        .env("HORCH_INVOKED_BY", InvokedBy::HORCH)
        .env(CLAIM_TARGET_ENV, request.task_id)
        .stdin(std::process::Stdio::null());
    command
}

fn reconcile_at(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    now: &str,
    seen: &mut Option<Sighting>,
) {
    match watchdog::unclaimed_spawns(store.conn(), run, now) {
        Ok(late) => {
            for u in &late {
                let herdr = backend_host(ctx, u.worker.backend);
                let status = u
                    .worker
                    .pane_id
                    .as_deref()
                    .and_then(|id| herdr.pane_get(id).ok())
                    .and_then(|p| p.agent_status);
                taskledger_wake::wake_as(ctx, store, run, |tx| {
                    watchdog::flag_unclaimed(tx, run, u, status.as_deref())
                });
            }
        }
        Err(e) => eprintln!("horch ledger watch: the unclaimed-spawn read failed: {e:#}"),
    }
    taskledger_wake::wake_as(ctx, store, run, |tx| {
        watchdog::startable_rewake(tx, run, now, seen)
    });
    taskledger_wake::reconcile_lost(ctx, store, run, now);
}

fn orchestrator_at(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    now: &str,
    probe: &dyn orchestrator::Probe,
    launch: &dyn Fn(&orchestrator::Respawn) -> Result<()>,
) {
    let checked = match check_orchestrator(store, run, now, probe, &ctx.paths.state_root) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("horch ledger watch: the orchestrator check failed: {e:#}");
            return;
        }
    };
    match &checked.outcome {
        orchestrator::Outcome::Respawned(r) => {
            if let Err(e) = inherit_harness(store, r) {
                eprintln!("horch ledger watch: recording the respawn's harness failed: {e:#}");
            }
            if let Err(e) = launch(r) {
                eprintln!("horch ledger watch: the orchestrator respawn did not start: {e:#}");
                if let Err(e) = orchestrator::launch_failed(store.conn(), r, &format!("{e:#}")) {
                    eprintln!("horch ledger watch: recording the failed respawn failed: {e:#}");
                }
            }
        }
        orchestrator::Outcome::NotRespawned(why) => {
            eprintln!(
                "horch ledger watch: the orchestrator of run {} is gone; no respawn: {why}",
                run.slug
            );
        }
        _ => {}
    }
    taskledger_wake::drain_run(ctx, store, run, checked.wake_id.as_deref());
}

fn check_orchestrator(
    store: &mut Store,
    run: &Run,
    now: &str,
    probe: &dyn orchestrator::Probe,
    state_root: &Path,
) -> Result<orchestrator::Checked> {
    let mut known = KnownWorkspace {
        probe,
        answer: None,
        unanswered: RefCell::new(None),
    };
    let checked =
        store.immediate(|tx| orchestrator::check(tx, &run.run_id, now, &known, state_root))?;
    let Some(workspace) = known.unanswered.take() else {
        return Ok(checked);
    };
    let is_open = probe.workspace_open(&workspace);
    known.answer = Some((workspace, is_open));
    store.immediate(|tx| orchestrator::check(tx, &run.run_id, now, &known, state_root))
}

struct KnownWorkspace<'a> {
    probe: &'a dyn orchestrator::Probe,
    answer: Option<(String, Option<bool>)>,
    unanswered: RefCell<Option<String>>,
}

impl orchestrator::Probe for KnownWorkspace<'_> {
    fn lock(&self, workspace: &str) -> Lock {
        self.probe.lock(workspace)
    }

    fn alive(&self, pid: u32, started: Option<u64>) -> bool {
        self.probe.alive(pid, started)
    }

    fn workspace_open(&self, workspace: &str) -> Option<bool> {
        match &self.answer {
            Some((asked, is_open)) if asked == workspace => *is_open,
            _ => {
                self.unanswered.replace(Some(workspace.to_string()));
                None
            }
        }
    }
}

fn inherit_harness(store: &Store, r: &orchestrator::Respawn) -> Result<usize> {
    Ok(store.conn().execute(
        "UPDATE workers SET
             harness = coalesce(harness, (SELECT harness FROM workers WHERE worker_id = ?2)),
             model = coalesce(model, (SELECT model FROM workers WHERE worker_id = ?2))
         WHERE worker_id = ?1",
        [&r.new_worker_id, &r.old_worker_id],
    )?)
}

fn act_on(ctx: &RuntimeContext, store: &mut Store, run: &Run, c: &watchdog::Checked) {
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    if c.nudge {
        taskledger_wake::nudge_idle(ctx, run, who);
    }
    for wake in [watchdog::permission_wake(c), watchdog::notice_wake(c)]
        .into_iter()
        .flatten()
    {
        taskledger_wake::wake_as(ctx, store, run, |_| Ok(Some(wake)));
    }
    match c.verdict.as_str() {
        "dead" => reap_dead(ctx, store, run, c),
        "no_progress" if c.first_stall => {
            taskledger_wake::wake_for(ctx, store, run, &Cause::NoProgress(c));
        }
        "suspect" => {
            taskledger_wake::wake_for(ctx, store, run, &Cause::Suspect(c));
        }
        _ => {}
    }
}

fn reap_dead(ctx: &RuntimeContext, store: &mut Store, run: &Run, c: &watchdog::Checked) {
    let who = c.role.as_deref().unwrap_or(&c.worker_id);
    match watchdog::recheck_dead(store, run, &Live::Context(ctx), &c.worker_id) {
        Ok(None) => {}
        Ok(Some(alive)) => return act_on(ctx, store, run, &alive),
        Err(e) => {
            eprintln!("horch ledger watch: {who} is not reaped, the second look failed: {e:#}");
            return;
        }
    }
    let panes = HerdrPanes::new(ctx);
    let reaped = stop::reap(
        store,
        &c.worker_id,
        StopRequester::Watchdog,
        &c.note,
        &panes,
        &stop::Os,
        stop_grace(ctx),
    );
    match reaped {
        Ok(report) => taskledger_wake::after_reap(ctx, store, run, &report),
        Err(e) => eprintln!("horch ledger watch: reaping {who} failed: {e:#}"),
    }
}

pub fn watch(
    ctx: &RuntimeContext,
    mut store: Store,
    run: &Run,
    once: bool,
    force: bool,
    as_json: bool,
) -> Result<ExitCode> {
    let path = store.path().to_path_buf();
    let opened = std::fs::metadata(&path)
        .with_context(|| format!("reading the task ledger {}", path.display()))?;
    let ledger = FileAtPath::new(path, &opened);
    let _guard = take_lock(ctx, run)?;
    if once {
        let checked = pass(
            ctx,
            &mut store,
            run,
            force,
            &mut None,
            &mut Guard::default(),
        )?;
        print_checked(&checked, as_json)?;
        return Ok(ExitCode::SUCCESS);
    }
    watch_loop(ctx, &mut store, run, &ledger)
}

fn take_lock(ctx: &RuntimeContext, run: &Run) -> Result<horch_core::fsx::DirLockGuard> {
    if let Some(ms) = ctx
        .settings
        .faults
        .indexed("watchdog-start-ms")
        .and_then(|s| s.parse::<u64>().ok())
    {
        std::thread::sleep(Duration::from_millis(ms.min(120_000)));
    }
    if let Some(pid) = lock_held(ctx, run) {
        ensure!(
            pid == std::process::id(),
            "the watchdog of run {} already runs (PID {pid})",
            run.slug
        );
    }
    let Some(guard) = watchdog::lock(&lock_dir(ctx), &run.run_id)? else {
        bail!("the watchdog of run {} already runs", run.slug);
    };
    let exe = std::env::current_exe().ok().and_then(|p| exe_identity(&p));
    watchdog::record_exe(&guard, exe.as_ref())?;
    Ok(guard)
}

fn print_checked(checked: &[watchdog::Checked], as_json: bool) -> Result<()> {
    if as_json {
        output::println(&serde_json::to_string_pretty(checked)?);
        return Ok(());
    }
    if checked.is_empty() {
        output::println("No worker was due for a check.");
    }
    for c in checked {
        output::println(&format!(
            "{} {}: {} (round {}): {}",
            c.role.as_deref().unwrap_or(&c.worker_id),
            c.task.as_deref().unwrap_or("-"),
            c.verdict,
            c.round,
            c.note
        ));
    }
    Ok(())
}

fn watch_loop(
    ctx: &RuntimeContext,
    store: &mut Store,
    run: &Run,
    ledger: &FileAtPath,
) -> Result<ExitCode> {
    exit_between_passes();
    let mut seen = None;
    let mut guard = Guard::default();
    loop {
        if ledger.is_deleted_or_replaced() {
            return Ok(ExitCode::SUCCESS);
        }
        let run_now = runs::get(store.conn(), &run.run_id)?;
        if run_now.status != "active" || TERM.load(Ordering::SeqCst) {
            return Ok(ExitCode::SUCCESS);
        }
        let served = watchdog::spawn_demand(store.conn(), &run.run_id)?;
        if let Err(e) = pass(ctx, store, &run_now, false, &mut seen, &mut guard) {
            eprintln!("horch ledger watch: {e:#}");
        }
        let tick = (run_now.check_every_s / 10).clamp(1, watchdog::RECONCILE_S as i64) as u64;
        sleep_until_new_demand(store, run, &served, Duration::from_secs(tick));
    }
}

fn sleep_until_new_demand(store: &Store, run: &Run, served: &SpawnDemand, tick: Duration) {
    let until = std::time::Instant::now() + tick;
    while !TERM.load(Ordering::SeqCst) {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return;
        }
        sleep_unless_term(left.min(DEMAND_POLL));
        let demand = watchdog::spawn_demand(store.conn(), &run.run_id);
        if demand.is_ok_and(|demand| demand != *served) || is_gate_due(store, run) {
            return;
        }
    }
}

fn is_gate_due(store: &Store, run: &Run) -> bool {
    let now = horch_core::taskledger::util::now();
    let next = gates::next_deadline(store.conn(), run);
    next.is_ok_and(|deadline| deadline.is_some_and(|deadline| deadline <= now))
}

pub fn ensure(ctx: &RuntimeContext) {
    let Some((root, store, runs)) = quiet_runs(ctx) else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    for run in runs {
        match watchdog::holder(&lock_dir(ctx), &run.run_id) {
            Some(h) => keep_or_replace(ctx, &store, &run, &root, &h, &exe),
            None => restart(ctx, &store, &run, &root, &exe),
        }
    }
}

fn quiet_runs(ctx: &RuntimeContext) -> Option<(PathBuf, Store, Vec<Run>)> {
    if ctx.settings.watchdog_off || !ctx.paths.ledger_db.exists() {
        return None;
    }
    let Ok(root) = super::taskledger::project_root(ctx) else {
        return None;
    };
    let Ok(store) = taskledger::open(ctx) else {
        return None;
    };
    let Ok(all) = runs::of_project(store.conn(), &root) else {
        return None;
    };
    let active = all.into_iter().filter(|r| r.status == "active").collect();
    Some((root, store, active))
}

fn keep_or_replace(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    root: &Path,
    h: &watchdog::LockHolder,
    exe: &Path,
) {
    if h.binary_replaced() {
        replace(ctx, store, run, root, h, exe, true);
    }
}

fn restart(ctx: &RuntimeContext, store: &Store, run: &Run, root: &Path, exe: &Path) {
    if !watchdog::needs_restart(store.conn(), run).unwrap_or(false) {
        return;
    }
    if let Some(why) = foreign_ledger(ctx, run) {
        eprintln!(
            "horch: warning: the watchdog of run {} is not started: {why}",
            run.slug
        );
        return;
    }
    match start_detached(ctx, store, run, root, exe) {
        Ok(pid) => eprintln!(
            "horch: warning: the watchdog of run {} was not running; started it (PID {pid})",
            run.slug
        ),
        Err(e) => eprintln!(
            "horch: warning: could not start the watchdog of run {}: {e:#}",
            run.slug
        ),
    }
}

fn foreign_ledger(ctx: &RuntimeContext, run: &Run) -> Option<String> {
    ctx.paths
        .foreign_ledger()
        .or_else(|| unknown_workspace(ctx, run))
}

fn unknown_workspace(ctx: &RuntimeContext, run: &Run) -> Option<String> {
    let workspace = run.workspace_id.as_deref()?;
    let state_root = &ctx.paths.state_root;
    let is_known = Mailbox::under(state_root, workspace).exists();
    (ctx.paths.ledger_moved() && !is_known).then(|| {
        format!(
            "HORCH_LEDGER_DB names {}, but the state folder {} has no pane of workspace {workspace}, \
             so the ledger is a copy",
            ctx.paths.ledger_db.display(),
            state_root.display()
        )
    })
}

pub fn restart_if_stale(ctx: &RuntimeContext, installed: &Path) {
    if !ctx.paths.ledger_db.exists() {
        return;
    }
    let Ok(store) = taskledger::open(ctx) else {
        return;
    };
    let Ok(all) = watchdog::active_runs(store.conn()) else {
        return;
    };
    let want = exe_identity(installed);
    for run in all {
        if let Some(h) = watchdog::holder(&lock_dir(ctx), &run.run_id) {
            if is_stale(ctx, &h, want.as_ref()) {
                let root = PathBuf::from(&run.project_root);
                replace(ctx, &store, &run, &root, &h, installed, false);
            }
        }
    }
}

fn is_stale(
    ctx: &RuntimeContext,
    h: &watchdog::LockHolder,
    installed: Option<&horch_core::exeid::ExeIdentity>,
) -> bool {
    let is_kept = h
        .exe
        .as_ref()
        .is_some_and(|exe| super::versions::holds(ctx, Path::new(&exe.path)));
    !is_kept && h.runs_other_binary(installed)
}

fn replace(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    root: &Path,
    h: &watchdog::LockHolder,
    exe: &Path,
    as_warning: bool,
) {
    if let Err(e) = h.stop(stop_grace(ctx) + Duration::from_secs(5)) {
        eprintln!(
            "horch: warning: the watchdog of run {} (PID {}) runs another build of horch, but horch did not stop it: {e:#}",
            run.slug, h.pid
        );
        return;
    }
    let line = match start_detached(ctx, store, run, root, exe) {
        Ok(pid) => format!(
            "restarted the watchdog of run {} on {}: PID {} ran another build of horch, PID {pid} runs the new one",
            run.slug,
            exe.display(),
            h.pid
        ),
        Err(e) => {
            eprintln!(
                "horch: warning: stopped the old watchdog of run {}, but could not start a new one: {e:#}",
                run.slug
            );
            return;
        }
    };
    if as_warning {
        eprintln!("horch: warning: {line}");
    } else {
        output::println(&line);
    }
}

fn start_detached(
    ctx: &RuntimeContext,
    store: &Store,
    run: &Run,
    root: &Path,
    exe: &Path,
) -> Result<u32> {
    let log_path = ctx
        .paths
        .ledger_db
        .parent()
        .map(|p| p.join(format!("watchdog-{}.log", run.run_id)))
        .unwrap_or_else(|| PathBuf::from("watchdog.log"));
    let log = evidence::append_to_log(&log_path)?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["ledger", "watch", "--run", &run.run_id])
        .current_dir(root)
        .env("HORCH_PROJECT_DIR", root)
        .env("HORCH_LEDGER_DB", &ctx.paths.ledger_db)
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    if let Some(ws) = &run.workspace_id {
        cmd.env("HORCH_WORKSPACE_ID", ws);
    }
    let pid = horch_core::runtime::process::spawn_unattended(&mut cmd)?;
    if let Err(e) = watchdog::record_start(
        store.conn(),
        &run.run_id,
        pid,
        horch_core::procid::start_time(pid),
    ) {
        eprintln!(
            "horch: warning: the run {} did not record its new watchdog (PID {pid}): {e:#}",
            run.slug
        );
    }
    Ok(pid)
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::Live;
    use horch_core::taskledger::runs::{self, NewRun};
    use horch_core::taskledger::watchdog::{Observation, Observer};
    use horch_core::taskledger::workers::{self, NewWorker, Worker};
    use horch_core::taskledger::Store;
    use horch_core::workspace::PaneHost;
    use std::path::Path;
    use std::time::{Duration, UNIX_EPOCH};

    fn worker(dir: &Path) -> Worker {
        let mut store = Store::open(&dir.join("ledger.sqlite3")).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir, &new_run))
            .unwrap();
        let new_worker = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            ..Default::default()
        };
        let id = store
            .immediate(|tx| workers::insert(tx, &new_worker))
            .unwrap();
        workers::find(store.conn(), &id).unwrap().unwrap()
    }

    fn herdr(dir: &Path) -> PaneHost {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p1') echo '{\"result\":{\"pane\":{\"pane_id\":\"p1\",\"agent_status\":\"working\",\"state_change_seq\":7}}}' ;;\n\
             'pane read p1 --source visible') echo 'the visible text' ;;\n\
             'pane read p2 --source visible') echo 'only the screen' ;;\n\
             'pane get p3') echo '{\"result\":{\"pane\":{\"pane_id\":\"p3\",\"agent_status\":\"idle\",\"state_change_seq\":9}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        crate::test_support::herdr_at(&bin)
    }

    #[test]
    fn the_agent_is_alive_when_its_pid_runs_with_the_recorded_start_time() {
        let dir = tempfile::tempdir().unwrap();
        let live = Live::Fixed(herdr(dir.path()));
        let mut w = worker(dir.path());
        let me = std::process::id();
        let start = horch_core::procid::start_time(me).unwrap() as i64;
        let alive = |w: &Worker| live.observe(w).agent_alive;

        (w.agent_pid, w.agent_started) = (Some(me as i64), Some(start));
        assert!(alive(&w), "the pid and its start time match");
        w.agent_started = Some(start + 1);
        assert!(!alive(&w), "the pid runs, but it started at another time");
        w.agent_started = None;
        assert!(
            !alive(&w),
            "the pid runs, but a pid alone can name a reused pid"
        );
        w.agent_pid = Some(2_000_000_000);
        assert!(!alive(&w), "no process has this pid");
        (w.agent_pid, w.agent_started) = (None, Some(start));
        assert!(!alive(&w), "a start time without a pid");
        w.agent_started = None;
        assert!(!alive(&w), "no pid");
    }

    #[test]
    fn the_pane_and_the_screen_are_read_apart_and_only_for_a_worker_with_a_pane() {
        let dir = tempfile::tempdir().unwrap();
        let live = Live::Fixed(herdr(dir.path()));
        let mut w = worker(dir.path());
        let on = |w: &mut Worker, pane: Option<&str>| {
            w.pane_id = pane.map(str::to_string);
            live.observe(w)
        };

        assert_eq!(
            on(&mut w, Some("p1")),
            Observation {
                herdr_status: Some("working".into()),
                herdr_seq: Some(7),
                screen: Some("the visible text\n".into()),
                ..Default::default()
            }
        );
        assert_eq!(
            on(&mut w, Some("p2")),
            Observation {
                screen: Some("only the screen\n".into()),
                ..Default::default()
            },
            "a pane that cannot be read as a pane still has its screen"
        );
        assert_eq!(
            on(&mut w, Some("p3")),
            Observation {
                herdr_status: Some("idle".into()),
                herdr_seq: Some(9),
                ..Default::default()
            },
            "a pane whose screen cannot be read still has its status"
        );
        assert_eq!(on(&mut w, Some("p4")), Observation::default());
        assert_eq!(on(&mut w, None), Observation::default());
    }

    #[test]
    fn the_transcript_gives_its_size_and_the_time_it_was_written() {
        let dir = tempfile::tempdir().unwrap();
        let live = Live::Fixed(herdr(dir.path()));
        let mut w = worker(dir.path());
        let transcript = dir.path().join("transcript.jsonl");
        std::fs::write(&transcript, "12345").unwrap();
        let written = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&transcript)
            .unwrap()
            .set_modified(written)
            .unwrap();

        w.transcript_path = Some(transcript.to_string_lossy().into_owned());
        assert_eq!(
            live.observe(&w),
            Observation {
                transcript_bytes: Some(5),
                transcript_mtime: Some("2023-11-14T22:13:20Z".into()),
                ..Default::default()
            }
        );
        w.transcript_path = Some(
            dir.path()
                .join("missing.jsonl")
                .to_string_lossy()
                .into_owned(),
        );
        assert_eq!(live.observe(&w), Observation::default());
        w.transcript_path = None;
        assert_eq!(live.observe(&w), Observation::default());
    }

    #[test]
    fn hcb_10_watchdog_checks_a_worker_on_its_recorded_backend() {
        let dir = tempfile::tempdir().unwrap();
        let herdr_bin = dir.path().join("herdr");
        let hc_bin = dir.path().join("hc");
        let app_bin = dir.path().join("herdr-app");
        let sock = dir.path().join("default.sock");
        std::fs::write(&sock, b"").unwrap();

        assert!(crate::test_support::write_warmed(
            &herdr_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\necho herdr >> \"$(dirname \"$0\")/herdr_called\"\nexit 1\n",
            &["warm"],
        )
        .status
        .success());
        assert!(crate::test_support::write_warmed(
            &hc_bin,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
             case \"$1 $3\" in\n\
             'get t4') printf '{\"address\":\"t4\",\"state\":\"live\",\"labels\":{\"herdr.space\":\"sp1\"},\"status\":{\"app\":\"claude-code\",\"state\":\"working\"},\"status_ms\":77}\\n' ;;\n\
             'read ') printf 'hc screen text\\n' ;;\n\
             *) printf 'hc screen text\\n' ;;\n\
             esac\n",
            &["warm"],
        )
        .status
        .success());
        assert!(
            crate::test_support::write_warmed(&app_bin, "#!/bin/sh\nexit 0\n", &["warm"])
                .status
                .success()
        );

        let env = horch_core::runtime::MapEnv::new(dir.path())
            .with("HOME", &dir.path().to_string_lossy())
            .with("HORCH_HERDR_BIN", &herdr_bin.to_string_lossy())
            .with("HORCH_HC_BIN", &hc_bin.to_string_lossy())
            .with("HORCH_HERDR_APP_BIN", &app_bin.to_string_lossy())
            .with("HC_TERMINAL_SOCKET", &sock.to_string_lossy());
        let ctx = horch_core::runtime::RuntimeContext::from_env(&env).unwrap();
        assert_eq!(ctx.herdr.backend, horch_core::runtime::Backend::Herdr);

        let live = Live::Context(&ctx);
        let mut w = worker(dir.path());
        w.backend = horch_core::runtime::Backend::Hc;
        w.pane_id = Some("t4".into());

        let obs = live.observe(&w);
        assert_eq!(obs.herdr_status.as_deref(), Some("working"));
        assert_eq!(obs.herdr_seq, Some(77));
        assert_eq!(obs.screen.as_deref(), Some("hc screen text\n"));
        assert!(
            !dir.path().join("herdr_called").exists(),
            "watchdog must never ask herdr for an hc worker"
        );
    }
}

#[cfg(test)]
mod reconcile_tests {
    use std::path::Path;

    use horch_core::clock::civil::TimeDelta;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::{Actor, EventKind, ProgressSource};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::tasks::{self, NewTask};
    use horch_core::taskledger::workers::{self, NewWorker};

    use super::*;

    fn world() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap()),
        )
        .unwrap();
        let mut store = Store::open(&db).unwrap();
        let run = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("a", "a.md", "dev"),
                    Actor::Orchestrator,
                )?;
                Ok(run)
            })
            .unwrap();
        (dir, ctx, store, run)
    }

    fn at(t0: &DateTime<Utc>, secs: i64) -> String {
        horch_core::clock::stamp(*t0 + TimeDelta::seconds(secs))
    }

    fn rows(store: &Store, run: &Run, event: &str) -> Vec<String> {
        let mut stmt = store
            .conn()
            .prepare("SELECT text FROM outbox WHERE run_id = ?1 AND event = ?2 ORDER BY rowid")
            .unwrap();
        stmt.query_map([&run.run_id, event], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn waiting_at(command: &str) -> watchdog::Checked {
        watchdog::Checked {
            worker_id: "w-1".into(),
            role: Some("rust-developer-3".into()),
            task: Some("T-11".into()),
            verdict: "progress".into(),
            round: 0,
            note: String::new(),
            changed: false,
            first_stall: false,
            pane_id: Some("p-4".into()),
            nudge: false,
            permission: Some(command.into()),
            notice: None,
        }
    }

    fn with_notice(notice: watchdog::Notice) -> watchdog::Checked {
        watchdog::Checked {
            permission: None,
            notice: Some(notice),
            ..waiting_at("")
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_log_of_a_watchdog_is_never_written_through_a_link() {
        let (dir, ctx, store, run) = world();
        let other = dir.path().join("other.txt");
        std::fs::write(&other, "kept").unwrap();
        let log = dir.path().join(format!("watchdog-{}.log", run.run_id));
        std::os::unix::fs::symlink(&other, &log).unwrap();
        let echo = Path::new("/bin/echo");
        start_detached(&ctx, &store, &run, dir.path(), echo).unwrap_err();
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "kept");
    }

    #[test]
    fn a_usage_limit_wakes_the_orchestrator_once_for_each_time_without_progress() {
        let (_dir, ctx, mut store, run) = world();
        let limit_since = |since: &str| {
            with_notice(watchdog::Notice::UsageLimit {
                since: since.into(),
            })
        };
        for _ in 0..3 {
            act_on(&ctx, &mut store, &run, &limit_since("2026-01-01T10:00:00Z"));
        }
        let r = rows(&store, &run, "held");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("rust-developer-3 on T-11 is at a usage limit in pane p-4"));
        assert!(r[0].contains("for 6 h after its last progress"), "{r:?}");

        act_on(&ctx, &mut store, &run, &limit_since("2026-01-01T16:00:00Z"));
        assert_eq!(rows(&store, &run, "held").len(), 2);
    }

    #[test]
    fn fu_a29_a_permission_prompt_wakes_the_orchestrator_once_per_prompt() {
        let (_dir, ctx, mut store, run) = world();
        for _ in 0..3 {
            act_on(&ctx, &mut store, &run, &waiting_at("cargo build"));
        }
        let r = rows(&store, &run, "question");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("rust-developer-3 on T-11"), "{r:?}");
        assert!(r[0].contains("cargo build"), "{r:?}");

        act_on(&ctx, &mut store, &run, &waiting_at("cargo test"));
        assert_eq!(rows(&store, &run, "question").len(), 2);
    }

    fn stalled(verdict: &str) -> watchdog::Checked {
        watchdog::Checked {
            verdict: verdict.into(),
            round: 1,
            note: "no signal moved".into(),
            first_stall: true,
            permission: None,
            ..waiting_at("")
        }
    }

    #[test]
    fn a_first_stall_writes_a_held_wake_that_asks_for_an_update() {
        let (_dir, ctx, mut store, run) = world();
        act_on(&ctx, &mut store, &run, &stalled("no_progress"));
        assert_eq!(
            rows(&store, &run, "held"),
            [
                "[horch] NOTE: rust-developer-3 on T-11 shows no progress (no signal moved). \
                 The watchdog reaps it in about 20 min if nothing moves. \
                 Ask it for an update: horch tell rust-developer-3 \
                 \"[orchestrator] QUESTION: What is your status?\""
            ]
        );
    }

    #[test]
    fn a_suspect_worker_writes_a_held_wake_that_names_its_pane() {
        let (_dir, ctx, mut store, run) = world();
        act_on(&ctx, &mut store, &run, &stalled("suspect"));
        assert_eq!(
            rows(&store, &run, "held"),
            [
                "[horch] NOTE: rust-developer-3 on T-11 may be stuck in pane p-4: no signal moved. \
                 The watchdog reaps it at the next check unless something else moves."
            ]
        );
    }

    #[test]
    fn a_worker_that_horch_spawns_has_the_task_and_no_pane_identity() {
        let (_dir, ctx, store, run) = world();
        let run = Run {
            workspace_id: Some("w9".into()),
            ..run
        };
        let task = tasks::resolve(store.conn(), &run.run_id, "T-1").unwrap();
        let request = SpawnRequest {
            run: &run,
            task_id: &task.task_id,
            persona: "dev",
            pool: "claude",
        };
        let command = spawn_command(&ctx, Path::new("/horch"), &request);
        let argv: Vec<_> = command.get_args().collect();
        assert_eq!(argv, ["spawn", "dev", "--run", "r1"]);
        assert_eq!(command.get_current_dir(), Some(Path::new("/repo")));
        let env: std::collections::BTreeMap<_, _> = command
            .get_envs()
            .map(|(k, v)| (k.to_str().unwrap(), v.and_then(|v| v.to_str())))
            .collect();
        assert_eq!(env["HORCH_CLAIM_TARGET"], Some(task.task_id.as_str()));
        assert_eq!(env["HORCH_INVOKED_BY"], Some("horch"));
        assert_eq!(env["HORCH_WORKSPACE_ID"], Some("w9"));
        assert_eq!(env["HORCH_BACKEND"], Some("herdr"));
        for caller in ["HORCH_ROLE", "HORCH_WORKER_ID", "HERDR_PANE_ID"] {
            assert_eq!(env[caller], None, "{caller} is removed");
        }
    }

    #[test]
    fn a_spawn_splits_the_live_orchestrator_pane_or_else_another_pane() {
        let (dir, ctx, _store, _run) = world();
        let bin = dir.path().join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane list --workspace w9') echo '{\"result\":{\"panes\":[{\"pane_id\":\"p1\"},{\"pane_id\":\"p2\"}]}}' ;;\n\
             'pane list --workspace w8') echo '{\"result\":{\"panes\":[]}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let herdr = crate::test_support::herdr_at(&bin);
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w9");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        let orchestrator = mailbox.dir().join("orchestrator.id");
        std::fs::write(&orchestrator, "p2").unwrap();
        assert_eq!(pane_to_split(&ctx, &herdr, "w9").as_deref(), Some("p2"));
        std::fs::write(&orchestrator, "p7").unwrap();
        assert_eq!(pane_to_split(&ctx, &herdr, "w9").as_deref(), Some("p1"));
        assert_eq!(pane_to_split(&ctx, &herdr, "w8"), None);
    }

    #[test]
    fn a_workspace_is_gone_only_when_a_list_that_works_does_not_name_it() {
        let dir = tempfile::tempdir().unwrap();
        let herdr_that = |name: &str, answer: &str| {
            let bin = dir.path().join(name);
            let script = format!("#!/bin/sh\n[ \"$1\" = warm ] || {answer}\n");
            assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
                .status
                .success());
            crate::test_support::herdr_at(&bin)
        };
        let lists_w9 = herdr_that(
            "lists",
            "echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w9\"}]}}'",
        );
        assert!(!lists_no_workspace(&lists_w9, "w9"));
        assert!(lists_no_workspace(&lists_w9, "w8"));
        assert!(!lists_no_workspace(&herdr_that("fails", "exit 1"), "w8"));
    }

    #[test]
    fn a_refused_spawn_names_the_pool_of_its_request_and_its_state() {
        let line = "REFUSED: opus cannot start. claude exhausted (7d 100%). Options: wait, --force, or choose a teammate yourself.";
        assert_eq!(
            refused("claude", line),
            SpawnOutcome::Refused {
                pool: "claude".into(),
                reason: "claude exhausted (7d 100%).".into()
            }
        );
    }

    #[test]
    fn a_spawn_without_a_worker_row_for_the_task_is_an_error() {
        let (_dir, ctx, store, run) = world();
        let task = tasks::resolve(store.conn(), &run.run_id, "T-1").unwrap();
        let spawner = CliSpawn { ctx: &ctx };
        let request = SpawnRequest {
            run: &run,
            task_id: &task.task_id,
            persona: "dev",
            pool: "claude",
        };
        let e = spawner.recorded(&request, "dev-1".into()).unwrap_err();
        assert!(e.to_string().contains("no worker for the task"), "{e:#}");
    }

    #[test]
    fn trf_22_passes_every_30_s_write_1_rewake_per_board_state() {
        let (_dir, ctx, mut store, run) = world();
        let run = store
            .immediate(|tx| auto_spawn::pause(tx, &run.run_id, Actor::Operator, None))
            .unwrap();
        let t0 = horch_core::clock::now();
        let mut seen = None;
        for secs in (0..=600).step_by(watchdog::RECONCILE_S as usize) {
            reconcile_at(&ctx, &store, &run, &at(&t0, secs as i64), &mut seen);
        }
        let r = rows(&store, &run, "startable");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("no worker is on its way to them"), "{r:?}");
        assert!(r[0].contains("Spawn: dev x1."), "{r:?}");

        store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("b", "b.md", "dev"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
        for secs in [630, 660, 690, 720] {
            reconcile_at(&ctx, &store, &run, &at(&t0, secs), &mut seen);
        }
        assert_eq!(rows(&store, &run, "startable").len(), 1, "under 2 min");
        reconcile_at(&ctx, &store, &run, &at(&t0, 750), &mut seen);
        assert_eq!(rows(&store, &run, "startable").len(), 2);
    }

    struct Sleeper(std::process::Child);

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn working_worker(store: &mut Store, run: &Run) -> (Sleeper, String) {
        let agent = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let started = horch_core::procid::start_time(agent.id());
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            role: Some("dev-1".into()),
            ..Default::default()
        };
        let worker = store
            .immediate(|tx| {
                let worker = workers::insert(tx, &new)?;
                workers::agent_started(tx, &worker, agent.id(), started)?;
                tasks::claim(tx, &worker)?;
                Ok(worker)
            })
            .unwrap();
        (Sleeper(agent), worker)
    }

    fn judged_dead(store: &mut Store, run: &Run, worker: &str) -> watchdog::Checked {
        let one_round = Run {
            stall_rounds: 1,
            ..run.clone()
        };
        store
            .conn()
            .execute(
                "UPDATE workers SET claimed_at = ?2, last_progress_at = ?2 WHERE worker_id = ?1",
                [worker, "2026-01-01T00:00:00Z"],
            )
            .unwrap();
        let no_panes = crate::test_support::herdr_at(Path::new("/no/herdr"));
        let checked = watchdog::check_run(store, &one_round, &Live::Fixed(no_panes), false)
            .unwrap()
            .remove(0);
        assert_eq!(checked.verdict, "dead", "{checked:?}");
        checked
    }

    fn status_of(store: &Store, worker: &str) -> String {
        workers::get(store.conn(), worker).unwrap().status
    }

    #[test]
    fn a_worker_that_recovers_after_its_dead_verdict_is_not_reaped() {
        let (_dir, ctx, mut store, run) = world();
        let (_agent, worker) = working_worker(&mut store, &run);
        let checked = judged_dead(&mut store, &run, &worker);
        store
            .immediate(|tx| {
                let source = ProgressSource::Agent;
                workers::progress(tx, &worker, source, EventKind::Progress, "tests pass")
            })
            .unwrap();
        act_on(&ctx, &mut store, &run, &checked);
        assert_eq!(status_of(&store, &worker), "working");
        assert_eq!(rows(&store, &run, "reaped"), [""; 0]);
    }

    fn stalled_herdr(dir: &Path) -> RuntimeContext {
        let bin = dir.join("herdr");
        let script = "#!/bin/sh\n[ \"$1\" = warm ] || exec sleep 600\n";
        assert!(crate::test_support::write_warmed(&bin, script, &["warm"])
            .status
            .success());
        RuntimeContext::from_env(
            &MapEnv::new("/")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with(
                    "HORCH_LEDGER_DB",
                    dir.join("ledger.sqlite3").to_str().unwrap(),
                )
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HORCH_FAULT", "pane-answer-ms:200"),
        )
        .unwrap()
    }

    #[test]
    fn a_pane_host_that_does_not_answer_is_no_stall_and_is_told_once() {
        let (dir, _ctx, mut store, run) = world();
        let ctx = stalled_herdr(dir.path());
        let (_agent, worker) = working_worker(&mut store, &run);
        store
            .conn()
            .execute("UPDATE workers SET pane_id = 'p1'", [])
            .unwrap();
        let one_round = Run {
            stall_rounds: 1,
            ..run.clone()
        };
        let asked = std::time::Instant::now();
        for _ in 0..3 {
            let live = Live::Context(&ctx);
            let checked = watchdog::check_run(&mut store, &one_round, &live, true).unwrap();
            assert_eq!(checked[0].verdict, "no_progress", "{checked:?}");
            act_on(&ctx, &mut store, &one_round, &checked[0]);
        }
        assert!(
            asked.elapsed() < Duration::from_secs(300),
            "3 calls of 600 s"
        );
        assert_eq!(status_of(&store, &worker), "working");
        let told = rows(&store, &run, "held");
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].contains("does not answer"), "{told:?}");
    }

    #[test]
    fn a_pane_that_does_not_answer_is_never_recorded_as_gone() {
        let (dir, _ctx, mut store, run) = world();
        let ctx = stalled_herdr(dir.path());
        let (agent, worker) = working_worker(&mut store, &run);
        drop(agent);
        store
            .conn()
            .execute("UPDATE workers SET pane_id = 'p1'", [])
            .unwrap();
        let panes = HerdrPanes::new(&ctx);
        let by = StopRequester::Watchdog;
        let grace = Duration::ZERO;
        stop::reap(&mut store, &worker, by, "gone", &panes, &stop::Os, grace).unwrap();
        let pane_result: String = store
            .conn()
            .query_row("SELECT result FROM stops WHERE target = 'pane'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(pane_result, "error", "unknown is not already_gone");
    }

    #[test]
    fn a_slow_claim_in_a_pane_that_does_not_answer_keeps_its_worker() {
        let (dir, _ctx, mut store, run) = world();
        let ctx = stalled_herdr(dir.path());
        let me = std::process::id();
        let new = NewWorker {
            run_id: run.run_id.clone(),
            persona: "dev".into(),
            role: Some("dev-1".into()),
            ..Default::default()
        };
        let worker = store
            .immediate(|tx| {
                let worker = workers::insert(tx, &new)?;
                let started = horch_core::procid::start_time(me);
                workers::supervisor_started(tx, &worker, me, started)?;
                workers::agent_started(tx, &worker, me, started)?;
                tx.execute(
                    "UPDATE workers SET pane_id = 'p1', status = 'claiming',
                        started_at = '2026-01-01T00:00:00Z'",
                    [],
                )?;
                Ok(worker)
            })
            .unwrap();
        let asked = std::time::Instant::now();
        taskledger_wake::sweep_preclaim(&ctx, &mut store, &run);
        assert!(
            asked.elapsed() < Duration::from_secs(300),
            "1 call of 600 s"
        );
        assert_eq!(status_of(&store, &worker), "claiming");
        let told: String = store
            .conn()
            .query_row("SELECT group_concat(text) FROM outbox", [], |r| r.get(0))
            .unwrap();
        assert!(told.contains("unknown"), "{told}");
    }

    fn shell(script: &str) -> std::process::Command {
        let mut command = std::process::Command::new("sh");
        command
            .args(["-c", script])
            .stdin(std::process::Stdio::null());
        command
    }

    #[test]
    fn a_spawn_that_hangs_is_ended_with_its_children() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("pid");
        let script = format!("sleep 600 & echo $! > {}; wait", pidfile.display());
        let started = std::time::Instant::now();
        let ended = output_within(shell(&script), Duration::from_secs(30));
        assert_eq!(
            ended.map_err(|e| e.kind()).map(|o| o.status),
            Err(std::io::ErrorKind::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(300));
        let child: u32 = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while horch_core::procid::alive(child, None) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !horch_core::procid::alive(child, None),
            "PID {child} still runs"
        );
    }

    #[test]
    fn a_spawn_that_ends_gives_its_output_though_a_child_keeps_the_pipe() {
        let started = std::time::Instant::now();
        let script = "sleep 600 & echo spawned; echo why >&2; exit 3";
        let ended = output_within(shell(script), Duration::from_secs(120)).unwrap();
        assert!(started.elapsed() < Duration::from_secs(300));
        assert_eq!(ended.status.code(), Some(3));
        assert_eq!(ended.stdout, b"spawned\n");
        assert_eq!(ended.stderr, b"why\n");
    }

    #[test]
    fn a_worker_that_stays_silent_after_its_dead_verdict_is_reaped() {
        let (_dir, ctx, mut store, run) = world();
        let (_agent, worker) = working_worker(&mut store, &run);
        let checked = judged_dead(&mut store, &run, &worker);
        act_on(&ctx, &mut store, &run, &checked);
        assert_eq!(status_of(&store, &worker), "incomplete");
    }

    #[test]
    fn trf_23_passes_flag_a_spawned_worker_with_no_claim_once() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let id = store
            .immediate(|tx| {
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: "dev".into(),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let mut seen = None;
        for secs in (0..=600).step_by(watchdog::RECONCILE_S as usize) {
            store
                .conn()
                .execute(
                    "UPDATE workers SET status = 'claiming', spawned_at = ?2, last_checkin_at = ?3 WHERE worker_id = ?1",
                    [&id, &at(&t0, 0), &at(&t0, secs as i64)],
                )
                .unwrap();
            reconcile_at(&ctx, &store, &run, &at(&t0, secs as i64), &mut seen);
            let flags = rows(&store, &run, "unclaimed-spawn");
            assert_eq!(
                flags.len(),
                usize::from(secs >= 180),
                "at {secs} s: {flags:?}"
            );
        }
        let flags = rows(&store, &run, "unclaimed-spawn");
        assert!(
            flags[0].contains("has not claimed a task in 180s"),
            "{flags:?}"
        );
        assert!(flags[0].contains("herdr status unknown"), "{flags:?}");
        assert!(
            rows(&store, &run, "startable").is_empty(),
            "a claiming worker is on its way to the task"
        );
    }
}

#[cfg(test)]
mod trf_51_tests {
    use std::path::Path;

    use horch_core::clock::civil::TimeDelta;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::{Actor, TaskKind};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::tasks::{self, GateAnswer, GateSpec, NewTask, Task};
    use horch_core::taskledger::workers::{self, NewWorker};

    use super::*;

    fn world() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap()),
        )
        .unwrap();
        let mut store = Store::open(&db).unwrap();
        let run = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        ..Default::default()
                    },
                )?;
                tasks::add(
                    tx,
                    &run,
                    &NewTask::work("a", "a.md", "dev"),
                    Actor::Orchestrator,
                )?;
                let mut b = NewTask::work("b", "b.md", "dev");
                b.blocked_by = vec!["T-1".into()];
                tasks::add(tx, &run, &b, Actor::Orchestrator)?;
                Ok(run)
            })
            .unwrap();
        worker(&mut store, &run, "other", "other-1");
        (dir, ctx, store, run)
    }

    fn worker(store: &mut Store, run: &Run, persona: &str, role: &str) -> String {
        let id = store
            .immediate(|tx| {
                workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        persona: persona.into(),
                        role: Some(role.into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'working', claimed_at = ?2, last_checkin_at = ?2
                 WHERE worker_id = ?1",
                [&id, &horch_core::taskledger::util::now()],
            )
            .unwrap();
        id
    }

    fn at(t0: &DateTime<Utc>, secs: i64) -> String {
        horch_core::clock::stamp(*t0 + TimeDelta::seconds(secs))
    }

    fn pass(ctx: &RuntimeContext, store: &Store, run: &Run, now: &str) {
        reconcile_at(ctx, store, run, now, &mut None);
    }

    fn rows(store: &Store, run: &Run, event: &str) -> Vec<String> {
        let mut stmt = store
            .conn()
            .prepare("SELECT text FROM outbox WHERE run_id = ?1 AND event = ?2 ORDER BY rowid")
            .unwrap();
        stmt.query_map([&run.run_id, event], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn task(store: &Store, run: &Run, short: &str) -> Task {
        tasks::resolve(store.conn(), &run.run_id, short).unwrap()
    }

    fn set(store: &Store, sql: &str, id: &str) {
        store.conn().execute(sql, [id]).unwrap();
    }

    fn unrelated_change(store: &mut Store, run: &Run) {
        store
            .immediate(|tx| {
                tasks::add(
                    tx,
                    run,
                    &NewTask::work("z", "z.md", "dev"),
                    Actor::Orchestrator,
                )
            })
            .unwrap();
    }

    #[test]
    fn a_due_gate_ends_the_sleep_of_the_watchdog() {
        let (_dir, _ctx, mut store, run) = world();
        let mut gated = NewTask::work("g", "g.md", "dev");
        gated.gate = Some(GateSpec {
            question: "Go?".into(),
            default: Some(GateAnswer::Yes),
            timeout_s: Some(5),
        });
        store
            .immediate(|tx| tasks::add(tx, &run, &gated, Actor::Orchestrator))
            .unwrap();
        assert!(!is_gate_due(&store, &run), "no pass opened the gate");
        gates::open_ready(&store, &run, "2031-01-01T10:00:00Z").unwrap();
        assert!(!is_gate_due(&store, &run), "the time did not end");
        store
            .conn()
            .execute(
                "UPDATE task_gates SET deadline_at = '2020-01-01T00:00:00Z'",
                [],
            )
            .unwrap();
        let served = watchdog::spawn_demand(store.conn(), &run.run_id).unwrap();
        let start = std::time::Instant::now();
        sleep_until_new_demand(&store, &run, &served, Duration::from_secs(60));
        assert!(start.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn trf_51_a_lost_settled_wake_is_written_once() {
        let (_dir, ctx, store, run) = world();
        let t0 = horch_core::clock::now();
        pass(&ctx, &store, &run, &at(&t0, 0));
        assert!(rows(&store, &run, "settled").is_empty(), "not settled");
        for t in ["T-1", "T-2"] {
            let id = task(&store, &run, t).task_id;
            set(
                &store,
                "UPDATE tasks SET status = 'done', finished_at = updated_at WHERE task_id = ?1",
                &id,
            );
        }

        pass(&ctx, &store, &run, &at(&t0, 30));
        let r = rows(&store, &run, "settled");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("All tasks are done"), "{r:?}");
        pass(&ctx, &store, &run, &at(&t0, 60));
        taskledger_wake::after_done(&ctx, &store, &run);
        assert_eq!(rows(&store, &run, "settled").len(), 1, "1 row per settle");
    }

    #[test]
    fn trf_51_a_lost_reviews_in_wake_is_written_once() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let author = worker(&mut store, &run, "dev", "dev-1");
        let parent = task(&store, &run, "T-1");
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = 'running', current_worker_id = ?2 WHERE task_id = ?1",
                [&parent.task_id, &author],
            )
            .unwrap();
        store
            .conn()
            .execute(
                "INSERT INTO task_steps (task_id, worker_id, seq, name, status)
                 VALUES (?1, ?2, 2, 'code-sweep', 'running')",
                [&parent.task_id, &author],
            )
            .unwrap();
        let mut review = NewTask::work("review", "review.md", "rev");
        review.kind = TaskKind::Review;
        review.parent_task_id = Some(parent.task_id.clone());
        let review = store
            .immediate(|tx| tasks::add(tx, &run, &review, Actor::Orchestrator))
            .unwrap();
        pass(&ctx, &store, &run, &at(&t0, 0));
        assert!(
            rows(&store, &run, "reviews-in").is_empty(),
            "a review is open"
        );
        store
            .conn()
            .execute(
                "UPDATE tasks SET status = 'done', finished_at = ?2 WHERE task_id = ?1",
                [&review.task_id, &at(&t0, 10)],
            )
            .unwrap();

        pass(&ctx, &store, &run, &at(&t0, 40));
        assert!(
            rows(&store, &run, "reviews-in").is_empty(),
            "the direct path has {} s",
            watchdog::REVIEWS_IN_AFTER_S
        );
        pass(&ctx, &store, &run, &at(&t0, 70));
        let r = rows(&store, &run, "reviews-in");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("The reviews of T-1 are in"), "{r:?}");
        assert!(r[0].contains("horch tell dev-1"), "{r:?}");

        unrelated_change(&mut store, &run);
        pass(&ctx, &store, &run, &at(&t0, 100));
        taskledger_wake::reviews_in(&ctx, &store, &run, "T-1", "dev-1");
        assert_eq!(rows(&store, &run, "reviews-in").len(), 1);
    }

    #[test]
    fn trf_51_a_lost_cancelled_wake_is_written_once() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let a = task(&store, &run, "T-1");
        store
            .immediate(|tx| tasks::cancel(tx, &a, "not needed"))
            .unwrap();

        pass(&ctx, &store, &run, &at(&t0, 0));
        let r = rows(&store, &run, "cancelled");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("T-1 was cancelled. T-2 wait for it"), "{r:?}");

        unrelated_change(&mut store, &run);
        pass(&ctx, &store, &run, &at(&t0, 30));
        let waiting = tasks::dependents(store.conn(), &a.task_id).unwrap();
        taskledger_wake::stalled_dependents(&ctx, &store, &run, "T-1", &waiting);
        assert_eq!(rows(&store, &run, "cancelled").len(), 1);
    }

    #[test]
    fn trf_51_a_lost_parked_blocker_wake_is_written_once() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let a = task(&store, &run, "T-1");
        set(
            &store,
            "UPDATE tasks SET status = 'queued', held_reason = 'unlanded', attempts = 1
             WHERE task_id = ?1",
            &a.task_id,
        );

        pass(&ctx, &store, &run, &at(&t0, 0));
        let r = rows(&store, &run, "held");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(r[0].contains("T-2 waits: T-1 is parked unlanded"), "{r:?}");

        unrelated_change(&mut store, &run);
        pass(&ctx, &store, &run, &at(&t0, 30));
        let waiting = tasks::dependents(store.conn(), &a.task_id).unwrap();
        taskledger_wake::stalled_dependents(&ctx, &store, &run, "T-1", &waiting);
        assert_eq!(rows(&store, &run, "held").len(), 1);
    }

    #[test]
    fn trf_51_a_lost_held_attempt_question_is_written_once() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let a = task(&store, &run, "T-1");
        set(
            &store,
            "UPDATE tasks SET status = 'queued', held_reason = '3 attempts failed', attempts = 3
             WHERE task_id = ?1",
            &a.task_id,
        );

        pass(&ctx, &store, &run, &at(&t0, 0));
        let r = rows(&store, &run, "held");
        assert_eq!(r.len(), 1, "{r:?}");
        assert!(
            r[0].contains("QUESTION: T-1 is held: 3 attempts failed"),
            "{r:?}"
        );

        unrelated_change(&mut store, &run);
        pass(&ctx, &store, &run, &at(&t0, 30));
        assert_eq!(rows(&store, &run, "held").len(), 1);
    }
}

#[cfg(test)]
mod orchestrator_tests {
    use std::cell::Cell;

    use horch_core::clock::civil::TimeDelta;
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::model::WorkerKind;
    use horch_core::taskledger::orchestrator::{Holder, Probe, Respawn};
    use horch_core::taskledger::runs::NewRun;
    use horch_core::taskledger::workers::{self, NewWorker};

    use super::*;

    struct Dead;

    impl Probe for Dead {
        fn lock(&self, _: &str) -> Lock {
            Lock::Free
        }
        fn alive(&self, _: u32, _: Option<u64>) -> bool {
            false
        }
        fn workspace_open(&self, _: &str) -> Option<bool> {
            Some(true)
        }
    }

    struct Held;

    impl Probe for Held {
        fn lock(&self, _: &str) -> Lock {
            Lock::Held(Holder {
                pid: 31,
                started: Some(3),
            })
        }
        fn alive(&self, _: u32, _: Option<u64>) -> bool {
            true
        }
        fn workspace_open(&self, _: &str) -> Option<bool> {
            Some(true)
        }
    }

    fn world() -> (tempfile::TempDir, RuntimeContext, Store, Run) {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(
            &MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap()),
        )
        .unwrap();
        let mut store = Store::open(&db).unwrap();
        let run = store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    Path::new("/repo"),
                    &NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                let id = workers::insert(
                    tx,
                    &NewWorker {
                        run_id: run.run_id.clone(),
                        kind: Some(WorkerKind::Orchestrator),
                        persona: "orchestrator".into(),
                        role: Some("orchestrator".into()),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                tx.execute(
                    "UPDATE workers SET status = 'working', agent_pid = 4242, agent_started = 1
                     WHERE worker_id = ?1",
                    [&id],
                )?;
                runs::set_orchestrator(tx, &run.run_id, &id)?;
                Ok(run)
            })
            .unwrap();
        (dir, ctx, store, run)
    }

    fn at(t0: &DateTime<Utc>, secs: i64) -> String {
        horch_core::clock::stamp(*t0 + TimeDelta::seconds(secs))
    }

    fn registered(store: &Store, run: &Run) {
        let id = runs::get(store.conn(), &run.run_id)
            .unwrap()
            .orchestrator_worker_id
            .unwrap();
        store
            .conn()
            .execute(
                "UPDATE workers SET status = 'working', agent_pid = 5000, agent_started = 2
                 WHERE worker_id = ?1",
                [&id],
            )
            .unwrap();
    }

    fn current(store: &Store, run: &Run) -> workers::Worker {
        let id = runs::get(store.conn(), &run.run_id)
            .unwrap()
            .orchestrator_worker_id
            .unwrap();
        workers::get(store.conn(), &id).unwrap()
    }

    fn herdr_that_waits_for(go: &Path, asked: &Path) -> PaneHost {
        let bin = go.with_file_name("herdr");
        let script = format!(
            "#!/bin/sh\n\
             [ \"$1\" = warm ] && exit 0\n\
             : > '{}'\n\
             n=0; while [ ! -e '{}' ] && [ $n -lt 6000 ]; do sleep 0.01; n=$((n+1)); done\n\
             echo '{{\"result\":{{\"workspaces\":[{{\"workspace_id\":\"w1\"}}]}}}}'\n",
            asked.display(),
            go.display()
        );
        let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
        assert!(warm.status.success());
        crate::test_support::herdr_at(&bin)
    }

    fn write_once_it_exists(asked: &Path, ledger: &Path) -> Result<()> {
        let end = std::time::Instant::now() + Duration::from_secs(60);
        while !asked.exists() {
            ensure!(std::time::Instant::now() < end, "horch never asked Herdr");
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut other = Store::open(ledger)?;
        other.wait_for_lock(Duration::from_secs(1))?;
        other.immediate(|_| Ok(()))
    }

    #[test]
    fn another_writer_does_not_wait_while_a_slow_herdr_lists_its_workspaces() {
        let (dir, ctx, mut store, run) = world();
        let (asked, go) = (dir.path().join("asked"), dir.path().join("go"));
        let herdr = herdr_that_waits_for(&go, &asked);
        let open = |ws: &str| Some(!lists_no_workspace(&herdr, ws));
        let probe = orchestrator::Os {
            lock_dir: dir.path(),
            herdr_open: &open,
        };
        let launched = Cell::new(0);
        let launch = |_: &Respawn| {
            launched.set(launched.get() + 1);
            Ok(())
        };
        let ledger = store.path().to_path_buf();
        let now = at(&horch_core::clock::now(), 0);
        let written = std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let written = write_once_it_exists(&asked, &ledger);
                std::fs::write(&go, "").unwrap();
                written
            });
            orchestrator_at(&ctx, &mut store, &run, &now, &probe, &launch);
            writer.join().unwrap()
        });
        written.unwrap();
        assert_eq!(launched.get(), 1, "the answer of Herdr still counts");
    }

    #[test]
    fn trf_45_a_respawned_orchestrator_row_keeps_the_harness() {
        let (_dir, ctx, store, run) = world();
        let old = current(&store, &run).worker_id;
        store
            .conn()
            .execute(
                "UPDATE workers SET harness = 'codex', model = 'gpt-6.2-sol' WHERE worker_id = ?1",
                [&old],
            )
            .unwrap();
        let seen = RefCell::new(None);
        let launch = |r: &Respawn| {
            let w = workers::get(store.conn(), &r.new_worker_id).unwrap();
            *seen.borrow_mut() = Some((w.harness, w.model));
            Ok(())
        };
        orchestrator_at(
            &ctx,
            &mut Store::open(store.path()).unwrap(),
            &run,
            &at(&horch_core::clock::now(), 0),
            &Dead,
            &launch,
        );
        let new = current(&store, &run);
        assert_ne!(new.worker_id, old);
        assert_eq!(new.harness.as_deref(), Some("codex"));
        assert_eq!(new.model.as_deref(), Some("gpt-6.2-sol"));
        assert_eq!(
            seen.into_inner(),
            Some((Some("codex".to_string()), Some("gpt-6.2-sol".to_string())))
        );
    }

    #[test]
    fn trf_38_a_pass_starts_the_respawn_of_a_dead_orchestrator() {
        let (_dir, ctx, mut store, run) = world();
        let launched = RefCell::new(Vec::<Respawn>::new());
        let launch = |r: &Respawn| {
            launched.borrow_mut().push(r.clone());
            Ok(())
        };
        orchestrator_at(
            &ctx,
            &mut store,
            &run,
            &at(&horch_core::clock::now(), 0),
            &Dead,
            &launch,
        );
        let launched = launched.into_inner();
        assert_eq!(launched.len(), 1);
        let r = &launched[0];
        assert_eq!(
            (r.slug.as_str(), r.workspace_id.as_str(), r.number),
            ("r1", "w1", 1)
        );
        let wake: String = store
            .conn()
            .query_row(
                "SELECT text FROM outbox WHERE run_id = ?1 AND event = 'orchestrator-respawned'",
                [&run.run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            wake.contains("/state/handoffs/w1/orchestrator-whats-next.md"),
            "{wake}"
        );
        assert!(wake.contains("ai_docs/plans/r1/decisions.md"), "{wake}");
        assert!(wake.contains("horch ledger status"), "{wake}");
    }

    #[test]
    fn trf_38_a_failed_respawn_launch_is_recorded_and_still_counts() {
        let (_dir, ctx, mut store, run) = world();
        let tries = RefCell::new(Vec::new());
        let t0 = horch_core::clock::now();
        for secs in (0..=1800).step_by(watchdog::RECONCILE_S as usize) {
            let launch = |r: &Respawn| {
                tries.borrow_mut().push((secs, r.number));
                anyhow::bail!("herdr is down")
            };
            orchestrator_at(
                &ctx,
                &mut store,
                &run,
                &at(&t0, secs as i64),
                &Dead,
                &launch,
            );
        }
        assert_eq!(tries.into_inner(), vec![(0, 1), (600, 2), (1200, 3)]);
        let new = current(&store, &run);
        assert_eq!(new.status, "launch_failed");
        assert!(
            new.end_reason.unwrap().contains("used its 3 respawns"),
            "the last respawn ends the pending row"
        );
        let failed: i64 = store
            .conn()
            .query_row(
                "SELECT count(*) FROM events WHERE run_id = ?1
                 AND text LIKE 'Orchestrator respawn % did not start: herdr is down'",
                [&run.run_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(failed, 3);
        assert_eq!(
            orchestrator::guard(store.conn(), &run.run_id)
                .unwrap()
                .respawns,
            3
        );
    }

    #[test]
    fn trf_38_crash_before_launch_is_retried_on_the_next_pass() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let checked = store
            .immediate(|tx| {
                orchestrator::check(tx, &run.run_id, &at(&t0, 0), &Dead, &ctx.paths.state_root)
            })
            .unwrap();
        let orchestrator::Outcome::Respawned(first) = checked.outcome else {
            panic!("{:?}", checked.outcome)
        };
        let pending = current(&store, &run);
        assert_eq!(
            (pending.status.as_str(), pending.agent_pid),
            ("spawning", None),
            "no lock holder seen: the row is launch-pending"
        );

        let launched = RefCell::new(Vec::<(u64, Respawn)>::new());
        for secs in (30..=900).step_by(watchdog::RECONCILE_S as usize) {
            let launch = |r: &Respawn| {
                launched.borrow_mut().push((secs, r.clone()));
                Ok(())
            };
            orchestrator_at(
                &ctx,
                &mut store,
                &run,
                &at(&t0, secs as i64),
                &Dead,
                &launch,
            );
            if !launched.borrow().is_empty() {
                break;
            }
        }
        let launched = launched.into_inner();
        assert_eq!(launched.len(), 1);
        let (secs, r) = &launched[0];
        assert_eq!(*secs, orchestrator::RESPAWN_EVERY_S as u64);
        assert_eq!(r.number, 2);
        assert_eq!(r.new_worker_id, first.new_worker_id);
        assert_eq!(r.old_worker_id, first.old_worker_id);
        assert_eq!(r.slug, "r1");

        let none = |_: &Respawn| anyhow::bail!("no launch while the holder lives");
        orchestrator_at(&ctx, &mut store, &run, &at(&t0, 930), &Held, &none);
        let live = current(&store, &run);
        assert_eq!(live.worker_id, first.new_worker_id);
        assert_eq!(
            (live.status.as_str(), live.agent_pid),
            ("working", Some(31))
        );
        assert!(live.started_at.is_some());
    }

    #[test]
    fn trf_38_failed_launch_keeps_the_remaining_budget() {
        let (_dir, ctx, mut store, run) = world();
        let t0 = horch_core::clock::now();
        let fail = |_: &Respawn| anyhow::bail!("herdr is down");
        orchestrator_at(&ctx, &mut store, &run, &at(&t0, 0), &Dead, &fail);
        let pending = current(&store, &run);
        assert_eq!(pending.status, "spawning", "a failed launch stays pending");
        assert_eq!(
            orchestrator::guard(store.conn(), &run.run_id)
                .unwrap()
                .respawns,
            1
        );

        let launched = RefCell::new(Vec::new());
        for secs in (30..=1200).step_by(watchdog::RECONCILE_S as usize) {
            let launch = |r: &Respawn| {
                launched.borrow_mut().push((secs, r.number));
                Ok(())
            };
            orchestrator_at(
                &ctx,
                &mut store,
                &run,
                &at(&t0, secs as i64),
                &Dead,
                &launch,
            );
            if !launched.borrow().is_empty() {
                orchestrator_at(
                    &ctx,
                    &mut store,
                    &run,
                    &at(&t0, secs as i64 + 30),
                    &Held,
                    &fail,
                );
                break;
            }
        }
        assert_eq!(launched.into_inner(), vec![(600, 2)]);
        let live = current(&store, &run);
        assert_eq!(live.worker_id, pending.worker_id);
        assert_eq!(live.status, "working");
        let g = orchestrator::guard(store.conn(), &run.run_id).unwrap();
        assert_eq!(g.respawns, 2, "1 respawn of 3 remains");
    }

    #[test]
    fn trf_39_a_pass_after_fleet_stop_launches_nothing() {
        let (_dir, ctx, mut store, run) = world();
        orchestrator::record_stop(store.conn(), &run.run_id).unwrap();
        let count = Cell::new(0);
        let launch = |_: &Respawn| {
            count.set(count.get() + 1);
            Ok(())
        };
        let t0 = horch_core::clock::now();
        for secs in (0..=1200).step_by(watchdog::RECONCILE_S as usize) {
            orchestrator_at(
                &ctx,
                &mut store,
                &run,
                &at(&t0, secs as i64),
                &Dead,
                &launch,
            );
        }
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn trf_40_passes_every_30_s_respawn_at_most_once_per_10_min_and_3_times() {
        let (_dir, ctx, mut store, run) = world();
        let times = RefCell::new(Vec::new());
        let t0 = horch_core::clock::now();
        for secs in (0..=3600).step_by(watchdog::RECONCILE_S as usize) {
            let launch = |_: &Respawn| {
                times.borrow_mut().push(secs);
                Ok(())
            };
            orchestrator_at(
                &ctx,
                &mut store,
                &run,
                &at(&t0, secs as i64),
                &Dead,
                &launch,
            );
            registered(&store, &run);
        }
        assert_eq!(times.into_inner(), vec![0, 600, 1200]);
        let board = horch_core::taskledger::status::render(
            &horch_core::taskledger::status::report(
                store.conn(),
                &runs::get(store.conn(), &run.run_id).unwrap(),
            )
            .unwrap(),
        );
        assert!(board.contains("Orchestrator: respawned 3 of 3"), "{board}");
    }
}

#[cfg(all(test, unix))]
mod child_tests {
    use horch_core::runtime::MapEnv;
    use horch_core::taskledger::runs::NewRun;

    use super::super::mail::testkit::{assert_couriers_are_reaped, courier_that_ends_at_once};
    use super::*;

    fn world(dir: &Path) -> (RuntimeContext, Store, Run) {
        let db = dir.join("ledger.sqlite3");
        let no_herdr = dir.join("no-herdr");
        let ctx = RuntimeContext::from_env(&MapEnv {
            exe: Some(courier_that_ends_at_once(dir)),
            ..MapEnv::new("/")
                .with("HORCH_STATE_DIR", dir.to_str().unwrap())
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", no_herdr.to_str().unwrap())
        })
        .unwrap();
        let mut store = Store::open(&db).unwrap();
        let new_run = NewRun {
            slug: "r1".into(),
            workspace_id: Some("w1".into()),
            ..Default::default()
        };
        let run = store
            .immediate(|tx| runs::create(tx, dir, &new_run))
            .unwrap();
        (ctx, store, run)
    }

    #[test]
    fn a_pass_during_another_drain_leaves_no_defunct_courier() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut store, run) = world(dir.path());
        let other_drain = std::fs::File::create(dir.path().join("ledger.sqlite3.outbox.lock"));
        let other_drain = other_drain.unwrap();
        other_drain.lock().unwrap();
        for _ in 0..2 {
            pass(
                &ctx,
                &mut store,
                &run,
                false,
                &mut None,
                &mut Guard::default(),
            )
            .unwrap();
        }
        assert_couriers_are_reaped(dir.path(), 2);
    }

    #[test]
    fn an_install_restarts_a_watchdog_on_another_build_but_not_one_on_a_kept_copy() {
        use horch_core::exeid::ExeIdentity;
        let dir = tempfile::tempdir().unwrap();
        let (ctx, _store, _run) = world(dir.path());
        let kept = super::super::versions::root(&ctx).join("0.0.1-0/horch");
        let holder = |path: &Path| watchdog::LockHolder {
            pid: 1,
            started: Some(1),
            exe: Some(ExeIdentity {
                path: path.to_string_lossy().into_owned(),
                len: 1,
                mtime_ns: 1,
            }),
            recent: true,
        };
        let installed = ExeIdentity {
            path: dir.path().join("bin/horch").to_string_lossy().into_owned(),
            len: 2,
            mtime_ns: 2,
        };

        assert!(is_stale(
            &ctx,
            &holder(&dir.path().join("bin/horch")),
            Some(&installed)
        ));
        assert!(!is_stale(&ctx, &holder(&kept), Some(&installed)));
    }
}
