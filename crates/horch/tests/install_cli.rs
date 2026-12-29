#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use horch_core::taskledger::store::ALLOW_MIGRATE_ENV;
use horch_core::taskledger::{schema, Store};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

const HORCH: &str = env!("CARGO_BIN_EXE_horch");

struct World {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        for dir in ["home", "data", "state", "bin"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        World { _tmp: tmp, root }
    }

    fn horch(&self, exe: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(exe)
            .args(args)
            .current_dir(&self.root)
            .env_clear()
            .env("TMPDIR", std::env::temp_dir())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("HORCH_STATE_DIR", self.root.join("state"))
            .env("HORCH_LEDGER_DB", self.ledger())
            .env("HORCH_NO_UPDATE", "1")
            .envs(env.iter().copied())
            .output()
            .unwrap()
    }

    fn install(&self, env: &[(&str, &str)]) -> Output {
        let bin = self.bin();
        self.horch(
            Path::new(HORCH),
            &["install", "--dir", bin.to_str().unwrap()],
            env,
        )
    }

    fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    fn ledger(&self) -> PathBuf {
        self.root.join("ledger.sqlite3")
    }

    fn versions(&self) -> PathBuf {
        self.root.join("data/horch/versions")
    }

    fn kept(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(self.versions())
            .map(|entries| entries.map(|e| e.unwrap().path()).collect())
            .unwrap_or_default();
        dirs.sort();
        dirs
    }

    fn own_version_dir(&self) -> PathBuf {
        let digest = Sha256::digest(std::fs::read(HORCH).unwrap());
        let short: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
        self.versions()
            .join(format!("{}-{short}", env!("CARGO_PKG_VERSION")))
    }

    fn record_a_running_worker(&self) {
        use horch_core::taskledger::runs::{self, NewRun};
        use horch_core::taskledger::workers::{self, NewWorker};
        let me = std::process::id();
        let mut store = Store::open(&self.ledger()).unwrap();
        store
            .immediate(|tx| {
                let slug = "r1".to_string();
                let new = NewRun {
                    slug,
                    ..Default::default()
                };
                let run = runs::create(tx, &self.root, &new)?.run_id;
                let worker = NewWorker {
                    run_id: run,
                    persona: "dev".into(),
                    ..Default::default()
                };
                let id = workers::insert(tx, &worker)?;
                workers::supervisor_started(tx, &id, me, horch_core::procid::start_time(me))
            })
            .unwrap();
    }

    fn age_the_ledger(&self) {
        let conn = Connection::open(self.ledger()).unwrap();
        conn.pragma_update(None, "user_version", schema::VERSION - 1)
            .unwrap();
        conn.pragma_update(None, "application_id", 0).unwrap();
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn logging_horch(dir: &Path, marker: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let script = format!("#!/bin/sh\necho \"$*\" >> '{}'\n", marker.display());
    std::fs::write(dir.join("horch"), script).unwrap();
    std::fs::set_permissions(dir.join("horch"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn install_keeps_the_build_in_its_own_folder_next_to_the_installed_copy() {
    let w = World::new();

    let out = w.install(&[]);

    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.kept(), [w.own_version_dir()], "{}", text(&out));
    let kept = std::fs::read(w.own_version_dir().join("horch")).unwrap();
    assert!(kept == std::fs::read(w.bin().join("horch")).unwrap());
    let bin_dir = std::fs::read_to_string(w.own_version_dir().join("bin-dir")).unwrap();
    assert_eq!(Path::new(&bin_dir), w.bin());
}

#[test]
fn install_removes_the_folder_of_another_build_only_when_no_fleet_runs() {
    let w = World::new();
    let other = w.versions().join("0.0.1-000000000000");
    std::fs::create_dir_all(&other).unwrap();
    w.record_a_running_worker();

    let out = w.install(&[]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.kept(), [other.clone(), w.own_version_dir()]);

    std::fs::remove_file(w.ledger()).unwrap();
    let out = w.install(&[]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(w.kept(), [w.own_version_dir()]);
}

#[test]
fn install_leaves_the_installed_horch_while_it_would_lock_out_a_running_worker() {
    let w = World::new();
    w.record_a_running_worker();
    w.age_the_ledger();
    std::fs::write(w.bin().join("horch"), "the installed horch").unwrap();

    let out = w.install(&[]);

    let said = text(&out);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(
        said.contains("does not replace the installed horch now"),
        "{said}"
    );
    assert!(said.contains("  - the worker dev (PID "), "{said}");
    let installed = std::fs::read_to_string(w.bin().join("horch")).unwrap();
    assert_eq!(installed, "the installed horch");
    assert!(w.own_version_dir().join("horch").is_file(), "{said}");

    let out = w.install(&[(ALLOW_MIGRATE_ENV, "1")]);
    assert!(out.status.success(), "{}", text(&out));
    let kept = std::fs::read(w.own_version_dir().join("horch")).unwrap();
    assert!(kept == std::fs::read(w.bin().join("horch")).unwrap());
}

#[test]
fn a_fleet_start_runs_from_the_kept_copy_of_its_build() {
    let w = World::new();
    let marker = w.root.join("marker");
    logging_horch(&w.own_version_dir(), &marker);

    let out = w.horch(Path::new(HORCH), &["fleet", "opus", "--no-update"], &[]);

    let ran = std::fs::read_to_string(&marker).unwrap_or_default();
    assert_eq!(ran, "fleet opus --no-update\n", "{}", text(&out));
}
