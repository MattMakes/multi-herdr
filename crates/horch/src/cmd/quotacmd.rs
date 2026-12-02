use anyhow::Result;
use horch_core::clock;
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{PoolReading, QuotaFile, QuotaView};
use horch_core::routing::snapshot::{self, QuotaEnv};
use horch_core::runtime::RuntimeContext;

use crate::output;

pub fn load_policy(ctx: &RuntimeContext, root: &std::path::Path) -> Result<Policy> {
    Policy::load(root, ctx.settings.balance_override.as_deref())
}

pub fn quota_env(ctx: &RuntimeContext) -> QuotaEnv {
    QuotaEnv::from_context(ctx)
}

pub fn assessed(view: &QuotaView) -> QuotaFile {
    let mut file = view.file.clone();
    file.written_at = file.written_at.or_else(|| Some(clock::stamp(view.now)));
    for (name, reading) in file.pools.iter_mut() {
        let a = view.assess_shown(name);
        reading.state = a.state.as_str().to_string();
        reading.reason = Some(a.reason);
    }
    file
}

pub fn quota(ctx: &RuntimeContext, json: bool, refresh: bool) -> Result<()> {
    let root = ctx.paths.state_root.clone();
    super::telemetry::report_failed_start(&root);
    let policy = load_policy(ctx, &root)?;
    let env = quota_env(ctx);
    let now = clock::now();
    let (view, succeeded) = if refresh {
        snapshot::refresh(&root, now, &policy, &env)?
    } else {
        (snapshot::obtain(&root, now, &policy, false, &env)?, true)
    };
    if json {
        output::println(&serde_json::to_string_pretty(&assessed(&view))?);
    } else {
        print_quota(&view, refresh && !view.from_override);
    }
    anyhow::ensure!(
        succeeded,
        "quota refresh failed: no provider returned a new reading"
    );
    Ok(())
}

fn print_quota(view: &QuotaView, refreshed: bool) {
    let file = assessed(view);
    output::print(&super::telemetry::pool_table(&file.pools, view.now, 100, &[]).join("\n"));
    output::println("");
    for (name, r) in &file.pools {
        print_reading_age(view, name, r, refreshed);
        if r.state == "unknown" {
            if let Some(reason) = &r.reason {
                output::println(&format!("{name}: {reason}"));
            }
        }
        if let Some(e) = &r.error {
            output::println(&format!("{name}: {e}"));
        }
    }
}

fn print_reading_age(view: &QuotaView, name: &str, reading: &PoolReading, refreshed: bool) {
    let Some(at) = reading.observed_at.as_deref() else {
        return;
    };
    let age = clock::parse(at).map(|t| (view.now - t).num_minutes().max(0));
    if reading.source.as_deref() == Some("rollout") {
        let age = age.map(|m| format!(", {m} min old")).unwrap_or_default();
        output::println(&format!("{name}: from a rollout written {at}{age}"));
    } else if refreshed && reading.error.is_some() && !reading.windows.is_empty() {
        if let Some(age) = age {
            output::println(&format!("{name}: last reading {age} min old"));
        }
    }
}
