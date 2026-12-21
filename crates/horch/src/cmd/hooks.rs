use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result};
use clap::{Subcommand, ValueEnum};
use horch_core::harness::hooks::{self, HookCall, HookHomes, Installed, Removed};
use horch_core::harness::HarnessKind;
use horch_core::runtime::{process, EnvSource, ProcessEnv, RuntimeContext};
use serde_json::json;

use crate::output;

#[derive(Subcommand)]
pub enum HooksCommand {
    /// Add horch hooks to the settings of each detected harness, so that
    /// operator sessions show in the journal. Keeps every other key.
    Install {
        /// Only this harness, detected or not.
        #[arg(long, value_enum)]
        harness: Option<Target>,
    },
    /// Remove the horch hooks. An unedited file gets its exact old bytes back.
    Remove {
        #[arg(long, value_enum)]
        harness: Option<Target>,
    },
    /// Say for each harness whether the horch hooks are installed.
    Status {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Target {
    Claude,
    Codex,
    Antigravity,
    Pi,
}

const ALL: [Target; 4] = [
    Target::Claude,
    Target::Codex,
    Target::Antigravity,
    Target::Pi,
];

const CODEX_APPROVE: &str = "codex: approve the horch hooks in Codex with /hooks";

impl Target {
    fn name(self) -> &'static str {
        match self {
            Target::Claude => "claude",
            Target::Codex => "codex",
            Target::Antigravity => "antigravity",
            Target::Pi => "pi",
        }
    }

    fn kind(self) -> HarnessKind {
        match self {
            Target::Claude => HarnessKind::Claude,
            Target::Codex => HarnessKind::Codex,
            Target::Antigravity => HarnessKind::Antigravity,
            Target::Pi => HarnessKind::Pi,
        }
    }

    fn binary(self, ctx: &RuntimeContext) -> &Path {
        let bins = &ctx.bins.harness;
        match self {
            Target::Claude => &bins.claude,
            Target::Codex => &bins.codex,
            Target::Antigravity => &bins.antigravity,
            Target::Pi => &bins.pi,
        }
    }

    fn config_dir(self, homes: &Homes) -> PathBuf {
        let or_home =
            |dir: &Option<PathBuf>, rel: &str| dir.clone().unwrap_or_else(|| homes.home.join(rel));
        match self {
            Target::Claude => or_home(&homes.claude_config_dir, ".claude"),
            Target::Codex => or_home(&homes.codex_home, ".codex"),
            Target::Antigravity => homes.home.join(".gemini"),
            Target::Pi => or_home(&homes.pi_agent_dir, ".pi/agent"),
        }
    }
}

struct Homes {
    home: PathBuf,
    claude_config_dir: Option<PathBuf>,
    codex_home: Option<PathBuf>,
    pi_agent_dir: Option<PathBuf>,
}

impl Homes {
    fn from_ctx(ctx: &RuntimeContext) -> Result<Homes> {
        let home = ctx
            .inherited
            .home_var
            .clone()
            .filter(|h| !h.is_empty())
            .context("HOME is not set, so horch cannot find the harness settings")?;
        Ok(Homes {
            home: PathBuf::from(home),
            claude_config_dir: ctx.inherited.claude_config_dir.clone(),
            codex_home: ctx.inherited.codex_home.clone(),
            pi_agent_dir: ProcessEnv
                .var("PI_CODING_AGENT_DIR")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
        })
    }

    fn hook_homes(&self) -> HookHomes<'_> {
        HookHomes {
            home: &self.home,
            claude_config_dir: self.claude_config_dir.as_deref(),
            codex_home: self.codex_home.as_deref(),
            pi_agent_dir: self.pi_agent_dir.as_deref(),
        }
    }
}

pub fn run(ctx: &RuntimeContext, command: HooksCommand) -> Result<ExitCode> {
    let homes = Homes::from_ctx(ctx)?;
    let failed = match command {
        HooksCommand::Install { harness } => install(ctx, &homes, harness),
        HooksCommand::Remove { harness } => remove(ctx, &homes, harness),
        HooksCommand::Status { json } => {
            status(&homes, json)?;
            false
        }
    };
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn detected(ctx: &RuntimeContext, homes: &Homes, target: Target) -> bool {
    let bin = target.binary(ctx);
    let on_path = if bin.components().count() > 1 {
        bin.is_file()
    } else {
        process::which(
            ctx.inherited.path.as_deref(),
            ctx.inherited.pathext.as_deref(),
            &bin.to_string_lossy(),
        )
        .is_some()
    };
    on_path || target.config_dir(homes).is_dir()
}

fn report(target: Target, outcome: Result<&str>) -> bool {
    match outcome {
        Ok(line) => {
            output::println(&format!("{}: {line}", target.name()));
            false
        }
        Err(e) => {
            eprintln!("horch: {}: {e:#}", target.name());
            true
        }
    }
}

fn install(ctx: &RuntimeContext, homes: &Homes, only: Option<Target>) -> bool {
    let call = HookCall {
        horch: &ctx.bins.horch_exe,
        extra: &[],
    };
    let mut failed = false;
    for target in only.map_or(ALL.to_vec(), |t| vec![t]) {
        if only.is_none() && !detected(ctx, homes, target) {
            report(target, Ok("skipped, not detected"));
            continue;
        }
        let outcome = hooks::install(
            target.kind(),
            &homes.hook_homes(),
            &ctx.paths.state_root,
            &call,
        );
        let done = outcome.is_ok();
        failed |= report(
            target,
            outcome.map(|o| match o {
                Installed::Written => "installed",
                Installed::AlreadyInstalled => "already installed",
            }),
        );
        if done && matches!(target, Target::Codex) {
            output::println(CODEX_APPROVE);
        }
    }
    failed
}

fn remove(ctx: &RuntimeContext, homes: &Homes, only: Option<Target>) -> bool {
    let mut failed = false;
    for target in only.map_or(ALL.to_vec(), |t| vec![t]) {
        let outcome = hooks::remove(target.kind(), &homes.hook_homes(), &ctx.paths.state_root);
        failed |= report(
            target,
            outcome.map(|o| match o {
                Removed::Restored | Removed::Stripped => "removed",
                Removed::NotInstalled => "not installed",
            }),
        );
    }
    failed
}

fn status(homes: &Homes, json: bool) -> Result<()> {
    let mut rows = Vec::new();
    for target in ALL {
        let installed = hooks::installed(target.kind(), &homes.hook_homes())
            .with_context(|| format!("read the {} hooks", target.name()))?;
        rows.push((target, installed));
    }
    if json {
        let doc: Vec<_> = rows
            .iter()
            .map(|(t, installed)| json!({ "harness": t.name(), "installed": installed }))
            .collect();
        output::println(&serde_json::to_string_pretty(&doc)?);
        return Ok(());
    }
    for (target, installed) in rows {
        let state = if installed {
            "installed"
        } else {
            "not installed"
        };
        output::println(&format!("{}: {state}", target.name()));
    }
    Ok(())
}
