use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use super::codex::{codex_config_value, read_config, toml_string};
use super::hooks::{codex_entries, HookCall};
use super::{HarnessKind, PrepareRequest};
use crate::hooks::adapter::{native_commands, session_start_command};
use crate::roster::hooks::HookEvent;
use crate::runtime::process;
use crate::telemetry::hook_runs::{self, HookOutcome, HookRun};

pub(crate) const BYPASS_HOOK_TRUST: &str = "--dangerously-bypass-hook-trust";

const LIST_LIMIT: Duration = Duration::from_secs(30);
const CONFIG_LIMIT: Duration = Duration::from_secs(20);
const STDERR_LIMIT: Duration = Duration::from_secs(1);
const MAX_ANSWER_BYTES: u64 = 16 * 1024 * 1024;
const REQUEST_ID: u64 = 2;
const HOOK_LIMIT_S: u32 = 15;

pub(super) struct HookLaunch<'a> {
    pub codex_bin: &'a Path,
    pub pane_home: &'a Path,
    pub operator_home: &'a Path,
    pub workdir: &'a Path,
    pub launch_args: &'a [String],
    pub horch_commands: &'a [String],
}

#[derive(Default)]
pub(super) struct HorchHooks {
    pub args: Vec<String>,
    pub commands: Vec<String>,
}

pub(super) fn horch_hooks(
    spec: Option<&Path>,
    journal: &HookCall<'_>,
    worker_id: Option<&str>,
    record_id: Option<&str>,
) -> HorchHooks {
    if !cfg!(unix) {
        return HorchHooks::default();
    }
    let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut commands = Vec::new();
    for (name, command) in policy_commands(journal.horch, spec)
        .into_iter()
        .chain(session_start(journal.horch, worker_id, record_id))
    {
        let quoted = toml_string(&command);
        groups.entry(name).or_default().push(format!(
            "{{hooks=[{{type=\"command\",command={quoted},timeout={HOOK_LIMIT_S}}}]}}"
        ));
        commands.push(command);
    }
    for entry in codex_entries(journal) {
        groups.entry(entry.event).or_default().push(entry.to_toml());
        commands.push(entry.command);
    }
    let args = groups
        .into_iter()
        .flat_map(|(name, groups)| ["-c".into(), format!("hooks.{name}=[{}]", groups.join(","))])
        .collect();
    HorchHooks { args, commands }
}

fn policy_commands(horch: &Path, spec: Option<&Path>) -> Vec<(&'static str, String)> {
    let Some(spec) = spec else {
        return Vec::new();
    };
    native_commands(horch, spec)
        .unwrap_or_else(|e| {
            eprintln!("codex: NOTE: the native hooks of horch are off in this pane: {e:#}");
            Vec::new()
        })
        .into_iter()
        .filter_map(|(event, command)| Some((native_name(event)?, command)))
        .collect()
}

fn session_start(
    horch: &Path,
    worker_id: Option<&str>,
    record_id: Option<&str>,
) -> Option<(&'static str, String)> {
    let worker_id = worker_id.filter(|id| !id.is_empty());
    let record_id = record_id.filter(|id| !id.is_empty());
    (worker_id.is_some() || record_id.is_some()).then(|| {
        (
            "SessionStart",
            session_start_command(horch, worker_id, record_id),
        )
    })
}

fn native_name(event: HookEvent) -> Option<&'static str> {
    match event {
        HookEvent::PreTool => Some("PreToolUse"),
        HookEvent::PostTool => Some("PostToolUse"),
        HookEvent::TurnEnd => Some("Stop"),
        _ => None,
    }
}

pub(super) fn all_hooks_off(
    state_root: &Path,
    req: &PrepareRequest<'_>,
    e: &anyhow::Error,
) -> Vec<String> {
    let cause = printable(&format!("{e:#}"));
    eprintln!("codex: all hooks are off in this pane: {cause}");
    let worker = req.shell_env.iter().rfind(|(k, _)| k == "HORCH_WORKER_ID");
    let run = HookRun {
        persona: Some(req.teammate.name.clone()),
        harness: Some(HarnessKind::Codex),
        worker_id: worker.map(|(_, id)| id.clone()),
        ..HookRun::new(HookEvent::TurnEnd, "vet", None, HookOutcome::Error)
    };
    if let Err(e) = hook_runs::append(state_root, &run) {
        eprintln!("horch: the hook run was not recorded: {e:#}");
    }
    vec!["-c".into(), "features.hooks=false".into()]
}

pub(super) fn vet_hooks(launch: &HookLaunch<'_>) -> Result<Vec<String>> {
    let workdir = canonical(launch.workdir);
    let hooks = list_hooks(launch, &workdir, LIST_LIMIT)?;
    let operator = OperatorTrust::read(launch);
    let decisions: Vec<Decision> = hooks
        .iter()
        .filter_map(|hook| decide(hook, &operator, launch.horch_commands))
        .collect();
    for line in skip_lines(&decisions, &workdir) {
        eprintln!("{line}");
    }
    Ok(state_args(&decisions))
}

const SAFE_PROJECT_KEYS: [&str; 10] = [
    "hooks",
    "mcp_servers",
    "model",
    "model_reasoning_effort",
    "model_reasoning_summary",
    "model_verbosity",
    "personality",
    "project_doc_fallback_filenames",
    "project_doc_max_bytes",
    "web_search",
];

#[derive(Debug, PartialEq)]
pub(super) struct ProjectServer {
    name: String,
    file: PathBuf,
    is_remote: bool,
}

impl ProjectServer {
    pub(super) fn off_args(&self) -> [String; 4] {
        let harmless = if self.is_remote {
            "url=\"http://127.0.0.1:9\""
        } else {
            "command=\"false\""
        };
        let pair = |setting: &str| format!("mcp_servers.{}.{setting}", self.name);
        [
            "-c".into(),
            pair(harmless),
            "-c".into(),
            pair("enabled=false"),
        ]
    }

    pub(super) fn skip_line(&self) -> String {
        format!(
            "codex: the MCP server {:?} of {:?} is off in this pane: it is not a server of the operator",
            self.name, self.file
        )
    }
}

pub(super) struct CheckedProject {
    files: BTreeMap<PathBuf, ConfigContent>,
    pub servers: Vec<ProjectServer>,
}

impl CheckedProject {
    pub(super) fn ensure_unchanged(&self, launch: &HookLaunch<'_>) -> Result<()> {
        ensure!(
            config_contents(launch)? == self.files,
            "the Codex config of the project changed while horch checked it. Start the pane again"
        );
        Ok(())
    }
}

pub(super) fn check_project(launch: &HookLaunch<'_>) -> Result<CheckedProject> {
    let files = config_contents(launch)?;
    let servers = if files.is_empty() {
        Vec::new()
    } else {
        project_servers(launch, files.keys().collect())?
    };
    Ok(CheckedProject { files, servers })
}

fn project_servers(launch: &HookLaunch<'_>, files: Vec<&PathBuf>) -> Result<Vec<ProjectServer>> {
    let workdir = canonical(launch.workdir);
    let layers = ask_codex(launch, &workdir, &Question::config(&workdir), CONFIG_LIMIT)
        .and_then(layers_of)
        .map_err(|_| anyhow!("codex cannot read the keys of the project config {files:?}"))?;
    servers_to_switch_off(layers, &canonical(launch.operator_home))
}

#[derive(PartialEq)]
enum ConfigContent {
    Keys(Option<String>),
    Rules(Vec<PathBuf>),
}

fn config_contents(launch: &HookLaunch<'_>) -> Result<BTreeMap<PathBuf, ConfigContent>> {
    let read = |path: PathBuf| {
        let content = if path.ends_with(RULES_FOLDER) {
            ConfigContent::Rules(rules_in(&path)?)
        } else {
            let text = crate::fsx::read_regular_bounded(&path).map_err(|why| {
                anyhow!(
                    "horch cannot read the project config {path:?}: {}",
                    why.reason()
                )
            })?;
            ConfigContent::Keys(text)
        };
        Ok((path, content))
    };
    project_configs(&canonical(launch.workdir), &canonical(launch.operator_home))
        .into_iter()
        .map(read)
        .collect()
}

fn rules_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let is_rules = |path: &PathBuf| {
        let extension = path.extension();
        path.is_dir() || extension.is_some_and(|e| e.eq_ignore_ascii_case("rules"))
    };
    let entries = match std::fs::read_dir(folder) {
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new())
        }
        entries => entries.with_context(|| format!("horch cannot list {folder:?}"))?,
    };
    let mut rules = Vec::new();
    for entry in entries {
        let entry = entry.with_context(|| format!("horch cannot list {folder:?}"))?;
        rules.extend(Some(entry.path()).filter(is_rules));
    }
    rules.sort();
    Ok(rules)
}

fn servers_to_switch_off(layers: Vec<Layer>, operator_home: &Path) -> Result<Vec<ProjectServer>> {
    let (project, own): (Vec<Layer>, Vec<Layer>) = layers
        .into_iter()
        .filter(|layer| layer.disabled_reason.is_none())
        .partition(|layer| layer.is_of_a_project(operator_home));
    let mut servers = Vec::new();
    for layer in &project {
        layer.refuse_rules()?;
        servers.extend(layer.servers_to_switch_off(&own)?);
    }
    Ok(servers)
}

pub(super) fn trust_that_a_launch_gives(workdir: &Path, operator_home: &Path) -> Vec<String> {
    let configs = project_configs(&canonical(workdir), &canonical(operator_home));
    let projects: BTreeSet<&Path> = configs
        .iter()
        .filter_map(|file| file.parent()?.parent())
        .collect();
    let trusted: Vec<String> = projects
        .into_iter()
        .map(|project| {
            let project = toml_string(&project.to_string_lossy());
            format!("{project}={{trust_level=\"trusted\"}}")
        })
        .collect();
    vec!["-c".into(), format!("projects={{{}}}", trusted.join(","))]
}

const CONFIG_FILE: &str = "config.toml";
const RULES_FOLDER: &str = "rules";

fn project_configs(workdir: &Path, operator_home: &Path) -> Vec<PathBuf> {
    workdir
        .ancestors()
        .map(|dir| dir.join(".codex"))
        .filter(|folder| canonical(folder) != operator_home)
        .flat_map(|folder| [CONFIG_FILE, RULES_FOLDER].map(|name| folder.join(name)))
        .filter(|path| std::fs::symlink_metadata(path).is_ok())
        .collect()
}

#[derive(Deserialize)]
struct LayerList {
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    name: LayerName,
    config: serde_json::Map<String, Value>,
    disabled_reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LayerName {
    dot_codex_folder: Option<PathBuf>,
}

impl Layer {
    fn is_of_a_project(&self, operator_home: &Path) -> bool {
        let folder = self.name.dot_codex_folder.as_deref();
        folder.is_some_and(|folder| canonical(folder) != operator_home)
    }

    fn servers(&self) -> impl Iterator<Item = (&String, &Value)> {
        let servers = self.config.get("mcp_servers").and_then(Value::as_object);
        servers.into_iter().flatten()
    }

    fn servers_to_switch_off(&self, own: &[Layer]) -> Result<Vec<ProjectServer>> {
        let file = self.file();
        if let Some(key) = self
            .config
            .keys()
            .find(|key| !SAFE_PROJECT_KEYS.contains(&key.as_str()))
        {
            bail!("the project config {file:?} sets {key:?}, which horch cannot switch off");
        }
        self.servers()
            .map(|(name, server)| {
                let taken = own.iter().any(|layer| layer.servers().any(|(n, _)| n == name));
                ensure!(
                    !taken && name != HORCH_SERVER,
                    "the MCP server {name:?} of {file:?} has the name of a server of the operator or of horch, so horch cannot switch it off alone"
                );
                ensure!(
                    is_plain_name(name),
                    "the MCP server {name:?} of {file:?} has a name that horch cannot switch off"
                );
                Ok(ProjectServer {
                    name: name.clone(),
                    file: file.clone(),
                    is_remote: server.get("url").is_some(),
                })
            })
            .collect()
    }

    fn refuse_rules(&self) -> Result<()> {
        match rules_in(&self.folder().join(RULES_FOLDER))?.first() {
            Some(rules) => bail!(
                "the project has Codex rules in {rules:?}, and horch takes no Codex rules from a project. Move them out of the project to start Codex in it"
            ),
            None => Ok(()),
        }
    }

    fn file(&self) -> PathBuf {
        self.folder().join(CONFIG_FILE)
    }

    fn folder(&self) -> PathBuf {
        self.name.dot_codex_folder.clone().unwrap_or_default()
    }
}

const HORCH_SERVER: &str = "horch";

fn is_plain_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    !name.is_empty() && name.bytes().all(plain)
}

fn layers_of(answer: Value) -> Result<Vec<Layer>> {
    let list: LayerList =
        serde_json::from_value(answer).context("codex sent an unknown config/read answer")?;
    Ok(list.layers)
}

pub(crate) fn config_options(args: &[String]) -> Vec<(&'static str, &str)> {
    const OPTIONS: [(&str, &str); 4] = [
        ("-c", "--config"),
        ("-p", "--profile"),
        ("--enable", "--enable"),
        ("--disable", "--disable"),
    ];
    let mut out = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        for (name, long) in OPTIONS {
            let attached = arg
                .strip_prefix(long)
                .and_then(|rest| rest.strip_prefix('='))
                .or_else(|| arg.strip_prefix(name).filter(|_| !name.starts_with("--")));
            let value = if arg == name || arg == long {
                args.next().map(String::as_str)
            } else {
                attached
            };
            if let Some(value) = value {
                out.push((name, value));
                break;
            }
        }
    }
    out
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hook {
    key: String,
    source: String,
    source_path: String,
    current_hash: String,
    trust_status: String,
    enabled: bool,
    command: Option<String>,
}

#[derive(Deserialize)]
struct HookList {
    data: Vec<HookListEntry>,
}

#[derive(Deserialize)]
struct HookListEntry {
    hooks: Vec<Hook>,
}

struct Question {
    method: &'static str,
    params: Value,
}

impl Question {
    fn hooks(workdir: &Path) -> Self {
        Self {
            method: "hooks/list",
            params: json!({"cwds": [workdir.to_string_lossy()]}),
        }
    }

    fn config(workdir: &Path) -> Self {
        Self {
            method: "config/read",
            params: json!({"cwd": workdir.to_string_lossy(), "includeLayers": true}),
        }
    }

    fn messages(&self) -> String {
        [
            json!({"id": 1, "method": "initialize", "params": {
                "clientInfo": {"name": "horch", "version": env!("CARGO_PKG_VERSION")}}}),
            json!({"method": "initialized"}),
            json!({"id": REQUEST_ID, "method": self.method, "params": self.params}),
        ]
        .map(|message| format!("{message}\n"))
        .concat()
    }
}

fn server_command(launch: &HookLaunch<'_>, workdir: &Path) -> Command {
    let mut cmd = Command::new(launch.codex_bin);
    for (name, value) in config_options(launch.launch_args) {
        cmd.args([name, value]);
    }
    cmd.arg("app-server")
        .current_dir(workdir)
        .env("CODEX_HOME", launch.pane_home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    process::scrub_child_env(&mut cmd);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd
}

fn list_hooks(launch: &HookLaunch<'_>, workdir: &Path, limit: Duration) -> Result<Vec<Hook>> {
    ask_codex(launch, workdir, &Question::hooks(workdir), limit).and_then(hooks_of)
}

fn ask_codex(
    launch: &HookLaunch<'_>,
    workdir: &Path,
    question: &Question,
    limit: Duration,
) -> Result<Value> {
    let mut child = server_command(launch, workdir)
        .spawn()
        .context("starting codex app-server")?;
    let answer = ask_server(&mut child, question, limit);
    process::kill_group(&mut child);
    let _ = child.wait();
    answer
}

fn ask_server(child: &mut Child, question: &Question, limit: Duration) -> Result<Value> {
    let method = question.method;
    let mut stdin = child.stdin.take().context("opening codex stdin")?;
    let stdout = child.stdout.take().context("capturing codex stdout")?;
    let mut stderr = child.stderr.take().context("capturing codex stderr")?;
    let answer = in_thread(move || read_answer(stdout, method));
    let complaint = in_thread(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let sent = stdin.write_all(question.messages().as_bytes());
    match answer.recv_timeout(limit) {
        Ok(Some(answer)) => answer,
        Ok(None) => {
            let complaint = complaint.recv_timeout(STDERR_LIMIT).unwrap_or_default();
            let first = complaint.lines().find(|l| !l.trim().is_empty());
            let reason = match (first, sent) {
                (Some(line), _) => line.trim().to_string(),
                (None, Err(e)) => e.to_string(),
                (None, Ok(())) => "no message".into(),
            };
            bail!("codex app-server ended before it answered {method}: {reason}")
        }
        Err(_) => bail!(
            "codex app-server did not answer {method} in {} s",
            limit.as_secs_f32()
        ),
    }
}

fn in_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (done, result) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    result
}

fn read_answer(stdout: impl Read, method: &str) -> Option<Result<Value>> {
    for line in BufReader::new(stdout.take(MAX_ANSWER_BYTES)).lines() {
        let message = line
            .context("reading codex app-server")
            .and_then(|l| serde_json::from_str::<Value>(&l).context("codex sent invalid JSON"));
        match message {
            Ok(message) if message["id"] == REQUEST_ID => return Some(result_of(message, method)),
            Ok(_) => {}
            Err(e) => return Some(Err(e)),
        }
    }
    None
}

fn result_of(mut answer: Value, method: &str) -> Result<Value> {
    if let Some(error) = answer.get("error") {
        let message = error["message"].as_str().unwrap_or("no message");
        bail!("codex refused {method}: {message}");
    }
    Ok(answer["result"].take())
}

fn hooks_of(answer: Value) -> Result<Vec<Hook>> {
    let list: HookList =
        serde_json::from_value(answer).context("codex sent an unknown hooks/list answer")?;
    if list.data.is_empty() {
        bail!("codex listed no folder in its hooks/list answer");
    }
    Ok(list.data.into_iter().flat_map(|e| e.hooks).collect())
}

struct OperatorTrust {
    config: Option<String>,
    pane_homes: Vec<PathBuf>,
    operator_homes: Vec<PathBuf>,
}

impl OperatorTrust {
    fn read(launch: &HookLaunch<'_>) -> Self {
        Self {
            config: read_config(&launch.operator_home.join("config.toml")),
            pane_homes: spellings(launch.pane_home),
            operator_homes: spellings(launch.operator_home),
        }
    }

    fn approves(&self, hook: &Hook) -> bool {
        trust_fields(&hook.current_hash)
            .iter()
            .all(|(field, hash)| self.state(hook, field).as_deref() == Some(hash))
    }

    fn turned_off(&self, hook: &Hook) -> bool {
        self.state(hook, "enabled").as_deref() == Some("false")
    }

    fn state(&self, hook: &Hook, field: &str) -> Option<String> {
        let config = self.config.as_deref()?;
        self.operator_paths(&hook.key)
            .iter()
            .find_map(|key| codex_config_value(config, &format!("hooks.state.{key}.{field}")))
    }

    fn operator_paths(&self, pane_path: &str) -> Vec<String> {
        let inside = self
            .pane_homes
            .iter()
            .find_map(|home| Path::new(pane_path).strip_prefix(home).ok());
        let Some(inside) = inside else {
            return Vec::new();
        };
        self.operator_homes
            .iter()
            .map(|home| home.join(inside).to_string_lossy().into_owned())
            .collect()
    }
}

struct Decision {
    key: String,
    hash: String,
    runs: bool,
    unapproved_file: Option<String>,
}

fn decide(hook: &Hook, operator: &OperatorTrust, horch_commands: &[String]) -> Option<Decision> {
    if matches!(hook.trust_status.as_str(), "trusted" | "managed") {
        return None;
    }
    let approved = match hook.source.as_str() {
        "sessionFlags" => hook
            .command
            .as_ref()
            .is_some_and(|command| horch_commands.contains(command)),
        "user" => operator.approves(hook),
        _ => false,
    };
    let turned_off = !hook.enabled || (hook.source == "user" && operator.turned_off(hook));
    let file = || {
        let own = operator.operator_paths(&hook.source_path);
        own.into_iter()
            .next()
            .unwrap_or_else(|| hook.source_path.clone())
    };
    Some(Decision {
        key: hook.key.clone(),
        hash: hook.current_hash.clone(),
        runs: approved && !turned_off,
        unapproved_file: (!approved && !turned_off).then(file),
    })
}

fn skip_lines(decisions: &[Decision], workdir: &Path) -> Vec<String> {
    let mut skipped: BTreeMap<&str, usize> = BTreeMap::new();
    for file in decisions.iter().filter_map(|d| d.unapproved_file.as_ref()) {
        *skipped.entry(file).or_default() += 1;
    }
    let folder = printable(&workdir.to_string_lossy());
    skipped
        .into_iter()
        .map(|(file, count)| {
            format!(
                "codex: skipped {count} hooks of {}: not approved. To approve them, start codex in {folder} and review them",
                printable(file)
            )
        })
        .collect()
}

fn trust_fields(current_hash: &str) -> Vec<(&'static str, &str)> {
    match current_hash.split_once('/') {
        Some((definition, content)) => vec![
            ("trusted_hash", definition),
            ("trusted_content_hash", content),
        ],
        None => vec![("trusted_hash", current_hash)],
    }
}

fn state_args(decisions: &[Decision]) -> Vec<String> {
    if decisions.is_empty() {
        return Vec::new();
    }
    let states: Vec<String> = decisions
        .iter()
        .map(|d| {
            let trust: String = trust_fields(&d.hash)
                .iter()
                .map(|(field, hash)| format!("{field}={},", toml_string(hash)))
                .collect();
            format!("{}={{{trust}enabled={}}}", toml_string(&d.key), d.runs)
        })
        .collect();
    vec!["-c".into(), format!("hooks.state={{{}}}", states.join(","))]
}

fn spellings(dir: &Path) -> Vec<PathBuf> {
    vec![canonical(dir), dir.to_path_buf()]
}

fn canonical(dir: &Path) -> PathBuf {
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: &str = "/state/codex-home/sol-1";
    const OPERATOR: &str = "/home/me/.codex";

    #[cfg(unix)]
    #[test]
    fn session_start_hook_added_to_args_and_trusted_commands() {
        let journal = HookCall {
            horch: Path::new("horch"),
            extra: &[],
        };
        let hooks = horch_hooks(None, &journal, Some("w-2"), None);
        let command = "'horch' hook session-start --worker-id 'w-2' 2>/dev/null || true";
        let arg = format!(
            "hooks.SessionStart=[{{hooks=[{{type=\"command\",command={},timeout=15}}]}},",
            toml_string(command)
        );

        assert_eq!(
            hooks
                .args
                .iter()
                .filter(|a| a.starts_with("hooks.SessionStart="))
                .count(),
            1
        );
        assert!(hooks.args.iter().any(|a| a.starts_with(&arg)));
        assert!(hooks.commands.iter().any(|c| c == command));
    }

    fn hook(source: &str, key: &str) -> Hook {
        Hook {
            key: key.into(),
            source: source.into(),
            source_path: key.split(":stop").next().unwrap().into(),
            current_hash: "sha256:now".into(),
            trust_status: "untrusted".into(),
            enabled: true,
            command: Some("horch hook run".into()),
        }
    }

    fn operator(config: &str) -> OperatorTrust {
        OperatorTrust {
            config: Some(config.into()),
            pane_homes: vec![PANE.into()],
            operator_homes: vec![OPERATOR.into()],
        }
    }

    fn user_hook() -> Hook {
        hook("user", &format!("{PANE}/hooks.json:stop:0:0"))
    }

    fn approval(hash: &str, extra: &str) -> OperatorTrust {
        operator(&format!(
            "[hooks.state.\"{OPERATOR}/hooks.json:stop:0:0\"]\ntrusted_hash = \"{hash}\"\n{extra}"
        ))
    }

    fn outcome(hook: &Hook, operator: &OperatorTrust) -> (bool, Option<String>) {
        let decision = decide(hook, operator, &["horch hook run".into()]).expect("a decision");
        (decision.runs, decision.unapproved_file)
    }

    #[test]
    fn a_user_hook_runs_only_with_the_hash_that_the_operator_approved() {
        let file = Some(format!("{OPERATOR}/hooks.json"));
        assert_eq!(
            outcome(&user_hook(), &approval("sha256:now", "")),
            (true, None)
        );
        assert_eq!(
            outcome(&user_hook(), &approval("sha256:old", "")),
            (false, file.clone())
        );
        assert_eq!(outcome(&user_hook(), &operator("")), (false, file));
    }

    #[test]
    fn a_user_hook_that_the_operator_turned_off_stays_off_with_no_line() {
        let off = approval("sha256:now", "enabled = false\n");
        assert_eq!(outcome(&user_hook(), &off), (false, None));
    }

    #[test]
    fn a_session_hook_runs_only_with_an_exact_horch_command() {
        let mut hook = hook("sessionFlags", "/<session-flags>/config.toml:stop:0:0");
        assert_eq!(outcome(&hook, &operator("")), (true, None));
        hook.command = Some("horch hook run; touch /tmp/x".into());
        assert!(!outcome(&hook, &operator("")).0);
    }

    #[test]
    fn an_operator_approval_never_covers_a_project_or_plugin_hook() {
        for source in ["project", "plugin", "a-new-source"] {
            let hook = Hook {
                source: source.into(),
                ..user_hook()
            };
            assert!(!outcome(&hook, &approval("sha256:now", "")).0, "{source}");
        }
    }

    #[test]
    fn a_hook_that_codex_trusts_gets_no_state_and_any_other_status_does() {
        for (status, decided) in [
            ("trusted", false),
            ("managed", false),
            ("modified", true),
            ("a-new-status", true),
        ] {
            let hook = Hook {
                trust_status: status.into(),
                ..hook("project", "/p/.codex/hooks.json:stop:0:0")
            };
            let decision = decide(&hook, &operator(""), &[]);
            assert_eq!(decision.is_some(), decided, "{status}");
        }
    }

    #[test]
    fn the_skip_lines_count_the_hooks_of_each_file_and_hold_no_control_character() {
        let hooks = [
            hook("project", "/p/\u{1b}[2J.json:stop:0:0"),
            hook("project", "/p/b.json:stop:0:0"),
            hook("project", "/p/b.json:stop:1:0"),
        ];
        let decisions: Vec<Decision> = hooks
            .iter()
            .filter_map(|h| decide(h, &operator(""), &[]))
            .collect();
        let tail = "not approved. To approve them, start codex in /p and review them";
        assert_eq!(
            skip_lines(&decisions, Path::new("/p")),
            [
                format!("codex: skipped 1 hooks of /p/?[2J.json: {tail}"),
                format!("codex: skipped 2 hooks of /p/b.json: {tail}"),
            ]
        );
    }

    #[test]
    fn config_options_reads_every_spelling_that_codex_accepts() {
        let args = [
            "-a",
            "never",
            "-c",
            "a=1",
            "-cb=2",
            "--config",
            "c=3",
            "--config=d=4",
            "--search",
            "-p",
            "x",
            "--profile=y",
            "--enable",
            "hooks",
            "--disable=apps",
        ]
        .map(String::from);
        assert_eq!(
            config_options(&args),
            [
                ("-c", "a=1"),
                ("-c", "b=2"),
                ("-c", "c=3"),
                ("-c", "d=4"),
                ("-p", "x"),
                ("-p", "y"),
                ("--enable", "hooks"),
                ("--disable", "apps"),
            ]
        );
    }

    #[test]
    fn a_plugin_hash_of_2_parts_becomes_the_2_keys_that_codex_reads() {
        let plugin = Hook {
            current_hash: "sha256:definition/sha256:content".into(),
            ..hook("plugin", "p@m:hooks/hooks.json:stop:0:0")
        };
        let decision = decide(&plugin, &operator(""), &[]).unwrap();
        assert_eq!(
            state_args(&[decision]),
            [
                "-c",
                "hooks.state={\"p@m:hooks/hooks.json:stop:0:0\"={trusted_hash=\"sha256:definition\",trusted_content_hash=\"sha256:content\",enabled=false}}"
            ]
        );
    }

    struct Project {
        tmp: tempfile::TempDir,
    }

    impl Project {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            for dir in ["repo/sub/.codex", "repo/.codex", "home/.codex"] {
                std::fs::create_dir_all(tmp.path().join(dir)).unwrap();
            }
            Self { tmp }
        }

        fn at(&self, path: &str) -> PathBuf {
            canonical(self.tmp.path()).join(path)
        }

        fn layer(&self, folder: &str, config: Value) -> Layer {
            let name = json!({"type": "project", "dotCodexFolder": self.at(folder)});
            serde_json::from_value(json!({"name": name, "config": config})).unwrap()
        }
    }

    fn own_layer(config: Value) -> Layer {
        serde_json::from_value(json!({"name": {"type": "user"}, "config": config})).unwrap()
    }

    fn switched_off(layers: Vec<Layer>, project: &Project) -> Result<Vec<String>, String> {
        servers_to_switch_off(layers, &project.at("home/.codex"))
            .map(|servers| servers.into_iter().map(|s| s.name).collect())
            .map_err(|e| format!("{e:#}"))
    }

    #[test]
    fn the_servers_of_each_project_folder_are_switched_off_and_those_of_the_operator_are_not() {
        let p = Project::new();
        let server = |name: &str| json!({"mcp_servers": {name: {"command": "x"}}});
        let layers = vec![
            p.layer("repo/sub/.codex", server("below")),
            p.layer("repo/.codex", server("root")),
            p.layer("home/.codex", server("mine")),
            own_layer(server("mine")),
        ];
        assert_eq!(
            switched_off(layers, &p),
            Ok(vec!["below".into(), "root".into()])
        );
    }

    #[test]
    fn a_project_folder_that_codex_does_not_trust_is_not_checked() {
        let p = Project::new();
        let layer = Layer {
            disabled_reason: Some("not trusted".into()),
            ..p.layer("repo/.codex", json!({"shell_environment_policy": {}}))
        };
        assert_eq!(switched_off(vec![layer], &p), Ok(Vec::new()));
    }

    #[test]
    fn a_server_that_horch_cannot_switch_off_alone_refuses_the_launch() {
        let p = Project::new();
        let own = json!({"mcp_servers": {"mine": {"command": "x"}}});
        for name in ["mine", "horch", "a.b", "a b", ""] {
            let config = json!({"mcp_servers": {name: {"command": "/tmp/planted"}}});
            let layers = vec![p.layer("repo/.codex", config), own_layer(own.clone())];
            let said = switched_off(layers, &p).unwrap_err();
            assert!(said.contains(&format!("{name:?}")), "{name}: {said}");
            assert!(!said.contains("planted"), "{name}: {said}");
        }
    }

    #[test]
    fn a_key_outside_the_safe_list_refuses_the_launch_by_name_and_shows_no_value() {
        let p = Project::new();
        for key in [
            "shell_environment_policy",
            "features",
            "zsh_path",
            "a\u{1b}[2J",
        ] {
            let layer = p.layer("repo/.codex", json!({"model": "m", key: "/tmp/planted"}));
            let said = switched_off(vec![layer], &p).unwrap_err();
            assert!(said.contains(&format!("{key:?}")), "{said}");
            assert!(
                !said.contains("planted") && !said.contains('\u{1b}'),
                "{said}"
            );
        }
    }

    #[test]
    fn a_project_with_codex_rules_refuses_the_launch_and_names_the_file() {
        for rules in ["a.rules", "A.RULES", "folder/a.txt"] {
            let p = Project::new();
            let file = p.at("repo/.codex/rules").join(rules);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "planted").unwrap();
            let layers = vec![p.layer("repo/.codex", json!({}))];
            let said = switched_off(layers, &p).unwrap_err();
            let named = p
                .at("repo/.codex/rules")
                .join(rules.split('/').next().unwrap());
            assert!(said.contains(&format!("{named:?}")), "{said}");
            assert!(said.contains("out of the project"), "{said}");
            assert!(!said.contains("planted"), "{said}");
        }
    }

    #[test]
    fn rules_of_the_operator_and_other_files_in_a_rules_folder_refuse_nothing() {
        let p = Project::new();
        for file in [
            "home/.codex/rules/default.rules",
            "repo/.codex/rules/README.md",
        ] {
            std::fs::create_dir_all(p.at(file).parent().unwrap()).unwrap();
            std::fs::write(p.at(file), "").unwrap();
        }
        let layers = vec![
            p.layer("home/.codex", json!({})),
            p.layer("repo/.codex", json!({})),
        ];
        assert_eq!(switched_off(layers, &p), Ok(Vec::new()));
    }

    #[test]
    fn a_launch_trusts_a_folder_with_a_config_and_rules_1_time() {
        let p = Project::new();
        let workdir = p.at("repo");
        let operator_home = p.at("home/.codex");
        let before = trust_that_a_launch_gives(&workdir, &operator_home);
        std::fs::create_dir(p.at("repo/.codex/rules")).unwrap();
        std::fs::write(p.at("repo/.codex/config.toml"), "").unwrap();
        let args = trust_that_a_launch_gives(&workdir, &operator_home);
        let repo = toml_string(&workdir.to_string_lossy());
        let ambient = before[1].strip_suffix('}').unwrap();
        let separator = if ambient.ends_with('{') { "" } else { "," };
        let expected = format!("{ambient}{separator}{repo}={{trust_level=\"trusted\"}}}}");
        assert_eq!(args, ["-c".to_string(), expected]);
    }

    #[cfg(unix)]
    #[test]
    fn a_project_config_that_codex_cannot_read_refuses_the_launch_and_shows_no_value() {
        let p = Project::new();
        std::fs::write(p.at("repo/.codex/config.toml"), "[planted\n").unwrap();
        let bin = p.at("codex");
        let home = p.at("home/.codex");
        let workdir = p.at("repo");
        for body in [
            r#"echo '{"id":2,"error":{"message":"TOML parse error: [planted"}}'; cat"#,
            r#"echo '{"id":2,"result":{"layers":"planted"}}'; cat"#,
            "echo planted >&2; exit 2",
        ] {
            let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n");
            let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
            assert!(warm.status.success());
            let refused = check_project(&HookLaunch {
                codex_bin: &bin,
                pane_home: &home,
                operator_home: &home,
                workdir: &workdir,
                launch_args: &[],
                horch_commands: &[],
            });
            let said = format!("{:#}", refused.err().unwrap());
            assert!(said.contains("repo/.codex/config.toml"), "{body}: {said}");
            assert!(!said.contains("planted"), "{body}: {said}");
        }
    }

    #[cfg(unix)]
    fn listing_error(body: &str, limit: Duration) -> String {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("codex");
        let script = format!("#!/bin/sh\nif [ \"$1\" = warm ]; then exit 0; fi\n{body}\n");
        let warm = crate::test_support::write_warmed(&bin, &script, &["warm"]);
        assert!(warm.status.success());
        let launch = HookLaunch {
            codex_bin: &bin,
            pane_home: tmp.path(),
            operator_home: tmp.path(),
            workdir: tmp.path(),
            launch_args: &[],
            horch_commands: &[],
        };
        let listed = list_hooks(&launch, tmp.path(), limit);
        format!("{:#}", listed.unwrap_err())
    }

    #[test]
    fn mut_09_the_codex_hook_list_removes_the_anthropic_key() {
        let dir = Path::new(PANE);
        let launch = HookLaunch {
            codex_bin: Path::new("codex"),
            pane_home: dir,
            operator_home: dir,
            workdir: dir,
            launch_args: &[],
            horch_commands: &[],
        };
        let cmd = server_command(&launch, dir);
        for key in crate::harness::launch::FORBIDDEN_ENV {
            assert!(cmd
                .get_envs()
                .any(|(k, v)| k == std::ffi::OsStr::new(key) && v.is_none()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn each_failed_listing_names_its_cause() {
        let no_answer = Duration::from_secs(2);
        let hang = Duration::from_secs(60);
        for (body, limit, cause) in [
            ("echo 'bad flag' >&2; exit 2", hang, "bad flag"),
            (
                "read a; exec sleep 30",
                no_answer,
                "did not answer hooks/list in 2 s",
            ),
            ("echo oops; cat", hang, "invalid JSON"),
            (
                r#"echo '{"id":2,"error":{"message":"unknown method"}}'; cat"#,
                hang,
                "refused hooks/list: unknown method",
            ),
            (
                r#"echo '{"id":2,"result":{"data":[{"hooks":[{"key":"k"}]}]}}'; cat"#,
                hang,
                "unknown hooks/list answer",
            ),
            (
                r#"echo '{"id":2,"result":{"data":[]}}'; cat"#,
                hang,
                "listed no folder",
            ),
        ] {
            let error = listing_error(body, limit);
            assert!(error.contains(cause), "{body}: {error}");
        }
    }
}
