use std::collections::HashSet;
use std::path::Path;

use anyhow::{anyhow, Context, Result};

use crate::digest::Digest;
use crate::execution::legacy::LedgerRecordV1;
use crate::execution::model::{ExecutionPlan, ExecutionStatus, LaunchStage, TilingMode};
use crate::execution::plan::{finish_plan, PlanError};
use crate::execution::store::{from_execution, ExecutionStore};
use crate::harness::HarnessKind;
use crate::hooks::{self, LeveledHook};
use crate::ids::{ExecutionId, RoleName, WorkspaceId};
use crate::messaging::brief::{Brief, SCHEMA};
use crate::messaging::mailbox::Mailbox;
use crate::roster::{Roster, Teammate};
use crate::routing::decision::RoutingDecision;
use crate::runtime::RuntimeContext;
use crate::taskledger::workers;
use crate::telemetry::hook_runs::{self, HookOutcome, HookRun};
use crate::workspace::client::WorkspaceClient;
use crate::workspace::paneshell::PaneShell;
use crate::workspace::typed_line;

#[derive(Debug)]
pub enum SpawnError {
    Refused {
        decision: RoutingDecision,
        line: String,
    },
    Plan(PlanError),
    LaunchFailed {
        id: ExecutionId,
        stage: LaunchStage,
        source: anyhow::Error,
    },
    Store(anyhow::Error),
}

impl std::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { .. } => f.write_str("spawn refused over usage limits"),
            Self::Plan(e) => write!(f, "{e}"),
            Self::LaunchFailed { id, stage, source } => {
                let stage = match stage {
                    LaunchStage::Brief => "writing the brief",
                    LaunchStage::Split => "splitting a pane",
                    LaunchStage::Run => "running the worker",
                };
                write!(f, "launch of {id} failed {stage}")?;
                if f.alternate() {
                    write!(f, ": {source:#}")?;
                }
                Ok(())
            }
            Self::Store(e) if f.alternate() => write!(f, "recording the spawn failed: {e:#}"),
            Self::Store(_) => f.write_str("recording the spawn failed"),
        }
    }
}

impl std::error::Error for SpawnError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::LaunchFailed { source, .. } | Self::Store(source) => Some(source.as_ref()),
            Self::Refused { .. } | Self::Plan(_) => None,
        }
    }
}

impl From<PlanError> for SpawnError {
    fn from(e: PlanError) -> Self {
        match e {
            PlanError::Refused { decision, line } => Self::Refused { decision, line },
            e => Self::Plan(e),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpawnOutcome {
    pub plan: ExecutionPlan,
    pub pane: String,
}

pub type OpenPane<'a> = &'a dyn Fn(&ExecutionPlan) -> Result<String>;

pub struct ExecutionService<'a> {
    pub ctx: &'a RuntimeContext,
    pub store: &'a ExecutionStore,
    pub workspace: &'a dyn WorkspaceClient,
    pub mailbox: &'a Mailbox,
    pub tile: &'a dyn Fn(&str, TilingMode),
    pub open_pane: Option<OpenPane<'a>>,
    pub ledger_worker: Option<&'a str>,
}

impl ExecutionService<'_> {
    pub fn spawn(
        &self,
        plan: ExecutionPlan,
        role: Option<&str>,
    ) -> Result<SpawnOutcome, SpawnError> {
        self.recover_abandoned();
        let faults = &self.ctx.settings.faults;

        let plan = self.insert(plan, role)?;
        let id = plan.execution.id.clone();
        let role = plan.execution.role.to_string();
        self.store
            .set_skills(id.as_str(), plan.skills.activated.clone())
            .map_err(SpawnError::Store)?;
        faults.abort_if("abort-after-execution-insert");

        let pane = self
            .launch_stages(&plan, &role)
            .map_err(|(stage, e, pane)| self.launch_failed(&plan, stage, e, pane.as_deref()))?;
        self.report_hooks_that_are_off(&plan);
        (self.tile)(&pane, plan.workspace.tiling);
        Ok(SpawnOutcome { plan, pane })
    }

    fn launch_stages(
        &self,
        plan: &ExecutionPlan,
        role: &str,
    ) -> Result<String, (LaunchStage, anyhow::Error, Option<String>)> {
        let faults = &self.ctx.settings.faults;
        let brief = self
            .write_brief(plan)
            .and_then(|brief| {
                self.store
                    .set_brief(plan.execution.id.as_str(), brief)
                    .context("recording the brief")?;
                Ok(brief)
            })
            .map_err(|e| (LaunchStage::Brief, e, None))?;
        faults.abort_if("abort-after-brief");

        let pane = self
            .split(plan)
            .map_err(|e| (LaunchStage::Split, e, None))?;
        faults.abort_if("abort-after-pane-split");

        self.record_pane(plan.execution.id.as_str(), &pane)
            .and_then(|()| self.run(&pane, role, &brief))
            .map_err(|e| (LaunchStage::Run, e, Some(pane.clone())))?;
        Ok(pane)
    }

    fn record_pane(&self, id: &str, pane: &str) -> Result<()> {
        self.store
            .mark_starting(id, pane)
            .with_context(|| format!("recording pane {pane}"))?;
        let Some(worker) = self.ledger_worker else {
            return Ok(());
        };
        crate::taskledger::open(self.ctx)?.immediate(|tx| {
            if let Some(row) = workers::find(tx, worker)? {
                anyhow::ensure!(
                    row.status()?.is_live(),
                    "worker {} is {} already, so horch starts no agent for it",
                    row.label(),
                    row.status
                );
            }
            workers::set_pane(tx, worker, pane)
        })
    }

    fn report_hooks_that_are_off(&self, plan: &ExecutionPlan) {
        let teammate = &plan.launch.teammate;
        if teammate.agent.capabilities().native_hooks {
            return;
        }
        let ctx = self.ctx;
        let loaded = Roster::load_layered(
            ctx.inherited.home_var.as_deref().map(Path::new),
            ctx.bins.roster_override.as_deref(),
            None,
        );
        let roster = match loaded {
            Ok(roster) => roster,
            Err(e) => {
                eprintln!("horch spawn: NOTE: the hooks that are off are not known: {e:#}");
                return;
            }
        };
        let off = native_hooks(&roster, teammate);
        if off.is_empty() {
            return;
        }
        let role = plan.execution.role.as_str();
        eprintln!("{}", hooks_off_note(role, teammate.agent, &off));
        for hook in off {
            self.record_unsupported(teammate, hook);
        }
    }

    fn record_unsupported(&self, teammate: &Teammate, hook: LeveledHook) {
        let run = HookRun {
            time: crate::clock::now_stamp(),
            event: hook.event,
            hook: hook.entry.id,
            level: Some(hook.level),
            persona: Some(teammate.name.clone()),
            harness: Some(teammate.agent),
            worker_id: self.ledger_worker.map(str::to_string),
            task: None,
            outcome: HookOutcome::Unsupported,
            ms: 0,
        };
        if let Err(e) = hook_runs::append(&self.ctx.paths.state_root, &run) {
            eprintln!("horch spawn: the hook run was not recorded: {e:#}");
        }
    }

    fn recover_abandoned(&self) {
        match self.store.recover_abandoned(crate::clock::now()) {
            Ok(closed) => {
                for r in closed {
                    self.name_the_pane_left_by(&r);
                    if r.workspace_id.as_deref() == Some(self.mailbox.workspace_id()) {
                        self.mailbox.unregister(&r.role);
                    }
                }
            }
            Err(e) => eprintln!("horch spawn: recovering abandoned spawns failed: {e:#}"),
        }
    }

    fn name_the_pane_left_by(&self, stopped: &LedgerRecordV1) {
        let (Some(_), Some(workspace)) = (&stopped.brief, &stopped.workspace_id) else {
            return;
        };
        let left = match self.panes_without_a_record(workspace) {
            Ok(panes) if panes.is_empty() => return,
            Ok(panes) => format!(
                "One of these can be left over from it: {}",
                panes.join(", ")
            ),
            Err(e) => format!("horch could not list the panes there: {e:#}"),
        };
        eprintln!(
            "horch spawn: NOTE: the spawn of {} in workspace {workspace} stopped before it \
             recorded its pane. {left}. horch closes none, because a pane without an agent can \
             also be your own shell.",
            stopped.role
        );
    }

    fn panes_without_a_record(&self, workspace: &str) -> Result<Vec<String>> {
        let recorded = self.store.read()?.into_iter().filter_map(|r| r.pane_id);
        let registered = self.mailbox.roles().into_iter().map(|(_, pane)| pane);
        let known: HashSet<String> = recorded.chain(registered).collect();
        let panes = self.workspace.pane_list(workspace)?.into_iter();
        Ok(panes
            .filter(|pane| pane.agent.is_none() && !known.contains(&pane.pane_id))
            .map(|pane| pane.pane_id)
            .collect())
    }

    fn insert(&self, plan: ExecutionPlan, role: Option<&str>) -> Result<ExecutionPlan, SpawnError> {
        let workspace = WorkspaceId::new(self.mailbox.workspace_id())
            .map_err(|e| SpawnError::Store(e.into()))?;
        let outcome = self
            .store
            .update(|records| self.claim(records, plan, role, &workspace));
        match outcome {
            Ok(Ok(plan)) => Ok(plan),
            Ok(Err(e)) => Err(e.into()),
            Err(e) => Err(SpawnError::Store(e)),
        }
    }

    fn claim(
        &self,
        records: &mut Vec<LedgerRecordV1>,
        plan: ExecutionPlan,
        role: Option<&str>,
        workspace: &WorkspaceId,
    ) -> Result<Result<ExecutionPlan, PlanError>> {
        let role = self.role_name(role, &plan.launch.teammate.name)?;
        if self.mailbox.role_taken(&role) || planned_role(records, workspace, &role) {
            return Ok(Err(PlanError::RoleTaken(role)));
        }
        let mut plan = finish_plan(plan, RoleName::new(role)?, workspace);
        plan.execution.backend = self.ctx.herdr.backend;
        let mut record = from_execution(&plan.execution);
        let pid = std::process::id();
        record.spawner_started = crate::procid::start_time(pid);
        record.spawner_pid = record.spawner_started.map(|_| pid);
        upsert(records, record, plan.resumed)?;
        Ok(Ok(plan))
    }

    fn role_name(&self, role: Option<&str>, teammate: &str) -> Result<String> {
        match role {
            Some(role) => Ok(role.to_string()),
            None => Ok(format!("{teammate}-{}", self.mailbox.next_seq(teammate)?)),
        }
    }

    fn write_brief(&self, plan: &ExecutionPlan) -> Result<Digest> {
        let ctx = self.ctx;
        let text = |p: Option<&Path>| {
            p.map(|p| p.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
        };
        let launch = &plan.launch;
        let e = &plan.execution;
        let mut brief = Brief {
            schema: SCHEMA,
            role: e.role.to_string(),
            teammate: launch.teammate.name.clone(),
            agent: launch.teammate.agent.as_str().to_string(),
            model: launch.model.clone(),
            record_id: e.id.to_string(),
            session: launch.session.clone(),
            task: launch.task.clone(),
            project_dir: ctx.paths.project()?.to_string_lossy().into_owned(),
            state_dir: text(ctx.paths.state_override.as_deref()),
            claude_bin: None,
            codex_bin: None,
            resolved: Some(launch.teammate.clone()),
            persona: Some(launch.teammate.persona.clone()),
            teammates_dir: text(ctx.bins.roster_override.as_deref()),
            workdir: text(e.workdir.as_deref()),
            bin_overrides: Default::default(),
            report_to: plan.report_to,
            worker_id: None,
            ledger_db: None,
            controller: plan.controller.clone(),
            backend: ctx.herdr.backend,
        };
        brief.set_overrides(ctx.bins.overrides.clone());
        brief.worker_id = self.ledger_worker.map(str::to_string);
        brief.ledger_db = text(ctx.paths.ledger_override.as_deref());
        self.mailbox.write_brief(&brief)
    }

    fn split(&self, plan: &ExecutionPlan) -> Result<String> {
        if plan.workspace.from_pane.is_none() {
            if let Some(open) = self.open_pane {
                if self.ctx.settings.faults.has("fail-pane-split") {
                    return Err(anyhow!("HORCH_FAULT fail-pane-split"));
                }
                return open(plan);
            }
        }
        let from = match &plan.workspace.from_pane {
            Some(p) => p.clone(),
            None => {
                let internal = self.ctx.herdr.pane.as_ref().context(
                    "horch spawn needs --from-pane when not inside a herdr pane or a Herdr app terminal (HERDR_PANE_ID and HC_TERMINAL_ID are unset)",
                )?;
                self.workspace.pane_get(internal.as_ref())?.pane_id
            }
        };
        if self.ctx.settings.faults.has("fail-pane-split") {
            return Err(anyhow!("HORCH_FAULT fail-pane-split"));
        }
        self.workspace.pane_split(&from, plan.workspace.direction)
    }

    fn run(&self, pane: &str, role: &str, brief: &Digest) -> Result<()> {
        if self.ctx.settings.faults.has("fail-pane-run") {
            return Err(anyhow!("HORCH_FAULT fail-pane-run"));
        }
        let exe = self.ctx.bins.exe()?;
        let data_root = self.ctx.paths.data_root.to_string_lossy();
        let state_root = self.ctx.paths.state_root.to_string_lossy();
        let handoff = crate::compaction::policy::handoff_path(
            &self.ctx.paths.state_root,
            self.mailbox.workspace_id(),
            role,
        );
        let handoff = handoff.to_string_lossy();
        let mut env = vec![
            ("HORCH_DATA_DIR", data_root.as_ref()),
            ("HORCH_STATE_DIR", state_root.as_ref()),
            ("HORCH_HANDOFF", handoff.as_ref()),
        ];
        if self.ctx.herdr.backend == crate::runtime::Backend::Hc {
            env.push(("HORCH_BACKEND", "hc"));
        }
        let brief = brief.to_string();
        let args = ["worker", role, "--brief", &brief];
        let command = PaneShell::host().command_line_with_env(&exe, &env, &args);
        typed_line::run_in_new_pane(self.workspace, pane, self.mailbox.dir(), &command)
    }

    fn launch_failed(
        &self,
        plan: &ExecutionPlan,
        stage: LaunchStage,
        source: anyhow::Error,
        pane: Option<&str>,
    ) -> SpawnError {
        let id = plan.execution.id.clone();
        let state = ExecutionStatus::LaunchFailed {
            stage,
            reason: format!("{source:#}"),
        };
        if let Err(e) = self.store.end_live(id.as_str(), state) {
            eprintln!("horch spawn: recording the failed launch of {id} failed: {e:#}");
        }
        let stays_open = pane.is_some_and(|pane| {
            self.workspace
                .pane_close(pane)
                .inspect_err(|e| eprintln!("horch spawn: closing pane {pane} failed: {e:#}"))
                .is_err()
        });
        if !(stays_open && self.may_have_a_live_worker(&id)) {
            self.mailbox.unregister(plan.execution.role.as_str());
        }
        SpawnError::LaunchFailed { id, stage, source }
    }

    fn may_have_a_live_worker(&self, id: &ExecutionId) -> bool {
        self.store.has_live_worker(id.as_str()).unwrap_or_else(|e| {
            eprintln!("horch spawn: horch cannot tell if the worker of {id} runs: {e:#}");
            true
        })
    }
}

fn native_hooks(roster: &Roster, teammate: &Teammate) -> Vec<LeveledHook> {
    let mut hooks = hooks::of_teammate(roster, teammate);
    hooks.retain(|hook| hook.event.is_native());
    hooks
}

fn hooks_off_note(role: &str, harness: HarnessKind, off: &[LeveledHook]) -> String {
    let names: Vec<String> = off
        .iter()
        .map(|hook| format!("{} ({})", hook.entry.id, hook.event.as_str()))
        .collect();
    format!(
        "horch spawn: NOTE: {harness} has no native hooks, so these hooks of {role} are off: {}. \
         The ledger hooks still run.",
        names.join(", ")
    )
}

fn planned_role(records: &[LedgerRecordV1], workspace: &WorkspaceId, role: &str) -> bool {
    records.iter().any(|r| {
        r.role == role
            && r.workspace_id.as_deref() == Some(workspace.as_str())
            && r.state == Some(ExecutionStatus::Planned)
    })
}

fn upsert(records: &mut Vec<LedgerRecordV1>, record: LedgerRecordV1, resumed: bool) -> Result<()> {
    match records.iter_mut().find(|r| r.record_id == record.record_id) {
        Some(old) if resumed => {
            let mut history = old.history.clone();
            history.extend(record.history.last().cloned());
            *old = LedgerRecordV1 { history, ..record };
        }
        Some(_) => anyhow::bail!("record {} exists already", record.record_id),
        None if resumed => {
            anyhow::bail!("record {} vanished before the resume", record.record_id)
        }
        None => records.push(record),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Marker;

    impl std::fmt::Display for Marker {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("the socket is closed")
        }
    }

    impl std::error::Error for Marker {}

    fn failed() -> SpawnError {
        SpawnError::LaunchFailed {
            id: ExecutionId::new("1a00fce6-6ca6-42ab-9d41-9cff5404221b").unwrap(),
            stage: LaunchStage::Split,
            source: anyhow::Error::new(Marker).context("herdr pane split"),
        }
    }

    #[test]
    fn a_spawn_error_exposes_its_cause_through_the_chain() {
        for e in [
            anyhow::Error::new(failed()),
            anyhow::Error::new(SpawnError::Store(anyhow::Error::new(Marker))),
        ] {
            assert!(e.chain().any(|c| c.is::<Marker>()), "{e:#}");
            let text = format!("{e:#}");
            assert_eq!(text.matches("the socket is closed").count(), 1, "{text}");
        }
        assert_eq!(
            format!("{:#}", anyhow::Error::new(failed())),
            "launch of 1a00fce6-6ca6-42ab-9d41-9cff5404221b failed splitting a pane: \
             herdr pane split: the socket is closed"
        );
        assert_eq!(
            format!("{:#}", failed()),
            "launch of 1a00fce6-6ca6-42ab-9d41-9cff5404221b failed splitting a pane: \
             herdr pane split: the socket is closed"
        );
    }

    mod role_entries {
        use super::hooks_unsupported::World;
        use super::*;
        use crate::taskledger::runs::{self, NewRun};
        use crate::taskledger::workers::NewWorker;
        use crate::workspace::testing::FakeWorkspace;

        const DEAD: u64 = 1;

        fn live() -> u64 {
            crate::procid::start_time(std::process::id()).unwrap()
        }

        fn add_worker(world: &World, role: &str, supervisor_started: u64) {
            let new_run = NewRun {
                slug: role.into(),
                ..Default::default()
            };
            crate::taskledger::open(&world.ctx)
                .unwrap()
                .immediate(|tx| {
                    let run = runs::create(tx, &world.tmp.path().join("project"), &new_run)?;
                    let worker = NewWorker {
                        run_id: run.run_id,
                        persona: "claude-mate".into(),
                        role: Some(role.into()),
                        workspace_id: Some("w1".into()),
                        ..Default::default()
                    };
                    let id = workers::insert(tx, &worker)?;
                    let pid = std::process::id();
                    workers::supervisor_started(tx, &id, pid, Some(supervisor_started))
                })
                .unwrap();
        }

        fn reserve(store: &ExecutionStore, mailbox: &Mailbox, role: &str) {
            let mut record = LedgerRecordV1 {
                record_id: role.into(),
                role: role.into(),
                workspace_id: Some("w1".into()),
                updated_at: "2026-01-01T00:00:00Z".into(),
                ..Default::default()
            };
            record.set_state(ExecutionStatus::Planned);
            store.insert(record).unwrap();
            mailbox.register_role(role, "p9").unwrap();
        }

        fn spawn(world: &World, workspace: &FakeWorkspace) -> Result<SpawnOutcome, SpawnError> {
            workspace.workspace_create("w1", None, false).unwrap();
            ExecutionService {
                ctx: &world.ctx,
                store: &store(world),
                workspace,
                mailbox: &mailbox(world),
                tile: &|_, _| {},
                open_pane: None,
                ledger_worker: None,
            }
            .spawn(world.plan("claude-mate"), None)
        }

        fn store(world: &World) -> ExecutionStore {
            ExecutionStore::open(&world.ctx.paths, &world.tmp.path().join("project"))
        }

        fn mailbox(world: &World) -> Mailbox {
            Mailbox::in_context(&world.ctx, "w1")
        }

        #[test]
        fn a_spawn_removes_the_entry_of_a_dead_worker_and_keeps_the_entry_of_a_live_one() {
            let world = World::new();
            let mailbox = mailbox(&world);
            std::fs::create_dir_all(mailbox.dir()).unwrap();
            for (role, started) in [("live-1", live()), ("dead-1", DEAD)] {
                reserve(&store(&world), &mailbox, role);
                add_worker(&world, role, started);
            }

            spawn(&world, &FakeWorkspace::new()).unwrap();

            assert!(mailbox.role_taken("live-1"));
            assert!(!mailbox.role_taken("dead-1"));
        }

        fn entry_stays_after_a_failed_launch(pane_closes: bool, supervisor_started: u64) -> bool {
            let world = World::new();
            add_worker(&world, "claude-mate-1", supervisor_started);
            let workspace = FakeWorkspace::new();
            workspace.fail_next("pane_run", "no answer in time");
            if !pane_closes {
                workspace.fail_next("pane_close", "no answer in time");
            }

            let failed = spawn(&world, &workspace).unwrap_err();

            let stage = LaunchStage::Run;
            assert!(matches!(failed, SpawnError::LaunchFailed { stage: s, .. } if s == stage));
            mailbox(&world).role_taken("claude-mate-1")
        }

        #[test]
        fn a_failed_launch_keeps_the_entry_only_when_its_worker_runs_in_a_pane_that_stays() {
            assert!(entry_stays_after_a_failed_launch(false, live()));
            assert!(!entry_stays_after_a_failed_launch(false, DEAD));
            assert!(!entry_stays_after_a_failed_launch(true, live()));
        }
    }

    mod hooks_unsupported {
        use std::path::PathBuf;

        use super::*;
        use crate::execution::plan::{plan_launch, GateInputs, MintedIds, PlanInputs};
        use crate::execution::SpawnRequest;
        use crate::hooks::Level;
        use crate::ids::SessionId;
        use crate::roster::hooks::HookEvent;
        use crate::routing::decision::merge;
        use crate::routing::policy::{BalanceMode, Policy};
        use crate::routing::quota::{QuotaFile, QuotaView};
        use crate::runtime::MapEnv;
        use crate::skills::{harness_support, SkillCatalog, SkillResolution};
        use crate::telemetry::hook_runs::read_all;
        use crate::workspace::testing::FakeWorkspace;

        const BASE: &str = "---\nname: gated\ndescription: d\nhooks:\n  \
             turn_end: [{use: turn-gate}]\n  pre_finish: [{use: rust-format}]\n---\n{persona}\n";
        const LEDGER_ONLY_BASE: &str = "---\nname: ledger-only\ndescription: d\nhooks:\n  \
             pre_finish: [{use: rust-format}]\n---\n{persona}\n";
        const OWN_HOOKS: &str = "hooks:\n  pre_tool: [{id: no-push, run: [/bin/true]}]\n  \
             post_check: [{use: check-ran-tests}]\n";

        pub(super) struct World {
            pub(super) tmp: tempfile::TempDir,
            pub(super) ctx: RuntimeContext,
            roster: Roster,
        }

        impl World {
            pub(super) fn new() -> World {
                let tmp = tempfile::tempdir().unwrap();
                let project = folder(tmp.path(), "project");
                let home = folder(tmp.path(), "home");
                let mates = folder(&home, ".config/horch/teammates");
                let bases = folder(&mates, "_base");
                write(&bases.join("gated.md"), BASE);
                write(&bases.join("ledger-only.md"), LEDGER_ONLY_BASE);
                for (agent, model) in [
                    ("claude", "opus"),
                    ("opencode", "opencode/big-pickle"),
                    ("prime", "anthropic/claude-opus-5-5"),
                ] {
                    let file = mates.join(format!("{agent}-mate.md"));
                    write(&file, &teammate_file(agent, model, OWN_HOOKS));
                }
                write(
                    &mates.join("quiet-mate.md"),
                    &teammate_file("opencode", "opencode/big-pickle", "")
                        .replace("opencode-mate", "quiet-mate")
                        .replace("base: gated", "base: ledger-only")
                        .replace(
                            "---\nYou",
                            "hooks: {pre_done: [{id: l, run: [/bin/true]}]}\n---\nYou",
                        ),
                );
                let env = MapEnv {
                    exe: Some("/opt/horch/bin/horch".into()),
                    ..MapEnv::new(&project)
                        .with(
                            "HORCH_STATE_DIR",
                            &folder(tmp.path(), "state").to_string_lossy(),
                        )
                        .with("HORCH_PROJECT_DIR", &project.to_string_lossy())
                        .with("HOME", &home.to_string_lossy())
                        .with("TMPDIR", &folder(tmp.path(), "tmp").to_string_lossy())
                };
                let ctx = RuntimeContext::from_env(&env).unwrap();
                let roster = Roster::load_layered(Some(&home), None, None).unwrap();
                World { tmp, ctx, roster }
            }

            pub(super) fn plan(&self, teammate: &str) -> ExecutionPlan {
                let mut request = SpawnRequest::worker(Some(teammate.parse().unwrap()), "build");
                request.from_pane = Some("p1".into());
                let catalog = SkillCatalog::bundled().unwrap();
                let skills = SkillResolution::read(catalog, None, None, harness_support).unwrap();
                let ids = MintedIds {
                    execution: ExecutionId::new("exec-1").unwrap(),
                    session: SessionId::new("sess-1").unwrap(),
                };
                let quota = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/telemetry/quota/all-ok.json");
                let now = crate::clock::parse("2026-09-28T18:00:00Z").unwrap();
                let quota = QuotaFile::read(&quota).unwrap();
                let view = QuotaView::new(quota, now, Policy::default(), true);
                let inputs = PlanInputs {
                    roster: &self.roster,
                    skills: &skills,
                    gate: Some(GateInputs {
                        view: &view,
                        balance: BalanceMode::Auto,
                    }),
                    existing: None,
                    now,
                    ids: &ids,
                    project: self.tmp.path(),
                };
                plan_launch(&request, &inputs).unwrap()
            }

            fn spawn(&self, plan: ExecutionPlan) {
                let workspace = FakeWorkspace::new();
                workspace.workspace_create("w1", None, false).unwrap();
                ExecutionService {
                    ctx: &self.ctx,
                    store: &ExecutionStore::open(&self.ctx.paths, &self.tmp.path().join("project")),
                    workspace: &workspace,
                    mailbox: &Mailbox::in_context(&self.ctx, "w1"),
                    tile: &|_, _| {},
                    open_pane: None,
                    ledger_worker: Some("w-7"),
                }
                .spawn(plan, None)
                .unwrap();
            }

            fn runs(&self) -> Vec<HookRun> {
                let mut runs = read_all(&self.ctx.paths.state_root).unwrap();
                for run in &mut runs {
                    run.time.clear();
                }
                runs
            }
        }

        fn folder(parent: &Path, name: &str) -> PathBuf {
            let path = parent.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path
        }

        fn write(path: &Path, text: &str) {
            std::fs::write(path, text).unwrap();
        }

        fn teammate_file(agent: &str, model: &str, hooks: &str) -> String {
            format!(
                "---\nname: {agent}-mate\nbrief_description: d\nbase: gated\nagent: {agent}\n\
                 phase: implementation\nmodel: {model}\n{hooks}---\nYou build.\n"
            )
        }

        fn unsupported_run(
            event: HookEvent,
            hook: &str,
            level: Level,
            persona: &str,
            harness: HarnessKind,
        ) -> HookRun {
            HookRun {
                time: String::new(),
                event,
                hook: hook.into(),
                level: Some(level),
                persona: Some(persona.into()),
                harness: Some(harness),
                worker_id: Some("w-7".into()),
                task: None,
                outcome: HookOutcome::Unsupported,
                ms: 0,
            }
        }

        #[test]
        fn a_spawn_on_opencode_records_each_native_hook_and_no_ledger_hook() {
            let world = World::new();
            world.spawn(world.plan("opencode-mate"));
            let (persona, harness) = (
                "opencode-mate",
                world.roster.get("opencode-mate").unwrap().agent,
            );
            assert_eq!(
                world.runs(),
                [
                    unsupported_run(
                        HookEvent::PreTool,
                        "no-push",
                        Level::Teammate,
                        persona,
                        harness
                    ),
                    unsupported_run(
                        HookEvent::TurnEnd,
                        "turn-gate",
                        Level::Base,
                        persona,
                        harness
                    ),
                ]
            );
        }

        #[test]
        fn a_fallback_to_prime_records_the_hooks_of_the_original_teammate() {
            let world = World::new();
            let prime = world.roster.get("prime-mate").unwrap();
            let mut plan = world.plan("claude-mate");
            plan.launch.teammate = merge(&plan.launch.teammate, prime);
            world.spawn(plan);
            assert_eq!(
                world.runs(),
                [
                    unsupported_run(
                        HookEvent::PreTool,
                        "no-push",
                        Level::Teammate,
                        "claude-mate",
                        prime.agent
                    ),
                    unsupported_run(
                        HookEvent::TurnEnd,
                        "turn-gate",
                        Level::Base,
                        "claude-mate",
                        prime.agent
                    ),
                ]
            );
        }

        #[test]
        fn a_harness_with_native_hooks_and_a_teammate_with_only_ledger_hooks_record_nothing() {
            for teammate in ["claude-mate", "quiet-mate"] {
                let world = World::new();
                world.spawn(world.plan(teammate));
                assert_eq!(world.runs(), [], "{teammate}");
            }
        }

        #[test]
        fn the_note_names_the_worker_the_harness_and_each_hook_that_is_off() {
            let world = World::new();
            let mate = world.roster.get("prime-mate").unwrap();
            let off = native_hooks(&world.roster, mate);
            assert_eq!(
                hooks_off_note("prime-mate-1", mate.agent, &off),
                "horch spawn: NOTE: prime has no native hooks, so these hooks of prime-mate-1 \
                 are off: no-push (pre_tool), turn-gate (turn_end). The ledger hooks still run."
            );
        }
    }
}
