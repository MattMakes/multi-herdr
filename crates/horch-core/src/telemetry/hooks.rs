use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::clock::civil::{DateTime, Duration, Months, NaiveDate, SecondsFormat, Utc};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::store::private_options;
use crate::clock;
use crate::digest::sha256_bytes;
use crate::taskledger::runs::root_key;

pub const HOOK_RETENTION_DAYS: i64 = 400;
pub const HOOK_MEMORY_DAYS: i64 = 35;

const MAX_LINE_BYTES: usize = 4096;
const MAX_TOOL_CHARS: usize = 80;
const MAX_PROMPT_CHARS: usize = 200;
const ID_HEX: usize = 24;
const COLLISION_TAIL_BYTES: u64 = 64 * 1024;
const PREFIX: &str = "hooks-";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookHarness {
    Claude,
    Codex,
    Antigravity,
    Pi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookKind {
    SessionStart,
    Prompt,
    ToolStart,
    ToolEnd,
    TurnEnd,
    SessionEnd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookEvent {
    pub event_id: String,
    pub ts: String,
    pub harness: HookHarness,
    pub session_id: String,
    pub kind: HookKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tool_error: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hints {
    pub record_id: Option<String>,
    pub worker_id: Option<String>,
    pub role: Option<String>,
}

fn text<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => Some(s),
        _ => None,
    })
}

#[derive(Default, Deserialize)]
struct SnakePayload {
    #[serde(default, deserialize_with = "text")]
    hook_event_name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    session_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    cwd: Option<String>,
    #[serde(default, deserialize_with = "text")]
    model: Option<String>,
    #[serde(default, deserialize_with = "text")]
    tool_name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    tool_use_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    turn_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    prompt: Option<String>,
}

#[derive(Default, Deserialize)]
struct ToolCall {
    #[serde(default, deserialize_with = "text")]
    name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    id: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CamelPayload {
    #[serde(default, deserialize_with = "text")]
    hook_event_name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    conversation_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    cwd: Option<String>,
    #[serde(default, deserialize_with = "text")]
    model: Option<String>,
    #[serde(default)]
    tool_call: Option<ToolCall>,
    #[serde(default)]
    invocation_num: Option<Value>,
    #[serde(default, deserialize_with = "text")]
    last_user_input: Option<String>,
    #[serde(default)]
    error: Option<Value>,
}

#[derive(Default, Deserialize)]
struct PiPayload {
    #[serde(default, deserialize_with = "text")]
    event: Option<String>,
    #[serde(default, deserialize_with = "text")]
    session_id: Option<String>,
    #[serde(default, deserialize_with = "text")]
    cwd: Option<String>,
    #[serde(default, deserialize_with = "text")]
    model: Option<String>,
    #[serde(default, deserialize_with = "text")]
    tool_name: Option<String>,
    #[serde(default, deserialize_with = "text")]
    tool_call_id: Option<String>,
    #[serde(default)]
    is_error: Option<bool>,
    #[serde(default, deserialize_with = "text")]
    text: Option<String>,
    #[serde(default, deserialize_with = "text")]
    source: Option<String>,
    #[serde(default, deserialize_with = "text")]
    reason: Option<String>,
}

#[derive(Default)]
struct Raw {
    native: Option<String>,
    session_id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    tool_name: Option<String>,
    call_id: Option<String>,
    failed: bool,
    prompt: Option<String>,
    first_invocation: bool,
    from_extension: bool,
    reload: bool,
}

fn raw_snake(p: SnakePayload) -> Raw {
    Raw {
        failed: p.hook_event_name.as_deref() == Some("PostToolUseFailure"),
        native: p.hook_event_name,
        session_id: p.session_id,
        cwd: p.cwd,
        model: p.model,
        tool_name: p.tool_name,
        call_id: p.tool_use_id.or(p.turn_id),
        prompt: p.prompt,
        ..Raw::default()
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn raw_camel(p: CamelPayload) -> Raw {
    let call = p.tool_call.unwrap_or_default();
    Raw {
        native: p.hook_event_name,
        session_id: p.conversation_id,
        cwd: p.cwd,
        model: p.model,
        tool_name: call.name,
        call_id: call.id,
        failed: p.error.as_ref().is_some_and(truthy),
        prompt: p.last_user_input,
        first_invocation: p.invocation_num.and_then(|n| n.as_u64()) == Some(0),
        ..Raw::default()
    }
}

fn raw_pi(p: PiPayload) -> Raw {
    Raw {
        native: p.event,
        session_id: p.session_id,
        cwd: p.cwd,
        model: p.model,
        tool_name: p.tool_name,
        call_id: p.tool_call_id,
        failed: p.is_error == Some(true),
        prompt: p.text,
        from_extension: p.source.as_deref() == Some("extension"),
        reload: p.reason.as_deref() == Some("reload"),
        ..Raw::default()
    }
}

fn raw(harness: HookHarness, payload: &[u8]) -> Result<Raw> {
    let raw = match harness {
        HookHarness::Claude | HookHarness::Codex => raw_snake(serde_json::from_slice(payload)?),
        HookHarness::Antigravity => raw_camel(serde_json::from_slice(payload)?),
        HookHarness::Pi => raw_pi(serde_json::from_slice(payload)?),
    };
    Ok(raw)
}

fn native_kind(harness: HookHarness, name: &str) -> Option<HookKind> {
    use HookKind::*;
    let kind = match (harness, name) {
        (HookHarness::Pi, "session_start") => SessionStart,
        (HookHarness::Pi, "input") => Prompt,
        (HookHarness::Pi, "tool_execution_start") => ToolStart,
        (HookHarness::Pi, "tool_execution_end") => ToolEnd,
        (HookHarness::Pi, "agent_settled") => TurnEnd,
        (HookHarness::Pi, "session_shutdown") => SessionEnd,
        (HookHarness::Pi, _) => return None,
        (_, "SessionStart") => SessionStart,
        (HookHarness::Antigravity, "PreInvocation") => Prompt,
        (HookHarness::Claude | HookHarness::Codex, "UserPromptSubmit") => Prompt,
        (_, "PreToolUse") => ToolStart,
        (_, "PostToolUse") => ToolEnd,
        (HookHarness::Claude, "PostToolUseFailure") => ToolEnd,
        (_, "Stop") => TurnEnd,
        (HookHarness::Claude | HookHarness::Codex, "SessionEnd") => SessionEnd,
        _ => return None,
    };
    Some(kind)
}

fn dropped(harness: HookHarness, kind: HookKind, raw: &Raw) -> bool {
    match (harness, kind) {
        (HookHarness::Antigravity, HookKind::Prompt) => !raw.first_invocation,
        (HookHarness::Pi, HookKind::Prompt) => raw.from_extension,
        (HookHarness::Pi, HookKind::SessionEnd) => raw.reload,
        _ => false,
    }
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

fn clipped(text: Option<String>, chars: usize) -> Option<String> {
    let text = clean(text?.trim());
    (!text.is_empty()).then(|| text.chars().take(chars).collect())
}

fn preview(text: Option<String>) -> Option<String> {
    let words: Vec<&str> = text.as_deref()?.split_whitespace().collect();
    clipped(Some(words.join(" ")), MAX_PROMPT_CHARS)
}

fn project(cwd: Option<String>) -> Option<String> {
    let cleaned = clipped(cwd, usize::MAX)?;
    Some(root_key(Path::new(&cleaned)))
}

fn derive_id(parts: &[&str]) -> String {
    sha256_bytes(parts.join("\u{0}").as_bytes()).hex()[..ID_HEX].to_string()
}

fn label<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn call_id(e: &HookEvent, call: &str) -> String {
    let (harness, kind) = (label(&e.harness), label(&e.kind));
    let tool = e.tool_name.as_deref().unwrap_or("");
    derive_id(&[&harness, &e.session_id, &kind, "call", call, tool])
}

fn moment_id(e: &HookEvent, counter: u32) -> String {
    let (harness, kind) = (label(&e.harness), label(&e.kind));
    let tool = e.tool_name.as_deref().unwrap_or("");
    let prompt = e.prompt_preview.as_deref().unwrap_or("");
    let n = counter.to_string();
    let mut parts = vec![
        harness.as_str(),
        &e.session_id,
        &kind,
        "at",
        &e.ts,
        tool,
        prompt,
    ];
    if counter > 0 {
        parts.push(&n);
    }
    derive_id(&parts)
}

fn event(
    harness: HookHarness,
    kind: HookKind,
    raw: Raw,
    hints: &Hints,
    now: DateTime<Utc>,
) -> Result<HookEvent> {
    let Some(session_id) = clipped(raw.session_id, usize::MAX) else {
        bail!("the hook payload has no session id");
    };
    let tool = matches!(kind, HookKind::ToolStart | HookKind::ToolEnd);
    Ok(HookEvent {
        event_id: String::new(),
        ts: now.to_rfc3339_opts(SecondsFormat::Millis, true),
        harness,
        session_id,
        kind,
        project: project(raw.cwd),
        model: clipped(raw.model, usize::MAX),
        tool_name: clipped(raw.tool_name.filter(|_| tool), MAX_TOOL_CHARS),
        tool_error: kind == HookKind::ToolEnd && raw.failed,
        prompt_preview: preview(raw.prompt.filter(|_| kind == HookKind::Prompt)),
        record_id: hints.record_id.clone(),
        worker_id: hints.worker_id.clone(),
        role: hints.role.clone(),
    })
}

fn month_start(at: DateTime<Utc>) -> NaiveDate {
    at.date_naive().with_day(1).unwrap_or(at.date_naive())
}

fn next_month(first: NaiveDate) -> NaiveDate {
    first
        .checked_add_months(Months::new(1))
        .unwrap_or(NaiveDate::MAX)
}

fn month_path(state_root: &Path, first: NaiveDate) -> PathBuf {
    super::dir(state_root).join(format!("{PREFIX}{}.jsonl", first.format("%Y-%m")))
}

fn parse_lines(bytes: &[u8]) -> impl Iterator<Item = HookEvent> + '_ {
    bytes
        .split(|b| *b == b'\n')
        .filter_map(|l| serde_json::from_slice(l).ok())
}

fn tail_ids(path: &Path) -> HashSet<String> {
    let Ok(mut file) = std::fs::File::open(path) else {
        return HashSet::new();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut bytes = Vec::new();
    let read = file
        .seek(SeekFrom::Start(len.saturating_sub(COLLISION_TAIL_BYTES)))
        .and_then(|_| file.read_to_end(&mut bytes));
    if read.is_err() {
        return HashSet::new();
    }
    parse_lines(&bytes).map(|e| e.event_id).collect()
}

fn stamp_id(e: &mut HookEvent, call: Option<&str>, path: &Path) {
    if let Some(call) = call {
        e.event_id = call_id(e, call);
        return;
    }
    let taken = tail_ids(path);
    let mut counter = 0;
    e.event_id = moment_id(e, counter);
    while taken.contains(&e.event_id) {
        counter += 1;
        e.event_id = moment_id(e, counter);
    }
}

fn append(path: &Path, e: &HookEvent) -> Result<()> {
    let line = serde_json::to_string(e)? + "\n";
    if line.len() >= MAX_LINE_BYTES {
        bail!(
            "the hook event line is {} bytes, over the {MAX_LINE_BYTES} byte bound",
            line.len()
        );
    }
    let dir = path.parent().unwrap_or(path);
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut file = private_options()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("opening {}", path.display()))?;
    file.write_all(line.as_bytes())
        .with_context(|| format!("writing {}", path.display()))
}

pub fn record(
    state_root: &Path,
    harness: HookHarness,
    kind: Option<HookKind>,
    payload: &[u8],
    hints: &Hints,
    now: DateTime<Utc>,
) -> Result<Option<HookEvent>> {
    let raw = raw(harness, payload).context("the hook payload is not a JSON object")?;
    let native = raw.native.as_deref().and_then(|n| native_kind(harness, n));
    let Some(kind) = kind.or(native) else {
        bail!("the hook payload names no known event: {:?}", raw.native);
    };
    if dropped(harness, kind, &raw) {
        return Ok(None);
    }
    let call = clipped(raw.call_id.clone(), usize::MAX);
    let mut e = event(harness, kind, raw, hints, now)?;
    let path = month_path(state_root, month_start(now));
    stamp_id(&mut e, call.as_deref(), &path);
    append(&path, &e)?;
    Ok(Some(e))
}

fn month_paths(state_root: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<PathBuf> {
    let last = month_start(to);
    std::iter::successors(Some(month_start(from)), |m| Some(next_month(*m)))
        .take_while(|m| *m <= last)
        .map(|m| month_path(state_root, m))
        .collect()
}

pub fn read_between(state_root: &Path, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<HookEvent> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for path in month_paths(state_root, from, to) {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        for e in parse_lines(&bytes) {
            let inside = clock::parse(&e.ts).is_some_and(|t| from <= t && t <= to);
            if inside && seen.insert(e.event_id.clone()) {
                out.push(e);
            }
        }
    }
    out
}

#[derive(Debug)]
struct Tailed {
    identity: (u64, u64),
    offset: u64,
}

#[derive(Debug, Default)]
pub struct HookTail {
    files: BTreeMap<PathBuf, Tailed>,
    rows: Vec<HookEvent>,
    ids: HashSet<String>,
}

fn read_complete(path: &Path, offset: u64) -> std::io::Result<(Vec<HookEvent>, u64)> {
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    Ok((parse_lines(&bytes[..complete]).collect(), complete as u64))
}

impl HookTail {
    pub fn rows(&self) -> &[HookEvent] {
        &self.rows
    }

    pub fn tick(&mut self, state_root: &Path, now: DateTime<Utc>) -> bool {
        let since = now - Duration::days(HOOK_MEMORY_DAYS);
        let paths = month_paths(state_root, since, now);
        self.files.retain(|p, _| paths.contains(p));
        let mut changed = false;
        for path in paths {
            changed |= self.follow(path, since);
        }
        self.evict(since) || changed
    }

    fn follow(&mut self, path: PathBuf, since: DateTime<Utc>) -> bool {
        let Ok(meta) = std::fs::metadata(&path) else {
            self.files.remove(&path);
            return false;
        };
        let identity = super::cursor::file_identity(&meta);
        let start = match self.files.get(&path) {
            Some(t) if t.identity == identity && t.offset == meta.len() => return false,
            Some(t) if t.identity == identity && t.offset < meta.len() => t.offset,
            _ => 0,
        };
        let Ok((rows, read)) = read_complete(&path, start) else {
            return false;
        };
        let offset = start + read;
        self.files.insert(path, Tailed { identity, offset });
        self.add(rows, since)
    }

    fn add(&mut self, rows: Vec<HookEvent>, since: DateTime<Utc>) -> bool {
        let before = self.rows.len();
        for row in rows {
            let recent = clock::parse(&row.ts).is_some_and(|t| t >= since);
            if recent && self.ids.insert(row.event_id.clone()) {
                self.rows.push(row);
            }
        }
        self.rows.len() != before
    }

    fn evict(&mut self, since: DateTime<Utc>) -> bool {
        let before = self.rows.len();
        let ids = &mut self.ids;
        self.rows.retain(|r| {
            let keep = clock::parse(&r.ts).is_some_and(|t| t >= since);
            if !keep {
                ids.remove(&r.event_id);
            }
            keep
        });
        self.rows.len() != before
    }
}

fn month_of(name: &str) -> Option<NaiveDate> {
    let month = name.strip_prefix(PREFIX)?.strip_suffix(".jsonl")?;
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

pub fn prune(state_root: &Path, now: DateTime<Utc>) -> Result<usize> {
    let cutoff = (now - Duration::days(HOOK_RETENTION_DAYS)).date_naive();
    let Ok(entries) = std::fs::read_dir(super::dir(state_root)) else {
        return Ok(0);
    };
    let old: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|e| Some((month_of(e.file_name().to_str()?)?, e.path())))
        .filter(|(first, _)| next_month(*first).pred_opt().unwrap_or(*first) < cutoff)
        .map(|(_, path)| path)
        .collect();
    for path in &old {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    }
    Ok(old.len())
}
