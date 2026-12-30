use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

use crate::harness::HarnessKind;
use crate::roster::{Requirement, Roster};
use crate::runtime::bins::{host_tool_bin, BLENDER_APP, GODOT_APP, GODOT_MONO_APP};
use crate::runtime::{process, RuntimeContext};
use crate::taskledger::finish::complexity::GDSCRIPT_INSTALL_HINT;
use crate::workspace::exec::output_within;

#[derive(Debug, Clone)]
pub struct HostTools {
    path: Option<OsString>,
    pathext: Option<String>,
    blender_path: Option<OsString>,
    blender_app: Option<PathBuf>,
    godot_path: Option<OsString>,
    godot_app: Option<PathBuf>,
    godot_mono_path: Option<OsString>,
    godot_mono_app: Option<PathBuf>,
    git: PathBuf,
    antigravity: PathBuf,
}

#[derive(Debug)]
pub struct HostReport {
    pub notes: Vec<String>,
    pub warnings: Vec<String>,
}

impl HostTools {
    pub fn from_context(ctx: &RuntimeContext) -> Self {
        HostTools {
            path: ctx.inherited.path.clone(),
            pathext: ctx.inherited.pathext.clone(),
            blender_path: ctx.inherited.blender_path.clone(),
            blender_app: BLENDER_APP.map(PathBuf::from),
            godot_path: ctx.inherited.godot_path.clone(),
            godot_app: GODOT_APP.map(PathBuf::from),
            godot_mono_path: ctx.inherited.godot_mono_path.clone(),
            godot_mono_app: GODOT_MONO_APP.map(PathBuf::from),
            git: ctx.bins.harness.git.clone(),
            antigravity: ctx.bins.harness.antigravity.clone(),
        }
    }

    pub fn report(&self, roster: &Roster, project: Option<&Path>) -> HostReport {
        let (note, export_problem) = match self.xcode_export_check(roster) {
            Some(ExportCheck::Note(n)) => (Some(n), None),
            Some(ExportCheck::Problem(p)) => (None, Some(p)),
            None => (None, None),
        };
        HostReport {
            notes: note.into_iter().collect(),
            warnings: self
                .requirement_problems(roster, project)
                .into_iter()
                .chain(self.project_fact_problems(roster))
                .chain(self.antigravity_problem(roster))
                .chain(export_problem)
                .collect(),
        }
    }

    pub fn node_problem(&self) -> Option<String> {
        let Some(bin) = self.which("node") else {
            return Some(format!("node not found on PATH. {NODE_NEED}"));
        };
        let out = match probe(&bin, &["--version"], PROBE_LIMIT) {
            Ok(out) => out,
            Err(e) => return Some(format!("could not run {}: {e}. {NODE_NEED}", bin.display())),
        };
        let combined = all_text(&out);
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

    fn requirement_problems(&self, roster: &Roster, project: Option<&Path>) -> Vec<String> {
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
            self.problems_for(requirement, project)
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

    fn problems_for(&self, requirement: Requirement, project: Option<&Path>) -> Vec<String> {
        let problem = match requirement {
            Requirement::Docker => self.docker_problem(),
            Requirement::Xcode => self.xcode_problem(),
            Requirement::Blender => self.blender_problem(),
            Requirement::Godot => return self.godot_problems(project),
            Requirement::Rust => return self.rust_problems(),
            Requirement::GitLfs => self
                .git_lfs_problem()
                .or_else(|| project.and_then(lfs_rule_problem)),
            Requirement::Node => self.node_problem(),
        };
        problem.into_iter().collect()
    }

    fn project_fact_problems(&self, roster: &Roster) -> Vec<String> {
        let Some(facts) = roster.project_facts() else {
            return Vec::new();
        };
        let rust_seated = roster
            .offered()
            .iter()
            .any(|t| t.requires.contains(&Requirement::Rust));
        let rust = (facts.has_match("Cargo.toml") && !rust_seated)
            .then(|| self.rust_problems())
            .into_iter()
            .flatten()
            .map(|p| format!("rust (project has Cargo.toml): {p}"));
        let gdscript = facts
            .has_match("project.godot")
            .then(|| self.gdscript_analyser_problem())
            .flatten()
            .map(|p| format!("godot (project has project.godot): {p}"));
        rust.chain(gdscript).collect()
    }

    fn antigravity_problem(&self, roster: &Roster) -> Option<String> {
        let needed_by: Vec<&str> = roster
            .offered()
            .iter()
            .filter(|t| t.agent == HarnessKind::Antigravity)
            .map(|t| t.name.as_str())
            .collect();
        if needed_by.is_empty() {
            return None;
        }
        let bin = &self.antigravity;
        let found = if bin.components().count() > 1 {
            bin.is_file()
        } else {
            self.which(&bin.to_string_lossy()).is_some()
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

    fn xcode_export_check(&self, roster: &Roster) -> Option<ExportCheck> {
        let needed_by = export_needed_by(roster);
        if needed_by.is_empty() {
            return None;
        }
        let head = format!("xcode skills export (needed by {})", needed_by.join(", "));
        let xcodebuild = self.which("xcodebuild")?;
        match xcode_major(&xcodebuild) {
            None => Some(ExportCheck::Note(format!(
                "{head}: `xcodebuild -version` gave no Xcode version, so \
                 `xcrun agent skills export` is not verifiable here."
            ))),
            Some((major, text)) if major < XCODE_EXPORT_MIN => Some(ExportCheck::Note(format!(
                "{head}: Xcode {text} has no `xcrun agent skills export` (Xcode \
                 {XCODE_EXPORT_MIN} or later), so it is not verifiable here."
            ))),
            Some((_, text)) => self.export_problem(&head, &text).map(ExportCheck::Problem),
        }
    }

    fn export_problem(&self, head: &str, text: &str) -> Option<String> {
        let Some(xcrun) = self.which("xcrun") else {
            return Some(format!(
                "{head}: xcrun not found on PATH beside Xcode {text}."
            ));
        };
        export_help_problem(&xcrun, head, text)
    }

    fn xcode_problem(&self) -> Option<String> {
        let Some(bin) = self.which("xcodebuild") else {
            return Some("xcodebuild not found on PATH. Install Xcode 26 or later.".into());
        };
        match probe(&bin, &["-checkFirstLaunchStatus"], PROBE_LIMIT) {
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

    fn blender_problem(&self) -> Option<String> {
        let bin = self.app_bin(
            self.blender_path.as_deref(),
            "blender",
            self.blender_app.as_deref(),
        );
        match run_version(bin, &BLENDER) {
            Err(problem) => Some(problem),
            Ok((bin, stdout)) => blender_too_old(&bin, &stdout),
        }
    }

    fn godot_problems(&self, project: Option<&Path>) -> Vec<String> {
        let lfs = project
            .is_some_and(godot_lfs_rules)
            .then(|| self.git_lfs_problem())
            .flatten();
        let csharp = project
            .is_some_and(csharp_project)
            .then(|| self.godot_csharp_problems());
        self.godot_problem()
            .into_iter()
            .chain(lfs)
            .chain(csharp.into_iter().flatten())
            .collect()
    }

    fn godot_problem(&self) -> Option<String> {
        let bin = self.app_bin(
            self.godot_path.as_deref(),
            "godot",
            self.godot_app.as_deref(),
        );
        match run_version(bin, &GODOT) {
            Err(problem) => Some(problem),
            Ok((bin, stdout)) => godot_too_old(&bin, &stdout),
        }
    }

    fn godot_csharp_problems(&self) -> Vec<String> {
        let dotnet = self.which("dotnet").is_none().then(|| {
            "C# project: dotnet not found on PATH. Install the .NET SDK 8 or later \
             (macOS: `brew install --cask dotnet-sdk`), then put `dotnet` on PATH."
                .to_string()
        });
        self.godot_mono_problem()
            .into_iter()
            .chain(dotnet)
            .collect()
    }

    fn godot_mono_problem(&self) -> Option<String> {
        let bin = self
            .godot_mono_path
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| self.godot_mono_app.clone().filter(|a| a.is_file()));
        let Some(bin) = bin else {
            return Some(
                "C# project: no Godot .NET engine: GODOT_MONO_PATH is not set and the \
                 .NET app is not installed. Install Godot .NET 4.3 or later, then set \
                 GODOT_MONO_PATH (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot). \
                 The standard engine cannot run C#."
                    .into(),
            );
        };
        let out = match probe(&bin, &["--version"], PROBE_LIMIT) {
            Ok(out) => out,
            Err(e) => {
                return Some(format!(
                    "C# project: could not run {}: {e}. Set GODOT_MONO_PATH to the Godot \
                     .NET executable (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot).",
                    bin.display()
                ))
            }
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        (!out.status.success() || !stdout.contains(".mono.")).then(|| {
            format!(
                "C# project: {} is not a working Godot .NET engine (`--version` \
                 gave {}: {}). Point GODOT_MONO_PATH at the Godot .NET executable \
                 (macOS: /Applications/Godot_mono.app/Contents/MacOS/Godot).",
                bin.display(),
                out.status,
                stdout.lines().next().unwrap_or("").trim()
            )
        })
    }

    fn rust_problems(&self) -> Vec<String> {
        const RUSTUP: &str = "Install Rust from https://rustup.rs.";
        let cargo = self.rust_tool_problem("cargo", &["--version"], RUSTUP);
        let rustc = self.rust_tool_problem("rustc", &["--version"], RUSTUP);
        let clippy = cargo.is_none().then(|| {
            self.rust_tool_problem(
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

    fn rust_tool_problem(&self, tool: &str, args: &[&str], fix: &str) -> Option<String> {
        let Some(bin) = self.which(tool) else {
            return Some(format!("{tool} not found on PATH. {fix}"));
        };
        match probe(&bin, args, PROBE_LIMIT) {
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

    fn gdscript_analyser_problem(&self) -> Option<String> {
        if self.which("uv").is_some() {
            return None;
        }
        let importable = self.which("python3").is_some_and(|python| {
            probe(&python, &["-c", "import gdtoolkit.parser"], PROBE_LIMIT)
                .is_ok_and(|out| out.status.success())
        });
        (!importable).then(|| {
            format!(
                "gdscript analyser not found. {GDTOOLKIT_NEED} Fix: {}.",
                GDSCRIPT_INSTALL_HINT
            )
        })
    }

    fn git_lfs_problem(&self) -> Option<String> {
        let git = &self.git;
        let bin = if git.components().count() > 1 {
            git.clone()
        } else {
            match self.which(&git.to_string_lossy()) {
                Some(bin) => bin,
                None => {
                    return Some(format!(
                        "{} not found on PATH. Install git, or set HORCH_GIT_BIN.",
                        git.display()
                    ))
                }
            }
        };
        let mut version = Command::new(&bin);
        version.args(["lfs", "version"]);
        process::scrub_child_env(&mut version);
        version.env("GIT_DIR", NO_REPOSITORY);
        match finished_within(version, PROBE_LIMIT) {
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

    fn docker_problem(&self) -> Option<String> {
        let Some(bin) = self.which("docker") else {
            return Some("docker not found on PATH".into());
        };
        let args = ["version", "--format", "{{.Server.Version}}"];
        match probe(&bin, &args, DOCKER_LIMIT) {
            Ok(out) if out.status.success() => None,
            Ok(out) => Some(format!("Docker daemon version failed: {}", out.status)),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Some(format!(
                "Docker daemon version timed out after {}s",
                DOCKER_LIMIT.as_secs()
            )),
            Err(e) => Some(format!("Docker daemon version could not run: {e}")),
        }
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        process::which(self.path.as_deref(), self.pathext.as_deref(), name)
    }

    fn app_bin(&self, var: Option<&OsStr>, name: &str, app: Option<&Path>) -> Option<PathBuf> {
        host_tool_bin(
            var,
            self.path.as_deref(),
            self.pathext.as_deref(),
            name,
            app,
        )
    }
}

const PROBE_LIMIT: Duration = Duration::from_secs(60);
const DOCKER_LIMIT: Duration = Duration::from_secs(2);
const NO_REPOSITORY: &str = "/dev/null";

fn probe(bin: &Path, args: &[&str], limit: Duration) -> std::io::Result<Output> {
    let mut cmd = Command::new(bin);
    cmd.args(args);
    process::scrub_child_env(&mut cmd);
    finished_within(cmd, limit)
}

fn finished_within(cmd: Command, limit: Duration) -> std::io::Result<Output> {
    output_within(cmd, limit, None).map_err(|e| match e.kind() {
        std::io::ErrorKind::TimedOut => std::io::Error::new(
            e.kind(),
            format!("it did not finish within {} s", limit.as_secs()),
        ),
        _ => e,
    })
}

fn all_text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

pub fn said(tool: &str, text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .map_or_else(String::new, |line| format!(" {tool} said: {}", line.trim()))
}

pub fn parse_semver(text: &str) -> Option<(u32, u32, u32)> {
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

const NODE_MIN_MAJOR: u32 = 18;
const NODE_NEED: &str = "Install Node.js 18 or newer (https://nodejs.org or `brew install node`).";

const AGY_INSTALL: &str = "curl -fsSL https://antigravity.google/cli/install.sh | bash";

const GDTOOLKIT_NEED: &str = "complexity-sweep reads GDScript through gdcomplexity, which needs \
     `uv` on PATH or `python3` with gdtoolkit.";

fn godot_lfs_rules(project: &Path) -> bool {
    std::fs::read_to_string(project.join(".gitattributes"))
        .is_ok_and(|text| text.contains("filter=lfs"))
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

const XCODE_EXPORT_MIN: u32 = 27;

#[derive(Debug, PartialEq, Eq)]
enum ExportCheck {
    Note(String),
    Problem(String),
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
    probe(xcodebuild, &["-version"], PROBE_LIMIT)
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| xcode_version(&String::from_utf8_lossy(&o.stdout)))
}

fn export_help_problem(xcrun: &Path, head: &str, text: &str) -> Option<String> {
    let args = ["agent", "skills", "export", "--help"];
    let out = match probe(xcrun, &args, PROBE_LIMIT) {
        Ok(out) => out,
        Err(e) => return Some(format!("{head}: could not run {}: {e}", xcrun.display())),
    };
    let help = all_text(&out);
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
    let out = probe(&bin, &["--version"], PROBE_LIMIT).map_err(|e| {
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

const BLENDER_LIVE_MIN: (u32, u32) = (5, 1);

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

fn godot_version(stdout: &str) -> Option<(u32, u32)> {
    stdout.lines().find_map(|l| {
        let mut parts = l.trim().split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        Some((major, minor))
    })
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::roster::{ProjectFacts, Teammate};
    use crate::runtime::context::ProcessEnv;
    use crate::test_support::write_warmed;

    fn tools_on(path: &Path) -> HostTools {
        HostTools {
            path: Some(path.as_os_str().to_owned()),
            pathext: None,
            blender_path: None,
            blender_app: None,
            godot_path: None,
            godot_app: None,
            godot_mono_path: None,
            godot_mono_app: None,
            git: "git".into(),
            antigravity: "agy".into(),
        }
    }

    fn warnings_starting(
        prefix: &str,
        tools: &HostTools,
        roster: &Roster,
        project: Option<&Path>,
    ) -> Vec<String> {
        tools
            .report(roster, project)
            .warnings
            .into_iter()
            .filter(|p| p.starts_with(prefix))
            .collect()
    }

    fn roster_requiring(name: &str, requirement: Requirement) -> Roster {
        let mut r = Roster::builtin().unwrap();
        r.insert_for_test(Teammate {
            name: name.into(),
            brief_description: name.into(),
            requires: vec![requirement],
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

    fn with_facts(roster: Roster, names: &[&str]) -> Roster {
        roster.with_project_facts(ProjectFacts::from_names(names.iter().copied()))
    }

    fn fake_tool(dir: &Path, name: &str, body: &str) {
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n");
        assert!(write_warmed(&dir.join(name), &script, &["warm"])
            .status
            .success());
    }

    const PROBED: [&str; 11] = [
        "cargo",
        "rustc",
        "xcodebuild",
        "xcrun",
        "blender",
        "godot",
        "godot-mono",
        "git",
        "docker",
        "node",
        "python3",
    ];

    #[test]
    fn mut_09_no_probe_gets_the_api_key() {
        let host = tempfile::tempdir().unwrap();
        for name in PROBED {
            fake_tool(
                host.path(),
                name,
                "/usr/bin/env > \"$0.env\"\necho 'Xcode 27.0'",
            );
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "hosttools::tests::probes_with_an_api_key_in_the_environment",
                "--ignored",
                "--test-threads=1",
            ])
            .env("ANTHROPIC_API_KEY", "fake-key")
            .env("HORCH_PROJECT_DIR", host.path())
            .env("PATH", host.path())
            .env("GODOT_MONO_PATH", host.path().join("godot-mono"))
            .env_remove("BLENDER_PATH")
            .env_remove("GODOT_PATH")
            .env_remove("HORCH_GIT_BIN")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let got_the_key: Vec<&str> = PROBED
            .into_iter()
            .filter(|name| {
                std::fs::read_to_string(host.path().join(format!("{name}.env")))
                    .unwrap_or_else(|e| panic!("{name} was not probed: {e}"))
                    .contains("ANTHROPIC_API_KEY")
            })
            .collect();
        assert!(got_the_key.is_empty(), "{got_the_key:?}");
    }

    #[test]
    #[ignore = "run by mut_09_no_probe_gets_the_api_key, with a fake key in its environment"]
    fn probes_with_an_api_key_in_the_environment() {
        let ctx = RuntimeContext::from_env(&ProcessEnv).unwrap();
        let project = ctx.paths.project().unwrap();
        std::fs::write(project.join("Game.csproj"), "<Project />\n").unwrap();
        let mut roster = Roster::builtin().unwrap();
        roster.insert_for_test(Teammate {
            name: "needs-every-tool".into(),
            brief_description: "Every tool".into(),
            requires: vec![
                Requirement::Xcode,
                Requirement::Blender,
                Requirement::Godot,
                Requirement::Rust,
                Requirement::GitLfs,
                Requirement::Docker,
                Requirement::Node,
            ],
            ..Teammate::default()
        });
        let roster = with_facts(roster, &["Package.swift", "project.godot"]);
        HostTools::from_context(&ctx).report(&roster, Some(&project));
    }

    #[test]
    fn a_probe_that_hangs_is_stopped_at_its_limit() {
        let host = tempfile::tempdir().unwrap();
        fake_tool(host.path(), "slow", "exec sleep 60");
        let e = probe(&host.path().join("slow"), &[], Duration::from_secs(1)).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(e.to_string(), "it did not finish within 1 s");
    }

    #[test]
    fn a_docker_daemon_that_is_missing_fails_or_hangs_is_reported() {
        let docker = |body: Option<&str>| {
            let host = tempfile::tempdir().unwrap();
            if let Some(body) = body {
                fake_tool(host.path(), "docker", body);
            }
            warnings_starting(
                "docker ",
                &tools_on(host.path()),
                &roster_requiring("docker-test", Requirement::Docker),
                None,
            )
        };
        let line = |problem: &str| vec![format!("docker (needed by docker-test): {problem}")];
        assert_eq!(docker(None), line("docker not found on PATH"));
        assert_eq!(
            docker(Some("echo 'no daemon' >&2\nexit 1")),
            line("Docker daemon version failed: exit status: 1")
        );
        assert_eq!(
            docker(Some("exec sleep 60")),
            line("Docker daemon version timed out after 2s")
        );
        assert!(docker(Some("echo 29.1.0")).is_empty());
    }

    #[test]
    fn missing_agy_names_the_installer_and_its_teammates() {
        let r = Roster::builtin().unwrap();
        let empty = tempfile::tempdir().unwrap();
        let p = tools_on(empty.path()).antigravity_problem(&r).unwrap();
        assert!(p.contains(AGY_INSTALL), "{p}");
        assert!(
            p.contains("spec-writer") && p.contains("ticket-writer"),
            "{p}"
        );

        let dir = tempfile::tempdir().unwrap();
        let agy = dir.path().join("agy");
        std::fs::write(&agy, "#!/bin/sh\n").unwrap();
        process::make_executable(&agy).unwrap();
        assert_eq!(tools_on(dir.path()).antigravity_problem(&r), None);
        let by_path = HostTools {
            path: None,
            antigravity: agy,
            ..tools_on(empty.path())
        };
        assert_eq!(by_path.antigravity_problem(&r), None);
    }

    fn xcode_problems(path: &Path) -> Vec<String> {
        warnings_starting(
            "xcode ",
            &tools_on(path),
            &roster_requiring("swift-developer", Requirement::Xcode),
            None,
        )
    }

    fn fake_xcodebuild(code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "[ \"$1\" = -checkFirstLaunchStatus ] || exit 99\n\
             echo 'first launch pending' >&2\nexit {code}"
        );
        fake_tool(dir.path(), "xcodebuild", &body);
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
        let tools = tools_on(empty.path());
        let facts = |name: &str| with_facts(roster_without_rust_seats(), &[name]);
        assert!(tools
            .requirement_problems(&facts("Cargo.toml"), None)
            .is_empty());

        let problems = tools.requirement_problems(&facts("Package.swift"), None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains("xcodebuild not found"),
            "{}",
            problems[0]
        );
    }

    fn fake_xcode(version: &str, help: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let xcodebuild = format!(
            "[ \"$1\" = -version ] || exit 99\nprintf 'Xcode {version}\\nBuild version 1A1\\n'"
        );
        fake_tool(dir.path(), "xcodebuild", &xcodebuild);
        let xcrun = format!(
            "[ \"$*\" = 'agent skills export --help' ] || exit 99\necho '{help}'\nexit {code}"
        );
        fake_tool(dir.path(), "xcrun", &xcrun);
        dir
    }

    fn export_check(dir: &Path) -> Option<ExportCheck> {
        tools_on(dir).xcode_export_check(&Roster::builtin().unwrap())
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
        let rust_project = with_facts(Roster::builtin().unwrap(), &["Cargo.toml"]);
        assert_eq!(tools_on(dir.path()).xcode_export_check(&rust_project), None);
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

    fn fake_blender(version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "[ \"$1\" = --version ] || exit 99\n\
             echo 'Blender {version}'\necho '\tbuild date: 2026-09-01'\n\
             echo 'cannot open display' >&2\nexit {code}"
        );
        fake_tool(dir.path(), "blender", &body);
        dir
    }

    fn blender_problems(path: &Path, blender_path: Option<&OsStr>) -> Vec<String> {
        let tools = HostTools {
            blender_path: blender_path.map(OsStr::to_owned),
            ..tools_on(path)
        };
        warnings_starting(
            "blender ",
            &tools,
            &roster_requiring("blender-test", Requirement::Blender),
            None,
        )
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
        let with_app = |app: PathBuf| HostTools {
            blender_app: Some(app),
            ..tools_on(empty.path())
        };
        assert!(with_app(app.path().join("blender"))
            .blender_problem()
            .is_none());
        let gone = empty.path().join("Blender");
        let problem = with_app(gone).blender_problem().unwrap();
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
        let tools = tools_on(empty.path());
        let facts = |name: &str| with_facts(roster_without_rust_seats(), &[name]);
        assert!(tools
            .requirement_problems(&facts("Cargo.toml"), None)
            .is_empty());
        let problems = warnings_starting("blender ", &tools, &facts("ship.blend"), None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("blender-artist"), "{}", problems[0]);
    }

    fn roster_requiring_godot() -> Roster {
        roster_requiring("godot-test", Requirement::Godot)
    }

    fn fake_godot(name: &str, version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "[ \"$1\" = --version ] || exit 99\n\
             echo '{version}'\necho 'no display' >&2\nexit {code}"
        );
        fake_tool(dir.path(), name, &body);
        dir
    }

    fn godot_at(path: &Path, godot_path: Option<&Path>, app: Option<&Path>) -> Option<String> {
        HostTools {
            godot_path: godot_path.map(|p| p.as_os_str().to_owned()),
            godot_app: app.map(Path::to_path_buf),
            ..tools_on(path)
        }
        .godot_problem()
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
        let tools = HostTools {
            godot_path: Some(empty.path().join("nope").into_os_string()),
            ..tools_on(empty.path())
        };
        let problems = warnings_starting("godot ", &tools, &roster_requiring_godot(), None);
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
        let tools = HostTools {
            godot_mono_path: mono.map(|m| m.as_os_str().to_owned()),
            ..tools_on(bin.path())
        };
        warnings_starting("godot ", &tools, &roster_requiring_godot(), Some(project))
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

    fn build_verify_file(rel: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../skills/godot-build-verify")
            .join(rel);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn shell_is_csharp(script: &str) -> String {
        let start = script
            .find("is_csharp() {\n")
            .expect("no is_csharp function");
        let len = script[start..].find("\n}\n").expect("no end of is_csharp") + 3;
        format!("{}is_csharp", &script[start..start + len])
    }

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

    #[test]
    fn godot_run_detects_csharp_like_doctor() {
        let program = shell_is_csharp(&build_verify_file("scripts/godot-run.sh"));
        assert_shell_agrees("godot-run.sh", &program);
    }

    #[test]
    fn godot_check_detects_csharp_like_doctor() {
        let program = shell_is_csharp(&build_verify_file("scripts/godot-check.sh"));
        assert_shell_agrees("godot-check.sh", &program);
    }

    fn fake_engine(version: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fake_tool(dir.path(), "Godot", &format!("echo '{version}'"));
        dir
    }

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
        roster_requiring("node-test", Requirement::Node)
    }

    fn fake_node(version: &str, code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let body = format!("[ \"$1\" = --version ] || exit 99\necho '{version}'\nexit {code}");
        fake_tool(dir.path(), "node", &body);
        dir
    }

    fn node_problems(roster: &Roster, path: &Path) -> Vec<String> {
        warnings_starting("node ", &tools_on(path), roster, None)
    }

    #[test]
    fn node_is_not_checked_unless_an_offered_teammate_needs_it() {
        let empty = tempfile::tempdir().unwrap();
        let facts = |names: [&str; 2]| with_facts(Roster::builtin().unwrap(), &names);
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

    fn roster_requiring_rust() -> Roster {
        roster_requiring("rust-test", Requirement::Rust)
    }

    fn fake_tools(clippy_code: i32, names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            let body = format!("if [ \"$1\" = clippy ]; then exit {clippy_code}; fi\nexit 0");
            fake_tool(dir.path(), name, &body);
        }
        dir
    }

    #[test]
    fn grs_05_doctor_checks_finish_step_tools_from_project_facts() {
        let empty = tempfile::tempdir().unwrap();
        let none = tools_on(empty.path());
        let both = with_facts(
            roster_without_rust_seats(),
            &["Cargo.toml", "project.godot"],
        );
        let problems = none.project_fact_problems(&both);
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
        assert_eq!(none.project_fact_problems(&rust_only).len(), 2);

        let plain = with_facts(Roster::builtin().unwrap(), &["README.md"]);
        assert!(none.project_fact_problems(&plain).is_empty());
        assert!(none
            .project_fact_problems(&Roster::builtin().unwrap())
            .is_empty());

        let ok = fake_tools(0, &["cargo", "rustc", "uv"]);
        assert!(tools_on(ok.path()).project_fact_problems(&both).is_empty());

        let py = fake_tools(0, &["cargo", "rustc", "python3"]);
        assert!(tools_on(py.path()).project_fact_problems(&both).is_empty());

        let seated = with_facts(roster_requiring_rust(), &["Cargo.toml"]);
        assert!(none.project_fact_problems(&seated).is_empty());
    }

    #[test]
    fn grs_08_rust_requirement_is_spelled_rust_and_checked_by_doctor() {
        assert_eq!(Requirement::Rust.as_str(), "rust");
        assert_eq!(
            serde_json::to_string(&Requirement::Rust).unwrap(),
            "\"rust\""
        );
        let rust_problems = |path: &Path| {
            warnings_starting("rust ", &tools_on(path), &roster_requiring_rust(), None)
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
        let lfs_problems = |git: PathBuf| -> Vec<String> {
            let tools = HostTools {
                git,
                ..tools_on(empty.path())
            };
            warnings_starting(
                "godot ",
                &tools,
                &roster_requiring_godot(),
                Some(project.path()),
            )
            .into_iter()
            .filter(|p| p.contains("lfs version"))
            .collect()
        };

        assert!(lfs_problems(broken.path().join("git")).is_empty());

        std::fs::write(
            project.path().join(".gitattributes"),
            "*.png filter=lfs diff=lfs merge=lfs -text\n",
        )
        .unwrap();
        let problems = lfs_problems(broken.path().join("git"));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("godot-test"), "{}", problems[0]);
        assert!(lfs_problems(working.path().join("git")).is_empty());
    }

    fn fake_git(code: i32) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            "[ \"$1 $2\" = 'lfs version' ] || exit 99\n\
             echo 'git-lfs/3.7.0'\necho \"git: 'lfs' is not a git command.\" >&2\nexit {code}"
        );
        fake_tool(dir.path(), "git", &body);
        dir
    }

    fn lfs_problems(path: &Path, git: &Path, project: Option<&Path>) -> Vec<String> {
        let tools = HostTools {
            git: git.to_path_buf(),
            ..tools_on(path)
        };
        warnings_starting(
            "git-lfs ",
            &tools,
            &roster_requiring("lfs-test", Requirement::GitLfs),
            project,
        )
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
    fn the_git_lfs_check_reads_no_repository() {
        let dir = tempfile::tempdir().unwrap();
        fake_tool(dir.path(), "git", "! command git rev-parse --git-dir");
        let git = dir.path().join("git");
        let started_here = Command::new(&git).output().unwrap();
        assert!(
            !started_here.status.success(),
            "the tests run in a checkout"
        );

        assert!(lfs_problems(dir.path(), &git, None).is_empty());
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
        let roster = with_facts(Roster::builtin().unwrap(), &["Game.uproject"]);
        let problems = warnings_starting("git-lfs ", &tools_on(empty.path()), &roster, None);
        assert_eq!(problems.len(), 1, "{problems:?}");
        for seat in ["ue-gameplay-engineer", "ue-tech-lead", "blender-artist"] {
            assert!(problems[0].contains(seat), "{seat}: {}", problems[0]);
        }
        assert!(!problems[0].contains("ue-code-reviewer"), "{}", problems[0]);
    }
}
