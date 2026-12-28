use std::path::Path;

use horch_core::execution::legacy::LedgerRecordV1;
use horch_core::execution::plan::{
    needs_gate, plan_launch, GateInputs, MintedIds, PlanError, PlanInputs,
};
use horch_core::execution::service::{ExecutionService, SpawnError};
use horch_core::execution::store::ExecutionStore;
use horch_core::execution::{
    ExecutionPlan, ExecutionStatus, LaunchStage, ReportTarget, SpawnRequest, TilingMode,
};
use horch_core::ids::{ExecutionId, SessionId};
use horch_core::messaging::brief::{Brief, SCHEMA};
use horch_core::messaging::mailbox::Mailbox;
use horch_core::roster::{Phase, Roster};
use horch_core::routing::policy::{BalanceMode, Policy};
use horch_core::routing::quota::{QuotaFile, QuotaView};
use horch_core::runtime::{Backend, MapEnv, RuntimeContext};
use horch_core::skills::{harness_support, SkillCatalog, SkillResolution};
use horch_core::workspace::client::WorkspaceClient;
use horch_core::workspace::testing::FakeWorkspace;

const NOW: &str = "2026-09-28T18:00:00Z";

struct World {
    _tmp: tempfile::TempDir,
    ctx: RuntimeContext,
    store: ExecutionStore,
    mailbox: Mailbox,
    fake: FakeWorkspace,
}

fn world() -> World {
    world_with(&[])
}

fn world_with(extra: &[(&str, &str)]) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let mut env = MapEnv {
        exe: Some("/opt/horch/bin/horch".into()),
        ..MapEnv::new(&project)
            .with(
                "HORCH_STATE_DIR",
                &tmp.path().join("state").to_string_lossy(),
            )
            .with("HORCH_PROJECT_DIR", &project.to_string_lossy())
            .with("TMPDIR", &tmp.path().join("tmp").to_string_lossy())
    };
    for (key, value) in extra {
        env = env.with(key, value);
    }
    let ctx = RuntimeContext::from_env(&env).unwrap();
    let store = ExecutionStore::open(&ctx.paths, &project);
    let mailbox = Mailbox::in_context(&ctx, "w1");
    let fake = FakeWorkspace::new();
    fake.workspace_create("w1", None, false).unwrap();
    World {
        _tmp: tmp,
        ctx,
        store,
        mailbox,
        fake,
    }
}

fn plan(req: &SpawnRequest, exec: &str, existing: Option<&LedgerRecordV1>) -> ExecutionPlan {
    let mut roster = Roster::builtin().unwrap();
    roster
        .overlay(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../teammates"))
        .unwrap();
    let skills = SkillResolution::read(
        SkillCatalog::bundled().unwrap(),
        None,
        None,
        harness_support,
    )
    .unwrap();
    let ids = MintedIds {
        execution: ExecutionId::new(exec).unwrap(),
        session: SessionId::new("sess-1").unwrap(),
    };
    let view = QuotaView::new(
        QuotaFile::read(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/telemetry/quota/all-ok.json"),
        )
        .unwrap(),
        horch_core::clock::parse(NOW).unwrap(),
        Policy::default(),
        true,
    );
    let inputs = PlanInputs {
        roster: &roster,
        skills: &skills,
        gate: needs_gate(req, &roster).then_some(GateInputs {
            view: &view,
            balance: BalanceMode::Auto,
        }),
        existing,
        now: horch_core::clock::parse(NOW).unwrap(),
        ids: &ids,
        project: Path::new("/work/alpha"),
    };
    plan_launch(req, &inputs).unwrap()
}

fn fresh(exec: &str) -> ExecutionPlan {
    let mut req = SpawnRequest::worker(Some("sonnet".parse().unwrap()), "build");
    req.from_pane = Some("p1".into());
    plan(&req, exec, None)
}

fn finished() -> LedgerRecordV1 {
    LedgerRecordV1 {
        record_id: "rec-1".into(),
        session_id: Some("s-old".into()),
        agent: "claude".into(),
        tier: "sonnet".into(),
        model: "sonnet".into(),
        effort: Some("high".into()),
        phase: Some(Phase::Research),
        role: "old-1".into(),
        status: "done".into(),
        task: "earlier work".into(),
        created_at: "2026-09-28T17:00:00Z".into(),
        updated_at: "2026-09-28T17:30:00Z".into(),
        ..LedgerRecordV1::default()
    }
}

fn resume_plan(record: &LedgerRecordV1) -> ExecutionPlan {
    let mut req = SpawnRequest::worker(None, "more");
    req.resume = Some(record.record_id.clone());
    req.from_pane = Some("p1".into());
    plan(&req, "unused", Some(record))
}

impl World {
    fn spawn(&self, plan: ExecutionPlan, role: Option<&str>) -> Result<String, SpawnError> {
        let tile = |_: &str, _: TilingMode| {};
        let service = ExecutionService {
            ctx: &self.ctx,
            store: &self.store,
            workspace: &self.fake,
            mailbox: &self.mailbox,
            tile: &tile,
            open_pane: None,
            ledger_worker: None,
        };
        service.spawn(plan, role).map(|o| o.pane)
    }

    fn pane_calls(&self) -> Vec<String> {
        self.fake
            .calls()
            .into_iter()
            .map(|c| c.method.to_string())
            .filter(|m| m != "workspace_create")
            .collect()
    }
}

#[test]
fn brief_failure_records_launch_failed_before_any_pane() {
    let w = world();
    let mailbox = w.mailbox.dir();
    std::fs::create_dir_all(mailbox.parent().unwrap()).unwrap();
    std::fs::write(mailbox, "").unwrap();
    let out = w.spawn(fresh("exec-1"), Some("sonnet-9"));
    assert!(
        mailbox.is_file(),
        "the spawn left the blocking file in place"
    );
    match out.unwrap_err() {
        SpawnError::LaunchFailed { stage, id, .. } => {
            assert_eq!(stage, LaunchStage::Brief);
            assert_eq!(id.as_str(), "exec-1");
        }
        other => panic!("{other}"),
    }
    assert!(w.pane_calls().is_empty(), "no pane before the brief");
    let records = w.store.read().unwrap();
    assert_eq!(records.len(), 1);
    assert!(matches!(
        records[0].execution_status(),
        ExecutionStatus::LaunchFailed {
            stage: LaunchStage::Brief,
            ..
        }
    ));
    assert!(w.store.live().unwrap().is_empty());
}

#[test]
fn a_role_held_by_a_live_worker_is_refused() {
    let w = world();
    w.spawn(fresh("exec-1"), Some("dup-1")).unwrap();
    match w.spawn(fresh("exec-2"), Some("dup-1")).unwrap_err() {
        SpawnError::Plan(PlanError::RoleTaken(role)) => assert_eq!(role, "dup-1"),
        other => panic!("{other}"),
    }
    let records = w.store.read().unwrap();
    assert_eq!(records.len(), 1, "the refused spawn wrote no record");
    assert_eq!(records[0].record_id, "exec-1");
}

#[test]
fn a_fresh_spawn_pushes_its_record_after_the_existing_ones() {
    let w = world();
    w.spawn(fresh("exec-1"), None).unwrap();
    w.spawn(fresh("exec-2"), None).unwrap();
    let records = w.store.read().unwrap();
    let ids: Vec<_> = records.iter().map(|r| r.record_id.as_str()).collect();
    assert_eq!(ids, ["exec-1", "exec-2"]);
    let roles: Vec<_> = records.iter().map(|r| r.role.as_str()).collect();
    assert_eq!(roles, ["sonnet-1", "sonnet-2"]);
}

#[test]
fn a_fresh_plan_for_an_existing_record_id_is_refused() {
    let w = world();
    w.spawn(fresh("exec-1"), Some("one-1")).unwrap();
    let err = w.spawn(fresh("exec-1"), Some("two-1")).unwrap_err();
    assert!(
        matches!(&err, SpawnError::Store(e) if format!("{e:#}").contains("record exec-1 exists already")),
        "{err}"
    );
    assert_eq!(w.store.read().unwrap().len(), 1);
}

#[test]
fn a_resume_updates_its_record_in_place_and_keeps_its_history() {
    let w = world();
    let mut old = finished();
    old.history = vec![horch_core::execution::legacy::HistoryEntry {
        at: "2026-09-28T17:10:00Z".into(),
        event: "note".into(),
        text: "written since the plan read it".into(),
    }];
    let planned = resume_plan(&old);
    let mut stored = old.clone();
    stored
        .history
        .push(horch_core::execution::legacy::HistoryEntry {
            at: "2026-09-28T17:20:00Z".into(),
            event: "note".into(),
            text: "late".into(),
        });
    w.store
        .update(|rs| {
            rs.push(stored);
            Ok(())
        })
        .unwrap();
    w.spawn(planned, Some("again-1")).unwrap();
    let records = w.store.read().unwrap();
    assert_eq!(records.len(), 1, "updated in place, not pushed");
    let r = &records[0];
    assert_eq!(r.record_id, "rec-1");
    assert_eq!(r.role, "again-1");
    assert_eq!(r.execution_status(), ExecutionStatus::Starting);
    let events: Vec<_> = r.history.iter().map(|h| h.text.as_str()).collect();
    assert_eq!(events, ["written since the plan read it", "late", "more"]);
}

#[test]
fn a_resume_whose_record_vanished_is_refused() {
    let w = world();
    let planned = resume_plan(&finished());
    let err = w.spawn(planned, Some("again-1")).unwrap_err();
    assert!(
        matches!(&err, SpawnError::Store(e) if format!("{e:#}").contains("record rec-1 vanished before the resume")),
        "{err}"
    );
    assert!(w.store.read().unwrap().is_empty());
    assert!(w.pane_calls().is_empty());
}

#[test]
fn mut_01_every_brief_field_carries_its_value_from_the_spawn() {
    let ledger_dir = tempfile::tempdir().unwrap();
    let ledger_db = ledger_dir.path().join("horch.db");
    let w = world_with(&[
        ("HORCH_TEAMMATES_DIR", "/roster"),
        ("HORCH_LEDGER_DB", &ledger_db.to_string_lossy()),
        ("HORCH_CLAUDE_BIN", "/bin/claude-x"),
        ("HORCH_CODEX_BIN", "/bin/codex-x"),
        ("HORCH_PI_BIN", "/bin/pi-x"),
        ("HORCH_BACKEND", "hc"),
    ]);
    let mut plan = fresh("exec-1");
    plan.execution.workdir = Some("/work/alpha/wt".into());
    plan.report_to = ReportTarget::None;
    plan.controller = Some("ctl-1".into());
    let launch = plan.launch.clone();
    assert!(!launch.teammate.persona.is_empty());
    let tile = |_: &str, _: TilingMode| {};
    let service = ExecutionService {
        ctx: &w.ctx,
        store: &w.store,
        workspace: &w.fake,
        mailbox: &w.mailbox,
        tile: &tile,
        open_pane: None,
        ledger_worker: Some("worker-7"),
    };
    service.spawn(plan, Some("sonnet-9")).unwrap();

    let record = w.store.read().unwrap().remove(0);
    let brief = w.mailbox.recorded_brief(&record).unwrap();
    let state = w._tmp.path().join("state");
    let project = w.ctx.paths.project().unwrap();
    let same_resolved = serde_json::to_value(&brief.resolved).unwrap()
        == serde_json::to_value(&launch.teammate).unwrap();
    let rows = [
        ("schema", brief.schema == SCHEMA),
        ("role", brief.role == "sonnet-9"),
        ("teammate", brief.teammate == launch.teammate.name),
        ("agent", brief.agent == launch.teammate.agent.as_str()),
        ("model", brief.model == launch.model),
        ("record_id", brief.record_id == "exec-1"),
        ("session_id", brief.session == launch.session),
        ("resume", brief.session == launch.session),
        ("task", brief.task == "build"),
        ("project_dir", Path::new(&brief.project_dir) == project),
        (
            "state_dir",
            brief.state_dir.as_deref().map(Path::new) == Some(&state),
        ),
        (
            "claude_bin",
            brief.claude_bin.as_deref() == Some("/bin/claude-x"),
        ),
        (
            "codex_bin",
            brief.codex_bin.as_deref() == Some("/bin/codex-x"),
        ),
        ("resolved", same_resolved),
        (
            "persona",
            brief.persona.as_deref() == Some(launch.teammate.persona.as_str()),
        ),
        (
            "teammates_dir",
            brief.teammates_dir.as_deref() == Some("/roster"),
        ),
        (
            "workdir",
            brief.workdir.as_deref() == Some("/work/alpha/wt"),
        ),
        (
            "bin_overrides",
            brief.bin_overrides.pi.as_deref() == Some(Path::new("/bin/pi-x")),
        ),
        ("report_to", brief.report_to == ReportTarget::None),
        ("worker_id", brief.worker_id.as_deref() == Some("worker-7")),
        (
            "ledger_db",
            brief.ledger_db.as_deref().map(Path::new) == Some(&ledger_db),
        ),
        ("controller", brief.controller.as_deref() == Some("ctl-1")),
        ("backend", brief.backend == Backend::Hc),
    ];
    let lost: Vec<&str> = rows.iter().filter(|(_, ok)| !ok).map(|(f, _)| *f).collect();
    assert!(
        lost.is_empty(),
        "the written brief lost or changed: {lost:?}"
    );
    assert_every_field_has_a_row(&brief, &rows);
}

fn assert_every_field_has_a_row(brief: &Brief, rows: &[(&str, bool)]) {
    let written = serde_json::to_value(brief).unwrap();
    let unchecked: Vec<&String> = written
        .as_object()
        .unwrap()
        .keys()
        .filter(|key| !rows.iter().any(|(f, _)| f == key))
        .collect();
    assert!(
        unchecked.is_empty(),
        "brief fields without a row: {unchecked:?}"
    );
    assert_eq!(
        written.as_object().unwrap().len(),
        rows.len(),
        "a row names no brief field"
    );
}
