use std::path::PathBuf;

use anyhow::{Context, Result};
use horch_core::execution::store::ExecutionStore;
use horch_core::runtime::{Backend, RuntimeContext};
use horch_core::taskledger::model::VerifyProfile;
use horch_core::taskledger::orchestrator::{self, Respawn};
use horch_core::taskledger::presence::Lock;
use horch_core::taskledger::workers;
use horch_core::workspace::model::NewWorkspace;
use horch_core::workspace::PaneHost;

use super::{fleet_with, FleetFlavor, FleetOptions};

pub(super) fn respawn_pane(herdr: &PaneHost, respawn: &Respawn) -> Result<NewWorkspace> {
    let ws = &respawn.workspace_id;
    let pane = match respawn
        .old_pane_id
        .as_deref()
        .filter(|p| herdr.pane_exists(p))
    {
        Some(p) => p.to_string(),
        None => herdr.tab_new(ws, "orchestrator", &respawn.project_root)?,
    };
    Ok(NewWorkspace {
        workspace_id: ws.clone(),
        root_pane_id: pane,
        tab_id: None,
    })
}

fn backend_of_old_orchestrator(ctx: &RuntimeContext, respawn: &Respawn) -> Result<Option<Backend>> {
    let Some(store) = horch_core::taskledger::open_existing(ctx)? else {
        return Ok(None);
    };
    let old = workers::find(store.conn(), &respawn.old_worker_id)
        .context("reading the backend of the earlier orchestrator from the task ledger")?;
    Ok(old.map(|o| o.backend))
}

pub fn respawn_orchestrator(ctx: &RuntimeContext, respawn: &Respawn) -> Result<()> {
    let mut project = ctx.clone();
    if let Some(backend) = backend_of_old_orchestrator(ctx, respawn)? {
        project.herdr.backend = backend;
    }
    project.paths.project_dir = Some(PathBuf::from(&respawn.project_root));
    let flavor = ExecutionStore::open_in(&project)
        .ok()
        .and_then(|l| {
            l.live_for_role("orchestrator", Some(&respawn.workspace_id))
                .ok()
                .flatten()
        })
        .map(|r| flavor_of_model(&r.model))
        .unwrap_or_default();
    let steps: Vec<_> = respawn
        .finish_steps
        .iter()
        .filter_map(|s| horch_core::taskledger::model::StepName::parse(s).ok())
        .collect();
    let options = FleetOptions {
        no_update: true,
        resume: None,
        verify: VerifyProfile::of_steps(&steps),
        auto_merge: None,
        respawn: Some(respawn.clone()),
    };
    fleet_with(&project, Some(&respawn.project_root), flavor, &options)
}

fn flavor_of_model(model: &str) -> FleetFlavor {
    [
        FleetFlavor::Opus,
        FleetFlavor::Fable,
        FleetFlavor::Astra,
        FleetFlavor::Sol,
    ]
    .into_iter()
    .find(|f| f.model() == model)
    .unwrap_or_default()
}

pub(super) fn respawn_handoff(ctx: &RuntimeContext, workspace: &str) -> Result<PathBuf> {
    let state_root = &ctx.paths.state_root;
    match horch_core::taskledger::open_existing(ctx)? {
        Some(store) => orchestrator::respawn_handoff(store.conn(), state_root, workspace)
            .context("reading the handoff of the earlier orchestrator from the task ledger"),
        None => Ok(horch_core::compaction::policy::handoff_path(
            state_root,
            workspace,
            orchestrator::ROLE,
        )),
    }
}

pub(super) fn respawn_setting(ctx: &RuntimeContext) -> Option<(String, i64)> {
    orchestrator::parse_respawn_env(ctx.settings.orchestrator_respawn.as_deref()?)
}

pub(super) fn hold_orchestrator_lock(
    ctx: &RuntimeContext,
    workspace: &str,
) -> Result<horch_core::fsx::DirLockGuard> {
    let dir = orchestrator::lock_dir(&ctx.paths.ledger_db);
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("creating the lock folder {}", dir.display()))?;
    match orchestrator::lock(&dir, workspace)? {
        Some(guard) => Ok(guard),
        None => {
            let pid = match orchestrator::lock_owner(&dir, workspace) {
                Lock::Held(h) => format!(" (PID {})", h.pid),
                Lock::Unclear(why) | Lock::Foreign(why) => anyhow::bail!(
                    "horch cannot tell whether an orchestrator runs in workspace {workspace} \
                     ({why}); 1 workspace has 1 orchestrator. Start this one in another workspace"
                ),
                Lock::Free | Lock::Ended(_) => String::new(),
            };
            anyhow::bail!(
                "an orchestrator already runs in workspace {workspace}{pid}; \
                 1 workspace has 1 orchestrator"
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::tests::{ledger_ctx, respawn};
    use super::*;

    fn respawn_herdr(dir: &Path) -> PaneHost {
        let bin = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &bin,
            "#!/bin/sh\n\
             case \"$*\" in\n\
             'pane get p1') echo '{\"result\":{\"pane\":{\"pane_id\":\"p1\"}}}' ;;\n\
             'tab create --workspace w1 --label orchestrator --cwd /repo --no-focus') echo '{\"result\":{\"root_pane\":{\"pane_id\":\"p10\"}}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\n\
             esac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        crate::test_support::herdr_at(&bin)
    }

    #[test]
    fn trf_38_a_respawn_runs_in_the_old_pane_or_in_a_tab_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let herdr = respawn_herdr(dir.path());
        let ws = respawn_pane(&herdr, &respawn(Some("p1"))).unwrap();
        assert_eq!(
            (ws.workspace_id.as_str(), ws.root_pane_id.as_str()),
            ("w1", "p1")
        );
        let ws = respawn_pane(&herdr, &respawn(Some("p-gone"))).unwrap();
        assert_eq!(
            ws.root_pane_id, "p10",
            "a gone pane: a new pane in the same workspace"
        );
        let ws = respawn_pane(&herdr, &respawn(None)).unwrap();
        assert_eq!(
            (ws.workspace_id.as_str(), ws.root_pane_id.as_str()),
            ("w1", "p10")
        );
    }

    #[test]
    fn trf_38_a_respawn_keeps_the_flavor_of_the_dead_orchestrator() {
        for f in [
            FleetFlavor::Opus,
            FleetFlavor::Fable,
            FleetFlavor::Astra,
            FleetFlavor::Sol,
        ] {
            assert_eq!(flavor_of_model(f.model()), f);
        }
        assert_eq!(flavor_of_model("some-model"), FleetFlavor::Opus);
    }

    #[test]
    fn trf_40_a_second_fleet_orchestrator_in_a_workspace_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ledger_ctx(dir.path());
        let held = hold_orchestrator_lock(&ctx, "w1").unwrap();
        let err = hold_orchestrator_lock(&ctx, "w1").unwrap_err().to_string();
        assert!(
            err.contains(&format!(
                "an orchestrator already runs in workspace w1 (PID {})",
                std::process::id()
            )),
            "{err}"
        );
        assert!(
            hold_orchestrator_lock(&ctx, "w2").is_ok(),
            "1 lock per workspace"
        );
        drop(held);
        assert!(
            hold_orchestrator_lock(&ctx, "w1").is_ok(),
            "free after the agent ends"
        );
    }
}
