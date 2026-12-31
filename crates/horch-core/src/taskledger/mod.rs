pub mod auto_spawn;
pub mod background;
pub mod catch_up;
pub mod compactions;
pub mod contention;
pub mod debug;
pub mod evidence;
pub mod facts;
pub mod finish;
pub mod gates;
pub mod gh;
pub mod git;
pub mod group;
pub mod handoffs;
pub mod idle_nudge;
pub mod import;
pub mod loops;
pub mod map;
pub mod model;
pub mod orchestrator;
pub mod orchestrator_heartbeat;
pub mod orchestrator_steps;
pub mod outbox;
pub mod presence;
pub mod prestage;
pub mod run_merge;
pub mod run_state;
pub mod runs;
pub mod safeguard;
pub mod schema;
pub mod searches;
pub mod session_liveness;
pub mod sessions;
pub mod sql_words;
pub mod status;
pub mod step_back;
pub mod stop;
pub mod store;
pub mod supervisor;
pub mod takeover;
pub mod tasks;
pub mod teams;
pub mod timer;
pub mod triage;
pub mod util;
pub mod wait_reason;
pub mod wakes;
pub mod watchdog;
pub mod workers;
pub mod worktree_ops;

pub use store::Store;

use anyhow::Result;

use crate::runtime::RuntimeContext;

pub fn open(ctx: &RuntimeContext) -> Result<Store> {
    let store = Store::open(&ctx.paths.ledger_db)?;
    if let Some(wait) = ctx.settings.ledger_wait {
        store.wait_for_lock(wait)?;
    }
    Ok(store)
}

pub fn open_existing(ctx: &RuntimeContext) -> Result<Option<Store>> {
    if !ctx.paths.ledger_db.is_file() {
        return Ok(None);
    }
    open(ctx).map(Some)
}

pub fn open_existing_read_only(ctx: &RuntimeContext) -> Result<Option<Store>> {
    if !ctx.paths.ledger_db.is_file() {
        return Ok(None);
    }
    Store::open_read_only(&ctx.paths.ledger_db).map(Some)
}
