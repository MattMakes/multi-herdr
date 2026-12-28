use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::fsx;
use crate::roster::expand_home;

const FILE_TOOLS: [&str; 3] = ["Read", "Edit", "Write"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Closed,
    Read,
    Write,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaneSandbox {
    pub home: Option<PathBuf>,
    pub reads: Vec<PathBuf>,
    pub writes: Vec<PathBuf>,
    pub closed: Vec<PathBuf>,
    pub read_only: Vec<PathBuf>,
    pub domains: Vec<String>,
    pub loopback: bool,
    pub removed_env: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Recorded {
    Sandbox(PaneSandbox),
    Refused(String),
}

fn object<'a>(value: &'a Value, name: &str) -> Result<&'a Map<String, Value>> {
    value
        .as_object()
        .with_context(|| format!("{name} is not an object"))
}

fn texts(value: &Value, name: &str) -> Result<Vec<String>> {
    let list = value
        .as_array()
        .with_context(|| format!("{name} is not a list"))?;
    let text = |item: &Value| item.as_str().map(str::to_string);
    list.iter()
        .map(|item| text(item).with_context(|| format!("{name} has an entry that is not a text")))
        .collect()
}

fn unknown<T>(name: &str) -> Result<T> {
    bail!("horch has no form of the pane setting {name} for the check")
}

fn real(path: PathBuf) -> PathBuf {
    path.canonicalize().unwrap_or(path)
}

impl PaneSandbox {
    pub fn of(settings: &Value, workdir: &Path, home: Option<&Path>) -> Result<PaneSandbox> {
        let sandbox = settings.get("sandbox").context("the pane has no sandbox")?;
        let expand = &|path: &str| expand_home(path, home);
        let mut made = PaneSandbox {
            home: home.map(|home| real(home.to_path_buf())),
            ..PaneSandbox::default()
        };
        for (key, value) in object(sandbox, "sandbox")? {
            let name = format!("sandbox.{key}");
            match (key.as_str(), value) {
                ("enabled" | "failIfUnavailable", Value::Bool(true)) => {}
                ("allowUnsandboxedCommands", Value::Bool(false)) => {}
                ("filesystem", value) => made.take_filesystem(value, expand)?,
                ("network", value) => made.take_network(value)?,
                ("credentials", value) => made.take_credentials(value)?,
                _ => return unknown(&name),
            }
        }
        made.writes.push(real(workdir.to_path_buf()));
        made.require_a_form()?;
        Ok(made)
    }

    fn take_filesystem(&mut self, value: &Value, expand: &dyn Fn(&str) -> PathBuf) -> Result<()> {
        for (key, value) in object(value, "sandbox.filesystem")? {
            let name = format!("sandbox.filesystem.{key}");
            let list = match key.as_str() {
                "allowRead" => &mut self.reads,
                "allowWrite" => &mut self.writes,
                "denyRead" => &mut self.closed,
                "denyWrite" => &mut self.read_only,
                _ => return unknown(&name),
            };
            for path in texts(value, &name)? {
                list.push(real(plain_path(&path, expand)?));
            }
        }
        Ok(())
    }

    fn take_network(&mut self, value: &Value) -> Result<()> {
        for (key, value) in object(value, "sandbox.network")? {
            let name = format!("sandbox.network.{key}");
            match (key.as_str(), value) {
                ("strictAllowlist", Value::Bool(true)) => {}
                ("allowUnixSockets", _) => {}
                ("allowLocalBinding", Value::Bool(open)) => self.loopback = *open,
                ("allowedDomains", value) => self.domains = texts(value, &name)?,
                _ => return unknown(&name),
            }
        }
        if let Some(domain) = self.domains.iter().find(|domain| domain.contains('*')) {
            return unknown(&format!("sandbox.network.allowedDomains {domain:?}"));
        }
        Ok(())
    }

    fn take_credentials(&mut self, value: &Value) -> Result<()> {
        for (key, value) in object(value, "sandbox.credentials")? {
            let name = format!("sandbox.credentials.{key}");
            if key != "envVars" {
                return unknown(&name);
            }
            for entry in value.as_array().context("envVars is not a list")? {
                let entry = object(entry, &name)?;
                let known = entry
                    .keys()
                    .all(|key| matches!(key.as_str(), "name" | "mode"));
                let denied = entry.get("mode").and_then(Value::as_str) == Some("deny");
                let variable = entry.get("name").and_then(Value::as_str);
                match variable.filter(|_| known && denied) {
                    Some(variable) => self.removed_env.push(variable.to_string()),
                    None => return unknown(&name),
                }
            }
        }
        Ok(())
    }

    fn require_a_form(&self) -> Result<()> {
        for path in &self.writes {
            let opened = |closed: &PathBuf| {
                let between = |read: &PathBuf| path.starts_with(read) && read.starts_with(closed);
                self.reads.iter().any(between)
            };
            let is_closed = |closed: &&PathBuf| path.starts_with(closed) && !opened(closed);
            if let Some(closed) = self.closed.iter().find(is_closed) {
                return unknown(&format!(
                    "allowWrite {} in the closed folder {}",
                    path.display(),
                    closed.display()
                ));
            }
        }
        Ok(())
    }

    pub fn require_no_operator_deny(settings: &Value, source: &str) -> Result<()> {
        if settings.get("sandbox").is_some() {
            return unknown(&format!("sandbox in {source}"));
        }
        let rules = settings.pointer("/permissions/deny");
        for rule in rules.map_or(Ok(Vec::new()), |rules| texts(rules, "permissions.deny"))? {
            let tool = rule.split('(').next().unwrap_or_default().trim();
            if FILE_TOOLS.contains(&tool) {
                return unknown(&format!("permissions.deny {rule:?} in {source}"));
            }
        }
        Ok(())
    }

    pub fn rules(&self) -> BTreeMap<PathBuf, Access> {
        let mut rules: BTreeMap<PathBuf, Access> = BTreeMap::new();
        let read_only = |path: &Path| self.read_only.iter().any(|dir| path.starts_with(dir));
        for path in &self.reads {
            rules.insert(path.clone(), Access::Read);
        }
        for path in &self.writes {
            let access = match read_only(path) {
                true => Access::Read,
                false => Access::Write,
            };
            rules.insert(path.clone(), access);
        }
        for path in &self.closed {
            if !self.reads.contains(path) {
                rules.insert(path.clone(), Access::Closed);
            }
        }
        if let Some(home) = &self.home {
            rules.entry(home.clone()).or_insert(Access::Closed);
        }
        for path in &self.read_only {
            if access_of(&rules, path) == Access::Write {
                rules.insert(path.clone(), Access::Read);
            }
        }
        rules
    }
}

pub fn access_of(rules: &BTreeMap<PathBuf, Access>, path: &Path) -> Access {
    let nearest = path.ancestors().find_map(|dir| rules.get(dir));
    nearest.copied().unwrap_or(Access::Closed)
}

fn without_single_classes(path: &str) -> String {
    let mut plain = String::new();
    let mut rest = path;
    while let Some(at) = rest.find('[') {
        plain.push_str(&rest[..at]);
        let mut class = rest[at + 1..].chars();
        match (class.next(), class.next()) {
            (Some(only), Some(']')) => plain.push(only),
            _ => return format!("{plain}{}", &rest[at..]),
        }
        rest = class.as_str();
    }
    plain + rest
}

fn plain_path(path: &str, expand: &dyn Fn(&str) -> PathBuf) -> Result<PathBuf> {
    let path = &without_single_classes(path);
    let full = expand(path);
    let has_pattern = path.contains(['*', '?', '[']);
    if has_pattern || !full.is_absolute() {
        return unknown(&format!("path {path:?}"));
    }
    Ok(full)
}

fn record_path(socket: &Path) -> PathBuf {
    socket.with_extension("sandbox.json")
}

pub fn record(socket: &Path, made: Result<PaneSandbox>) -> Result<()> {
    let recorded = match made {
        Ok(sandbox) => Recorded::Sandbox(sandbox),
        Err(why) => Recorded::Refused(format!("{why:#}")),
    };
    let folder = socket.parent().context("the socket has no folder")?;
    fsx::ensure_private_dir(folder)?;
    let text = serde_json::to_vec_pretty(&recorded)?;
    fsx::write_atomic(&record_path(socket), &text, fsx::PRIVATE_FILE)?;
    Ok(())
}

pub fn recorded(socket: &Path) -> Result<PaneSandbox> {
    let path = record_path(socket);
    let reading = || format!("reading {}", path.display());
    let text = std::fs::read_to_string(&path).with_context(reading)?;
    match serde_json::from_str(&text).with_context(reading)? {
        Recorded::Sandbox(sandbox) => Ok(sandbox),
        Recorded::Refused(why) => bail!(why),
    }
}

#[cfg(test)]
mod tests;
