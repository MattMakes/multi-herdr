use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context as _, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::HarnessKind;
use crate::digest::sha256_bytes;

const PI_JOURNAL_EXTENSION: &str = include_str!("../../assets/pi/horch-journal.ts");
const ANTIGRAVITY_GROUP: &str = "horch-journal";
const STATE_FILE: &str = "hooks-install-state.json";
const BACKUP_DIR: &str = "hooks-backups";
const SESSION_END_TIMEOUT: u64 = 2;

pub struct HookCall<'a> {
    pub horch: &'a Path,
    pub extra: &'a [String],
}

pub struct HookHomes<'a> {
    pub home: &'a Path,
    pub claude_config_dir: Option<&'a Path>,
    pub codex_home: Option<&'a Path>,
    pub pi_agent_dir: Option<&'a Path>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    Written,
    AlreadyInstalled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    Restored,
    Stripped,
    NotInstalled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Claude,
    Codex,
    Antigravity,
    Pi,
}

struct Hook {
    event: &'static str,
    kind: &'static str,
    tool: bool,
    terminal: bool,
}

const fn hook(event: &'static str, kind: &'static str, tool: bool, terminal: bool) -> Hook {
    Hook {
        event,
        kind,
        tool,
        terminal,
    }
}

const CLAUDE_HOOKS: &[Hook] = &[
    hook("SessionStart", "session_start", false, false),
    hook("UserPromptSubmit", "prompt", false, false),
    hook("PreToolUse", "tool_start", true, false),
    hook("PostToolUse", "tool_end", true, false),
    hook("PostToolUseFailure", "tool_end", true, false),
    hook("Stop", "turn_end", false, false),
    hook("SessionEnd", "session_end", false, true),
];

const CODEX_HOOKS: &[Hook] = &[
    hook("SessionStart", "session_start", false, false),
    hook("UserPromptSubmit", "prompt", false, false),
    hook("PreToolUse", "tool_start", true, false),
    hook("PostToolUse", "tool_end", true, false),
    hook("Stop", "turn_end", false, false),
    hook("SessionEnd", "session_end", false, true),
];

const ANTIGRAVITY_HOOKS: &[Hook] = &[
    hook("SessionStart", "session_start", false, false),
    hook("PreInvocation", "prompt", false, false),
    hook("PreToolUse", "tool_start", true, false),
    hook("PostToolUse", "tool_end", true, false),
    hook("Stop", "turn_end", false, false),
];

fn shape(kind: HarnessKind) -> Result<Shape> {
    match kind {
        HarnessKind::Claude => Ok(Shape::Claude),
        HarnessKind::Codex => Ok(Shape::Codex),
        HarnessKind::Antigravity => Ok(Shape::Antigravity),
        HarnessKind::Pi => Ok(Shape::Pi),
        HarnessKind::OpenCode | HarnessKind::Prime | HarnessKind::None => {
            bail!("{kind} has no horch hooks")
        }
    }
}

impl Shape {
    fn harness(self) -> &'static str {
        match self {
            Shape::Claude => "claude",
            Shape::Codex => "codex",
            Shape::Antigravity => "antigravity",
            Shape::Pi => "pi",
        }
    }

    fn hooks(self) -> &'static [Hook] {
        match self {
            Shape::Claude => CLAUDE_HOOKS,
            Shape::Codex => CODEX_HOOKS,
            Shape::Antigravity => ANTIGRAVITY_HOOKS,
            Shape::Pi => &[],
        }
    }

    fn config_path(self, homes: &HookHomes<'_>) -> PathBuf {
        let or_home = |dir: Option<&Path>, rel: &str| {
            dir.map_or_else(|| homes.home.join(rel), Path::to_path_buf)
        };
        match self {
            Shape::Claude => or_home(homes.claude_config_dir, ".claude").join("settings.json"),
            Shape::Codex => or_home(homes.codex_home, ".codex").join("hooks.json"),
            Shape::Antigravity => homes.home.join(".gemini/config/hooks.json"),
            Shape::Pi => or_home(homes.pi_agent_dir, ".pi/agent")
                .join("extensions")
                .join("horch-journal.ts"),
        }
    }

    fn entry(self, h: &Hook, call: &HookCall<'_>) -> Value {
        let mut inner = Map::new();
        inner.insert("type".into(), json!("command"));
        inner.insert("command".into(), json!(command(self, h.kind, call)));
        match (self, h.terminal) {
            (Shape::Claude, false) | (Shape::Codex, false) => {
                inner.insert("async".into(), json!(true));
            }
            (Shape::Claude, true) => {
                inner.insert("timeout".into(), json!(SESSION_END_TIMEOUT));
            }
            (Shape::Codex, true) => {
                inner.insert("async".into(), json!(false));
                inner.insert("timeout".into(), json!(SESSION_END_TIMEOUT));
            }
            _ => {}
        }
        let inner = Value::Object(inner);
        match (self, h.tool) {
            (_, true) => json!({ "matcher": "*", "hooks": [inner] }),
            (Shape::Antigravity, false) => inner,
            (_, false) => json!({ "hooks": [inner] }),
        }
    }
}

fn command(shape: Shape, kind: &str, call: &HookCall<'_>) -> String {
    let mut out = format!(
        "{} hook record --harness {} --event {kind}",
        quote(&call.horch.to_string_lossy()),
        shape.harness()
    );
    for arg in call.extra {
        out.push(' ');
        out.push_str(&quote(arg));
    }
    out
}

pub(super) struct CodexEntry {
    pub event: &'static str,
    pub command: String,
    tool: bool,
    terminal: bool,
}

impl CodexEntry {
    pub(super) fn to_toml(&self) -> String {
        let command = super::codex::toml_string(&self.command);
        let matcher = if self.tool { "matcher=\"*\"," } else { "" };
        let run = if self.terminal {
            format!("async=false,timeout={SESSION_END_TIMEOUT}")
        } else {
            "async=true".to_owned()
        };
        format!("{{{matcher}hooks=[{{type=\"command\",command={command},{run}}}]}}")
    }
}

pub(super) fn codex_entries(call: &HookCall<'_>) -> Vec<CodexEntry> {
    CODEX_HOOKS
        .iter()
        .map(|h| CodexEntry {
            event: h.event,
            command: command(Shape::Codex, h.kind, call),
            tool: h.tool,
            terminal: h.terminal,
        })
        .collect()
}

fn quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@%,=".contains(c));
    if plain {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

fn is_horch_command(cmd: &str, harness: &str) -> bool {
    let Some((program, rest)) = cmd.split_once(" hook record --harness ") else {
        return false;
    };
    let program = program.trim().trim_matches('\'');
    let named_horch = Path::new(program)
        .file_stem()
        .is_some_and(|stem| stem == "horch");
    let harness_matches = rest
        .strip_prefix(harness)
        .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '));
    named_horch && harness_matches
}

fn is_horch_hook(value: &Value, harness: &str) -> bool {
    value
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|cmd| is_horch_command(cmd, harness))
}

pub fn merge_entries(kind: HarnessKind, doc: &mut Value, call: &HookCall<'_>) -> Result<()> {
    let name = shape(kind)?.harness();
    let root = doc
        .as_object_mut()
        .ok_or_else(|| anyhow!("the {name} hook file is not a JSON object"))?;
    merge_into(kind, root, call)
}

pub(super) fn merge_into(
    kind: HarnessKind,
    root: &mut Map<String, Value>,
    call: &HookCall<'_>,
) -> Result<()> {
    let shape = shape(kind)?;
    strip_map(shape, root);
    let events = match shape {
        Shape::Pi => bail!("pi takes hooks from an extension file, not JSON"),
        Shape::Antigravity => root
            .entry(ANTIGRAVITY_GROUP)
            .or_insert_with(|| Value::Object(Map::new())),
        Shape::Claude | Shape::Codex => root
            .entry("hooks")
            .or_insert_with(|| Value::Object(Map::new())),
    };
    let events = events
        .as_object_mut()
        .ok_or_else(|| anyhow!("the {} hooks key is not a JSON object", shape.harness()))?;
    for h in shape.hooks() {
        let list = events
            .entry(h.event)
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| {
                anyhow!(
                    "the {} hook list {} is not an array",
                    shape.harness(),
                    h.event
                )
            })?;
        list.push(shape.entry(h, call));
    }
    Ok(())
}

fn strip(shape: Shape, doc: &mut Value) -> bool {
    doc.as_object_mut()
        .is_some_and(|root| strip_map(shape, root))
}

fn strip_map(shape: Shape, root: &mut Map<String, Value>) -> bool {
    match shape {
        Shape::Pi => false,
        Shape::Antigravity => root.remove(ANTIGRAVITY_GROUP).is_some(),
        Shape::Claude | Shape::Codex => {
            let Some(events) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
                return false;
            };
            let changed = strip_events(events, shape.harness());
            if changed && events.is_empty() {
                root.remove("hooks");
            }
            changed
        }
    }
}

fn strip_events(events: &mut Map<String, Value>, harness: &str) -> bool {
    let mut changed = false;
    let mut emptied = Vec::new();
    for (name, list) in events.iter_mut() {
        let Some(groups) = list.as_array_mut() else {
            continue;
        };
        let before = groups.len();
        for group in groups.iter_mut() {
            if let Some(inner) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                let n = inner.len();
                inner.retain(|h| !is_horch_hook(h, harness));
                if inner.len() != n {
                    changed = true;
                    if inner.is_empty() {
                        *group = Value::Null;
                    }
                }
            }
        }
        groups.retain(|g| !g.is_null() && !is_horch_hook(g, harness));
        if groups.len() != before {
            changed = true;
            if groups.is_empty() {
                emptied.push(name.clone());
            }
        }
    }
    for name in emptied {
        events.remove(&name);
    }
    changed
}

fn has_entries(shape: Shape, doc: &Value) -> bool {
    let mut copy = doc.clone();
    strip(shape, &mut copy)
}

pub fn pi_extension(call: &HookCall<'_>) -> String {
    let horch = serde_json::to_string(&call.horch.to_string_lossy()).expect("a string serializes");
    let extra = serde_json::to_string(call.extra).expect("strings serialize");
    PI_JOURNAL_EXTENSION
        .replace("__HORCH_EXTRA__", &extra)
        .replace("__HORCH__", &horch)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct StateEntry {
    existed_before: bool,
    pre_sha256: Option<String>,
    post_sha256: String,
    backup_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created_dir: Option<PathBuf>,
}

type State = BTreeMap<String, StateEntry>;

fn load_state(state_root: &Path) -> Result<State> {
    let path = state_root.join(STATE_FILE);
    match read_optional(&path)? {
        None => Ok(State::new()),
        Some(bytes) => {
            serde_json::from_slice(&bytes).with_context(|| format!("parse {}", path.display()))
        }
    }
}

fn save_state(state_root: &Path, state: &State) -> Result<()> {
    crate::fsx::ensure_private_dir(state_root)?;
    let mut bytes = serde_json::to_vec_pretty(state)?;
    bytes.push(b'\n');
    Ok(crate::fsx::write_atomic(
        &state_root.join(STATE_FILE),
        &bytes,
        0o600,
    )?)
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

fn parse_doc(path: &Path, bytes: Option<&[u8]>) -> Result<Value> {
    match bytes {
        None => Ok(Value::Object(Map::new())),
        Some(b) if b.iter().all(u8::is_ascii_whitespace) => Ok(Value::Object(Map::new())),
        Some(b) => serde_json::from_slice(b).with_context(|| format!("parse {}", path.display())),
    }
}

fn render_doc(doc: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(doc)?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn digest(bytes: &[u8]) -> String {
    sha256_bytes(bytes).to_string()
}

fn file_mode(path: &Path, fallback: u32) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).map_or(fallback, |m| m.permissions().mode() & 0o7777)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        fallback
    }
}

fn highest_missing(dir: &Path) -> Option<PathBuf> {
    let mut missing = None;
    let mut cur = Some(dir);
    while let Some(d) = cur {
        if d.exists() {
            break;
        }
        missing = Some(d.to_path_buf());
        cur = d.parent();
    }
    missing
}

pub fn installed(kind: HarnessKind, homes: &HookHomes<'_>) -> Result<bool> {
    let shape = shape(kind)?;
    let path = shape.config_path(homes);
    let Some(bytes) = read_optional(&path)? else {
        return Ok(false);
    };
    if shape == Shape::Pi {
        return Ok(true);
    }
    Ok(has_entries(shape, &parse_doc(&path, Some(&bytes))?))
}

pub fn install(
    kind: HarnessKind,
    homes: &HookHomes<'_>,
    state_root: &Path,
    call: &HookCall<'_>,
) -> Result<Installed> {
    let shape = shape(kind)?;
    if installed(kind, homes)? {
        return Ok(Installed::AlreadyInstalled);
    }
    let path = shape.config_path(homes);
    let before = read_optional(&path)?;
    let after = match shape {
        Shape::Pi => pi_extension(call).into_bytes(),
        _ => {
            let mut doc = parse_doc(&path, before.as_deref())?;
            merge_entries(kind, &mut doc, call)?;
            render_doc(&doc)?
        }
    };
    let mut state = load_state(state_root)?;
    let mut entry = match state.remove(shape.harness()) {
        Some(entry) => entry,
        None => first_entry(shape, &path, before.as_deref(), state_root)?,
    };
    let parent = path.parent().context("the hook file has a parent")?;
    if let Some(created) = highest_missing(parent) {
        entry.created_dir.get_or_insert(created);
    }
    std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    let mode = if before.is_some() {
        file_mode(&path, 0o600)
    } else {
        0o600
    };
    crate::fsx::write_atomic(&path, &after, mode)?;
    entry.post_sha256 = digest(&after);
    state.insert(shape.harness().to_owned(), entry);
    save_state(state_root, &state)?;
    Ok(Installed::Written)
}

fn first_entry(
    shape: Shape,
    path: &Path,
    before: Option<&[u8]>,
    state_root: &Path,
) -> Result<StateEntry> {
    let Some(bytes) = before else {
        return Ok(StateEntry {
            existed_before: false,
            pre_sha256: None,
            post_sha256: String::new(),
            backup_path: None,
            created_dir: None,
        });
    };
    let pre = sha256_bytes(bytes);
    let dir = state_root.join(BACKUP_DIR);
    crate::fsx::ensure_private_dir(state_root)?;
    crate::fsx::ensure_private_dir(&dir)?;
    let backup = dir.join(format!("{}-{}", shape.harness(), pre.short12()));
    crate::fsx::write_atomic(&backup, bytes, 0o600)
        .with_context(|| format!("back up {}", path.display()))?;
    Ok(StateEntry {
        existed_before: true,
        pre_sha256: Some(pre.to_string()),
        post_sha256: String::new(),
        backup_path: Some(backup),
        created_dir: None,
    })
}

pub fn remove(kind: HarnessKind, homes: &HookHomes<'_>, state_root: &Path) -> Result<Removed> {
    let shape = shape(kind)?;
    let path = shape.config_path(homes);
    let mut state = load_state(state_root)?;
    let entry = state.remove(shape.harness());
    let current = read_optional(&path)?;
    let outcome = match (&entry, current) {
        (Some(e), Some(bytes)) if digest(&bytes) == e.post_sha256 => {
            restore(&path, e)?;
            Removed::Restored
        }
        (_, Some(bytes)) => strip_file(shape, &path, &bytes)?,
        (_, None) => Removed::NotInstalled,
    };
    if let Some(e) = &entry {
        if let Some(created) = &e.created_dir {
            prune_empty_dirs(path.parent(), created);
        }
        if let Some(backup) = &e.backup_path {
            let _ = std::fs::remove_file(backup);
        }
        save_state(state_root, &state)?;
    }
    Ok(outcome)
}

fn restore(path: &Path, entry: &StateEntry) -> Result<()> {
    match (&entry.backup_path, entry.existed_before) {
        (Some(backup), true) => {
            let bytes = std::fs::read(backup)
                .with_context(|| format!("read the backup {}", backup.display()))?;
            Ok(crate::fsx::write_atomic(
                path,
                &bytes,
                file_mode(path, 0o600),
            )?)
        }
        _ => std::fs::remove_file(path).with_context(|| format!("remove {}", path.display())),
    }
}

fn strip_file(shape: Shape, path: &Path, bytes: &[u8]) -> Result<Removed> {
    if shape == Shape::Pi {
        std::fs::remove_file(path).with_context(|| format!("remove {}", path.display()))?;
        return Ok(Removed::Stripped);
    }
    let mut doc = parse_doc(path, Some(bytes))?;
    if !strip(shape, &mut doc) {
        return Ok(Removed::NotInstalled);
    }
    crate::fsx::write_atomic(path, &render_doc(&doc)?, file_mode(path, 0o600))?;
    Ok(Removed::Stripped)
}

fn prune_empty_dirs(from: Option<&Path>, created: &Path) {
    let mut cur = from;
    while let Some(dir) = cur {
        if !dir.starts_with(created) || std::fs::remove_dir(dir).is_err() {
            return;
        }
        if dir == created {
            return;
        }
        cur = dir.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HARNESSES: [HarnessKind; 4] = [
        HarnessKind::Claude,
        HarnessKind::Codex,
        HarnessKind::Antigravity,
        HarnessKind::Pi,
    ];

    const HORCH: &str = "/opt/horch bin/horch";

    struct Rig {
        _tmp: tempfile::TempDir,
        home: PathBuf,
        state: PathBuf,
    }

    impl Rig {
        fn new() -> Rig {
            let tmp = tempfile::tempdir().unwrap();
            let home = tmp.path().join("home");
            let state = tmp.path().join("state");
            std::fs::create_dir_all(&home).unwrap();
            Rig {
                _tmp: tmp,
                home,
                state,
            }
        }

        fn homes(&self) -> HookHomes<'_> {
            HookHomes {
                home: &self.home,
                claude_config_dir: None,
                codex_home: None,
                pi_agent_dir: None,
            }
        }

        fn path(&self, kind: HarnessKind) -> PathBuf {
            shape(kind).unwrap().config_path(&self.homes())
        }

        fn install(&self, kind: HarnessKind) -> Installed {
            let call = HookCall {
                horch: Path::new(HORCH),
                extra: &[],
            };
            install(kind, &self.homes(), &self.state, &call).unwrap()
        }

        fn remove(&self, kind: HarnessKind) -> Removed {
            remove(kind, &self.homes(), &self.state).unwrap()
        }

        fn write(&self, rel: &str, body: &str) -> PathBuf {
            let path = self.home.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            path
        }
    }

    fn operator_fixture(kind: HarnessKind) -> (&'static str, &'static str) {
        match kind {
            HarnessKind::Claude => (
                ".claude/settings.json",
                "{\n    \"zeta\": 1,\n  \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://127.0.0.1:4318\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"},\n\t\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}]},\n  \"alpha\": true\n}",
            ),
            HarnessKind::Codex => (
                ".codex/hooks.json",
                "{\"version\":1,   \"hooks\":{\"PreToolUse\":[{\"matcher\":\"Bash\",\"hooks\":[{\"type\":\"command\",\"command\":\"./guard.sh\"}]}]},\"OTEL_EXPORTER_OTLP_ENDPOINT\":\"http://x\",\"CLAUDE_CODE_ENABLE_TELEMETRY\":\"1\",\"aaa\":[3,1,2]}",
            ),
            HarnessKind::Antigravity => (
                ".gemini/config/hooks.json",
                "{\n      \"operator\": {\"Stop\": [{\"type\": \"command\", \"command\": \"echo hi\", \"timeout\": 10}]},\n \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://y\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"},\n \"a\": 0\n}\n\n",
            ),
            _ => (
                ".pi/agent/settings.json",
                "{\"z\": 1,\n   \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://z\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"}, \"a\": 2}",
            ),
        }
    }

    fn strip_kind(kind: HarnessKind, doc: &mut Value) -> Result<bool> {
        Ok(strip(shape(kind)?, doc))
    }

    fn read_json(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn horch_commands(value: &Value) -> Vec<String> {
        let mut out = Vec::new();
        collect(value, &mut out);
        out
    }

    fn collect(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::String(cmd)) = map.get("command") {
                    if cmd.contains(" hook record --harness ") {
                        out.push(cmd.clone());
                    }
                }
                map.values().for_each(|v| collect(v, out));
            }
            Value::Array(list) => list.iter().for_each(|v| collect(v, out)),
            _ => {}
        }
    }

    #[test]
    fn install_then_remove_is_byte_equal_for_each_harness() {
        for kind in HARNESSES {
            let rig = Rig::new();
            let (rel, body) = operator_fixture(kind);
            let fixture = rig.write(rel, body);
            assert_eq!(rig.install(kind), Installed::Written, "{kind}");
            assert!(installed(kind, &rig.homes()).unwrap(), "{kind}");
            assert_eq!(
                std::fs::read_to_string(&fixture).unwrap() == body,
                kind == HarnessKind::Pi
            );
            assert_eq!(rig.remove(kind), Removed::Restored, "{kind}");
            assert_eq!(std::fs::read_to_string(&fixture).unwrap(), body, "{kind}");
            assert!(!installed(kind, &rig.homes()).unwrap(), "{kind}");
            assert!(
                !rig.path(kind).exists() || kind != HarnessKind::Pi,
                "{kind}"
            );
        }
    }

    #[test]
    fn install_keeps_operator_hooks_and_otel_keys() {
        for kind in [
            HarnessKind::Claude,
            HarnessKind::Codex,
            HarnessKind::Antigravity,
        ] {
            let rig = Rig::new();
            let (rel, body) = operator_fixture(kind);
            let fixture = rig.write(rel, body);
            rig.install(kind);
            let mut doc = read_json(&fixture);
            let mut original: Value = serde_json::from_str(body).unwrap();
            assert!(strip_kind(kind, &mut doc).unwrap(), "{kind}");
            assert!(!strip_kind(kind, &mut original).unwrap(), "{kind}");
            assert_eq!(doc, original, "{kind}");
        }
    }

    #[test]
    fn operator_edit_between_install_and_remove_survives() {
        for kind in [
            HarnessKind::Claude,
            HarnessKind::Codex,
            HarnessKind::Antigravity,
        ] {
            let rig = Rig::new();
            let (rel, body) = operator_fixture(kind);
            let fixture = rig.write(rel, body);
            rig.install(kind);
            let mut doc = read_json(&fixture);
            doc["operator_edit"] = json!("kept");
            std::fs::write(&fixture, serde_json::to_vec(&doc).unwrap()).unwrap();
            assert_eq!(rig.remove(kind), Removed::Stripped, "{kind}");
            let after = read_json(&fixture);
            let mut expected: Value = serde_json::from_str(body).unwrap();
            expected["operator_edit"] = json!("kept");
            assert_eq!(after, expected, "{kind}");
            assert!(horch_commands(&after).is_empty(), "{kind}");
        }
    }

    #[test]
    fn pi_operator_edit_deletes_only_the_extension() {
        let rig = Rig::new();
        let (rel, body) = operator_fixture(HarnessKind::Pi);
        let settings = rig.write(rel, body);
        rig.install(HarnessKind::Pi);
        let ext = rig.path(HarnessKind::Pi);
        std::fs::write(&ext, "edited").unwrap();
        assert_eq!(rig.remove(HarnessKind::Pi), Removed::Stripped);
        assert!(!ext.exists());
        assert!(!ext.parent().unwrap().exists());
        assert_eq!(std::fs::read_to_string(settings).unwrap(), body);
    }

    #[test]
    fn pi_keeps_an_extensions_folder_horch_did_not_make() {
        let rig = Rig::new();
        let other = rig.write(".pi/agent/extensions/mine.ts", "export default () => {};");
        rig.install(HarnessKind::Pi);
        rig.remove(HarnessKind::Pi);
        assert!(other.exists());
        assert!(!rig.path(HarnessKind::Pi).exists());
    }

    #[test]
    fn a_new_file_and_folder_are_deleted_on_remove() {
        for kind in HARNESSES {
            let rig = Rig::new();
            rig.install(kind);
            assert!(rig.path(kind).exists(), "{kind}");
            assert_eq!(rig.remove(kind), Removed::Restored, "{kind}");
            assert_eq!(std::fs::read_dir(&rig.home).unwrap().count(), 0, "{kind}");
        }
    }

    #[test]
    fn a_second_install_changes_nothing_and_keeps_the_first_backup() {
        for kind in HARNESSES {
            let rig = Rig::new();
            let (rel, body) = operator_fixture(kind);
            rig.write(rel, body);
            rig.install(kind);
            let file = std::fs::read(rig.path(kind)).unwrap();
            let state = std::fs::read(rig.state.join(STATE_FILE)).unwrap();
            assert_eq!(rig.install(kind), Installed::AlreadyInstalled, "{kind}");
            assert_eq!(std::fs::read(rig.path(kind)).unwrap(), file, "{kind}");
            assert_eq!(
                std::fs::read(rig.state.join(STATE_FILE)).unwrap(),
                state,
                "{kind}"
            );
            if kind != HarnessKind::Pi {
                let n = horch_commands(&read_json(&rig.path(kind))).len();
                assert_eq!(n, shape(kind).unwrap().hooks().len(), "{kind}");
            }
        }
    }

    #[test]
    fn reinstall_after_operator_strip_keeps_the_first_backup() {
        let rig = Rig::new();
        let (rel, body) = operator_fixture(HarnessKind::Claude);
        let fixture = rig.write(rel, body);
        rig.install(HarnessKind::Claude);
        let first = load_state(&rig.state).unwrap()["claude"].clone();
        let mut doc = read_json(&fixture);
        strip_kind(HarnessKind::Claude, &mut doc).unwrap();
        std::fs::write(&fixture, serde_json::to_vec(&doc).unwrap()).unwrap();
        assert_eq!(rig.install(HarnessKind::Claude), Installed::Written);
        let second = load_state(&rig.state).unwrap()["claude"].clone();
        assert_eq!(second.pre_sha256, first.pre_sha256);
        assert_eq!(second.backup_path, first.backup_path);
        assert_eq!(rig.remove(HarnessKind::Claude), Removed::Restored);
        assert_eq!(std::fs::read_to_string(&fixture).unwrap(), body);
    }

    #[test]
    fn remove_when_not_installed_is_a_no_op() {
        for kind in HARNESSES {
            let rig = Rig::new();
            assert_eq!(rig.remove(kind), Removed::NotInstalled, "{kind}");
            let (rel, body) = operator_fixture(kind);
            let fixture = rig.write(rel, body);
            assert_eq!(rig.remove(kind), Removed::NotInstalled, "{kind}");
            assert_eq!(std::fs::read_to_string(fixture).unwrap(), body, "{kind}");
            assert!(!rig.state.exists(), "{kind}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn state_and_backups_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let rig = Rig::new();
        let (rel, body) = operator_fixture(HarnessKind::Codex);
        rig.write(rel, body);
        rig.install(HarnessKind::Codex);
        let entry = load_state(&rig.state).unwrap()["codex"].clone();
        let backup = entry.backup_path.unwrap();
        assert!(backup.starts_with(rig.state.join(BACKUP_DIR)));
        assert!(backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("codex-"));
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), body);
        for path in [rig.state.join(STATE_FILE), backup] {
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{}", path.display());
        }
        assert!(entry.existed_before);
        assert_eq!(entry.pre_sha256, Some(digest(body.as_bytes())));
        assert_eq!(
            entry.post_sha256,
            digest(&std::fs::read(rig.path(HarnessKind::Codex)).unwrap())
        );
    }

    #[test]
    fn config_paths_follow_the_harness_dirs() {
        let rig = Rig::new();
        let dir = rig.home.join("custom");
        let homes = HookHomes {
            home: &rig.home,
            claude_config_dir: Some(&dir),
            codex_home: Some(&dir),
            pi_agent_dir: Some(&dir),
        };
        let path = |k| shape(k).unwrap().config_path(&homes);
        assert_eq!(path(HarnessKind::Claude), dir.join("settings.json"));
        assert_eq!(path(HarnessKind::Codex), dir.join("hooks.json"));
        assert_eq!(
            path(HarnessKind::Pi),
            dir.join("extensions/horch-journal.ts")
        );
        assert_eq!(
            path(HarnessKind::Antigravity),
            rig.home.join(".gemini/config/hooks.json")
        );
        assert_eq!(
            rig.path(HarnessKind::Claude),
            rig.home.join(".claude/settings.json")
        );
        assert_eq!(
            rig.path(HarnessKind::Codex),
            rig.home.join(".codex/hooks.json")
        );
        assert_eq!(
            rig.path(HarnessKind::Pi),
            rig.home.join(".pi/agent/extensions/horch-journal.ts")
        );
    }

    #[test]
    fn claude_entries_are_async_except_session_end() {
        let mut doc = json!({});
        let extra = ["--role".to_owned(), "op us".to_owned()];
        let call = HookCall {
            horch: Path::new(HORCH),
            extra: &extra,
        };
        merge_entries(HarnessKind::Claude, &mut doc, &call).unwrap();
        let hooks = doc["hooks"].as_object().unwrap();
        let names: Vec<&str> = hooks.keys().map(String::as_str).collect();
        let mut want: Vec<&str> = CLAUDE_HOOKS.iter().map(|h| h.event).collect();
        want.sort_unstable();
        assert_eq!(names, want);
        assert_eq!(
            hooks["PreToolUse"][0],
            json!({"matcher": "*", "hooks": [{
                "type": "command",
                "command": "'/opt/horch bin/horch' hook record --harness claude --event tool_start --role 'op us'",
                "async": true,
            }]})
        );
        assert_eq!(
            hooks["SessionEnd"][0],
            json!({"hooks": [{
                "type": "command",
                "command": "'/opt/horch bin/horch' hook record --harness claude --event session_end --role 'op us'",
                "timeout": 2,
            }]})
        );
        assert_eq!(
            hooks["PostToolUseFailure"][0]["hooks"][0]["async"],
            json!(true)
        );
    }

    #[test]
    fn codex_session_end_is_synchronous() {
        let mut doc = json!({});
        let call = HookCall {
            horch: Path::new("/bin/horch"),
            extra: &[],
        };
        merge_entries(HarnessKind::Codex, &mut doc, &call).unwrap();
        assert!(doc["hooks"].get("PostToolUseFailure").is_none());
        assert_eq!(
            doc["hooks"]["SessionEnd"][0]["hooks"][0],
            json!({
                "type": "command",
                "command": "/bin/horch hook record --harness codex --event session_end",
                "async": false,
                "timeout": 2,
            })
        );
        assert_eq!(doc["hooks"]["Stop"][0]["hooks"][0]["async"], json!(true));
    }

    #[test]
    fn antigravity_uses_the_horch_journal_group() {
        let mut doc = json!({"other": {"Stop": []}});
        let call = HookCall {
            horch: Path::new("/bin/horch"),
            extra: &[],
        };
        merge_entries(HarnessKind::Antigravity, &mut doc, &call).unwrap();
        let group = doc[ANTIGRAVITY_GROUP].as_object().unwrap();
        assert_eq!(group.len(), ANTIGRAVITY_HOOKS.len());
        assert!(group.get("SessionEnd").is_none());
        assert_eq!(
            group["PreInvocation"][0],
            json!({"type": "command", "command": "/bin/horch hook record --harness antigravity --event prompt"})
        );
        assert_eq!(group["PostToolUse"][0]["matcher"], json!("*"));
        assert_eq!(doc["other"], json!({"Stop": []}));
    }

    #[test]
    fn merge_twice_gives_one_set_and_strip_finds_other_horch_paths() {
        let mut doc = json!({});
        for horch in ["/a/horch", "/b/horch"] {
            let call = HookCall {
                horch: Path::new(horch),
                extra: &[],
            };
            merge_entries(HarnessKind::Claude, &mut doc, &call).unwrap();
        }
        let cmds = horch_commands(&doc);
        assert_eq!(cmds.len(), CLAUDE_HOOKS.len());
        assert!(cmds.iter().all(|c| c.starts_with("/b/horch ")));
        assert!(strip_kind(HarnessKind::Claude, &mut doc).unwrap());
        assert_eq!(doc, json!({}));
    }

    #[test]
    fn strip_keeps_hooks_of_other_programs_and_harnesses() {
        let mut doc = json!({"hooks": {"Stop": [
            {"hooks": [
                {"type": "command", "command": "/bin/horch hook record --harness claude --event turn_end"},
                {"type": "command", "command": "/bin/horch hook record --harness codex --event turn_end"},
                {"type": "command", "command": "/bin/not-horch hook record --harness claude"},
            ]},
        ]}});
        assert!(strip_kind(HarnessKind::Claude, &mut doc).unwrap());
        assert_eq!(
            doc["hooks"]["Stop"][0]["hooks"].as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn harnesses_without_hooks_refuse() {
        for kind in [HarnessKind::OpenCode, HarnessKind::Prime, HarnessKind::None] {
            let rig = Rig::new();
            assert!(installed(kind, &rig.homes()).is_err(), "{kind}");
            assert!(remove(kind, &rig.homes(), &rig.state).is_err(), "{kind}");
        }
    }

    #[test]
    fn install_refuses_a_file_that_is_not_json() {
        let rig = Rig::new();
        let fixture = rig.write(".claude/settings.json", "{ not json");
        let call = HookCall {
            horch: Path::new(HORCH),
            extra: &[],
        };
        assert!(install(HarnessKind::Claude, &rig.homes(), &rig.state, &call).is_err());
        assert_eq!(std::fs::read_to_string(fixture).unwrap(), "{ not json");
        assert!(!rig.state.exists());
    }

    #[test]
    fn pi_extension_holds_the_horch_command_and_no_placeholder() {
        let extra = ["--role".to_owned(), "x\"y".to_owned()];
        let text = pi_extension(&HookCall {
            horch: Path::new(HORCH),
            extra: &extra,
        });
        assert!(text.contains("const HORCH: string = \"/opt/horch bin/horch\";"));
        assert!(text.contains(r#"const EXTRA: string[] = ["--role","x\"y"];"#));
        assert!(!text.contains("__HORCH"));
        for needle in [
            "detached: true",
            "SHUTDOWN_CAP_MS = 500",
            "e?.reason === \"reload\"",
            "e?.source === \"extension\"",
            "\"--harness\", \"pi\"",
        ] {
            assert!(text.contains(needle), "{needle}");
        }
    }

    #[test]
    fn nothing_touches_otel_or_pi_settings_or_codex_config() {
        let rig = Rig::new();
        let toml = rig.write(".codex/config.toml", "[otel]\nexporter = \"x\"\n");
        let (rel, body) = operator_fixture(HarnessKind::Pi);
        let settings = rig.write(rel, body);
        for kind in HARNESSES {
            rig.install(kind);
        }
        for kind in HARNESSES {
            rig.remove(kind);
        }
        assert_eq!(
            std::fs::read_to_string(toml).unwrap(),
            "[otel]\nexporter = \"x\"\n"
        );
        assert_eq!(std::fs::read_to_string(settings).unwrap(), body);
    }
}
