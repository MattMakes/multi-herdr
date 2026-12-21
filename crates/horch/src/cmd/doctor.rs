use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Result};
use horch_core::harness::inventory::BinaryFacts;
use horch_core::harness::HarnessKind;
use horch_core::roster::{operator_effort_warnings, Requirement, Roster};
use horch_core::runtime::bins::{host_tool_bin, BLENDER_APP, GODOT_APP, GODOT_MONO_APP};
use horch_core::runtime::{process, RuntimeContext};
use horch_core::sweep;
use horch_core::taskledger::timer::Agent;
use horch_core::usage::has_transcript;
use horch_core::workspace::PaneHost;

pub fn doctor(ctx: &RuntimeContext, clean: bool) -> Result<()> {
    check(ctx)?;
    println!("{} is installed and reachable.", ctx.herdr.backend);
    println!("{}", other_backend_line(ctx));
    match ctx.herdr.backend {
        horch_core::runtime::Backend::Herdr => {
            super::delivery_probe::doctor(ctx);
            super::restore::warn_if_resume_on(ctx);
        }
        horch_core::runtime::Backend::Hc => {
            if PaneHost::of(ctx).window_open() == Some(true) {
                super::delivery_probe::doctor(ctx);
            } else {
                eprintln!(
                    "warning: the Herdr app window is closed: a new fleet cannot start, a running one continues"
                );
            }
            println!(
                "note: on hc, a sandboxed agent can reach the herdr-core socket, which can run programs outside the sandbox"
            );
        }
    }
    let mut roster = super::load_roster_unwarned(ctx, None)?;
    if let Ok(project) = ctx.paths.project() {
        roster = roster.with_project_facts(horch::project::project_facts(&project));
    }
    for problem in service_problems(ctx, &roster) {
        eprintln!("warning: {problem}");
    }
    if let Some(warning) = ctx.paths.ledger_isolation_warning() {
        eprintln!("warning: {warning}");
    }
    report_roster(&roster);
    let (notes, warnings) = host_warnings(ctx, &roster);
    for n in &notes {
        println!("note: {n}");
    }
    for w in &warnings {
        eprintln!("warning: {w}");
    }
    report_stale_state(ctx, clean);
    Ok(())
}

fn report_stale_state(ctx: &RuntimeContext, clean: bool) {
    let (lines, warnings) = stale_state(ctx, clean);
    for w in &warnings {
        eprintln!("warning: stale state: {w}");
    }
    for line in &lines {
        println!("{line}");
    }
}

fn stale_state(ctx: &RuntimeContext, clean: bool) -> (Vec<String>, Vec<String>) {
    let per_kind = |counts: &BTreeMap<sweep::Kind, usize>| {
        counts
            .iter()
            .map(|(kind, n)| format!("  {n} {}", kind.label()))
            .collect::<Vec<_>>()
    };
    let not_checked_line = |b: horch_core::runtime::Backend| {
        format!("stale state: not checked for {b}, as it does not answer")
    };
    if clean {
        let (applied, unreachable) = sweep::clean_all(ctx, sweep::DOCTOR_BUDGET);
        let mut lines = vec![format!("stale state: removed {}", applied.total())];
        lines.extend(per_kind(&applied.removed));
        lines.extend(unreachable.into_iter().map(not_checked_line));
        return (lines, applied.errors);
    }
    let (plan, answered, unreachable) = sweep::plan_all(ctx, sweep::DOCTOR_BUDGET);
    let mut lines: Vec<String> = unreachable.iter().copied().map(not_checked_line).collect();
    if answered == 0 {
        if lines.is_empty() {
            lines.push("stale state: not checked, as herdr does not answer".to_string());
        }
        return (lines, Vec::new());
    }
    let counts = plan.counts();
    let total: usize = counts.values().sum();
    lines.push(match total {
        0 => "stale state: none".to_string(),
        n => format!("stale state: {n} (`horch doctor --clean` removes it)"),
    });
    lines.extend(per_kind(&counts));
    (lines, Vec::new())
}

fn report_roster(roster: &Roster) {
    let problems = roster.check();
    if problems.is_empty() {
        println!(
            "roster: {} teammates, {} offered to the orchestrator.",
            roster.names().len(),
            roster.offered().len()
        );
        return;
    }
    eprintln!(
        "roster has {} problem(s) (see horch teammates --check):",
        problems.len()
    );
    for p in &problems {
        eprintln!("  {p}");
    }
}

fn host_warnings(ctx: &RuntimeContext, roster: &Roster) -> (Vec<String>, Vec<String>) {
    let path = ctx.inherited.path.as_deref();
    let pathext = ctx.inherited.pathext.as_deref();
    let tools = HostTools {
        blender_path: ctx.inherited.blender_path.as_deref(),
        blender_app: BLENDER_APP.map(Path::new),
        godot_path: ctx.inherited.godot_path.as_deref(),
        godot_mono_path: ctx.inherited.godot_mono_path.as_deref(),
        godot_mono_app: GODOT_MONO_APP.map(Path::new),
    };
    let (note, export_problem) = match xcode_export_check(roster, path, pathext) {
        Some(ExportCheck::Note(n)) => (Some(n), None),
        Some(ExportCheck::Problem(p)) => (None, Some(p)),
        None => (None, None),
    };
    let home = ctx.inherited.home_var.as_deref().map(Path::new);
    let codex_home = horch_core::harness::codex::codex_home(
        &ctx.paths.home,
        ctx.inherited.codex_home.as_deref(),
    );
    let facts = super::agentlist::gather(ctx, true);
    let warnings = requirement_problems(
        roster,
        path,
        pathext,
        tools,
        &ctx.bins.harness.git,
        ctx.paths.project().ok().as_deref(),
    )
    .into_iter()
    .chain(project_fact_problems(roster, path, pathext))
    .chain(antigravity_problem(
        roster,
        path,
        pathext,
        &ctx.bins.harness.antigravity,
    ))
    .chain(export_problem)
    .chain(broken_harness_warnings(&facts))
    .chain(reviewer_warnings(roster, &facts))
    .chain(watchdog_blind_warnings(watchdog_capabilities(roster)))
    .chain(stale_skill_warnings(&ctx.paths.home))
    .chain(skill_tool_warnings(
        roster,
        path,
        pathext,
        ctx.bins.current_exe.as_deref(),
    ))
    .chain(operator_effort_warnings(
        home,
        &codex_home,
        ctx.inherited.claude_code_effort_level.as_deref(),
    ))
    .collect();
    (note.into_iter().collect(), warnings)
}

fn stale_skill_warnings(home: &Path) -> Vec<String> {
    let dir = home.join(".claude").join("skills");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("herdr-"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            format!(
                "ambient skill {} can shadow the fleet briefing. \
                 The briefing that horch compiles into each pane is canonical. \
                 Remove the entry if a fleet pane follows its old commands.",
                dir.join(name).display()
            )
        })
        .collect()
}

const MIN_HC_VERSION: (u32, u32, u32) = (0, 1, 21);
const MIN_HERDR_APP_VERSION: (u32, u32, u32) = (0, 1, 16);

fn other_backend_line(ctx: &RuntimeContext) -> String {
    let other = match ctx.herdr.backend {
        horch_core::runtime::Backend::Herdr => horch_core::runtime::Backend::Hc,
        horch_core::runtime::Backend::Hc => horch_core::runtime::Backend::Herdr,
    };
    if !horch_core::workspace::is_installed(ctx, other) {
        return format!("not found: {other}");
    }
    if PaneHost::for_backend(ctx, other).server_reachable() {
        format!("also found: {other} (reachable)")
    } else {
        format!("also found: {other} (not running)")
    }
}

fn parse_semver(text: &str) -> Option<(u32, u32, u32)> {
    text.split_whitespace().find_map(|tok| {
        let tok = tok.trim_start_matches('v');
        let core = tok.split('-').next().unwrap_or(tok);
        let core = core.split('+').next().unwrap_or(core);
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some((major, minor, patch))
    })
}

fn check_min_version(
    ctx: &RuntimeContext,
    label: &str,
    bin: &Path,
    min: (u32, u32, u32),
) -> Result<()> {
    let exe = if bin.components().count() > 1 {
        bin.is_file().then(|| bin.to_path_buf())
    } else {
        process::which(
            ctx.inherited.path.as_deref(),
            ctx.inherited.pathext.as_deref(),
            &bin.to_string_lossy(),
        )
    };
    let Some(exe) = exe else {
        bail!(
            "{label} CLI not found on PATH.\n\
             Install the Herdr app, or pass --backend herdr to use the herdr TUI."
        );
    };
    let mut cmd = Command::new(&exe);
    cmd.arg("--version");
    for key in horch_core::harness::launch::FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    let out = cmd
        .output()
        .map_err(|e| anyhow::anyhow!("running `{label} --version`: {e}"))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        bail!(
            "`{label} --version` exited with {}{}",
            out.status,
            said(label, &combined)
        );
    }
    let Some(found) = parse_semver(&combined) else {
        bail!(
            "`{label} --version` did not report a version (needed {}.{}.{} or newer){}",
            min.0,
            min.1,
            min.2,
            said(label, &combined)
        );
    };
    if found < min {
        bail!(
            "{label} {}.{}.{} is too old; horch needs {label} {}.{}.{} or newer",
            found.0,
            found.1,
            found.2,
            min.0,
            min.1,
            min.2
        );
    }
    Ok(())
}

pub fn check(ctx: &RuntimeContext) -> Result<()> {
    if ctx.herdr.backend == horch_core::runtime::Backend::Hc {
        check_min_version(ctx, "hc", &ctx.bins.harness.hc, MIN_HC_VERSION)?;
        check_min_version(
            ctx,
            "herdr-app",
            &ctx.bins.harness.herdr_app,
            MIN_HERDR_APP_VERSION,
        )?;
        if !PaneHost::of(ctx).server_reachable() {
            bail!("herdr-core is not running; open the Herdr app");
        }
        return Ok(());
    }
    let herdr_bin = ctx.bins.harness.herdr.clone();
    let found = if herdr_bin.components().count() > 1 {
        herdr_bin.is_file()
    } else {
        process::which(
            ctx.inherited.path.as_deref(),
            ctx.inherited.pathext.as_deref(),
            &herdr_bin.to_string_lossy(),
        )
        .is_some()
    };
    if !found {
        bail!(
            "herdr CLI not found on PATH.\n\
             Install it with `herdr-install`, or see https://herdr.dev/docs/install/"
        );
    }
    if !PaneHost::of(ctx).server_reachable() {
        bail!(
            "herdr server is not reachable (herdr workspace list failed). Checks:\n\
             \x20 - is a herdr session running? (launch the herdr app, or `herdr server` headless)\n\
             \x20 - `herdr status` shows the expected socket path; export HERDR_SESSION /\n\
             \x20   HERDR_SOCKET_PATH if you run a non-default session"
        );
    }
    Ok(())
}

fn broken_harness_warnings(
    facts: &std::collections::BTreeMap<&'static str, BinaryFacts>,
) -> Vec<String> {
    facts
        .iter()
        .filter_map(|(name, f)| {
            let why = f.broken.as_deref()?.trim_end_matches('.');
            Some(format!(
                "harness {name} is broken: {why}. The quota probe marks it broken and \
                 routing then does not choose its teammates. Fix `{name} --version` first."
            ))
        })
        .collect()
}

const REVIEWERS: [&str; 2] = ["codex-reviewer", "architect-reviewer"];

fn reviewer_warnings(
    roster: &Roster,
    facts: &std::collections::BTreeMap<&'static str, BinaryFacts>,
) -> Vec<String> {
    REVIEWERS
        .into_iter()
        .filter_map(|name| {
            let why = match roster.get(name) {
                None => "it is not in the roster".to_string(),
                Some(t) => {
                    let harness = t.agent.as_str();
                    let f = facts.get(harness)?;
                    match (&f.path, &f.broken) {
                        (None, _) => format!("the {harness} binary is not installed"),
                        (_, Some(_)) => format!("the {harness} binary is broken"),
                        _ => return None,
                    }
                }
            };
            Some(format!(
                "reviewer {name} cannot run on this host: {why}. Code-sweep reviews \
                 for it cannot start."
            ))
        })
        .collect()
}

fn watchdog_capabilities(roster: &Roster) -> impl Iterator<Item = (HarnessKind, bool, bool)> + '_ {
    roster.offered().into_iter().map(|t| {
        let kind = t.agent;
        (
            kind,
            Agent::of_harness(kind.as_str()).is_some(),
            has_transcript(kind),
        )
    })
}

fn watchdog_blind_warnings(
    harnesses: impl IntoIterator<Item = (HarnessKind, bool, bool)>,
) -> Vec<String> {
    let mut seen = Vec::new();
    for (kind, has_timer, has_transcript) in harnesses {
        let blind = kind != HarnessKind::None && !has_timer && !has_transcript;
        if blind && !seen.contains(&kind) {
            seen.push(kind);
        }
    }
    seen.into_iter()
        .map(|k| {
            format!(
                "harness {} has no timer format and no transcript lookup, so the watchdog \
                 cannot see the progress of its workers.",
                k.as_str()
            )
        })
        .collect()
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HostTools<'a> {
    pub blender_path: Option<&'a OsStr>,
    pub blender_app: Option<&'a Path>,
    pub godot_path: Option<&'a OsStr>,
    pub godot_mono_path: Option<&'a OsStr>,
    pub godot_mono_app: Option<&'a Path>,
}

pub(crate) fn requirement_problems(
    roster: &Roster,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    tools: HostTools<'_>,
    git: &Path,
    project: Option<&Path>,
) -> Vec<String> {
    let offered = roster.offered();
    [
        Requirement::Xcode,
        Requirement::Blender,
        Requirement::Godot,
        Requirement::Rust,
        Requirement::GitLfs,
        Requirement::Docker,
        Requirement::Node,
    ]
    .into_iter()
    .filter_map(|requirement| {
        let needed_by: Vec<&str> = offered
            .iter()
            .filter(|t| t.requires.contains(&requirement))
            .map(|t| t.name.as_str())
            .collect();
        (!needed_by.is_empty()).then_some((requirement, needed_by.join(", ")))
    })
    .flat_map(|(requirement, needed_by)| {
        problems_for(requirement, path, pathext, tools, git, project)
            .into_iter()
            .map(move |problem| {
                format!(
                    "{} (needed by {needed_by}): {problem}",
                    requirement.as_str()
                )
            })
    })
    .collect()
}

fn problems_for(
    requirement: Requirement,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    tools: HostTools<'_>,
    git: &Path,
    project: Option<&Path>,
) -> Vec<String> {
    let problem = match requirement {
        Requirement::Docker => docker_problem(path, pathext),
        Requirement::Xcode => xcode_problem(path, pathext),
        Requirement::Blender => {
            blender_problem(path, pathext, tools.blender_path, tools.blender_app)
        }
        Requirement::Godot => {
            godot_problem(path, pathext, tools.godot_path, GODOT_APP.map(Path::new))
        }
        Requirement::Rust => return rust_problems(path, pathext),
        Requirement::GitLfs => {
            git_lfs_problem(path, pathext, git).or_else(|| project.and_then(lfs_rule_problem))
        }
        Requirement::Node => node_problem(path, pathext),
    };
    let lfs = (requirement == Requirement::Godot && project.is_some_and(godot_lfs_rules))
        .then(|| git_lfs_problem(path, pathext, git))
        .flatten();
    let csharp = (requirement == Requirement::Godot && project.is_some_and(csharp_project))
        .then(|| godot_csharp_problems(path, pathext, tools.godot_mono_path, tools.godot_mono_app));
    problem
        .into_iter()
        .chain(lfs)
        .chain(csharp.into_iter().flatten())
        .collect()
}

fn godot_lfs_rules(project: &Path) -> bool {
    std::fs::read_to_string(project.join(".gitattributes"))
        .is_ok_and(|text| text.contains("filter=lfs"))
}

fn rust_tool_problem(
    path: Option<&OsStr>,
    pathext: Option<&str>,
    tool: &str,
    args: &[&str],
    fix: &str,
) -> Option<String> {
    let Some(bin) = process::which(path, pathext, tool) else {
        return Some(format!("{tool} not found on PATH. {fix}"));
    };
    match Command::new(&bin).args(args).output() {
        Ok(out) if out.status.success() => None,
        Ok(out) => Some(format!(
            "`{tool} {}` failed ({}). {fix}{}",
            args.join(" "),
            out.status,
            said(tool, &String::from_utf8_lossy(&out.stderr))
        )),
        Err(e) => Some(format!("could not run {}: {e}. {fix}", bin.display())),
    }
}

fn rust_problems(path: Option<&OsStr>, pathext: Option<&str>) -> Vec<String> {
    const RUSTUP: &str = "Install Rust from https://rustup.rs.";
    let cargo = rust_tool_problem(path, pathext, "cargo", &["--version"], RUSTUP);
    let rustc = rust_tool_problem(path, pathext, "rustc", &["--version"], RUSTUP);
    let clippy = cargo.is_none().then(|| {
        rust_tool_problem(
            path,
            pathext,
            "cargo",
            &["clippy", "--version"],
            "Run `rustup component add clippy`.",
        )
    });
    cargo
        .into_iter()
        .chain(rustc)
        .chain(clippy.flatten())
        .collect()
}

const GDTOOLKIT_NEED: &str = "complexity-sweep reads GDScript through gdcomplexity, which needs \
     `uv` on PATH or `python3` with gdtoolkit.";

fn gdscript_analyser_problem(path: Option<&OsStr>, pathext: Option<&str>) -> Option<String> {
    if process::which(path, pathext, "uv").is_some() {
        return None;
    }
    let importable = process::which(path, pathext, "python3").is_some_and(|python| {
        Command::new(python)
            .args(["-c", "import gdtoolkit.parser"])
            .output()
            .is_ok_and(|out| out.status.success())
    });
    (!importable).then(|| {
        format!(
            "gdscript analyser not found. {GDTOOLKIT_NEED} Fix: {}.",
            horch_core::taskledger::finish::complexity::GDSCRIPT_INSTALL_HINT
        )
    })
}

pub(crate) fn project_fact_problems(
    roster: &Roster,
    path: Option<&OsStr>,
    pathext: Option<&str>,
) -> Vec<String> {
    let Some(facts) = roster.project_facts() else {
        return Vec::new();
    };
    let rust_seated = roster
        .offered()
        .iter()
        .any(|t| t.requires.contains(&Requirement::Rust));
    let rust = (facts.has_match("Cargo.toml") && !rust_seated)
        .then(|| rust_problems(path, pathext))
        .into_iter()
        .flatten()
        .map(|p| format!("rust (project has Cargo.toml): {p}"));
    let gdscript = facts
        .has_match("project.godot")
        .then(|| gdscript_analyser_problem(path, pathext))
        .flatten()
        .map(|p| format!("godot (project has project.godot): {p}"));
    rust.chain(gdscript).collect()
}

const AGY_INSTALL: &str = "curl -fsSL https://antigravity.google/cli/install.sh | bash";

fn antigravity_problem(
    roster: &Roster,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    bin: &Path,
) -> Option<String> {
    let needed_by: Vec<&str> = roster
        .offered()
        .iter()
        .filter(|t| t.agent == HarnessKind::Antigravity)
        .map(|t| t.name.as_str())
        .collect();
    if needed_by.is_empty() {
        return None;
    }
    let found = if bin.components().count() > 1 {
        bin.is_file()
    } else {
        process::which(path, pathext, &bin.to_string_lossy()).is_some()
    };
    (!found).then(|| {
        format!(
            "antigravity (needed by {}): {} not found. Install it with `{AGY_INSTALL}`, \
             then run `agy` once to sign in.",
            needed_by.join(", "),
            bin.display()
        )
    })
}

const NODE_MIN_MAJOR: u32 = 18;
const NODE_NEED: &str = "Install Node.js 18 or newer (https://nodejs.org or `brew install node`).";

fn node_problem(path: Option<&OsStr>, pathext: Option<&str>) -> Option<String> {
    let Some(bin) = process::which(path, pathext, "node") else {
        return Some(format!("node not found on PATH. {NODE_NEED}"));
    };
    let mut cmd = Command::new(&bin);
    cmd.arg("--version");
    for key in horch_core::harness::launch::FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    let out = match cmd.output() {
        Ok(out) => out,
        Err(e) => return Some(format!("could not run {}: {e}. {NODE_NEED}", bin.display())),
    };
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        return Some(format!(
            "`node --version` failed ({}). {NODE_NEED}{}",
            out.status,
            said("node", &combined)
        ));
    }
    match parse_semver(&combined) {
        None => Some(format!(
            "`node --version` did not report a version (needed Node.js 18 or newer). {NODE_NEED}{}",
            said("node", &combined)
        )),
        Some((major, minor, patch)) if major < NODE_MIN_MAJOR => Some(format!(
            "node {major}.{minor}.{patch} is too old. {NODE_NEED}"
        )),
        Some(_) => None,
    }
}

const TOOL_SKILL: &str = "humanize-code";

fn skill_tool_warnings(
    roster: &Roster,
    path: Option<&OsStr>,
    pathext: Option<&str>,
    horch_exe: Option<&Path>,
) -> Vec<String> {
    let mut holders: Vec<&str> = roster
        .offered()
        .into_iter()
        .filter(|t| {
            t.skills
                .iter()
                .chain(&t.available_skills)
                .any(|s| s == TOOL_SKILL)
        })
        .map(|t| t.name.as_str())
        .collect();
    if holders.is_empty() {
        return Vec::new();
    }
    holders.sort_unstable();
    let of = format!("(skill {TOOL_SKILL} of {})", holders.join(", "));
    let has_python = process::which(path, pathext, "python3").is_some()
        || (cfg!(windows) && process::which(path, pathext, "python").is_some());
    let python = (!has_python).then(|| {
        format!("python3 not found on PATH {of}: no lane runs. Install Python 3.9 or newer.")
    });
    let node = node_problem(path, pathext).map(|problem| {
        format!("{problem} {of}: lane C (complexity) does not run. Lanes A and S run.")
    });
    let analyser = super::analyser::shipped_cli(horch_exe).is_none().then(|| {
        let dir = horch_exe
            .and_then(Path::parent)
            .map_or_else(|| PathBuf::from(super::analyser::DIR), |d| d.join(super::analyser::DIR));
        format!(
            "the complexity analyser is not at {} {of}: lane C does not run. Fix: horch self-update",
            dir.display()
        )
    });
    python.into_iter().chain(node).chain(analyser).collect()
}

fn said(tool: &str, text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .map_or_else(String::new, |line| format!(" {tool} said: {}", line.trim()))
}

fn git_lfs_problem(path: Option<&OsStr>, pathext: Option<&str>, git: &Path) -> Option<String> {
    let bin = if git.components().count() > 1 {
        git.to_path_buf()
    } else {
        match process::which(path, pathext, &git.to_string_lossy()) {
            Some(bin) => bin,
            None => {
                return Some(format!(
                    "{} not found on PATH. Install git, or set HORCH_GIT_BIN.",
                    git.display()
                ))
            }
        }
    };
    match Command::new(&bin).args(["lfs", "version"]).output() {
        Ok(out) if out.status.success() => None,
        Ok(out) => Some(format!(
            "`{} lfs version` failed ({}). Install Git LFS (macOS: `brew install \
                 git-lfs`), then run `git lfs install` once.{}",
            bin.display(),
            out.status,
            said("git", &String::from_utf8_lossy(&out.stderr))
        )),
        Err(e) => Some(format!("could not run {}: {e}", bin.display())),
    }
}

fn lfs_rule_problem(project: &Path) -> Option<String> {
    let attributes = project.join(".gitattributes");
    (is_unreal(project) && !has_lfs_rule(&std::fs::read_to_string(&attributes).unwrap_or_default()))
        .then(|| {
            format!(
                "{} has no Git LFS rule for *.uasset. Run `git lfs track \"*.uasset\" \
                 \"*.umap\" --lockable` and commit .gitattributes; see \
                 skills/ue-build-verify/references/git-lfs.md.",
                attributes.display()
            )
        })
}

fn is_unreal(project: &Path) -> bool {
    std::fs::read_dir(project)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().is_some_and(|x| x == "uproject"))
}

fn has_lfs_rule(text: &str) -> bool {
    text.lines().any(|line| {
        let mut fields = line.split_whitespace();
        fields.next().is_some_and(|p| p.ends_with("*.uasset")) && fields.any(|f| f == "filter=lfs")
    })
}

fn xcode_problem(path: Option<&OsStr>, pathext: Option<&str>) -> Option<String> {
    let Some(bin) = process::which(path, pathext, "xcodebuild") else {
        return Some("xcodebuild not found on PATH. Install Xcode 26 or later.".into());
    };
    match Command::new(&bin).arg("-checkFirstLaunchStatus").output() {
        Ok(out) if out.status.success() => None,
        Ok(out) => Some(format!(
            "`{} -checkFirstLaunchStatus` failed ({}). Run `sudo xcodebuild -runFirstLaunch`, \
                 and `sudo xcode-select -s /Applications/Xcode.app` if only the Command Line \
                 Tools are selected.{}",
            bin.display(),
            out.status,
            said("xcodebuild", &String::from_utf8_lossy(&out.stderr))
        )),
        Err(e) => Some(format!("could not run {}: {e}", bin.display())),
    }
}

const XCODE_EXPORT_MIN: u32 = 27;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ExportCheck {
    Note(String),
    Problem(String),
}

pub(crate) fn xcode_export_check(
    roster: &Roster,
    path: Option<&OsStr>,
    pathext: Option<&str>,
) -> Option<ExportCheck> {
    let needed_by = export_needed_by(roster);
    if needed_by.is_empty() {
        return None;
    }
    let head = format!("xcode skills export (needed by {})", needed_by.join(", "));
    let xcodebuild = process::which(path, pathext, "xcodebuild")?;
    match xcode_major(&xcodebuild) {
        None => Some(ExportCheck::Note(format!(
            "{head}: `xcodebuild -version` gave no Xcode version, so \
             `xcrun agent skills export` is not verifiable here."
        ))),
        Some((major, text)) if major < XCODE_EXPORT_MIN => Some(ExportCheck::Note(format!(
            "{head}: Xcode {text} has no `xcrun agent skills export` (Xcode \
             {XCODE_EXPORT_MIN} or later), so it is not verifiable here."
        ))),
        Some((_, text)) => export_problem(path, pathext, &head, &text).map(ExportCheck::Problem),
    }
}

fn export_needed_by(roster: &Roster) -> Vec<&str> {
    roster
        .offered()
        .iter()
        .filter(|t| t.requires.contains(&Requirement::Xcode) && t.operator_skills.is_some())
        .map(|t| t.name.as_str())
        .collect()
}

fn xcode_major(xcodebuild: &Path) -> Option<(u32, String)> {
    Command::new(xcodebuild)
        .arg("-version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| xcode_version(&String::from_utf8_lossy(&o.stdout)))
}

fn export_problem(
    path: Option<&OsStr>,
    pathext: Option<&str>,
    head: &str,
    text: &str,
) -> Option<String> {
    let Some(xcrun) = process::which(path, pathext, "xcrun") else {
        return Some(format!(
            "{head}: xcrun not found on PATH beside Xcode {text}."
        ));
    };
    export_help_problem(&xcrun, head, text)
}

fn export_help_problem(xcrun: &Path, head: &str, text: &str) -> Option<String> {
    let args = ["agent", "skills", "export", "--help"];
    let out = match Command::new(xcrun).args(args).output() {
        Ok(out) => out,
        Err(e) => return Some(format!("{head}: could not run {}: {e}", xcrun.display())),
    };
    let help = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() && help.contains("--output-dir") {
        return None;
    }
    Some(format!(
        "{head}: `{} {}` on Xcode {text} {} or does not name --output-dir. \
         Check docs/skills-and-teams.md against it.{}",
        xcrun.display(),
        args.join(" "),
        if out.status.success() {
            "ran"
        } else {
            "failed"
        },
        said("xcrun", &help)
    ))
}

fn xcode_version(stdout: &str) -> Option<(u32, String)> {
    let text = stdout.lines().next()?.strip_prefix("Xcode ")?.trim();
    let major = text.split('.').next()?.parse().ok()?;
    Some((major, text.to_string()))
}

const BLENDER_LIVE_MIN: (u32, u32) = (5, 1);

fn blender_problem(
    path: Option<&OsStr>,
    pathext: Option<&str>,
    blender_path: Option<&OsStr>,
    app: Option<&Path>,
) -> Option<String> {
    let bin = host_tool_bin(blender_path, path, pathext, "blender", app);
    match run_version(bin, &BLENDER) {
        Err(problem) => Some(problem),
        Ok((bin, stdout)) => blender_too_old(&bin, &stdout),
    }
}

struct ToolText {
    name: &'static str,
    env: &'static str,
    mac_path: &'static str,
    min: &'static str,
}

const BLENDER: ToolText = ToolText {
    name: "Blender",
    env: "BLENDER_PATH",
    mac_path: "/Applications/Blender.app/Contents/MacOS/Blender",
    min: "5.1",
};

const GODOT: ToolText = ToolText {
    name: "Godot",
    env: "GODOT_PATH",
    mac_path: "/Applications/Godot.app/Contents/MacOS/Godot",
    min: "4.3",
};

fn run_version(bin: Option<PathBuf>, tool: &ToolText) -> Result<(PathBuf, String), String> {
    let ToolText {
        name,
        env,
        mac_path,
        min,
    } = tool;
    let lower = name.to_lowercase();
    let bin = bin.ok_or_else(|| {
        format!(
            "{lower} not found on PATH and {env} is not set. Install {name} \
             {min} or later, then put `{lower}` on PATH or set {env} (macOS: \
             {mac_path})."
        )
    })?;
    let out = Command::new(&bin).arg("--version").output().map_err(|e| {
        format!(
            "could not run {}: {e}. Set {env} to the {name} executable \
             (macOS: {mac_path}).",
            bin.display()
        )
    })?;
    if out.status.success() {
        return Ok((bin, String::from_utf8_lossy(&out.stdout).into_owned()));
    }
    Err(format!(
        "`{} --version` failed ({}). Reinstall {name} {min} or later, or point \
         {env} at a working one.{}",
        bin.display(),
        out.status,
        said(&lower, &String::from_utf8_lossy(&out.stderr))
    ))
}

fn blender_too_old(bin: &Path, stdout: &str) -> Option<String> {
    blender_version(stdout)
        .filter(|v| *v < BLENDER_LIVE_MIN)
        .map(|v| {
            format!(
                "{} is Blender {}.{}. The live MCP tools need {}.{} or later; only the \
                 `*_for_cli` tools work. Install Blender {}.{} or later.",
                bin.display(),
                v.0,
                v.1,
                BLENDER_LIVE_MIN.0,
                BLENDER_LIVE_MIN.1,
                BLENDER_LIVE_MIN.0,
                BLENDER_LIVE_MIN.1
            )
        })
}

fn blender_version(stdout: &str) -> Option<(u32, u32)> {
    let rest = stdout
        .lines()
        .find_map(|l| l.trim().strip_prefix("Blender "))?;
    let mut parts = rest.split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

const GODOT_MIN: (u32, u32) = (4, 3);

fn godot_problem(
    path: Option<&OsStr>,
    pathext: Option<&str>,
    godot_path: Option<&OsStr>,
    app: Option<&Path>,
) -> Option<String> {
    let bin = host_tool_bin(godot_path, path, pathext, "godot", app);
    match run_version(bin, &GODOT) {
        Err(problem) => Some(problem),
        Ok((bin, stdout)) => godot_too_old(&bin, &stdout),
    }
}

fn godot_too_old(bin: &Path, stdout: &str) -> Option<String> {
    match godot_version(stdout) {
        Some(v) if v < GODOT_MIN => Some(format!(
            "{} is Godot {}.{}. The godot-* teammates need {}.{} or later. Install \
             Godot {}.{} or later.",
            bin.display(),
            v.0,
            v.1,
            GODOT_MIN.0,
            GODOT_MIN.1,
            GODOT_MIN.0,
            GODOT_MIN.1
        )),
        Some(_) => None,
        None => Some(format!(
            "`{} --version` printed no Godot version (want `4.3.stable...` or later). \
             Point GODOT_PATH at the Godot executable.",
            bin.display()
        )),
    }
}

fn csharp_project(project: &Path) -> bool {
    let features = std::fs::read_to_string(project.join("project.godot")).is_ok_and(|text| {
        text.lines()
            .any(|l| l.starts_with("config/features=") && l.contains("\"C#\""))
    });
    features
        || std::fs::read_dir(project).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.path().extension().is_some_and(|x| x == "csproj")
                    && e.file_type().is_ok_and(|t| t.is_file())
            })
        })
}

fn godot_csharp_problems(
    path: Option<&OsStr>,
    pathext: Option<&str>,
    mono_path: Option<&OsStr>,
    app: Option<&Path>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let bin = mono_path
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| app.filter(|a| a.is_file()).map(Path::to_path_buf));
    match bin {
        None => problems.push(
            "C# project: no Godot .NET engine: GODOT_MONO_PATH is not set and the \
             .NET app is not installed. Install Godot .NET 4.3 or later, then set \
             GODOT_MONO_PATH (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot). \
             The standard engine cannot run C#."
                .into(),
        ),
        Some(bin) => match Command::new(&bin).arg("--version").output() {
            Err(e) => problems.push(format!(
                "C# project: could not run {}: {e}. Set GODOT_MONO_PATH to the Godot \
                 .NET executable (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot).",
                bin.display()
            )),
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if !out.status.success() || !stdout.contains(".mono.") {
                    problems.push(format!(
                        "C# project: {} is not a working Godot .NET engine (`--version` \
                         gave {}: {}). Point GODOT_MONO_PATH at the Godot .NET executable \
                         (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot).",
                        bin.display(),
                        out.status,
                        stdout.lines().next().unwrap_or("").trim()
                    ));
                }
            }
        },
    }
    if process::which(path, pathext, "dotnet").is_none() {
        problems.push(
            "C# project: dotnet not found on PATH. Install the .NET SDK 8 or later \
             (macOS: `brew install --cask dotnet-sdk`), then put `dotnet` on PATH."
                .into(),
        );
    }
    problems
}

fn godot_version(stdout: &str) -> Option<(u32, u32)> {
    stdout.lines().find_map(|l| {
        let mut parts = l.trim().split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        Some((major, minor))
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use horch_core::roster::Teammate;

    #[test]
    fn missing_agy_names_the_installer_and_its_teammates() {
        let r = Roster::builtin().unwrap();
        let empty = tempfile::tempdir().unwrap();
        let p = antigravity_problem(&r, Some(empty.path().as_os_str()), None, Path::new("agy"))
            .unwrap();
        assert!(p.contains(AGY_INSTALL), "{p}");
        assert!(
            p.contains("spec-writer") && p.contains("ticket-writer"),
            "{p}"
        );

        let dir = tempfile::tempdir().unwrap();
        let agy = dir.path().join("agy");
        std::fs::write(&agy, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            antigravity_problem(&r, Some(dir.path().as_os_str()), None, Path::new("agy")),
            None
        );
        assert_eq!(antigravity_problem(&r, None, None, &agy), None);
    }

    fn roster_requiring_xcode() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "swift-developer".into(),
            brief_description: "Swift".into(),
            requires: vec![Requirement::Xcode],
            ..Teammate::default()
        });
        r
    }

    fn xcode_problems(path: &std::path::Path) -> Vec<String> {
        requirement_problems(
            &roster_requiring_xcode(),
            Some(path.as_os_str()),
            None,
            HostTools::default(),
            Path::new("git"),
            None,
        )
        .into_iter()
        .filter(|p| p.starts_with("xcode "))
        .collect()
    }

    fn fake_xcodebuild(code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("xcodebuild");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1\" = -checkFirstLaunchStatus ] || exit 99\necho 'first launch pending' >&2\nexit {code}\n");
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        dir
    }

    #[test]
    fn xcode_is_fine_when_first_launch_is_done() {
        let dir = fake_xcodebuild(0);
        let problems = xcode_problems(dir.path());
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn xcode_first_launch_pending_is_reported() {
        let dir = fake_xcodebuild(69);
        let problems = xcode_problems(dir.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("(needed by "), "{}", problems[0]);
        assert!(problems[0].contains("swift-developer"), "{}", problems[0]);
        assert!(problems[0].contains("-runFirstLaunch"), "{}", problems[0]);
        assert!(
            problems[0].contains("first launch pending"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn missing_xcodebuild_is_reported() {
        let empty = tempfile::tempdir().unwrap();
        let problems = xcode_problems(empty.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("xcodebuild not found"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn xcode_is_not_checked_unless_an_offered_teammate_needs_it() {
        let empty = tempfile::tempdir().unwrap();
        let path = Some(empty.path().as_os_str());
        let facts = |names: [&str; 1]| {
            roster_without_rust_seats()
                .with_project_facts(horch_core::roster::ProjectFacts::from_names(names))
        };
        assert!(requirement_problems(
            &facts(["Cargo.toml"]),
            path,
            None,
            HostTools::default(),
            Path::new("git"),
            None
        )
        .is_empty());

        let problems = requirement_problems(
            &facts(["Package.swift"]),
            path,
            None,
            HostTools::default(),
            Path::new("git"),
            None,
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("xcodebuild not found"),
            "{}",
            problems[0]
        );
    }

    fn fake_xcode(version: &str, help: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let xcodebuild = dir.path().join("xcodebuild");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1\" = -version ] || exit 99\nprintf 'Xcode {version}\\nBuild version 1A1\\n'\n");
        assert!(
            crate::test_support::write_warmed(&xcodebuild, &script, &["warm"])
                .status
                .success()
        );
        let xcrun = dir.path().join("xcrun");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$*\" = 'agent skills export --help' ] || exit 99\necho '{help}'\nexit {code}\n");
        assert!(
            crate::test_support::write_warmed(&xcrun, &script, &["warm"])
                .status
                .success()
        );
        dir
    }

    fn export_check(dir: &Path) -> Option<ExportCheck> {
        xcode_export_check(&Roster::builtin().unwrap(), Some(dir.as_os_str()), None)
    }

    #[test]
    fn xcode_export_before_27_is_a_note() {
        let dir = fake_xcode("26.6", "", 99);
        let Some(ExportCheck::Note(n)) = export_check(dir.path()) else {
            panic!("expected a note");
        };
        assert!(n.contains("not verifiable here"), "{n}");
        assert!(n.contains("Xcode 26.6"), "{n}");
        assert!(n.contains("swift-developer"), "{n}");
    }

    #[test]
    fn xcode_export_on_27_is_verified() {
        let dir = fake_xcode("27.0", "  --output-dir <dir>  Where to write", 0);
        assert_eq!(export_check(dir.path()), None);

        let dir = fake_xcode("27.1", "error: unknown subcommand 'agent'", 1);
        let Some(ExportCheck::Problem(p)) = export_check(dir.path()) else {
            panic!("expected a problem");
        };
        assert!(p.contains("failed"), "{p}");
        assert!(p.contains("unknown subcommand"), "{p}");

        let dir = fake_xcode("27.0", "  --dest <dir>", 0);
        let Some(ExportCheck::Problem(p)) = export_check(dir.path()) else {
            panic!("expected a problem");
        };
        assert!(p.contains("--output-dir"), "{p}");
    }

    #[test]
    fn xcode_export_is_not_checked_unless_needed() {
        let dir = fake_xcode("27.0", "", 1);
        let rust_project = Roster::builtin()
            .unwrap()
            .with_project_facts(horch_core::roster::ProjectFacts::from_names(["Cargo.toml"]));
        assert_eq!(
            xcode_export_check(&rust_project, Some(dir.path().as_os_str()), None),
            None
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(export_check(empty.path()), None);
    }

    #[test]
    fn xcode_export_names_a_missing_xcrun_and_an_unreadable_version() {
        let dir = fake_xcode("27.0", "", 0);
        std::fs::remove_file(dir.path().join("xcrun")).unwrap();
        let Some(ExportCheck::Problem(p)) = export_check(dir.path()) else {
            panic!("expected a problem");
        };
        assert!(
            p.contains("xcrun not found on PATH beside Xcode 27.0"),
            "{p}"
        );
        assert!(p.contains("swift-developer"), "{p}");

        let dir = fake_xcode("27.0", "", 0);
        std::fs::write(dir.path().join("xcodebuild"), "#!/bin/sh\necho nothing\n").unwrap();
        let Some(ExportCheck::Note(n)) = export_check(dir.path()) else {
            panic!("expected a note");
        };
        assert!(n.contains("gave no Xcode version"), "{n}");

        let dir = fake_xcode("27.0", "  --dest <dir>", 0);
        let Some(ExportCheck::Problem(p)) = export_check(dir.path()) else {
            panic!("expected a problem");
        };
        assert!(p.contains(" ran or does not name"), "{p}");
        assert!(p.contains(" xcrun said: --dest <dir>"), "{p}");
    }

    #[test]
    fn said_quotes_the_first_non_empty_line() {
        assert_eq!(
            said("git", "\n  \n fatal: no lfs \nsecond\n"),
            " git said: fatal: no lfs"
        );
        assert_eq!(said("git", " \n\n"), "");
        assert_eq!(said("git", ""), "");
    }

    #[test]
    fn xcode_version_reads_the_first_line() {
        assert_eq!(
            xcode_version("Xcode 26.6\nBuild version 17F113\n"),
            Some((26, "26.6".to_string()))
        );
        assert_eq!(xcode_version("Xcode 27\n"), Some((27, "27".to_string())));
        assert_eq!(xcode_version("xcodebuild: error\n"), None);
    }

    fn roster_requiring_blender() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "blender-test".into(),
            brief_description: "Blender".into(),
            requires: vec![Requirement::Blender],
            ..Teammate::default()
        });
        r
    }

    fn fake_blender(version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("blender");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1\" = --version ] || exit 99\n\
             echo 'Blender {version}'\necho '\tbuild date: 2026-09-01'\n\
             echo 'cannot open display' >&2\nexit {code}\n"
        );
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        dir
    }

    fn blender_problems(path: &std::path::Path, blender_path: Option<&OsStr>) -> Vec<String> {
        requirement_problems(
            &roster_requiring_blender(),
            Some(path.as_os_str()),
            None,
            HostTools {
                blender_path,
                ..HostTools::default()
            },
            Path::new("git"),
            None,
        )
        .into_iter()
        .filter(|p| p.starts_with("blender "))
        .collect()
    }

    #[test]
    fn blender_on_path_is_fine() {
        let dir = fake_blender("5.1.0", 0);
        assert!(blender_problems(dir.path(), None).is_empty());
    }

    #[test]
    fn missing_blender_names_both_fixes() {
        let empty = tempfile::tempdir().unwrap();
        let problems = blender_problems(empty.path(), None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("blender-test"), "{}", problems[0]);
        assert!(problems[0].contains("blender not found"), "{}", problems[0]);
        assert!(problems[0].contains("BLENDER_PATH"), "{}", problems[0]);
    }

    #[test]
    fn blender_path_wins_over_path() {
        let good = fake_blender("5.1.0", 0);
        let broken = fake_blender("5.1.0", 2);
        let bin = broken.path().join("blender");
        let problems = blender_problems(good.path(), Some(bin.as_os_str()));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("--version` failed"), "{}", problems[0]);
        assert!(
            problems[0].contains("cannot open display"),
            "{}",
            problems[0]
        );

        let empty = tempfile::tempdir().unwrap();
        let fine = good.path().join("blender");
        assert!(blender_problems(empty.path(), Some(fine.as_os_str())).is_empty());

        let gone = empty.path().join("Blender");
        let problems = blender_problems(good.path(), Some(gone.as_os_str()));
        assert!(problems[0].contains("could not run"), "{problems:?}");
    }

    #[test]
    fn the_blender_app_is_the_last_fallback() {
        let empty = tempfile::tempdir().unwrap();
        let app = fake_blender("5.1.0", 0);
        let path = Some(empty.path().as_os_str());
        assert!(blender_problem(path, None, None, Some(&app.path().join("blender"))).is_none());
        let gone = empty.path().join("Blender");
        let problem = blender_problem(path, None, None, Some(&gone)).unwrap();
        assert!(problem.contains("blender not found"), "{problem}");
    }

    #[test]
    fn an_old_blender_is_reported() {
        let dir = fake_blender("4.2.3 LTS", 0);
        let problems = blender_problems(dir.path(), None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("Blender 4.2"), "{}", problems[0]);
        assert!(problems[0].contains("5.1 or later"), "{}", problems[0]);
    }

    #[test]
    fn a_blender_that_cannot_run_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("blender");
        std::fs::write(&bin, "not executable").unwrap();
        let problems = blender_problems(dir.path(), Some(bin.as_os_str()));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("could not run"), "{}", problems[0]);
        assert!(problems[0].contains("Set BLENDER_PATH"), "{}", problems[0]);
    }

    #[test]
    fn blender_version_reads_the_first_line() {
        assert_eq!(
            blender_version("Blender 5.1.0\n\tbuild hash: x\n"),
            Some((5, 1))
        );
        assert_eq!(blender_version("Blender 4.2.3 LTS\n"), Some((4, 2)));
        assert_eq!(blender_version("Blender 10.0\n"), Some((10, 0)));
        assert_eq!(blender_version("hello\n"), None);
    }

    #[test]
    fn the_blender_artist_needs_blender() {
        let empty = tempfile::tempdir().unwrap();
        let path = Some(empty.path().as_os_str());
        let facts = |names: [&str; 1]| {
            roster_without_rust_seats()
                .with_project_facts(horch_core::roster::ProjectFacts::from_names(names))
        };
        assert!(requirement_problems(
            &facts(["Cargo.toml"]),
            path,
            None,
            HostTools::default(),
            Path::new("git"),
            None
        )
        .is_empty());
        let problems: Vec<_> = requirement_problems(
            &facts(["ship.blend"]),
            path,
            None,
            HostTools::default(),
            Path::new("git"),
            None,
        )
        .into_iter()
        .filter(|p| p.starts_with("blender "))
        .collect();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("blender-artist"), "{}", problems[0]);
    }

    fn roster_requiring_godot() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "godot-test".into(),
            brief_description: "Godot".into(),
            requires: vec![Requirement::Godot],
            ..Teammate::default()
        });
        r
    }

    fn fake_godot(name: &str, version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join(name);
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1\" = --version ] || exit 99\n\
             echo '{version}'\necho 'no display' >&2\nexit {code}\n"
        );
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        dir
    }

    fn godot_at(path: &Path, godot_path: Option<&Path>, app: Option<&Path>) -> Option<String> {
        godot_problem(
            Some(path.as_os_str()),
            None,
            godot_path.map(Path::as_os_str),
            app,
        )
    }

    #[test]
    fn godot_on_path_is_fine() {
        let dir = fake_godot("godot", "4.7.2.stable.official.e4f5a6b7c", 0);
        assert_eq!(godot_at(dir.path(), None, None), None);
    }

    #[test]
    fn godot_path_wins_over_path() {
        let good = fake_godot("godot", "4.7.2.stable.official.e4f5a6b7c", 0);
        let broken = fake_godot("Godot", "4.7.2.stable.official.e4f5a6b7c", 3);
        let problem = godot_at(good.path(), Some(&broken.path().join("Godot")), None).unwrap();
        assert!(problem.contains("--version` failed"), "{problem}");
        assert!(problem.contains("no display"), "{problem}");

        let empty = tempfile::tempdir().unwrap();
        let fine = good.path().join("godot");
        assert_eq!(godot_at(empty.path(), Some(&fine), None), None);

        let gone = empty.path().join("Godot");
        let problem = godot_at(good.path(), Some(&gone), None).unwrap();
        assert!(problem.contains("could not run"), "{problem}");
    }

    #[test]
    fn the_app_bundle_is_the_last_fallback() {
        let empty = tempfile::tempdir().unwrap();
        let app = fake_godot("Godot", "4.3.stable.official.77dcf97d8", 0);
        let app_bin = app.path().join("Godot");
        assert_eq!(godot_at(empty.path(), None, Some(&app_bin)), None);

        let old_app = fake_godot("Godot", "4.2.2.stable.official.15073afe3", 0);
        let old_bin = old_app.path().join("Godot");
        let problem = godot_at(empty.path(), None, Some(&old_bin)).unwrap();
        assert!(problem.contains("Godot 4.2"), "{problem}");

        let on_path = fake_godot("godot", "4.7.2.stable.official.e4f5a6b7c", 0);
        assert_eq!(godot_at(on_path.path(), None, Some(&old_bin)), None);

        let missing = empty.path().join("Godot.app/Contents/MacOS/Godot");
        let problem = godot_at(empty.path(), None, Some(&missing)).unwrap();
        assert!(problem.contains("godot not found"), "{problem}");
    }

    #[test]
    fn missing_godot_names_both_fixes() {
        let empty = tempfile::tempdir().unwrap();
        let problems = requirement_problems(
            &roster_requiring_godot(),
            Some(empty.path().as_os_str()),
            None,
            HostTools {
                godot_path: Some(empty.path().join("nope").as_os_str()),
                ..HostTools::default()
            },
            Path::new("git"),
            None,
        );
        let problems: Vec<_> = problems
            .into_iter()
            .filter(|p| p.starts_with("godot "))
            .collect();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("(needed by "), "{}", problems[0]);
        assert!(problems[0].contains("godot-test"), "{}", problems[0]);

        let problem = godot_at(empty.path(), None, None).unwrap();
        assert!(problem.contains("godot not found"), "{problem}");
        assert!(problem.contains("GODOT_PATH"), "{problem}");
        assert!(problem.contains("4.3 or later"), "{problem}");
    }

    #[test]
    fn a_godot_that_cannot_run_or_fails_is_reported_with_its_detail() {
        let broken = fake_godot("godot", "4.7.2.stable.official.e4f5a6b7c", 3);
        let problem = godot_at(broken.path(), None, None).unwrap();
        assert!(problem.contains("Reinstall Godot 4.3"), "{problem}");
        assert!(problem.contains(" godot said: no display"), "{problem}");

        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("godot");
        std::fs::write(&bin, "not executable").unwrap();
        let problem = godot_at(dir.path(), Some(&bin), None).unwrap();
        assert!(problem.contains("could not run"), "{problem}");
        assert!(problem.contains("Set GODOT_PATH"), "{problem}");
    }

    #[test]
    fn godot_below_the_floor_or_without_a_version_is_reported() {
        let old = fake_godot("godot", "4.2.2.stable.official.15073afe3", 0);
        let problem = godot_at(old.path(), None, None).unwrap();
        assert!(problem.contains("Godot 4.2"), "{problem}");
        assert!(problem.contains("4.3 or later"), "{problem}");

        let floor = fake_godot("godot", "4.3.stable.official.77dcf97d8", 0);
        assert_eq!(godot_at(floor.path(), None, None), None);

        let odd = fake_godot("godot", "hello", 0);
        let problem = godot_at(odd.path(), None, None).unwrap();
        assert!(problem.contains("printed no Godot version"), "{problem}");
    }

    fn csharp_godot_problems(project: &Path, dotnet: bool, mono: Option<&Path>) -> Vec<String> {
        let bin = fake_godot("godot", "4.7.2.stable.official.e4f5a6b7c", 0);
        if dotnet {
            let d = bin.path().join("dotnet");
            std::fs::write(&d, "#!/bin/sh\nexit 0\n").unwrap();
            process::make_executable(&d).unwrap();
        }
        requirement_problems(
            &roster_requiring_godot(),
            Some(bin.path().as_os_str()),
            None,
            HostTools {
                godot_mono_path: mono.map(Path::as_os_str),
                ..HostTools::default()
            },
            Path::new("git"),
            Some(project),
        )
        .into_iter()
        .filter(|p| p.starts_with("godot "))
        .collect()
    }

    fn csharp_projects() -> [tempfile::TempDir; 2] {
        let features = tempfile::tempdir().unwrap();
        std::fs::write(
            features.path().join("project.godot"),
            "config_version=5\n[application]\n\
             config/features=PackedStringArray(\"4.7\", \"C#\", \"Forward Plus\")\n",
        )
        .unwrap();
        let csproj = tempfile::tempdir().unwrap();
        std::fs::write(csproj.path().join("project.godot"), "config_version=5\n").unwrap();
        std::fs::write(csproj.path().join("Game.csproj"), "<Project />\n").unwrap();
        [features, csproj]
    }

    #[test]
    fn csharp_project_without_the_dotnet_engine_is_reported() {
        for project in csharp_projects() {
            let problems = csharp_godot_problems(project.path(), true, None);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].contains("godot-test"), "{}", problems[0]);
            assert!(
                problems[0].contains("no Godot .NET engine"),
                "{}",
                problems[0]
            );
            assert!(problems[0].contains("GODOT_MONO_PATH"), "{}", problems[0]);
            assert!(problems[0].contains("Godot_mono.app"), "{}", problems[0]);
        }
        let standard = fake_godot("Godot", "4.7.2.stable.official.e4f5a6b7c", 0);
        let [project, _] = csharp_projects();
        let problems =
            csharp_godot_problems(project.path(), true, Some(&standard.path().join("Godot")));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("not a working Godot .NET engine"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn csharp_project_without_dotnet_is_reported() {
        let mono = fake_godot("Godot", "4.7.2.stable.mono.official.ed1daf0bf", 0);
        for project in csharp_projects() {
            let problems =
                csharp_godot_problems(project.path(), false, Some(&mono.path().join("Godot")));
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains("dotnet not found on PATH"),
                "{}",
                problems[0]
            );
            assert!(problems[0].contains(".NET SDK"), "{}", problems[0]);
        }
    }

    #[test]
    fn csharp_project_with_the_dotnet_engine_and_dotnet_is_fine() {
        let mono = fake_godot("Godot", "4.7.2.stable.mono.official.ed1daf0bf", 0);
        for project in csharp_projects() {
            let problems =
                csharp_godot_problems(project.path(), true, Some(&mono.path().join("Godot")));
            assert!(problems.is_empty(), "{problems:?}");
        }
    }

    #[test]
    fn gdscript_project_gets_no_csharp_check() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(
            project.path().join("project.godot"),
            "config_version=5\n[application]\n\
             config/features=PackedStringArray(\"4.7\", \"Forward Plus\")\n",
        )
        .unwrap();
        assert!(!csharp_project(project.path()));
        let problems = csharp_godot_problems(project.path(), false, None);
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[cfg(unix)]
    fn csharp_detection_fixtures() -> Vec<tempfile::TempDir> {
        let mut projects: Vec<tempfile::TempDir> = csharp_projects().into();
        let cases: [(&str, Option<&str>); 3] = [
            (
                "config/features=PackedStringArray(\"4.7\", \"Forward Plus\")\n",
                None,
            ),
            ("config/name=\"C#\"\n", None),
            ("config_version=5\n", Some("sub/Game.csproj")),
        ];
        for (godot, extra) in cases {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("project.godot"), godot).unwrap();
            if let Some(rel) = extra {
                let file = dir.path().join(rel);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "<Project />\n").unwrap();
            }
            projects.push(dir);
        }
        projects
    }

    #[cfg(unix)]
    fn build_verify_file(rel: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../skills/godot-build-verify")
            .join(rel);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[cfg(unix)]
    fn shell_is_csharp(script: &str) -> String {
        let start = script
            .find("is_csharp() {\n")
            .expect("no is_csharp function");
        let len = script[start..].find("\n}\n").expect("no end of is_csharp") + 3;
        format!("{}is_csharp", &script[start..start + len])
    }

    #[cfg(unix)]
    fn assert_shell_agrees(name: &str, program: &str) {
        for project in csharp_detection_fixtures() {
            let status = Command::new("bash")
                .args(["-c", program])
                .current_dir(project.path())
                .status()
                .unwrap();
            assert_eq!(
                status.success(),
                csharp_project(project.path()),
                "{name} and csharp_project disagree on {}",
                std::fs::read_to_string(project.path().join("project.godot")).unwrap()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn godot_run_detects_csharp_like_doctor() {
        let program = shell_is_csharp(&build_verify_file("scripts/godot-run.sh"));
        assert_shell_agrees("godot-run.sh", &program);
    }

    #[cfg(unix)]
    #[test]
    fn godot_check_detects_csharp_like_doctor() {
        let program = shell_is_csharp(&build_verify_file("scripts/godot-check.sh"));
        assert_shell_agrees("godot-check.sh", &program);
    }

    #[cfg(unix)]
    fn fake_engine(version: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let script = format!("#!/bin/sh\necho '{version}'\n");
        assert!(
            crate::test_support::write_warmed(&dir.path().join("Godot"), &script, &[])
                .status
                .success()
        );
        dir
    }

    #[cfg(unix)]
    fn find_the_engine_block() -> String {
        let skill = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/godot-build-verify");
        let doc = build_verify_file("references/commands.md");
        let (_, section) = doc
            .split_once("## Find the engine\n\n```bash\n")
            .expect("no 'Find the engine' block in commands.md");
        let (block, _) = section.split_once("\n```\n").expect("no end of the block");
        assert!(block.contains("<skill dir>"), "{block}");
        block.replace("<skill dir>", &skill.to_string_lossy())
    }

    #[cfg(unix)]
    #[test]
    fn commands_reference_detects_csharp_like_doctor() {
        let program = find_the_engine_block();
        let standard = fake_engine("9.1.stable.official.x");
        let mono = fake_engine("9.2.stable.mono.official.x");
        for project in csharp_detection_fixtures() {
            let out = Command::new("bash")
                .args(["-c", &program])
                .current_dir(project.path())
                .env("GODOT_PATH", standard.path().join("Godot"))
                .env("GODOT_MONO_PATH", mono.path().join("Godot"))
                .env_remove("CODEX_SANDBOX")
                .output()
                .unwrap();
            let have = if csharp_project(project.path()) {
                "have=9.2 "
            } else {
                "have=9.1 "
            };
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && stdout.starts_with(have),
                "want {have}in {out:?} for {}",
                std::fs::read_to_string(project.path().join("project.godot")).unwrap()
            );
        }
    }

    #[test]
    fn godot_version_reads_the_dotted_line() {
        assert_eq!(
            godot_version("4.7.2.stable.official.e4f5a6b7c\n"),
            Some((4, 7))
        );
        assert_eq!(godot_version("4.3.stable.mono.official.x\n"), Some((4, 3)));
        assert_eq!(godot_version("warning: x\n5.0.dev1.custom\n"), Some((5, 0)));
        assert_eq!(godot_version("3.6.stable\n"), Some((3, 6)));
        assert_eq!(godot_version("Godot Engine\n"), None);
    }

    fn roster_requiring_node() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "node-test".into(),
            brief_description: "Node".into(),
            requires: vec![Requirement::Node],
            ..Teammate::default()
        });
        r
    }

    fn fake_node(version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1\" = --version ] || exit 99\n\
             echo '{version}'\nexit {code}\n"
        );
        assert!(
            crate::test_support::write_warmed(&dir.path().join("node"), &script, &["warm"])
                .status
                .success()
        );
        dir
    }

    fn node_problems(roster: &Roster, path: &Path) -> Vec<String> {
        requirement_problems(
            roster,
            Some(path.as_os_str()),
            None,
            HostTools::default(),
            Path::new("git"),
            None,
        )
        .into_iter()
        .filter(|p| p.starts_with("node "))
        .collect()
    }

    #[test]
    fn node_is_not_checked_unless_an_offered_teammate_needs_it() {
        let empty = tempfile::tempdir().unwrap();
        let facts = |names: [&str; 2]| {
            Roster::builtin()
                .unwrap()
                .with_project_facts(horch_core::roster::ProjectFacts::from_names(names))
        };
        assert!(node_problems(&facts(["Cargo.toml", "src"]), empty.path()).is_empty());

        let problems = node_problems(&facts(["Cargo.toml", "ddd"]), empty.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("ddd-"), "{}", problems[0]);
        assert!(problems[0].contains("node not found"), "{}", problems[0]);
        assert!(
            problems[0].contains("https://nodejs.org"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn missing_node_is_reported_with_an_install_hint() {
        let empty = tempfile::tempdir().unwrap();
        let problems = node_problems(&roster_requiring_node(), empty.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("node-test"), "{}", problems[0]);
        assert!(problems[0].contains("node not found"), "{}", problems[0]);
        assert!(
            problems[0].contains("Node.js 18 or newer"),
            "{}",
            problems[0]
        );
        assert!(
            problems[0].contains("https://nodejs.org"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn node_below_18_is_reported() {
        let old = fake_node("v16.20.2", 0);
        let problems = node_problems(&roster_requiring_node(), old.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("16.20.2"), "{}", problems[0]);
        assert!(
            problems[0].contains("Node.js 18 or newer"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn node_without_a_version_or_failing_is_reported() {
        let odd = fake_node("hello", 0);
        let problems = node_problems(&roster_requiring_node(), odd.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("did not report a version"),
            "{}",
            problems[0]
        );
        assert!(problems[0].contains("node said: hello"), "{}", problems[0]);

        let failing = fake_node("broken install", 3);
        let problems = node_problems(&roster_requiring_node(), failing.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("node --version"), "{}", problems[0]);
        assert!(
            problems[0].contains("node said: broken install"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn node_18_or_newer_is_fine() {
        for version in ["v18.0.0", "v22.12.0"] {
            let dir = fake_node(version, 0);
            assert!(
                node_problems(&roster_requiring_node(), dir.path()).is_empty(),
                "{version}"
            );
        }
    }

    fn roster_without_humanize_code() -> Roster {
        let mut r = Roster::builtin().unwrap();
        let holders: Vec<Teammate> = r
            .offered()
            .into_iter()
            .filter(|t| t.available_skills.iter().any(|s| s == "humanize-code"))
            .cloned()
            .collect();
        for holder in holders {
            r.insert_for_test(Teammate {
                offered: false,
                ..holder
            });
        }
        r
    }

    fn roster_with_humanize_code() -> Roster {
        let mut r = roster_without_humanize_code();
        r.insert_for_test(Teammate {
            name: "humanize-test".into(),
            brief_description: "Humanize".into(),
            available_skills: vec!["humanize-code".into()],
            ..Teammate::default()
        });
        r
    }

    fn host_with_python_node_and_analyser() -> tempfile::TempDir {
        let dir = fake_node("v22.12.0", 0);
        let python = "#!/bin/sh\nexit 0\n";
        let out = crate::test_support::write_warmed(&dir.path().join("python3"), python, &[]);
        assert!(out.status.success());
        let cli = dir
            .path()
            .join(super::super::analyser::DIR)
            .join("code/cli/dist");
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(cli.join("index.js"), "").unwrap();
        dir
    }

    fn skill_tool_lines(roster: &Roster, host: &Path) -> Vec<String> {
        skill_tool_warnings(
            roster,
            Some(host.as_os_str()),
            None,
            Some(&host.join("horch")),
        )
    }

    #[test]
    fn doctor_names_python_node_and_the_analyser() {
        let empty = tempfile::tempdir().unwrap();
        let lines = skill_tool_lines(&roster_with_humanize_code(), empty.path());
        let dir = empty.path().join("complexity-sweep");
        assert_eq!(
            lines,
            vec![
                "python3 not found on PATH (skill humanize-code of humanize-test): \
                 no lane runs. Install Python 3.9 or newer."
                    .to_string(),
                format!(
                    "node not found on PATH. {NODE_NEED} (skill humanize-code of humanize-test): \
                     lane C (complexity) does not run. Lanes A and S run."
                ),
                format!(
                    "the complexity analyser is not at {} (skill humanize-code of humanize-test): \
                     lane C does not run. Fix: horch self-update",
                    dir.display()
                ),
            ]
        );
    }

    #[test]
    fn doctor_is_silent_about_skill_tools_when_no_teammate_has_the_skill() {
        let empty = tempfile::tempdir().unwrap();
        let lines = skill_tool_lines(&roster_without_humanize_code(), empty.path());
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn doctor_is_silent_when_python_node_and_the_analyser_are_present() {
        let host = host_with_python_node_and_analyser();
        let lines = skill_tool_lines(&roster_with_humanize_code(), host.path());
        assert!(lines.is_empty(), "{lines:?}");
    }

    fn roster_requiring_rust() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "rust-test".into(),
            brief_description: "Rust".into(),
            requires: vec![Requirement::Rust],
            ..Teammate::default()
        });
        r
    }

    fn roster_without_rust_seats() -> Roster {
        let mut r = Roster::builtin().unwrap();
        let seats: Vec<Teammate> = r
            .offered()
            .into_iter()
            .filter(|t| t.requires.contains(&Requirement::Rust))
            .cloned()
            .collect();
        for seat in seats {
            r.insert_for_test(Teammate {
                offered: false,
                ..seat
            });
        }
        r
    }

    fn fake_tools(clippy_code: i32, names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            let script = format!(
                "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n\
                 if [ \"$1\" = clippy ]; then exit {clippy_code}; fi\nexit 0\n"
            );
            let out = crate::test_support::write_warmed(&dir.path().join(name), &script, &["warm"]);
            assert!(out.status.success());
        }
        dir
    }

    fn with_facts(roster: Roster, names: &[&str]) -> Roster {
        roster.with_project_facts(horch_core::roster::ProjectFacts::from_names(
            names.iter().copied(),
        ))
    }

    #[test]
    fn grs_05_doctor_checks_finish_step_tools_from_project_facts() {
        let empty = tempfile::tempdir().unwrap();
        let none = Some(empty.path().as_os_str());
        let both = with_facts(
            roster_without_rust_seats(),
            &["Cargo.toml", "project.godot"],
        );
        let problems = project_fact_problems(&both, none, None);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("cargo not found"), "{}", problems[0]);
        assert!(problems[1].contains("rustc not found"), "{}", problems[1]);
        assert!(problems[0].contains("https://rustup.rs"), "{}", problems[0]);
        assert!(problems[2].contains("complexity-sweep"), "{}", problems[2]);
        assert!(
            problems[2].contains("-m pip install gdtoolkit==4.5.0"),
            "{}",
            problems[2]
        );
        assert!(!problems[2].contains("uv tool install"), "{}", problems[2]);

        let rust_only = with_facts(roster_without_rust_seats(), &["Cargo.toml"]);
        assert_eq!(project_fact_problems(&rust_only, none, None).len(), 2);

        let plain = with_facts(Roster::builtin().unwrap(), &["README.md"]);
        assert!(project_fact_problems(&plain, none, None).is_empty());
        assert!(project_fact_problems(&Roster::builtin().unwrap(), none, None).is_empty());

        let ok = fake_tools(0, &["cargo", "rustc", "uv"]);
        assert!(project_fact_problems(&both, Some(ok.path().as_os_str()), None).is_empty());

        let py = fake_tools(0, &["cargo", "rustc", "python3"]);
        assert!(project_fact_problems(&both, Some(py.path().as_os_str()), None).is_empty());

        let seated = with_facts(roster_requiring_rust(), &["Cargo.toml"]);
        assert!(project_fact_problems(&seated, none, None).is_empty());
    }

    #[test]
    fn grs_08_rust_requirement_is_spelled_rust_and_checked_by_doctor() {
        assert_eq!(Requirement::Rust.as_str(), "rust");
        assert_eq!(
            serde_json::to_string(&Requirement::Rust).unwrap(),
            "\"rust\""
        );
        let rust_problems = |path: &Path| -> Vec<String> {
            requirement_problems(
                &roster_requiring_rust(),
                Some(path.as_os_str()),
                None,
                HostTools::default(),
                Path::new("git"),
                None,
            )
            .into_iter()
            .filter(|p| p.starts_with("rust "))
            .collect()
        };

        let empty = tempfile::tempdir().unwrap();
        let problems = rust_problems(empty.path());
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("rust-test"), "{}", problems[0]);
        assert!(problems[0].contains("https://rustup.rs"), "{}", problems[0]);

        let fine = fake_tools(0, &["cargo", "rustc"]);
        assert!(rust_problems(fine.path()).is_empty());

        let no_clippy = fake_tools(101, &["cargo", "rustc"]);
        let problems = rust_problems(no_clippy.path());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("rustup component add clippy"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn grs_16_doctor_checks_git_lfs_on_godot_project_with_lfs_rules() {
        let empty = tempfile::tempdir().unwrap();
        let broken = fake_git(1);
        let working = fake_git(0);
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("project.godot"), "").unwrap();
        let lfs_problems = |git: &Path| -> Vec<String> {
            requirement_problems(
                &roster_requiring_godot(),
                Some(empty.path().as_os_str()),
                None,
                HostTools::default(),
                git,
                Some(project.path()),
            )
            .into_iter()
            .filter(|p| p.starts_with("godot ") && p.contains("lfs version"))
            .collect()
        };

        assert!(lfs_problems(&broken.path().join("git")).is_empty());

        std::fs::write(
            project.path().join(".gitattributes"),
            "*.png filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        let problems = lfs_problems(&broken.path().join("git"));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("godot-test"), "{}", problems[0]);
        assert!(lfs_problems(&working.path().join("git")).is_empty());
    }

    fn roster_requiring_git_lfs() -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: "lfs-test".into(),
            brief_description: "LFS".into(),
            requires: vec![Requirement::GitLfs],
            ..Teammate::default()
        });
        r
    }

    fn fake_git(code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("git");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n[ \"$1 $2\" = 'lfs version' ] || exit 99\n\
             echo 'git-lfs/3.7.0'\necho \"git: 'lfs' is not a git command.\" >&2\nexit {code}\n"
        );
        assert!(crate::test_support::write_warmed(&bin, &script, &["warm"])
            .status
            .success());
        dir
    }

    fn lfs_problems(path: &Path, git: &Path, project: Option<&Path>) -> Vec<String> {
        requirement_problems(
            &roster_requiring_git_lfs(),
            Some(path.as_os_str()),
            None,
            HostTools::default(),
            git,
            project,
        )
        .into_iter()
        .filter(|p| p.starts_with("git-lfs "))
        .collect()
    }

    #[test]
    fn missing_git_lfs_is_reported() {
        let dir = fake_git(1);
        let problems = lfs_problems(dir.path(), Path::new("git"), None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("lfs-test"), "{}", problems[0]);
        assert!(
            problems[0].contains("lfs version` failed"),
            "{}",
            problems[0]
        );
        assert!(problems[0].contains("not a git command"), "{}", problems[0]);
        assert!(problems[0].contains("git lfs install"), "{}", problems[0]);

        let fine = fake_git(0);
        assert!(lfs_problems(fine.path(), Path::new("git"), None).is_empty());

        let empty = tempfile::tempdir().unwrap();
        let problems = lfs_problems(empty.path(), Path::new("git"), None);
        assert!(problems[0].contains("git not found"), "{problems:?}");
    }

    #[test]
    fn git_lfs_uses_the_fleet_git() {
        let good = fake_git(0);
        let broken = fake_git(1);
        let bin = broken.path().join("git");
        let problems = lfs_problems(good.path(), &bin, None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("lfs version` failed"),
            "{}",
            problems[0]
        );

        let empty = tempfile::tempdir().unwrap();
        assert!(lfs_problems(empty.path(), &good.path().join("git"), None).is_empty());
    }

    #[test]
    fn an_unreal_project_needs_an_lfs_rule_for_uasset() {
        let git = fake_git(0);
        let project = tempfile::tempdir().unwrap();
        let dir = project.path();
        let check = || lfs_problems(git.path(), Path::new("git"), Some(dir));
        assert!(check().is_empty(), "not an Unreal project");

        std::fs::write(dir.join("Game.uproject"), "{}").unwrap();
        let problems = check();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains(".gitattributes has no Git LFS rule"),
            "{}",
            problems[0]
        );
        assert!(problems[0].contains("git lfs track"), "{}", problems[0]);

        std::fs::write(
            dir.join(".gitattributes"),
            "*.uasset binary\n# *.uasset filter=lfs\n",
        )
        .unwrap();
        assert_eq!(check().len(), 1, "a rule without filter=lfs, or a comment");

        std::fs::write(
            dir.join(".gitattributes"),
            "*.umap filter=lfs diff=lfs merge=lfs -text lockable\n\
             *.uasset filter=lfs diff=lfs merge=lfs -text lockable\n",
        )
        .unwrap();
        assert!(check().is_empty(), "{:?}", check());
    }

    #[test]
    fn the_unreal_builders_need_git_lfs() {
        let empty = tempfile::tempdir().unwrap();
        let roster = Roster::builtin().unwrap().with_project_facts(
            horch_core::roster::ProjectFacts::from_names(["Game.uproject"]),
        );
        let problems: Vec<_> = requirement_problems(
            &roster,
            Some(empty.path().as_os_str()),
            None,
            HostTools::default(),
            Path::new("git"),
            None,
        )
        .into_iter()
        .filter(|p| p.starts_with("git-lfs "))
        .collect();
        assert_eq!(problems.len(), 1, "{problems:?}");
        for seat in ["ue-gameplay-engineer", "ue-tech-lead", "blender-artist"] {
            assert!(problems[0].contains(seat), "{seat}: {}", problems[0]);
        }
        assert!(!problems[0].contains("ue-code-reviewer"), "{}", problems[0]);
    }

    fn facts(
        entries: &[(&'static str, Option<&str>, Option<&str>)],
    ) -> std::collections::BTreeMap<&'static str, BinaryFacts> {
        entries
            .iter()
            .map(|(name, path, broken)| {
                (
                    *name,
                    BinaryFacts {
                        path: path.map(Into::into),
                        version: None,
                        broken: broken.map(Into::into),
                    },
                )
            })
            .collect()
    }

    #[test]
    fn a_reviewer_without_its_binary_is_a_doctor_warning() {
        let r = Roster::builtin().unwrap();
        let warnings = reviewer_warnings(
            &r,
            &facts(&[("codex", None, None), ("claude", Some("/bin/claude"), None)]),
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with("reviewer codex-reviewer cannot run on this host: the codex binary is not installed."),
            "{}",
            warnings[0]
        );
    }

    #[test]
    fn a_broken_reviewer_binary_is_a_doctor_warning() {
        let r = Roster::builtin().unwrap();
        let warnings = reviewer_warnings(
            &r,
            &facts(&[
                ("codex", Some("/bin/codex"), None),
                (
                    "claude",
                    Some("/bin/claude"),
                    Some("claude --version exited 1"),
                ),
            ]),
        );
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("architect-reviewer")
                && warnings[0].contains("claude binary is broken"),
            "{}",
            warnings[0]
        );
    }

    #[test]
    fn reviewers_that_can_run_get_no_warning() {
        let r = Roster::builtin().unwrap();
        let ok = facts(&[
            ("codex", Some("/bin/codex"), None),
            ("claude", Some("/bin/claude"), None),
        ]);
        assert!(reviewer_warnings(&r, &ok).is_empty());
    }

    #[test]
    fn no_builtin_harness_is_blind_to_the_watchdog() {
        let r = Roster::builtin().unwrap();
        assert!(
            r.offered()
                .iter()
                .any(|t| t.agent == HarnessKind::Antigravity),
            "the builtin roster offers an antigravity teammate"
        );
        let warnings = watchdog_blind_warnings(watchdog_capabilities(&r));
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_harness_with_no_timer_and_no_transcript_is_a_doctor_warning() {
        let warnings = watchdog_blind_warnings([(HarnessKind::Antigravity, false, false)]);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0]
            .contains("harness antigravity has no timer format and no transcript lookup"));
    }

    #[test]
    fn a_broken_harness_is_a_doctor_warning() {
        let why = "pi --version exited 1: Error [ERR_REQUIRE_ESM]: require() of ES Module.";
        let facts = std::collections::BTreeMap::from([
            (
                "claude",
                BinaryFacts {
                    path: Some("/bin/claude".into()),
                    version: Some("2.1.0".into()),
                    broken: None,
                },
            ),
            (
                "pi",
                BinaryFacts {
                    path: Some("/bin/pi".into()),
                    version: None,
                    broken: Some(why.into()),
                },
            ),
        ]);
        let warnings = broken_harness_warnings(&facts);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(
                "harness pi is broken: pi --version exited 1: Error [ERR_REQUIRE_ESM]: \
                 require() of ES Module. The quota probe"
            ),
            "{}",
            warnings[0]
        );
        assert!(warnings[0].contains("Fix `pi --version` first."));
    }

    #[test]
    fn trf_10_doctor_warns_about_each_ambient_herdr_skill() {
        let home = tempfile::tempdir().unwrap();
        assert!(
            stale_skill_warnings(home.path()).is_empty(),
            "no skills dir"
        );
        let skills = home.path().join(".claude").join("skills");
        std::fs::create_dir_all(&skills).unwrap();
        let target = home.path().join("old-plugin");
        std::fs::create_dir_all(&target).unwrap();
        std::os::unix::fs::symlink(&target, skills.join("herdr-worker")).unwrap();
        std::fs::create_dir_all(skills.join("herdr-orchestrator")).unwrap();
        std::fs::create_dir_all(skills.join("other-skill")).unwrap();

        let warnings = stale_skill_warnings(home.path());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains(&*skills.join("herdr-orchestrator").to_string_lossy()));
        assert!(warnings[1].contains(&*skills.join("herdr-worker").to_string_lossy()));
        for w in &warnings {
            assert!(w.contains("compiles into each pane is canonical"), "{w}");
        }
        assert!(
            skills.join("herdr-worker").exists(),
            "doctor removes nothing"
        );
        assert!(skills.join("herdr-orchestrator").exists());
    }

    fn sweep_ctx(dir: &Path) -> RuntimeContext {
        let herdr = dir.join("herdr");
        let warm = crate::test_support::write_warmed(
            &herdr,
            "#!/bin/sh\ncase \"$1 $2\" in\n\
             'workspace list') echo '{\"result\":{\"workspaces\":[{\"workspace_id\":\"w1\"}]}}' ;;\n\
             'pane list') echo '{\"result\":{\"panes\":[{\"pane_id\":\"p1\"}]}}' ;;\n\
             warm*) ;;\n\
             *) exit 1 ;;\nesac\n",
            &["warm"],
        );
        assert!(warm.status.success());
        let env = horch_core::runtime::MapEnv::new(dir)
            .with("HOME", &dir.to_string_lossy())
            .with("HORCH_STATE_DIR", &dir.join("state").to_string_lossy())
            .with("HORCH_HERDR_BIN", &herdr.to_string_lossy());
        RuntimeContext::from_env(&env).unwrap()
    }

    #[test]
    fn doctor_counts_stale_state_by_kind_and_clean_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = sweep_ctx(dir.path());
        let state = dir.path().join("state");
        let ledger = horch_core::execution::records::SessionLedger::for_project(&state, "/proj");
        for (id, pane) in [("done-1", "p1"), ("closed-1", "p7")] {
            ledger
                .insert(horch_core::execution::legacy::Record {
                    record_id: id.into(),
                    role: format!("opus-{id}"),
                    workspace_id: Some("w1".into()),
                    pane_id: Some(pane.into()),
                    ..Default::default()
                })
                .unwrap();
        }
        ledger.done("done-1", "finished").unwrap();
        let bundle = state.join("skill-bundles").join("done-1");
        std::fs::create_dir_all(&bundle).unwrap();
        let socket = horch_core::messaging::channel::socket_path(&state, "w9");
        std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
        drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());

        let (lines, warnings) = stale_state(&ctx, false);
        assert_eq!(
            lines,
            [
                "stale state: 3 (`horch doctor --clean` removes it)",
                "  1 working records with a closed pane",
                "  1 channel sockets",
                "  1 skill bundles",
            ]
        );
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(
            bundle.exists() && socket.exists(),
            "doctor alone removes nothing"
        );
        assert!(ledger.get("closed-1").unwrap().execution_status().is_live());

        let (lines, warnings) = stale_state(&ctx, true);
        assert_eq!(lines[0], "stale state: removed 3", "{lines:?}");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(!bundle.exists() && !socket.exists());
        assert!(ledger
            .get("closed-1")
            .unwrap()
            .execution_status()
            .is_terminal());
        assert_eq!(stale_state(&ctx, false).0, ["stale state: none"]);
    }

    #[test]
    fn hcb_13_unit_version_floor_checks_hc_and_app() {
        assert_eq!(parse_semver("hc 0.1.21\n"), Some((0, 1, 21)));
        assert_eq!(
            parse_semver("herdr-app v0.1.16-preview.1\n"),
            Some((0, 1, 16))
        );
        assert_eq!(parse_semver("no version here"), None);

        let tmp = tempfile::tempdir().unwrap();
        let bin_dir = tmp.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let old_hc = bin_dir.join("hc");
        assert!(crate::test_support::write_warmed(
            &old_hc,
            "#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\necho 'hc 0.1.20'\n",
            &["warm"],
        )
        .status
        .success());

        let env = horch_core::runtime::MapEnv::new(tmp.path())
            .with("HOME", &tmp.path().to_string_lossy())
            .with("PATH", &bin_dir.to_string_lossy())
            .with("HORCH_BACKEND", "hc");
        let ctx = RuntimeContext::from_env(&env).unwrap();
        let err = check(&ctx).unwrap_err().to_string();
        assert!(
            err.contains("0.1.20") && err.contains("0.1.21"),
            "unexpected error: {err}"
        );
    }
}

fn service_problems(ctx: &RuntimeContext, roster: &Roster) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(host) = &ctx.inherited.claude_base_url_host {
        if host != "api.anthropic.com"
            && host != "anthropic.com"
            && !host.ends_with(".anthropic.com")
        {
            problems.push(format!("Claude base URL overrides Anthropic with host {host}; plan reads may come back cut short"));
        }
    }
    for teammate in roster.offered() {
        if teammate.sandbox.is_some() {
            if let Some(why) = horch_core::harness::launch::sandbox_host_problem(ctx) {
                problems.push(format!(
                    "{}: refusing to launch without a sandbox: {why}",
                    teammate.name
                ));
            }
        }
        for (name, server) in teammate.mcp_servers.iter().flatten() {
            if server
                .get("type")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|kind| kind != "stdio")
            {
                continue;
            }
            if let Some(command) = server.get("command").and_then(serde_json::Value::as_str) {
                if process::which(
                    ctx.inherited.path.as_deref(),
                    ctx.inherited.pathext.as_deref(),
                    command,
                )
                .is_none()
                {
                    problems.push(format!(
                        "{}: MCP server {name} command {command} is missing from PATH",
                        teammate.name
                    ));
                }
            }
        }
    }
    problems
}

fn docker_problem(path: Option<&OsStr>, pathext: Option<&str>) -> Option<String> {
    let Some(bin) = process::which(path, pathext, "docker") else {
        return Some("docker not found on PATH".into());
    };
    let mut cmd = Command::new(bin);
    cmd.args(["version", "--format", "{{.Server.Version}}"]);
    for key in horch_core::harness::launch::FORBIDDEN_ENV {
        cmd.env_remove(key);
    }
    use std::process::Stdio;
    let mut child = match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => return Some(format!("Docker daemon version could not run: {e}")),
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return None,
            Ok(Some(status)) => return Some(format!("Docker daemon version failed: {status}")),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Some("Docker daemon version timed out after 2s".into());
            }
        }
    }
}
