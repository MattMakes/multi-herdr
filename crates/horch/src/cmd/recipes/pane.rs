use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use horch::project::project_facts;
use horch_core::execution::store::session_db;
use horch_core::execution::{records, SessionMode};
use horch_core::harness::launch::{self, DiscoveryTarget, LaunchRequest};
use horch_core::harness::HarnessKind;
use horch_core::ids::SessionId;
use horch_core::messaging::mailbox::Mailbox;
use horch_core::prompts;
use horch_core::roster::{ExecRule, Roster, Teammate};
use horch_core::runtime::RuntimeContext;
use horch_core::taskledger::model::{VerifyProfile, WorkerStatus, VERIFY_ENV};
use horch_core::taskledger::orchestrator::{self, By, Seat};
use horch_core::taskledger::presence::{self, Evidence};
use horch_core::taskledger::{runs, takeover, workers};
use horch_core::telemetry::readers::{locate, Located};
use horch_core::usage::Locations;
use horch_core::workspace::PaneHost;
use serde::{Deserialize, Serialize};

use super::respawn::{hold_orchestrator_lock, respawn_handoff, respawn_setting};
use super::{
    verify_briefing, verify_setting, FleetOptions, PaneKind, AUTO_MERGE_ENV, MERGE_METHOD_ENV,
};
use crate::cmd::taskledger_claim::{self, Launch};

#[derive(Debug, Clone, Default)]
pub struct PaneIdentity {
    pub record_id: Option<String>,
    pub session_id: Option<String>,
    pub resume: bool,
    pub state_dir: Option<String>,
}

pub fn pane_launch(
    ctx: &mut RuntimeContext,
    role: &str,
    kind: PaneKind,
    model: Option<&str>,
    teammates_dir: Option<&str>,
    identity: PaneIdentity,
) -> Result<ExitCode> {
    let result = launch_pane(ctx, role, kind, model, teammates_dir, &identity);
    if result.is_err() && kind.is_fleet() {
        if let Some(record_id) = identity.record_id.as_deref() {
            super::fail_orchestrator_worker(ctx, record_id);
        }
    }
    result
}

fn launch_pane(
    ctx: &mut RuntimeContext,
    role: &str,
    kind: PaneKind,
    model: Option<&str>,
    teammates_dir: Option<&str>,
    identity: &PaneIdentity,
) -> Result<ExitCode> {
    require_model(kind, model)?;
    let root = kind
        .is_fleet()
        .then(|| crate::cmd::taskledger::project_root(ctx))
        .transpose()?;
    let takeover = root
        .as_ref()
        .map(|_| PendingTakeover::read(ctx, identity))
        .transpose()?
        .flatten();
    let (mailbox, pane, _orchestrator_lock) = if let Some(root) = root.as_deref() {
        let respawn = respawn_setting(ctx).map(|(slug, _)| slug);
        register_fleet_pane(
            ctx,
            role,
            identity,
            root,
            respawn.as_deref(),
            takeover.is_some(),
        )?
    } else {
        register_pane(ctx, role, identity, false)?
    };
    let mut child_env = child_env(ctx, &mailbox, (role, identity), teammates_dir);
    let ctx: &RuntimeContext = ctx;
    let roster = launch_roster(ctx, kind, teammates_dir)?;
    let teammate = launch_teammate(&roster, kind, model)?;
    if let Some(root) = root.as_deref() {
        match ensure_orchestrator_worker(
            ctx,
            root,
            mailbox.workspace_id(),
            &pane,
            identity,
            &teammate,
            model.or(teammate.model.as_deref()),
        ) {
            Ok(Some(id)) => child_env.push(("HORCH_WORKER_ID".into(), id)),
            Ok(None) if takeover.is_some() => {
                anyhow::bail!("the task ledger did not record the takeover orchestrator")
            }
            Ok(None) => (),
            Err(e) if takeover.is_some() => return Err(e),
            Err(e) => eprintln!("horch: the task ledger did not record the orchestrator: {e:#}"),
        }
    }
    let takeover_briefing = prepare_takeover(ctx, &mailbox, &pane, takeover)?;
    let handoff = respawn_handoff(ctx, mailbox.workspace_id())?;
    let prompt = briefing_for(
        ctx,
        kind,
        &roster,
        &teammate,
        role,
        &handoff,
        takeover_briefing.as_deref(),
    )?;
    let exec_rules = exec_rules_for(kind, &roster);
    let (session, workdir) = session_for(identity, ctx)?;
    let first_message = if identity.resume { "" } else { prompt.as_str() };
    launch::run_flow(
        ctx,
        LaunchRequest {
            role,
            teammate: &teammate,
            session: &session,
            prompt: first_message,
            model_override: model,
            exec_rules,
            child_env,
            record: identity.record_id.as_deref().zip(workdir.as_deref()).map(
                |(record_id, workdir)| DiscoveryTarget {
                    mailbox: &mailbox,
                    record_id,
                    workdir,
                },
            ),
            fleet_window: roster.fleet_window(
                &teammate,
                model.or(teammate.model.as_deref()).unwrap_or_default(),
            ),
            briefing_skill: kind.is_fleet().then_some(prompt.as_str()),
            group_worktrees: None,
            base_hooks: roster.base_hooks(&teammate),
            attended: respawn_setting(ctx).is_none(),
        },
    )
}

pub(in crate::cmd) fn register_pane(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    fleet: bool,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    register_pane_then(ctx, role, identity, fleet, |ctx, workspace, pane| {
        if fleet {
            taskledger_claim::refuse_beside_a_live_one(ctx, workspace, pane)?;
        }
        Ok(())
    })
}

fn register_fleet_pane(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    root: &Path,
    respawn: Option<&str>,
    is_takeover: bool,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    let mut missed = None;
    let seat = register_pane_then(ctx, role, identity, true, |ctx, workspace, pane| {
        if is_takeover {
            return taskledger_claim::refuse_beside_a_live_one(ctx, workspace, pane);
        }
        missed = taskledger_claim::at_launch(
            ctx,
            &Launch {
                root,
                workspace,
                pane,
                respawn,
                identity,
            },
        )?;
        Ok(())
    })?;
    if let Some(run) = missed {
        taskledger_claim::deliver_missed(ctx, &run);
    }
    Ok(seat)
}

#[derive(Deserialize, Serialize)]
struct PendingTakeover {
    briefing: String,
    run_ids: Vec<String>,
    previous_worker: String,
    allow_unknown_owner: bool,
}

impl PendingTakeover {
    fn read(ctx: &RuntimeContext, identity: &PaneIdentity) -> Result<Option<(PathBuf, Self)>> {
        let Some(path) = identity
            .record_id
            .as_deref()
            .and_then(|id| takeover_path(ctx, id))
        else {
            return Ok(None);
        };
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some((path, serde_json::from_slice(&bytes)?))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => {
                Err(error).with_context(|| format!("reading takeover at {}", path.display()))
            }
        }
    }
}

fn takeover_path(ctx: &RuntimeContext, record_id: &str) -> Option<PathBuf> {
    let is_record_char = |byte: u8| byte.is_ascii_hexdigit() || byte == b'-';
    (record_id.len() == 36 && record_id.bytes().all(is_record_char)).then(|| {
        ctx.paths
            .state_root
            .join("fleet-takeovers")
            .join(format!("{record_id}.json"))
    })
}

pub(super) fn write_takeover(
    ctx: &RuntimeContext,
    record_id: &str,
    options: &FleetOptions,
) -> Result<Option<PathBuf>> {
    let Some(briefing) = &options.takeover_briefing else {
        return Ok(None);
    };
    let path = takeover_path(ctx, record_id).context("invalid takeover record ID")?;
    let pending = PendingTakeover {
        briefing: briefing.clone(),
        run_ids: options.takeover_runs.clone(),
        previous_worker: options
            .takeover_previous_worker
            .clone()
            .context("missing previous takeover worker")?,
        allow_unknown_owner: options.allow_unknown_owner,
    };
    std::fs::create_dir_all(path.parent().context("missing takeover directory")?)?;
    horch_core::fsx::write_atomic(&path, &serde_json::to_vec(&pending)?, 0o600)?;
    Ok(Some(path))
}

fn prepare_takeover(
    ctx: &RuntimeContext,
    mailbox: &Mailbox,
    pane: &str,
    takeover: Option<(PathBuf, PendingTakeover)>,
) -> Result<Option<String>> {
    let Some((path, pending)) = takeover else {
        return Ok(None);
    };
    let mut store = horch_core::taskledger::open(ctx)?;
    let seat = Seat {
        workspace: mailbox.workspace_id(),
        pane: Some(pane),
        backend: ctx.herdr.backend,
        state_root: &ctx.paths.state_root,
        by: if pending.allow_unknown_owner {
            By::Operator
        } else {
            By::Launch
        },
    };
    let previous = workers::get(store.conn(), &pending.previous_worker)?;
    let pane_open = taskledger_claim::with_evidence(ctx, |evidence| evidence.pane_open(&previous));
    let known_pane = |worker: &workers::Worker| {
        (worker.worker_id == previous.worker_id
            && worker.backend == previous.backend
            && worker.workspace_id == previous.workspace_id
            && worker.pane_id == previous.pane_id)
            .then_some(pane_open)
            .flatten()
    };
    let evidence = presence::Os {
        lock_dir: &orchestrator::lock_dir(&ctx.paths.ledger_db),
        pane_open: &known_pane,
    };
    let transfers = store.immediate(|tx| transfer_takeover_runs(tx, &seat, &pending, &evidence))?;
    let mut briefing = pending.briefing;
    for transfer in &transfers {
        if let Some(notice) = transfer_refusal(transfer) {
            println!("{notice}");
            briefing.push_str(&format!("\n{notice}"));
        }
    }
    std::fs::remove_file(path)?;
    Ok(Some(briefing))
}

fn transfer_takeover_runs(
    tx: &rusqlite::Transaction<'_>,
    seat: &Seat<'_>,
    pending: &PendingTakeover,
    evidence: &dyn Evidence,
) -> Result<Vec<takeover::RunTransfer>> {
    let mut transfers = Vec::new();
    for run_id in &pending.run_ids {
        let result = takeover::transfer_runs(tx, std::slice::from_ref(run_id), seat, evidence)?;
        if result.iter().any(takeover_claimed) {
            workers::end(
                tx,
                &pending.previous_worker,
                WorkerStatus::Incomplete,
                "replaced by takeover",
                None,
            )?;
        }
        transfers.extend(result);
    }
    Ok(transfers)
}

fn takeover_claimed(transfer: &takeover::RunTransfer) -> bool {
    transfer.refusal.is_none()
}

fn transfer_refusal(transfer: &takeover::RunTransfer) -> Option<String> {
    let reason = transfer.refusal.as_deref()?.trim_end_matches('.');
    let slug = &transfer.run_slug;
    let word = horch_core::workspace::paneshell::shell_word(slug);
    Some(format!("Run {slug} did not transfer. {reason}. Take it later with 'horch ledger run claim {word}' from a workspace available for that run."))
}

fn register_pane_then(
    ctx: &mut RuntimeContext,
    role: &str,
    identity: &PaneIdentity,
    fleet: bool,
    before_route: impl FnOnce(&RuntimeContext, &str, &str) -> Result<()>,
) -> Result<(Mailbox, String, Option<horch_core::fsx::DirLockGuard>)> {
    let herdr = PaneHost::of(ctx);
    if let Some(dir) = &identity.state_dir {
        ctx.paths.set_state_dir(dir);
    }
    let (mailbox, pane) = Mailbox::locate_in(&herdr, ctx)?;
    let lock = fleet
        .then(|| hold_orchestrator_lock(ctx, mailbox.workspace_id()))
        .transpose()?;
    before_route(ctx, mailbox.workspace_id(), &pane)?;
    if role == orchestrator::ROLE {
        records::place_orchestrator(
            &session_db(&ctx.paths),
            mailbox.workspace_id(),
            &pane,
            identity.record_id.as_deref(),
        )?;
    }
    mailbox.register_role(role, &pane)?;
    Ok((mailbox, pane, lock))
}

pub(super) fn ensure_orchestrator_worker(
    ctx: &RuntimeContext,
    root: &Path,
    workspace: &str,
    pane: &str,
    identity: &PaneIdentity,
    teammate: &Teammate,
    model: Option<&str>,
) -> Result<Option<String>> {
    if ctx.paths.ledger_db.as_os_str().is_empty() {
        return Ok(None);
    }
    let mut store = horch_core::taskledger::open(ctx)?;
    let agent = teammate.agent.as_str();
    let launch = workers::NewOrchestrator {
        project_root: runs::root_key(root),
        persona: teammate.name.clone(),
        harness: Some(agent.into()),
        model: model.map(str::to_owned),
        effort: teammate.effort.clone(),
        workspace_id: Some(workspace.into()),
        pane_id: Some(pane.into()),
        legacy_record_id: identity.record_id.clone(),
        session_id: identity.session_id.clone(),
        transcript_path: identity
            .session_id
            .as_deref()
            .and_then(|id| transcript(ctx, agent, id)),
        resumed_from_session: identity.session_id.clone().filter(|_| identity.resume),
        previous_worker_id: None,
        backend: ctx.herdr.backend,
    };
    let pid = std::process::id();
    let started = horch_core::procid::start_time(pid);
    let (id, existing) = store.immediate(|tx| {
        let existing = workers::find_live_orchestrator_in_workspace(tx, workspace)?;
        let id = match &existing {
            Some(row) => {
                update_orchestrator_launch(tx, &row.worker_id, &launch)?;
                row.worker_id.clone()
            }
            None => workers::insert_orchestrator(tx, &launch)?,
        };
        workers::agent_started(tx, &id, pid, started)?;
        Ok((id, existing.is_some()))
    })?;
    if existing {
        taskledger_claim::record_launch_identity(
            &mut store,
            &id,
            identity,
            launch.transcript_path.as_deref(),
        )?;
    }
    Ok(Some(id))
}

fn transcript(ctx: &RuntimeContext, agent: &str, session_id: &str) -> Option<String> {
    let Located::Files(files) = locate(&Locations::from_context(ctx), agent, session_id).ok()?
    else {
        return None;
    };
    files
        .first()
        .map(|path| path.to_string_lossy().into_owned())
}

fn update_orchestrator_launch(
    tx: &rusqlite::Transaction<'_>,
    worker_id: &str,
    launch: &workers::NewOrchestrator,
) -> Result<()> {
    tx.execute(
        "UPDATE workers SET harness = ?2, model = ?3, effort = ?4, project_root = ?5,
            pane_id = ?6, backend = ?7, resumed_from_session = ?8, persona = ?9
         WHERE worker_id = ?1",
        rusqlite::params![
            worker_id,
            launch.harness,
            launch.model,
            launch.effort,
            launch.project_root,
            launch.pane_id,
            launch.backend.as_str(),
            launch.resumed_from_session,
            launch.persona,
        ],
    )?;
    Ok(())
}

fn briefing_for(
    ctx: &RuntimeContext,
    kind: PaneKind,
    roster: &Roster,
    teammate: &Teammate,
    role: &str,
    handoff: &Path,
    takeover_briefing: Option<&str>,
) -> Result<String> {
    let context = prompts::PromptContext {
        auto_merge: ctx.settings.auto_merge,
        ..prompts::PromptContext::default()
    };
    let mut briefing = prompts::agent_prompt_with_context(roster, teammate, role, &context)?;
    if !kind.is_fleet() {
        return Ok(briefing);
    }
    let profile = verify_setting(ctx.settings.verify.as_deref())?.unwrap_or(VerifyProfile::DEFAULT);
    briefing = format!("{}\n\n{}", briefing.trim_end(), verify_briefing(profile));
    if let Some(takeover) = takeover_briefing {
        briefing.push_str("\n\n");
        briefing.push_str(takeover);
    }
    Ok(match respawn_setting(ctx) {
        Some((slug, number)) => format!(
            "{}\n\n{}",
            briefing.trim_end(),
            orchestrator::first_instruction(&slug, number, handoff)
        ),
        None => briefing,
    })
}

fn exec_rules_for(kind: PaneKind, roster: &Roster) -> &[ExecRule] {
    match kind {
        PaneKind::FleetCodexOrchestrator => roster.orchestrator_exec_rules(),
        _ => roster.exec_rules(),
    }
}

fn require_model(kind: PaneKind, model: Option<&str>) -> Result<()> {
    let worker = matches!(
        kind,
        PaneKind::OrchestrationClaude | PaneKind::OrchestrationCodex
    );
    if worker && model.is_none() {
        anyhow::bail!("--model is required for an orchestration worker pane");
    }
    Ok(())
}

fn child_env(
    ctx: &mut RuntimeContext,
    mailbox: &Mailbox,
    (role, identity): (&str, &PaneIdentity),
    teammates_dir: Option<&str>,
) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = vec![
        (
            "HORCH_WORKSPACE_ID".into(),
            mailbox.workspace_id().to_string(),
        ),
        (
            "HORCH_STATE_DIR".into(),
            ctx.paths.state_root.to_string_lossy().into_owned(),
        ),
        (
            "HORCH_HANDOFF".into(),
            horch_core::compaction::policy::handoff_path(
                &ctx.paths.state_root,
                mailbox.workspace_id(),
                role,
            )
            .to_string_lossy()
            .into_owned(),
        ),
    ];
    if let Some(record_id) = &identity.record_id {
        env.push(("HORCH_RECORD_ID".into(), record_id.clone()));
    }
    if ctx.herdr.backend == horch_core::runtime::Backend::Hc {
        env.push(("HORCH_BACKEND".into(), "hc".into()));
    }
    if let Some(verify) = &ctx.settings.verify {
        env.push((VERIFY_ENV.into(), verify.clone()));
    }
    if ctx.settings.auto_merge {
        env.push((AUTO_MERGE_ENV.into(), "1".into()));
        if let Some(method) = &ctx.settings.merge_method {
            env.push((MERGE_METHOD_ENV.into(), method.clone()));
        }
    }
    if let Some(dir) = teammates_dir {
        env.push(("HORCH_TEAMMATES_DIR".into(), dir.to_string()));
    }
    if let Some(project) = ctx
        .paths
        .project_dir
        .clone()
        .filter(|p| Some(p) != ctx.paths.cwd.as_ref())
    {
        if std::env::set_current_dir(&project).is_ok() {
            ctx.paths.cwd = Some(project);
        }
    }
    if let Some(path) = ctx.prepend_own_dir_to_path() {
        env.push(("PATH".into(), path.to_string_lossy().into_owned()));
    }
    env
}

fn launch_roster(
    ctx: &RuntimeContext,
    kind: PaneKind,
    teammates_dir: Option<&str>,
) -> Result<Roster> {
    let mut roster = crate::cmd::load_resolved_roster(ctx, teammates_dir)?;
    if kind.is_fleet() {
        if let Ok(project) = ctx.paths.project() {
            roster = roster.with_project_facts(project_facts(&project));
        }
    }
    Ok(roster)
}

fn launch_teammate(roster: &Roster, kind: PaneKind, model: Option<&str>) -> Result<Teammate> {
    let mut teammate = roster.for_launch(roster.require(kind.teammate_file())?.clone());
    if let Some(model) = model.filter(|_| kind.is_fleet()) {
        teammate.model = Some(model.to_string());
    }
    if kind == PaneKind::OrchestrationCodex {
        teammate.agent = HarnessKind::Codex;
        teammate.effort = None;
    }
    Ok(teammate)
}

fn session_for(
    identity: &PaneIdentity,
    ctx: &RuntimeContext,
) -> Result<(SessionMode, Option<String>)> {
    let session_id = identity
        .session_id
        .clone()
        .map(SessionId::new)
        .transpose()?;
    let session = match session_id {
        Some(id) if identity.resume => SessionMode::Resume(id),
        id => SessionMode::Fresh(id),
    };
    let workdir = match &identity.record_id {
        Some(_) => Some(ctx.paths.project()?.to_string_lossy().into_owned()),
        None => None,
    };
    Ok((session, workdir))
}

#[cfg(test)]
mod tests {
    use horch_core::execution::legacy::{Record, KIND_ORCHESTRATOR};
    use horch_core::execution::store::ExecutionStore;
    use std::path::PathBuf;

    use horch_core::taskledger::presence::Lock;
    use horch_core::taskledger::Store;

    use super::super::tests::{ledger_ctx, test_ctx};
    use super::*;

    #[test]
    fn takeover_transfers_to_a_new_row_and_preserves_the_source_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let previous = takeover_worker(&store, dir.path(), "old", "old-session");
        let fresh = takeover_worker(&store, dir.path(), "fresh", "fresh-session");
        let run = takeover_run(&mut store, dir.path(), "first-run", &previous);

        let results = take_runs(&mut store, dir.path(), vec![run.run_id.clone()], &previous);

        assert!(results[0].refusal.is_none(), "{results:?}");
        let moved = runs::get(store.conn(), &run.run_id).unwrap();
        assert_eq!(
            moved.orchestrator_worker_id.as_deref(),
            Some(fresh.as_str())
        );
        let old = workers::get(store.conn(), &previous).unwrap();
        assert_eq!(old.session_id.as_deref(), Some("old-session"));
        assert_eq!(old.workspace_id.as_deref(), Some("old"));
        assert_eq!(old.status, WorkerStatus::Incomplete.as_str());
    }

    #[test]
    fn takeover_reports_the_second_planned_run_and_how_to_claim_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        let previous = takeover_worker(&store, dir.path(), "old", "old-session");
        takeover_worker(&store, dir.path(), "fresh", "fresh-session");
        let first = takeover_run(&mut store, dir.path(), "first-run", &previous);
        let second = takeover_run(&mut store, dir.path(), "second-run", &previous);

        let results = take_runs(
            &mut store,
            dir.path(),
            vec![first.run_id, second.run_id.clone()],
            &previous,
        );

        assert!(results[0].refusal.is_none(), "{results:?}");
        let notice = transfer_refusal(&results[1]).unwrap();
        assert!(notice.contains("second-run"), "{notice}");
        assert!(notice.contains("first-run is active there"), "{notice}");
        assert!(
            notice.contains("horch ledger run claim second-run"),
            "{notice}"
        );
        assert_eq!(
            runs::get(store.conn(), &second.run_id)
                .unwrap()
                .workspace_id
                .as_deref(),
            Some("old")
        );
    }

    fn takeover_worker(store: &Store, root: &Path, workspace: &str, session: &str) -> String {
        workers::insert_orchestrator(
            store.conn(),
            &workers::NewOrchestrator {
                project_root: runs::root_key(root),
                persona: "orchestrator".into(),
                harness: Some("claude".into()),
                model: None,
                effort: None,
                workspace_id: Some(workspace.into()),
                pane_id: None,
                legacy_record_id: None,
                session_id: Some(session.into()),
                transcript_path: None,
                resumed_from_session: None,
                previous_worker_id: None,
                backend: horch_core::runtime::Backend::Herdr,
            },
        )
        .unwrap()
    }

    fn takeover_run(store: &mut Store, root: &Path, slug: &str, worker: &str) -> runs::Run {
        store
            .immediate(|tx| {
                let run = runs::create(
                    tx,
                    root,
                    &runs::NewRun {
                        slug: slug.into(),
                        workspace_id: Some("old".into()),
                        ..Default::default()
                    },
                )?;
                runs::set_orchestrator(tx, &run.run_id, worker)?;
                Ok(run)
            })
            .unwrap()
    }

    struct ClosedPane;

    impl Evidence for ClosedPane {
        fn lock(&self, _: &str) -> Lock {
            Lock::Free
        }

        fn process(&self, _: u32, _: Option<u64>) -> horch_core::procid::Identity {
            horch_core::procid::Identity::Gone
        }

        fn pane_open(&self, _: &workers::Worker) -> Option<bool> {
            Some(false)
        }
    }

    fn take_runs(
        store: &mut Store,
        root: &Path,
        run_ids: Vec<String>,
        worker: &str,
    ) -> Vec<takeover::RunTransfer> {
        let seat = Seat {
            workspace: "fresh",
            pane: Some("fresh-pane"),
            backend: horch_core::runtime::Backend::Herdr,
            state_root: root,
            by: By::Launch,
        };
        let pending = PendingTakeover {
            run_ids,
            previous_worker: worker.into(),
            allow_unknown_owner: false,
            briefing: "takeover".into(),
        };
        store
            .immediate(|tx| transfer_takeover_runs(tx, &seat, &pending, &ClosedPane))
            .unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn a_fleet_pane_starts_when_its_task_ledger_write_is_locked() {
        const FIXTURE: &str = "HORCH_TEST_LOCKED_LEDGER_FIXTURE";
        if let Some(root) = std::env::var_os(FIXTURE) {
            launch_with_locked_ledger(Path::new(&root));
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        prepare_pane_launch_binaries(dir.path());
        let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
        store.conn().execute_batch("BEGIN IMMEDIATE").unwrap();
        let output = run_locked_ledger_launch(dir.path(), FIXTURE);
        assert_locked_ledger_launch(&output);
    }

    #[cfg(unix)]
    fn run_locked_ledger_launch(root: &Path, fixture: &str) -> std::process::Output {
        let test =
            "cmd::recipes::pane::tests::a_fleet_pane_starts_when_its_task_ledger_write_is_locked";
        std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .current_dir(root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env(fixture, root)
            .output()
            .unwrap()
    }

    #[cfg(unix)]
    fn assert_locked_ledger_launch(output: &std::process::Output) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr.contains("the task ledger did not record the orchestrator"),
            "{stderr}"
        );
        assert!(stderr.contains("database is locked"), "{stderr}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("fake agent started with record test-record"),
            "{stdout}"
        );
    }

    #[cfg(unix)]
    fn prepare_pane_launch_binaries(root: &Path) {
        let host = "#!/bin/sh\n\
            case \"$*\" in\n\
            'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w2\"}}}' ;;\n\
            warm) ;;\n\
            *) exit 1 ;;\n\
            esac\n";
        let agent = "#!/bin/sh\n\
            [ \"$1\" != warm ] || exit 0\n\
            [ -z \"${HORCH_WORKER_ID+x}\" ] || exit 1\n\
            echo \"fake agent started with record $HORCH_RECORD_ID\"\n";
        for (name, script) in [("herdr", host), ("claude", agent)] {
            let warm = crate::test_support::write_warmed(&root.join(name), script, &["warm"]);
            assert!(warm.status.success());
        }
    }

    #[cfg(unix)]
    fn launch_with_locked_ledger(root: &Path) {
        let env = horch_core::runtime::MapEnv::new(root)
            .with("HOME", root.to_str().unwrap())
            .with("PATH", "/usr/bin:/bin")
            .with("HORCH_STATE_DIR", root.join("state").to_str().unwrap())
            .with("HORCH_DATA_DIR", root.join("data").to_str().unwrap())
            .with(
                "HORCH_LEDGER_DB",
                root.join("ledger.sqlite3").to_str().unwrap(),
            )
            .with("HORCH_HERDR_BIN", root.join("herdr").to_str().unwrap())
            .with("HORCH_CLAUDE_BIN", root.join("claude").to_str().unwrap())
            .with("HERDR_PANE_ID", "p2");
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.settings.ledger_wait = Some(std::time::Duration::from_millis(25));
        let identity = PaneIdentity {
            record_id: Some("test-record".into()),
            ..PaneIdentity::default()
        };
        start_pane_launch_record(&ctx, root);
        let code = pane_launch(
            &mut ctx,
            "orchestrator",
            PaneKind::FleetOrchestrator,
            None,
            None,
            identity,
        )
        .unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
    }

    #[cfg(unix)]
    fn start_pane_launch_record(ctx: &RuntimeContext, root: &Path) {
        use super::super::{orchestrator_start, FleetFlavor, FleetOptions};
        let options = FleetOptions::default();
        let mut record =
            orchestrator_start(ctx, root.to_str().unwrap(), FleetFlavor::Opus, &options)
                .unwrap()
                .record;
        record.record_id = "test-record".into();
        record.workspace_id = Some("w2".into());
        ExecutionStore::open_in(ctx).unwrap().start(record).unwrap();
    }

    #[test]
    fn the_orchestrator_agent_gets_the_auto_merge_variables_of_its_pane() {
        let agent_env = |env: horch_core::runtime::MapEnv| {
            let mut ctx = RuntimeContext::from_env(&env).unwrap();
            let mailbox = Mailbox::in_context(&ctx, "w1");
            let identity = PaneIdentity::default();
            let mut env = child_env(&mut ctx, &mailbox, ("orchestrator", &identity), None);
            env.retain(|(name, _)| [AUTO_MERGE_ENV, MERGE_METHOD_ENV].contains(&name.as_str()));
            env
        };
        let pane = || horch_core::runtime::MapEnv::new("/").with("HORCH_MERGE_METHOD", "rebase");
        assert_eq!(agent_env(pane()), []);
        assert_eq!(
            agent_env(pane().with("HORCH_AUTO_MERGE", "1")),
            [
                ("HORCH_AUTO_MERGE".to_string(), "1".to_string()),
                ("HORCH_MERGE_METHOD".to_string(), "rebase".to_string()),
            ]
        );
    }

    #[test]
    fn the_orchestrator_agent_gets_the_verify_value_of_its_pane_unchanged() {
        let verify_of = |pane: horch_core::runtime::MapEnv| {
            let mut ctx = RuntimeContext::from_env(&pane).unwrap();
            let mailbox = Mailbox::in_context(&ctx, "w1");
            let identity = PaneIdentity::default();
            child_env(&mut ctx, &mailbox, ("orchestrator", &identity), None)
                .into_iter()
                .find_map(|(name, value)| (name == VERIFY_ENV).then_some(value))
        };
        let pane = || horch_core::runtime::MapEnv::new("/");
        assert_eq!(verify_of(pane()), None);
        for value in ["minimal", "strict", ""] {
            let got = verify_of(pane().with(VERIFY_ENV, value));
            assert_eq!(got.as_deref(), Some(value));
        }
    }

    #[test]
    fn the_orchestrator_briefing_follows_the_auto_merge_variable_of_its_pane() {
        let briefing = |env: horch_core::runtime::MapEnv| {
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let roster = Roster::builtin().unwrap();
            let teammate = roster.require("orchestrator").unwrap();
            let kind = PaneKind::FleetOrchestrator;
            briefing_for(
                &ctx,
                kind,
                &roster,
                teammate,
                "orchestrator",
                Path::new("/h.md"),
                None,
            )
            .unwrap()
        };
        let off = briefing(horch_core::runtime::MapEnv::new("/"));
        assert!(off.contains("You do not merge it."), "{off}");
        assert!(!off.contains("horch ledger run merge"), "{off}");
        let on = briefing(horch_core::runtime::MapEnv::new("/").with("HORCH_AUTO_MERGE", "1"));
        assert!(!on.contains("You do not merge it."), "{on}");
        assert!(on.contains("horch ledger run merge"), "{on}");
    }

    #[test]
    fn the_orchestrator_briefing_names_the_profile_also_when_nobody_chose_one() {
        let roster = Roster::builtin().unwrap();
        let teammate = roster.require("orchestrator").unwrap();
        let kind = PaneKind::FleetOrchestrator;
        let none = horch_core::runtime::MapEnv::new("/");
        let full = horch_core::runtime::MapEnv::new("/").with(VERIFY_ENV, "full");
        for (env, profile) in [(none, "`light`"), (full, "`full`")] {
            let ctx = RuntimeContext::from_env(&env).unwrap();
            let handoff = Path::new("/h.md");
            let text = briefing_for(&ctx, kind, &roster, teammate, "orchestrator", handoff, None);
            let text = text.unwrap();
            assert!(
                text.contains(&format!("verification profile {profile}")),
                "{text}"
            );
        }
    }

    #[test]
    fn a_worker_pane_needs_a_model_and_the_others_do_not() {
        for kind in [PaneKind::OrchestrationClaude, PaneKind::OrchestrationCodex] {
            let err = require_model(kind, None).unwrap_err();
            assert!(
                err.to_string()
                    .contains("--model is required for an orchestration worker pane"),
                "{err}"
            );
            assert!(require_model(kind, Some("sonnet")).is_ok());
        }
        assert!(require_model(PaneKind::FleetOrchestrator, None).is_ok());
        assert!(require_model(PaneKind::OrchestrationOrchestrator, None).is_ok());
    }

    #[test]
    fn launch_teammate_patches_the_teammate_per_kind() {
        let roster = Roster::builtin().unwrap();
        let file_model = |name: &str| roster.require(name).unwrap().model.clone();

        let fleet = launch_teammate(&roster, PaneKind::FleetOrchestrator, Some("opus")).unwrap();
        assert_eq!(fleet.name, "orchestrator");
        assert_eq!(fleet.model.as_deref(), Some("opus"));

        let claude = launch_teammate(&roster, PaneKind::OrchestrationClaude, Some("opus")).unwrap();
        assert_eq!(claude.name, "orchestration-worker");
        assert_eq!(claude.model, file_model("orchestration-worker"));
        assert_ne!(claude.agent, HarnessKind::Codex);

        let codex = launch_teammate(&roster, PaneKind::OrchestrationCodex, Some("x")).unwrap();
        assert_eq!(codex.agent, HarnessKind::Codex);
        assert_eq!(codex.effort, None);
    }

    #[test]
    fn session_for_resumes_only_when_asked_and_has_no_workdir_without_a_record() {
        let ctx = test_ctx();
        let id = "11111111-1111-4111-8111-111111111111";
        let identity = PaneIdentity {
            session_id: Some(id.into()),
            ..PaneIdentity::default()
        };
        let (session, workdir) = session_for(&identity, &ctx).unwrap();
        assert_eq!(session, SessionMode::Fresh(Some(id.parse().unwrap())));
        assert_eq!(workdir, None);

        let resume = PaneIdentity {
            resume: true,
            ..identity.clone()
        };
        assert_eq!(
            session_for(&resume, &ctx).unwrap().0,
            SessionMode::Resume(id.parse().unwrap())
        );
        let none = PaneIdentity::default();
        assert_eq!(
            session_for(&none, &ctx).unwrap().0,
            SessionMode::Fresh(None)
        );
    }

    #[test]
    fn trf_39_losing_launch_keeps_the_live_route() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w1\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let db = dir.path().join("ledger.sqlite3");
        let mut ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/")
                .with(
                    "HORCH_STATE_DIR",
                    dir.path().join("state").to_str().unwrap(),
                )
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2")
        })
        .unwrap();
        let lock_dir = orchestrator::lock_dir(&db);
        std::fs::create_dir_all(&lock_dir).unwrap();
        let a = orchestrator::lock(&lock_dir, "w1").unwrap().unwrap();
        let mailbox = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(mailbox.dir()).unwrap();
        mailbox.register_role("orchestrator", "p1").unwrap();

        let Err(err) = register_pane(&mut ctx, "orchestrator", &PaneIdentity::default(), true)
        else {
            panic!("a 2nd orchestrator refuses");
        };
        let err = err.to_string();
        assert!(err.contains("already runs in workspace w1"), "{err}");
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p1"));

        drop(a);
        let (_mb, pane, lock) =
            register_pane(&mut ctx, "orchestrator", &PaneIdentity::default(), true).unwrap();
        assert_eq!(pane, "p2");
        assert!(lock.is_some());
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p2"));
    }

    #[test]
    fn the_session_record_of_an_orchestrator_gets_the_pane_that_it_registers() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, ..) = held_run_fixture(dir.path());
        ctx.paths.project_dir = Some(dir.path().join("another-project"));
        let store = ExecutionStore::open_in(&ctx).unwrap();
        for (id, workspace) in [("here", "w2"), ("there", "w1")] {
            let record = Record {
                record_id: id.into(),
                role: "orchestrator".into(),
                kind: KIND_ORCHESTRATOR.into(),
                workspace_id: Some(workspace.into()),
                ..Record::default()
            };
            store.start(record).unwrap();
        }
        ctx.paths.project_dir = Some(dir.path().join("repo"));

        register_pane(&mut ctx, "orchestrator", &PaneIdentity::default(), true).unwrap();
        assert_eq!(store.get("here").unwrap().pane_id.as_deref(), Some("p2"));
        assert_eq!(store.get("there").unwrap().pane_id, None);

        let mailbox = Mailbox::in_context(&ctx, "w2");
        mailbox.register_role("orchestrator", "p7").unwrap();
        assert_eq!(mailbox.pane_for("orchestrator").as_deref(), Some("p2"));
    }

    #[test]
    fn a_restarted_orchestrator_keeps_its_record_after_a_newer_one_ended() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, ..) = held_run_fixture(dir.path());
        let store = ExecutionStore::open_in(&ctx).unwrap();
        for id in ["restarted", "newer"] {
            let record = Record {
                record_id: id.into(),
                role: "orchestrator".into(),
                kind: KIND_ORCHESTRATOR.into(),
                workspace_id: Some("w2".into()),
                ..Record::default()
            };
            store.start(record).unwrap();
        }
        store.finish("newer", "ended").unwrap();
        let identity = PaneIdentity {
            record_id: Some("restarted".into()),
            ..PaneIdentity::default()
        };

        register_pane(&mut ctx, "orchestrator", &identity, true).unwrap();

        let restarted = store.get("restarted").unwrap();
        assert!(restarted.execution_status().is_live());
        assert_eq!(restarted.pane_id.as_deref(), Some("p2"));
    }

    fn held_run_fixture(
        dir: &Path,
    ) -> (
        RuntimeContext,
        PathBuf,
        horch_core::taskledger::Store,
        horch_core::taskledger::runs::Run,
        Mailbox,
        PathBuf,
        horch_core::fsx::DirLockGuard,
    ) {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p2') echo '{\"result\":{\"pane\":{\"pane_id\":\"p2\",\"workspace_id\":\"w2\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let db = dir.join("ledger.sqlite3");
        let ctx = RuntimeContext::from_env(&horch_core::runtime::MapEnv {
            exe: Some("/opt/horch/bin/horch".into()),
            ..horch_core::runtime::MapEnv::new("/")
                .with("HORCH_STATE_DIR", dir.join("state").to_str().unwrap())
                .with("HORCH_LEDGER_DB", db.to_str().unwrap())
                .with("HORCH_HERDR_BIN", bin.to_str().unwrap())
                .with("HERDR_PANE_ID", "p2")
        })
        .unwrap();
        let root = dir.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let run = store
            .immediate(|tx| {
                horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let lock_dir = orchestrator::lock_dir(&db);
        std::fs::create_dir_all(&lock_dir).unwrap();
        let a = orchestrator::lock(&lock_dir, "w1").unwrap().unwrap();
        let w1 = Mailbox::under(&ctx.paths.state_root, "w1");
        std::fs::create_dir_all(w1.dir()).unwrap();
        w1.register_role("orchestrator", "p1").unwrap();
        (ctx, root, store, run, w1, lock_dir, a)
    }

    #[test]
    fn trf_38_a_fleet_beside_a_live_run_starts_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, root, store, run, w1, lock_dir, _a) = held_run_fixture(dir.path());
        let before = horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap();

        let (_, pane, lock) = register_fleet_pane(
            &mut ctx,
            "orchestrator",
            &PaneIdentity::default(),
            &root,
            None,
            false,
        )
        .expect("a fleet beside a live run starts");
        assert_eq!(pane, "p2");
        assert!(lock.is_some());
        let w2 = Mailbox::under(&ctx.paths.state_root, "w2");
        assert_eq!(w2.pane_for("orchestrator").as_deref(), Some("p2"));
        let Lock::Held(holder) = orchestrator::lock_owner(&lock_dir, "w2") else {
            panic!("the launch holds the lock of its workspace")
        };
        assert_eq!(holder.pid, std::process::id());
        assert_eq!(w1.pane_for("orchestrator").as_deref(), Some("p1"));
        assert_eq!(
            horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap(),
            before
        );
    }

    #[test]
    fn trf_38_a_refused_respawn_writes_no_route() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ctx, root, store, run, w1, lock_dir, _a) = held_run_fixture(dir.path());
        let before = horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap();

        let Err(err) = register_fleet_pane(
            &mut ctx,
            "orchestrator",
            &PaneIdentity::default(),
            &root,
            Some("r1"),
            false,
        ) else {
            panic!("a skipped claim refuses the respawn");
        };
        assert_eq!(
            err.to_string(),
            format!(
                "the launch starts no orchestrator: run r1 is held in workspace w1 by PID {}",
                std::process::id()
            )
        );
        let w2 = Mailbox::under(&ctx.paths.state_root, "w2");
        assert_eq!(w2.pane_for("orchestrator"), None);
        assert!(!w2.dir().join("orchestrator.id").exists());
        assert_eq!(orchestrator::lock_owner(&lock_dir, "w2"), Lock::Free);
        assert_eq!(w1.pane_for("orchestrator").as_deref(), Some("p1"));
        assert_eq!(
            horch_core::taskledger::runs::get(store.conn(), &run.run_id).unwrap(),
            before
        );
    }

    #[test]
    fn trf_44_a_fleet_launch_writes_the_harness_on_its_orchestrator_rows() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let root = dir.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let roster = Roster::builtin().unwrap();
        let teammate =
            launch_teammate(&roster, PaneKind::FleetCodexOrchestrator, Some("gpt-x")).unwrap();

        let mut store = horch_core::taskledger::open(&ctx).unwrap();
        let (live, ended) = store
            .immediate(|tx| {
                use horch_core::taskledger::model::WorkerKind;
                use horch_core::taskledger::workers::{self, NewWorker};
                let run = horch_core::taskledger::runs::create(
                    tx,
                    &root,
                    &horch_core::taskledger::runs::NewRun {
                        slug: "r1".into(),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    },
                )?;
                let row = |tx: &rusqlite::Transaction, status: &str| {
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
                        "UPDATE workers SET status = ?2 WHERE worker_id = ?1",
                        rusqlite::params![id, status],
                    )?;
                    anyhow::Ok(id)
                };
                Ok((row(tx, "working")?, row(tx, "stopped")?))
            })
            .unwrap();
        assert_eq!(
            ensure_orchestrator_worker(
                &ctx,
                &root,
                "w1",
                "p1",
                &PaneIdentity::default(),
                &teammate,
                Some("gpt-x"),
            )
            .unwrap()
            .as_deref(),
            Some(live.as_str())
        );
        let get = |id: &str| horch_core::taskledger::workers::get(store.conn(), id).unwrap();
        assert_eq!(get(&live).harness.as_deref(), Some("codex"));
        assert_eq!(get(&live).model.as_deref(), Some("gpt-x"));
        assert_eq!(get(&ended).harness, None);
    }
}
