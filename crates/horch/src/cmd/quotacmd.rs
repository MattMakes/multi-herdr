use std::collections::BTreeMap;

use anyhow::Result;
use clap::Subcommand;
use horch_core::clock;
use horch_core::routing::policy::Policy;
use horch_core::routing::quota::{PoolReading, QuotaFile, QuotaView, POOLS};
use horch_core::routing::quota_override::{
    parse_used, OverrideRequest, QuotaHistoryEntry, StateRequest, WindowRequest,
};
use horch_core::routing::snapshot::{self, CommittedOverride, QuotaEnv};
use horch_core::runtime::RuntimeContext;

use crate::output;

#[derive(Subcommand)]
pub enum QuotaCommand {
    /// Override the measured use of 1 window, or force the state of a pool.
    Set {
        pool: String,
        /// The window: 5h, 7d, or <n>m, <n>h, <n>d.
        #[arg(long, value_name = "WINDOW", requires = "used")]
        window: Option<String>,
        /// A percentage (85%) or a fraction (0.85).
        #[arg(long, value_name = "VALUE", requires = "window")]
        used: Option<String>,
        /// The model family of a scoped window, for example fable.
        #[arg(long, value_name = "MODEL", requires = "window")]
        scope: Option<String>,
        /// Force this pool state: ok, tight or exhausted.
        #[arg(long, value_name = "STATE")]
        state: Option<String>,
        /// When the override ends (RFC 3339).
        #[arg(long, value_name = "TIME")]
        resets: Option<String>,
        /// Keep the override when a newer probe reads the pool.
        #[arg(long)]
        pin: bool,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Remove the overrides of a pool: all, 1 window, or the forced state.
    Clear {
        pool: String,
        #[arg(long, value_name = "WINDOW")]
        window: Option<String>,
        #[arg(long, value_name = "MODEL", requires = "window")]
        scope: Option<String>,
        #[arg(long)]
        state: bool,
    },
}

impl QuotaCommand {
    fn request(self) -> Result<OverrideRequest> {
        Ok(match self {
            QuotaCommand::Set {
                pool,
                window,
                used,
                scope,
                state,
                resets,
                pin,
                note,
            } => OverrideRequest::Set {
                pool,
                windows: window
                    .zip(used)
                    .map(|(window, used)| {
                        anyhow::Ok(WindowRequest {
                            window,
                            scope_model: scope,
                            used: parse_used(&used)?,
                            resets_at: resets.clone(),
                        })
                    })
                    .transpose()?
                    .into_iter()
                    .collect(),
                state: state.map(|state| StateRequest {
                    state,
                    resets_at: resets,
                }),
                hold: if pin { "pinned" } else { "until_probe" }.into(),
                note,
            },
            QuotaCommand::Clear {
                pool,
                window,
                scope,
                state,
            } => OverrideRequest::Clear {
                pool,
                window,
                scope_model: scope,
                state,
            },
        })
    }
}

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

pub fn run(
    ctx: &RuntimeContext,
    command: Option<QuotaCommand>,
    json: bool,
    refresh: bool,
) -> Result<()> {
    match command {
        Some(command) => change_override(ctx, command),
        None => quota(ctx, json, refresh),
    }
}

fn change_override(ctx: &RuntimeContext, command: QuotaCommand) -> Result<()> {
    let clearing = matches!(command, QuotaCommand::Clear { .. });
    let request = command.request()?;
    let root = ctx.paths.state_root.clone();
    let policy = load_policy(ctx, &root)?;
    let (env, now) = (quota_env(ctx), clock::now());
    let change = request.check(&snapshot::measured(&root, &env)?, now)?;
    let pool = change.pool().to_string();
    let done = snapshot::commit_override(&root, change, now, &policy, &env)?;
    if clearing {
        print_cleared(&pool, &done.history);
    }
    print_row(&pool, &done);
    Ok(())
}

fn print_cleared(pool: &str, cleared: &[QuotaHistoryEntry]) {
    if cleared.is_empty() {
        output::println(&format!("{pool}: no matching override"));
    }
    for entry in cleared {
        let what = match (&entry.window, &entry.scope_model) {
            (Some(window), Some(scope)) => format!(" {window}:{scope}"),
            (Some(window), None) => format!(" {window}"),
            (None, _) => String::new(),
        };
        output::println(&format!("{pool}{what}: override cleared"));
    }
}

fn print_row(pool: &str, done: &CommittedOverride) {
    let Some(reading) = assessed(&done.view).pools.remove(pool) else {
        return;
    };
    let pools = BTreeMap::from([(pool.to_string(), reading)]);
    let table = super::telemetry::pool_table(&pools, done.view.now, 100, &POOLS);
    output::println(&table.join("\n"));
}

fn quota(ctx: &RuntimeContext, json: bool, refresh: bool) -> Result<()> {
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
