use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{bail, ensure, Context, Result};

use super::branch::{Branch, Change, FileState};
use super::command::{self, in_codex_sandbox};
use super::text::{listed, quoted};
use super::{Call, Ended};
use crate::fsx;
use crate::harness::pane_check::CheckCommand;
use crate::harness::HarnessKind;

const TOOLCHAIN_FILES: [&str; 2] = ["rust-toolchain", "rust-toolchain.toml"];
const RUSTFMT_FILES: [&str; 2] = [".rustfmt.toml", "rustfmt.toml"];
const NO_RUSTFMT_FILE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };
const OUTSIDE_EACH_PROJECT: &str = "/";
const MANIFEST: &str = "Cargo.toml";
const EDITION_WITHOUT_A_KEY: &str = "2015";
const NO_INSTALL: (&str, &str) = ("RUSTUP_AUTO_INSTALL", "0");
const LONGEST_PATH: usize = 4096;

pub(super) fn run(call: &Call<'_>, deadline: Instant) -> Ended {
    judge(call, deadline).unwrap_or_else(|e| Ended::Broken(format!("{e:#}")))
}

fn judge(call: &Call<'_>, deadline: Instant) -> Result<Ended> {
    let Some(branch) = Branch::of_worktree(call, deadline) else {
        return Ok(Ended::Passed(None));
    };
    let mut changed = branch.changes(&branch.fork_point()?, "HEAD")?;
    changed.retain(|change| is_judged(call, change));
    if changed.is_empty() {
        return Ok(Ended::Passed(None));
    }
    let mut formatter = Formatter {
        call,
        branch: &branch,
        settings: Settings::of(&branch)?,
        deadline,
        pinned: HashMap::new(),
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
    settings: Settings<'a>,
    deadline: Instant,
    pinned: HashMap<String, PathBuf>,
}

impl Formatter<'_> {
    fn is_newly_unformatted(&mut self, change: &Change) -> Result<bool> {
        let folder = Path::new(&change.path).parent().unwrap_or(Path::new(""));
        let command = Rustfmt {
            program: self.program_for(folder)?,
            edition: self.settings.edition_of(folder)?,
            config: self.settings.rustfmt_file_of(folder)?,
        };
        if self.is_formatted(&command, &change.after)? {
            return Ok(false);
        }
        let was_formatted = !change.before.is_regular()
            || self.is_formatted(&command, &change.before).unwrap_or(true);
        Ok(was_formatted)
    }

    fn program_for(&mut self, folder: &Path) -> Result<PathBuf> {
        let Some(toolchain) = self.settings.toolchain_of(folder)? else {
            return Ok(self.call.host.rustfmt.clone());
        };
        if let Some(program) = self.pinned.get(&toolchain) {
            return Ok(program.clone());
        }
        let program = self.rustfmt_of(&toolchain).with_context(|| {
            format!("the project pins the toolchain {toolchain}, and rustup gave no rustfmt of it")
        })?;
        self.pinned.insert(toolchain, program.clone());
        Ok(program)
    }

    fn rustfmt_of(&self, toolchain: &str) -> Result<PathBuf> {
        let mut rustup = Command::new(self.call.host.rustfmt.with_file_name("rustup"));
        rustup
            .args(["which", "--toolchain", toolchain, "rustfmt"])
            .envs([NO_INSTALL])
            .current_dir(self.branch.worktree());
        let worktree = self.branch.worktree();
        let rustup = self.call.host.sandboxed(worktree, rustup)?;
        let ran = command::feed(rustup.into(), Vec::new(), self.deadline, LONGEST_PATH)?;
        let status = ran.status.context("rustup reached the time limit")?;
        ensure!(status.success(), "{}", ran.errors.trim_end());
        let program = PathBuf::from(String::from_utf8(ran.output)?.trim_end());
        ensure!(program.is_absolute(), "rustup gave no path");
        Ok(program)
    }

    fn is_formatted(&self, rustfmt: &Rustfmt, file: &FileState) -> Result<bool> {
        let content = self.branch.content(file)?;
        let command = rustfmt.command(self.call, self.branch.worktree())?;
        let ran = command::feed(command, content.clone(), self.deadline, usize::MAX)?;
        let status = ran.status.context("rustfmt reached the time limit")?;
        ensure!(status.success(), "rustfmt ended with {status}");
        ensure!(ran.is_whole, "the output of rustfmt is not complete");
        Ok(ran.output == content)
    }
}

struct Rustfmt {
    program: PathBuf,
    config: PathBuf,
    edition: Option<String>,
}

impl Rustfmt {
    fn command(&self, call: &Call<'_>, worktree: &Path) -> Result<CheckCommand> {
        let mut command = Command::new(&self.program);
        command
            .args(["--emit", "stdout", "--config-path"])
            .arg(&self.config)
            .envs([NO_INSTALL])
            .current_dir(OUTSIDE_EACH_PROJECT);
        if let Some(edition) = &self.edition {
            command.args(["--edition", edition]);
        }
        if call.session.spec.harness == HarnessKind::Codex {
            return in_codex_sandbox(call, worktree, &command);
        }
        Ok(call.host.sandboxed(worktree, command)?.into())
    }
}

struct Settings<'a> {
    branch: &'a Branch,
    files: HashMap<PathBuf, FileState>,
    texts: HashMap<PathBuf, String>,
}

impl Settings<'_> {
    fn of(branch: &Branch) -> Result<Settings<'_>> {
        let [plain, toml] = TOOLCHAIN_FILES;
        let [hidden, visible] = RUSTFMT_FILES;
        let mut files = branch.committed_files(&[plain, toml, hidden, visible, MANIFEST])?;
        files.retain(|_, file| file.is_regular());
        Ok(Settings {
            branch,
            files,
            texts: HashMap::new(),
        })
    }

    fn text(&mut self, path: &Path) -> Result<Option<String>> {
        if let Some(text) = self.texts.get(path) {
            return Ok(Some(text.clone()));
        }
        let Some(file) = self.files.get(path) else {
            return Ok(None);
        };
        let text = String::from_utf8(self.branch.content(file)?)
            .with_context(|| format!("reading {}", quoted(path)))?;
        self.texts.insert(path.to_path_buf(), text.clone());
        Ok(Some(text))
    }

    fn toolchain_of(&mut self, folder: &Path) -> Result<Option<String>> {
        for dir in folder.ancestors() {
            for file in TOOLCHAIN_FILES.map(|name| dir.join(name)) {
                if let Some(text) = self.text(&file)? {
                    return channel_in(&text, &file).map(Some);
                }
            }
        }
        Ok(None)
    }

    fn rustfmt_file_of(&mut self, folder: &Path) -> Result<PathBuf> {
        for dir in folder.ancestors() {
            for file in RUSTFMT_FILES.map(|name| dir.join(name)) {
                let Some(committed) = self.text(&file)? else {
                    continue;
                };
                let on_the_disk = self.branch.worktree().join(&file);
                let text = fsx::read_regular_bounded(&on_the_disk);
                ensure!(
                    matches!(text, Ok(Some(text)) if text == committed),
                    "{} is not the file of the commit",
                    quoted(&file)
                );
                return Ok(on_the_disk);
            }
        }
        Ok(NO_RUSTFMT_FILE.into())
    }

    fn edition_of(&mut self, folder: &Path) -> Result<Option<String>> {
        let mut from_workspace = false;
        for dir in folder.ancestors() {
            let Some(text) = self.text(&dir.join(MANIFEST))? else {
                continue;
            };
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
}

fn channel_in(text: &str, file: &Path) -> Result<String> {
    if toml_value(text, "toolchain", "path").is_some() {
        bail!(
            "{} names a folder of the project as the toolchain, and horch starts no program from it",
            quoted(file)
        );
    }
    let channel = match toml_value(text, "toolchain", "channel") {
        Some(value) => unquoted(value),
        None => Some(text.trim()),
    };
    let channel = channel
        .filter(|channel| is_channel(channel))
        .with_context(|| format!("{} has no usable channel", quoted(file)))?;
    Ok(channel.to_string())
}

fn is_channel(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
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
