use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

const HARNESSES: [&str; 4] = ["claude", "codex", "antigravity", "pi"];

const OTEL: [&str; 2] = [
    "OTEL_EXPORTER_OTLP_ENDPOINT",
    "CLAUDE_CODE_ENABLE_TELEMETRY",
];

struct World {
    tmp: tempfile::TempDir,
}

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl From<Output> for Run {
    fn from(out: Output) -> Run {
        Run {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        for dir in ["home", "bin"] {
            std::fs::create_dir_all(tmp.path().join(dir)).unwrap();
        }
        World { tmp }
    }

    fn root(&self) -> PathBuf {
        std::fs::canonicalize(self.tmp.path()).unwrap()
    }

    fn home(&self) -> PathBuf {
        self.root().join("home")
    }

    fn claude_dir(&self) -> PathBuf {
        self.root().join("claude-config")
    }

    fn codex_dir(&self) -> PathBuf {
        self.root().join("codex-home")
    }

    fn pi_dir(&self) -> PathBuf {
        self.root().join("pi-agent")
    }

    fn file(&self, harness: &str) -> PathBuf {
        match harness {
            "claude" => self.claude_dir().join("settings.json"),
            "codex" => self.codex_dir().join("hooks.json"),
            "antigravity" => self.home().join(".gemini/config/hooks.json"),
            _ => self.pi_dir().join("extensions/horch-journal.ts"),
        }
    }

    fn fixture(&self, harness: &str) -> PathBuf {
        let (path, body) = match harness {
            "claude" => (
                self.file("claude"),
                "{\n    \"zeta\": 1,\n  \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://127.0.0.1:4318\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"},\n\t\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"say done\"}]}]},\n  \"alpha\": true\n}",
            ),
            "codex" => (
                self.file("codex"),
                "{\"version\":1,   \"hooks\":{\"PreToolUse\":[{\"matcher\":\"Bash\",\"hooks\":[{\"type\":\"command\",\"command\":\"./guard.sh\"}]}]},\"env\":{\"OTEL_EXPORTER_OTLP_ENDPOINT\":\"http://x\",\"CLAUDE_CODE_ENABLE_TELEMETRY\":\"1\"},\"aaa\":[3,1,2]}",
            ),
            "antigravity" => (
                self.file("antigravity"),
                "{\n      \"operator\": {\"Stop\": [{\"type\": \"command\", \"command\": \"echo hi\", \"timeout\": 10}]},\n \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://y\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"},\n \"a\": 0\n}\n\n",
            ),
            _ => (
                self.pi_dir().join("settings.json"),
                "{\"z\": 1,\n   \"env\": {\"OTEL_EXPORTER_OTLP_ENDPOINT\": \"http://z\", \"CLAUDE_CODE_ENABLE_TELEMETRY\": \"1\"}, \"a\": 2}",
            ),
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, body).unwrap();
        if harness == "codex" {
            std::fs::write(
                self.codex_dir().join("config.toml"),
                "model = \"o\"\n[otel]\nexporter = \"otlp-http\"\n",
            )
            .unwrap();
        }
        path
    }

    fn fake_bin(&self, name: &str) {
        let path = self.root().join("bin").join(name);
        std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn run(&self, args: &[&str]) -> Run {
        let root = self.root();
        let path = format!("{}:/usr/bin:/bin", root.join("bin").display());
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(&root)
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.home())
            .env("CLAUDE_CONFIG_DIR", self.claude_dir())
            .env("CODEX_HOME", self.codex_dir())
            .env("PI_CODING_AGENT_DIR", self.pi_dir())
            .env("HORCH_STATE_DIR", root.join("state"))
            .env("HORCH_LEDGER_DB", root.join("ledger.db"))
            .env("HORCH_NO_WATCHDOG", "1")
            .env("HORCH_NO_WAKE", "1")
            .env("HORCH_NO_UPDATE", "1")
            .output()
            .unwrap()
            .into()
    }

    fn ok(&self, args: &[&str]) -> Run {
        let run = self.run(args);
        assert_eq!(
            run.code, 0,
            "horch {args:?}\nstdout: {}\nstderr: {}",
            run.stdout, run.stderr
        );
        run
    }

    fn snapshot(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut out = BTreeMap::new();
        for dir in [
            self.home(),
            self.claude_dir(),
            self.codex_dir(),
            self.pi_dir(),
        ] {
            walk(&dir, &mut out);
        }
        out
    }

    fn status(&self) -> Vec<Value> {
        let run = self.ok(&["hooks", "status", "--json"]);
        let doc: Value = serde_json::from_str(&run.stdout)
            .unwrap_or_else(|e| panic!("status --json: {e}: {}", run.stdout));
        doc.as_array().expect("a JSON array").clone()
    }

    fn installed(&self, harness: &str) -> bool {
        self.status()
            .iter()
            .find(|row| row["harness"] == harness)
            .unwrap_or_else(|| panic!("no status row for {harness}"))["installed"]
            .as_bool()
            .unwrap()
    }
}

fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.insert(path.clone(), None);
            walk(&path, out);
        } else {
            out.insert(path.clone(), Some(std::fs::read(&path).unwrap()));
        }
    }
}

fn horch_commands(value: &Value, harness: &str) -> usize {
    match value {
        Value::Object(map) => {
            let own = map
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(|c| c.contains(&format!(" hook record --harness {harness}")));
            usize::from(own)
                + map
                    .values()
                    .map(|v| horch_commands(v, harness))
                    .sum::<usize>()
        }
        Value::Array(list) => list.iter().map(|v| horch_commands(v, harness)).sum(),
        _ => 0,
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn otel(doc: &Value) -> Vec<Value> {
    OTEL.iter().map(|k| doc["env"][k].clone()).collect()
}

#[test]
fn install_then_remove_is_byte_equal_for_each_harness() {
    for harness in HARNESSES {
        let w = World::new();
        w.fixture(harness);
        let before = w.snapshot();
        let run = w.ok(&["hooks", "install", "--harness", harness]);
        assert!(run.stdout.contains(harness), "{harness}: {}", run.stdout);
        let installed = std::fs::read_to_string(w.file(harness)).unwrap();
        assert!(
            installed.contains(&format!("hook record --harness {harness}")) || harness == "pi",
            "{harness}: {installed}"
        );
        assert_ne!(w.snapshot(), before, "{harness}");
        w.ok(&["hooks", "remove", "--harness", harness]);
        assert_eq!(w.snapshot(), before, "{harness}");
    }
}

#[test]
fn an_edit_between_install_and_remove_survives() {
    for harness in HARNESSES {
        let w = World::new();
        let fixture = w.fixture(harness);
        let original = read_json(&fixture);
        w.ok(&["hooks", "install", "--harness", harness]);
        let mut doc = read_json(&fixture);
        doc["operator_edit"] = Value::from("kept");
        std::fs::write(&fixture, serde_json::to_vec(&doc).unwrap()).unwrap();
        w.ok(&["hooks", "remove", "--harness", harness]);
        let after = read_json(&fixture);
        assert_eq!(after["operator_edit"], "kept", "{harness}");
        assert_eq!(horch_commands(&after, harness), 0, "{harness}: {after}");
        assert_eq!(otel(&after), otel(&original), "{harness}");
        assert!(!w.file(harness).exists() || harness != "pi", "{harness}");
        assert!(!w.installed(harness), "{harness}");
    }
}

#[test]
fn a_second_install_adds_no_entry() {
    for harness in HARNESSES {
        let w = World::new();
        w.fixture(harness);
        w.ok(&["hooks", "install", "--harness", harness]);
        let first = std::fs::read(w.file(harness)).unwrap();
        let run = w.ok(&["hooks", "install", "--harness", harness]);
        assert!(
            run.stdout.contains("already installed"),
            "{harness}: {}",
            run.stdout
        );
        assert_eq!(std::fs::read(w.file(harness)).unwrap(), first, "{harness}");
        if harness != "pi" {
            let count = horch_commands(&read_json(&w.file(harness)), harness);
            assert!(count > 0, "{harness}");
        }
    }
}

#[test]
fn a_second_install_still_restores_the_first_bytes() {
    let w = World::new();
    w.fixture("claude");
    let before = w.snapshot();
    w.ok(&["hooks", "install", "--harness", "claude"]);
    w.ok(&["hooks", "install", "--harness", "claude"]);
    w.ok(&["hooks", "remove", "--harness", "claude"]);
    assert_eq!(w.snapshot(), before);
}

#[test]
fn remove_when_absent_exits_0_and_creates_nothing() {
    let w = World::new();
    let before = w.snapshot();
    for harness in HARNESSES {
        let run = w.ok(&["hooks", "remove", "--harness", harness]);
        assert!(run.stdout.contains("not installed"), "{}", run.stdout);
    }
    w.ok(&["hooks", "remove"]);
    assert_eq!(w.snapshot(), before);
    w.fixture("claude");
    let before = w.snapshot();
    w.ok(&["hooks", "remove", "--harness", "claude"]);
    assert_eq!(w.snapshot(), before);
}

#[test]
fn status_reports_installed_and_not_installed() {
    let w = World::new();
    for harness in HARNESSES {
        w.fixture(harness);
    }
    let rows = w.status();
    let names: Vec<&str> = rows
        .iter()
        .map(|r| r["harness"].as_str().unwrap())
        .collect();
    assert_eq!(names, HARNESSES);
    assert!(rows.iter().all(|r| r["installed"] == false), "{rows:?}");

    w.ok(&["hooks", "install", "--harness", "claude"]);
    w.ok(&["hooks", "install", "--harness", "pi"]);
    for harness in HARNESSES {
        assert_eq!(
            w.installed(harness),
            matches!(harness, "claude" | "pi"),
            "{harness}"
        );
    }
    let text = w.ok(&["hooks", "status"]).stdout;
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines,
        [
            "claude: installed",
            "codex: not installed",
            "antigravity: not installed",
            "pi: installed",
        ],
        "{text}"
    );
}

#[test]
fn status_creates_no_folder() {
    let w = World::new();
    let before = w.snapshot();
    w.status();
    w.ok(&["hooks", "status"]);
    assert_eq!(w.snapshot(), before);
    assert!(!w.claude_dir().exists());
}

#[test]
fn install_takes_only_detected_harnesses_and_creates_no_absent_folder() {
    let w = World::new();
    std::fs::create_dir_all(w.claude_dir()).unwrap();
    let run = w.ok(&["hooks", "install"]);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{}", run.stdout);
    assert!(lines[0].starts_with("claude: installed"), "{}", run.stdout);
    for (line, harness) in lines[1..].iter().zip(["codex", "antigravity", "pi"]) {
        assert!(
            line.starts_with(&format!("{harness}: skipped")),
            "{}",
            run.stdout
        );
    }
    assert!(w.file("claude").exists());
    assert!(!w.codex_dir().exists());
    assert!(!w.home().join(".gemini").exists());
    assert!(!w.pi_dir().exists());
}

#[test]
fn install_takes_a_harness_whose_binary_is_on_path() {
    let w = World::new();
    w.fake_bin("agy");
    let run = w.ok(&["hooks", "install"]);
    assert!(
        run.stdout
            .lines()
            .any(|l| l.starts_with("antigravity: installed")),
        "{}",
        run.stdout
    );
    assert!(w.file("antigravity").exists());
    assert!(!w.claude_dir().exists());
}

#[test]
fn a_named_harness_is_installed_without_detection() {
    let w = World::new();
    let run = w.ok(&["hooks", "install", "--harness", "pi"]);
    assert_eq!(run.stdout.lines().count(), 1, "{}", run.stdout);
    assert!(w.file("pi").exists());
    w.ok(&["hooks", "remove", "--harness", "pi"]);
    assert!(!w.pi_dir().exists());
}

#[test]
fn a_codex_install_asks_for_approval_in_codex_hooks() {
    let w = World::new();
    w.fixture("codex");
    let toml = std::fs::read(w.codex_dir().join("config.toml")).unwrap();
    let run = w.ok(&["hooks", "install", "--harness", "codex"]);
    let approve: Vec<&str> = run
        .stdout
        .lines()
        .filter(|l| l.contains("/hooks"))
        .collect();
    assert_eq!(approve.len(), 1, "{}", run.stdout);
    assert_eq!(
        std::fs::read(w.codex_dir().join("config.toml")).unwrap(),
        toml
    );
    let again = w.ok(&["hooks", "install", "--harness", "claude"]);
    assert!(!again.stdout.contains("/hooks"), "{}", again.stdout);
}

#[test]
fn an_unknown_harness_is_a_usage_error() {
    let w = World::new();
    let run = w.run(&["hooks", "install", "--harness", "opencode"]);
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert!(!w.claude_dir().exists());
}

#[test]
fn a_broken_settings_file_fails_that_harness_and_keeps_it() {
    let w = World::new();
    std::fs::create_dir_all(w.claude_dir()).unwrap();
    std::fs::write(w.file("claude"), "{ not json").unwrap();
    w.fixture("antigravity");
    let run = w.run(&["hooks", "install"]);
    assert_eq!(run.code, 1, "{}", run.stderr);
    assert!(run.stderr.contains("claude"), "{}", run.stderr);
    assert!(run.stderr.contains("settings.json"), "{}", run.stderr);
    assert!(
        run.stdout
            .lines()
            .any(|l| l.starts_with("antigravity: installed")),
        "{}",
        run.stdout
    );
    assert_eq!(std::fs::read(w.file("claude")).unwrap(), b"{ not json");
}
