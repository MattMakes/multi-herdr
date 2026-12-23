use anyhow::Result;
use horch_core::runtime::RuntimeContext;
use horch_core::telemetry::invocations::InvokedBy;
use horch_core::workspace::model::Direction;

use crate::cmd::{spawn, taskledger, worktree};

pub(super) fn start_worktree_steward(ctx: &RuntimeContext) {
    let rows = match worktree::triage_rows(ctx, horch_core::taskledger::triage::Measure::Ids) {
        Ok(rows) => rows,
        Err(e) => {
            println!("warning: the worktree triage did not run: {e:#}");
            return;
        }
    };
    if rows.is_empty() {
        return;
    }
    println!(
        "{} parked worktrees: starting the worktree steward...",
        rows.len()
    );
    let queued = steward_task(rows.len()).and_then(|args| taskledger::queue_one_off(ctx, args));
    let run = match queued {
        Ok(run) => run,
        Err(e) => {
            println!("warning: the worktree steward task was not queued: {e:#}");
            return;
        }
    };
    let args = steward_spawn_args(&run.slug);
    if let Err(e) = spawn::spawn(&steward_context(ctx), args) {
        println!("warning: the worktree steward did not start: {e:#}");
    }
}

fn steward_context(ctx: &RuntimeContext) -> RuntimeContext {
    let mut ctx = ctx.clone();
    ctx.settings.invoked_by = Some(InvokedBy::HORCH.to_string());
    ctx
}

const WORKTREE_STEWARD: &str = "worktree-steward";

fn steward_task(parked: usize) -> Result<taskledger::TaskArgs> {
    #[derive(clap::Parser)]
    struct Task {
        #[command(flatten)]
        args: taskledger::TaskArgs,
    }
    let title = format!("parked worktrees: {parked}");
    let argv = [
        "task",
        title.as_str(),
        "--persona",
        WORKTREE_STEWARD,
        "--check",
        "none",
    ];
    Ok(<Task as clap::Parser>::try_parse_from(argv)?.args)
}

fn steward_spawn_args(run: &str) -> spawn::SpawnArgs {
    spawn::SpawnArgs {
        teammate: Some(WORKTREE_STEWARD.to_string()),
        task: String::new(),
        resume: None,
        phase: None,
        effort: None,
        model: None,
        role: None,
        from_pane: None,
        direction: Direction::Right,
        tiling: horch_core::execution::TilingMode::Automatic,
        exact: false,
        force: false,
        replaces: None,
        run: Some(run.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_ctx;
    use super::*;

    #[test]
    fn trf_43_the_steward_task_is_queued_and_its_spawn_has_no_task_text() {
        use horch_core::taskledger::{runs, tasks, Store};
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let env = horch_core::runtime::MapEnv::new(&root)
            .with("HORCH_PROJECT_DIR", root.to_str().unwrap())
            .with("HORCH_WORKSPACE_ID", "w7");
        let mut ctx = RuntimeContext::from_env(&env).unwrap();
        ctx.paths.ledger_db = dir.path().join("ledger.sqlite3");

        let run = taskledger::queue_one_off(&ctx, steward_task(3).unwrap()).unwrap();

        let store = Store::open(&ctx.paths.ledger_db).unwrap();
        let all = runs::of_project(store.conn(), &root.canonicalize().unwrap()).unwrap();
        assert_eq!(all.len(), 1, "{all:?}");
        assert_eq!(all[0].workspace_id.as_deref(), Some("w7"));
        let queued = tasks::of_run(store.conn(), &all[0].run_id).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].title, "parked worktrees: 3");
        assert_eq!(queued[0].claimable_by.as_deref(), Some(WORKTREE_STEWARD));
        assert_eq!(queued[0].status, "queued");
        assert_eq!(run.run_id, all[0].run_id);

        let args = steward_spawn_args(&run.slug);
        assert_eq!(args.run.as_deref(), Some("solo-parked-worktrees-3"));
        assert_eq!(args.teammate.as_deref(), Some(WORKTREE_STEWARD));
        assert_eq!(args.from_pane, None);
    }

    #[test]
    fn the_steward_is_spawned_by_horch() {
        let ctx = steward_context(&test_ctx());
        assert_eq!(ctx.settings.invoked_by.as_deref(), Some("horch"));
    }
}
