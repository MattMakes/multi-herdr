use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure, Context, Result};

use super::branch::{Branch, Change, FileState};
use super::command::{self, in_codex_sandbox};
use super::text::{listed, quoted};
use super::{Call, Ended};
use crate::harness::HarnessKind;

const TOOLCHAIN_FILES: [&str; 2] = ["rust-toolchain", "rust-toolchain.toml"];
const EDITION_WITHOUT_A_KEY: &str = "2015";

pub(super) fn run(call: &Call<'_>, limit: Duration) -> Ended {
    judge(call, Instant::now() + limit).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>, deadline: Instant) -> Result<Ended> {
    let branch = Branch::of(call);
    let Some(base) = base_of(call, &branch)? else {
        return Ok(Ended::Passed(None));
    };
    let mut changed = branch.changes(&base, "HEAD")?;
    changed.retain(|change| is_judged(call, change));
    if changed.is_empty() {
        return Ok(Ended::Passed(None));
    }
    let formatter = Formatter {
        call,
        branch: &branch,
        top: branch.top()?.canonicalize()?,
        deadline,
    };
    let mut unformatted = Vec::new();
    let mut fault = None;
    for change in &changed {
        match formatter.is_newly_unformatted(change) {
            Ok(true) => unformatted.push(quoted(change.path.as_ref())),
            Ok(false) => {}
            Err(e) => {
                let path = quoted(change.path.as_ref());
                fault.get_or_insert_with(|| format!("{path}: {e:#}"));
            }
        }
    }
    Ok(verdict(unformatted, fault))
}

fn verdict(unformatted: Vec<String>, fault: Option<String>) -> Ended {
    match (unformatted.len(), fault) {
        (0, None) => Ended::Passed(None),
        (0, Some(fault)) => Ended::Broken(fault),
        (count, fault) => {
            let fault = fault.map(|fault| format!("\nrustfmt did not judge {fault}"));
            Ended::Found(format!(
                "{count} changed Rust files are not formatted. Format them, commit, then run \
                 horch ledger finish again.\n{}{}",
                listed(unformatted.into_iter()),
                fault.unwrap_or_default()
            ))
        }
    }
}

fn base_of(call: &Call<'_>, branch: &Branch) -> Result<Option<String>> {
    match &call.session.task {
        Some(task) if task.worktree.is_some() => branch.fork_point().map(Some),
        Some(task) => Ok(task.base_commit.clone()),
        None => Ok(None),
    }
}

fn is_judged(call: &Call<'_>, change: &Change) -> bool {
    let is_mine = match &call.input.member_files {
        Some(files) => files.contains(&change.path),
        None => true,
    };
    is_mine && change.path.ends_with(".rs") && change.after.is_regular()
}

struct Formatter<'a> {
    call: &'a Call<'a>,
    branch: &'a Branch,
    top: PathBuf,
    deadline: Instant,
}

impl Formatter<'_> {
    fn is_newly_unformatted(&self, change: &Change) -> Result<bool> {
        let folder = change.folder_in(&self.top).canonicalize()?;
        let command = Rustfmt {
            toolchain: toolchain_of(&folder)?,
            edition: edition_of(&folder, &self.top)?,
            folder,
        };
        if self.is_formatted(&command, &change.after)? {
            return Ok(false);
        }
        let was_formatted = !change.before.is_regular()
            || self.is_formatted(&command, &change.before).unwrap_or(true);
        Ok(was_formatted)
    }

    fn is_formatted(&self, rustfmt: &Rustfmt, file: &FileState) -> Result<bool> {
        let content = self.branch.content(file)?;
        let command = rustfmt.command(self.call)?;
        let ran = command::feed(command, content.clone(), self.deadline, usize::MAX)?;
        let status = ran.status.context("rustfmt reached the time limit")?;
        ensure!(status.success(), "rustfmt ended with {status}");
        ensure!(ran.is_whole, "the output of rustfmt is not complete");
        Ok(ran.output == content)
    }
}

struct Rustfmt {
    folder: PathBuf,
    toolchain: Option<String>,
    edition: Option<String>,
}

impl Rustfmt {
    fn command(&self, call: &Call<'_>) -> Result<Command> {
        let mut words: Vec<OsString> = vec![call.host.rustfmt.clone().into()];
        words.extend(["--emit", "stdout"].map(OsString::from));
        if let Some(edition) = &self.edition {
            words.extend(["--edition", edition].map(OsString::from));
        }
        let mut env = vec![("RUSTUP_AUTO_INSTALL", "0")];
        if let Some(toolchain) = &self.toolchain {
            env.push(("RUSTUP_TOOLCHAIN", toolchain));
        }
        let mut command = if call.session.spec.harness == HarnessKind::Codex {
            in_codex_sandbox(call, &self.folder, &env, &words)?
        } else {
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).envs(env);
            command
        };
        command.current_dir(&self.folder);
        Ok(command)
    }
}

fn toolchain_of(folder: &Path) -> Result<Option<String>> {
    let file = folder
        .ancestors()
        .flat_map(|dir| TOOLCHAIN_FILES.map(|name| dir.join(name)))
        .find(|path| path.is_file());
    let Some(file) = file else {
        return Ok(None);
    };
    let text = read(&file)?;
    if toml_value(&text, "toolchain", "path").is_some() {
        bail!(
            "{} names a folder of the project as the toolchain, and horch starts no program from it",
            quoted(&file)
        );
    }
    let channel = match toml_value(&text, "toolchain", "channel") {
        Some(value) => unquoted(value),
        None => Some(text.trim()),
    };
    let channel = channel
        .filter(|channel| is_channel(channel))
        .with_context(|| format!("{} has no usable channel", quoted(&file)))?;
    Ok(Some(channel.to_string()))
}

fn is_channel(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn edition_of(folder: &Path, top: &Path) -> Result<Option<String>> {
    let mut from_workspace = false;
    for dir in folder.ancestors().take_while(|dir| dir.starts_with(top)) {
        let manifest = dir.join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = read(&manifest)?;
        if !from_workspace {
            match package_edition(&text) {
                Edition::Named(edition) => return Ok(Some(edition)),
                Edition::OfTheWorkspace => from_workspace = true,
                Edition::NoPackage => return Ok(None),
            }
        }
        if let Some(value) = toml_value(&text, "workspace.package", "edition") {
            return Ok(unquoted(value).map(str::to_string));
        }
    }
    ensure!(
        !from_workspace,
        "no Cargo.toml of a workspace gives the edition"
    );
    Ok(None)
}

enum Edition {
    Named(String),
    OfTheWorkspace,
    NoPackage,
}

fn package_edition(manifest: &str) -> Edition {
    if !manifest
        .lines()
        .any(|line| section(line) == Some("package"))
    {
        return Edition::NoPackage;
    }
    if toml_value(manifest, "package", "edition.workspace").is_some() {
        return Edition::OfTheWorkspace;
    }
    match toml_value(manifest, "package", "edition") {
        Some(value) if value.starts_with('{') => Edition::OfTheWorkspace,
        value => Edition::Named(
            value
                .and_then(unquoted)
                .unwrap_or(EDITION_WITHOUT_A_KEY)
                .to_string(),
        ),
    }
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", quoted(path)))
}

fn section(line: &str) -> Option<&str> {
    let (name, _) = line.trim().strip_prefix('[')?.split_once(']')?;
    Some(name.trim())
}

fn toml_value<'t>(text: &'t str, wanted: &str, key: &str) -> Option<&'t str> {
    let mut is_wanted = false;
    for line in text.lines() {
        if let Some(name) = section(line) {
            is_wanted = name == wanted;
        } else if let Some((name, value)) = line.split_once('=') {
            if is_wanted && name.trim().trim_matches(['"', '\'']) == key {
                return Some(value.trim());
            }
        }
    }
    None
}

fn unquoted(value: &str) -> Option<&str> {
    let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    value[1..].split_once(quote).map(|(inside, _)| inside)
}
