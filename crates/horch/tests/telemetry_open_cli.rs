#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BASE_URL: &str = "http://127.0.0.1:4555/";

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn with_live_server() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        seed_live_server(&root.join("state"));
        write_fake_browser(&root.join("browser"));
        World { _tmp: tmp, root }
    }

    fn open(&self, flags: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(["telemetry", "open"])
            .args(flags)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_BROWSER_BIN", self.root.join("browser"))
            .output()
            .unwrap()
    }

    fn opened(&self) -> Option<String> {
        std::fs::read_to_string(self.root.join("opened"))
            .ok()
            .map(|text| text.trim_end().to_string())
    }
}

fn seed_live_server(state: &Path) {
    let telemetry = state.join("telemetry");
    std::fs::create_dir_all(telemetry.join("collector.lock")).unwrap();
    let pid = std::process::id();
    let collector = serde_json::json!({"pid": pid, "started_at": "2026-12-19T09:00:00Z"});
    std::fs::write(telemetry.join("collector.json"), collector.to_string()).unwrap();
    let server = serde_json::json!({
        "schema": 1, "url": BASE_URL, "host": "127.0.0.1", "port": 4555,
        "pid": pid, "pid_start": null, "token": "t", "started_at": "2026-12-19T09:00:00Z"
    });
    std::fs::write(telemetry.join("server.json"), server.to_string()).unwrap();
}

fn write_fake_browser(path: &Path) {
    std::fs::write(
        path,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/opened\"\n",
    )
    .unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn assert_opens(flags: &[&str], want: &str) {
    let world = World::with_live_server();
    let out = world.open(flags);
    assert!(
        out.status.success(),
        "{flags:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(world.opened().as_deref(), Some(want), "{flags:?}");
}

fn assert_refused(flags: &[&str]) {
    let world = World::with_live_server();
    let out = world.open(flags);
    assert!(!out.status.success(), "{flags:?} was accepted");
    assert_eq!(world.opened(), None, "{flags:?} opened a browser");
}

#[test]
fn bare_open_passes_the_base_url_to_the_browser() {
    assert_opens(&[], BASE_URL);
}

#[test]
fn run_and_mode_open_the_run_board_of_that_run() {
    assert_opens(
        &["--run", "demo-run", "--mode", "triage"],
        "http://127.0.0.1:4555/?view=runs&run=demo-run&mode=triage",
    );
}

#[test]
fn run_mode_and_board_open_that_board_of_the_run() {
    assert_opens(
        &["--run", "demo-run", "--mode", "plan", "--board", "map"],
        "http://127.0.0.1:4555/?view=runs&run=demo-run&mode=plan&board=map",
    );
}

#[test]
fn a_run_slug_is_percent_encoded_in_the_url() {
    assert_opens(
        &["--run", "a b&c"],
        "http://127.0.0.1:4555/?view=runs&run=a%20b%26c",
    );
}

#[test]
fn an_unknown_mode_or_board_is_refused() {
    assert_refused(&["--run", "demo-run", "--mode", "review"]);
    assert_refused(&["--run", "demo-run", "--board", "grid"]);
}

#[test]
fn a_mode_or_board_without_a_run_is_refused() {
    assert_refused(&["--mode", "triage"]);
    assert_refused(&["--board", "verdict"]);
}
