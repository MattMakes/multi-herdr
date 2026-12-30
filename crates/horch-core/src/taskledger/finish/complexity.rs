use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Deserialize;

use rusqlite::Connection;

use super::group::{self, Part};
use super::{held_task, live_worktree, require_worktree, scoped_diff, work_dir};
use super::{CodexSandbox, Ctx, Outcome, Tools};
use crate::harness::pane_check::CheckCommand;
use crate::taskledger::evidence::create_log;
use crate::taskledger::runs;
use crate::taskledger::workers::Worker;

mod config;

#[derive(Clone, Copy)]
pub struct Place<'a> {
    dir: &'a Path,
    codex: Option<(&'a CodexSandbox, &'a Worker)>,
}

impl<'a> Place<'a> {
    pub fn host(dir: &'a Path) -> Place<'a> {
        Place { dir, codex: None }
    }

    fn of(tools: &'a Tools, worker: Option<&'a Worker>, dir: &'a Path) -> Place<'a> {
        let codex = worker
            .filter(|w| tools.codex.runs(w))
            .map(|w| (&tools.codex, w));
        Place { dir, codex }
    }

    fn command(&self, mut cmd: Command) -> Result<CheckCommand> {
        crate::runtime::process::scrub_child_env(&mut cmd);
        match self.codex {
            Some((codex, worker)) => codex.command(worker, self.dir, &cmd),
            None => Ok(cmd.into()),
        }
    }

    fn note(&self) -> String {
        self.codex.map_or_else(String::new, |(codex, _)| {
            format!(
                " in the codex sandbox, which lets it write only the worktree and {}",
                codex.open_folders()
            )
        })
    }
}

pub const EXTENSIONS: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "py"];

#[derive(Debug, Deserialize)]
struct Analysis {
    #[serde(default)]
    files: Vec<File>,
    #[serde(default)]
    violations: Vec<Violation>,
}

#[derive(Debug, Deserialize)]
struct File {
    #[serde(rename = "filePath")]
    file_path: String,
    #[serde(default)]
    functions: Vec<Function>,
}

#[derive(Debug, Deserialize)]
struct Function {
    #[serde(default)]
    line: u64,
}

#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct Violation {
    #[serde(rename = "functionName")]
    pub function_name: String,
    #[serde(rename = "filePath")]
    pub file_path: String,
    pub line: u64,
    pub metric: String,
    pub value: f64,
    pub threshold: f64,
}

pub fn changed_lines(diff: &str) -> BTreeMap<String, Vec<(u64, u64)>> {
    let mut out: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
    let mut file: Option<String> = None;
    for line in diff.lines() {
        if let Some(f) = line.strip_prefix("+++ ") {
            file = f.strip_prefix("b/").map(|s| s.to_string());
        } else if let (Some(f), Some(range)) = (&file, hunk_range(line)) {
            out.entry(f.clone()).or_default().push(range);
        }
    }
    out
}

fn hunk_range(line: &str) -> Option<(u64, u64)> {
    let rest = line.strip_prefix("@@ ")?;
    let plus = &rest.split_whitespace().find(|t| t.starts_with('+'))?[1..];
    let (start, count) = match plus.split_once(',') {
        Some((s, c)) => (s.parse::<u64>().unwrap_or(0), c.parse::<u64>().unwrap_or(1)),
        None => (plus.parse::<u64>().unwrap_or(0), 1),
    };
    (count > 0).then(|| (start, start + count - 1))
}

fn rel(p: &str, root: &Path) -> String {
    Path::new(p)
        .strip_prefix(root)
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|_| p.trim_start_matches("./").to_string())
}

type Ends = BTreeMap<String, BTreeMap<u64, u64>>;

fn to_next_start(starts: &[u64]) -> BTreeMap<u64, u64> {
    let mut ends = BTreeMap::new();
    for (i, start) in starts.iter().enumerate() {
        let limit = starts.get(i + 1).map_or(u64::MAX, |next| next - 1);
        ends.insert(*start, limit);
    }
    ends
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_bracket_line(line: &str) -> bool {
    line.trim_start()
        .starts_with(['{', '}', '(', ')', '[', ']'])
}

fn open_triple_quote(line: &str) -> Option<&'static str> {
    ["\"\"\"", "'''"]
        .into_iter()
        .find(|q| line.matches(q).count() % 2 == 1)
}

fn body_end(lines: &[&str], start: u64, limit: u64) -> u64 {
    let Some(head) = start.checked_sub(1).and_then(|i| lines.get(i as usize)) else {
        return limit;
    };
    let base = indent(head);
    let mut end = start;
    let mut quote: Option<&str> = None;
    for (n, line) in (start + 1..=limit).zip(lines.iter().skip(start as usize)) {
        if let Some(q) = quote {
            end = n;
            quote = (line.matches(q).count() % 2 == 0).then_some(q);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        if indent(line) <= base && !is_bracket_line(line) {
            break;
        }
        end = n;
        quote = open_triple_quote(line);
    }
    end
}

#[derive(Clone, Copy)]
struct Quote {
    raw: bool,
    hashes: usize,
}

#[derive(Default)]
struct Braces {
    depth: usize,
    opened: bool,
    quote: Option<Quote>,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn raw_open(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let word_start = i == 0
        || !is_ident(chars[i - 1])
        || (chars[i - 1] == 'b' && (i == 1 || !is_ident(chars[i - 2])));
    if chars[i] != 'r' || !word_start {
        return None;
    }
    let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
    (chars.get(i + 1 + hashes) == Some(&'"')).then_some((hashes, i + hashes + 2))
}

fn char_literal_end(chars: &[char], i: usize) -> usize {
    match chars.get(i + 1) {
        Some('\\') => chars
            .iter()
            .skip(i + 3)
            .position(|c| *c == '\'')
            .map_or(i + 1, |p| i + 4 + p),
        _ if chars.get(i + 2) == Some(&'\'') => i + 3,
        _ => i + 1,
    }
}

impl Braces {
    fn in_quote(&mut self, chars: &[char], i: usize, q: Quote) -> usize {
        if !q.raw && chars[i] == '\\' {
            return i + 2;
        }
        let tail = chars.iter().skip(i + 1).take(q.hashes);
        if chars[i] == '"' && tail.filter(|c| **c == '#').count() == q.hashes {
            self.quote = None;
            return i + 1 + q.hashes;
        }
        i + 1
    }

    fn in_code(&mut self, chars: &[char], i: usize) -> (usize, bool) {
        if let Some((hashes, next)) = raw_open(chars, i) {
            self.quote = Some(Quote { raw: true, hashes });
            return (next, false);
        }
        match chars[i] {
            '"' => {
                self.quote = Some(Quote {
                    raw: false,
                    hashes: 0,
                });
                (i + 1, false)
            }
            '\'' => (char_literal_end(chars, i), false),
            '/' if chars.get(i + 1) == Some(&'/') => (chars.len(), false),
            '{' => {
                self.depth += 1;
                self.opened = true;
                (i + 1, false)
            }
            '}' => {
                self.depth = self.depth.saturating_sub(1);
                (i + 1, self.opened && self.depth == 0)
            }
            _ => (i + 1, false),
        }
    }

    fn closes_on(&mut self, line: &str) -> bool {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let (next, closed) = match self.quote {
                Some(q) => (self.in_quote(&chars, i, q), false),
                None => self.in_code(&chars, i),
            };
            if closed {
                return true;
            }
            i = next;
        }
        false
    }
}

fn rust_body_end(lines: &[&str], start: u64, limit: u64) -> u64 {
    let mut braces = Braces::default();
    let from = start.saturating_sub(1) as usize;
    (start..)
        .zip(lines.iter().skip(from))
        .find(|(_, line)| braces.closes_on(line))
        .map_or(limit, |(n, _)| n)
}

fn body_ends(
    source: &str,
    starts: &[u64],
    end_of: fn(&[&str], u64, u64) -> u64,
) -> BTreeMap<u64, u64> {
    let lines: Vec<&str> = source.lines().collect();
    to_next_start(starts)
        .into_iter()
        .map(|(start, limit)| (start, end_of(&lines, start, limit)))
        .collect()
}

fn keep_changed(
    found: Vec<Violation>,
    ends: &Ends,
    changed: &BTreeMap<String, Vec<(u64, u64)>>,
) -> Vec<Violation> {
    let mut out = Vec::new();
    for v in found {
        let Some(ranges) = changed.get(&v.file_path) else {
            continue;
        };
        let end = ends
            .get(&v.file_path)
            .and_then(|e| e.range(..=v.line).next_back())
            .map_or(u64::MAX, |(_, end)| *end);
        if ranges.iter().any(|(a, b)| *a <= end && *b >= v.line) {
            out.push(v);
        }
    }
    out
}

pub fn in_changed_functions(
    json: &str,
    changed: &BTreeMap<String, Vec<(u64, u64)>>,
    root: &Path,
) -> Result<Vec<Violation>> {
    let a: Analysis = serde_json::from_str(json).context("reading the analyser's JSON")?;
    let mut ends: Ends = BTreeMap::new();
    for f in &a.files {
        let mut lines: Vec<u64> = f.functions.iter().map(|x| x.line).collect();
        lines.sort();
        let path = rel(&f.file_path, root);
        let spans = match std::fs::read_to_string(root.join(&path)) {
            Ok(source) => body_ends(&source, &lines, body_end),
            Err(_) => to_next_start(&lines),
        };
        ends.insert(path, spans);
    }
    let found = a
        .violations
        .into_iter()
        .map(|mut v| {
            v.file_path = rel(&v.file_path, root);
            v
        })
        .collect();
    Ok(keep_changed(found, &ends, changed))
}

const CLIPPY_LINTS: &[(&str, &str)] = &[
    ("clippy::cognitive_complexity", "cognitiveComplexity"),
    ("clippy::too_many_lines", "functionLength"),
    ("clippy::too_many_arguments", "parameterCount"),
];

#[derive(Debug, Deserialize)]
struct CargoLine {
    #[serde(default)]
    reason: String,
    message: Option<Diagnostic>,
}

#[derive(Debug, Deserialize)]
struct Diagnostic {
    message: String,
    code: Option<Code>,
    #[serde(default)]
    spans: Vec<Span>,
}

#[derive(Debug, Deserialize)]
struct Code {
    code: String,
}

#[derive(Debug, Deserialize)]
struct Span {
    file_name: String,
    line_start: u64,
    is_primary: bool,
    column_start: usize,
    column_end: usize,
    #[serde(default)]
    text: Vec<SpanText>,
}

#[derive(Debug, Deserialize)]
struct SpanText {
    text: String,
}

fn metric(d: &Diagnostic) -> Option<&'static str> {
    let code = d.code.as_ref()?.code.as_str();
    CLIPPY_LINTS
        .iter()
        .find(|(lint, _)| *lint == code)
        .map(|(_, m)| *m)
}

fn work_rel(file: &str, root: &Path, dir: &Path) -> String {
    let joined = root.join(file);
    let full = joined.canonicalize().unwrap_or_else(|_| joined.clone());
    let base = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    full.strip_prefix(&base)
        .or_else(|_| joined.strip_prefix(dir))
        .map(|r| r.to_string_lossy().into_owned())
        .unwrap_or_else(|_| file.trim_start_matches("./").to_string())
}

#[derive(Debug, Deserialize)]
struct Metadata {
    workspace_root: PathBuf,
}

fn workspace_root(place: Place<'_>, krate: &Path) -> Result<std::result::Result<PathBuf, String>> {
    let mut cmd = Command::new("cargo");
    cmd.args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(krate);
    let out = place
        .command(cmd)?
        .output()
        .context("running cargo metadata")?;
    if !out.status.success() {
        return Ok(Err(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    let m: Metadata =
        serde_json::from_slice(&out.stdout).context("reading the cargo metadata JSON")?;
    Ok(Ok(m.workspace_root))
}

fn push_new(out: &mut Vec<Violation>, v: Violation) {
    if !out
        .iter()
        .any(|o| o.file_path == v.file_path && o.line == v.line && o.metric == v.metric)
    {
        out.push(v);
    }
}

fn clippy_violation(line: &str, root: &Path, dir: &Path) -> Option<Violation> {
    let CargoLine { reason, message } = serde_json::from_str::<CargoLine>(line).ok()?;
    let d = message.filter(|_| reason == "compiler-message")?;
    let metric = metric(&d)?;
    let span = d.spans.iter().find(|s| s.is_primary)?;
    let (value, threshold) = score(&d.message).unwrap_or((0.0, 0.0));
    Some(Violation {
        function_name: name(span),
        file_path: work_rel(&span.file_name, root, dir),
        line: span.line_start,
        metric: metric.to_string(),
        value,
        threshold,
    })
}

pub fn clippy_violations(json: &str, root: &Path, dir: &Path) -> Vec<Violation> {
    let mut out: Vec<Violation> = Vec::new();
    for v in json.lines().filter_map(|l| clippy_violation(l, root, dir)) {
        push_new(&mut out, v);
    }
    out
}

fn score(message: &str) -> Option<(f64, f64)> {
    let inner = message.rsplit_once('(')?.1.split_once(')')?.0;
    let (value, threshold) = inner.split_once('/')?;
    Some((value.trim().parse().ok()?, threshold.trim().parse().ok()?))
}

fn name(span: &Span) -> String {
    let Some(t) = span.text.first() else {
        return String::new();
    };
    let tail = t.text.chars().skip(span.column_start.saturating_sub(1));
    let slice: String = if span.text.len() == 1 {
        tail.take(span.column_end.saturating_sub(span.column_start))
            .collect()
    } else {
        tail.collect()
    };
    signature_name(&slice).unwrap_or(slice)
}

fn signature_name(slice: &str) -> Option<String> {
    let mut words = slice.split_whitespace();
    words.find(|w| *w == "fn")?;
    let ident = words.next()?.split(['<', '(']).next()?;
    Some(ident.to_string())
}

fn fn_starts(source: &str) -> Vec<u64> {
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| starts_fn(l))
        .map(|(i, _)| i as u64 + 1)
        .collect()
}

fn starts_fn(line: &str) -> bool {
    const QUALIFIERS: &[&str] = &["const", "async", "unsafe", "extern", "default", "\"C\""];
    for w in line.split_whitespace() {
        if w == "fn" {
            return true;
        }
        if !(w.starts_with("pub") || QUALIFIERS.contains(&w)) {
            return false;
        }
    }
    false
}

fn nearest_crate(dir: &Path, file: &str) -> Option<PathBuf> {
    let mut folder = dir.join(file).parent()?.to_path_buf();
    loop {
        if folder.join("Cargo.toml").is_file() {
            return Some(folder);
        }
        if folder == dir || !folder.pop() || !folder.starts_with(dir) {
            return None;
        }
    }
}

fn rust_crates(names: &str, dir: &Path) -> BTreeMap<PathBuf, Vec<String>> {
    let mut by: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for f in names.lines().filter(|f| f.ends_with(".rs")) {
        if let Some(krate) = nearest_crate(dir, f) {
            by.entry(krate).or_default().push(f.to_string());
        }
    }
    by
}

fn clippy_evidence(evidence_dir: &Path, seq: i64, i: usize) -> PathBuf {
    evidence_dir.join(match i {
        0 => format!("{seq}-clippy.json"),
        n => format!("{seq}-clippy-{}.json", n + 1),
    })
}

fn clippy(krate: &Path) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.args([
        "clippy",
        "--quiet",
        "--workspace",
        "--all-targets",
        "--message-format=json",
        "--",
        "-A",
        "clippy::all",
    ]);
    for (lint, _) in CLIPPY_LINTS {
        cmd.args(["-W", lint]);
    }
    cmd.args(["--cap-lints", "warn"]).current_dir(krate);
    cmd
}

fn analyse_rust(
    place: Place<'_>,
    krate: &Path,
    evidence: &Path,
) -> Result<std::result::Result<Vec<Violation>, Outcome>> {
    let root = match workspace_root(place, krate)? {
        Ok(root) => root,
        Err(stderr) => {
            return Ok(Err(Outcome::fail(
                "cargo metadata failed",
                None,
                &format!(
                    "cargo metadata failed in {}{}; fix the crate, commit, then run finish again: {stderr}",
                    krate.display(),
                    place.note()
                ),
            )))
        }
    };
    let mut cmd = place.command(clippy(krate))?;
    cmd.stdout(create_log(evidence)?);
    let out = cmd.output().context("running cargo clippy")?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = stderr.trim().lines().rev().take(20).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Ok(Err(Outcome::fail(
            "clippy failed",
            Some(evidence.to_path_buf()),
            &format!(
                "cargo clippy failed{}; fix the build, commit, then run finish again: {}. Full output: {}",
                place.note(),
                tail.join("\n"),
                evidence.display()
            ),
        )));
    }
    let json = std::fs::read_to_string(evidence)?;
    Ok(Ok(clippy_violations(&json, &root, place.dir)))
}

fn rust_ends<'a>(dir: &Path, files: impl Iterator<Item = &'a String>) -> Ends {
    files
        .map(|f| {
            let text = std::fs::read_to_string(dir.join(f)).unwrap_or_default();
            (
                f.clone(),
                body_ends(&text, &fn_starts(&text), rust_body_end),
            )
        })
        .collect()
}

fn sources(names: &str) -> Vec<String> {
    names
        .lines()
        .filter(|f| {
            Path::new(f)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| EXTENSIONS.contains(&e))
        })
        .map(|s| s.to_string())
        .collect()
}

const NO_SOURCES: &str = "No source files found matching the provided patterns";

struct Analyser<'a> {
    node: &'a Path,
    cli: &'a Path,
    place: Place<'a>,
}

impl Analyser<'_> {
    fn command(&self, files: &[String], config: Option<&Path>) -> Command {
        let mut cmd = if self.cli.extension().is_some_and(|e| e == "js") {
            let mut c = Command::new(self.node);
            c.arg(self.cli);
            c
        } else {
            Command::new(self.cli)
        };
        cmd.args(["--format", "json", "--threshold-action", "none"]);
        if let Some(config) = config {
            cmd.arg("--config").arg(config);
        }
        cmd.args(files).current_dir(self.place.dir);
        cmd
    }
}

fn violations(found: &[Violation], evidence: &[PathBuf]) -> Outcome {
    let list: Vec<String> = found.iter().take(10).map(finding_line).collect();
    let paths: Vec<String> = evidence.iter().map(|p| p.display().to_string()).collect();
    Outcome::fail(
        &format!("{} violations", found.len()),
        evidence.first().cloned(),
        &format!(
            "reduce the complexity of every function you changed, commit, then run finish again: {}. Run horch ledger complexity for the full list. Full analysis: {}",
            list.join("; "),
            paths.join(", ")
        ),
    )
}

impl Analyser<'_> {
    fn run(
        &self,
        files: &[String],
        config: Option<&Path>,
        evidence: &Path,
    ) -> Result<std::result::Result<Option<String>, Outcome>> {
        let mut cmd = self.place.command(self.command(files, config))?;
        cmd.stdout(create_log(evidence)?);
        let out = cmd
            .output()
            .with_context(|| format!("running {}", self.cli.display()))?;
        let json = std::fs::read_to_string(evidence)?;
        if json.trim().is_empty() {
            if String::from_utf8_lossy(&out.stderr).contains(NO_SOURCES) {
                return Ok(Ok(None));
            }
            return Ok(Err(Outcome::fail(
                "no output",
                Some(evidence.to_path_buf()),
                &format!(
                    "the analyser printed nothing{}: {}",
                    self.place.note(),
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
            )));
        }
        Ok(Ok(Some(json)))
    }

    fn run_groups(
        &self,
        files: &[String],
        evidence_dir: &Path,
        seq: i64,
    ) -> Result<std::result::Result<Vec<(PathBuf, String)>, Outcome>> {
        let mut reports = Vec::new();
        for (i, (cfg, group)) in config::groups(self.place.dir, files)
            .into_iter()
            .enumerate()
        {
            let name = match i {
                0 => format!("{seq}-complexity.json"),
                n => format!("{seq}-complexity-{}.json", n + 1),
            };
            let path = evidence_dir.join(name);
            match self.run(&group, cfg.as_deref(), &path)? {
                Ok(Some(json)) => reports.push((path, json)),
                Ok(None) => {}
                Err(failed) => return Ok(Err(failed)),
            }
        }
        Ok(Ok(reports))
    }
}

pub const GDCOMPLEXITY_PY: &str = include_str!("../../../../../scripts/godot/gdcomplexity.py");

pub const GDSCRIPT_INSTALL_HINT: &str =
    "install uv, or make the python3 on PATH import gdtoolkit: python3 -m venv <dir>, \
     then <dir>/bin/python3 -m pip install gdtoolkit==4.5.0, and put <dir>/bin first on PATH";

#[derive(Debug, Clone, PartialEq)]
pub enum GdRunner {
    Uv(PathBuf),
    Python(PathBuf, &'static str),
}

const INSTALLED_MODULES_ONLY: &str = "import sys\nsys.path[:] = [p for p in sys.path if p]\n";

fn succeeds(place: Place<'_>, program: &Path, args: &[&str]) -> bool {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(place.dir);
    let Ok(mut cmd) = place.command(cmd) else {
        return false;
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.status().is_ok_and(|s| s.success())
}

pub fn gdscript_runner(place: Place<'_>, uv: &Path, python: &Path) -> Option<GdRunner> {
    if succeeds(place, uv, &["--version"]) {
        return Some(GdRunner::Uv(uv.to_path_buf()));
    }
    let probe = format!("{INSTALLED_MODULES_ONLY}import gdtoolkit.parser");
    ["-I", "-B"]
        .into_iter()
        .find(|flag| succeeds(place, python, &[flag, "-c", &probe]))
        .map(|flag| GdRunner::Python(python.to_path_buf(), flag))
}

impl GdRunner {
    pub fn gdcomplexity_command(
        &self,
        cli: Option<&Path>,
        files: &[String],
        config: Option<&Path>,
        dir: &Path,
    ) -> Command {
        let mut cmd = match self {
            GdRunner::Uv(uv) => {
                let mut c = Command::new(uv);
                c.args([
                    "run",
                    "--quiet",
                    "--no-project",
                    "--with",
                    "gdtoolkit==4.5.0",
                    "python3",
                    "-I",
                ]);
                c
            }
            GdRunner::Python(python, flag) => {
                let mut c = Command::new(python);
                c.arg(flag);
                c
            }
        };
        match cli {
            Some(cli) => cmd.arg(cli),
            None => cmd
                .arg("-c")
                .arg(format!("{INSTALLED_MODULES_ONLY}{GDCOMPLEXITY_PY}")),
        };
        cmd.args(["--format", "json"]);
        if let Some(config) = config {
            cmd.arg("--config").arg(config);
        }
        cmd.args(files).current_dir(dir);
        cmd
    }
}

pub fn no_gdscript_analyser() -> Outcome {
    Outcome::fail(
        "no gdscript analyser",
        None,
        &format!(
            "changed .gd files need gdcomplexity, which runs through uv or python3 with gdtoolkit; {GDSCRIPT_INSTALL_HINT}, then run finish again"
        ),
    )
}

fn gd_sources(names: &str) -> Vec<String> {
    names
        .lines()
        .filter(|f| f.ends_with(".gd"))
        .map(str::to_string)
        .collect()
}

fn gd_evidence(evidence_dir: &Path, seq: i64, i: usize) -> PathBuf {
    evidence_dir.join(match i {
        0 => format!("{seq}-gdcomplexity.json"),
        n => format!("{seq}-gdcomplexity-{}.json", n + 1),
    })
}

fn run_gdcomplexity(
    place: Place<'_>,
    cmd: Command,
    evidence: &Path,
) -> Result<std::result::Result<String, Outcome>> {
    let mut cmd = place.command(cmd)?;
    cmd.stdout(create_log(evidence)?);
    let out = cmd.output().context("running gdcomplexity")?;
    let json = std::fs::read_to_string(evidence)?;
    if out.status.success() && !json.trim().is_empty() {
        return Ok(Ok(json));
    }
    Ok(Err(Outcome::fail(
        "gdcomplexity failed",
        Some(evidence.to_path_buf()),
        &format!(
            "gdcomplexity could not analyse the changed .gd files{}. Read its error: a parse error means fix the .gd file and commit; else gdtoolkit==4.5.0 cannot be installed or imported, or gdcomplexity has a defect. Then run finish again. Error: {}",
            place.note(),
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    )))
}

pub struct GdRoute<'a> {
    pub runner: &'a GdRunner,
    pub cli: Option<&'a Path>,
    pub place: Place<'a>,
}

impl GdRoute<'_> {
    pub fn reports(
        &self,
        files: &[String],
        evidence_dir: &Path,
        seq: i64,
    ) -> Result<std::result::Result<Vec<(PathBuf, String)>, Outcome>> {
        let mut reports = Vec::new();
        for (i, (cfg, group)) in config::groups(self.place.dir, files)
            .into_iter()
            .enumerate()
        {
            let path = gd_evidence(evidence_dir, seq, i);
            let cmd =
                self.runner
                    .gdcomplexity_command(self.cli, &group, cfg.as_deref(), self.place.dir);
            match run_gdcomplexity(self.place, cmd, &path)? {
                Ok(json) => reports.push((path, json)),
                Err(failed) => return Ok(Err(failed)),
            }
        }
        Ok(Ok(reports))
    }
}

type RustFindings = (Vec<Violation>, Vec<PathBuf>);

pub fn rust_violations(
    place: Place<'_>,
    crates: &BTreeMap<PathBuf, Vec<String>>,
    changed: &BTreeMap<String, Vec<(u64, u64)>>,
    evidence_dir: &Path,
    seq: i64,
) -> Result<std::result::Result<RustFindings, Outcome>> {
    let mut found = Vec::new();
    let mut evidence = Vec::new();
    let ends = rust_ends(place.dir, changed.keys());
    for (i, krate) in crates.keys().enumerate() {
        let path = clippy_evidence(evidence_dir, seq, i);
        let group = match analyse_rust(place, krate, &path)? {
            Ok(group) => group,
            Err(failed) => return Ok(Err(failed)),
        };
        for v in keep_changed(group, &ends, changed) {
            push_new(&mut found, v);
        }
        evidence.push(path);
    }
    Ok(Ok((found, evidence)))
}

pub const NOT_APPLICABLE: &str = "no changed file is in a language that the analyser (TypeScript, JavaScript, Python), clippy (Rust) or gdcomplexity (GDScript) reads";

type Reports = std::result::Result<Vec<(PathBuf, String)>, Outcome>;

pub struct Scope<'a> {
    pub tools: &'a Tools,
    pub dir: &'a Path,
    pub base: &'a str,
    pub files: &'a [String],
    pub evidence_dir: &'a Path,
    pub seq: i64,
}

impl Scope<'_> {
    fn diff(&self, flags: &[&str]) -> Result<String> {
        let range = [format!("{}...HEAD", self.base)];
        let args = scoped_diff(flags, &range, self.files);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.tools.git.run(self.dir, &args)
    }
}

pub enum Judged {
    NotApplicable(&'static str),
    Failed(Outcome),
    Found {
        found: Vec<Violation>,
        evidence: Vec<PathBuf>,
        files: usize,
    },
}

fn analyser_reports(s: &Scope<'_>, place: Place<'_>, files: &[String]) -> Result<Reports> {
    if files.is_empty() {
        return Ok(Ok(Vec::new()));
    }
    let Some(cli) = &s.tools.complexity_cli else {
        return Ok(Err(Outcome::fail(
            "no analyser",
            None,
            "the complexity analyser was not found. A release installs it next to horch: run horch self-update. For a source build, install the software plugin's complexity-sweep skill (and run npm install in its code/core and code/cli), or set HORCH_COMPLEXITY_CLI to its code/cli/dist/index.js",
        )));
    };
    let analyser = Analyser {
        node: &s.tools.node,
        cli,
        place,
    };
    analyser.run_groups(files, s.evidence_dir, s.seq)
}

fn gd_reports(s: &Scope<'_>, place: Place<'_>, gd: &[String]) -> Result<Reports> {
    if gd.is_empty() {
        return Ok(Ok(Vec::new()));
    }
    let Some(runner) = gdscript_runner(place, Path::new("uv"), Path::new("python3")) else {
        return Ok(Err(no_gdscript_analyser()));
    };
    let route = GdRoute {
        runner: &runner,
        cli: s.tools.gdcomplexity_cli.as_deref(),
        place,
    };
    route.reports(gd, s.evidence_dir, s.seq)
}

pub fn judge(s: &Scope<'_>) -> Result<Judged> {
    judge_in(s, Place::host(s.dir))
}

fn judge_in(s: &Scope<'_>, place: Place<'_>) -> Result<Judged> {
    let names = s.diff(&["--name-only", "--diff-filter=AMR"])?;
    let files = sources(&names);
    let rust = rust_crates(&names, s.dir);
    let gd = gd_sources(&names);
    if files.is_empty() && rust.is_empty() && gd.is_empty() {
        return Ok(Judged::NotApplicable(NOT_APPLICABLE));
    }
    let mut reports = match analyser_reports(s, place, &files)? {
        Ok(r) => r,
        Err(failed) => return Ok(Judged::Failed(failed)),
    };
    if !files.is_empty() && reports.is_empty() && rust.is_empty() && gd.is_empty() {
        return Ok(Judged::NotApplicable(NO_ANALYSABLE));
    }
    match gd_reports(s, place, &gd)? {
        Ok(r) => reports.extend(r),
        Err(failed) => return Ok(Judged::Failed(failed)),
    }
    let diff = s.diff(&["-U0"])?;
    let changed = changed_lines(&diff);
    let mut found = Vec::new();
    let mut evidence = Vec::new();
    for (path, json) in reports {
        found.extend(in_changed_functions(&json, &changed, s.dir)?);
        evidence.push(path);
    }
    match rust_violations(place, &rust, &changed, s.evidence_dir, s.seq)? {
        Ok((v, paths)) => {
            found.extend(v);
            evidence.extend(paths);
        }
        Err(failed) => return Ok(Judged::Failed(failed)),
    }
    let rust_files: usize = rust.values().map(Vec::len).sum();
    Ok(Judged::Found {
        found,
        evidence,
        files: files.len() + rust_files + gd.len(),
    })
}

pub const NO_ANALYSABLE: &str = "no analysable source files";

pub fn finding_line(v: &Violation) -> String {
    format!(
        "{}:{} {} {}={} (max {})",
        v.file_path, v.line, v.function_name, v.metric, v.value, v.threshold
    )
}

pub fn step(cx: &Ctx<'_>) -> Result<Outcome> {
    if let Some(o) = cx.without_worktree() {
        return Ok(o);
    }
    let base = cx.diff_base()?;
    let scope = Scope {
        tools: cx.tools,
        dir: &cx.dir,
        base: &base,
        files: cx.part.files(),
        evidence_dir: &cx.evidence_dir,
        seq: cx.seq,
    };
    let judge_at = |dir: &Path| {
        judge_in(
            &Scope { dir, ..scope },
            Place::of(cx.tools, Some(cx.worker), dir),
        )
    };
    let judged = match (judge_at(&cx.dir)?, &cx.part) {
        (Judged::Failed(failed), Part::Member(work)) => {
            match group::on_clean_copy(cx, work, judge_at)? {
                Some((judged, _)) => judged,
                None => Judged::Failed(failed),
            }
        }
        (judged, _) => judged,
    };
    let tree = cx.tree().ok();
    let outcome = match judged {
        Judged::NotApplicable(note) => Outcome::not_applicable(note),
        Judged::Failed(failed) => return Ok(failed),
        Judged::Found {
            found,
            evidence,
            files,
        } if found.is_empty() => Outcome::pass(
            "0 violations",
            evidence.first().cloned(),
            &format!("{files} files analysed"),
        ),
        Judged::Found {
            found, evidence, ..
        } => violations(&found, &evidence),
    };
    Ok(outcome.judged(tree))
}

pub struct ClaimedScope {
    pub dir: PathBuf,
    pub base: String,
    pub files: Vec<String>,
}

pub fn claimed_scope(conn: &Connection, tools: &Tools, worker_id: &str) -> Result<ClaimedScope> {
    let (w, task) = held_task(conn, worker_id)?;
    let run = runs::get(conn, &task.run_id)?;
    let root = PathBuf::from(&run.project_root);
    let wt = live_worktree(conn, &task)?;
    require_worktree(conn, &task, wt.as_ref())?;
    let dir = work_dir(wt.as_ref(), &root);
    let part = Part::member(conn, &tools.git, &run, &task, wt.as_ref())?;
    let cx = Ctx {
        tools,
        run: &run,
        task: &task,
        worker: &w,
        worktree: wt,
        dir: dir.clone(),
        root,
        evidence_dir: PathBuf::new(),
        seq: 0,
        default_check: None,
        part,
        passed_check: &Default::default(),
    };
    Ok(ClaimedScope {
        base: cx.diff_base()?,
        files: cx.part.files().to_vec(),
        dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taskledger::git::Git;

    #[test]
    fn only_violations_in_changed_functions_count() {
        let diff = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -10,0 +11,3 @@ fn x\n+a\n+b\n+c\n";
        let changed = changed_lines(diff);
        assert_eq!(changed["src/a.ts"], vec![(11, 13)]);
        let json = r#"{"files":[{"filePath":"src/a.ts","functions":[{"name":"f","line":1},{"name":"g","line":9},{"name":"h","line":30}]}],
          "violations":[
            {"functionName":"g","filePath":"src/a.ts","line":9,"metric":"cyclomaticComplexity","value":12,"threshold":10,"severity":"warn"},
            {"functionName":"h","filePath":"src/a.ts","line":30,"metric":"abcScore","value":40,"threshold":30,"severity":"warn"}]}"#;
        let v = in_changed_functions(json, &changed, Path::new("/repo")).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].function_name, "g");
    }

    const SHEETS_PY: &str = "def fin(x):\n    if x is None:\n        return x\n    return min(x, 1e300)\n\n\nFONTS = dict(F=dict(name=\"Arial\"),\n             B=dict(name=\"Arial\", bold=True))\nDASH_NEVER = 'IFERROR(INDEX({0}))'\nDASH_LULLS = '=COUNTIF({lull})'\n\n\ndef col_letter(i):\n    return chr(64 + i)\n";

    fn sheets_violations(hunk: (u64, u64)) -> Vec<Violation> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("pw_sheets.py"), SHEETS_PY).unwrap();
        let json = r#"{"files":[{"filePath":"pw_sheets.py","functions":[{"name":"fin","line":1},{"name":"col_letter","line":13}]}],
          "violations":[
            {"functionName":"fin","filePath":"pw_sheets.py","line":1,"metric":"scopeDepthRatio","value":1.4,"threshold":1.3,"severity":"warn"}]}"#;
        let changed = BTreeMap::from([("pw_sheets.py".to_string(), vec![hunk])]);
        in_changed_functions(json, &changed, dir.path()).unwrap()
    }

    #[test]
    fn a_hunk_on_module_code_after_a_function_does_not_charge_it() {
        assert_eq!(sheets_violations((10, 10)), vec![]);
        assert_eq!(sheets_violations((7, 8)), vec![]);
    }

    #[test]
    fn a_hunk_in_the_body_of_a_function_still_charges_it() {
        assert_eq!(sheets_violations((3, 3)).len(), 1);
        assert_eq!(sheets_violations((4, 4)).len(), 1);
        assert_eq!(sheets_violations((1, 1)).len(), 1);
    }

    #[test]
    fn a_function_ends_at_its_closing_bracket_and_not_at_the_next_function() {
        let js = "function f(a,\n  b) {\n  return a;\n}\n\nconst K = 1;\nconst L = [\n  2,\n];\n\nfunction g()\n{\n  return 1;\n}\n";
        let ends = body_ends(js, &[1, 11], body_end);
        assert_eq!(ends, BTreeMap::from([(1, 4), (11, 14)]));
    }

    const RUST_SRC: &str = "fn a(x: u32) -> u32 {\n    if x > 1 {\n        return 1;\n    }\n    x\n}\n\nconst K: u32 = 1;\n\nfn b() {}\n";

    fn rust_violations_for(hunk: (u64, u64)) -> Vec<Violation> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("lib.rs"), RUST_SRC).unwrap();
        let name = "lib.rs".to_string();
        let ends = rust_ends(dir.path(), std::iter::once(&name));
        let found = vec![Violation {
            function_name: "a".to_string(),
            file_path: name.clone(),
            line: 1,
            metric: "cognitiveComplexity".to_string(),
            value: 5.0,
            threshold: 2.0,
        }];
        keep_changed(found, &ends, &BTreeMap::from([(name, vec![hunk])]))
    }

    #[test]
    fn a_hunk_on_module_code_after_a_rust_function_does_not_charge_it() {
        assert_eq!(rust_violations_for((8, 8)), vec![]);
        assert_eq!(rust_violations_for((7, 8)), vec![]);
    }

    #[test]
    fn a_hunk_in_the_body_of_a_rust_function_still_charges_it() {
        assert_eq!(rust_violations_for((1, 1)).len(), 1);
        assert_eq!(rust_violations_for((3, 3)).len(), 1);
        assert_eq!(rust_violations_for((6, 6)).len(), 1);
    }

    #[test]
    fn a_rust_function_ends_at_its_closing_brace_past_strings_chars_and_lifetimes() {
        let src = "fn f<'a>(x: &'a str) -> &'a str\nwhere\n    'a: 'a,\n{\n    let _c = '{';\n    let _q = '\\'';\n    let _s = \"}\\\"{\";\n    let _r = r#\"\n}\n\"#;\n    x\n}\nconst K: u32 = 1;\n";
        let ends = body_ends(src, &fn_starts(src), rust_body_end);
        assert_eq!(ends, BTreeMap::from([(1, 12)]));
    }

    const PY_STRING_SRC: &str =
        "def f(x):\n    s = \"\"\"\nat column zero\n\"\"\"\n    return s\n\n\nFONT = 1\n";

    fn py_string_violations(hunk: (u64, u64)) -> Vec<Violation> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("m.py"), PY_STRING_SRC).unwrap();
        let json = r#"{"files":[{"filePath":"m.py","functions":[{"name":"f","line":1}]}],
          "violations":[
            {"functionName":"f","filePath":"m.py","line":1,"metric":"scopeDepthRatio","value":1.4,"threshold":1.3,"severity":"warn"}]}"#;
        let changed = BTreeMap::from([("m.py".to_string(), vec![hunk])]);
        in_changed_functions(json, &changed, dir.path()).unwrap()
    }

    #[test]
    fn a_python_function_does_not_end_inside_a_multi_line_string() {
        assert_eq!(py_string_violations((5, 5)).len(), 1);
        assert_eq!(py_string_violations((3, 3)).len(), 1);
    }

    #[test]
    fn a_hunk_after_a_python_function_with_a_multi_line_string_does_not_charge_it() {
        assert_eq!(py_string_violations((8, 8)), vec![]);
    }

    #[test]
    fn a_function_whose_source_is_missing_ends_at_the_next_start() {
        assert_eq!(
            to_next_start(&[3, 9]),
            BTreeMap::from([(3, 8), (9, u64::MAX)])
        );
        assert_eq!(body_end(&["x"], 0, 5), 5);
        assert_eq!(body_end(&["x"], 4, 6), 6);
    }

    #[test]
    fn changed_lines_reads_every_hunk_kind() {
        let diff = "@@ -1 +1 @@ before any file\n\
                    +++ b/a.ts\n@@ -1,0 +2 @@\n@@ -5,2 +7,0 @@ deleted only\n@@ -9 +10,2 @@\n\
                    +++ /dev/null\n@@ -1,3 +0,0 @@\n\
                    +++ b/b.py\n@@ -0,0 +1,4 @@\n";
        let changed = changed_lines(diff);
        assert_eq!(changed.len(), 2, "{changed:?}");
        assert_eq!(changed["a.ts"], vec![(2, 2), (10, 11)]);
        assert_eq!(changed["b.py"], vec![(1, 4)]);
    }

    #[test]
    fn trf_07_reads_clippy_findings_once_with_name_value_and_threshold() {
        let line = r#"{"reason":"compiler-message","message":{"message":"the function has a cognitive complexity of (5/2)","code":{"code":"clippy::cognitive_complexity","explanation":null},"spans":[{"file_name":"src/lib.rs","line_start":5,"is_primary":true,"column_start":8,"column_end":15,"text":[{"text":"pub fn tangled(v: &[u32]) -> u32 {"}]}]}}"#;
        let other = r#"{"reason":"compiler-message","message":{"message":"unused variable","code":{"code":"unused_variables"},"spans":[]}}"#;
        let json = format!("{line}\n{line}\n{other}\n{{\"reason\":\"build-finished\",\"success\":true}}\nnot json\n");
        let v = clippy_violations(&json, Path::new("/repo"), Path::new("/repo"));
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].function_name, "tangled");
        assert_eq!(v[0].file_path, "src/lib.rs");
        assert_eq!(v[0].line, 5);
        assert_eq!(v[0].metric, "cognitiveComplexity");
        assert_eq!((v[0].value, v[0].threshold), (5.0, 2.0));
    }

    #[test]
    fn trf_07_finds_the_lines_that_start_a_rust_function() {
        let src = "use x;\nfn a() {}\n    pub(crate) async fn b() {\n        let f = |x| x;\n    }\npub extern \"C\" fn c() {}\n// fn not\nlet fn_ptr = 1;\n";
        assert_eq!(fn_starts(src), vec![2, 3, 6]);
    }

    fn crate_repo() -> (tempfile::TempDir, Git) {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::create_dir(d.join("src")).unwrap();
        std::fs::write(
            d.join("Cargo.toml"),
            "[package]\nname = \"fx\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        )
        .unwrap();
        std::fs::write(
            d.join("clippy.toml"),
            "cognitive-complexity-threshold = 2\n",
        )
        .unwrap();
        std::fs::write(d.join(".gitignore"), "target\nCargo.lock\n").unwrap();
        std::fs::write(d.join("src/lib.rs"), LIB).unwrap();
        let git = Git::new("git");
        git.run(d, &["init", "-q", "-b", "base"]).unwrap();
        commit(&git, d);
        git.run(d, &["checkout", "-q", "-b", "work"]).unwrap();
        (dir, git)
    }

    const LIB: &str = "pub fn simple(x: u32) -> u32 {
    x + 1
}

pub fn tangled(v: &[u32]) -> u32 {
    let mut n = 0;
    for a in v {
        if *a > 1 {
            for b in v {
                if *b > *a && *a % 2 == 0 || *b == 3 {
                    n += 1;
                }
            }
        }
    }
    n
}
";

    fn commit(git: &Git, d: &Path) {
        git.run(d, &["add", "-A"]).unwrap();
        git.run(
            d,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-qm",
                "c",
            ],
        )
        .unwrap();
    }

    fn judge(git: &Git, d: &Path) -> Vec<Violation> {
        let names = git
            .run(
                d,
                &["diff", "--name-only", "--diff-filter=AMR", "base...HEAD"],
            )
            .unwrap();
        let crates = rust_crates(&names, d);
        assert_eq!(
            crates,
            BTreeMap::from([(d.to_path_buf(), vec!["src/lib.rs".to_string()])])
        );
        let diff = git.run(d, &["diff", "-U0", "base...HEAD", "--"]).unwrap();
        let (found, evidence) =
            rust_violations(Place::host(d), &crates, &changed_lines(&diff), d, 0)
                .unwrap()
                .expect("clippy runs");
        assert_eq!(evidence, vec![d.join("0-clippy.json")]);
        found
    }

    #[test]
    fn trf_07_clippy_fails_an_over_complex_changed_function_and_passes_a_clean_change() {
        let (dir, git) = crate_repo();
        let d = dir.path();

        std::fs::write(d.join("src/lib.rs"), LIB.replace("x + 1", "x + 2")).unwrap();
        commit(&git, d);
        assert_eq!(judge(&git, d), Vec::<Violation>::new());

        std::fs::write(
            d.join("src/lib.rs"),
            LIB.replace("x + 1", "x + 2").replace("n += 1", "n += 2"),
        )
        .unwrap();
        commit(&git, d);
        let v = judge(&git, d);
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].function_name, "tangled");
        assert_eq!(v[0].file_path, "src/lib.rs");
        assert_eq!(v[0].line, 5);
        assert_eq!(v[0].threshold, 2.0);
        let out = violations(&v, &[d.join("0-clippy.json")]);
        assert!(
            out.note
                .contains("src/lib.rs:5 tangled cognitiveComplexity=5 (max 2)"),
            "{out:?}"
        );
    }

    const LATER: &str = "
pub fn later(x: u32) -> u32 {
    x + 1
}
";

    const WORKSPACE: &str = "[workspace]\nmembers = [\"a\", \"b\"]\nresolver = \"2\"\n";

    fn write_crate(d: &Path, name: &str, lib: &str) {
        std::fs::create_dir_all(d.join(name).join("src")).unwrap();
        std::fs::write(
            d.join(name).join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )
        .unwrap();
        std::fs::write(d.join(name).join("src/lib.rs"), lib).unwrap();
    }

    fn two_crate_repo() -> (tempfile::TempDir, Git) {
        let (dir, git) = crate_repo();
        let d = dir.path();
        std::fs::remove_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("Cargo.toml"), WORKSPACE).unwrap();
        write_crate(d, "a", &format!("{LIB}{LATER}"));
        write_crate(d, "b", LATER);
        commit(&git, d);
        git.run(d, &["update-ref", "refs/heads/base", "HEAD"])
            .unwrap();
        (dir, git)
    }

    fn replace_in(git: &Git, d: &Path, file: &str, old: &str, new: &str) {
        let text = std::fs::read_to_string(d.join(file)).unwrap();
        assert!(text.contains(old), "{file} has no {old}");
        std::fs::write(d.join(file), text.replace(old, new)).unwrap();
        commit(git, d);
    }

    fn judge_two_crates(git: &Git, d: &Path) -> Vec<(String, String)> {
        let names = git.run(d, &["diff", "--name-only", "base...HEAD"]).unwrap();
        let crates = rust_crates(&names, d);
        assert_eq!(crates.len(), 2, "{crates:?}");
        let diff = git.run(d, &["diff", "-U0", "base...HEAD", "--"]).unwrap();
        let (found, evidence) =
            rust_violations(Place::host(d), &crates, &changed_lines(&diff), d, 0)
                .unwrap()
                .expect("clippy runs");
        assert_eq!(evidence.len(), 2, "{evidence:?}");
        found
            .into_iter()
            .map(|v| (v.file_path, v.function_name))
            .collect()
    }

    #[test]
    fn t_42_a_second_crate_run_does_not_blame_an_unchanged_function() {
        let (dir, git) = two_crate_repo();
        let d = dir.path();
        replace_in(&git, d, "b/src/lib.rs", "x + 1", "x + 2");
        replace_in(
            &git,
            d,
            "a/src/lib.rs",
            "pub fn later(x: u32) -> u32 {\n    x + 1",
            "pub fn later(x: u32) -> u32 {\n    x + 3",
        );
        assert_eq!(judge_two_crates(&git, d), Vec::new());

        replace_in(&git, d, "a/src/lib.rs", "n += 1", "n += 2");
        assert_eq!(
            judge_two_crates(&git, d),
            vec![("a/src/lib.rs".to_string(), "tangled".to_string())]
        );
    }

    const FAKE: &str = r#"cfg=default
files=
while [ $# -gt 0 ]; do
  case "$1" in
    --config) cfg="$2"; shift ;;
    --format|--threshold-action) shift ;;
    *) files="$files $1" ;;
  esac
  shift
done
printf '{"files":[],"violations":['
sep=
for f in $files; do
  printf '%s{"functionName":"f","filePath":"%s","line":1,"metric":"%s","value":2,"threshold":1}' "$sep" "$f" "$cfg"
  sep=,
done
printf ']}\n'
"#;

    #[test]
    fn t_35_each_file_is_judged_by_its_nearest_config_and_both_groups_report() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("repo");
        let evidence = top.path().join("evidence");
        std::fs::create_dir_all(dir.join("skills/hark/engine/hark")).unwrap();
        std::fs::create_dir_all(&evidence).unwrap();
        let cfg = dir.join("skills/hark/engine/.static-analysisrc.json");
        std::fs::write(&cfg, "{}").unwrap();
        let cli = top.path().join("cli.js");
        std::fs::write(&cli, FAKE).unwrap();
        let analyser = Analyser {
            node: Path::new("/bin/sh"),
            cli: &cli,
            place: Place::host(&dir),
        };
        let files = vec![
            "skills/hark/engine/hark/dsp.py".to_string(),
            "lib.ts".to_string(),
        ];
        let reports = analyser
            .run_groups(&files, &evidence, 3)
            .unwrap()
            .expect("the analyser runs");
        let paths: Vec<&PathBuf> = reports.iter().map(|(p, _)| p).collect();
        assert_eq!(
            paths,
            vec![
                &evidence.join("3-complexity.json"),
                &evidence.join("3-complexity-2.json")
            ]
        );
        let changed: BTreeMap<String, Vec<(u64, u64)>> =
            files.iter().map(|f| (f.clone(), vec![(1, 1)])).collect();
        let mut found = Vec::new();
        for (_, json) in &reports {
            found.extend(in_changed_functions(json, &changed, &dir).unwrap());
        }
        let judged: Vec<(&str, &str)> = found
            .iter()
            .map(|v| (v.file_path.as_str(), v.metric.as_str()))
            .collect();
        let cfg = cfg.to_string_lossy();
        assert_eq!(
            judged,
            vec![
                ("lib.ts", "default"),
                ("skills/hark/engine/hark/dsp.py", cfg.as_ref()),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_sweep_replaces_a_link_at_the_place_of_its_report() {
        let top = tempfile::tempdir().unwrap();
        let cli = top.path().join("cli.js");
        std::fs::write(&cli, FAKE).unwrap();
        let other = top.path().join("other-file");
        std::fs::write(&other, "keep").unwrap();
        let report = top.path().join("report.json");
        let replaced = |write: &dyn Fn()| {
            let _ = std::fs::remove_file(&report);
            std::os::unix::fs::symlink(&other, &report).unwrap();
            write();
            assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
            assert!(std::fs::symlink_metadata(&report).unwrap().is_file());
        };
        let place = Place::host(top.path());
        let analyser = Analyser {
            node: Path::new("/bin/sh"),
            cli: &cli,
            place,
        };
        replaced(&|| drop(analyser.run(&["lib.ts".into()], None, &report).unwrap()));
        replaced(&|| {
            let mut gd = Command::new("/bin/echo");
            gd.arg("{}");
            drop(run_gdcomplexity(place, gd, &report).unwrap());
        });
    }

    const EXCLUDES_ALL: &str =
        "echo 'No source files found matching the provided patterns.' >&2\nexit 2\n";

    const CRASHES: &str = "echo 'TypeError: x is undefined' >&2\nexit 1\n";

    #[test]
    fn a_group_with_no_analysable_files_gives_no_report_but_a_crash_fails() {
        let top = tempfile::tempdir().unwrap();
        let run = |script: &str| -> (Vec<(PathBuf, String)>, Option<Outcome>) {
            let cli = top.path().join("cli.js");
            std::fs::write(&cli, script).unwrap();
            let analyser = Analyser {
                node: Path::new("/bin/sh"),
                cli: &cli,
                place: Place::host(top.path()),
            };
            match analyser
                .run_groups(&["tests/test_a.py".to_string()], top.path(), 2)
                .unwrap()
            {
                Ok(reports) => (reports, None),
                Err(failed) => (Vec::new(), Some(failed)),
            }
        };
        let (reports, failed) = run(EXCLUDES_ALL);
        assert_eq!(reports, Vec::new());
        assert!(failed.is_none(), "{failed:?}");
        let failed = run(CRASHES).1.expect("a crash fails");
        assert_eq!(failed.verdict.as_deref(), Some("no output"));
        assert!(
            failed.note.contains("TypeError: x is undefined"),
            "{failed:?}"
        );
    }

    #[test]
    fn trf_07_rust_files_outside_a_cargo_project_are_not_sent_to_clippy() {
        let dir = tempfile::tempdir().unwrap();
        assert!(rust_crates("a.rs\nb.ts\n", dir.path()).is_empty());
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        assert_eq!(
            rust_crates("a.rs\nb.ts\n", dir.path()),
            BTreeMap::from([(dir.path().to_path_buf(), vec!["a.rs".to_string()])])
        );
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    fn primary(file: &str) -> String {
        format!(
            r#"{{"reason":"compiler-message","message":{{"message":"the function has a cognitive complexity of (5/2)","code":{{"code":"clippy::cognitive_complexity"}},"spans":[{{"file_name":"{file}","line_start":3,"is_primary":true,"column_start":4,"column_end":5,"text":[{{"text":"fn f() {{"}}]}}]}}}}"#
        )
    }

    #[test]
    fn grs_01_nested_cargo_crates_are_grouped_and_paths_prefixed() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("work");
        touch(&top.path().join("Cargo.toml"));
        touch(&dir.join("rust/Cargo.toml"));
        touch(&dir.join("game/native/Cargo.toml"));
        let names =
            "rust/src/lib.rs\nscripts/x.rs\nrust/src/a/b.rs\ngame/native/src/lib.rs\na.ts\n";
        assert_eq!(
            rust_crates(names, &dir),
            BTreeMap::from([
                (
                    dir.join("game/native"),
                    vec!["game/native/src/lib.rs".to_string()]
                ),
                (
                    dir.join("rust"),
                    vec!["rust/src/lib.rs".to_string(), "rust/src/a/b.rs".to_string()]
                ),
            ])
        );

        let rust = dir.join("rust");
        let paths = |file: &str, root: &Path| -> Vec<String> {
            clippy_violations(&primary(file), root, &dir)
                .into_iter()
                .map(|v| v.file_path)
                .collect()
        };
        assert_eq!(paths("src/lib.rs", &rust), vec!["rust/src/lib.rs"]);
        let absolute = rust.join("src/lib.rs");
        assert_eq!(
            paths(&absolute.to_string_lossy(), &rust),
            vec!["rust/src/lib.rs"]
        );
        std::fs::write(
            dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/core\"]\nresolver = \"2\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("crates/core/src")).unwrap();
        std::fs::write(
            dir.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        touch(&dir.join("crates/core/src/lib.rs"));
        let root = workspace_root(Place::host(&dir), &dir.join("crates/core"))
            .unwrap()
            .expect("cargo metadata runs");
        assert_eq!(root, dir.canonicalize().unwrap());
        assert_eq!(
            paths("crates/core/src/lib.rs", &root),
            vec!["crates/core/src/lib.rs"],
            "a workspace member reports paths from the workspace root"
        );
    }

    #[test]
    fn grs_03_an_analyser_that_cannot_run_is_not_reported_as_only_a_parse_error() {
        let top = tempfile::tempdir().unwrap();
        let cli = top.path().join("gdcomplexity");
        std::fs::write(&cli, "echo 'no solution found for gdtoolkit' >&2\nexit 1\n").unwrap();
        let runner = GdRunner::Python(PathBuf::from("/bin/sh"), "-e");
        let route = GdRoute {
            runner: &runner,
            cli: Some(&cli),
            place: Place::host(top.path()),
        };
        let failed = route
            .reports(&["player.gd".to_string()], top.path(), 1)
            .unwrap()
            .expect_err("the analyser failed");
        assert_eq!(failed.verdict.as_deref(), Some("gdcomplexity failed"));
        for part in [
            "no solution found for gdtoolkit",
            "parse error",
            "gdtoolkit==4.5.0 cannot be installed or imported",
        ] {
            assert!(failed.note.contains(part), "{part}: {}", failed.note);
        }
    }

    #[test]
    fn grs_01_each_crate_writes_its_own_clippy_evidence() {
        let dir = Path::new("/e");
        assert_eq!(clippy_evidence(dir, 4, 0), dir.join("4-clippy.json"));
        assert_eq!(clippy_evidence(dir, 4, 1), dir.join("4-clippy-2.json"));
    }
}
