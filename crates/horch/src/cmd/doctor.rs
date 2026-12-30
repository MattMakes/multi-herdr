use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Result};
use horch_core::harness::inventory::BinaryFacts;
use horch_core::harness::HarnessKind;
use horch_core::hosttools::{parse_semver, said, HostTools};
use horch_core::roster::{operator_effort_warnings, Roster};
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
    let tools = HostTools::from_context(ctx);
    let report = tools.report(roster, ctx.paths.project().ok().as_deref());
    let home = ctx.inherited.home_var.as_deref().map(Path::new);
    let codex_home = horch_core::harness::codex::codex_home(
        &ctx.paths.home,
        ctx.inherited.codex_home.as_deref(),
    );
    let facts = super::agentlist::gather(ctx, true);
    let warnings = report
        .warnings
        .into_iter()
        .chain(broken_harness_warnings(&facts))
        .chain(reviewer_warnings(roster, &facts))
        .chain(watchdog_blind_warnings(watchdog_capabilities(roster)))
        .chain(stale_skill_warnings(&ctx.paths.home))
        .chain(skill_tool_warnings(ctx, roster, &tools))
        .chain(operator_effort_warnings(
            home,
            &codex_home,
            ctx.inherited.claude_code_effort_level.as_deref(),
        ))
        .collect();
    (report.notes, warnings)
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

const TOOL_SKILL: &str = "humanize-code";

fn skill_tool_warnings(ctx: &RuntimeContext, roster: &Roster, tools: &HostTools) -> Vec<String> {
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
    let on_path = |name: &str| process::resolve(ctx, Path::new(name)).is_some();
    let has_python = on_path("python3") || (cfg!(windows) && on_path("python"));
    let python = (!has_python).then(|| {
        format!("python3 not found on PATH {of}: no lane runs. Install Python 3.9 or newer.")
    });
    let node = tools.node_problem().map(|problem| {
        format!("{problem} {of}: lane C (complexity) does not run. Lanes A and S run.")
    });
    let horch_exe = ctx.bins.current_exe.as_deref();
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use horch_core::roster::Teammate;

    const NODE_NEED: &str =
        "Install Node.js 18 or newer (https://nodejs.org or `brew install node`).";

    fn roster_without_humanize_code() -> Roster {
        let mut r = Roster::builtin().unwrap();
        let holders: Vec<Teammate> = r
            .offered()
            .into_iter()
            .filter(|t| t.available_skills.iter().any(|s| s == "humanize-code"))
            .cloned()
            .collect();
        for holder in holders {
            crate::test_support::insert_teammate(
                &mut r,
                Teammate {
                    offered: false,
                    ..holder
                },
            );
        }
        r
    }

    fn roster_with_humanize_code() -> Roster {
        let mut r = roster_without_humanize_code();
        crate::test_support::insert_teammate(
            &mut r,
            Teammate {
                name: "humanize-test".into(),
                brief_description: "Humanize".into(),
                available_skills: vec!["humanize-code".into()],
                ..Teammate::default()
            },
        );
        r
    }

    fn host_with_python_node_and_analyser() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (tool, script) in [
            ("node", "#!/bin/sh\necho 'v22.12.0'\n"),
            ("python3", "#!/bin/sh\nexit 0\n"),
        ] {
            let out = crate::test_support::write_warmed(&dir.path().join(tool), script, &[]);
            assert!(out.status.success());
        }
        let cli = dir
            .path()
            .join(super::super::analyser::DIR)
            .join("code/cli/dist");
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(cli.join("index.js"), "").unwrap();
        dir
    }

    fn skill_tool_lines(roster: &Roster, host: &Path) -> Vec<String> {
        let env = horch_core::runtime::MapEnv {
            exe: Some(host.join("horch")),
            ..horch_core::runtime::MapEnv::new(host)
                .with("HOME", &host.to_string_lossy())
                .with("PATH", &host.to_string_lossy())
        };
        let ctx = RuntimeContext::from_env(&env).unwrap();
        skill_tool_warnings(&ctx, roster, &HostTools::from_context(&ctx))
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
        let ledger = horch_core::execution::store::ExecutionStore::in_db(
            &state,
            &state.join(horch_core::execution::store::STATE_DB),
            "/proj",
        );
        for (id, pane) in [("done-1", "p1"), ("closed-1", "p7")] {
            ledger
                .start(horch_core::execution::legacy::Record {
                    record_id: id.into(),
                    role: format!("opus-{id}"),
                    workspace_id: Some("w1".into()),
                    pane_id: Some(pane.into()),
                    ..Default::default()
                })
                .unwrap();
        }
        ledger.finish("done-1", "finished").unwrap();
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
