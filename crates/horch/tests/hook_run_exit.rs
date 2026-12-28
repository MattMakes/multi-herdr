#![cfg(unix)]

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

struct Pane {
    folder: tempfile::TempDir,
}

impl Pane {
    fn new() -> Pane {
        Pane {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn horch(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_horch"))
            .args(args)
            .current_dir(self.folder.path())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.path("home"))
            .env("HORCH_STATE_DIR", self.path("state"))
            .env("HORCH_LEDGER_DB", self.path("ledger.sqlite3"))
            .env("HORCH_NO_WATCHDOG", "1")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn has_the_failure_mark(&self) -> bool {
        self.path("runner-failed").exists()
    }
}

#[test]
fn hook_run_with_arguments_that_horch_does_not_know_blocks_no_tool_and_leaves_the_mark() {
    for arguments in [
        &["--event", "turn_end", "--a-later-flag"][..],
        &["--event", "a_later_event"],
        &["--event", "turn_end", "a-later-word"],
        &[],
    ] {
        let pane = Pane::new();
        let spec = pane.path("spec.json");
        let args = [
            &["hook", "run", "--spec", spec.to_str().unwrap()],
            arguments,
        ]
        .concat();
        let ran = pane.horch(&args, &[]);
        assert_eq!(ran.status.code(), Some(0), "{arguments:?}: {ran:?}");
        assert!(ran.stdout.is_empty(), "{arguments:?}: {ran:?}");
        assert!(pane.has_the_failure_mark(), "{arguments:?}: {ran:?}");
    }
}

#[test]
fn hook_run_that_cannot_start_blocks_no_tool_and_leaves_the_mark() {
    let pane = Pane::new();
    let spec = format!("--spec={}", pane.path("spec.json").display());
    let args = ["hook", "run", &spec, "--event", "turn_end"];
    let ran = pane.horch(&args, &[("HORCH_BACKEND", "no-such-backend")]);
    assert_eq!(ran.status.code(), Some(0), "{ran:?}");
    assert!(pane.has_the_failure_mark(), "{ran:?}");
}

#[test]
fn another_command_still_refuses_an_argument_that_horch_does_not_know() {
    for args in [
        &["hook", "off", "all", "--a-later-flag"][..],
        &["tell", "hook", "run", "--a-later-flag"],
    ] {
        let ran = Pane::new().horch(args, &[]);
        assert!(!ran.status.success(), "{args:?}: {ran:?}");
    }
}
