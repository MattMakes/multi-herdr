use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

const NOW: &str = "2026-09-28T18:00:00Z";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    fixture: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        std::fs::create_dir_all(root.join("state")).unwrap();
        let fixture = root.join("quota.json");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../horch-core/tests/fixtures/telemetry/quota/all-ok.json"),
            &fixture,
        )
        .unwrap();
        World {
            _tmp: tmp,
            root,
            fixture,
        }
    }

    fn horch(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_PROJECT_DIR", "/fixture")
            .env("HORCH_QUOTA_FILE", &self.fixture)
            .env("HORCH_NOW", NOW)
            .output()
            .unwrap()
    }

    fn stdout(&self, args: &[&str]) -> String {
        let out = self.horch(args);
        assert!(out.status.success(), "horch {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn refuses(&self, args: &[&str], want: &str) {
        let out = self.horch(args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "horch {args:?} passed");
        assert!(stderr.contains(want), "horch {args:?}: {stderr}");
    }

    fn route(&self) -> String {
        String::from_utf8(self.horch(&["route", "opus"]).stdout).unwrap()
    }

    fn telemetry(&self, name: &str) -> PathBuf {
        self.root.join("state/telemetry").join(name)
    }

    fn history(&self) -> Vec<Value> {
        let path = self.telemetry("quota-history-2026-09.jsonl");
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn actions(&self) -> Vec<(Value, Value)> {
        self.history()
            .into_iter()
            .map(|mut e| {
                assert_eq!(e["source"], "manual");
                (e["action"].take(), e["window"].take())
            })
            .collect()
    }
}

#[test]
fn a_forced_state_changes_the_gate_and_a_clear_restores_it() {
    let w = World::new();
    let measured = std::fs::read(&w.fixture).unwrap();
    assert!(w.route().starts_with("SPAWN:"), "{}", w.route());

    let set = w.stdout(&["quota", "set", "claude", "--state", "exhausted"]);
    assert!(set.contains("EXHAUSTED(manual)"), "{set}");
    assert!(!set.contains("codex"), "{set}");
    let route = w.route();
    assert!(
        route.starts_with("SUBSTITUTED:") || route.starts_with("REFUSED:"),
        "{route}"
    );
    assert!(route.contains("manual override (exhausted)"), "{route}");
    assert!(w.stdout(&["quota"]).contains("EXHAUSTED(manual)"));
    let json: Value = serde_json::from_str(&w.stdout(&["quota", "--json", "--refresh"])).unwrap();
    assert_eq!(json["pools"]["claude"]["manual_state"], "exhausted");

    let clear = w.stdout(&["quota", "clear", "claude"]);
    assert!(clear.starts_with("claude: override cleared"), "{clear}");
    assert!(w.route().starts_with("SPAWN:"), "{}", w.route());
    assert!(!w.stdout(&["quota"]).contains("manual"));
    assert_eq!(
        w.actions(),
        [
            (json!("force_state"), Value::Null),
            (json!("clear"), Value::Null)
        ]
    );
    assert_eq!(std::fs::read(&w.fixture).unwrap(), measured);
    assert!(!w.telemetry("quota.json").exists());
}

#[test]
fn a_window_override_shows_everywhere_and_keeps_the_measured_value() {
    let w = World::new();
    let set = w.stdout(&[
        "quota",
        "set",
        "Claude",
        "--window",
        "168h",
        "--used",
        "90%",
        "--resets",
        "2026-10-01T10:00:00+02:00",
        "--pin",
        "--note",
        "page",
    ]);
    assert!(set.contains("90%(manual)"), "{set}");
    let route = w.route();
    assert!(route.contains("7d 90% (manual)"), "{route}");
    assert!(w.stdout(&["quota"]).contains("90%(manual)"));
    let json: Value = serde_json::from_str(&w.stdout(&["quota", "--json"])).unwrap();
    assert_eq!(
        json["pools"]["claude"]["windows"][1],
        json!({
            "name": "7d", "minutes": 10080, "scope_model": null, "used": 0.9,
            "resets_at": "2026-10-01T08:00:00Z", "probe_used": 0.4, "manual": true,
            "override_hold": "pinned", "override_set_at": NOW, "override_note": "page"
        })
    );
    assert_eq!(
        w.history(),
        [json!({
            "ts": NOW, "pool": "claude", "window": "7d", "minutes": 10080,
            "scope_model": null, "used": 0.9, "resets_at": "2026-10-01T08:00:00Z",
            "state": "tight", "source": "manual", "action": "set", "note": "page"
        })]
    );
}

#[test]
fn a_clear_of_1_part_leaves_the_other_parts() {
    let w = World::new();
    w.stdout(&[
        "quota", "set", "claude", "--window", "7d", "--used", "0.5", "--state", "tight",
    ]);
    w.stdout(&[
        "quota", "set", "claude", "--window", "7d", "--scope", "Fable", "--used", "12.5%",
    ]);
    let cleared = w.stdout(&["quota", "clear", "claude", "--window", "7d"]);
    assert!(
        cleared.starts_with("claude 7d: override cleared"),
        "{cleared}"
    );
    assert!(cleared.contains("fable 13%(manual)"), "{cleared}");
    assert!(cleared.contains("TIGHT(manual)"), "{cleared}");
    w.stdout(&["quota", "clear", "claude", "--state"]);
    let scoped = w.stdout(&[
        "quota", "clear", "claude", "--window", "7d", "--scope", "FABLE",
    ]);
    assert!(
        scoped.starts_with("claude 7d:fable: override cleared"),
        "{scoped}"
    );
    let again = w.stdout(&["quota", "clear", "claude"]);
    assert!(again.starts_with("claude: no matching override"), "{again}");
    assert_eq!(
        w.actions(),
        [
            (json!("set"), json!("7d")),
            (json!("force_state"), Value::Null),
            (json!("set"), json!("7d")),
            (json!("clear"), json!("7d")),
            (json!("clear"), Value::Null),
            (json!("clear"), json!("7d")),
        ]
    );
    assert_eq!(w.history()[3]["used"], 0.4);
    assert_eq!(
        serde_json::from_slice::<Value>(
            &std::fs::read(w.telemetry("quota-overrides.json")).unwrap()
        )
        .unwrap(),
        json!({"schema": 1, "overrides": [], "state_overrides": []})
    );
}

#[test]
fn a_wrong_input_is_refused_and_writes_nothing() {
    let w = World::new();
    let long = "x".repeat(241);
    for (args, want) in [
        (vec!["set", "nope", "--state", "ok"], "unknown pool 'nope'"),
        (vec!["set", "claude"], "give a window"),
        (vec!["set", "claude", "--state", "cooling"], "invalid state"),
        (vec!["set", "claude", "--window", "7d"], "--used"),
        (vec!["set", "claude", "--used", "1%"], "--window"),
        (
            vec!["set", "claude", "--window", "7d", "--used", "85"],
            "85%",
        ),
        (
            vec!["set", "claude", "--window", "7d", "--used", "101%"],
            "0% to 100%",
        ),
        (
            vec!["set", "claude", "--window", "7d", "--used", "nan"],
            "0.0 to 1.0",
        ),
        (
            vec!["set", "claude", "--window", "7w", "--used", "1%"],
            "invalid window '7w'",
        ),
        (
            vec!["set", "claude", "--state", "ok", "--resets", "2026-12-04"],
            "RFC 3339",
        ),
        (
            vec!["set", "claude", "--state", "ok", "--note", &long],
            "241 characters",
        ),
        (vec!["clear", "nope"], "unknown pool"),
        (vec!["clear", "claude", "--scope", "opus"], "--window"),
    ] {
        w.refuses(&[&["quota"], args.as_slice()].concat(), want);
    }
    assert!(!w.telemetry("quota-overrides.json").exists());
    assert!(w.history().is_empty());
}

#[test]
fn a_broken_override_file_is_named_and_never_replaced() {
    let w = World::new();
    std::fs::create_dir_all(w.telemetry("")).unwrap();
    let path = w.telemetry("quota-overrides.json");
    std::fs::write(&path, "{").unwrap();
    w.refuses(&["quota"], "quota-overrides.json");
    w.refuses(
        &["quota", "set", "claude", "--state", "ok"],
        "quota-overrides.json",
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
}

#[cfg(unix)]
#[test]
fn the_override_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new();
    w.stdout(&["quota", "set", "claude", "--state", "ok"]);
    for name in ["quota-overrides.json", "quota-history-2026-09.jsonl"] {
        let mode = std::fs::metadata(w.telemetry(name))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "{name}");
    }
}
